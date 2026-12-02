//! 入库单收货闭环（T58）。
//!
//! T57 打通了「采购订单 → 入库单」：转单后 `scm.wms_inbound_order_snapshots`
//! 会落一条 `status = 'pending'` 的入库单，采购单状态回写 `confirmed`。
//! 但入库单没有明细接口、也没有收货动作 —— 单据停在 pending 就再也不会动，
//! 库存也永远收不到这批货。
//!
//! 本模块补齐后半段：
//! - `GET  /api/scm/inbound-orders`                 入库单分页列表（联供应商与采购单金额）
//! - `GET  /api/scm/inbound-orders/receipt-summary`  待收货/已收货汇总
//! - `POST /api/scm/inbound-orders/{id}/receive`     确认收货
//!
//! 收货语义：
//! 1. 快照 `status: pending -> received`，写 `received_at`；
//! 2. 写一条 `purchase_in` 库存流水快照（`movement_no = MV-{入库单号}`），
//!    这样库存变动有账可查（scm 侧是快照层，真实库存由 wms 服务落）；
//! 3. 回写采购订单 `status = completed` + `actual_date`，订单就此闭环。
//!
//! 全程 `deleted_at IS NULL`；NUMERIC 一律显式 `::float8`，
//! 否则 sqlx 解码失败会被 `unwrap_or` 吞成 0。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/inbound-orders", get(list_inbound_orders))
        .route("/inbound-orders/receipt-summary", get(receipt_summary))
        .route("/inbound-orders/{id}/receive", post(receive_inbound_order))
}

/// 只有 `pending` 的入库单能收货；重复收货直接拒绝。
pub fn can_receive(status: &str) -> bool {
    status == "pending"
}

/// 收货生成的库存流水号，与入库单号一一对应，便于回溯。
pub fn movement_number(order_number: &str) -> String {
    format!("MV-{}", order_number)
}

#[derive(Debug, Clone, Deserialize)]
pub struct InboundListQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct InboundOrderLine {
    pub id: String,
    pub order_number: String,
    pub order_type: String,
    pub status: String,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub purchase_order_number: Option<String>,
    pub quantity: f64,
    pub amount: f64,
    pub created_at: Option<String>,
    pub received_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct InboundListResult {
    pub items: Vec<InboundOrderLine>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ReceiptSummary {
    /// 待收货单数
    pub pending_count: i64,
    /// 待收货数量合计
    pub pending_quantity: f64,
    /// 待收货金额合计（取关联采购单金额）
    pub pending_amount: f64,
    /// 已收货单数
    pub received_count: i64,
    pub received_quantity: f64,
    pub received_amount: f64,
    /// 今日收货单数
    pub today_received_count: i64,
    /// 最早一张待收货单已经等了几天（无待收则为 0）
    pub oldest_pending_days: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReceiveResult {
    pub id: String,
    pub order_number: String,
    pub received_at: String,
    pub movement_no: String,
    pub purchase_order_completed: bool,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:inbound-receipt:read"])),
    path = "/inbound-orders",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inbound-orders"
)]
pub async fn list_inbound_orders(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<InboundListQuery>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:inbound-receipt:read",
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

    let page = q.page.unwrap_or(1).clamp(1, 100_000);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let status = q.status.filter(|s| !s.is_empty());
    let keyword = q.keyword.filter(|s| !s.trim().is_empty());

    let total = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::int8
        FROM scm.wms_inbound_order_snapshots s
        WHERE s.tenant_id = $1::uuid AND s.deleted_at IS NULL
          AND ($2::text IS NULL OR s.status = $2::text)
          AND (
                $3::text IS NULL
                OR s.order_number ILIKE '%' || $3::text || '%'
                OR COALESCE(s.purchase_order_number, '') ILIKE '%' || $3::text || '%'
              )
        "#
    ))
    .bind(tenant_bind)
    .bind(status.clone())
    .bind(keyword.clone())
    .fetch_one(&mut scope)
    .await
    .unwrap_or(0);

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.id,
               s.order_number,
               s.order_type,
               s.status,
               s.supplier_id,
               sup.name AS supplier_name,
               s.purchase_order_number,
               COALESCE(s.total_quantity, 0)::float8 AS quantity,
               COALESCE(po.total_amount, 0)::float8 AS amount,
               to_char(s.created_at, 'YYYY-MM-DD HH24:MI') AS created_at,
               to_char(s.received_at, 'YYYY-MM-DD HH24:MI') AS received_at
        FROM scm.wms_inbound_order_snapshots s
        LEFT JOIN scm.suppliers sup ON sup.id = s.supplier_id
        LEFT JOIN scm.purchase_orders po ON po.id = s.purchase_order_id
        WHERE s.tenant_id = $1::uuid AND s.deleted_at IS NULL
          AND ($2::text IS NULL OR s.status = $2::text)
          AND (
                $3::text IS NULL
                OR s.order_number ILIKE '%' || $3::text || '%'
                OR COALESCE(s.purchase_order_number, '') ILIKE '%' || $3::text || '%'
              )
        ORDER BY s.created_at DESC
        LIMIT $4 OFFSET $5
        "#
    ))
    .bind(tenant_bind)
    .bind(status)
    .bind(keyword)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    let mut items = Vec::new();
    if let Ok(rows) = rows {
        for row in rows {
            items.push(InboundOrderLine {
                id: row
                    .try_get::<uuid::Uuid, _>("id")
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                order_number: row.try_get("order_number").unwrap_or_default(),
                order_type: row.try_get("order_type").unwrap_or_default(),
                status: row.try_get("status").unwrap_or_default(),
                supplier_id: row
                    .try_get::<uuid::Uuid, _>("supplier_id")
                    .ok()
                    .map(|v| v.to_string()),
                supplier_name: row.try_get("supplier_name").ok(),
                purchase_order_number: row.try_get("purchase_order_number").ok(),
                quantity: row.try_get("quantity").unwrap_or(0.0),
                amount: row.try_get("amount").unwrap_or(0.0),
                created_at: row.try_get("created_at").ok(),
                received_at: row.try_get("received_at").ok(),
            });
        }
    }

    let out = InboundListResult {
        items,
        total,
        page,
        page_size,
    };
    ApiResponse::success(
        serde_json::to_value(out).unwrap_or_else(|_| serde_json::json!({})),
        "获取入库单列表成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:inbound-receipt:read"])),
    path = "/inbound-orders/receipt-summary",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inbound-orders"
)]
pub async fn receipt_summary(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:inbound-receipt:read",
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

    let mut out = ReceiptSummary::default();
    let summary = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*) FILTER (WHERE s.status = 'pending')::int8 AS pending_count,
            COALESCE(SUM(s.total_quantity) FILTER (WHERE s.status = 'pending'), 0)::float8
                AS pending_quantity,
            COALESCE(SUM(po.total_amount) FILTER (WHERE s.status = 'pending'), 0)::float8
                AS pending_amount,
            COUNT(*) FILTER (WHERE s.status = 'received')::int8 AS received_count,
            COALESCE(SUM(s.total_quantity) FILTER (WHERE s.status = 'received'), 0)::float8
                AS received_quantity,
            COALESCE(SUM(po.total_amount) FILTER (WHERE s.status = 'received'), 0)::float8
                AS received_amount,
            COUNT(*) FILTER (
                WHERE s.status = 'received' AND s.received_at >= CURRENT_DATE
            )::int8 AS today_received,
            COALESCE(
                MAX(GREATEST(CURRENT_DATE - s.created_at::date, 0)) FILTER (WHERE s.status = 'pending'),
                0
            )::int8 AS oldest_pending_days
        FROM scm.wms_inbound_order_snapshots s
        LEFT JOIN scm.purchase_orders po ON po.id = s.purchase_order_id
        WHERE s.tenant_id = $1::uuid AND s.deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    if let Ok(row) = summary {
        out.pending_count = row.try_get("pending_count").unwrap_or(0);
        out.pending_quantity = row.try_get("pending_quantity").unwrap_or(0.0);
        out.pending_amount = row.try_get("pending_amount").unwrap_or(0.0);
        out.received_count = row.try_get("received_count").unwrap_or(0);
        out.received_quantity = row.try_get("received_quantity").unwrap_or(0.0);
        out.received_amount = row.try_get("received_amount").unwrap_or(0.0);
        out.today_received_count = row.try_get("today_received").unwrap_or(0);
        out.oldest_pending_days = row.try_get("oldest_pending_days").unwrap_or(0);
    }

    ApiResponse::success(
        serde_json::to_value(out).unwrap_or_else(|_| serde_json::json!({})),
        "获取入库收货概况成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:inbound-receipt:write"])),
    path = "/inbound-orders/{id}/receive",
    params(
        ("id" = uuid::Uuid, Path, description = "入库单 id"),
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/inbound-orders"
)]
pub async fn receive_inbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:inbound-receipt:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }

    let order_id = match uuid::Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("入库单 ID 格式不合法"),
    };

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

    let outcome = match apply_receipt(&mut scope, tenant_bind, order_id).await {
        Ok(v) => v,
        Err((code, msg)) => {
            drop(scope);
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::error(code, &msg);
        }
    };

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let out = ReceiveResult {
        id: order_id.to_string(),
        order_number: outcome.order_number,
        received_at: chrono::Utc::now().format("%Y-%m-%d %H:%M").to_string(),
        movement_no: outcome.movement_no,
        purchase_order_completed: outcome.purchase_order_completed,
    };
    ApiResponse::success(
        serde_json::to_value(out).unwrap_or_else(|_| serde_json::json!({})),
        "入库单收货成功",
    )
}

/// 一张入库单的收货动作（T141 抽出来给批量收货复用）。
///
/// 三步在同一事务里：快照 `pending -> received`、写 `purchase_in` 库存流水、
/// 采购订单 `confirmed -> completed`。任何一步失败由调用方回滚。
pub(crate) struct ReceiptOutcome {
    pub order_number: String,
    pub quantity: f64,
    pub movement_no: String,
    pub purchase_order_completed: bool,
}

pub(crate) async fn apply_receipt(
    scope: &mut topems_shared_db::ScopedTxn<'_>,
    tenant_bind: uuid::Uuid,
    order_id: uuid::Uuid,
) -> Result<ReceiptOutcome, (u16, String)> {
    // 行锁：并发点两次「确认收货」时，第二次会看到 received 直接 409。
    let current = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, order_number, status, total_quantity::float8 AS quantity,
               purchase_order_id, supplier_id, warehouse_id
        FROM scm.wms_inbound_order_snapshots
        WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(order_id)
    .bind(tenant_bind)
    .fetch_optional(&mut *scope)
    .await
    .map_err(|e| (500, format!("查询入库单失败: {e}")))?;

    let current = match current {
        Some(row) => row,
        None => return Err((404, "入库单不存在".to_string())),
    };

    let status: String = current.try_get("status").unwrap_or_default();
    if !can_receive(&status) {
        return Err((409, "该入库单不是待收货状态，无法重复收货".to_string()));
    }

    let order_number: String = current.try_get("order_number").unwrap_or_default();
    let quantity: f64 = current.try_get("quantity").unwrap_or(0.0);
    let purchase_order_id: Option<uuid::Uuid> = current.try_get("purchase_order_id").ok();
    let warehouse_id: Option<uuid::Uuid> = current.try_get("warehouse_id").ok();

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.wms_inbound_order_snapshots
        SET status = 'received', received_at = now(), updated_at = now()
        WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
          AND status = 'pending'
        "#
    ))
    .bind(order_id)
    .bind(tenant_bind)
    .execute(&mut *scope)
    .await;

    match updated {
        Ok(r) if r.rows_affected() == 0 => {
            return Err((409, "入库单状态已被其他操作改变，请刷新后重试".to_string()));
        }
        Ok(_) => {}
        Err(e) => return Err((500, format!("更新入库单失败: {e}"))),
    }

    // 库存流水快照：movement_no 固定派生自入库单号，重复收货已被上面的守卫挡住。
    let ItemFields {
        name: item_name,
        unit,
        code: item_code,
        id: item_id,
    } = resolve_item_fields(scope, tenant_bind, purchase_order_id).await?;

    let movement_no = movement_number(&order_number);
    let movement = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.wms_inventory_movement_snapshots (
            movement_no, movement_type, warehouse_id, item_id, item_code, item_name,
            quantity, unit, total_value, reference_type, reference_id, movement_date,
            tenant_id, synced_at, created_at
        )
        VALUES (
            $1, 'purchase_in', $2, $3, $4, $5,
            $6, $7, 0, 'inbound_order', $8, now(),
            $9::uuid, now(), now()
        )
        "#
    ))
    .bind(&movement_no)
    .bind(warehouse_id)
    .bind(item_id)
    .bind(item_code.clone())
    .bind(item_name.clone())
    .bind(quantity)
    .bind(unit.clone())
    .bind(order_id)
    .bind(tenant_bind)
    .execute(&mut *scope)
    .await;

    if let Err(e) = movement {
        tracing::error!("写库存流水失败，回滚本次收货: {e}");
        return Err((500, format!("写库存流水失败: {e}")));
    }

    // 采购订单闭环：confirmed -> completed，并记实际到货日。
    let mut purchase_order_completed = false;
    if let Some(po_id) = purchase_order_id {
        let r = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            UPDATE scm.purchase_orders
            SET status = 'completed', actual_date = CURRENT_DATE,
                is_synced_to_wms = TRUE, last_sync_at = now(), updated_at = now()
            WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
              AND status = 'confirmed'
            "#
        ))
        .bind(po_id)
        .bind(tenant_bind)
        .execute(&mut *scope)
        .await;

        match r {
            Ok(res) => purchase_order_completed = res.rows_affected() > 0,
            Err(e) => return Err((500, format!("回写采购订单失败: {e}"))),
        }
    }

    Ok(ReceiptOutcome {
        order_number,
        quantity,
        movement_no,
        purchase_order_completed,
    })
}

/// 入库流水要带的物料信息（T142 抽出来给对账补记复用）。
///
/// 采购明细首行给名称与单位；再按名称匹配库存快照补 `item_code` / `item_id`，
/// 匹配不上就留空——收货流水不能因为没有 SKU 就不写。
pub(crate) struct ItemFields {
    pub name: Option<String>,
    pub unit: Option<String>,
    pub code: Option<String>,
    pub id: Option<uuid::Uuid>,
}

pub(crate) async fn resolve_item_fields(
    scope: &mut topems_shared_db::ScopedTxn<'_>,
    tenant_bind: uuid::Uuid,
    purchase_order_id: Option<uuid::Uuid>,
) -> Result<ItemFields, (u16, String)> {
    let mut fields = ItemFields {
        name: None,
        unit: None,
        code: None,
        id: None,
    };

    let Some(po_id) = purchase_order_id else {
        return Ok(fields);
    };

    let detail = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT i.item_name, i.unit
        FROM scm.purchase_order_items i
        WHERE i.order_id = $1::uuid AND i.deleted_at IS NULL
        ORDER BY i.line_no
        LIMIT 1
        "#
    ))
    .bind(po_id)
    .fetch_optional(&mut *scope)
    .await
    .map_err(|e| (500, format!("查询采购明细失败: {e}")))?;

    if let Some(row) = detail {
        fields.name = row.try_get("item_name").ok();
        fields.unit = row.try_get("unit").ok();
    }

    let Some(name) = fields.name.clone() else {
        return Ok(fields);
    };

    let matched = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.item_code, s.item_id
        FROM scm.wms_inventory_snapshots s
        WHERE s.item_name = $1::text
          AND s.tenant_id = $2::uuid
          AND s.deleted_at IS NULL
        ORDER BY s.snapshot_date DESC
        LIMIT 1
        "#
    ))
    .bind(&name)
    .bind(tenant_bind)
    .fetch_optional(&mut *scope)
    .await;

    if let Ok(Some(row)) = matched {
        fields.code = row.try_get("item_code").ok();
        fields.id = row.try_get::<uuid::Uuid, _>("item_id").ok();
    }

    Ok(fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pending_can_be_received() {
        assert!(can_receive("pending"));
        assert!(!can_receive("received"));
        assert!(!can_receive("cancelled"));
        assert!(!can_receive(""));
    }

    #[test]
    fn movement_number_derives_from_order_number() {
        assert_eq!(
            movement_number("INB-PO-INB-T57-001"),
            "MV-INB-PO-INB-T57-001"
        );
        assert_eq!(movement_number(""), "MV-");
    }

    #[test]
    fn summary_defaults_are_zero() {
        let s = ReceiptSummary::default();
        assert_eq!(s.pending_count, 0);
        assert_eq!(s.received_count, 0);
        assert_eq!(s.oldest_pending_days, 0);
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _ = create_routes();
    }
}
