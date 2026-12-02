//! 采购订单 → 入库单的转单概况（T57）。
//!
//! `POST /api/scm/sync/purchase-order/{id}/to-inbound` 这条链路在后端早就完整：
//! 锁采购单行、校验 `status = 'approved'`、写 `scm.wms_inbound_order_snapshots`、
//! 回写 `purchase_orders.status = 'confirmed'` 与 `inbound_order_id/number`，
//! commit 后再发 `InboundOrderRequested` 事件（失败入 Redis 重试队列）。
//!
//! 但前端从来没有入口：`apps/web/src/api/scm/writeOps.ts` 里那句
//! `post('/sync/purchase-order/{id}/to-inbound')` 连 id 都没插值，而且全仓没有
//! 任何页面引用它 —— 一条完整的业务链路在界面上是死的。
//!
//! 本模块只补"看得见"的那一半：一个只读概况端点，告诉前端
//! 有多少单可以转、多少单已经转了、多少单转失败在等重试。
//! 真正的转单动作仍然复用上面那条既有链路，不在这里重复实现。
//!
//! 口径：一律 `deleted_at IS NULL`；金额显式 `::float8` 避免 NUMERIC 解码失败被吞成 0。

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

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/inbound-overview", get(inbound_overview))
}

/// 能不能转：只有已批准、且还没生成过入库单的订单可以转。
///
/// 这与 `data_sync::create_inbound_from_purchase_internal` 的守卫保持一致
/// （`status != "approved"` 直接 409），前端用它决定行操作是否出现。
pub fn can_transfer(status: &str, has_inbound: bool) -> bool {
    status == "approved" && !has_inbound
}

#[derive(Debug, Clone, Serialize)]
pub struct InboundTransferLine {
    pub id: String,
    pub po_no: String,
    pub status: String,
    pub inbound_order_number: Option<String>,
    pub inbound_at: Option<String>,
    pub total_amount: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct PurchaseInboundOverview {
    /// 可转入库：status = approved 且尚无入库单
    pub transferable_count: i64,
    pub transferable_amount: f64,
    /// 已转入库：已有 inbound_order_id
    pub transferred_count: i64,
    /// 已确认待收货：转单后状态回写为 confirmed 且已有入库单
    pub awaiting_receipt_count: i64,
    /// 转单失败、已记重试次数等待下一批
    pub failed_count: i64,
    /// 待审批（转单的前置状态）
    pub pending_count: i64,
    pub draft_count: i64,
    pub order_total: i64,
    /// 最近转单记录，按 last_sync_at 倒序
    pub recent: Vec<InboundTransferLine>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase:read"])),
    path = "/purchase-orders/inbound-overview",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn inbound_overview(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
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

    let mut out = PurchaseInboundOverview::default();

    let summary = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*)::int8 AS total,
            COUNT(*) FILTER (WHERE status = 'approved' AND inbound_order_id IS NULL)::int8 AS transferable,
            COALESCE(SUM(total_amount) FILTER (WHERE status = 'approved' AND inbound_order_id IS NULL), 0)::float8
                AS transferable_amount,
            COUNT(*) FILTER (WHERE inbound_order_id IS NOT NULL)::int8 AS transferred,
            COUNT(*) FILTER (WHERE status = 'confirmed' AND inbound_order_id IS NOT NULL)::int8
                AS awaiting_receipt,
            COUNT(*) FILTER (WHERE sync_retry_count > 0 OR sync_error IS NOT NULL)::int8 AS failed,
            COUNT(*) FILTER (WHERE status = 'pending')::int8 AS pending,
            COUNT(*) FILTER (WHERE status = 'draft')::int8 AS draft
        FROM scm.purchase_orders
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = summary {
        out.order_total = row.try_get("total").unwrap_or(0);
        out.transferable_count = row.try_get("transferable").unwrap_or(0);
        out.transferable_amount = row.try_get("transferable_amount").unwrap_or(0.0);
        out.transferred_count = row.try_get("transferred").unwrap_or(0);
        out.awaiting_receipt_count = row.try_get("awaiting_receipt").unwrap_or(0);
        out.failed_count = row.try_get("failed").unwrap_or(0);
        out.pending_count = row.try_get("pending").unwrap_or(0);
        out.draft_count = row.try_get("draft").unwrap_or(0);
    }

    let recent = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, po_no, status, inbound_order_number,
               to_char(last_sync_at, 'YYYY-MM-DD HH24:MI') AS inbound_at,
               COALESCE(total_amount, 0)::float8 AS amount
        FROM scm.purchase_orders
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND inbound_order_id IS NOT NULL
        ORDER BY last_sync_at DESC NULLS LAST, updated_at DESC
        LIMIT 5
        "#
    ))
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    if let Ok(rows) = recent {
        for row in rows {
            out.recent.push(InboundTransferLine {
                id: row
                    .try_get::<uuid::Uuid, _>("id")
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                po_no: row.try_get("po_no").unwrap_or_default(),
                status: row.try_get("status").unwrap_or_default(),
                inbound_order_number: row.try_get("inbound_order_number").ok(),
                inbound_at: row.try_get("inbound_at").ok(),
                total_amount: row.try_get("amount").unwrap_or(0.0),
            });
        }
    }

    ApiResponse::success(
        serde_json::to_value(out).unwrap_or_else(|_| serde_json::json!({})),
        "获取采购订单转单概况成功",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_approved_and_untransferred_can_transfer() {
        assert!(can_transfer("approved", false));
        assert!(!can_transfer("approved", true));
        assert!(!can_transfer("pending", false));
        assert!(!can_transfer("draft", false));
        assert!(!can_transfer("confirmed", true));
        assert!(!can_transfer("completed", true));
    }

    #[test]
    fn overview_defaults_are_zero() {
        let o = PurchaseInboundOverview::default();
        assert_eq!(o.transferable_count, 0);
        assert_eq!(o.transferable_amount, 0.0);
        assert_eq!(o.order_total, 0);
        assert!(o.recent.is_empty());
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _ = create_routes();
    }
}
