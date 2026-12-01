//! 采购订单履约台账与尾量处置（T86）。
//!
//! 订单执行到后半程，四个数经常对不上：订了 500、到货 300、入库 280，剩下 220 谁去追？
//! 系统里没有任何一页把这些数摆在一起；「部分交货之后怎么收尾」也没有出口 ——
//! T70 的终止只允许一张都没收的订单，收了一部分就只能一直挂着。
//!
//! 这里做三件事：
//! 1. 台账：把 订单量 / 已到货（到货通知 arrived）/ 在途（pending）/ 已入库（采购入库流水）
//!    / 未交量 摆到一行，给出履约结论（完全交货 / 超收 / 到货未入库 / 部分交货 / 在途 /
//!    从未交货 / 已收尾）；
//! 2. 补入库：到货了却没有入库单（货压在门口），一键补建入库单，把它推进 WMS；
//! 3. 尾量结案：部分交货后剩下的尾量确实不要了，一键结案（订单置 closed，
//!    未交量记进 `short_closed_quantity`，台账显示「少交 N」），不要一直挂着。
//!
//! 口径：
//! - 已到货 = `scm.incoming_notices` 中 status='arrived' 的 total_quantity 合计；
//! - 在途 = 同一张表 status='pending' 的合计；
//! - 已入库 = `wms_inventory_movement_snapshots` 中 movement_type='purchase_in' 且
//!   引用入库单（reference_type='inbound_order'）属于该订单的数量合计 —— 收货与检验入库
//!   都写这张流水，所以两条入库路径都算进来。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

const QTY_EPSILON: f64 = 0.0005;

/// 已收尾的订单状态：不再参与履约追踪。
const SETTLED_STATUSES: [&str; 4] = ["closed", "completed", "cancelled", "rejected"];

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/fulfillment", get(fulfillment_ledger))
        .route(
            "/purchase-orders/{id}/fulfillment/close-short",
            post(close_short),
        )
        .route(
            "/purchase-orders/{id}/fulfillment/adopt-arrival",
            post(adopt_arrival),
        )
}

// ===================== 纯判定 =====================

#[must_use]
pub fn round3(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 1000.0).round() / 1000.0
}

/// 履约结论。
///
/// `settled`：订单已收尾（closed / completed / cancelled / rejected），不再追踪；
/// `over`：入库比订单还多，多半是超收或订单被改小过，要人核；
/// `complete`：已入库覆盖订单量；
/// `awaiting_inbound`：货到了但还没入库 —— 货压在门口，是最该催的一类；
/// `partial`：收了一部分，尾量还挂着；
/// `in_transit`：一张没到，但在途有货；
/// `no_delivery`：既没到货也没在途。
#[must_use]
pub fn fulfillment_state(
    status: &str,
    ordered: f64,
    received: f64,
    arrived: f64,
    pending: f64,
) -> &'static str {
    if SETTLED_STATUSES.contains(&status) {
        return "settled";
    }
    if received > ordered + QTY_EPSILON {
        return "over";
    }
    if ordered > QTY_EPSILON && received >= ordered - QTY_EPSILON {
        return "complete";
    }
    if arrived > received + QTY_EPSILON {
        return "awaiting_inbound";
    }
    if received > QTY_EPSILON {
        return "partial";
    }
    if pending > QTY_EPSILON {
        return "in_transit";
    }
    "no_delivery"
}

/// 未交量 = 订单量 - 已入库量，不足 0 记 0。
#[must_use]
pub fn remaining_quantity(ordered: f64, received: f64) -> f64 {
    let gap = ordered - received;
    if gap <= QTY_EPSILON {
        0.0
    } else {
        round3(gap)
    }
}

/// 能不能「部分交货结案」：收过货、还有尾量、且订单没被收尾过。
#[must_use]
pub fn can_close_short(status: &str, ordered: f64, received: f64) -> bool {
    !SETTLED_STATUSES.contains(&status)
        && received > QTY_EPSILON
        && ordered > QTY_EPSILON
        && remaining_quantity(ordered, received) > QTY_EPSILON
}

/// 能不能「补建入库单」：货到了、还没入库、且这张订单名下没有入库单。
#[must_use]
pub fn can_adopt_arrival(status: &str, arrived: f64, received: f64, has_inbound: bool) -> bool {
    !SETTLED_STATUSES.contains(&status) && !has_inbound && arrived > received + QTY_EPSILON
}

// ===================== 台账 =====================

#[derive(Debug, Deserialize)]
pub struct FulfillmentQuery {
    pub status: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FulfillmentRow {
    pub id: String,
    pub po_no: String,
    pub supplier_name: Option<String>,
    pub status: String,
    pub order_date: Option<String>,
    pub expected_date: Option<String>,
    pub ordered_quantity: f64,
    pub arrived_quantity: f64,
    pub pending_quantity: f64,
    pub received_quantity: f64,
    pub remaining_quantity: f64,
    pub short_closed_quantity: f64,
    pub line_count: i64,
    pub inbound_number: Option<String>,
    /// settled / over / complete / awaiting_inbound / partial / in_transit / no_delivery
    pub state: String,
    pub can_close_short: bool,
    pub can_adopt_arrival: bool,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FulfillmentSummary {
    pub total_orders: i64,
    pub complete_orders: i64,
    pub partial_orders: i64,
    pub awaiting_inbound: i64,
    pub in_transit: i64,
    pub no_delivery: i64,
    pub over_received: i64,
    pub settled_orders: i64,
    pub remaining_quantity: f64,
    pub short_closed_quantity: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FulfillmentLedger {
    pub summary: FulfillmentSummary,
    pub items: Vec<FulfillmentRow>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/purchase-orders/fulfillment",
    responses(
        (status = 200, description = "采购订单履约台账（订单量/已到货/已入库/尾量）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn fulfillment_ledger(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<FulfillmentQuery>,
) -> ApiResponse<FulfillmentLedger> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 order_fulfillment 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderRead).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let limit = params.limit.unwrap_or(100).clamp(1, 300);
    let status_filter = params
        .status
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "all")
        .map(str::to_string);

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.id::text AS id,
               po.po_no,
               (SELECT s.name FROM scm.suppliers s
                WHERE s.id = po.supplier_id AND s.deleted_at IS NULL) AS supplier_name,
               po.status,
               to_char(po.order_date, 'YYYY-MM-DD') AS order_date,
               to_char(po.expected_date, 'YYYY-MM-DD') AS expected_date,
               po.inbound_order_number AS inbound_number,
               COALESCE(po.short_closed_quantity, 0)::float8 AS short_closed_quantity,
               po.inbound_order_id IS NOT NULL AS has_inbound,
               (SELECT COUNT(*) FROM scm.purchase_order_items i
                WHERE i.order_id = po.id AND i.deleted_at IS NULL) AS line_count,
               (SELECT COALESCE(SUM(i.quantity), 0) FROM scm.purchase_order_items i
                WHERE i.order_id = po.id AND i.deleted_at IS NULL)::float8 AS ordered_quantity,
               (SELECT COALESCE(SUM(n.total_quantity), 0) FROM scm.incoming_notices n
                WHERE n.purchase_order_id = po.id AND n.deleted_at IS NULL
                  AND n.status = 'arrived')::float8 AS arrived_quantity,
               (SELECT COALESCE(SUM(n.total_quantity), 0) FROM scm.incoming_notices n
                WHERE n.purchase_order_id = po.id AND n.deleted_at IS NULL
                  AND n.status = 'pending')::float8 AS pending_quantity,
               (SELECT COALESCE(SUM(m.quantity), 0)
                FROM scm.wms_inventory_movement_snapshots m
                JOIN scm.wms_inbound_order_snapshots s ON s.id = m.reference_id
                WHERE m.movement_type = 'purchase_in'
                  AND m.reference_type = 'inbound_order'
                  AND m.deleted_at IS NULL AND s.deleted_at IS NULL
                  AND s.purchase_order_id = po.id)::float8 AS received_quantity
        FROM scm.purchase_orders po
        WHERE po.tenant_id = $1::uuid AND po.deleted_at IS NULL
          AND ($2::text IS NULL OR po.status = $2)
        ORDER BY po.order_date DESC NULLS LAST, po.po_no DESC
        LIMIT $3
        "#
    ))
    .bind(tenant)
    .bind(status_filter.as_deref())
    .bind(limit)
    .fetch_all(&mut *scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取采购订单履约台账失败: {}", e);
            return ApiResponse::server_error("读取采购订单履约台账失败");
        }
    };

    let mut out = FulfillmentLedger {
        summary: FulfillmentSummary::default(),
        items: Vec::with_capacity(rows.len()),
    };

    for row in rows {
        let status: String = row.try_get("status").unwrap_or_default();
        let ordered: f64 = row.try_get("ordered_quantity").unwrap_or(0.0);
        let arrived: f64 = row.try_get("arrived_quantity").unwrap_or(0.0);
        let pending: f64 = row.try_get("pending_quantity").unwrap_or(0.0);
        let received: f64 = row.try_get("received_quantity").unwrap_or(0.0);
        let has_inbound: bool = row.try_get("has_inbound").unwrap_or(false);
        let short_closed: f64 = row.try_get("short_closed_quantity").unwrap_or(0.0);
        let state = fulfillment_state(&status, ordered, received, arrived, pending);

        out.summary.total_orders += 1;
        match state {
            "complete" => out.summary.complete_orders += 1,
            "partial" => out.summary.partial_orders += 1,
            "awaiting_inbound" => out.summary.awaiting_inbound += 1,
            "in_transit" => out.summary.in_transit += 1,
            "no_delivery" => out.summary.no_delivery += 1,
            "over" => out.summary.over_received += 1,
            _ => out.summary.settled_orders += 1,
        }
        out.summary.remaining_quantity += remaining_quantity(ordered, received);
        out.summary.short_closed_quantity += short_closed;

        out.items.push(FulfillmentRow {
            id: row.try_get("id").unwrap_or_default(),
            po_no: row.try_get("po_no").unwrap_or_default(),
            supplier_name: row.try_get("supplier_name").ok().flatten(),
            state: state.to_string(),
            can_close_short: can_close_short(&status, ordered, received),
            can_adopt_arrival: can_adopt_arrival(&status, arrived, received, has_inbound),
            status,
            order_date: row.try_get("order_date").ok().flatten(),
            expected_date: row.try_get("expected_date").ok().flatten(),
            ordered_quantity: round3(ordered),
            arrived_quantity: round3(arrived),
            pending_quantity: round3(pending),
            received_quantity: round3(received),
            remaining_quantity: remaining_quantity(ordered, received),
            short_closed_quantity: round3(short_closed),
            line_count: row.try_get("line_count").unwrap_or(0),
            inbound_number: row.try_get("inbound_number").ok().flatten(),
        });
    }

    out.summary.remaining_quantity = round3(out.summary.remaining_quantity);
    out.summary.short_closed_quantity = round3(out.summary.short_closed_quantity);

    ApiResponse::success(out, "采购订单履约台账")
}

// ===================== 尾量结案 =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseShortResult {
    pub purchase_order_id: String,
    pub po_no: String,
    pub previous_status: String,
    pub status: String,
    pub ordered_quantity: f64,
    pub received_quantity: f64,
    pub short_closed_quantity: f64,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/purchase-orders/{id}/fulfillment/close-short",
    params(("id" = String, Path, description = "采购订单 ID")),
    responses(
        (status = 200, description = "尾量结案", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn close_short(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<CloseShortResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 order_fulfillment 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) =
        check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderWrite).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let order_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "采购订单 ID 格式不正确".to_string(),
            ))
        }
    };

    let head = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, po_no, status,
               (SELECT COALESCE(SUM(i.quantity), 0) FROM scm.purchase_order_items i
                WHERE i.order_id = scm.purchase_orders.id AND i.deleted_at IS NULL)::float8
                   AS ordered_quantity
        FROM scm.purchase_orders
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(order_id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("读取采购订单失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("读取采购订单失败".to_string()));
        }
    };

    let status: String = head.try_get("status").unwrap_or_default();
    let po_no: String = head.try_get("po_no").unwrap_or_default();
    let ordered: f64 = head.try_get("ordered_quantity").unwrap_or(0.0);

    let received = sqlx::query_scalar::<_, f64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(SUM(m.quantity), 0)::float8
        FROM scm.wms_inventory_movement_snapshots m
        JOIN scm.wms_inbound_order_snapshots s ON s.id = m.reference_id
        WHERE m.movement_type = 'purchase_in' AND m.reference_type = 'inbound_order'
          AND m.deleted_at IS NULL AND s.deleted_at IS NULL
          AND s.purchase_order_id = $1 AND s.tenant_id = $2::uuid
        "#
    ))
    .bind(order_id)
    .bind(tenant)
    .fetch_one(&mut *scope)
    .await
    .unwrap_or(0.0);

    if SETTLED_STATUSES.contains(&status.as_str()) {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "订单当前状态为 {status}，已收尾，无需结案"
        )));
    }
    if received <= QTY_EPSILON {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "该订单还没有入库数量：一张没收的订单请用「终止订单」，不要按尾量结案".to_string(),
        ));
    }
    let short = remaining_quantity(ordered, received);
    if short <= QTY_EPSILON {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "订单已全部入库，没有需要放弃的尾量".to_string(),
        ));
    }

    let now = Utc::now();
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_orders
        SET status = 'closed',
            short_closed_quantity = $2::numeric,
            closed_at = $3,
            closed_reason = $4,
            updated_at = $3
        WHERE id = $1 AND tenant_id = $5::uuid
        "#
    ))
    .bind(order_id)
    .bind(short)
    .bind(now)
    .bind(format!(
        "部分交货尾量结案：已入库 {received:.3}，放弃 {short:.3}"
    ))
    .bind(tenant)
    .execute(&mut *scope)
    .await
    {
        tracing::error!("尾量结案失败: {}", e);
        return ApiResponse::from(TopemsError::Internal("尾量结案失败".to_string()));
    }

    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        CloseShortResult {
            purchase_order_id: order_id.to_string(),
            po_no,
            previous_status: status,
            status: "closed".to_string(),
            ordered_quantity: round3(ordered),
            received_quantity: round3(received),
            short_closed_quantity: short,
        },
        "尾量已结案，订单收尾",
    )
}

// ===================== 到货未入库：补建入库单 =====================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdoptArrivalResult {
    pub purchase_order_id: String,
    pub po_no: String,
    pub inbound_order_id: String,
    pub inbound_order_number: String,
    pub created: bool,
    pub quantity: f64,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/purchase-orders/{id}/fulfillment/adopt-arrival",
    params(("id" = String, Path, description = "采购订单 ID")),
    responses(
        (status = 200, description = "按到货补建入库单", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn adopt_arrival(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<AdoptArrivalResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 order_fulfillment 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) =
        check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderWrite).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let order_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "采购订单 ID 格式不正确".to_string(),
            ))
        }
    };

    let head = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, po_no, status, supplier_id, inbound_order_id, inbound_order_number,
               (SELECT COALESCE(SUM(i.quantity), 0) FROM scm.purchase_order_items i
                WHERE i.order_id = scm.purchase_orders.id AND i.deleted_at IS NULL)::float8
                   AS ordered_quantity
        FROM scm.purchase_orders
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(order_id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("读取采购订单失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("读取采购订单失败".to_string()));
        }
    };

    let status: String = head.try_get("status").unwrap_or_default();
    let po_no: String = head.try_get("po_no").unwrap_or_default();
    let supplier_id: Option<Uuid> = head.try_get("supplier_id").ok().flatten();
    let existing_inbound: Option<Uuid> = head.try_get("inbound_order_id").ok().flatten();
    let ordered: f64 = head.try_get("ordered_quantity").unwrap_or(0.0);

    if SETTLED_STATUSES.contains(&status.as_str()) {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "订单当前状态为 {status}，已收尾，不再补建入库单"
        )));
    }

    // 已有入库单：直接返回它，不再重复建
    if let Some(inbound_id) = existing_inbound {
        let number: String = sqlx::query_scalar::<_, String>(only_own_schema_query!(
            "scm",
            "SELECT order_number FROM scm.wms_inbound_order_snapshots WHERE id = $1"
        ))
        .bind(inbound_id)
        .fetch_optional(&mut *scope)
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
        drop(scope);
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("rls commit failed: {}", e);
                return ApiResponse::server_error("提交事务失败");
            }
        }
        return ApiResponse::success(
            AdoptArrivalResult {
                purchase_order_id: order_id.to_string(),
                po_no,
                inbound_order_id: inbound_id.to_string(),
                inbound_order_number: number,
                created: false,
                quantity: round3(ordered),
            },
            "该订单已有入库单，未重复创建",
        );
    }

    let received = sqlx::query_scalar::<_, f64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(SUM(m.quantity), 0)::float8
        FROM scm.wms_inventory_movement_snapshots m
        JOIN scm.wms_inbound_order_snapshots s ON s.id = m.reference_id
        WHERE m.movement_type = 'purchase_in' AND m.reference_type = 'inbound_order'
          AND m.deleted_at IS NULL AND s.deleted_at IS NULL
          AND s.purchase_order_id = $1 AND s.tenant_id = $2::uuid
        "#
    ))
    .bind(order_id)
    .bind(tenant)
    .fetch_one(&mut *scope)
    .await
    .unwrap_or(0.0);

    let arrived = sqlx::query_scalar::<_, f64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(SUM(n.total_quantity), 0)::float8
        FROM scm.incoming_notices n
        WHERE n.purchase_order_id = $1 AND n.tenant_id = $2::uuid
          AND n.deleted_at IS NULL AND n.status = 'arrived'
        "#
    ))
    .bind(order_id)
    .bind(tenant)
    .fetch_one(&mut *scope)
    .await
    .unwrap_or(0.0);

    if arrived <= received + QTY_EPSILON {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "该订单没有「已到货未入库」的货，无需补建入库单".to_string(),
        ));
    }

    let inbound_id = Uuid::new_v4();
    let inbound_number = format!(
        "INB-{}{}",
        Utc::now().format("%Y%m%d%H%M%S"),
        &inbound_id.simple().to_string()[..4]
    );
    let now = Utc::now();

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.wms_inbound_order_snapshots
        (id, order_number, supplier_id, order_type, status, purchase_order_id,
         purchase_order_number, total_quantity, tenant_id, synced_at, created_at, updated_at)
        VALUES ($1, $2, $3, 'purchase', 'pending', $4, $5, $6::numeric, $7::uuid, $8, $8, $8)
        "#
    ))
    .bind(inbound_id)
    .bind(&inbound_number)
    .bind(supplier_id)
    .bind(order_id)
    .bind(&po_no)
    .bind(ordered)
    .bind(tenant)
    .bind(now)
    .execute(&mut *scope)
    .await
    {
        tracing::error!("补建入库单失败: {}", e);
        return ApiResponse::from(TopemsError::Internal("补建入库单失败".to_string()));
    }

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_orders
        SET inbound_order_id = $2, inbound_order_number = $3,
            is_synced_to_wms = FALSE, updated_at = $4
        WHERE id = $1 AND tenant_id = $5::uuid
        "#
    ))
    .bind(order_id)
    .bind(inbound_id)
    .bind(&inbound_number)
    .bind(now)
    .bind(tenant)
    .execute(&mut *scope)
    .await
    {
        tracing::error!("回写采购订单入库单号失败: {}", e);
        return ApiResponse::from(TopemsError::Internal(
            "回写采购订单入库单号失败".to_string(),
        ));
    }

    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        AdoptArrivalResult {
            purchase_order_id: order_id.to_string(),
            po_no,
            inbound_order_id: inbound_id.to_string(),
            inbound_order_number: inbound_number,
            created: true,
            quantity: round3(ordered),
        },
        "已按到货补建入库单",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_settled_short_circuits() {
        assert_eq!(fulfillment_state("closed", 100.0, 0.0, 0.0, 0.0), "settled");
        assert_eq!(
            fulfillment_state("completed", 100.0, 100.0, 0.0, 0.0),
            "settled"
        );
    }

    #[test]
    fn state_complete_and_over() {
        assert_eq!(
            fulfillment_state("confirmed", 100.0, 100.0, 0.0, 0.0),
            "complete"
        );
        assert_eq!(
            fulfillment_state("confirmed", 100.0, 120.0, 0.0, 0.0),
            "over"
        );
    }

    #[test]
    fn state_awaiting_inbound_beats_partial() {
        // 到了 200、入库 100：催入库比记成"部分交货"更该被看见
        assert_eq!(
            fulfillment_state("confirmed", 300.0, 100.0, 200.0, 0.0),
            "awaiting_inbound"
        );
        assert_eq!(
            fulfillment_state("confirmed", 300.0, 100.0, 100.0, 0.0),
            "partial"
        );
    }

    #[test]
    fn state_in_transit_and_no_delivery() {
        assert_eq!(
            fulfillment_state("approved", 100.0, 0.0, 0.0, 80.0),
            "in_transit"
        );
        assert_eq!(
            fulfillment_state("approved", 100.0, 0.0, 0.0, 0.0),
            "no_delivery"
        );
    }

    #[test]
    fn remaining_floors_at_zero() {
        assert_eq!(remaining_quantity(500.0, 280.0), 220.0);
        assert_eq!(remaining_quantity(500.0, 500.0), 0.0);
        assert_eq!(remaining_quantity(500.0, 620.0), 0.0);
    }

    #[test]
    fn close_short_requires_partial_delivery() {
        assert!(can_close_short("confirmed", 500.0, 280.0));
        assert!(!can_close_short("confirmed", 500.0, 0.0));
        assert!(!can_close_short("closed", 500.0, 280.0));
        assert!(!can_close_short("confirmed", 500.0, 500.0));
    }

    #[test]
    fn adopt_arrival_needs_arrival_without_inbound() {
        assert!(can_adopt_arrival("confirmed", 300.0, 100.0, false));
        assert!(!can_adopt_arrival("confirmed", 300.0, 300.0, false));
        assert!(!can_adopt_arrival("confirmed", 300.0, 100.0, true));
        assert!(!can_adopt_arrival("completed", 300.0, 100.0, false));
    }

    #[test]
    fn round3_is_stable() {
        assert_eq!(round3(0.0004), 0.0);
        assert_eq!(round3(1.23456), 1.235);
        assert_eq!(round3(f64::NAN), 0.0);
    }
}
