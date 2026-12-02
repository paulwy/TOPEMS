//! 采购总览（`/scm/overview`）的聚合数据源。
//!
//! 总览页此前只能从 `/dashboard/overview` 拿到「近 N 天」的采购与库存总量，
//! 而页面上真正需要展示的**结构**信息（库存按分类/仓库的分布、供应商供应
//! 覆盖、送货预约风险、评估进度）没有任何接口提供，只能在前端拼凑或留空。
//! 本模块把这些统计收在一个端点里返回，避免总览页并发十几个请求：
//!
//! - `inventory`：库存总值、数量、低库存/零库存数，以及按分类、按仓库的金额
//!   分布（带占比），口径与 `inventory_turnover` / `inventory_alert` 一致；
//! - `suppliers`：供应商总数、活跃数、已有供应物料关系的供应商数、平均交期；
//! - `delivery`：送货预约总数、待审批、逾期、未来 7 天到期数；
//! - `evaluation`：评估记录数、草稿数、平均综合分；
//! - `purchase`：近 30 天采购订单数、待审批数、金额合计。
//!
//! 所有金额/数量列一律显式 `::float8`：底层是 NUMERIC，直接按 f64 解码会失败
//! 并被 `unwrap_or(0)` 吞成 0（`/dashboard/overview` 的「库存总值恒为 0」就是
//! 这个原因，本批一并修掉）。

use axum::{
    extract::{Extension, State},
    routing::get,
    Router,
};
use serde::Serialize;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};
use topems_shared_core::error::TopemsError;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/dashboard/supply-summary", get(supply_summary))
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupBucket {
    pub key: String,
    pub skus: i64,
    pub quantity: f64,
    pub value: f64,
    pub value_pct: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct InventorySummary {
    pub total_skus: i64,
    pub total_quantity: f64,
    pub total_value: f64,
    pub low_stock_count: i64,
    pub zero_stock_count: i64,
    pub by_category: Vec<GroupBucket>,
    pub by_warehouse: Vec<GroupBucket>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct SupplierSummary {
    pub total: i64,
    pub active: i64,
    pub with_material_relations: i64,
    pub avg_lead_time_days: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DeliverySummary {
    pub total: i64,
    pub pending_approval: i64,
    pub overdue: i64,
    pub due_next_7_days: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct EvaluationSummary {
    pub total: i64,
    pub draft: i64,
    pub avg_score: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct PurchaseSummary {
    pub orders_30d: i64,
    pub pending_30d: i64,
    pub value_30d: f64,
}

/// 计算占比，保留一位小数。总量为 0 时占比一律 0，避免除零。
pub fn value_pct(part: f64, total: f64) -> f64 {
    if total <= 0.0 || !total.is_finite() {
        return 0.0;
    }
    let pct = part / total * 100.0;
    (pct * 10.0).round() / 10.0
}

/// 分组键兜底：分类/仓库为空时归到「未分类」「未指定仓库」，避免前端出现空标签。
pub fn group_key(raw: Option<&str>, fallback: &str) -> String {
    match raw {
        Some(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => fallback.to_string(),
    }
}

/// 是否属于「待审批」的送货预约状态。
pub fn is_pending_approval_status(status: &str) -> bool {
    matches!(
        status,
        "pending" | "pending_approval" | "submitted" | "draft"
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:dashboard:read"])),
    path = "/dashboard/supply-summary",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/dashboard-summary"
)]
pub async fn supply_summary(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    // §17.2：请求路径复用请求事务，scope_with 只叠加 search_path + 租户 GUC，不接管提交。

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };
    match check_scm_code(
        &claims,
        "scm:dashboard:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut inventory = InventorySummary::default();
    let totals = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*)::int8 AS total_skus,
            COALESCE(SUM(quantity)::float8, 0) AS total_quantity,
            COALESCE(SUM(total_value)::float8, 0) AS total_value,
            COUNT(*) FILTER (WHERE available_quantity < COALESCE(min_quantity, 0))::int8 AS low_stock_count,
            COUNT(*) FILTER (WHERE COALESCE(quantity, 0) <= 0)::int8 AS zero_stock_count
        FROM scm.wms_inventory_snapshots
        WHERE tenant_id = $1::uuid
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = totals {
        inventory.total_skus = row.try_get("total_skus").unwrap_or(0);
        inventory.total_quantity = row.try_get("total_quantity").unwrap_or(0.0);
        inventory.total_value = row.try_get("total_value").unwrap_or(0.0);
        inventory.low_stock_count = row.try_get("low_stock_count").unwrap_or(0);
        inventory.zero_stock_count = row.try_get("zero_stock_count").unwrap_or(0);
    }

    let by_category = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            category,
            COUNT(*)::int8 AS skus,
            COALESCE(SUM(quantity)::float8, 0) AS quantity,
            COALESCE(SUM(total_value)::float8, 0) AS value
        FROM scm.wms_inventory_snapshots
        WHERE tenant_id = $1::uuid
        GROUP BY category
        ORDER BY value DESC
        "#
    ))
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    if let Ok(rows) = by_category {
        for row in rows.iter() {
            let raw: Option<String> = row.try_get("category").ok().flatten();
            let value: f64 = row.try_get("value").unwrap_or(0.0);
            inventory.by_category.push(GroupBucket {
                key: group_key(raw.as_deref(), "未分类"),
                skus: row.try_get("skus").unwrap_or(0),
                quantity: row.try_get("quantity").unwrap_or(0.0),
                value,
                value_pct: value_pct(value, inventory.total_value),
            });
        }
    }

    let by_warehouse = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            warehouse_name,
            COUNT(*)::int8 AS skus,
            COALESCE(SUM(quantity)::float8, 0) AS quantity,
            COALESCE(SUM(total_value)::float8, 0) AS value
        FROM scm.wms_inventory_snapshots
        WHERE tenant_id = $1::uuid
        GROUP BY warehouse_name
        ORDER BY value DESC
        "#
    ))
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    if let Ok(rows) = by_warehouse {
        for row in rows.iter() {
            let raw: Option<String> = row.try_get("warehouse_name").ok().flatten();
            let value: f64 = row.try_get("value").unwrap_or(0.0);
            inventory.by_warehouse.push(GroupBucket {
                key: group_key(raw.as_deref(), "未指定仓库"),
                skus: row.try_get("skus").unwrap_or(0),
                quantity: row.try_get("quantity").unwrap_or(0.0),
                value,
                value_pct: value_pct(value, inventory.total_value),
            });
        }
    }

    let mut suppliers = SupplierSummary::default();
    let supplier_stats = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*)::int8 AS total,
            COUNT(*) FILTER (WHERE status = 'active')::int8 AS active,
            COALESCE(AVG(lead_time_days)::float8, 0) AS avg_lead_time_days
        FROM scm.suppliers
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = supplier_stats {
        suppliers.total = row.try_get("total").unwrap_or(0);
        suppliers.active = row.try_get("active").unwrap_or(0);
        suppliers.avg_lead_time_days = row.try_get("avg_lead_time_days").unwrap_or(0.0);
    }

    let relation_count = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(DISTINCT supplier_id)::int8
        FROM scm.supplier_products
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    suppliers.with_material_relations = relation_count.unwrap_or(0);

    let mut delivery = DeliverySummary::default();
    let delivery_stats = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*)::int8 AS total,
            COUNT(*) FILTER (
                WHERE status IN ('pending', 'pending_approval', 'submitted', 'draft')
            )::int8 AS pending_approval,
            COUNT(*) FILTER (
                WHERE delivery_date < CURRENT_DATE
                  AND status NOT IN ('completed', 'received', 'cancelled', 'rejected')
            )::int8 AS overdue,
            COUNT(*) FILTER (
                WHERE delivery_date >= CURRENT_DATE
                  AND delivery_date <= CURRENT_DATE + 7
                  AND status NOT IN ('completed', 'received', 'cancelled', 'rejected')
            )::int8 AS due_next_7_days
        FROM scm.supplier_delivery_appointments
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = delivery_stats {
        delivery.total = row.try_get("total").unwrap_or(0);
        delivery.pending_approval = row.try_get("pending_approval").unwrap_or(0);
        delivery.overdue = row.try_get("overdue").unwrap_or(0);
        delivery.due_next_7_days = row.try_get("due_next_7_days").unwrap_or(0);
    }

    let mut evaluation = EvaluationSummary::default();
    let evaluation_stats = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*)::int8 AS total,
            COUNT(*) FILTER (WHERE status = 'draft')::int8 AS draft,
            COALESCE(AVG(overall_score)::float8, 0) AS avg_score
        FROM scm.supplier_evaluations
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = evaluation_stats {
        evaluation.total = row.try_get("total").unwrap_or(0);
        evaluation.draft = row.try_get("draft").unwrap_or(0);
        evaluation.avg_score = row.try_get("avg_score").unwrap_or(0.0);
    }

    let mut purchase = PurchaseSummary::default();
    let purchase_stats = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*)::int8 AS orders_30d,
            COUNT(*) FILTER (WHERE status = 'pending')::int8 AS pending_30d,
            COALESCE(SUM(total_amount)::float8, 0) AS value_30d
        FROM scm.purchase_orders
        WHERE tenant_id = $1::uuid
          AND deleted_at IS NULL
          AND created_at >= (CURRENT_DATE - INTERVAL '30 days')
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = purchase_stats {
        purchase.orders_30d = row.try_get("orders_30d").unwrap_or(0);
        purchase.pending_30d = row.try_get("pending_30d").unwrap_or(0);
        purchase.value_30d = row.try_get("value_30d").unwrap_or(0.0);
    }

    let payload = serde_json::json!({
        "inventory": inventory,
        "suppliers": suppliers,
        "delivery": delivery,
        "evaluation": evaluation,
        "purchase": purchase,
    });

    ApiResponse::success(payload, "ok")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_pct_guards_zero_total() {
        assert_eq!(value_pct(10.0, 0.0), 0.0);
        assert_eq!(value_pct(10.0, -5.0), 0.0);
        assert_eq!(value_pct(0.0, 100.0), 0.0);
    }

    #[test]
    fn value_pct_rounds_to_one_decimal() {
        // 101400 / 302200 = 33.5539...%
        assert_eq!(value_pct(101_400.0, 302_200.0), 33.6);
        // 116000 / 302200 = 38.3851...%
        assert_eq!(value_pct(116_000.0, 302_200.0), 38.4);
        assert_eq!(value_pct(100.0, 300.0), 33.3);
    }

    #[test]
    fn group_key_falls_back_on_blank() {
        assert_eq!(group_key(Some("原材料"), "未分类"), "原材料");
        assert_eq!(group_key(Some("  原材料  "), "未分类"), "原材料");
        assert_eq!(group_key(Some(""), "未分类"), "未分类");
        assert_eq!(group_key(Some("   "), "未分类"), "未分类");
        assert_eq!(group_key(None, "未指定仓库"), "未指定仓库");
    }

    #[test]
    fn pending_approval_status_matches_known_values() {
        assert!(is_pending_approval_status("pending"));
        assert!(is_pending_approval_status("pending_approval"));
        assert!(is_pending_approval_status("submitted"));
        assert!(is_pending_approval_status("draft"));
        assert!(!is_pending_approval_status("approved"));
        assert!(!is_pending_approval_status("completed"));
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _router = create_routes();
    }
}
