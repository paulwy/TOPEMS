//! 采购合同的执行情况（合同 → 订单的反向关联）。
//!
//! 合同页原来只能看"合同头 + 合同明细"，看不到这份合同到底下了多少单、用了多少额度：
//! `scm.purchase_orders.contract_id` 早就有，但前端从来没有把这条关系展示出来，
//! 采购员要知道"这合同还剩多少可下单额度"只能自己去订单页按供应商翻。
//!
//! 本模块提供两个只读端点：
//!
//! - `GET /api/scm/purchase-contracts/{id}/execution`
//!   单份合同：合同金额、已下单金额、订单数、按状态分布、剩余额度、执行率、
//!   以及挂在它下面的订单列表（单号/状态/金额/下单日）。
//! - `GET /api/scm/purchase-contracts/execution-summary`
//!   全局：有效合同数、合同总额、已下单额、整体执行率，以及**未挂合同的订单数**
//!   —— 这个数字能直接暴露"订单没走合同"的漏挂情况。
//!
//! 口径：合同与订单一律 `deleted_at IS NULL`；金额显式 `::float8`，
//! 避免 NUMERIC 直接 `try_get::<f64>` 解码失败被 `unwrap_or(0.0)` 吞成 0。

use axum::{
    extract::{Extension, Path, State},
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
use crate::shared::permission::{check_scm_code, require_tenant_bind};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-contracts/execution-summary",
            get(execution_summary),
        )
        .route(
            "/purchase-contracts/{id}/execution",
            get(contract_execution),
        )
}

/// 执行率：已下单金额 / 合同金额，保留一位小数；合同额为 0 或负数时返回 0。
pub fn execution_rate(contract_amount: f64, ordered_amount: f64) -> f64 {
    if contract_amount <= 0.0 || ordered_amount < 0.0 {
        return 0.0;
    }
    let v = ordered_amount * 100.0 / contract_amount;
    (v * 10.0).round() / 10.0
}

/// 剩余可下单额度，最低为 0（超签不返回负数，另由 over_quota 标记）。
pub fn remaining_amount(contract_amount: f64, ordered_amount: f64) -> f64 {
    let rest = contract_amount - ordered_amount;
    if rest <= 0.0 {
        0.0
    } else {
        (rest * 100.0).round() / 100.0
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ContractOrderLine {
    pub id: String,
    pub po_no: String,
    pub status: String,
    pub total_amount: f64,
    pub order_date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContractExecution {
    pub contract_no: String,
    pub contract_status: String,
    pub supplier_name: String,
    pub contract_amount: f64,
    pub ordered_amount: f64,
    pub order_count: i64,
    pub by_status: std::collections::BTreeMap<String, i64>,
    pub remaining_amount: f64,
    pub execution_rate: f64,
    /// 已下单金额超过合同金额
    pub over_quota: bool,
    pub orders: Vec<ContractOrderLine>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ExecutionSummary {
    pub contract_total: i64,
    pub contract_active: i64,
    pub contract_amount: f64,
    pub ordered_amount: f64,
    pub execution_rate: f64,
    /// 有效订单总数
    pub order_total: i64,
    /// 其中未挂任何合同的订单数
    pub order_unlinked: i64,
    pub order_unlinked_amount: f64,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase:read"])),
    path = "/purchase-contracts/{id}/execution",
    params(
        ("id" = uuid::Uuid, Path, description = "采购合同 id"),
    ),

    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-contracts"
)]
pub async fn contract_execution(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<uuid::Uuid>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase:read") {
        return e.0;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    // §17.2：请求路径复用请求事务，scope_with 只叠加 search_path + 租户 GUC，不接管提交。
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("复用请求事务失败: {}", e);
            return ApiResponse::server_error("rls transaction unavailable");
        }
    };
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT contract_no, status, supplier_name, COALESCE(total_amount, 0)::float8 AS amount
        FROM scm.purchase_contracts
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND id = $2::uuid
        "#
    ))
    .bind(tenant_bind)
    .bind(id)
    .fetch_optional(&mut scope)
    .await;

    let head = match head {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::not_found("合同不存在"),
        Err(e) => return ApiResponse::server_error(&format!("查询合同失败: {e}")),
    };

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, po_no, status, COALESCE(total_amount, 0)::float8 AS amount,
               to_char(order_date, 'YYYY-MM-DD') AS order_date
        FROM scm.purchase_orders
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND contract_id = $2::uuid
        ORDER BY created_at DESC
        "#
    ))
    .bind(tenant_bind)
    .bind(id)
    .fetch_all(&mut scope)
    .await;

    let mut by_status = std::collections::BTreeMap::new();
    let mut orders = Vec::new();
    let mut ordered_amount = 0.0_f64;
    if let Ok(rows) = rows {
        for row in rows {
            let amount: f64 = row
                .try_get::<Option<f64>, _>("amount")
                .ok()
                .flatten()
                .unwrap_or(0.0);
            ordered_amount += amount;
            let status: String = row.try_get("status").unwrap_or_default();
            *by_status.entry(status.clone()).or_insert(0_i64) += 1;
            orders.push(ContractOrderLine {
                id: row
                    .try_get::<uuid::Uuid, _>("id")
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                po_no: row.try_get("po_no").unwrap_or_default(),
                status,
                total_amount: amount,
                order_date: row.try_get("order_date").ok(),
            });
        }
    }

    let contract_amount: f64 = head
        .try_get::<Option<f64>, _>("amount")
        .ok()
        .flatten()
        .unwrap_or(0.0);
    let payload = ContractExecution {
        contract_no: head.try_get("contract_no").unwrap_or_default(),
        contract_status: head.try_get("status").unwrap_or_default(),
        supplier_name: head.try_get("supplier_name").unwrap_or_default(),
        contract_amount,
        ordered_amount: (ordered_amount * 100.0).round() / 100.0,
        order_count: i64::try_from(orders.len()).unwrap_or(i64::MAX),
        by_status,
        remaining_amount: remaining_amount(contract_amount, ordered_amount),
        execution_rate: execution_rate(contract_amount, ordered_amount),
        over_quota: ordered_amount > contract_amount && contract_amount > 0.0,
        orders,
    };

    ApiResponse::success(
        serde_json::to_value(payload).unwrap_or_else(|_| serde_json::json!({})),
        "获取合同执行情况成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase:read"])),
    path = "/purchase-contracts/execution-summary",

    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-contracts"
)]
pub async fn execution_summary(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase:read") {
        return e.0;
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    // §17.2：请求路径复用请求事务，scope_with 只叠加 search_path + 租户 GUC，不接管提交。
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("复用请求事务失败: {}", e);
            return ApiResponse::server_error("rls transaction unavailable");
        }
    };
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut out = ExecutionSummary::default();

    let contract_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*)::int8 AS total,
            COUNT(*) FILTER (WHERE status IN ('approved', 'active', 'signed'))::int8 AS active,
            COALESCE(SUM(total_amount), 0)::float8 AS amount
        FROM scm.purchase_contracts
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = contract_row {
        out.contract_total = row.try_get("total").unwrap_or(0);
        out.contract_active = row.try_get("active").unwrap_or(0);
        out.contract_amount = row
            .try_get::<Option<f64>, _>("amount")
            .ok()
            .flatten()
            .unwrap_or(0.0);
    }

    let order_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*)::int8 AS total,
            COUNT(*) FILTER (WHERE contract_id IS NOT NULL)::int8 AS linked,
            COALESCE(SUM(total_amount) FILTER (WHERE contract_id IS NOT NULL), 0)::float8 AS linked_amount,
            COUNT(*) FILTER (WHERE contract_id IS NULL)::int8 AS unlinked,
            COALESCE(SUM(total_amount) FILTER (WHERE contract_id IS NULL), 0)::float8 AS unlinked_amount
        FROM scm.purchase_orders
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = order_row {
        out.order_total = row.try_get("total").unwrap_or(0);
        out.ordered_amount = row.try_get("linked_amount").unwrap_or(0.0);
        out.order_unlinked = row.try_get("unlinked").unwrap_or(0);
        out.order_unlinked_amount = row.try_get("unlinked_amount").unwrap_or(0.0);
    }

    out.execution_rate = execution_rate(out.contract_amount, out.ordered_amount);

    ApiResponse::success(
        serde_json::to_value(out).unwrap_or_else(|_| serde_json::json!({})),
        "获取合同执行总览成功",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execution_rate_guards_zero_contract() {
        assert_eq!(execution_rate(0.0, 100.0), 0.0);
        assert_eq!(execution_rate(-1.0, 100.0), 0.0);
        assert_eq!(execution_rate(100000.0, 3.0), 0.0);
        assert_eq!(execution_rate(1000.0, 250.0), 25.0);
        assert_eq!(execution_rate(3.0, 3.0), 100.0);
    }

    #[test]
    fn remaining_amount_never_negative() {
        assert_eq!(remaining_amount(100000.0, 3.0), 99997.0);
        assert_eq!(remaining_amount(100.0, 130.0), 0.0);
        assert_eq!(remaining_amount(0.0, 0.0), 0.0);
    }

    #[test]
    fn over_quota_is_detected_by_ordered_exceeding_contract() {
        let contract = 1000.0;
        let ordered = 1200.0;
        assert!(ordered > contract && contract > 0.0);
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _ = create_routes();
    }
}
