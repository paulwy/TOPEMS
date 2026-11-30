//! 供应链概览（`/scm/dashboard`）的 KPI 聚合。
//!
//! 该页面此前直接读 `/dashboard/overview` 的 `inventory_turnover_rate`、
//! `quality_pass_rate`、`on_time_delivery_rate`、`order_completion_rate`、
//! `total_amount_month` 等字段，但后端从来没有返回过这些扁平字段（真实响应是
//! `period/purchase/suppliers/inventory/inbound/outbound` 的嵌套结构），于是
//! 页面上这些卡一律显示 0 / 0% / ¥0 —— 有入口、看着有数，实际全是假的。
//!
//! 本模块把能算的指标一次算清，口径都写在字段注释里，避免前端再猜：
//!
//! - 采购：本月单量与金额、总量、待审、已完成、完成率；
//! - 质检：已检批次、合格、不合格、待检、合格率；
//! - 交付：预约总量、已交付、准时、延迟、准时率、待审批、逾期；
//! - 库存：近 90 天出库金额 / 当前库存金额 的周转率与周转天数、库存总值、
//!   SKU 数、低库存数、零库存数；
//! - 供应商：总数与活跃数。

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
    Router::new().route("/dashboard/kpi-summary", get(kpi_summary))
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct PurchaseKpi {
    /// 本月（自然月）新建的采购订单数
    pub month_orders: i64,
    /// 本月新建采购订单的金额合计
    pub month_amount: f64,
    pub total_orders: i64,
    pub draft_orders: i64,
    pub pending_orders: i64,
    pub completed_orders: i64,
    /// 完成率 = 已完成 / (总量 - 草稿)，草稿不计入分母
    pub completion_rate: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct QualityKpi {
    /// 已出结论的批次（passed + failed）
    pub inspected: i64,
    pub passed: i64,
    pub failed: i64,
    /// 待检验（status = pending）
    pub pending: i64,
    pub pass_rate: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DeliveryKpi {
    pub total: i64,
    /// 已有实际到达时间的预约
    pub delivered: i64,
    pub on_time: i64,
    pub late: i64,
    pub on_time_rate: f64,
    pub pending_approval: i64,
    pub overdue: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct InventoryKpi {
    /// 近 90 天出库金额 / 当前库存金额（年化前的相对周转次数）
    pub turnover_rate: f64,
    /// 库存可支撑天数 = 当前库存金额 × 90 / 近 90 天出库金额
    pub turnover_days: f64,
    pub total_value: f64,
    pub total_skus: i64,
    pub low_stock: i64,
    pub zero_stock: i64,
    /// 近 90 天出库金额合计
    pub outbound_value_90d: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct SupplierKpi {
    pub total: i64,
    pub active: i64,
}

/// 百分比，保留一位小数；分母为 0 时返回 0，避免除零。
pub fn percent(part: i64, total: i64) -> f64 {
    if total <= 0 {
        return 0.0;
    }
    let v = f64_from_i64(part) / f64_from_i64(total) * 100.0;
    (v * 10.0).round() / 10.0
}

/// 完成率口径：草稿不算「应该完成」，从分母里剔除。
pub fn completion_rate(completed: i64, total: i64, draft: i64) -> f64 {
    let denominator = total - draft;
    if denominator <= 0 {
        return 0.0;
    }
    percent(completed, denominator)
}

/// 周转天数 = 库存金额 × 期间天数 / 期间出库金额；期间无出库时返回 0（由前端显示「—」）。
pub fn turnover_days(inventory_value: f64, outbound_value: f64, days: f64) -> f64 {
    if outbound_value <= 0.0 || inventory_value <= 0.0 || days <= 0.0 {
        return 0.0;
    }
    let v = inventory_value * days / outbound_value;
    (v * 10.0).round() / 10.0
}

/// 周转率 = 期间出库金额 / 库存金额。
pub fn turnover_rate(inventory_value: f64, outbound_value: f64) -> f64 {
    if inventory_value <= 0.0 || outbound_value <= 0.0 {
        return 0.0;
    }
    let v = outbound_value / inventory_value;
    (v * 100.0).round() / 100.0
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:dashboard:read"])),
    path = "/dashboard/kpi-summary",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/dashboard-kpi"
)]
pub async fn kpi_summary(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };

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

    let mut purchase = PurchaseKpi::default();
    let purchase_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*) FILTER (WHERE created_at >= date_trunc('month', CURRENT_DATE))::int8 AS month_orders,
            COALESCE(SUM(total_amount) FILTER (WHERE created_at >= date_trunc('month', CURRENT_DATE))::float8, 0) AS month_amount,
            COUNT(*)::int8 AS total_orders,
            COUNT(*) FILTER (WHERE status = 'draft')::int8 AS draft_orders,
            COUNT(*) FILTER (WHERE status = 'pending')::int8 AS pending_orders,
            COUNT(*) FILTER (WHERE status = 'completed')::int8 AS completed_orders
        FROM scm.purchase_orders
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = purchase_row {
        purchase.month_orders = row.try_get("month_orders").unwrap_or(0);
        purchase.month_amount = row.try_get("month_amount").unwrap_or(0.0);
        purchase.total_orders = row.try_get("total_orders").unwrap_or(0);
        purchase.draft_orders = row.try_get("draft_orders").unwrap_or(0);
        purchase.pending_orders = row.try_get("pending_orders").unwrap_or(0);
        purchase.completed_orders = row.try_get("completed_orders").unwrap_or(0);
        purchase.completion_rate = completion_rate(
            purchase.completed_orders,
            purchase.total_orders,
            purchase.draft_orders,
        );
    }

    let mut quality = QualityKpi::default();
    let quality_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*) FILTER (WHERE status IN ('passed', 'failed'))::int8 AS inspected,
            COUNT(*) FILTER (WHERE status = 'passed')::int8 AS passed,
            COUNT(*) FILTER (WHERE status = 'failed')::int8 AS failed,
            COUNT(*) FILTER (WHERE status = 'pending')::int8 AS pending
        FROM scm.incoming_inspections
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = quality_row {
        quality.inspected = row.try_get("inspected").unwrap_or(0);
        quality.passed = row.try_get("passed").unwrap_or(0);
        quality.failed = row.try_get("failed").unwrap_or(0);
        quality.pending = row.try_get("pending").unwrap_or(0);
        quality.pass_rate = percent(quality.passed, quality.inspected);
    }

    let mut delivery = DeliveryKpi::default();
    let delivery_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*)::int8 AS total,
            COUNT(*) FILTER (WHERE actual_arrival_time IS NOT NULL)::int8 AS delivered,
            COUNT(*) FILTER (
                WHERE actual_arrival_time IS NOT NULL
                  AND actual_arrival_time::date <= delivery_date
            )::int8 AS on_time,
            COUNT(*) FILTER (
                WHERE actual_arrival_time IS NOT NULL
                  AND actual_arrival_time::date > delivery_date
            )::int8 AS late,
            COUNT(*) FILTER (
                WHERE status IN ('pending', 'pending_approval', 'submitted', 'draft')
            )::int8 AS pending_approval,
            COUNT(*) FILTER (
                WHERE delivery_date < CURRENT_DATE
                  AND status NOT IN ('completed', 'received', 'cancelled', 'rejected')
            )::int8 AS overdue
        FROM scm.supplier_delivery_appointments
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = delivery_row {
        delivery.total = row.try_get("total").unwrap_or(0);
        delivery.delivered = row.try_get("delivered").unwrap_or(0);
        delivery.on_time = row.try_get("on_time").unwrap_or(0);
        delivery.late = row.try_get("late").unwrap_or(0);
        delivery.pending_approval = row.try_get("pending_approval").unwrap_or(0);
        delivery.overdue = row.try_get("overdue").unwrap_or(0);
        delivery.on_time_rate = percent(delivery.on_time, delivery.delivered);
    }

    let mut inventory = InventoryKpi::default();
    let inventory_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COALESCE(SUM(total_value)::float8, 0) AS total_value,
            COUNT(*)::int8 AS total_skus,
            COUNT(*) FILTER (WHERE available_quantity < COALESCE(min_quantity, 0))::int8 AS low_stock,
            COUNT(*) FILTER (WHERE COALESCE(quantity, 0) <= 0)::int8 AS zero_stock
        FROM scm.wms_inventory_snapshots
        WHERE tenant_id = $1::uuid
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = inventory_row {
        inventory.total_value = row.try_get("total_value").unwrap_or(0.0);
        inventory.total_skus = row.try_get("total_skus").unwrap_or(0);
        inventory.low_stock = row.try_get("low_stock").unwrap_or(0);
        inventory.zero_stock = row.try_get("zero_stock").unwrap_or(0);
    }

    let outbound_90d = sqlx::query_scalar::<_, f64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(SUM(total_value)::float8, 0)
        FROM scm.wms_inventory_movement_snapshots
        WHERE tenant_id = $1::uuid
          AND movement_type = 'outbound'
          AND movement_date >= (CURRENT_DATE - INTERVAL '90 days')
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    inventory.outbound_value_90d = outbound_90d.unwrap_or(0.0);
    inventory.turnover_rate = turnover_rate(inventory.total_value, inventory.outbound_value_90d);
    inventory.turnover_days =
        turnover_days(inventory.total_value, inventory.outbound_value_90d, 90.0);

    let mut supplier = SupplierKpi::default();
    let supplier_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*)::int8 AS total,
            COUNT(*) FILTER (WHERE status = 'active')::int8 AS active
        FROM scm.suppliers
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = supplier_row {
        supplier.total = row.try_get("total").unwrap_or(0);
        supplier.active = row.try_get("active").unwrap_or(0);
    }

    let payload = serde_json::json!({
        "purchase": purchase,
        "quality": quality,
        "delivery": delivery,
        "inventory": inventory,
        "supplier": supplier,
    });

    ApiResponse::success(payload, "ok")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_guards_zero_denominator() {
        assert_eq!(percent(0, 0), 0.0);
        assert_eq!(percent(3, 0), 0.0);
        assert_eq!(percent(1, 3), 33.3);
        assert_eq!(percent(3, 3), 100.0);
    }

    #[test]
    fn completion_rate_excludes_draft_from_denominator() {
        // 68 单里 65 草稿、3 待审、0 完成 → 分母只剩 3
        assert_eq!(completion_rate(0, 68, 65), 0.0);
        // 10 单、4 草稿、3 完成 → 3/6 = 50%
        assert_eq!(completion_rate(3, 10, 4), 50.0);
        // 全是草稿时分母为 0，不能出现 NaN
        assert_eq!(completion_rate(0, 5, 5), 0.0);
    }

    #[test]
    fn turnover_days_and_rate_guard_zero() {
        assert_eq!(turnover_days(0.0, 100.0, 90.0), 0.0);
        assert_eq!(turnover_days(100.0, 0.0, 90.0), 0.0);
        assert_eq!(turnover_days(302_200.0, 0.0, 90.0), 0.0);
        // 302200 × 90 / 262840 ≈ 103.5 天
        assert_eq!(turnover_days(302_200.0, 262_840.0, 90.0), 103.5);
        // 262840 / 302200 ≈ 0.87
        assert_eq!(turnover_rate(302_200.0, 262_840.0), 0.87);
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _router = create_routes();
    }
}

/// i64 → f64 的显式转换（clippy 禁止 `as`，百分比口径内数值量级远小于 2^52）。
fn f64_from_i64(v: i64) -> f64 {
    #[allow(clippy::cast_precision_loss, clippy::as_conversions)]
    let out = v as f64;
    out
}
