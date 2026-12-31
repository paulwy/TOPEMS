use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    http::HeaderMap,
    routing::{get, post, put},
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::models::outbound_order::*;
use crate::modules::audit::log_audit_event;
use crate::modules::outbound_execution_status::OutboundExecutionStatus;
use crate::modules::outbound_status::OutboundStatus;
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::publish::publish_all_after_commit;
use crate::shared::scope::{arm_short_txn, movement_no, tenant_of, wms_db, ShortTxnTimer};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::require_tenant;
use topems_shared_core::response::{ApiResponse, PaginationParams};
use topems_shared_core::TopemsError;
use topems_shared_event::event::{EventType, WmsInventoryItemShippedPayload};

#[derive(Debug, Deserialize, Serialize)]
pub struct OutboundOrderItemRequest {
    pub line_number: Option<i32>,
    pub material_code: String,
    pub material_name: String,
    pub material_type: Option<String>,
    pub specification: Option<String>,
    pub batch_number: Option<String>,
    pub lot_number: Option<String>,
    pub serial_number: Option<String>,
    pub requested_quantity: f64,
    pub unit: String,
    pub source_location_id: Option<Uuid>,
    pub unit_price: Option<rust_decimal::Decimal>,
    pub remarks: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ShipItemRequest {
    pub item_id: Uuid,
    pub shipped_quantity: f64,
    pub remarks: Option<String>,
}

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route(
            "/outbound-orders",
            get(list_outbound_orders).post(create_outbound_order),
        )
        .route(
            "/outbound-orders/{id}",
            get(get_outbound_order)
                .put(update_outbound_order)
                .delete(delete_outbound_order),
        )
        .route(
            "/outbound-orders/{id}/items",
            get(list_outbound_order_items).post(create_outbound_order_item),
        )
        .route(
            "/outbound-orders/{id}/items/{item_id}",
            put(update_outbound_order_item).delete(delete_outbound_order_item),
        )
        .route(
            "/outbound-orders/{id}/confirm",
            post(confirm_outbound_order),
        )
        .route("/outbound-orders/{id}/pick", post(pick_outbound_order))
        .route("/outbound-orders/{id}/pack", post(pack_outbound_order))
        .route("/outbound-orders/{id}/ship", post(ship_outbound_order))
        .route(
            "/outbound-orders/{id}/complete",
            post(complete_outbound_order),
        )
        .route("/outbound-orders/{id}/approval", get(get_outbound_approval))
        .route(
            "/outbound-orders/{id}/approval/start",
            post(start_outbound_approval),
        )
        .route(
            "/outbound-orders/{id}/approval/approve",
            post(approve_outbound),
        )
        .route(
            "/outbound-orders/{id}/approval/reject",
            post(reject_outbound),
        )
        .route("/outbound-orders/{id}/cancel", post(cancel_outbound_order))
}

/// 转义 LIKE 模式中的通配符：用户输入的 `%`/`_`/`\` 不该被当成通配语义
fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

/// 归一化关键字检索：trim 后为空视为不过滤，非空包成 `%...%` 并转义通配符
fn like_pattern(search: Option<&str>) -> Option<String> {
    search
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", escape_like(s)))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:outbound:read"])),
    path = "/api/wms/outbound-orders",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn list_outbound_orders(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Query(params): Query<PaginationParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let page = params.page.unwrap_or(1).max(1);
    // page_size 必须有下界：0 会变成 LIMIT 0（列表空但 total>0），负数直接语法错误
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;

    let search_pattern = like_pattern(params.search.as_deref());
    let status_filter = match params.status.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() && raw != "all" => match OutboundStatus::from_read_str(raw) {
            Ok(status) => Some(status.as_db_str()),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        _ => None,
    };
    let canonical_statuses: Vec<String> = OutboundStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let execution_statuses: Vec<String> = OutboundExecutionStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();

    let result = sqlx::query_as::<_, OutboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, organization_id as tenant_id, order_number, warehouse_id, warehouse_name,
               customer_id, customer_name, created_at as order_date, 
               expected_ship_date as expected_delivery, actual_ship_date as actual_delivery, 
               total_value as total_amount, picking_status, packing_status, shipping_status, status, notes as remarks,
               sales_order_id, sales_order_number, carrier, tracking_number,
               picked_quantity, packed_quantity, shipped_quantity::float8,
               created_by, approved_by, approved_at,
               created_at, updated_at
        FROM wms.outbound_orders
        WHERE ($1::text IS NULL OR order_number ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND status = ANY($5::text[])
          AND picking_status = ANY($6::text[])
          AND packing_status = ANY($6::text[])
          AND shipping_status = ANY($6::text[])
          AND tenant_id = $7 AND deleted_at IS NULL
        ORDER BY created_at DESC, id DESC
        LIMIT $3 OFFSET $4
        "#
    ))
    .bind(&search_pattern)
    .bind(status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(&canonical_statuses)
    .bind(&execution_statuses)
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(orders) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.outbound_orders
                WHERE ($1::text IS NULL OR order_number ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND status = ANY($3::text[])
                  AND picking_status = ANY($4::text[])
                  AND packing_status = ANY($4::text[])
                  AND shipping_status = ANY($4::text[])
                  AND tenant_id = $5 AND deleted_at IS NULL
                "#
            ))
            .bind(&search_pattern)
            .bind(status_filter)
            .bind(&canonical_statuses)
            .bind(&execution_statuses)
            .bind(tenant_id)
            .fetch_one(&mut **txn)
            .await;

            // COUNT 失败不能退化成 0：列表明明有数据却 total=0，前端分页与统计会全错
            let total = match count_result {
                Ok(total) => total,
                Err(e) => {
                    tracing::error!("统计出库订单失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "获取出库订单列表失败".to_string(),
                    ));
                }
            };

            ApiResponse::success(
                serde_json::json!({
                    "orders": orders,
                    "items": orders,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取出库订单列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取出库订单列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取出库订单列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders",
    tag = "wms",
    responses(
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn create_outbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateOutboundOrderRequest>,
) -> ApiResponse<OutboundOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let order_number = req.order_number.trim();
    if order_number.is_empty() {
        return ApiResponse::bad_request("出库单号不能为空");
    }
    let request_data = serde_json::to_value(&req).ok();
    let id = Uuid::new_v4();
    let now = Utc::now();

    // 租户绑定对齐新惯例（与 mobile sync-policy v3 同款）：超管/服务 claims 绑 SQL NULL
    // （命中 RLS 严格策略 `tenant_id IS NULL` 分支，零 uuid/NULL/污染真实租户任何连接池
    // 上下文都放行）；普通用户绑 claims.tenant_id。organization_id 为历史重复列，
    // 仍按租户值写入；org_id 取自仓库，避免 canonical 的 NOT NULL 列无绑定。
    let tenant_id: Option<Uuid> = match claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(t) => Some(t),
        None => return ApiResponse::bad_request("缺少租户上下文（超管需携带 x-tenant-id）"),
    };
    let warehouse_id = match req.warehouse_id {
        Some(v) => v,
        None => return ApiResponse::bad_request("缺少仓库"),
    };
    let org_id = {
        let mut scope = match wms_db(&state.db).scope_with(txn).await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::error!("建立 RLS 事务作用域失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("创建出库订单失败".to_string()));
            }
        };
        sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
            "wms",
            r#"SELECT org_id FROM wms.warehouses
               WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
        ))
        .bind(warehouse_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
    };
    let org_id = match org_id {
        Ok(Some(Some(v))) => v,
        Ok(Some(None)) => {
            return ApiResponse::conflict("仓库组织为空，无法创建出库订单");
        }
        Ok(None) => return ApiResponse::conflict("仓库不存在，无法创建出库订单"),
        Err(e) => {
            tracing::error!("查询仓库组织失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建出库订单失败".to_string()));
        }
    };

    let result = sqlx::query_as::<_, OutboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.outbound_orders (id, organization_id, order_number, order_type, warehouse_id,
                                        customer_id, order_date, expected_ship_date, total_value,
                                        status, picking_status, packing_status, shipping_status,
                                        notes, created_at, updated_at, tenant_id, org_id)
        VALUES ($1, $2, $3, 'sales', $4, $5, $6, CASE WHEN $7::timestamptz IS NULL THEN NULL
                    ELSE date_trunc('day', $7::timestamptz AT TIME ZONE 'Asia/Shanghai')
                         AT TIME ZONE 'Asia/Shanghai'
               END, $8, $9, $10, $10, $10, $11, $12, $13, $14, $15)
        RETURNING id, organization_id as tenant_id, order_number, warehouse_id, warehouse_name,
                  customer_id, customer_name, created_at as order_date, 
                  expected_ship_date as expected_delivery, actual_ship_date as actual_delivery, 
                  total_value as total_amount, picking_status, packing_status, shipping_status, status, notes as remarks,
                  sales_order_id, sales_order_number, carrier, tracking_number,
                  picked_quantity, packed_quantity, shipped_quantity::float8,
                  created_by, approved_by, approved_at,
                  created_at, updated_at
        "#
    ))

    .bind(id)
    .bind(tenant_id)
    .bind(order_number)
    .bind(warehouse_id)
    .bind(req.customer_id)
    .bind(req.order_date)
    .bind(req.expected_delivery)
    .bind(req.total_amount)
    .bind(OutboundStatus::DEFAULT.as_db_str())
    .bind(crate::modules::outbound_execution_status::OutboundExecutionStatus::DEFAULT.as_db_str())
    .bind(&req.remarks)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .bind(org_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(order) => (
            ApiResponse::success(order.clone(), "出库订单创建成功"),
            "success",
            None,
        ),
        Err(e) => {
            tracing::error!("创建出库订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("出库订单创建失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(order) = &result {
        serde_json::to_value(order).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "create".to_string(),
        "outbound_order".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:outbound:read"])),
    path = "/api/wms/outbound-orders/{id}",
    tag = "wms",
    responses(
        (status = 200, description = "查询成功", body = OutboundOrder, content_type = "application/json"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn get_outbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<OutboundOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let canonical_statuses: Vec<String> = OutboundStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let execution_statuses: Vec<String> = OutboundExecutionStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let result = sqlx::query_as::<_, OutboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, organization_id as tenant_id, order_number, warehouse_id, warehouse_name,
               customer_id, customer_name, created_at as order_date, 
               expected_ship_date as expected_delivery, actual_ship_date as actual_delivery, 
               total_value as total_amount, picking_status, packing_status, shipping_status, status, notes as remarks,
               sales_order_id, sales_order_number, carrier, tracking_number,
               picked_quantity, packed_quantity, shipped_quantity::float8,
               created_by, approved_by, approved_at,
               created_at, updated_at
        FROM wms.outbound_orders
        WHERE id = $1 AND status = ANY($2::text[])
          AND picking_status = ANY($3::text[])
          AND packing_status = ANY($3::text[])
          AND shipping_status = ANY($3::text[])
          AND tenant_id = $4 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(&canonical_statuses)
    .bind(&execution_statuses)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(order)) => ApiResponse::success(order, "获取出库订单成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("出库订单不存在".to_string())),
        Err(e) => {
            tracing::error!("获取出库订单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取出库订单失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}",
    tag = "wms",
    responses(
        (status = 200, description = "更新成功", body = OutboundOrder, content_type = "application/json"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn update_outbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateOutboundOrderRequest>,
) -> ApiResponse<OutboundOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let request_data = serde_json::to_value(&req).ok();
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let canonical_statuses: Vec<String> = OutboundStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let execution_statuses: Vec<String> = OutboundExecutionStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();

    let existing = sqlx::query_as::<_, OutboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, organization_id as tenant_id, order_number, warehouse_id, warehouse_name,
               customer_id, customer_name, created_at as order_date, 
               expected_ship_date as expected_delivery, actual_ship_date as actual_delivery, 
               total_value as total_amount, picking_status, packing_status, shipping_status, status, notes as remarks,
               sales_order_id, sales_order_number, carrier, tracking_number,
               picked_quantity, packed_quantity, shipped_quantity::float8,
               created_by, approved_by, approved_at,
               created_at, updated_at 
        FROM wms.outbound_orders
        WHERE id = $1 AND status = ANY($2::text[])
          AND picking_status = ANY($3::text[])
          AND packing_status = ANY($3::text[])
          AND shipping_status = ANY($3::text[])
          AND tenant_id = $4 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(&canonical_statuses)
    .bind(&execution_statuses)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(o)) => o,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("出库订单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询出库订单失败", e)),
    };

    let warehouse_id = req.warehouse_id.or(existing.warehouse_id);
    let customer_id = req.customer_id.or(existing.customer_id);
    let expected_delivery = req.expected_delivery.or(existing.expected_delivery);
    let actual_delivery = req.actual_delivery.or(existing.actual_delivery);
    let total_amount = req.total_amount.or(existing.total_amount);
    let current_status = match OutboundStatus::from_db_str(&existing.status) {
        Ok(status) => status,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let requested_status = match req.status.as_deref() {
        Some(raw) => match OutboundStatus::from_db_str(raw.trim()) {
            Ok(status) if status == current_status => status,
            Ok(_) => {
                return ApiResponse::bad_request("通用更新不允许改变出库单状态，请使用对应流转接口")
            }
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => current_status,
    };
    let status = requested_status.as_db_str().to_string();
    let previous_status = current_status.as_db_str().to_string();
    let remarks = req.remarks.or(existing.remarks);
    let now = Utc::now();

    let result = sqlx::query_as::<_, OutboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.outbound_orders SET
            warehouse_id = $2, customer_id = $3,
            expected_ship_date = CASE WHEN $4::timestamptz IS NULL THEN NULL
                    ELSE date_trunc('day', $4::timestamptz AT TIME ZONE 'Asia/Shanghai')
                         AT TIME ZONE 'Asia/Shanghai'
                END,
            actual_ship_date = CASE WHEN $5::timestamptz IS NULL THEN NULL
                    ELSE date_trunc('day', $5::timestamptz AT TIME ZONE 'Asia/Shanghai')
                         AT TIME ZONE 'Asia/Shanghai'
                END,
            total_value = $6, status = $7, notes = $8, updated_at = $9
        WHERE id = $1 AND status = $10 AND tenant_id = $11 AND deleted_at IS NULL
        RETURNING id, organization_id as tenant_id, order_number, warehouse_id, warehouse_name,
                  customer_id, customer_name, created_at as order_date, 
                  expected_ship_date as expected_delivery, actual_ship_date as actual_delivery, 
                  total_value as total_amount, picking_status, packing_status, shipping_status, status, notes as remarks,
                  sales_order_id, sales_order_number, carrier, tracking_number,
                  picked_quantity, packed_quantity, shipped_quantity::float8,
                  created_by, approved_by, approved_at,
                  created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(warehouse_id)
    .bind(customer_id)
    .bind(expected_delivery)
    .bind(actual_delivery)
    .bind(total_amount)
    .bind(&status)
    .bind(&remarks)
    .bind(now)
    .bind(&previous_status)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(order) => (
            ApiResponse::success(order.clone(), "出库订单更新成功"),
            "success",
            None,
        ),
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::conflict("出库订单状态已变化，请刷新后重试"),
            "conflict",
            None,
        ),
        Err(e) => {
            tracing::error!("更新出库订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("出库订单更新失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(order) = &result {
        serde_json::to_value(order).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "outbound_order".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}",
    tag = "wms",
    responses(
        (status = 200, description = "删除成功"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn delete_outbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    // 软删除同样要带租户谓词：缺 tenant_id 过滤等于允许跨租户删除（RLS 之外再兜一层）
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let deletable_statuses: Vec<String> = OutboundStatus::DB_VALUES
        .iter()
        .filter(|value| {
            OutboundStatus::from_db_str(value)
                .map(OutboundStatus::is_deletable)
                .unwrap_or(false)
        })
        .map(|value| (*value).to_string())
        .collect();
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"UPDATE wms.outbound_orders SET deleted_at = NOW()
           WHERE id = $1 AND status = ANY($2::text[]) AND deleted_at IS NULL
             AND ($3::uuid IS NULL OR tenant_id = $3)"#
    ))
    .bind(id)
    .bind(&deletable_statuses)
    .bind(tenant)
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success("".to_string(), "出库订单删除成功"),
                "success",
                None,
            )
        }
        // 0 行要分两种：单据不存在（404）与状态不允许删除（409，提示先取消）
        Ok(_) => {
            let exists = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"SELECT COUNT(*)::bigint FROM wms.outbound_orders
                   WHERE id = $1 AND deleted_at IS NULL
                     AND ($2::uuid IS NULL OR tenant_id = $2)"#
            ))
            .bind(id)
            .bind(tenant)
            .fetch_one(&mut **txn)
            .await;
            match exists {
                Ok(0) => (
                    ApiResponse::from(TopemsError::ResourceNotFound("出库订单不存在".to_string())),
                    "error",
                    Some("出库订单不存在".to_string()),
                ),
                Ok(_) => (
                    ApiResponse::conflict("当前状态不允许删除，请先取消出库单"),
                    "conflict",
                    Some("当前状态不允许删除".to_string()),
                ),
                Err(e) => {
                    tracing::error!("删除出库订单后核对存在性失败: {}", e);
                    (
                        ApiResponse::from(TopemsError::Internal("出库订单删除失败".to_string())),
                        "error",
                        Some(e.to_string()),
                    )
                }
            }
        }
        Err(e) => {
            tracing::error!("删除出库订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("出库订单删除失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(r) = &result {
        Some(serde_json::json!({ "rows_affected": r.rows_affected() }))
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "delete".to_string(),
        "outbound_order".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:outbound:read"])),
    path = "/api/wms/outbound-orders/{id}/items",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn list_outbound_order_items(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let result = sqlx::query(
        only_own_schema_query!("wms", r#"
        SELECT i.id, i.line_number, i.material_code, i.material_name, i.material_type, i.specification,
               i.batch_number, i.lot_number, i.serial_number,
               i.requested_quantity::float8, i.reserved_quantity::float8, i.picked_quantity::float8,
               i.packed_quantity::float8, i.shipped_quantity::float8, i.unit,
               i.source_location_id, i.source_location_code, i.source_location_name,
               i.destination_location_id, i.destination_location_code, i.destination_location_name,
               i.unit_price, i.total_value, i.picking_status, i.packing_status, i.notes as remarks,
               i.created_at, i.updated_at,
               -- 明细没有自己的 status 列：`picking_status` / `packing_status` 全仓没有写入点，
               -- 一直是 NULL，直接读出来是空值。这里按「取消 → 已发量 → 已包量 → 已拣量 →
               -- 单据所处阶段」组合出一个可展示的明细状态，取值与判定顺序见
               -- docs/database/wms-outbound-item-status.md（前端不要再各自猜）。
               CASE
                   -- 已发货的行保持发货事实：单据取消后仍显示 partial/shipped，
                   -- 否则「库存已出但明细显示已取消」会把账实不符藏起来。
                   WHEN COALESCE(i.shipped_quantity, 0) > 0
                        AND COALESCE(i.shipped_quantity, 0) >= COALESCE(i.requested_quantity, 0) THEN 'shipped'
                   WHEN COALESCE(i.shipped_quantity, 0) > 0 THEN 'partially_shipped'
                   WHEN o.status = 'cancelled' THEN 'cancelled'
                   WHEN COALESCE(i.packed_quantity, 0) > 0
                        AND COALESCE(i.packed_quantity, 0) >= COALESCE(i.requested_quantity, 0) THEN 'packed'
                   WHEN COALESCE(i.picked_quantity, 0) > 0
                        AND COALESCE(i.picked_quantity, 0) >= COALESCE(i.requested_quantity, 0) THEN 'picked'
                   WHEN COALESCE(i.picked_quantity, 0) > 0 THEN 'picking'
                   WHEN o.status = 'completed' THEN 'completed'
                   WHEN o.status = 'packing' THEN 'packing'
                   WHEN o.status = 'shipping' THEN 'packed'
                   ELSE 'pending'
               END AS status
        FROM wms.outbound_order_items i
        JOIN wms.outbound_orders o ON o.id = i.order_id
        WHERE i.order_id = $1 AND i.deleted_at IS NULL AND i.tenant_id = $2::uuid
        ORDER BY i.line_number ASC
        "#),
    )
    .bind(id)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let total: i64 = items.len() as i64;
            let shipped_count: i64 = items
                .iter()
                .filter(|r| {
                    (*r).try_get::<Option<f64>, _>("shipped_quantity")
                        .ok()
                        .flatten()
                        .unwrap_or(0.0)
                        > 0.0
                })
                .count() as i64;

            let items_json: Vec<serde_json::Value> = items
                .iter()
                .map(|row| {
                    serde_json::json!({
                        "id": row.try_get::<Option<Uuid>, _>("id").ok().flatten(),
                        "line_number": row.try_get::<Option<i32>, _>("line_number").ok().flatten(),
                        "material_code": row.try_get::<Option<String>, _>("material_code").ok().flatten(),
                        "material_name": row.try_get::<Option<String>, _>("material_name").ok().flatten(),
                        "material_type": row.try_get::<Option<String>, _>("material_type").ok(),
                        "specification": row.try_get::<Option<String>, _>("specification").ok(),
                        "batch_number": row.try_get::<Option<String>, _>("batch_number").ok(),
                        "lot_number": row.try_get::<Option<String>, _>("lot_number").ok(),
                        "serial_number": row.try_get::<Option<String>, _>("serial_number").ok(),
                        "requested_quantity": row.try_get::<Option<f64>, _>("requested_quantity").ok().flatten(),
                        "reserved_quantity": row.try_get::<Option<f64>, _>("reserved_quantity").ok().flatten(),
                        "picked_quantity": row.try_get::<Option<f64>, _>("picked_quantity").ok().flatten(),
                        "packed_quantity": row.try_get::<Option<f64>, _>("packed_quantity").ok().flatten(),
                        "shipped_quantity": row.try_get::<Option<f64>, _>("shipped_quantity").ok().flatten(),
                        "unit": row.try_get::<Option<String>, _>("unit").ok().flatten(),
                        "source_location_id": row.try_get::<Option<Uuid>, _>("source_location_id").ok().flatten(),
                        "source_location_code": row.try_get::<Option<String>, _>("source_location_code").ok(),
                        "source_location_name": row.try_get::<Option<String>, _>("source_location_name").ok(),
                        "destination_location_id": row.try_get::<Option<Uuid>, _>("destination_location_id").ok().flatten(),
                        "destination_location_code": row.try_get::<Option<String>, _>("destination_location_code").ok(),
                        "destination_location_name": row.try_get::<Option<String>, _>("destination_location_name").ok(),
                        "unit_price": row.try_get::<Option<rust_decimal::Decimal>, _>("unit_price").ok(),
                        "total_value": row.try_get::<Option<rust_decimal::Decimal>, _>("total_value").ok(),
                        "picking_status": row.try_get::<Option<String>, _>("picking_status").ok().flatten(),
                        "packing_status": row.try_get::<Option<String>, _>("packing_status").ok().flatten(),
                        "status": row.try_get::<Option<String>, _>("status").ok().flatten(),
                        "remarks": row.try_get::<Option<String>, _>("remarks").ok(),
                    })
                })
                .collect();

            ApiResponse::success(
                serde_json::json!({
                    "items": items_json,
                    "total": total,
                    "shipped_count": shipped_count,
                }),
                "获取出库订单明细成功",
            )
        }
        Err(e) => {
            tracing::error!("获取出库订单明细失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取出库订单明细失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}/items",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn create_outbound_order_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<OutboundOrderItemRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let material_code = req.material_code.trim();
    let material_name = req.material_name.trim();
    let unit = req.unit.trim();
    if material_code.is_empty() || material_name.is_empty() || unit.is_empty() {
        return ApiResponse::bad_request("物料编码、物料名称与单位不能为空");
    }
    if !req.requested_quantity.is_finite() || req.requested_quantity <= 0.0 {
        return ApiResponse::bad_request("申请数量必须为正数");
    }
    // 数量超出 Decimal 表示范围时 from_f64_retain 返回 None，此前会被静默折算成金额 0
    let quantity_decimal = match rust_decimal::Decimal::from_f64_retain(req.requested_quantity) {
        Some(v) => v,
        None => return ApiResponse::bad_request("申请数量超出可表示范围"),
    };
    let request_data = serde_json::to_value(&req).ok();
    let item_id = Uuid::new_v4();
    let now = Utc::now();
    let total_value = req.unit_price.map(|p| p * quantity_decimal);

    // 租户绑定对齐新惯例：超管→SQL NULL（公共行），普通用户→claims.tenant_id。
    // organization_id 仍写租户值；org_id 跟单头，避免 NOT NULL 列无绑定。
    let tenant_id: Option<Uuid> = match claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(t) => Some(t),
        None => return ApiResponse::bad_request("缺少租户上下文（超管需携带 x-tenant-id）"),
    };
    let order_ctx = {
        let mut scope = match wms_db(&state.db).scope_with(txn).await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::error!("建立 RLS 事务作用域失败: {}", e);
                return ApiResponse::from(TopemsError::Internal(
                    "创建出库订单明细失败".to_string(),
                ));
            }
        };
        sqlx::query_as::<_, (Uuid, String)>(only_own_schema_query!(
            "wms",
            r#"SELECT org_id, status FROM wms.outbound_orders
               WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
        ))
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
    };
    let (org_id, order_status) = match order_ctx {
        Ok(Some(v)) => v,
        Ok(None) => return ApiResponse::conflict("出库订单不存在，无法创建明细"),
        Err(e) => {
            tracing::error!("查询出库订单组织失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建出库订单明细失败".to_string()));
        }
    };
    // 已开始拣货及之后的单据不允许再加明细：否则单据金额、库存占用与实际发货口径会分裂
    if !matches!(order_status.as_str(), "created" | "confirmed") {
        return ApiResponse::conflict(&format!("出库订单当前状态不允许新增明细: {order_status}"));
    }

    let result = sqlx::query(
        only_own_schema_query!("wms", r#"
        INSERT INTO wms.outbound_order_items (id, organization_id, order_id, line_number,
                                              material_code, material_name, material_type,
                                              specification, batch_number, lot_number, serial_number,
                                              requested_quantity, unit, source_location_id, unit_price,
                                              total_value, notes, created_at, updated_at, tenant_id, org_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21)
        RETURNING id, line_number, material_code, material_name, specification, batch_number,
                  requested_quantity::float8, reserved_quantity, picked_quantity, packed_quantity, shipped_quantity::float8, unit,
                  source_location_id, source_location_code, destination_location_id, destination_location_code,
                  unit_price, total_value, picking_status, packing_status, notes as remarks,
                  created_at, updated_at
        "#),
    )

    .bind(item_id)
    .bind(tenant_id)
    .bind(id)
    .bind(req.line_number)
    .bind(material_code)
    .bind(material_name)
    .bind(&req.material_type)
    .bind(&req.specification)
    .bind(&req.batch_number)
    .bind(&req.lot_number)
    .bind(&req.serial_number)
    .bind(req.requested_quantity)
    .bind(unit)
    .bind(req.source_location_id)
    .bind(req.unit_price)
    .bind(total_value)
    .bind(&req.remarks)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .bind(org_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(item) => {
            let item_json = serde_json::json!({
                "id": item.try_get::<Option<Uuid>, _>("id").ok().flatten(),
                "line_number": item.try_get::<Option<i32>, _>("line_number").ok().flatten(),
                "material_code": item.try_get::<Option<String>, _>("material_code").ok().flatten(),
                "material_name": item.try_get::<Option<String>, _>("material_name").ok().flatten(),
                "requested_quantity": item.try_get::<Option<f64>, _>("requested_quantity").ok().flatten(),
                "unit": item.try_get::<Option<String>, _>("unit").ok().flatten(),
            });
            (
                ApiResponse::success(item_json.clone(), "出库订单明细创建成功"),
                "success",
                None,
                Some(item_json),
            )
        }
        Err(e) => {
            tracing::error!("创建出库订单明细失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("出库订单明细创建失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "create".to_string(),
        "outbound_order_item".to_string(),
        Some(item_id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}/items/{item_id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn update_outbound_order_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ShipItemRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    if !req.shipped_quantity.is_finite() || req.shipped_quantity < 0.0 {
        return ApiResponse::bad_request("发货数量必须为非负数");
    }
    // 这条接口直接改写已发数量，必须同时守住：租户、单据未结束、累计发货不超过申请量。
    // 否则它会成为绕过 /ship（库存扣减 + movement 记录）的旁路。
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let request_data = serde_json::to_value(&req).ok();
    let now = Utc::now();

    let result = sqlx::query(
        only_own_schema_query!("wms", r#"
        UPDATE wms.outbound_order_items SET
            shipped_quantity = $1, notes = $2, updated_at = $3
        WHERE order_id = $4 AND id = $5 AND deleted_at IS NULL
          AND ($6::uuid IS NULL OR tenant_id = $6)
          AND $1 <= requested_quantity
          AND EXISTS (
              SELECT 1 FROM wms.outbound_orders o
              WHERE o.id = $4 AND o.deleted_at IS NULL
                AND o.status NOT IN ('completed', 'cancelled')
                AND ($6::uuid IS NULL OR o.tenant_id = $6)
          )
        RETURNING id, line_number, material_code, material_name, specification, batch_number,
                  requested_quantity::float8, reserved_quantity, picked_quantity::float8, packed_quantity::float8, shipped_quantity::float8, unit, 
                  source_location_id, source_location_code, destination_location_id, destination_location_code,
                  unit_price, total_value, picking_status, packing_status, notes as remarks,
                  created_at, updated_at
        "#),
    )
    .bind(req.shipped_quantity)
    .bind(&req.remarks)
    .bind(now)
    .bind(id)
    .bind(item_id)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(item) => {
            let item_json = serde_json::json!({
                "id": item.try_get::<Option<Uuid>, _>("id").ok().flatten(),
                "line_number": item.try_get::<Option<i32>, _>("line_number").ok().flatten(),
                "material_code": item.try_get::<Option<String>, _>("material_code").ok().flatten(),
                "material_name": item.try_get::<Option<String>, _>("material_name").ok().flatten(),
                "shipped_quantity": item.try_get::<Option<f64>, _>("shipped_quantity").ok().flatten(),
                "unit": item.try_get::<Option<String>, _>("unit").ok().flatten(),
            });
            (
                ApiResponse::success(item_json.clone(), "出库订单明细更新成功"),
                "success",
                None,
                Some(item_json),
            )
        }
        // fetch_one 的 RowNotFound 是谓词没命中（不存在/已结束/超量），不是库故障
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::conflict("明细不存在、单据已结束或发货数量超出申请数量，更新未生效"),
            "conflict",
            None,
            None,
        ),
        Err(e) => {
            tracing::error!("更新出库订单明细失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("出库订单明细更新失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "outbound_order_item".to_string(),
        Some(item_id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}/items/{item_id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_outbound_order_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    // 明细软删除同样要带租户谓词（RLS 之外再兜一层）
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"UPDATE wms.outbound_order_items SET deleted_at = NOW()
           WHERE order_id = $1 AND id = $2 AND deleted_at IS NULL
             AND ($3::uuid IS NULL OR tenant_id = $3)"#
    ))
    .bind(id)
    .bind(item_id)
    .bind(tenant)
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success("".to_string(), "出库订单明细删除成功"),
                "success",
                None,
            )
        }
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound(
                "出库订单明细不存在".to_string(),
            )),
            "error",
            Some("出库订单明细不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除出库订单明细失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("出库订单明细删除失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(r) = &result {
        Some(serde_json::json!({ "rows_affected": r.rows_affected() }))
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "delete".to_string(),
        "outbound_order_item".to_string(),
        Some(item_id),
        None,
        None,
        None,
        None,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}/confirm",
    tag = "wms",
    responses(
        (status = 200, description = "确认成功", body = OutboundOrder, content_type = "application/json"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn confirm_outbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<OutboundOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let now = Utc::now();

    let result = sqlx::query_as::<_, OutboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.outbound_orders SET
            status = $3, updated_at = $2
        WHERE id = $1 AND status = $4
          AND picking_status = $5 AND packing_status = $5 AND shipping_status = $5
          AND tenant_id = $6 AND deleted_at IS NULL
        RETURNING id, organization_id as tenant_id, order_number, warehouse_id, warehouse_name,
                  customer_id, customer_name, created_at as order_date, 
                  expected_ship_date as expected_delivery, actual_ship_date as actual_delivery, 
                  total_value as total_amount, picking_status, packing_status, shipping_status, status, notes as remarks,
                  sales_order_id, sales_order_number, carrier, tracking_number,
                  picked_quantity, packed_quantity, shipped_quantity::float8,
                  created_by, approved_by, approved_at,
                  created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(now)
    .bind(OutboundStatus::Confirmed.as_db_str())
    .bind(OutboundStatus::Created.as_db_str())
    .bind(OutboundExecutionStatus::Pending.as_db_str())
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(order) => (
            ApiResponse::success(order.clone(), "出库订单确认成功"),
            "success",
            None,
        ),
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::conflict("出库订单状态已变化，确认未生效"),
            "conflict",
            None,
        ),
        Err(e) => {
            tracing::error!("确认出库订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("确认出库订单失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(order) = &result {
        serde_json::to_value(order).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "outbound_order".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}/pick",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn pick_outbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<OutboundOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let now = Utc::now();

    let result = sqlx::query_as::<_, OutboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.outbound_orders SET
            status = $3, picking_status = $5, picking_start_time = $2, updated_at = $2
        WHERE id = $1 AND status = $4 AND picking_status = $6
          AND tenant_id = $7 AND deleted_at IS NULL
        RETURNING id, organization_id as tenant_id, order_number, warehouse_id, warehouse_name,
                  customer_id, customer_name, created_at as order_date, 
                  expected_ship_date as expected_delivery, actual_ship_date as actual_delivery, 
                  total_value as total_amount, picking_status, packing_status, shipping_status, status, notes as remarks,
                  sales_order_id, sales_order_number, carrier, tracking_number,
                  picked_quantity, packed_quantity, shipped_quantity::float8,
                  created_by, approved_by, approved_at,
                  created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(now)
    .bind(OutboundStatus::Picking.as_db_str())
    .bind(OutboundStatus::Confirmed.as_db_str())
    .bind(OutboundExecutionStatus::InProgress.as_db_str())
    .bind(OutboundExecutionStatus::Pending.as_db_str())
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(order) => (
            ApiResponse::success(order.clone(), "开始拣货"),
            "success",
            None,
        ),
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::conflict("出库订单状态已变化，拣货未生效"),
            "conflict",
            None,
        ),
        Err(e) => {
            tracing::error!("开始拣货失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("开始拣货失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(order) = &result {
        serde_json::to_value(order).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "outbound_order".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}/pack",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn pack_outbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<OutboundOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let now = Utc::now();

    let result = sqlx::query_as::<_, OutboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.outbound_orders SET
            status = $3, picking_status = $5, picking_end_time = $2,
            packing_status = $6, packing_start_time = $2,
            shipping_status = $7, updated_at = $2
        WHERE id = $1 AND status = $4
          AND picking_status = $8 AND packing_status = $9 AND shipping_status = $7
          AND tenant_id = $10 AND deleted_at IS NULL
        RETURNING id, organization_id as tenant_id, order_number, warehouse_id, warehouse_name,
                  customer_id, customer_name, created_at as order_date, 
                  expected_ship_date as expected_delivery, actual_ship_date as actual_delivery, 
                  total_value as total_amount, picking_status, packing_status, shipping_status, status, notes as remarks,
                  sales_order_id, sales_order_number, carrier, tracking_number,
                  picked_quantity, packed_quantity, shipped_quantity::float8,
                  created_by, approved_by, approved_at,
                  created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(now)
    .bind(OutboundStatus::Packing.as_db_str())
    .bind(OutboundStatus::Picking.as_db_str())
    .bind(OutboundExecutionStatus::Completed.as_db_str())
    .bind(OutboundExecutionStatus::InProgress.as_db_str())
    .bind(OutboundExecutionStatus::Pending.as_db_str())
    .bind(OutboundExecutionStatus::InProgress.as_db_str())
    .bind(OutboundExecutionStatus::Pending.as_db_str())
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(order) => (
            ApiResponse::success(order.clone(), "开始打包"),
            "success",
            None,
        ),
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::conflict("出库订单状态已变化，打包未生效"),
            "conflict",
            None,
        ),
        Err(e) => {
            tracing::error!("开始打包失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("开始打包失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(order) = &result {
        serde_json::to_value(order).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "outbound_order".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}/ship",
    tag = "wms",
    responses(
        (status = 200, description = "发货成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn ship_outbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(items): Json<Vec<ShipItemRequest>>,
) -> ApiResponse<serde_json::Value> {
    match check_permission(&state.db, &claims, &ModulePermission::OutboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    // 空明细会把单据推进到「已发货」却没有任何库存扣减与 movement；
    // 同一明细出现两次则会对同一物料扣两遍库存。
    if items.is_empty() {
        return ApiResponse::bad_request("发货明细不能为空");
    }
    {
        let mut seen = std::collections::HashSet::with_capacity(items.len());
        for item in &items {
            if !seen.insert(item.item_id) {
                return ApiResponse::bad_request(&format!("发货明细重复: {}", item.item_id));
            }
        }
    }
    let request_data = serde_json::to_value(&items).ok();
    let now = Utc::now();

    // B 路线（DEC-WMS-B-01 窗口已开）：库存扣减并入请求事务，行锁持有期延长到请求收尾。
    // 20 线程同 SKU 压测与门禁见 docs/database/wms-b-route-bench-2026-11-30.md / pre-push 50。
    let txn_timer = ShortTxnTimer::start("outbound.ship");
    let db = wms_db(&state.db);
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("请求事务不可用");
    };
    let mut scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启出库作用域失败: {}", e);
            return ApiResponse::server_error("开启事务失败");
        }
    };
    if let Err(e) = arm_short_txn(&mut scope).await {
        tracing::error!("设置短事务 lock_timeout 失败: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::server_error("开启事务失败");
    }

    // 订单必须存在且处于可发货状态：不存在 → 404，状态不符 → 409。
    // 顺带取 warehouse_id：扣减库存必须限定在出库仓内（同 organization + 物料 + 批次
    // 在别的仓库也有库存行，不加仓库条件就会扣到别仓的货上）。
    let order_row: Option<(String, Uuid)> = match sqlx::query_as(only_own_schema_query!(
        "wms",
        r#"
        SELECT status, warehouse_id FROM wms.outbound_orders
        WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("锁定出库订单失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("出库失败");
        }
    };
    let (order_status, order_warehouse_id) = match order_row {
        Some(v) => v,
        None => {
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::ResourceNotFound("出库订单不存在".to_string()));
        }
    };
    if order_status != OutboundStatus::Shipping.as_db_str() {
        let _ = scope.rollback().await;
        return ApiResponse::conflict(&format!(
            "出库订单当前状态不允许发货（需先审批通过）: {}",
            order_status
        ));
    }

    // 发货必须覆盖全部活跃明细：只提交一部分会让单头直接进入 shipping/completed，
    // 未提交的明细 shipped_quantity 仍是 0，单据却显示整体已发货。
    {
        let active_lines = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "wms",
            "SELECT COUNT(*) FROM wms.outbound_order_items \
             WHERE order_id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(id)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await;
        match active_lines {
            Ok(total) if usize::try_from(total.max(0)).is_ok_and(|n| n == items.len()) => {}
            Ok(total) => {
                let _ = scope.rollback().await;
                return ApiResponse::bad_request(&format!(
                    "发货必须覆盖全部 {} 条明细，本次提交 {} 条",
                    total,
                    items.len()
                ));
            }
            Err(e) => {
                tracing::error!("发货校验查询明细条数失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("出库失败");
            }
        }
    }

    // 拣货批次顺序：由 WMS 设置页 /settings/picking-sequence 落到 wms.picking_policy，
    // 这里真读真用；无配置时按有效期优先（原有行为）。
    let pick_strategy: String = match sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "wms",
        "SELECT pick_strategy FROM wms.picking_policy WHERE tenant_id = $1::uuid AND deleted_at IS NULL LIMIT 1"
    ))
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v.unwrap_or_else(|| "expiry_first".to_string()),
        Err(e) => {
            tracing::error!("读取拣货顺序策略失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("读取拣货顺序策略失败");
        }
    };

    for item in &items {
        if !item.shipped_quantity.is_finite() || item.shipped_quantity <= 0.0 {
            let _ = scope.rollback().await;
            return ApiResponse::bad_request(&format!(
                "发货数量必须大于 0（明细 {}）",
                item.item_id
            ));
        }

        // 明细必须属于该单且同租户，并锁行；顺带取扣减谓词所需字段。
        let line: Option<(Uuid, String, String, Option<String>, f64, f64)> =
            match sqlx::query_as(only_own_schema_query!(
                "wms",
                r#"
                SELECT organization_id, material_code, material_name, batch_number,
                       requested_quantity::float8,
                       COALESCE(shipped_quantity, 0)::float8
                FROM wms.outbound_order_items
                WHERE id = $1 AND order_id = $2 AND tenant_id = $3 AND deleted_at IS NULL
                FOR UPDATE
                "#
            ))
            .bind(item.item_id)
            .bind(id)
            .bind(tenant)
            .fetch_optional(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("锁定出库明细失败: {}", e);
                    let _ = scope.rollback().await;
                    return ApiResponse::server_error("出库失败");
                }
            };
        let (organization_id, material_code, material_name, batch_number, requested, shipped) =
            match line {
                Some(v) => v,
                None => {
                    let _ = scope.rollback().await;
                    return ApiResponse::not_found(&format!(
                        "出库明细不存在或不属于该订单: {}",
                        item.item_id
                    ));
                }
            };

        if shipped + item.shipped_quantity > requested + f64::EPSILON {
            let _ = scope.rollback().await;
            return ApiResponse::conflict(&format!(
                "发货数量超出应收：明细 {} 应收 {} 已发 {} 本次 {}",
                item.item_id, requested, shipped, item.shipped_quantity
            ));
        }

        let line_updated = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            UPDATE wms.outbound_order_items SET
                shipped_quantity = COALESCE(shipped_quantity, 0) + $1,
                notes = COALESCE($2, notes),
                updated_at = $3
            WHERE id = $4 AND order_id = $5 AND tenant_id = $6 AND deleted_at IS NULL
            "#
        ))
        .bind(item.shipped_quantity)
        .bind(&item.remarks)
        .bind(now)
        .bind(item.item_id)
        .bind(id)
        .bind(tenant)
        .execute(&mut scope)
        .await;
        match line_updated {
            Ok(r) if r.rows_affected() == 1 => {}
            Ok(_) => {
                let _ = scope.rollback().await;
                return ApiResponse::conflict(&format!("出库明细状态已变化: {}", item.item_id));
            }
            Err(e) => {
                tracing::error!("更新出库明细失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("出库失败");
            }
        }

        // D3：一次只锁一行库存。
        // - 明细带批次时谓词强制 `batch_number = $4`，只可能命中该批次那一行；
        // - 明细无批次时按「最早到期 → created_at → id」取第一行（LIMIT 1），
        //   不再出现「同 org/material 的每个批次各扣一次」。
        // `FOR UPDATE` 在 READ COMMITTED 下会等锁并重判 `available_quantity >= $5`，
        // 因此并发扣减不会超卖。
        let stock_id: Option<Uuid> = match sqlx::query_scalar(only_own_schema_query!(
            "wms",
            r#"
            SELECT id FROM wms.inventory
            WHERE organization_id = $1
              AND warehouse_id = $7
              AND material_code = $2
              AND tenant_id = $3
              AND deleted_at IS NULL
              AND ($4::varchar IS NULL OR batch_number = $4::varchar)
              AND available_quantity >= $5
            ORDER BY
                (CASE WHEN $6::text IN ('fifo', 'lifo') THEN NULL ELSE expiry_date END) NULLS LAST,
                (CASE WHEN $6::text = 'lifo' THEN created_at END) DESC,
                created_at ASC,
                id
            LIMIT 1
            FOR UPDATE
            "#
        ))
        .bind(organization_id)
        .bind(&material_code)
        .bind(tenant)
        .bind(batch_number.as_deref())
        .bind(item.shipped_quantity)
        .bind(&pick_strategy)
        .bind(order_warehouse_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("锁定库存行失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("出库扣减库存失败");
            }
        };
        let stock_id = match stock_id {
            Some(v) => v,
            None => {
                tracing::warn!(
                    "出库发货可用库存不足: item_id={}, material_code={}, batch={:?}, 需扣减={}",
                    item.item_id,
                    material_code,
                    batch_number,
                    item.shipped_quantity
                );
                let _ = scope.rollback().await;
                return ApiResponse::from(TopemsError::BusinessLogic(format!(
                    "可用库存不足，无法出库（明细 {}，需 {}）",
                    item.item_id, item.shipped_quantity
                )));
            }
        };

        let deduct = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            UPDATE wms.inventory SET
                quantity = quantity - $2,
                available_quantity = available_quantity - $2,
                updated_at = $3
            WHERE id = $1 AND tenant_id = $4 AND deleted_at IS NULL AND available_quantity >= $2
            "#
        ))
        .bind(stock_id)
        .bind(item.shipped_quantity)
        .bind(now)
        .bind(tenant)
        .execute(&mut scope)
        .await;
        match deduct {
            Ok(r) if r.rows_affected() == 1 => {}
            Ok(_) => {
                // 已锁行且已校验可用量，仍 0 行说明不变量被破坏，按 500 处理。
                tracing::error!(
                    "出库扣减 0 行（已锁定库存行）: stock_id={} item_id={}",
                    stock_id,
                    item.item_id
                );
                let _ = scope.rollback().await;
                return ApiResponse::server_error("出库扣减库存失败");
            }
            Err(e) => {
                tracing::error!("出库扣减库存失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("出库扣减库存失败");
            }
        }

        // V19.8: 出库发货时同步写入 inventory_movements（失败即回滚）
        let movement_no = movement_no(now);
        let movement_id = Uuid::new_v4();
        let movement = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            INSERT INTO wms.inventory_movements (
                id, movement_no, tenant_id, movement_type, reference_id, reference_type,
                material_id, material_code, material_name, quantity,
                from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
                status, performed_at, notes, created_at, updated_at
            )
            SELECT
                $1, $2, $3, 'outbound', $4, 'outbound_order',
                NULL, $5, $6, $7,
                oo.source_location_id, NULL, o.warehouse_id, NULL,
                'completed', $8, $9, $8, $8
            FROM wms.outbound_order_items oo
            JOIN wms.outbound_orders o ON oo.order_id = o.id
            WHERE oo.id = $10 AND oo.tenant_id = $3
            "#
        ))
        .bind(movement_id)
        .bind(&movement_no)
        .bind(tenant)
        .bind(id.to_string())
        .bind(&material_code)
        .bind(&material_name)
        .bind(item.shipped_quantity)
        .bind(now)
        .bind(format!("出库发货：订单 {}", id))
        .bind(item.item_id)
        .execute(&mut scope)
        .await;
        match movement {
            Ok(r) if r.rows_affected() == 1 => {}
            Ok(_) => {
                tracing::error!("出库 movement 写入 0 行: item_id={}", item.item_id);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("出库移动记录写入失败");
            }
            Err(e) => {
                tracing::error!("出库 movement 写入失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("出库移动记录写入失败");
            }
        }
    }

    let status_updated = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.outbound_orders SET
            status = $4, picking_status = $5, packing_status = $6,
            packing_end_time = $1::timestamptz, shipping_status = $7,
            actual_ship_date = date_trunc('day', $1::timestamptz AT TIME ZONE 'Asia/Shanghai')
                               AT TIME ZONE 'Asia/Shanghai',
            picked_quantity = COALESCE((
                SELECT SUM(oi.picked_quantity) FROM wms.outbound_order_items oi
                WHERE oi.order_id = outbound_orders.id AND oi.tenant_id = $3 AND oi.deleted_at IS NULL
            ), 0)::int,
            packed_quantity = COALESCE((
                SELECT SUM(oi.packed_quantity) FROM wms.outbound_order_items oi
                WHERE oi.order_id = outbound_orders.id AND oi.tenant_id = $3 AND oi.deleted_at IS NULL
            ), 0)::int,
            -- 单据级已发数量由明细汇总，此前该列从不回写，列表/详情永远显示 0
            shipped_quantity = COALESCE((
                SELECT SUM(oi.shipped_quantity) FROM wms.outbound_order_items oi
                WHERE oi.order_id = outbound_orders.id AND oi.tenant_id = $3 AND oi.deleted_at IS NULL
            ), 0),
            updated_at = $1::timestamptz
        WHERE id = $2 AND tenant_id = $3 AND deleted_at IS NULL
          AND status = $4
          AND picking_status = $5 AND packing_status = $6 AND shipping_status = $7
        "#
    ))
    .bind(now)
    .bind(id)
    .bind(tenant)
    .bind(OutboundStatus::Shipping.as_db_str())
    .bind(OutboundExecutionStatus::Completed.as_db_str())
    .bind(OutboundExecutionStatus::Completed.as_db_str())
    .bind(OutboundExecutionStatus::InProgress.as_db_str())
    .execute(&mut scope)
    .await;
    match status_updated {
        Ok(r) if r.rows_affected() == 1 => {}
        Ok(_) => {
            let _ = scope.rollback().await;
            return ApiResponse::conflict("出库订单状态已变化，发货未生效");
        }
        Err(e) => {
            tracing::error!("更新出库订单状态失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("出库失败");
        }
    }

    // B 路线：提交归请求中间件（2xx 才落库，非 2xx 统一回滚），这里只结束写入作用域。
    drop(scope);
    txn_timer.finish();

    // 回读与写入同一请求事务：读自己刚写未提交的行，不再有「提交后空窗」。
    let mut read_scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启出库回读作用域失败: {}", e);
            return ApiResponse::server_error("出库失败");
        }
    };

    let order_result = sqlx::query_as::<_, OutboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, organization_id as tenant_id, order_number, warehouse_id, warehouse_name,
               customer_id, customer_name, created_at as order_date, 
               expected_ship_date as expected_delivery, actual_ship_date as actual_delivery, 
               total_value as total_amount, picking_status, packing_status, shipping_status, status, notes as remarks,
               sales_order_id, sales_order_number, carrier, tracking_number,
               picked_quantity, packed_quantity, shipped_quantity::float8,
               created_by, approved_by, approved_at,
               created_at, updated_at
        FROM wms.outbound_orders WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_one(&mut read_scope)
    .await;

    let (response, status_str, error_msg, response_data) = match order_result {
        Ok(order) => {
            // P3 事件驱动规范化：出库发货完成后按发货明细逐条发布 WmsInventoryItemShipped 事件，
            // 通知 SCM（销售履约）/Finance（成本结转）。
            // P1-9 修复：数量与物料以发货明细为准，禁止用订单金额(total_value/total_amount)填充；
            // payload 本身为库存项(item)级契约，逐条发射使下游按物料对账/周转统计可用。
            if let Some(ref publisher) = state.event_publisher {
                // 查询本次发货明细的真实物料字段。outbound_order_items 无 material_id 列，
                // 与既有 wms.inventory_movements 写入保持一致，material_id 置 None。
                let line_ids: Vec<Uuid> = items.iter().map(|i| i.item_id).collect();
                let line_rows = sqlx::query(only_own_schema_query!(
                    "wms",
                    r#"
                    SELECT id, material_code, material_name, unit
                    FROM wms.outbound_order_items
                    WHERE order_id = $1 AND id = ANY($2) AND tenant_id = $3 AND deleted_at IS NULL
                    "#
                ))
                .bind(id)
                .bind(&line_ids)
                .bind(tenant)
                .fetch_all(&mut read_scope)
                .await;

                let mut lines_by_id: std::collections::HashMap<Uuid, (String, String, String)> =
                    std::collections::HashMap::new();
                if let Ok(rows) = line_rows {
                    for row in rows {
                        let line_id: Uuid = row
                            .try_get::<Option<Uuid>, _>("id")
                            .ok()
                            .flatten()
                            .unwrap_or_default();
                        if line_id.is_nil() {
                            continue;
                        }
                        let material_code: String = row
                            .try_get::<Option<String>, _>("material_code")
                            .ok()
                            .flatten()
                            .unwrap_or_default();
                        let material_name: String = row
                            .try_get::<Option<String>, _>("material_name")
                            .ok()
                            .flatten()
                            .unwrap_or_default();
                        let unit: String = row
                            .try_get::<Option<String>, _>("unit")
                            .ok()
                            .flatten()
                            .unwrap_or_default();
                        lines_by_id.insert(line_id, (material_code, material_name, unit));
                    }
                }

                // 与请求中的发货数量配对：每条明细一个事件（真实数量 + 真实物料）。
                let events: Vec<(String, String, String, f64)> = items
                    .iter()
                    .filter_map(|req| {
                        let (code, name, unit) = lines_by_id.get(&req.item_id)?;
                        Some((
                            code.clone(),
                            name.clone(),
                            unit.clone(),
                            req.shipped_quantity,
                        ))
                    })
                    .collect();

                // B 路线：写已并入请求事务（提交在 handler 返回之后），事件改挂提交后发布。
                let outbound_id = order.id;
                let outbound_no = order.order_number.clone();
                let warehouse_id = order.warehouse_id;
                let customer_id = order.customer_id;
                let tenant_id = Some(order.tenant_id);
                let reference_order_id = Some(order.id);
                let shipped_at_val = order.actual_delivery.or_else(|| Some(Utc::now()));
                let payloads: Vec<WmsInventoryItemShippedPayload> = events
                    .into_iter()
                    .map(|(material_code, material_name, unit, quantity)| {
                        WmsInventoryItemShippedPayload {
                            outbound_id,
                            outbound_no: outbound_no.clone(),
                            warehouse_id,
                            warehouse_name: None,
                            material_id: None,
                            material_code,
                            material_name,
                            quantity,
                            unit: Some(unit),
                            reference_order_id,
                            reference_order_no: None,
                            customer_id,
                            customer_name: None,
                            shipped_by: None,
                            shipped_at: shipped_at_val,
                            tenant_id,
                        }
                    })
                    .collect();
                publish_all_after_commit(publisher, EventType::WmsInventoryItemShipped, payloads)
                    .await;
            }

            let order_json = serde_json::to_value(order.clone()).ok();
            (
                ApiResponse::success(
                    serde_json::json!({ "order": order, "message": "出库完成" }),
                    "出库成功",
                ),
                "success",
                None,
                order_json,
            )
        }
        Err(e) => {
            tracing::error!("获取出库订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("出库失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "outbound_order".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}/complete",
    tag = "wms",
    responses(
        (status = 200, description = "完成成功", body = OutboundOrder, content_type = "application/json"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn complete_outbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<OutboundOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let now = Utc::now();

    // 完成不能替发货兜底：必须先真实发货（扣库存、写明细实发量）。
    // 此前从 shipping 直接 /complete 就能把单子关掉，库存一点没动，且没有任何拦截。
    let pending_lines = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "wms",
        "SELECT COUNT(*) FROM wms.outbound_order_items \
         WHERE order_id = $1 AND tenant_id = $2 AND deleted_at IS NULL \
           AND COALESCE(shipped_quantity, 0) < requested_quantity"
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    match pending_lines {
        Ok(0) => {}
        Ok(pending) => {
            return ApiResponse::conflict(&format!(
                "还有 {} 条明细未发货，请先发货再完成出库单",
                pending
            ));
        }
        Err(e) => {
            tracing::error!("完成出库单前校验明细发货情况失败: {}", e);
            return ApiResponse::server_error("完成出库单失败");
        }
    }

    let result = sqlx::query_as::<_, OutboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.outbound_orders SET
            status = $3, shipping_status = $5, delivery_date = $2::date, updated_at = $2::timestamptz
        WHERE id = $1 AND status = $4 AND shipping_status = $6
          AND tenant_id = $7 AND deleted_at IS NULL
        RETURNING id, organization_id as tenant_id, order_number, warehouse_id, warehouse_name,
                  customer_id, customer_name, created_at as order_date, 
                  expected_ship_date as expected_delivery, actual_ship_date as actual_delivery, 
                  total_value as total_amount, picking_status, packing_status, shipping_status, status, notes as remarks,
                  sales_order_id, sales_order_number, carrier, tracking_number,
                  picked_quantity, packed_quantity, shipped_quantity::float8,
                  created_by, approved_by, approved_at,
                  created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(now)
    .bind(OutboundStatus::Completed.as_db_str())
    .bind(OutboundStatus::Shipping.as_db_str())
    .bind(OutboundExecutionStatus::Completed.as_db_str())
    .bind(OutboundExecutionStatus::InProgress.as_db_str())
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(order) => (
            ApiResponse::success(order.clone(), "出库订单完成"),
            "success",
            None,
        ),
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::conflict("出库订单状态已变化，完成未生效"),
            "conflict",
            None,
        ),
        Err(e) => {
            tracing::error!("完成出库订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("完成出库订单失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(order) = &result {
        serde_json::to_value(order).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "outbound_order".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[derive(Debug, serde::Deserialize, ToSchema)]
pub struct ApprovalRequest {
    pub operator: String,
    pub comment: Option<String>,
}

#[derive(Debug, serde::Serialize, ToSchema)]
pub struct OutboundApprovalState {
    pub order_id: Uuid,
    /// none（未提交/已终结）| pending（已提交待审批）
    pub approval_state: String,
    /// 最近一次提交审批的操作人（approval_state=pending 时有值）
    pub submitted_by: Option<String>,
    /// 最近一次提交审批的时间（迁移 20261230052025 之前的历史事件为 NULL）
    pub submitted_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// 「审批中」的判定结果：谁在什么时候提交的
struct PendingApproval {
    submitted_by: Option<String>,
    submitted_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// 判定出库单是否处于「审批中」。
///
/// 取该单据**最近一条**审批事件（`created_at DESC NULLS LAST`）：
/// 最后一条是 `start_approval` 即为待审批。与状态机自洽——通过/驳回都会让单据
/// 离开 packing（分别去 shipping / picking），所以「状态不是 packing」时一律
/// 视为无待审批，避免残留事件造成假阳性。
///
/// `created_at` 由迁移 `20261230052025` 补入，该迁移之前的历史事件为 NULL，
/// 因此排序必须 `NULLS LAST`；历史 NULL 行的相对顺序不可知，取到的操作人可能是
/// 其中任意一条，仅用于展示。
async fn outbound_pending_approval(
    txn: &mut sqlx::PgConnection,
    tenant_id: Uuid,
    id: Uuid,
    current_status: &str,
) -> Result<Option<PendingApproval>, sqlx::Error> {
    if current_status != OutboundStatus::Packing.as_db_str() {
        return Ok(None);
    }
    let row = sqlx::query(only_own_schema_query!(
        "wms",
        r#"SELECT action, operator, created_at
             FROM wms.wms_approval_events
            WHERE tenant_id = $1 AND entity_type = 'outbound_order' AND entity_id = $2
              AND action IN ('start_approval', 'approve', 'reject')
            ORDER BY created_at DESC NULLS LAST, id DESC
            LIMIT 1"#
    ))
    .bind(tenant_id)
    .bind(id)
    .fetch_optional(&mut *txn)
    .await?;

    Ok(match row {
        Some(r) => {
            let action: Option<String> = r.get("action");
            if action.as_deref() == Some("start_approval") {
                Some(PendingApproval {
                    submitted_by: r.get("operator"),
                    submitted_at: r.get("created_at"),
                })
            } else {
                None
            }
        }
        None => None,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:outbound:read"])),
    path = "/api/wms/outbound-orders/{id}/approval",
    tag = "WMS - Outbound",
    responses(
        (status = 200, description = "OK"),
        (status = 404, description = "出库单不存在"),
    ),
)]
pub async fn get_outbound_approval(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<OutboundApprovalState> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let current = sqlx::query(only_own_schema_query!(
        "wms",
        "SELECT status FROM wms.outbound_orders WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2"
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    let current_status = match current {
        Ok(Some(row)) => row.get::<Option<String>, _>("status").unwrap_or_default(),
        Ok(None) => return ApiResponse::not_found("出库单不存在"),
        Err(e) => {
            tracing::error!("查询出库单审批状态失败: {}", e);
            return ApiResponse::server_error("查询审批状态失败");
        }
    };

    match outbound_pending_approval(&mut **txn, tenant_id, id, &current_status).await {
        Ok(pending) => {
            let approval_state = if pending.is_some() { "pending" } else { "none" };
            ApiResponse::success(
                OutboundApprovalState {
                    order_id: id,
                    approval_state: approval_state.to_string(),
                    submitted_by: pending.as_ref().and_then(|p| p.submitted_by.clone()),
                    submitted_at: pending.and_then(|p| p.submitted_at),
                },
                "OK",
            )
        }
        Err(e) => {
            tracing::error!("查询出库单审批事件失败: {}", e);
            ApiResponse::server_error("查询审批状态失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}/approval/start",
    tag = "WMS - Outbound",
    request_body = ApprovalRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn start_outbound_approval(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    // 提交审批是业务操作（与 utoipa 声明的 wms:outbound:write 一致），
    // 之前要求 OutboundApprove（= wms:admin），仓管员点「提交审批」必 403
    match check_permission(&state.db, &claims, &ModulePermission::OutboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let current = sqlx::query(
        only_own_schema_query!("wms", "SELECT status FROM wms.outbound_orders WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2"),
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    match current {
        Ok(Some(row)) => {
            let current_status = row.get::<Option<String>, _>("status").unwrap_or_default();
            if !crate::shared::fsm::outbound_order_requires_approval(&current_status, "shipping") {
                return ApiResponse::bad_request("当前状态无需审批");
            }
            // 重复提交会让审批人看到多条待办、也会把「最近一条事件」判定搞乱，直接拒掉
            match outbound_pending_approval(&mut **txn, tenant_id, id, &current_status).await {
                Ok(Some(_)) => {
                    return ApiResponse::conflict("该出库单已在审批中，请等待审批结果");
                }
                Ok(None) => {}
                Err(e) => {
                    tracing::error!("查询出库单审批状态失败: {}", e);
                    return ApiResponse::server_error("提交审批失败");
                }
            }
            // 审批状态完全由审批事件派生，事件写不进去就不能报成功，否则单据再也无法审批
            if let Err(e) = crate::models::audit_log::log_approval_event(
                &mut **txn,
                &tenant_id.to_string(),
                "outbound_order",
                &id.to_string(),
                "start_approval",
                &req.operator,
                &current_status,
                "shipping",
                req.comment.as_deref(),
            )
            .await
            {
                tracing::error!("写审批事件失败: {}", e);
                return ApiResponse::server_error("提交审批失败");
            }
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(
                serde_json::json!({"status": current_status, "approval_state": "pending"}),
                "审批启动成功",
            )
        }
        Ok(None) => ApiResponse::not_found("出库单不存在"),
        // 查询失败是库故障，不能伪装成「单据不存在」
        Err(e) => {
            tracing::error!("查询出库单状态失败: {}", e);
            ApiResponse::server_error("查询出库单状态失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}/approval/approve",
    tag = "WMS - Outbound",
    request_body = ApprovalRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn approve_outbound(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundApprove).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let current = sqlx::query(
        only_own_schema_query!("wms", "SELECT status FROM wms.outbound_orders WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2"),
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    match current {
        Ok(Some(row)) => {
            let current_status = row.get::<Option<String>, _>("status").unwrap_or_default();
            if crate::shared::fsm::outbound_order_requires_approval(&current_status, "shipping")
                && crate::shared::fsm::outbound_order_can_transition(&current_status, "shipping")
                    .is_err()
            {
                return ApiResponse::bad_request("当前状态不允许审批通过");
            }
            // 审批通过必须以「已提交审批」为前提，否则 packing 可直接跳过提审进 shipping，
            // 审批环节形同虚设
            match outbound_pending_approval(&mut **txn, tenant_id, id, &current_status).await {
                Ok(None) => {
                    return ApiResponse::conflict("该出库单当前不在审批中，无法审批通过");
                }
                Ok(Some(_)) => {}
                Err(e) => {
                    tracing::error!("查询出库单审批状态失败: {}", e);
                    return ApiResponse::server_error("审批失败");
                }
            }
            let result = sqlx::query(only_own_schema_query!(
                "wms",
                r#"UPDATE wms.outbound_orders SET
                           status = $3, packing_status = $4, packing_end_time = NOW(),
                           shipping_status = $5, updated_at = NOW()
                       WHERE id = $1 AND tenant_id = $2 AND status = $6
                         AND picking_status = $8 AND packing_status = $7
                         AND deleted_at IS NULL
                       RETURNING *"#
            ))
            .bind(id)
            .bind(tenant_id)
            .bind(OutboundStatus::Shipping.as_db_str())
            .bind(OutboundExecutionStatus::Completed.as_db_str())
            .bind(OutboundExecutionStatus::InProgress.as_db_str())
            .bind(OutboundStatus::Packing.as_db_str())
            .bind(OutboundExecutionStatus::InProgress.as_db_str())
            .bind(OutboundExecutionStatus::Completed.as_db_str())
            .fetch_optional(&mut **txn)
            .await;
            match result {
                Ok(Some(_r)) => {
                    if let Err(e) = crate::models::audit_log::log_approval_event(
                        &mut **txn,
                        &tenant_id.to_string(),
                        "outbound_order",
                        &id.to_string(),
                        "approve",
                        &req.operator,
                        &current_status,
                        "shipping",
                        req.comment.as_deref(),
                    )
                    .await
                    {
                        tracing::warn!("审计日志写入失败: {}", e);
                    }
                    if let Some(t) = guard.take() {
                        if let Err(e) = t.commit().await {
                            tracing::error!("事务提交失败: {}", e);
                            return ApiResponse::server_error("事务提交失败");
                        }
                    }
                    ApiResponse::success(
                        serde_json::json!({"id": id, "status": "shipping"}),
                        "审批通过",
                    )
                }
                Ok(_) => ApiResponse::conflict("出库订单状态已变化，审批通过未生效"),
                Err(e) => {
                    tracing::error!("审批出库单失败: {}", e);
                    ApiResponse::server_error("审批失败")
                }
            }
        }
        Ok(None) => ApiResponse::not_found("出库单不存在"),
        // 查询失败是库故障，不能伪装成「单据不存在」
        Err(e) => {
            tracing::error!("查询出库单状态失败: {}", e);
            ApiResponse::server_error("查询出库单状态失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}/approval/reject",
    tag = "WMS - Outbound",
    request_body = ApprovalRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn reject_outbound(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundApprove).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let current = sqlx::query(
        only_own_schema_query!("wms", "SELECT status FROM wms.outbound_orders WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2"),
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    match current {
        Ok(Some(row)) => {
            let current_status = row.get::<Option<String>, _>("status").unwrap_or_default();
            if crate::shared::fsm::outbound_order_can_transition(&current_status, "picking")
                .is_err()
            {
                return ApiResponse::bad_request("当前状态不允许驳回回流");
            }
            // 驳回同样以「审批中」为前提：没有提审就没有可驳的单据
            match outbound_pending_approval(&mut **txn, tenant_id, id, &current_status).await {
                Ok(None) => {
                    return ApiResponse::conflict("该出库单当前不在审批中，无法驳回");
                }
                Ok(Some(_)) => {}
                Err(e) => {
                    tracing::error!("查询出库单审批状态失败: {}", e);
                    return ApiResponse::server_error("驳回失败");
                }
            }
            let result = sqlx::query(only_own_schema_query!(
                "wms",
                r#"UPDATE wms.outbound_orders SET
                           status = $3, picking_status = $4, packing_status = $5,
                           packing_end_time = NULL, shipping_status = $6, updated_at = NOW()
                       WHERE id = $1 AND tenant_id = $2 AND status = $7
                         AND picking_status = $8 AND packing_status = $9
                         AND deleted_at IS NULL
                       RETURNING *"#
            ))
            .bind(id)
            .bind(tenant_id)
            .bind(OutboundStatus::Picking.as_db_str())
            .bind(OutboundExecutionStatus::InProgress.as_db_str())
            .bind(OutboundExecutionStatus::Pending.as_db_str())
            .bind(OutboundExecutionStatus::Pending.as_db_str())
            .bind(OutboundStatus::Packing.as_db_str())
            .bind(OutboundExecutionStatus::Completed.as_db_str())
            .bind(OutboundExecutionStatus::InProgress.as_db_str())
            .fetch_optional(&mut **txn)
            .await;
            match result {
                Ok(Some(_r)) => {
                    if let Err(e) = crate::models::audit_log::log_approval_event(
                        &mut **txn,
                        &tenant_id.to_string(),
                        "outbound_order",
                        &id.to_string(),
                        "reject",
                        &req.operator,
                        &current_status,
                        "picking",
                        req.comment.as_deref(),
                    )
                    .await
                    {
                        tracing::warn!("审计日志写入失败: {}", e);
                    }
                    if let Some(t) = guard.take() {
                        if let Err(e) = t.commit().await {
                            tracing::error!("事务提交失败: {}", e);
                            return ApiResponse::server_error("事务提交失败");
                        }
                    }
                    ApiResponse::success(
                        serde_json::json!({"id": id, "status": "picking"}),
                        "审批驳回，回流至 picking",
                    )
                }
                Ok(_) => ApiResponse::conflict("出库订单状态已变化，驳回未生效"),
                Err(e) => {
                    tracing::error!("驳回收料单失败: {}", e);
                    ApiResponse::server_error("驳回失败")
                }
            }
        }
        Ok(None) => ApiResponse::not_found("出库单不存在"),
        // 查询失败是库故障，不能伪装成「单据不存在」
        Err(e) => {
            tracing::error!("查询出库单状态失败: {}", e);
            ApiResponse::server_error("查询出库单状态失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:outbound:write"])),
    path = "/api/wms/outbound-orders/{id}/cancel",
    tag = "WMS - Outbound",
    responses(
        (status = 200, description = "取消成功"),
        (status = 404, description = "出库单不存在"),
        (status = 409, description = "当前状态不允许取消")
    )
)]
/// 取消出库单。
///
/// 前端「取消」按钮此前调的是通用更新（`PUT /outbound-orders/{id}` 带 `status`），
/// 而通用更新明确拒绝改状态，所以取消必然 400，且全仓没有其它取消出库单的入口。
/// 允许的起始状态由出库 FSM 派生（能转到 cancelled 的那些），不在这里硬编码。
pub async fn cancel_outbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::OutboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    // 先取当前状态：用来判是否可取消，也用来把 status_from 记对（取消后就只剩 cancelled 了）
    let current = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "wms",
        "SELECT status FROM wms.outbound_orders \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    let current_status = match current {
        Ok(Some(status)) => status,
        Ok(None) => return ApiResponse::not_found("出库单不存在"),
        Err(e) => {
            tracing::error!("查询出库单状态失败: {}", e);
            return ApiResponse::server_error("取消出库单失败");
        }
    };

    let cancellable_now = OutboundStatus::from_db_str(&current_status)
        .map(|status| status.can_transition_to(OutboundStatus::Cancelled).is_ok())
        .unwrap_or(false);
    if !cancellable_now {
        return ApiResponse::conflict(&format!("当前状态不允许取消出库单: {}", current_status));
    }

    let result = sqlx::query_as::<_, OutboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.outbound_orders SET status = $3, updated_at = NOW()
        WHERE id = $1 AND tenant_id = $2 AND status = $4 AND deleted_at IS NULL
        RETURNING id, organization_id as tenant_id, order_number, warehouse_id, warehouse_name,
                  customer_id, customer_name, created_at as order_date,
                  expected_ship_date as expected_delivery, actual_ship_date as actual_delivery,
                  total_value as total_amount, picking_status, packing_status, shipping_status, status, notes as remarks,
                  sales_order_id, sales_order_number, carrier, tracking_number,
                  picked_quantity, packed_quantity, shipped_quantity::float8,
                  created_by, approved_by, approved_at,
                  created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(tenant_id)
    .bind(OutboundStatus::Cancelled.as_db_str())
    .bind(&current_status)
    .fetch_optional(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(Some(_order)) => {
            let event = serde_json::json!({
                "id": id,
                "status": OutboundStatus::Cancelled.as_db_str(),
            });
            if let Err(e) = crate::models::audit_log::log_approval_event(
                &mut **txn,
                &tenant_id.to_string(),
                "outbound_order",
                &id.to_string(),
                "cancel",
                claims.username.as_str(),
                &current_status,
                OutboundStatus::Cancelled.as_db_str(),
                None,
            )
            .await
            {
                tracing::warn!("审批事件写入失败: {}", e);
            }
            (ApiResponse::success(event, "出库单已取消"), "success", None)
        }
        Ok(None) => (
            ApiResponse::conflict("当前状态不允许取消出库单"),
            "conflict",
            None,
        ),
        Err(e) => {
            tracing::error!("取消出库单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("取消出库单失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "outbound_order".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        result
            .as_ref()
            .ok()
            .and_then(|order| order.as_ref())
            .map(|order| serde_json::json!({"status": order.status})),
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_outbound_order_item_request_serialization() {
        let item = OutboundOrderItemRequest {
            line_number: Some(1),
            material_code: "MAT001".to_string(),
            material_name: "测试物料".to_string(),
            material_type: Some("finished_goods".to_string()),
            specification: Some("规格A".to_string()),
            batch_number: Some("BATCH001".to_string()),
            lot_number: Some("LOT001".to_string()),
            serial_number: Some("SN001".to_string()),
            requested_quantity: 100.0,
            unit: "PCS".to_string(),
            source_location_id: None,
            unit_price: rust_decimal::Decimal::from_f64_retain(15.5),
            remarks: Some("测试备注".to_string()),
        };
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["line_number"], 1);
        assert_eq!(json["material_code"], "MAT001");
        assert_eq!(json["material_name"], "测试物料");
        assert_eq!(json["material_type"], "finished_goods");
        assert_eq!(json["requested_quantity"], 100.0);
        assert_eq!(json["unit"], "PCS");
        assert_eq!(json["unit_price"], "15.5");
    }

    #[test]
    fn test_outbound_order_item_request_minimal() {
        let item = OutboundOrderItemRequest {
            line_number: None,
            material_code: "MAT002".to_string(),
            material_name: "简单物料".to_string(),
            material_type: None,
            specification: None,
            batch_number: None,
            lot_number: None,
            serial_number: None,
            requested_quantity: 50.0,
            unit: "KG".to_string(),
            source_location_id: None,
            unit_price: None,
            remarks: None,
        };
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["material_code"], "MAT002");
        assert_eq!(json["requested_quantity"], 50.0);
        assert_eq!(json["unit"], "KG");
        assert!(json["line_number"].is_null());
        assert!(json["material_type"].is_null());
        assert!(json["unit_price"].is_null());
    }

    #[test]
    fn test_outbound_order_item_request_deserialize() {
        let json = r#"{
            "line_number": 2,
            "material_code": "MAT003",
            "material_name": "反序列化物料",
            "material_type": "raw_material",
            "requested_quantity": 200.0,
            "unit": "BOX",
            "unit_price": 25.0
        }"#;
        let item: OutboundOrderItemRequest = serde_json::from_str(json).unwrap();
        assert_eq!(item.line_number, Some(2));
        assert_eq!(item.material_code, "MAT003");
        assert_eq!(item.material_name, "反序列化物料");
        assert_eq!(item.material_type.as_deref(), Some("raw_material"));
        assert_eq!(item.requested_quantity, 200.0);
        assert_eq!(item.unit, "BOX");
        assert_eq!(item.unit_price, Some(rust_decimal::Decimal::new(25, 0)));
        assert!(item.batch_number.is_none());
        assert!(item.remarks.is_none());
    }

    #[test]
    fn test_ship_item_request_serialization() {
        let request = ShipItemRequest {
            item_id: Uuid::nil(),
            shipped_quantity: 95.0,
            remarks: Some("已发货".to_string()),
        };
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["shipped_quantity"], 95.0);
        assert_eq!(json["remarks"], "已发货");
    }

    #[test]
    fn test_ship_item_request_minimal() {
        let request = ShipItemRequest {
            item_id: Uuid::nil(),
            shipped_quantity: 100.0,
            remarks: None,
        };
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["shipped_quantity"], 100.0);
        assert!(json["remarks"].is_null());
    }

    #[test]
    fn test_ship_item_request_deserialize() {
        let json = r#"{
            "item_id": "00000000-0000-0000-0000-000000000000",
            "shipped_quantity": 80.0,
            "remarks": "部分发货"
        }"#;
        let request: ShipItemRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.shipped_quantity, 80.0);
        assert_eq!(request.remarks.as_deref(), Some("部分发货"));
    }

    #[test]
    fn test_approval_request_deserialize() {
        let json = r#"{
            "operator": "admin",
            "comment": "同意出库"
        }"#;
        let request: ApprovalRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.operator, "admin");
        assert_eq!(request.comment.as_deref(), Some("同意出库"));
    }

    #[test]
    fn test_approval_request_no_comment() {
        let json = r#"{
            "operator": "manager"
        }"#;
        let request: ApprovalRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.operator, "manager");
        assert!(request.comment.is_none());
    }

    #[test]
    fn test_approval_request_with_reject_comment() {
        let json = r#"{
            "operator": "auditor",
            "comment": "库存不足，驳回"
        }"#;
        let request: ApprovalRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.operator, "auditor");
        assert_eq!(request.comment.as_deref(), Some("库存不足，驳回"));
    }

    #[test]
    fn test_escape_like_neutralizes_wildcards() {
        assert_eq!(escape_like("50%"), "50\\%");
        assert_eq!(escape_like("a_b"), "a\\_b");
        assert_eq!(escape_like("c\\d"), "c\\\\d");
        assert_eq!(escape_like("普通文本"), "普通文本");
    }

    #[test]
    fn test_like_pattern_trims_and_skips_blank() {
        assert_eq!(like_pattern(None), None);
        assert_eq!(like_pattern(Some("   ")), None);
        assert_eq!(like_pattern(Some("  SO-1 ")), Some("%SO-1%".to_string()));
        assert_eq!(like_pattern(Some("50%")), Some("%50\\%%".to_string()));
    }
}
