//! 送货预约到货闭环（T60）。
//!
//! 送货预约页早就有审批、确认到货、完成这几个按钮，但「完成」只把状态从
//! `arrived` 改成 `completed` 就结束了：不生成入库单、不写库存流水、
//! 库存数量也不会变。也就是说「货到了」这件事在系统里只是改了个字，
//! 供应链和库存两条业务线没有任何单据对得上。
//!
//! 本模块把这一段接上：
//! - `GET  /api/scm/delivery/board`                         到货看板（逾期/今日到货/准点率/近 7 天）
//! - `GET  /api/scm/delivery-appointments/{id}/receive-preview`
//!                                                          到货入库预览（采购明细/已有入库单/待关联订单）
//! - `POST /api/scm/delivery-appointments/{id}/link-order`   把预约挂到采购订单
//! - `POST /api/scm/delivery-appointments/{id}/receive`      到货入库（生成入库单 + 收货 + 库存入账）
//!
//! 收货语义（与 T58 的 `/inbound-orders/{id}/receive` 保持一致）：
//! 1. 预约 `status: approved|arrived -> completed`，回填 `actual_arrival_time`；
//! 2. 该采购订单还没有入库单时，按预约号生成一张 `INB-{预约号}` 的入库单快照，
//!    再置 `received`；已有 pending 入库单则复用；
//! 3. 写一条 `purchase_in` 库存流水（`movement_no = MV-{入库单号}`）；
//! 4. **库存快照按物料名匹配后加数量与金额** —— T58 只写流水不动快照，
//!    导致「收了货但台账数量不变」；这里把快照补上，到货后库存真的涨；
//!    匹配不到 SKU 的明细不臆造主数据，只计入 `stock_lines_skipped`；
//! 5. 回写采购订单 `status = completed` + `actual_date`。
//!
//! 口径：一律 `deleted_at IS NULL`；NUMERIC 显式 `::float8`，否则 sqlx 解码
//! 失败会被 `unwrap_or` 静默吞成 0。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::inbound_receipt::movement_number;
use super::ApiState;
use crate::shared::permission::{
    check_permission, check_scm_code, require_tenant_bind, ModulePermission,
};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/delivery/board", get(delivery_board))
        .route(
            "/delivery-appointments/{id}/receive-preview",
            get(receive_preview),
        )
        .route("/delivery-appointments/{id}/link-order", post(link_order))
        .route(
            "/delivery-appointments/{id}/receive",
            post(receive_by_appointment),
        )
}

/// 只有「已审批」和「已到货」的预约能做入库动作。
pub fn receivable_status(status: &str) -> bool {
    matches!(status, "approved" | "arrived")
}

/// 预约生成的入库单号：与预约号一一对应，方便回查。
pub fn inbound_number_for(appointment_no: &str) -> String {
    format!("INB-{}", appointment_no)
}

/// 入库前置校验：返回 `Some(原因)` 表示不能入库。
///
/// `existing_inbound` 是同一采购订单当前入库单的状态（没有则为 `None`）。
pub fn block_reason(
    status: &str,
    has_purchase_order: bool,
    has_items: bool,
    existing_inbound: Option<&str>,
) -> Option<String> {
    if !receivable_status(status) {
        return Some(format!(
            "当前状态为{}，仅已审批或已到货的预约可入库",
            status
        ));
    }
    if !has_purchase_order {
        return Some("该预约尚未关联采购订单，请先关联后再入库".to_string());
    }
    if !has_items {
        return Some("关联的采购订单没有物料明细，无法入库".to_string());
    }
    match existing_inbound {
        Some("received") => Some("该采购订单的入库单已收货，不能重复入库".to_string()),
        _ => None,
    }
}

/// 准点率：已完成的预约里，实际到货日不晚于预约日的占比（百分比，1 位小数）。
#[allow(clippy::cast_precision_loss, clippy::as_conversions)] // 计数→比率，量级远小于 2^53
pub fn on_time_rate(completed: i64, on_time: i64) -> f64 {
    if completed <= 0 {
        return 0.0;
    }
    ((on_time as f64) * 1000.0 / (completed as f64)).round() / 10.0
}

/// 近 7 天窗口（含今天）的日期，用于把「某天没有预约」也补齐成 0。
pub fn next_days(today: chrono::NaiveDate, days: i64) -> Vec<chrono::NaiveDate> {
    (0..days)
        .filter_map(|i| today.checked_add_days(chrono::Days::new(i.cast_unsigned())))
        .collect()
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DeliveryBoard {
    pub total: i64,
    pub pending_approval: i64,
    pub awaiting_arrival: i64,
    pub arrived: i64,
    pub completed: i64,
    pub overdue: i64,
    pub today_arrivals: i64,
    pub completed_this_month: i64,
    pub on_time_this_month: i64,
    pub on_time_rate: f64,
    pub suppliers: Vec<BoardSupplier>,
    pub upcoming: Vec<BoardDay>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BoardSupplier {
    pub supplier_name: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BoardDay {
    pub date: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreviewItem {
    pub line_no: i32,
    pub item_name: Option<String>,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub quantity: f64,
    pub unit_price: f64,
    pub total_price: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreviewPurchaseOrder {
    pub id: String,
    pub po_no: String,
    pub status: String,
    pub total_amount: f64,
    pub supplier_name: String,
    pub expected_date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreviewInbound {
    pub id: String,
    pub order_number: String,
    pub status: String,
    pub total_quantity: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CandidateOrder {
    pub id: String,
    pub po_no: String,
    pub status: String,
    pub total_amount: f64,
    pub supplier_name: String,
    pub expected_date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReceivePreview {
    pub appointment_no: String,
    pub status: String,
    pub delivery_date: String,
    pub supplier_name: Option<String>,
    pub destination_warehouse: Option<String>,
    pub purchase_order: Option<PreviewPurchaseOrder>,
    pub items: Vec<PreviewItem>,
    pub total_quantity: f64,
    pub existing_inbound: Option<PreviewInbound>,
    pub candidates: Vec<CandidateOrder>,
    pub can_receive: bool,
    pub block_reason: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/delivery/board",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/delivery"
)]
pub async fn delivery_board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<DeliveryBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:read", &ModulePermission::PurchaseOrderRead) {
        return e.0;
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(
        &state.db,
        &claims,
        &ModulePermission::SupplierDeliveryAppointmentRead,
    )
    .await
    {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let agg = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            count(*)::int8 AS total,
            count(*) FILTER (WHERE status = 'pending')::int8 AS pending_approval,
            count(*) FILTER (WHERE status = 'approved')::int8 AS awaiting_arrival,
            count(*) FILTER (WHERE status = 'arrived')::int8 AS arrived,
            count(*) FILTER (WHERE status = 'completed')::int8 AS completed,
            count(*) FILTER (
                WHERE status IN ('pending', 'approved') AND delivery_date < CURRENT_DATE
            )::int8 AS overdue,
            count(*) FILTER (
                WHERE status IN ('arrived', 'completed')
                  AND actual_arrival_time::date = CURRENT_DATE
            )::int8 AS today_arrivals,
            count(*) FILTER (
                WHERE status = 'completed'
                  AND updated_at >= date_trunc('month', now())
            )::int8 AS completed_this_month,
            count(*) FILTER (
                WHERE status = 'completed'
                  AND updated_at >= date_trunc('month', now())
                  AND (actual_arrival_time IS NULL OR actual_arrival_time::date <= delivery_date)
            )::int8 AS on_time_this_month
        FROM scm.supplier_delivery_appointments
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    let agg = match agg {
        Ok(r) => r,
        Err(e) => return ApiResponse::server_error(&format!("查询送货看板失败: {e}")),
    };

    let completed_this_month: i64 = agg.try_get("completed_this_month").unwrap_or(0);
    let on_time_this_month: i64 = agg.try_get("on_time_this_month").unwrap_or(0);

    let mut board = DeliveryBoard {
        total: agg.try_get("total").unwrap_or(0),
        pending_approval: agg.try_get("pending_approval").unwrap_or(0),
        awaiting_arrival: agg.try_get("awaiting_arrival").unwrap_or(0),
        arrived: agg.try_get("arrived").unwrap_or(0),
        completed: agg.try_get("completed").unwrap_or(0),
        overdue: agg.try_get("overdue").unwrap_or(0),
        today_arrivals: agg.try_get("today_arrivals").unwrap_or(0),
        completed_this_month,
        on_time_this_month,
        on_time_rate: on_time_rate(completed_this_month, on_time_this_month),
        suppliers: Vec::new(),
        upcoming: Vec::new(),
    };

    let suppliers = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(NULLIF(supplier_name, ''), '未命名供应商') AS supplier_name,
               count(*)::int8 AS cnt
        FROM scm.supplier_delivery_appointments
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        GROUP BY 1
        ORDER BY cnt DESC, 1
        LIMIT 5
        "#
    ))
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    if let Ok(rows) = suppliers {
        board.suppliers = rows
            .into_iter()
            .map(|r| BoardSupplier {
                supplier_name: r.try_get("supplier_name").unwrap_or_default(),
                count: r.try_get("cnt").unwrap_or(0),
            })
            .collect();
    }

    let upcoming = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT delivery_date::text AS d, count(*)::int8 AS cnt
        FROM scm.supplier_delivery_appointments
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND status IN ('pending', 'approved', 'arrived')
          AND delivery_date >= CURRENT_DATE
          AND delivery_date < CURRENT_DATE + 7
        GROUP BY 1
        "#
    ))
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    let mut by_day: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    if let Ok(rows) = upcoming {
        for r in rows {
            by_day.insert(
                r.try_get::<String, _>("d").unwrap_or_default(),
                r.try_get("cnt").unwrap_or(0),
            );
        }
    }
    let today = Utc::now().date_naive();
    board.upcoming = next_days(today, 7)
        .into_iter()
        .map(|d| {
            let key = d.format("%Y-%m-%d").to_string();
            BoardDay {
                count: *by_day.get(&key).unwrap_or(&0),
                date: key,
            }
        })
        .collect();

    ApiResponse::success(board, "ok")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/delivery-appointments/{id}/receive-preview",
    params(
        ("id" = uuid::Uuid, Path, description = "id"),
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/delivery"
)]
pub async fn receive_preview(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<ReceivePreview> {
    if let Err(e) = check_scm_code(&claims, "scm:read", &ModulePermission::PurchaseOrderRead) {
        return e.0;
    }

    let apt_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("预约 ID 格式不合法"),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(
        &state.db,
        &claims,
        &ModulePermission::SupplierDeliveryAppointmentRead,
    )
    .await
    {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let apt = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT appointment_no, status, supplier_id, supplier_name,
               delivery_date::text AS delivery_date, destination_warehouse,
               purchase_order_id, purchase_order_no
        FROM scm.supplier_delivery_appointments
        WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(apt_id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let apt = match apt {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("送货预约不存在"),
        Err(e) => return ApiResponse::server_error(&format!("查询送货预约失败: {e}")),
    };

    let status: String = apt.try_get("status").unwrap_or_default();
    let supplier_id: Option<Uuid> = apt.try_get("supplier_id").ok();
    let po_id: Option<Uuid> = apt.try_get("purchase_order_id").ok();

    let mut preview = ReceivePreview {
        appointment_no: apt.try_get("appointment_no").unwrap_or_default(),
        status: status.clone(),
        delivery_date: apt.try_get("delivery_date").unwrap_or_default(),
        supplier_name: apt.try_get("supplier_name").ok(),
        destination_warehouse: apt.try_get("destination_warehouse").ok(),
        purchase_order: None,
        items: Vec::new(),
        total_quantity: 0.0,
        existing_inbound: None,
        candidates: Vec::new(),
        can_receive: false,
        block_reason: None,
    };

    if let Some(po_id) = po_id {
        let po = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT po.id, po.po_no, po.status, po.total_amount::float8 AS total_amount,
                   COALESCE(s.name, '-') AS supplier_name,
                   po.expected_date::date::text AS expected_date
            FROM scm.purchase_orders po
            LEFT JOIN scm.suppliers s ON s.id = po.supplier_id AND s.deleted_at IS NULL
            WHERE po.id = $1::uuid AND po.tenant_id = $2::uuid AND po.deleted_at IS NULL
            "#
        ))
        .bind(po_id)
        .bind(tenant_bind)
        .fetch_optional(&mut **txn)
        .await;

        if let Ok(Some(r)) = po {
            preview.purchase_order = Some(PreviewPurchaseOrder {
                id: r
                    .try_get::<Uuid, _>("id")
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                po_no: r.try_get("po_no").unwrap_or_default(),
                status: r.try_get("status").unwrap_or_default(),
                total_amount: r.try_get("total_amount").unwrap_or(0.0),
                supplier_name: r.try_get("supplier_name").unwrap_or_default(),
                expected_date: r.try_get("expected_date").ok(),
            });
        }

        let items = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT line_no, item_name, specification, unit,
                   quantity::float8 AS quantity,
                   unit_price::float8 AS unit_price,
                   total_price::float8 AS total_price
            FROM scm.purchase_order_items
            WHERE order_id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
            ORDER BY line_no
            "#
        ))
        .bind(po_id)
        .bind(tenant_bind)
        .fetch_all(&mut **txn)
        .await;

        if let Ok(rows) = items {
            preview.items = rows
                .into_iter()
                .map(|r| PreviewItem {
                    line_no: r.try_get("line_no").unwrap_or(0),
                    item_name: r.try_get("item_name").ok(),
                    specification: r.try_get("specification").ok(),
                    unit: r.try_get("unit").ok(),
                    quantity: r.try_get("quantity").unwrap_or(0.0),
                    unit_price: r.try_get("unit_price").unwrap_or(0.0),
                    total_price: r.try_get("total_price").unwrap_or(0.0),
                })
                .collect();
        }
        preview.total_quantity = preview.items.iter().map(|i| i.quantity).sum();

        let inbound = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT id, order_number, status, total_quantity::float8 AS total_quantity
            FROM scm.wms_inbound_order_snapshots
            WHERE purchase_order_id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
            ORDER BY created_at DESC
            LIMIT 1
            "#
        ))
        .bind(po_id)
        .bind(tenant_bind)
        .fetch_optional(&mut **txn)
        .await;

        if let Ok(Some(r)) = inbound {
            preview.existing_inbound = Some(PreviewInbound {
                id: r
                    .try_get::<Uuid, _>("id")
                    .map(|v| v.to_string())
                    .unwrap_or_default(),
                order_number: r.try_get("order_number").unwrap_or_default(),
                status: r.try_get("status").unwrap_or_default(),
                total_quantity: r.try_get("total_quantity").unwrap_or(0.0),
            });
        }
    }

    // 未挂采购订单时，给出同供应商可选的已确认订单（没有入库单的）。
    if preview.purchase_order.is_none() {
        let candidates = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT po.id, po.po_no, po.status, po.total_amount::float8 AS total_amount,
                   COALESCE(s.name, '-') AS supplier_name,
                   po.expected_date::date::text AS expected_date
            FROM scm.purchase_orders po
            LEFT JOIN scm.suppliers s ON s.id = po.supplier_id AND s.deleted_at IS NULL
            WHERE po.tenant_id = $1::uuid
              AND po.deleted_at IS NULL
              AND po.status IN ('confirmed', 'approved')
              AND ($2::uuid IS NULL OR po.supplier_id = $2::uuid)
              AND NOT EXISTS (
                  SELECT 1 FROM scm.wms_inbound_order_snapshots i
                  WHERE i.purchase_order_id = po.id AND i.deleted_at IS NULL
              )
            ORDER BY po.order_date DESC
            LIMIT 20
            "#
        ))
        .bind(tenant_bind)
        .bind(supplier_id)
        .fetch_all(&mut **txn)
        .await;

        if let Ok(rows) = candidates {
            preview.candidates = rows
                .into_iter()
                .map(|r| CandidateOrder {
                    id: r
                        .try_get::<Uuid, _>("id")
                        .map(|v| v.to_string())
                        .unwrap_or_default(),
                    po_no: r.try_get("po_no").unwrap_or_default(),
                    status: r.try_get("status").unwrap_or_default(),
                    total_amount: r.try_get("total_amount").unwrap_or(0.0),
                    supplier_name: r.try_get("supplier_name").unwrap_or_default(),
                    expected_date: r.try_get("expected_date").ok(),
                })
                .collect();
        }
    }

    let existing_status = preview.existing_inbound.as_ref().map(|i| i.status.as_str());
    preview.block_reason = block_reason(
        &status,
        preview.purchase_order.is_some(),
        !preview.items.is_empty(),
        existing_status,
    );
    preview.can_receive = preview.block_reason.is_none();

    ApiResponse::success(preview, "ok")
}

#[derive(Debug, Clone, Deserialize)]
pub struct LinkOrderRequest {
    pub purchase_order_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LinkOrderResult {
    pub appointment_no: String,
    pub purchase_order_no: String,
    pub total_quantity: f64,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:write"])),
    path = "/delivery-appointments/{id}/link-order",
    params(
        ("id" = uuid::Uuid, Path, description = "id"),
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/delivery"
)]
pub async fn link_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::Json(req): axum::Json<LinkOrderRequest>,
) -> ApiResponse<LinkOrderResult> {
    if let Err(e) = check_scm_code(&claims, "scm:write", &ModulePermission::PurchaseOrderWrite) {
        return e.0;
    }

    let apt_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("预约 ID 格式不合法"),
    };
    let po_id = match Uuid::parse_str(&req.purchase_order_id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("采购订单 ID 格式不合法"),
    };

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(
        &state.db,
        &claims,
        &ModulePermission::SupplierDeliveryAppointmentWrite,
    )
    .await
    {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let apt = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT appointment_no, status, supplier_id
        FROM scm.supplier_delivery_appointments
        WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(apt_id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let apt = match apt {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("送货预约不存在"),
        Err(e) => return ApiResponse::server_error(&format!("查询送货预约失败: {e}")),
    };

    let apt_status: String = apt.try_get("status").unwrap_or_default();
    if !matches!(apt_status.as_str(), "pending" | "approved" | "arrived") {
        return ApiResponse::bad_request(&format!(
            "当前状态为{apt_status}，已完成或已取消的预约不能再关联订单"
        ));
    }
    let apt_supplier: Option<Uuid> = apt.try_get("supplier_id").ok();

    let po = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, po_no, status, supplier_id
        FROM scm.purchase_orders
        WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(po_id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let po = match po {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("采购订单不存在"),
        Err(e) => return ApiResponse::server_error(&format!("查询采购订单失败: {e}")),
    };

    let po_status: String = po.try_get("status").unwrap_or_default();
    if !matches!(po_status.as_str(), "confirmed" | "approved") {
        return ApiResponse::bad_request(&format!(
            "采购订单状态为{po_status}，只有已确认的订单才能挂送货预约"
        ));
    }
    let po_supplier: Option<Uuid> = po.try_get("supplier_id").ok();
    if let (Some(a), Some(p)) = (apt_supplier, po_supplier) {
        if a != p {
            return ApiResponse::bad_request("该订单不属于此预约的供应商，不能关联");
        }
    }

    let po_no: String = po.try_get("po_no").unwrap_or_default();

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_delivery_appointments
        SET purchase_order_id = $1::uuid, purchase_order_no = $2,
            updated_at = now()
        WHERE id = $3::uuid AND tenant_id = $4::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(po_id)
    .bind(&po_no)
    .bind(apt_id)
    .bind(tenant_bind)
    .execute(&mut **txn)
    .await;

    if let Err(e) = updated {
        return ApiResponse::server_error(&format!("关联采购订单失败: {e}"));
    }

    let total = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(sum(quantity), 0)::float8 AS total
        FROM scm.purchase_order_items
        WHERE order_id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(po_id)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    let total_quantity = match total {
        Ok(r) => r.try_get("total").unwrap_or(0.0),
        Err(_) => 0.0,
    };

    let out = LinkOrderResult {
        appointment_no: apt.try_get("appointment_no").unwrap_or_default(),
        purchase_order_no: po_no,
        total_quantity,
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(out, "关联采购订单成功")
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ReceiveRequest {
    pub purchase_order_id: Option<String>,
    pub warehouse_id: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReceiveResult {
    pub appointment_no: String,
    pub appointment_status: String,
    pub purchase_order_no: String,
    pub inbound_order_id: String,
    pub inbound_order_no: String,
    pub inbound_reused: bool,
    pub movement_no: String,
    pub total_quantity: f64,
    pub purchase_order_completed: bool,
    pub stock_lines_updated: i64,
    pub stock_lines_skipped: i64,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:write"])),
    path = "/delivery-appointments/{id}/receive",
    params(
        ("id" = uuid::Uuid, Path, description = "id"),
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/delivery"
)]
pub async fn receive_by_appointment(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::Json(req): axum::Json<ReceiveRequest>,
) -> ApiResponse<ReceiveResult> {
    if let Err(e) = check_scm_code(&claims, "scm:write", &ModulePermission::PurchaseOrderWrite) {
        return e.0;
    }

    let apt_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("预约 ID 格式不合法"),
    };
    let req_po_id = match req.purchase_order_id.as_deref() {
        Some(s) => match Uuid::parse_str(s) {
            Ok(v) => Some(v),
            Err(_) => return ApiResponse::bad_request("采购订单 ID 格式不合法"),
        },
        None => None,
    };
    let req_wh_id = match req.warehouse_id.as_deref() {
        Some(s) if !s.is_empty() => match Uuid::parse_str(s) {
            Ok(v) => Some(v),
            Err(_) => return ApiResponse::bad_request("仓库 ID 格式不合法"),
        },
        _ => None,
    };

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(
        &state.db,
        &claims,
        &ModulePermission::SupplierDeliveryAppointmentWrite,
    )
    .await
    {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    // 1. 预约行锁
    let apt = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, appointment_no, status, supplier_id, supplier_name,
               purchase_order_id, purchase_order_no, actual_arrival_time, remarks
        FROM scm.supplier_delivery_appointments
        WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(apt_id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let apt = match apt {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("送货预约不存在"),
        Err(e) => return ApiResponse::server_error(&format!("查询送货预约失败: {e}")),
    };

    let apt_status: String = apt.try_get("status").unwrap_or_default();
    let appointment_no: String = apt.try_get("appointment_no").unwrap_or_default();
    if !receivable_status(&apt_status) {
        return ApiResponse::bad_request(&format!(
            "当前状态为{apt_status}，仅已审批或已到货的预约可入库"
        ));
    }

    let po_id = req_po_id.or_else(|| apt.try_get::<Uuid, _>("purchase_order_id").ok());
    let po_id = match po_id {
        Some(v) => v,
        None => return ApiResponse::bad_request("该预约尚未关联采购订单，请先关联后再入库"),
    };

    // 2. 采购订单行锁
    let po = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, po_no, status, supplier_id, total_amount::float8 AS total_amount
        FROM scm.purchase_orders
        WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(po_id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let po = match po {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("采购订单不存在"),
        Err(e) => return ApiResponse::server_error(&format!("查询采购订单失败: {e}")),
    };
    let po_no: String = po.try_get("po_no").unwrap_or_default();
    let po_supplier: Option<Uuid> = po.try_get("supplier_id").ok();

    // 3. 明细
    let items = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT line_no, item_name, unit, quantity::float8 AS quantity,
               unit_price::float8 AS unit_price
        FROM scm.purchase_order_items
        WHERE order_id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
        ORDER BY line_no
        "#
    ))
    .bind(po_id)
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    let items = match items {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::server_error(&format!("查询采购明细失败: {e}")),
    };
    if items.is_empty() {
        return ApiResponse::bad_request("关联的采购订单没有物料明细，无法入库");
    }
    let total_quantity: f64 = items
        .iter()
        .map(|r| r.try_get::<f64, _>("quantity").unwrap_or(0.0))
        .sum();

    let first_name: Option<String> = items[0].try_get("item_name").ok();
    let first_unit: Option<String> = items[0].try_get("unit").ok();

    // 4. 已有入库单：received 拒绝，pending 复用
    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, order_number, status, total_quantity::float8 AS total_quantity
        FROM scm.wms_inbound_order_snapshots
        WHERE purchase_order_id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
        ORDER BY created_at DESC
        LIMIT 1
        FOR UPDATE
        "#
    ))
    .bind(po_id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(v) => v,
        Err(e) => return ApiResponse::server_error(&format!("查询入库单失败: {e}")),
    };

    let (inbound_id, inbound_no, inbound_reused) = match existing {
        Some(r) => {
            let st: String = r.try_get("status").unwrap_or_default();
            if st == "received" {
                return ApiResponse::bad_request("该采购订单的入库单已收货，不能重复入库");
            }
            if st != "pending" {
                return ApiResponse::bad_request(&format!(
                    "该采购订单已有入库单（状态{st}），无法新建收货"
                ));
            }
            (
                r.try_get::<Uuid, _>("id").unwrap_or_default(),
                r.try_get::<String, _>("order_number").unwrap_or_default(),
                true,
            )
        }
        None => {
            let order_number = inbound_number_for(&appointment_no);
            let inserted = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                INSERT INTO scm.wms_inbound_order_snapshots (
                    order_number, warehouse_id, supplier_id, order_type, status,
                    purchase_order_id, purchase_order_number, total_quantity,
                    tenant_id, synced_at, created_at, updated_at
                )
                VALUES (
                    $1, $2, $3, 'purchase', 'pending',
                    $4::uuid, $5, $6,
                    $7::uuid, now(), now(), now()
                )
                RETURNING id
                "#
            ))
            .bind(&order_number)
            .bind(req_wh_id)
            .bind(po_supplier)
            .bind(po_id)
            .bind(&po_no)
            .bind(total_quantity)
            .bind(tenant_bind)
            .fetch_optional(&mut **txn)
            .await;

            let id = match inserted {
                Ok(Some(r)) => r.try_get::<Uuid, _>("id").unwrap_or_default(),
                Ok(None) => return ApiResponse::server_error("生成入库单失败：无返回行"),
                Err(e) => return ApiResponse::server_error(&format!("生成入库单失败: {e}")),
            };
            (id, order_number, false)
        }
    };

    if inbound_reused {
        // 复用 pending 入库单时把数量对齐到明细合计，避免脏数据。
        let _ = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            UPDATE scm.wms_inbound_order_snapshots
            SET total_quantity = $1, updated_at = now()
            WHERE id = $2::uuid AND tenant_id = $3::uuid AND deleted_at IS NULL
            "#
        ))
        .bind(total_quantity)
        .bind(inbound_id)
        .bind(tenant_bind)
        .execute(&mut **txn)
        .await;
    }

    // 5. 入库单 pending -> received
    let flipped = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.wms_inbound_order_snapshots
        SET status = 'received', received_at = now(), updated_at = now()
        WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
          AND status = 'pending'
        "#
    ))
    .bind(inbound_id)
    .bind(tenant_bind)
    .execute(&mut **txn)
    .await;

    match flipped {
        Ok(r) if r.rows_affected() == 0 => {
            return ApiResponse::server_error("入库单状态已被其他操作改变，请刷新后重试")
        }
        Ok(_) => {}
        Err(e) => return ApiResponse::server_error(&format!("更新入库单失败: {e}")),
    }

    // 6. 库存流水
    let movement_no = movement_number(&inbound_no);
    let movement = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.wms_inventory_movement_snapshots (
            movement_no, movement_type, warehouse_id, item_id, item_code, item_name,
            quantity, unit, total_value, reference_type, reference_id, movement_date,
            tenant_id, synced_at, created_at
        )
        VALUES (
            $1, 'purchase_in', $2, NULL, NULL, $3,
            $4, $5, 0, 'delivery_appointment', $6, now(),
            $7::uuid, now(), now()
        )
        "#
    ))
    .bind(&movement_no)
    .bind(req_wh_id)
    .bind(&first_name)
    .bind(total_quantity)
    .bind(&first_unit)
    .bind(apt_id)
    .bind(tenant_bind)
    .execute(&mut **txn)
    .await;

    if let Err(e) = movement {
        return ApiResponse::server_error(&format!("写库存流水失败: {e}"));
    }

    // 7. 库存快照按物料名入账：找到同名 SKU 才加，找不到不臆造主数据。
    let mut stock_lines_updated = 0i64;
    let mut stock_lines_skipped = 0i64;
    for row in &items {
        let name: Option<String> = row.try_get("item_name").ok();
        let qty: f64 = row.try_get("quantity").unwrap_or(0.0);
        let price: f64 = row.try_get("unit_price").unwrap_or(0.0);
        let Some(name) = name else {
            stock_lines_skipped += 1;
            continue;
        };
        if name.trim().is_empty() {
            stock_lines_skipped += 1;
            continue;
        }

        let bumped = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            UPDATE scm.wms_inventory_snapshots
            SET quantity = quantity + $1,
                available_quantity = available_quantity + $1,
                total_value = total_value + $2,
                snapshot_date = GREATEST(snapshot_date, CURRENT_DATE),
                synced_at = now(), updated_at = now()
            WHERE id = (
                SELECT id FROM scm.wms_inventory_snapshots
                WHERE item_name = $3::text
                  AND tenant_id = $4::uuid
                  AND deleted_at IS NULL
                ORDER BY snapshot_date DESC
                LIMIT 1
            )
            "#
        ))
        .bind(qty)
        .bind(qty * price)
        .bind(&name)
        .bind(tenant_bind)
        .execute(&mut **txn)
        .await;

        match bumped {
            Ok(r) if r.rows_affected() > 0 => stock_lines_updated += 1,
            Ok(_) => stock_lines_skipped += 1,
            Err(e) => return ApiResponse::server_error(&format!("更新库存快照失败: {e}")),
        }
    }

    // 8. 采购订单闭环
    let po_updated = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_orders
        SET status = 'completed', actual_date = CURRENT_DATE,
            is_synced_to_wms = TRUE, last_sync_at = now(), updated_at = now()
        WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
          AND status IN ('confirmed', 'approved')
        "#
    ))
    .bind(po_id)
    .bind(tenant_bind)
    .execute(&mut **txn)
    .await;

    let purchase_order_completed = match po_updated {
        Ok(r) => r.rows_affected() > 0,
        Err(e) => return ApiResponse::server_error(&format!("回写采购订单失败: {e}")),
    };

    // 9. 预约闭环
    let remark_tail = req
        .remarks
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!(" | 到货入库: {}", s))
        .unwrap_or_default();

    let apt_updated = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_delivery_appointments
        SET status = 'completed',
            actual_arrival_time = COALESCE(actual_arrival_time, now()),
            purchase_order_id = $1::uuid,
            purchase_order_no = $2,
            remarks = COALESCE(remarks, '') || $3::text,
            updated_at = now()
        WHERE id = $4::uuid AND tenant_id = $5::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(po_id)
    .bind(&po_no)
    .bind(&remark_tail)
    .bind(apt_id)
    .bind(tenant_bind)
    .execute(&mut **txn)
    .await;

    if let Err(e) = apt_updated {
        return ApiResponse::server_error(&format!("更新送货预约失败: {e}"));
    }

    let out = ReceiveResult {
        appointment_no,
        appointment_status: "completed".to_string(),
        purchase_order_no: po_no,
        inbound_order_id: inbound_id.to_string(),
        inbound_order_no: inbound_no,
        inbound_reused,
        movement_no,
        total_quantity,
        purchase_order_completed,
        stock_lines_updated,
        stock_lines_skipped,
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(out, "到货入库成功")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;

    #[test]
    fn only_approved_or_arrived_can_receive() {
        assert!(receivable_status("approved"));
        assert!(receivable_status("arrived"));
        assert!(!receivable_status("pending"));
        assert!(!receivable_status("completed"));
    }

    #[test]
    fn inbound_number_derives_from_appointment_no() {
        assert_eq!(inbound_number_for("DA20261130001"), "INB-DA20261130001");
        assert_eq!(inbound_number_for(""), "INB-");
    }

    #[test]
    fn block_reason_covers_each_gate() {
        assert!(block_reason("pending", true, true, None).is_some());
        assert!(block_reason("approved", false, true, None)
            .unwrap()
            .contains("采购订单"));
        assert!(block_reason("approved", true, false, None)
            .unwrap()
            .contains("明细"));
        assert!(block_reason("approved", true, true, Some("received"))
            .unwrap()
            .contains("重复"));
        assert!(block_reason("approved", true, true, Some("pending")).is_none());
        assert!(block_reason("arrived", true, true, None).is_none());
    }

    #[test]
    fn on_time_rate_handles_zero_and_rounding() {
        assert_eq!(on_time_rate(0, 0), 0.0);
        assert_eq!(on_time_rate(3, 3), 100.0);
        assert_eq!(on_time_rate(3, 1), 33.3);
    }

    #[test]
    fn next_days_starts_today_and_has_seven_entries() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
        let days = next_days(today, 7);
        assert_eq!(days.len(), 7);
        assert_eq!(days[0], today);
        assert_eq!(days[6].day(), 6);
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _ = create_routes();
    }
}
