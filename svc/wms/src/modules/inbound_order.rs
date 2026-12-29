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

use crate::models::inbound_order::*;
use crate::modules::audit::log_audit_event;
use crate::modules::inbound_item_quality_status::InboundItemQualityStatus;
use crate::modules::inbound_status::{InboundStatus, DELETABLE};
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::publish::publish_all_after_commit;
use crate::shared::scope::{arm_short_txn, movement_no, tenant_of, wms_db, ShortTxnTimer};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::require_tenant;
use topems_shared_core::response::{ApiResponse, PaginationParams};
use topems_shared_core::TopemsError;
use topems_shared_event::event::{
    commit_retry, EventType, StockInboundPayload, WmsInventoryItemReceivedPayload,
};

#[derive(Debug, Deserialize, Serialize)]
pub struct InboundOrderItemRequest {
    pub line_number: Option<i32>,
    pub material_code: String,
    pub material_name: String,
    pub material_type: Option<String>,
    pub specification: Option<String>,
    pub batch_number: Option<String>,
    pub lot_number: Option<String>,
    pub serial_number: Option<String>,
    pub expected_quantity: f64,
    pub unit: String,
    pub location_id: Option<Uuid>,
    pub unit_price: Option<rust_decimal::Decimal>,
    pub remarks: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ReceiveItemRequest {
    pub item_id: Uuid,
    pub received_quantity: f64,
    pub quality_status: String,
    pub remarks: Option<String>,
}

fn pg_row_to_json(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "line_number": row.try_get::<Option<i32>, _>("line_number").ok().flatten(),
        "material_code": row.try_get::<String, _>("material_code").ok(),
        "material_name": row.try_get::<String, _>("material_name").ok(),
        "material_type": row.try_get::<Option<String>, _>("material_type").ok(),
        "specification": row.try_get::<Option<String>, _>("specification").ok(),
        "batch_number": row.try_get::<Option<String>, _>("batch_number").ok(),
        "lot_number": row.try_get::<Option<String>, _>("lot_number").ok(),
        "serial_number": row.try_get::<Option<String>, _>("serial_number").ok(),
        "expected_quantity": row.try_get::<f64, _>("expected_quantity").ok(),
        "received_quantity": row.try_get::<Option<f64>, _>("received_quantity").ok().flatten(),
        "rejected_quantity": row.try_get::<Option<f64>, _>("rejected_quantity").ok().flatten(),
        "unit": row.try_get::<Option<String>, _>("unit").ok(),
        "location_id": row.try_get::<Option<Uuid>, _>("location_id").ok(),
        "location_code": row.try_get::<Option<String>, _>("location_code").ok(),
        "location_name": row.try_get::<Option<String>, _>("location_name").ok(),
        "quality_status": row.try_get::<Option<String>, _>("quality_status").ok(),
        "unit_price": row.try_get::<Option<rust_decimal::Decimal>, _>("unit_price").ok(),
        "total_value": row.try_get::<Option<rust_decimal::Decimal>, _>("total_value").ok(),
        "remarks": row.try_get::<Option<String>, _>("remarks").ok(),
        "created_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok(),
        "updated_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("updated_at").ok(),
    })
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

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route(
            "/inbound-orders",
            get(list_inbound_orders).post(create_inbound_order),
        )
        .route(
            "/inbound-orders/{id}",
            get(get_inbound_order)
                .put(update_inbound_order)
                .delete(delete_inbound_order),
        )
        .route(
            "/inbound-orders/{id}/items",
            get(list_inbound_order_items).post(create_inbound_order_item),
        )
        .route(
            "/inbound-orders/{id}/items/{item_id}",
            put(update_inbound_order_item).delete(delete_inbound_order_item),
        )
        .route("/inbound-orders/{id}/confirm", post(confirm_inbound_order))
        .route("/inbound-orders/{id}/receive", post(receive_inbound_order))
        .route(
            "/inbound-orders/{id}/complete",
            post(complete_inbound_order),
        )
        .route(
            "/inbound-orders/{id}/approval/start",
            post(start_inbound_approval),
        )
        .route(
            "/inbound-orders/{id}/approval/approve",
            post(approve_inbound),
        )
        .route("/inbound-orders/{id}/approval/reject", post(reject_inbound))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inbound:read"])),
    path = "/api/wms/inbound-orders",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn list_inbound_orders(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PaginationParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InboundRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let page = params.page.unwrap_or(1).max(1);
    // page_size 必须有下界：0 会变成 LIMIT 0（列表空但 total>0），负数直接语法错误
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;

    let search_pattern = like_pattern(params.search.as_deref());
    let status_filter = match params.status.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() && raw != "all" => match InboundStatus::from_read_str(raw) {
            Ok(status) => Some(status.as_db_str()),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        _ => None,
    };
    let canonical_statuses: Vec<String> = InboundStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    // 显式租户过滤：超管→None（全部），普通用户→claims.tenant_id，RLS 之外双保险

    let result = sqlx::query_as::<_, InboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id AS tenant_id, order_number, order_type,
               reference_number, reference_type, warehouse_id, COALESCE(warehouse_name, (SELECT w.warehouse_name FROM wms.warehouses w WHERE w.id = inbound_orders.warehouse_id AND w.deleted_at IS NULL)) AS warehouse_name,
               supplier_id, supplier_name, supplier_code,
               purchase_order_id, purchase_order_number,
               production_order_id, production_order_number,
               customer_id, customer_name, customer_order_number,
               COALESCE(order_date, created_at) AS order_date,
               expected_arrival_date, actual_arrival_date, received_date,
               expected_arrival_date AS expected_arrival, expected_arrival_date AS expected_date, actual_arrival_date AS actual_arrival,
               carrier, carrier_code, vehicle_number, driver_name, driver_phone,
               total_items, total_quantity::float8 AS total_quantity, received_quantity::float8 AS received_quantity, rejected_quantity::float8 AS rejected_quantity,
               total_weight::float8 AS total_weight, total_volume::float8 AS total_volume, total_value::float8 AS total_value, total_value::float8 AS total_amount,
               priority, status, receiver, receiver_id, receiving_team,
               inspection_required, inspection_status, inspection_result, inspector, inspection_date,
               notes, notes AS remarks, quality_check_notes, receiving_notes, special_instructions,
               created_by, updated_by, approved_by, approved_at, tenant_id AS organization_id,
               created_at, updated_at
        FROM wms.inbound_orders
        WHERE ($1::text IS NULL OR order_number ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND status = ANY($3::text[])
          AND deleted_at IS NULL
        ORDER BY created_at DESC, id DESC
        LIMIT $4 OFFSET $5
        "#
    ))
    .bind(&search_pattern)
    .bind(status_filter)
    .bind(&canonical_statuses)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(orders) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.inbound_orders
                WHERE ($1::text IS NULL OR order_number ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND status = ANY($3::text[])
                  AND deleted_at IS NULL
                "#
            ))
            .bind(&search_pattern)
            .bind(status_filter)
            .bind(&canonical_statuses)
            .fetch_one(&mut **txn)
            .await;

            // COUNT 失败不能退化成 0：列表明明有数据却 total=0，前端分页与统计会全错
            let total = match count_result {
                Ok(total) => total,
                Err(e) => {
                    tracing::error!("统计入库订单失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "获取入库订单列表失败".to_string(),
                    ));
                }
            };

            // 姓名解析走 IAM 只读接口，先释放 RLS 事务锁，避免外部 HTTP 占着事务。
            drop(guard);
            let mut orders = orders;
            let approver_ids: Vec<Uuid> = orders.iter().filter_map(|row| row.approved_by).collect();
            let approver_names =
                crate::shared::user_directory::resolve_names(&headers, &approver_ids).await;
            for row in &mut orders {
                row.approved_by_name = row
                    .approved_by
                    .and_then(|id| approver_names.get(&id).cloned());
            }

            ApiResponse::success(
                serde_json::json!({
                    "orders": orders,
                    "items": orders,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取入库订单列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取入库订单列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取入库订单列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inbound:write"])),
    path = "/api/wms/inbound-orders",
    tag = "wms",
    responses(
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn create_inbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateInboundOrderRequest>,
) -> ApiResponse<InboundOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let order_number = req.order_number.trim();
    if order_number.is_empty() {
        return ApiResponse::bad_request("入库单号不能为空");
    }
    let request_data = serde_json::to_value(&req).ok();
    let id = Uuid::new_v4();
    let now = Utc::now();

    // 租户绑定对齐新惯例：超管→SQL NULL（公共行），普通用户→claims.tenant_id。
    let tenant_id: Option<Uuid> = match claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(t) => Some(t),
        None => return ApiResponse::bad_request("缺少租户上下文（超管需携带 x-tenant-id）"),
    };
    // 事件只携带真实租户：超管/NULL 上下文不发布（发 nil 只会变成不可见行或 DLQ）。
    let event_tenant = tenant_id.filter(|t| !t.is_nil());
    let result = sqlx::query_as::<_, InboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.inbound_orders (id, order_number, order_type, warehouse_id,
                                       supplier_id, order_date, expected_arrival_date, total_value,
                                       status, notes, created_at, updated_at, tenant_id)
        VALUES ($1, $2, 'purchase', $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
        RETURNING id, tenant_id AS tenant_id, order_number, order_type,
                  reference_number, reference_type, warehouse_id, COALESCE(warehouse_name, (SELECT w.warehouse_name FROM wms.warehouses w WHERE w.id = inbound_orders.warehouse_id AND w.deleted_at IS NULL)) AS warehouse_name,
                  supplier_id, supplier_name, supplier_code,
                  purchase_order_id, purchase_order_number,
                  production_order_id, production_order_number,
                  customer_id, customer_name, customer_order_number,
                  COALESCE(order_date, created_at) AS order_date,
                  expected_arrival_date, actual_arrival_date, received_date,
                  expected_arrival_date AS expected_arrival, expected_arrival_date AS expected_date, actual_arrival_date AS actual_arrival,
                  carrier, carrier_code, vehicle_number, driver_name, driver_phone,
                  total_items, total_quantity::float8 AS total_quantity, received_quantity::float8 AS received_quantity, rejected_quantity::float8 AS rejected_quantity,
                  total_weight::float8 AS total_weight, total_volume::float8 AS total_volume, total_value::float8 AS total_value, total_value::float8 AS total_amount,
                  priority, status, receiver, receiver_id, receiving_team,
                  inspection_required, inspection_status, inspection_result, inspector, inspection_date,
                  notes, notes AS remarks, quality_check_notes, receiving_notes, special_instructions,
                  created_by, updated_by, approved_by, approved_at, tenant_id AS organization_id,
                  created_at, updated_at
        "#
    ))

    .bind(id)
    .bind(order_number)
    .bind(req.warehouse_id)
    .bind(req.supplier_id)
    .bind(req.order_date.unwrap_or_else(Utc::now))
    .bind(req.expected_arrival)
    .bind(req.total_amount)
    .bind(InboundStatus::DEFAULT.as_db_str())
    .bind(&req.remarks)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(order) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("入库订单事务提交失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "入库订单创建失败".to_string(),
                    ));
                }
            }
            if let (Some(ref publisher), Some(tenant_id)) = (&state.event_publisher, event_tenant) {
                let publisher = publisher.clone();
                let oid = order.id;
                let ono = order.order_number.clone();
                let wh_id = order.warehouse_id;
                let total = order.total_amount.unwrap_or(0.0);
                let now_val = Utc::now();
                tokio::spawn(async move {
                    let payload = StockInboundPayload {
                        inbound_id: oid,
                        inbound_no: ono,
                        warehouse_id: wh_id,
                        warehouse_name: None,
                        material_id: None,
                        material_name: None,
                        quantity: total,
                        reference_order_id: None,
                        received_by: None,
                        received_at: Some(now_val),
                        tenant_id: Some(tenant_id),
                    };
                    // D6：commit 已成功（上 guard.take().commit），此处仅发布；失败入 ZSET 重试队列。
                    // post-commit-exempt: handler 内已显式提交本请求事务，事件发出时数据已落库。
                    if let Err(e) = publisher
                        .publish_event(EventType::StockInbound, payload.clone())
                        .await
                    {
                        tracing::warn!("[wms] StockInbound 事件发布失败: {}，入重试队列", e);
                        commit_retry::push_retry_typed("wms", EventType::StockInbound, &payload)
                            .await;
                    } else {
                        tracing::info!("[wms] StockInbound 事件发布成功 - inbound_id={}", oid);
                    }
                });
            }

            (
                ApiResponse::success(order.clone(), "入库订单创建成功"),
                "success",
                None,
            )
        }
        Err(e) => {
            tracing::error!("创建入库订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("入库订单创建失败".to_string())),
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
        "inbound_order".to_string(),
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

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inbound:read"])),
    path = "/api/wms/inbound-orders/{id}",
    tag = "wms",
    responses(
        (status = 200, description = "查询成功", body = InboundOrder, content_type = "application/json"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn get_inbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
) -> ApiResponse<InboundOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InboundRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let canonical_statuses: Vec<String> = InboundStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let result = sqlx::query_as::<_, InboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id AS tenant_id, order_number, order_type,
               reference_number, reference_type, warehouse_id, COALESCE(warehouse_name, (SELECT w.warehouse_name FROM wms.warehouses w WHERE w.id = inbound_orders.warehouse_id AND w.deleted_at IS NULL)) AS warehouse_name,
               supplier_id, supplier_name, supplier_code,
               purchase_order_id, purchase_order_number,
               production_order_id, production_order_number,
               customer_id, customer_name, customer_order_number,
               COALESCE(order_date, created_at) AS order_date,
               expected_arrival_date, actual_arrival_date, received_date,
               expected_arrival_date AS expected_arrival, expected_arrival_date AS expected_date, actual_arrival_date AS actual_arrival,
               carrier, carrier_code, vehicle_number, driver_name, driver_phone,
               total_items, total_quantity::float8 AS total_quantity, received_quantity::float8 AS received_quantity, rejected_quantity::float8 AS rejected_quantity,
               total_weight::float8 AS total_weight, total_volume::float8 AS total_volume, total_value::float8 AS total_value, total_value::float8 AS total_amount,
               priority, status, receiver, receiver_id, receiving_team,
               inspection_required, inspection_status, inspection_result, inspector, inspection_date,
               notes, notes AS remarks, quality_check_notes, receiving_notes, special_instructions,
               created_by, updated_by, approved_by, approved_at, tenant_id AS organization_id,
               created_at, updated_at
        FROM wms.inbound_orders WHERE id = $1 AND status = ANY($2::text[]) AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(&canonical_statuses)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(mut order)) => {
            drop(guard);
            let approver_ids: Vec<Uuid> = order.approved_by.into_iter().collect();
            let approver_names =
                crate::shared::user_directory::resolve_names(&headers, &approver_ids).await;
            order.approved_by_name = order
                .approved_by
                .and_then(|id| approver_names.get(&id).cloned());
            ApiResponse::success(order, "获取入库订单成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("入库订单不存在".to_string())),
        Err(e) => {
            tracing::error!("获取入库订单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取入库订单失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:inbound:write"])),
    path = "/api/wms/inbound-orders/{id}",
    tag = "wms",
    responses(
        (status = 200, description = "更新成功", body = InboundOrder, content_type = "application/json"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn update_inbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateInboundOrderRequest>,
) -> ApiResponse<InboundOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let request_data = serde_json::to_value(&req).ok();
    let canonical_statuses: Vec<String> = InboundStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();

    let existing = sqlx::query_as::<_, InboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id AS tenant_id, order_number, order_type,
               reference_number, reference_type, warehouse_id, COALESCE(warehouse_name, (SELECT w.warehouse_name FROM wms.warehouses w WHERE w.id = inbound_orders.warehouse_id AND w.deleted_at IS NULL)) AS warehouse_name,
               supplier_id, supplier_name, supplier_code,
               purchase_order_id, purchase_order_number,
               production_order_id, production_order_number,
               customer_id, customer_name, customer_order_number,
               COALESCE(order_date, created_at) AS order_date,
               expected_arrival_date, actual_arrival_date, received_date,
               expected_arrival_date AS expected_arrival, expected_arrival_date AS expected_date, actual_arrival_date AS actual_arrival,
               carrier, carrier_code, vehicle_number, driver_name, driver_phone,
               total_items, total_quantity::float8 AS total_quantity, received_quantity::float8 AS received_quantity, rejected_quantity::float8 AS rejected_quantity,
               total_weight::float8 AS total_weight, total_volume::float8 AS total_volume, total_value::float8 AS total_value, total_value::float8 AS total_amount,
               priority, status, receiver, receiver_id, receiving_team,
               inspection_required, inspection_status, inspection_result, inspector, inspection_date,
               notes, notes AS remarks, quality_check_notes, receiving_notes, special_instructions,
               created_by, updated_by, approved_by, approved_at, tenant_id AS organization_id,
               created_at, updated_at 
        FROM wms.inbound_orders WHERE id = $1 AND status = ANY($2::text[]) AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(&canonical_statuses)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(o)) => o,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("入库订单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询入库订单失败", e)),
    };

    let warehouse_id = req.warehouse_id.or(existing.warehouse_id);
    let supplier_id = req.supplier_id.or(existing.supplier_id);
    let expected_arrival = req.expected_arrival.or(existing.expected_arrival);
    let actual_arrival = req.actual_arrival.or(existing.actual_arrival);
    let total_amount = req.total_amount.or(existing.total_amount);
    let current_status = match InboundStatus::from_db_str(&existing.status) {
        Ok(status) => status,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let requested_status = match req.status.as_deref() {
        Some(raw) => match InboundStatus::from_read_str(raw) {
            Ok(status) => status,
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => current_status,
    };
    if requested_status != current_status {
        // 通用编辑只允许「取消」这一条无副作用的迁移；确认/收货/完成必须走动作端点。
        if requested_status != InboundStatus::Cancelled {
            return ApiResponse::bad_request(
                "状态只能通过确认、收货、完成动作接口变更；通用编辑仅允许取消",
            );
        }
        if let Err(e) = current_status.can_transition_to(requested_status) {
            return ApiResponse::bad_request(&format!("当前状态不允许取消: {e}"));
        }
    }
    let status = requested_status.as_db_str().to_string();
    let previous_status = current_status.as_db_str().to_string();
    let remarks = req.remarks.or(existing.remarks);
    let now = Utc::now();

    let result = sqlx::query_as::<_, InboundOrder>(
        only_own_schema_query!("wms", r#"
        UPDATE wms.inbound_orders SET
            warehouse_id = $2, supplier_id = $3, expected_arrival_date = $4, actual_arrival_date = $5, 
            total_value = $6, status = $7, notes = $8, updated_at = $9
        WHERE id = $1 AND status = $10 AND deleted_at IS NULL
        RETURNING id, tenant_id AS tenant_id, order_number, order_type,
                  reference_number, reference_type, warehouse_id, COALESCE(warehouse_name, (SELECT w.warehouse_name FROM wms.warehouses w WHERE w.id = inbound_orders.warehouse_id AND w.deleted_at IS NULL)) AS warehouse_name,
                  supplier_id, supplier_name, supplier_code,
                  purchase_order_id, purchase_order_number,
                  production_order_id, production_order_number,
                  customer_id, customer_name, customer_order_number,
                  COALESCE(order_date, created_at) AS order_date,
                  expected_arrival_date, actual_arrival_date, received_date,
                  expected_arrival_date AS expected_arrival, expected_arrival_date AS expected_date, actual_arrival_date AS actual_arrival,
                  carrier, carrier_code, vehicle_number, driver_name, driver_phone,
                  total_items, total_quantity::float8 AS total_quantity, received_quantity::float8 AS received_quantity, rejected_quantity::float8 AS rejected_quantity,
                  total_weight::float8 AS total_weight, total_volume::float8 AS total_volume, total_value::float8 AS total_value, total_value::float8 AS total_amount,
                  priority, status, receiver, receiver_id, receiving_team,
                  inspection_required, inspection_status, inspection_result, inspector, inspection_date,
                  notes, notes AS remarks, quality_check_notes, receiving_notes, special_instructions,
                  created_by, updated_by, approved_by, approved_at, tenant_id AS organization_id,
                  created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(warehouse_id)
    .bind(supplier_id)
    .bind(expected_arrival)
    .bind(actual_arrival)
    .bind(total_amount)
    .bind(&status)
    .bind(&remarks)
    .bind(now)
    .bind(&previous_status)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(order) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("入库订单事务提交失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "入库订单更新失败".to_string(),
                    ));
                }
            }
            (
                ApiResponse::success(order.clone(), "入库订单更新成功"),
                "success",
                None,
            )
        }
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::conflict("入库单状态已被并发修改，请刷新后重试"),
            "conflict",
            Some("入库单状态已被并发修改".to_string()),
        ),
        Err(e) => {
            tracing::error!("更新入库订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("入库订单更新失败".to_string())),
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
        "inbound_order".to_string(),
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
    delete,
    security(("BearerAuth" = ["wms:inbound:write"])),
    path = "/api/wms/inbound-orders/{id}",
    tag = "wms",
    responses(
        (status = 200, description = "删除成功"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn delete_inbound_order(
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
    match check_permission(&state.db, &claims, &ModulePermission::InboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let deletable_statuses: Vec<String> = DELETABLE
        .iter()
        .map(|status| status.as_db_str().to_string())
        .collect();

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"UPDATE wms.inbound_orders SET deleted_at = NOW() WHERE id = $1 AND status = ANY($2::text[]) AND deleted_at IS NULL"#
    ))
    .bind(id)
    .bind(&deletable_statuses)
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
                ApiResponse::success("".to_string(), "入库订单删除成功"),
                "success",
                None,
            )
        }
        // 0 行要分两种：单据不存在（404）与状态不允许删除（409，提示先取消）
        Ok(_) => {
            let exists = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"SELECT COUNT(*)::bigint FROM wms.inbound_orders
                   WHERE id = $1 AND deleted_at IS NULL"#
            ))
            .bind(id)
            .fetch_one(&mut **txn)
            .await;
            match exists {
                Ok(0) => (
                    ApiResponse::not_found("入库单不存在"),
                    "error",
                    Some("入库单不存在".to_string()),
                ),
                Ok(_) => (
                    ApiResponse::conflict("当前状态不允许删除，请先取消"),
                    "conflict",
                    Some("当前状态不允许删除".to_string()),
                ),
                Err(e) => {
                    tracing::error!("删除入库单后核对存在性失败: {}", e);
                    (
                        ApiResponse::from(TopemsError::Internal("入库订单删除失败".to_string())),
                        "error",
                        Some(e.to_string()),
                    )
                }
            }
        }
        Err(e) => {
            tracing::error!("删除入库订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("入库订单删除失败".to_string())),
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
        "inbound_order".to_string(),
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
    security(("BearerAuth" = ["wms:inbound:read"])),
    path = "/api/wms/inbound-orders/{id}/items",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn list_inbound_order_items(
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
    match check_permission(&state.db, &claims, &ModulePermission::InboundRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let result = sqlx::query(
        only_own_schema_query!("wms", r#"
        SELECT id, line_number, material_code, material_name, specification, batch_number,
               expected_quantity::float8, received_quantity::float8, rejected_quantity::float8, unit, 
               material_type, lot_number, serial_number, location_id, location_code, location_name,
               quality_status, unit_price, total_value, notes as remarks,
               created_at, updated_at
        FROM wms.inbound_order_items
        WHERE order_id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid
        ORDER BY line_number ASC
        "#),
    )
    .bind(id)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let total: i64 = items.len() as i64;
            let received_count: i64 = items
                .iter()
                .filter(|r| {
                    r.try_get::<Option<f64>, _>("received_quantity")
                        .ok()
                        .flatten()
                        .unwrap_or(0.0)
                        > 0.0
                })
                .count() as i64;

            let items_json: Vec<serde_json::Value> = items.iter().map(pg_row_to_json).collect();

            ApiResponse::success(
                serde_json::json!({
                    "items": items_json,
                    "total": total,
                    "received_count": received_count,
                }),
                "获取入库订单明细成功",
            )
        }
        Err(e) => {
            tracing::error!("获取入库订单明细失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取入库订单明细失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inbound:write"])),
    path = "/api/wms/inbound-orders/{id}/items",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn create_inbound_order_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<InboundOrderItemRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let material_code = req.material_code.trim();
    let material_name = req.material_name.trim();
    let unit = req.unit.trim();
    if material_code.is_empty() || material_name.is_empty() || unit.is_empty() {
        return ApiResponse::bad_request("物料编码、物料名称与单位不能为空");
    }
    if !req.expected_quantity.is_finite() || req.expected_quantity <= 0.0 {
        return ApiResponse::bad_request("应收数量必须为正数");
    }
    let request_data = serde_json::to_value(&req).ok();
    let item_id = Uuid::new_v4();
    let now = Utc::now();
    let total_value = req.unit_price.map(|p| {
        p * rust_decimal::Decimal::from_f64_retain(req.expected_quantity)
            .unwrap_or(rust_decimal::Decimal::ZERO)
    });

    // 租户绑定对齐新惯例：超管→SQL NULL（公共行），普通用户→claims.tenant_id。
    let tenant_id: Uuid = match claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(t) => t,
        None => return ApiResponse::bad_request("缺少租户上下文（超管需携带 x-tenant-id）"),
    };
    // 明细组织继承入库单；单头不存在 409。
    let org_id = {
        let mut scope = match wms_db(&state.db).scope_with(txn).await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::error!("建立 RLS 事务作用域失败: {}", e);
                return ApiResponse::from(TopemsError::Internal(
                    "入库订单明细创建失败".to_string(),
                ));
            }
        };
        sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
            "wms",
            r#"SELECT org_id FROM wms.inbound_orders
               WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
        ))
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
    };
    let org_id = match org_id {
        Ok(Some(v)) => v,
        Ok(None) => return ApiResponse::conflict("入库单不存在，无法创建明细"),
        Err(e) => {
            tracing::error!("查询入库单组织失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("入库订单明细创建失败".to_string()));
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.inbound_order_items (id, organization_id, org_id, order_id, line_number,
                                             material_code, material_name, material_type,
                                             specification, batch_number, lot_number, serial_number,
                                             expected_quantity, unit, location_id, quality_status, unit_price,
                                             total_value, notes, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22)
        RETURNING id, line_number, material_code, material_name, specification, batch_number,
                  expected_quantity::float8, received_quantity::float8, rejected_quantity::float8, unit,
                  material_type, lot_number, serial_number, location_id, location_name,
                  quality_status, unit_price, total_value, notes as remarks,
                  created_at, updated_at
        "#
    ))

    .bind(item_id)
    .bind(org_id)
    .bind(org_id)
    .bind(id)
    .bind(req.line_number)
    .bind(material_code)
    .bind(material_name)
    .bind(&req.material_type)
    .bind(&req.specification)
    .bind(&req.batch_number)
    .bind(&req.lot_number)
    .bind(&req.serial_number)
    .bind(req.expected_quantity)
    .bind(unit)
    .bind(req.location_id)
    .bind(InboundItemQualityStatus::DEFAULT.as_db_str())
    .bind(req.unit_price)
    .bind(total_value)
    .bind(&req.remarks)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(item) => {
            let item_json = pg_row_to_json(item);
            (
                ApiResponse::success(item_json.clone(), "入库订单明细创建成功"),
                "success",
                None,
                Some(item_json),
            )
        }
        Err(e) => {
            tracing::error!("创建入库订单明细失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("入库订单明细创建失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "create".to_string(),
        "inbound_order_item".to_string(),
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
    security(("BearerAuth" = ["wms:inbound:write"])),
    path = "/api/wms/inbound-orders/{id}/items/{item_id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn update_inbound_order_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ReceiveItemRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let request_data = serde_json::to_value(&req).ok();
    let now = Utc::now();
    let requested_quality = match InboundItemQualityStatus::from_db_str(&req.quality_status) {
        Ok(status) => status,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

    // P2 明细更新数量前置校验：received_quantity 非负且不超过应收(expected_quantity)。
    // 同时读取当前质量结论，禁止 qualified/rejected 被通用编辑回退。
    let existing = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT expected_quantity::float8, quality_status FROM wms.inbound_order_items
        WHERE order_id = $1 AND id = $2 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(item_id)
    .fetch_optional(&mut **txn)
    .await;

    match existing {
        Ok(None) => {
            return ApiResponse::not_found("入库订单明细不存在");
        }
        Err(e) => {
            tracing::error!("更新入库明细前查询失败: {}", e);
            return ApiResponse::server_error("更新入库明细失败");
        }
        Ok(Some(row)) => {
            let expected: f64 = match row.try_get("expected_quantity") {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("解析明细应收数量失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "更新入库明细失败".to_string(),
                    ));
                }
            };
            if req.received_quantity < 0.0 {
                return ApiResponse::bad_request(&format!(
                    "收货数量不能为负: {}",
                    req.received_quantity
                ));
            }
            if req.received_quantity > expected + f64::EPSILON {
                return ApiResponse::bad_request(&format!(
                    "收货数量超出应收: 应收 {} 实收 {}",
                    expected, req.received_quantity
                ));
            }
            let raw_quality: Option<String> = row.try_get("quality_status").ok();
            let current_quality = match raw_quality.as_deref() {
                Some(raw) if !raw.trim().is_empty() => {
                    match InboundItemQualityStatus::from_db_str(raw) {
                        Ok(status) => status,
                        Err(msg) => return ApiResponse::bad_request(&msg),
                    }
                }
                _ => InboundItemQualityStatus::DEFAULT,
            };
            if requested_quality != current_quality {
                if let Err(e) = current_quality.can_transition_to(requested_quality) {
                    return ApiResponse::conflict(&format!("当前质量结论不允许变更: {e}"));
                }
            }
        }
    }

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.inbound_order_items SET
            received_quantity = $1, quality_status = $2, notes = $3, updated_at = $4
        WHERE order_id = $5 AND id = $6 AND deleted_at IS NULL
        RETURNING id, line_number, material_code, material_name, specification, batch_number,
                  expected_quantity::float8, received_quantity::float8, rejected_quantity::float8, unit, 
                  material_type, lot_number, serial_number, location_id, location_name,
                  quality_status, unit_price, total_value, notes as remarks,
                  created_at, updated_at
        "#
    ))
    .bind(req.received_quantity)
    .bind(requested_quality.as_db_str())
    .bind(&req.remarks)
    .bind(now)
    .bind(id)
    .bind(item_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(item) => {
            let item_json = pg_row_to_json(item);
            (
                ApiResponse::success(item_json.clone(), "入库订单明细更新成功"),
                "success",
                None,
                Some(item_json),
            )
        }
        Err(e) => {
            tracing::error!("更新入库订单明细失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("入库订单明细更新失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "inbound_order_item".to_string(),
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
    security(("BearerAuth" = ["wms:inbound:write"])),
    path = "/api/wms/inbound-orders/{id}/items/{item_id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_inbound_order_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let result = sqlx::query(only_own_schema_query!("wms", r#"UPDATE wms.inbound_order_items SET deleted_at = NOW() WHERE order_id = $1 AND id = $2 AND deleted_at IS NULL AND tenant_id = $3::uuid"#))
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
                ApiResponse::success("".to_string(), "入库订单明细删除成功"),
                "success",
                None,
            )
        }
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound(
                "入库订单明细不存在".to_string(),
            )),
            "error",
            Some("入库订单明细不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除入库订单明细失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("入库订单明细删除失败".to_string())),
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
        "inbound_order_item".to_string(),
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
    security(("BearerAuth" = ["wms:inbound:write"])),
    path = "/api/wms/inbound-orders/{id}/confirm",
    tag = "wms",
    responses(
        (status = 200, description = "确认成功", body = InboundOrder, content_type = "application/json"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn confirm_inbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<InboundOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let now = Utc::now();
    let target_status = InboundStatus::Confirmed;
    let from_status = InboundStatus::Created;

    let result = sqlx::query_as::<_, InboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.inbound_orders SET
            status = $3, updated_at = $2
        WHERE id = $1 AND status = $4 AND deleted_at IS NULL
        RETURNING id, tenant_id AS tenant_id, order_number, order_type,
                  reference_number, reference_type, warehouse_id, COALESCE(warehouse_name, (SELECT w.warehouse_name FROM wms.warehouses w WHERE w.id = inbound_orders.warehouse_id AND w.deleted_at IS NULL)) AS warehouse_name,
                  supplier_id, supplier_name, supplier_code,
                  purchase_order_id, purchase_order_number,
                  production_order_id, production_order_number,
                  customer_id, customer_name, customer_order_number,
                  COALESCE(order_date, created_at) AS order_date,
                  expected_arrival_date, actual_arrival_date, received_date,
                  expected_arrival_date AS expected_arrival, expected_arrival_date AS expected_date, actual_arrival_date AS actual_arrival,
                  carrier, carrier_code, vehicle_number, driver_name, driver_phone,
                  total_items, total_quantity::float8 AS total_quantity, received_quantity::float8 AS received_quantity, rejected_quantity::float8 AS rejected_quantity,
                  total_weight::float8 AS total_weight, total_volume::float8 AS total_volume, total_value::float8 AS total_value, total_value::float8 AS total_amount,
                  priority, status, receiver, receiver_id, receiving_team,
                  inspection_required, inspection_status, inspection_result, inspector, inspection_date,
                  notes, notes AS remarks, quality_check_notes, receiving_notes, special_instructions,
                  created_by, updated_by, approved_by, approved_at, tenant_id AS organization_id,
                  created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(now)
    .bind(target_status.as_db_str())
    .bind(from_status.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(order) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("入库订单事务提交失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "入库订单确认失败".to_string(),
                    ));
                }
            }
            (
                ApiResponse::success(order.clone(), "入库订单确认成功"),
                "success",
                None,
            )
        }
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::conflict("入库单状态已被并发修改，请刷新后重试"),
            "conflict",
            Some("入库单状态已被并发修改".to_string()),
        ),
        Err(e) => {
            tracing::error!("确认入库订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("确认入库订单失败".to_string())),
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
        "inbound_order".to_string(),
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
    post,
    security(("BearerAuth" = ["wms:inbound:write"])),
    path = "/api/wms/inbound-orders/{id}/receive",
    tag = "wms",
    responses(
        (status = 200, description = "收货成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn receive_inbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(items): Json<Vec<ReceiveItemRequest>>,
) -> ApiResponse<serde_json::Value> {
    match check_permission(&state.db, &claims, &ModulePermission::InboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    // 空明细会把单据推进到 received 却没有任何数量入库；重复明细会让同一物料被加两次库存。
    if items.is_empty() {
        return ApiResponse::bad_request("收货明细不能为空");
    }
    {
        let mut seen = std::collections::HashSet::with_capacity(items.len());
        for item in &items {
            if !seen.insert(item.item_id) {
                return ApiResponse::bad_request(&format!("收货明细重复: {}", item.item_id));
            }
        }
    }
    let request_data = serde_json::to_value(&items).ok();
    let now = Utc::now();

    // B 路线（DEC-WMS-B-01 窗口已开）：收货的「明细 + 库存 + movement + 状态」并入请求事务，
    // 行锁持有期延长到请求收尾；代价与门禁见 docs/database/wms-b-route-bench-2026-11-30.md
    // 与 pre-push 50（wms-lock-budget）。
    let txn_timer = ShortTxnTimer::start("inbound.receive");
    let db = wms_db(&state.db);
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("请求事务不可用");
    };
    let mut scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启入库作用域失败: {}", e);
            return ApiResponse::server_error("开启事务失败");
        }
    };
    if let Err(e) = arm_short_txn(&mut scope).await {
        tracing::error!("设置短事务 lock_timeout 失败: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::server_error("开启事务失败");
    }

    // P2 收货数量前置校验：received_quantity 非负且不超过明细应收(expected_quantity)。
    // 防 GUC 条件 UPDATE 静默不生效（rows_affected=0）或负数/超收直接落库。
    // 先按订单查全部明细的应收数量，再逐条校验请求，非法立即 400 不写库。
    {
        let line_ids: Vec<Uuid> = items.iter().map(|i| i.item_id).collect();
        let lines = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            SELECT id, expected_quantity::float8, quality_status FROM wms.inbound_order_items
            WHERE order_id = $1 AND id = ANY($2) AND tenant_id = $3 AND deleted_at IS NULL
            "#
        ))
        .bind(id)
        .bind(&line_ids)
        .bind(tenant)
        .fetch_all(&mut scope)
        .await;

        let lines = match lines {
            Ok(rows) => rows,
            Err(e) => {
                tracing::error!("收货校验查询明细失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("收货校验失败".to_string()));
            }
        };

        let mut expected_by_id: std::collections::HashMap<Uuid, (f64, InboundItemQualityStatus)> =
            std::collections::HashMap::new();
        for row in &lines {
            let lid = match row.try_get::<Uuid, _>("id") {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("解析收货明细 ID 失败: {}", e);
                    let _ = scope.rollback().await;
                    return ApiResponse::from(TopemsError::Internal("收货校验失败".to_string()));
                }
            };
            let exp: f64 = row.try_get::<f64, _>("expected_quantity").unwrap_or(0.0);
            let raw_quality: Option<String> = row.try_get("quality_status").ok();
            let current_quality = match raw_quality.as_deref() {
                Some(raw) if !raw.trim().is_empty() => {
                    match InboundItemQualityStatus::from_db_str(raw) {
                        Ok(status) => status,
                        Err(msg) => return ApiResponse::bad_request(&msg),
                    }
                }
                _ => InboundItemQualityStatus::DEFAULT,
            };
            expected_by_id.insert(lid, (exp, current_quality));
        }

        for item in &items {
            if item.received_quantity < 0.0 {
                return ApiResponse::bad_request(&format!(
                    "收货数量不能为负: 明细 {} 收到 {}",
                    item.item_id, item.received_quantity
                ));
            }
            let requested_quality =
                match InboundItemQualityStatus::from_db_str(&item.quality_status) {
                    Ok(status) => status,
                    Err(msg) => return ApiResponse::bad_request(&msg),
                };
            match expected_by_id.get(&item.item_id) {
                None => {
                    return ApiResponse::bad_request(&format!(
                        "收货明细不属于该入库单或不存在: {}",
                        item.item_id
                    ));
                }
                Some(&(expected, current_quality)) => {
                    if item.received_quantity > expected + f64::EPSILON {
                        return ApiResponse::bad_request(&format!(
                            "收货数量超出应收: 明细 {} 应收 {} 实收 {}",
                            item.item_id, expected, item.received_quantity
                        ));
                    }
                    if requested_quality != current_quality {
                        if let Err(e) = current_quality.can_transition_to(requested_quality) {
                            return ApiResponse::conflict(&format!(
                                "明细 {} 当前质量结论不允许变更: {e}",
                                item.item_id
                            ));
                        }
                    }
                }
            }
        }

        // 收货必须覆盖全部活跃明细：只提交部分明细会让单头直接推进到 received，
        // 未提交的那些明细 received_quantity 仍是 0，单据却显示整体已收货。
        let active_lines = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "wms",
            "SELECT COUNT(*) FROM wms.inbound_order_items \
             WHERE order_id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(id)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await;
        let expected_lines = expected_by_id.len();
        match active_lines {
            Ok(total) if usize::try_from(total.max(0)).is_ok_and(|n| n == expected_lines) => {}
            Ok(total) => {
                let _ = scope.rollback().await;
                return ApiResponse::bad_request(&format!(
                    "收货必须覆盖全部 {} 条明细，本次提交 {} 条",
                    total,
                    expected_by_id.len()
                ));
            }
            Err(e) => {
                tracing::error!("收货校验查询明细条数失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::from(TopemsError::Internal("收货校验失败".to_string()));
            }
        }
    }

    for item in &items {
        let requested_quality = match InboundItemQualityStatus::from_db_str(&item.quality_status) {
            Ok(status) => status,
            Err(msg) => {
                let _ = scope.rollback().await;
                return ApiResponse::bad_request(&msg);
            }
        };
        // 明细必须属于该单且同租户：0 行 → 404（父行不动，整笔回滚）。
        let item_updated = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            UPDATE wms.inbound_order_items SET
                received_quantity = $1, quality_status = $2, notes = $3, updated_at = $4
            WHERE order_id = $5 AND id = $6 AND tenant_id = $7 AND deleted_at IS NULL
            "#
        ))
        .bind(item.received_quantity)
        .bind(requested_quality.as_db_str())
        .bind(&item.remarks)
        .bind(now)
        .bind(id)
        .bind(item.item_id)
        .bind(tenant)
        .execute(&mut scope)
        .await;
        match item_updated {
            Ok(r) if r.rows_affected() == 1 => {}
            Ok(_) => {
                let _ = scope.rollback().await;
                return ApiResponse::not_found(&format!(
                    "入库明细不存在或不属于该入库单: {}",
                    item.item_id
                ));
            }
            Err(e) => {
                tracing::error!("更新入库明细失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("入库操作失败");
            }
        }

        // 实收 0 的行不产生库存与流水，否则每张单都会留下 0 数量的库存行和 0 流水。
        if requested_quality == InboundItemQualityStatus::Qualified && item.received_quantity > 0.0
        {
            let upsert = sqlx::query(only_own_schema_query!(
                "wms",
                r#"
                INSERT INTO wms.inventory (organization_id, warehouse_id, location_id,
                                          material_code, material_name, specification,
                                          batch_number, quantity, unit, available_quantity,
                                          quality_status, created_at, updated_at, tenant_id)
                SELECT i.org_id, i.warehouse_id, io.location_id,
                       io.material_code, io.material_name, io.specification,
                       io.batch_number, $1, io.unit, $1, 'qualified', NOW(), NOW(), $3
                FROM wms.inbound_order_items io
                JOIN wms.inbound_orders i ON io.order_id = i.id
                WHERE io.id = $2 AND io.tenant_id = $3
                ON CONFLICT (organization_id, warehouse_id, material_code, (COALESCE(batch_number, '')))
                    WHERE deleted_at IS NULL
                DO UPDATE SET
                    quantity = wms.inventory.quantity + EXCLUDED.quantity,
                    available_quantity = wms.inventory.available_quantity + EXCLUDED.available_quantity,
                    updated_at = NOW()
                WHERE wms.inventory.tenant_id = $3
                "#
            ))
            .bind(item.received_quantity)
            .bind(item.item_id)
            .bind(tenant)
            .execute(&mut scope)
            .await;
            match upsert {
                Ok(r) if r.rows_affected() == 1 => {}
                Ok(_) => {
                    tracing::error!("入库库存写入 0 行: item_id={}", item.item_id);
                    let _ = scope.rollback().await;
                    return ApiResponse::server_error("入库库存写入失败");
                }
                Err(e) => {
                    tracing::error!("入库库存写入失败: {}", e);
                    let _ = scope.rollback().await;
                    return ApiResponse::server_error("入库库存写入失败");
                }
            }

            // V19.8: 入库收货时同步写入 inventory_movements（失败即回滚）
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
                    $1, $2, $3, 'inbound', $4, 'inbound_order',
                    NULL, io.material_code, io.material_name, $5,
                    NULL, io.location_id, NULL, i.warehouse_id,
                    'completed', $6, $7, $6, $6
                FROM wms.inbound_order_items io
                JOIN wms.inbound_orders i ON io.order_id = i.id
                WHERE io.id = $8 AND io.tenant_id = $3
                "#
            ))
            .bind(movement_id)
            .bind(&movement_no)
            .bind(tenant)
            .bind(id.to_string())
            .bind(item.received_quantity)
            .bind(now)
            .bind(format!("入库收货：订单 {}", id))
            .bind(item.item_id)
            .execute(&mut scope)
            .await;
            match movement {
                Ok(r) if r.rows_affected() == 1 => {}
                Ok(_) => {
                    tracing::error!("入库 movement 写入 0 行: item_id={}", item.item_id);
                    let _ = scope.rollback().await;
                    return ApiResponse::server_error("入库移动记录写入失败");
                }
                Err(e) => {
                    tracing::error!("入库 movement 写入失败: {}", e);
                    let _ = scope.rollback().await;
                    return ApiResponse::server_error("入库移动记录写入失败");
                }
            }
        }
    }

    // 单头实收量按明细汇总回写，而不是写本次请求的合计：
    // 否则任何一次「部分提交」都会把单头数量改成局部值，与明细永久对不上。
    let status_updated = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.inbound_orders SET
            status = $4, actual_arrival_date = $1,
            received_quantity = COALESCE((
                SELECT SUM(io.received_quantity) FROM wms.inbound_order_items io
                WHERE io.order_id = inbound_orders.id AND io.tenant_id = $3 AND io.deleted_at IS NULL
            ), 0),
            updated_at = $1
        WHERE id = $2 AND tenant_id = $3 AND deleted_at IS NULL
          AND status = $5
        "#
    ))
    .bind(now)
    .bind(id)
    .bind(tenant)
    .bind(InboundStatus::Received.as_db_str())
    .bind(InboundStatus::Confirmed.as_db_str())
    .execute(&mut scope)
    .await;
    match status_updated {
        Ok(r) if r.rows_affected() == 1 => {}
        Ok(_) => {
            let _ = scope.rollback().await;
            return ApiResponse::conflict("入库单不存在或当前状态不允许收货");
        }
        Err(e) => {
            tracing::error!("更新入库单状态失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("入库操作失败");
        }
    }

    // B 路线：提交归请求中间件（2xx 才落库，非 2xx 统一回滚），这里只结束写入作用域。
    drop(scope);
    txn_timer.finish();

    // 回读与被读的写入在同一请求事务里：读的是自己刚写、尚未提交的行，
    // 既不会出现「提交后空窗」，也不必再开一条只读连接。
    let mut read_scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启入库回读作用域失败: {}", e);
            return ApiResponse::server_error("入库失败");
        }
    };

    let order_result = sqlx::query_as::<_, InboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id AS tenant_id, order_number, order_type,
               reference_number, reference_type, warehouse_id, COALESCE(warehouse_name, (SELECT w.warehouse_name FROM wms.warehouses w WHERE w.id = inbound_orders.warehouse_id AND w.deleted_at IS NULL)) AS warehouse_name,
               supplier_id, supplier_name, supplier_code,
               purchase_order_id, purchase_order_number,
               production_order_id, production_order_number,
               customer_id, customer_name, customer_order_number,
               COALESCE(order_date, created_at) AS order_date,
               expected_arrival_date, actual_arrival_date, received_date,
               expected_arrival_date AS expected_arrival, expected_arrival_date AS expected_date, actual_arrival_date AS actual_arrival,
               carrier, carrier_code, vehicle_number, driver_name, driver_phone,
               total_items, total_quantity::float8 AS total_quantity, received_quantity::float8 AS received_quantity, rejected_quantity::float8 AS rejected_quantity,
               total_weight::float8 AS total_weight, total_volume::float8 AS total_volume, total_value::float8 AS total_value, total_value::float8 AS total_amount,
               priority, status, receiver, receiver_id, receiving_team,
               inspection_required, inspection_status, inspection_result, inspector, inspection_date,
               notes, notes AS remarks, quality_check_notes, receiving_notes, special_instructions,
               created_by, updated_by, approved_by, approved_at, tenant_id AS organization_id,
               created_at, updated_at
        FROM wms.inbound_orders WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_one(&mut read_scope)
    .await;

    let (response, status_str, error_msg, response_data) = match order_result {
        Ok(order) => {
            // P3 事件驱动规范化：入库收货完成后按收货明细逐条发布 WmsInventoryItemReceived 事件，
            // 通知 SCM（采购履约）/Finance（应付确认）。
            // P1-2 修复：数量与物料以收货明细为准，禁止用订单金额(total_amount)填充；
            // payload 本身为库存项(item)级契约，逐条发射使下游按物料对账/应付确认可用。
            if let Some(ref publisher) = state.event_publisher {
                // 查询本次收货明细的真实物料字段。inbound_order_items 无 material_id 列，
                // 与既有 wms.inventory_movements 写入保持一致，material_id 置 None。
                let line_ids: Vec<Uuid> = items.iter().map(|i| i.item_id).collect();
                let line_rows = sqlx::query(only_own_schema_query!(
                    "wms",
                    r#"
                    SELECT id, material_code, material_name, unit
                    FROM wms.inbound_order_items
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
                        let line_id: Uuid = row.try_get::<Uuid, _>("id").unwrap_or_default();
                        if line_id.is_nil() {
                            continue;
                        }
                        let material_code: String =
                            row.try_get("material_code").unwrap_or_default();
                        let material_name: String =
                            row.try_get("material_name").unwrap_or_default();
                        let unit: String = row.try_get("unit").unwrap_or_default();
                        lines_by_id.insert(line_id, (material_code, material_name, unit));
                    }
                }

                // 与请求中的收货数量配对：每条明细一个事件（真实数量 + 真实物料）。
                // 与库存入账口径一致：仅 qualified 明细产生入库库存事件。
                let events: Vec<(String, String, String, f64)> = items
                    .iter()
                    .filter_map(|req| {
                        if req.quality_status != "qualified" {
                            return None;
                        }
                        let (code, name, unit) = lines_by_id.get(&req.item_id)?;
                        Some((
                            code.clone(),
                            name.clone(),
                            unit.clone(),
                            req.received_quantity,
                        ))
                    })
                    .collect();

                // B 路线：写已并入请求事务（提交在 handler 返回之后），事件改挂提交后发布，
                // 避免下游「先收到事件、后看到数据」。
                let inbound_id = order.id;
                let inbound_no = order.order_number.clone();
                let warehouse_id = order.warehouse_id;
                let supplier_id = order.supplier_id;
                let tenant_id = order.tenant_id;
                let reference_order_id = Some(order.id);
                let received_at_val = order.actual_arrival.or_else(|| Some(Utc::now()));
                let payloads: Vec<WmsInventoryItemReceivedPayload> = events
                    .into_iter()
                    .map(|(material_code, material_name, unit, quantity)| {
                        WmsInventoryItemReceivedPayload {
                            inbound_id,
                            inbound_no: inbound_no.clone(),
                            warehouse_id,
                            warehouse_name: None,
                            material_id: None,
                            material_code,
                            material_name,
                            quantity,
                            unit: Some(unit),
                            quality_status: Some("qualified".to_string()),
                            reference_order_id,
                            reference_order_no: None,
                            supplier_id,
                            supplier_name: None,
                            received_by: None,
                            received_at: received_at_val,
                            tenant_id,
                        }
                    })
                    .collect();
                publish_all_after_commit(publisher, EventType::WmsInventoryItemReceived, payloads)
                    .await;
            }

            let order_json = serde_json::to_value(order.clone()).ok();
            (
                ApiResponse::success(
                    serde_json::json!({ "order": order, "message": "入库完成" }),
                    "入库成功",
                ),
                "success",
                None,
                order_json,
            )
        }
        Err(e) => {
            tracing::error!("获取入库订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("入库失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "inbound_order".to_string(),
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
    security(("BearerAuth" = ["wms:inbound:write"])),
    path = "/api/wms/inbound-orders/{id}/complete",
    tag = "wms",
    responses(
        (status = 200, description = "完成成功", body = InboundOrder, content_type = "application/json"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn complete_inbound_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<InboundOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InboundWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let now = Utc::now();
    let target_status = InboundStatus::Completed;
    let from_status = InboundStatus::Received;

    let result = sqlx::query_as::<_, InboundOrder>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.inbound_orders SET
            status = $3, updated_at = $2
        WHERE id = $1 AND status = $4 AND deleted_at IS NULL
        RETURNING id, tenant_id AS tenant_id, order_number, order_type,
                  reference_number, reference_type, warehouse_id, COALESCE(warehouse_name, (SELECT w.warehouse_name FROM wms.warehouses w WHERE w.id = inbound_orders.warehouse_id AND w.deleted_at IS NULL)) AS warehouse_name,
                  supplier_id, supplier_name, supplier_code,
                  purchase_order_id, purchase_order_number,
                  production_order_id, production_order_number,
                  customer_id, customer_name, customer_order_number,
                  COALESCE(order_date, created_at) AS order_date,
                  expected_arrival_date, actual_arrival_date, received_date,
                  expected_arrival_date AS expected_arrival, expected_arrival_date AS expected_date, actual_arrival_date AS actual_arrival,
                  carrier, carrier_code, vehicle_number, driver_name, driver_phone,
                  total_items, total_quantity::float8 AS total_quantity, received_quantity::float8 AS received_quantity, rejected_quantity::float8 AS rejected_quantity,
                  total_weight::float8 AS total_weight, total_volume::float8 AS total_volume, total_value::float8 AS total_value, total_value::float8 AS total_amount,
                  priority, status, receiver, receiver_id, receiving_team,
                  inspection_required, inspection_status, inspection_result, inspector, inspection_date,
                  notes, notes AS remarks, quality_check_notes, receiving_notes, special_instructions,
                  created_by, updated_by, approved_by, approved_at, tenant_id AS organization_id,
                  created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(now)
    .bind(target_status.as_db_str())
    .bind(from_status.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(order) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("入库订单事务提交失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "入库订单完成失败".to_string(),
                    ));
                }
            }
            (
                ApiResponse::success(order.clone(), "入库订单完成"),
                "success",
                None,
            )
        }
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::conflict("入库单状态已被并发修改，请刷新后重试"),
            "conflict",
            Some("入库单状态已被并发修改".to_string()),
        ),
        Err(e) => {
            tracing::error!("完成入库订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("完成入库订单失败".to_string())),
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
        "inbound_order".to_string(),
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

#[derive(Debug, serde::Deserialize, ToSchema)]
pub struct ApprovalRequest {
    pub operator: String,
    pub comment: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inbound:write"])),
    path = "/api/wms/inbound-orders/{id}/approval/start",
    tag = "WMS - Inbound",
    request_body = ApprovalRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn start_inbound_approval(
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
    match check_permission(&state.db, &claims, &ModulePermission::InboundApprove).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let current = sqlx::query(
        only_own_schema_query!("wms", "SELECT status FROM wms.inbound_orders WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2"),
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    match current {
        Ok(row) => {
            let raw_status = row.get::<Option<String>, _>("status").unwrap_or_default();
            let current_status = match InboundStatus::from_db_str(&raw_status) {
                Ok(status) => status,
                Err(msg) => return ApiResponse::bad_request(&msg),
            };
            if !current_status.requires_approval(InboundStatus::Completed) {
                return ApiResponse::bad_request("当前状态无需审批");
            }
            if let Err(e) = crate::models::audit_log::log_approval_event(
                &mut **txn,
                &tenant_id.to_string(),
                "inbound_order",
                &id.to_string(),
                "start_approval",
                &req.operator,
                current_status.as_db_str(),
                current_status.as_db_str(),
                req.comment.as_deref(),
            )
            .await
            {
                tracing::warn!("审计日志写入失败: {}", e);
            }
            ApiResponse::success(
                serde_json::json!({
                    "status": current_status.as_db_str(),
                    "approval_started": true
                }),
                "审批启动成功",
            )
        }
        // fetch_one 的 Err 同时代表「无此行」和「查询失败」，必须分开：
        // 前者 404，后者 500，不能把库故障说成单据不存在。
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("入库单不存在"),
        Err(e) => {
            tracing::error!("查询入库单状态失败: {}", e);
            ApiResponse::from(TopemsError::Internal("查询入库单状态失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inbound:write"])),
    path = "/api/wms/inbound-orders/{id}/approval/approve",
    tag = "WMS - Inbound",
    request_body = ApprovalRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn approve_inbound(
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
    match check_permission(&state.db, &claims, &ModulePermission::InboundApprove).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let current = sqlx::query(
        only_own_schema_query!("wms", "SELECT status FROM wms.inbound_orders WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2"),
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    match current {
        Ok(row) => {
            let raw_status = row.get::<Option<String>, _>("status").unwrap_or_default();
            let current_status = match InboundStatus::from_db_str(&raw_status) {
                Ok(status) => status,
                Err(msg) => return ApiResponse::bad_request(&msg),
            };
            let target_status = InboundStatus::Completed;
            if let Err(e) = current_status.can_transition_to(target_status) {
                return ApiResponse::conflict(&format!("当前状态不允许审批通过: {e}"));
            }
            let result = sqlx::query(
                only_own_schema_query!("wms", "UPDATE wms.inbound_orders SET status = $3, updated_at = NOW() WHERE id = $1 AND tenant_id = $2 AND status = $4 AND deleted_at IS NULL RETURNING id"),
            )
            .bind(id)
            .bind(tenant_id)
            .bind(target_status.as_db_str())
            .bind(current_status.as_db_str())
            .fetch_one(&mut **txn)
            .await;
            match result {
                Ok(_) => {
                    if let Err(e) = crate::models::audit_log::log_approval_event(
                        &mut **txn,
                        &tenant_id.to_string(),
                        "inbound_order",
                        &id.to_string(),
                        "approve",
                        &req.operator,
                        current_status.as_db_str(),
                        target_status.as_db_str(),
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
                        serde_json::json!({"id": id, "status": target_status.as_db_str()}),
                        "审批通过",
                    )
                }
                Err(sqlx::Error::RowNotFound) => {
                    ApiResponse::conflict("入库单状态已被并发修改，请刷新后重试")
                }
                Err(e) => {
                    tracing::error!("审批入库单失败: {}", e);
                    ApiResponse::server_error("审批失败")
                }
            }
        }
        // fetch_one 的 Err 同时代表「无此行」和「查询失败」，必须分开：
        // 前者 404，后者 500，不能把库故障说成单据不存在。
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("入库单不存在"),
        Err(e) => {
            tracing::error!("查询入库单状态失败: {}", e);
            ApiResponse::from(TopemsError::Internal("查询入库单状态失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inbound:write"])),
    path = "/api/wms/inbound-orders/{id}/approval/reject",
    tag = "WMS - Inbound",
    request_body = ApprovalRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn reject_inbound(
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
    match check_permission(&state.db, &claims, &ModulePermission::InboundApprove).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let current = sqlx::query(
        only_own_schema_query!("wms", "SELECT status FROM wms.inbound_orders WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2"),
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    match current {
        Ok(row) => {
            let raw_status = row.get::<Option<String>, _>("status").unwrap_or_default();
            let current_status = match InboundStatus::from_db_str(&raw_status) {
                Ok(status) => status,
                Err(msg) => return ApiResponse::bad_request(&msg),
            };
            let target_status = InboundStatus::Confirmed;
            if let Err(e) = current_status.can_transition_to(target_status) {
                return ApiResponse::conflict(&format!("当前状态不允许驳回回流: {e}"));
            }
            let result = sqlx::query(
                only_own_schema_query!("wms", "UPDATE wms.inbound_orders SET status = $3, updated_at = NOW() WHERE id = $1 AND tenant_id = $2 AND status = $4 AND deleted_at IS NULL RETURNING id"),
            )
            .bind(id)
            .bind(tenant_id)
            .bind(target_status.as_db_str())
            .bind(current_status.as_db_str())
            .fetch_one(&mut **txn)
            .await;
            match result {
                Ok(_) => {
                    if let Err(e) = crate::models::audit_log::log_approval_event(
                        &mut **txn,
                        &tenant_id.to_string(),
                        "inbound_order",
                        &id.to_string(),
                        "reject",
                        &req.operator,
                        current_status.as_db_str(),
                        target_status.as_db_str(),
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
                        serde_json::json!({"id": id, "status": target_status.as_db_str()}),
                        "审批驳回，回流至 confirmed",
                    )
                }
                Err(sqlx::Error::RowNotFound) => {
                    ApiResponse::conflict("入库单状态已被并发修改，请刷新后重试")
                }
                Err(e) => {
                    tracing::error!("驳回入库单失败: {}", e);
                    ApiResponse::server_error("驳回失败")
                }
            }
        }
        // fetch_one 的 Err 同时代表「无此行」和「查询失败」，必须分开：
        // 前者 404，后者 500，不能把库故障说成单据不存在。
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("入库单不存在"),
        Err(e) => {
            tracing::error!("查询入库单状态失败: {}", e);
            ApiResponse::from(TopemsError::Internal("查询入库单状态失败".to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inbound_order_item_request_serialization() {
        let item = InboundOrderItemRequest {
            line_number: Some(1),
            material_code: "MAT001".to_string(),
            material_name: "测试物料".to_string(),
            material_type: Some("raw_material".to_string()),
            specification: Some("规格A".to_string()),
            batch_number: Some("BATCH001".to_string()),
            lot_number: Some("LOT001".to_string()),
            serial_number: Some("SN001".to_string()),
            expected_quantity: 100.0,
            unit: "PCS".to_string(),
            location_id: None,
            unit_price: rust_decimal::Decimal::from_f64_retain(10.5),
            remarks: Some("测试备注".to_string()),
        };
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["line_number"], 1);
        assert_eq!(json["material_code"], "MAT001");
        assert_eq!(json["material_name"], "测试物料");
        assert_eq!(json["material_type"], "raw_material");
        assert_eq!(json["expected_quantity"], 100.0);
        assert_eq!(json["unit"], "PCS");
        assert_eq!(json["unit_price"], "10.5");
    }

    #[test]
    fn test_inbound_order_item_request_minimal() {
        let item = InboundOrderItemRequest {
            line_number: None,
            material_code: "MAT002".to_string(),
            material_name: "简单物料".to_string(),
            material_type: None,
            specification: None,
            batch_number: None,
            lot_number: None,
            serial_number: None,
            expected_quantity: 50.0,
            unit: "KG".to_string(),
            location_id: None,
            unit_price: None,
            remarks: None,
        };
        let json = serde_json::to_value(&item).unwrap();
        assert_eq!(json["material_code"], "MAT002");
        assert_eq!(json["expected_quantity"], 50.0);
        assert_eq!(json["unit"], "KG");
        assert!(json["line_number"].is_null());
        assert!(json["material_type"].is_null());
        assert!(json["unit_price"].is_null());
    }

    #[test]
    fn test_inbound_order_item_request_deserialize() {
        let json = r#"{
            "line_number": 2,
            "material_code": "MAT003",
            "material_name": "反序列化物料",
            "material_type": "finished_goods",
            "expected_quantity": 200.0,
            "unit": "BOX",
            "unit_price": 25.0
        }"#;
        let item: InboundOrderItemRequest = serde_json::from_str(json).unwrap();
        assert_eq!(item.line_number, Some(2));
        assert_eq!(item.material_code, "MAT003");
        assert_eq!(item.material_name, "反序列化物料");
        assert_eq!(item.material_type.as_deref(), Some("finished_goods"));
        assert_eq!(item.expected_quantity, 200.0);
        assert_eq!(item.unit, "BOX");
        assert_eq!(item.unit_price, Some(rust_decimal::Decimal::new(25, 0)));
        assert!(item.batch_number.is_none());
        assert!(item.remarks.is_none());
    }

    #[test]
    fn test_receive_item_request_serialization() {
        let request = ReceiveItemRequest {
            item_id: Uuid::nil(),
            received_quantity: 95.0,
            quality_status: "qualified".to_string(),
            remarks: Some("质检合格".to_string()),
        };
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["received_quantity"], 95.0);
        assert_eq!(json["quality_status"], "qualified");
        assert_eq!(json["remarks"], "质检合格");
    }

    #[test]
    fn test_receive_item_request_minimal() {
        let request = ReceiveItemRequest {
            item_id: Uuid::nil(),
            received_quantity: 100.0,
            quality_status: "pending".to_string(),
            remarks: None,
        };
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["received_quantity"], 100.0);
        assert_eq!(json["quality_status"], "pending");
        assert!(json["remarks"].is_null());
    }

    #[test]
    fn test_receive_item_request_deserialize() {
        let json = r#"{
            "item_id": "00000000-0000-0000-0000-000000000000",
            "received_quantity": 80.0,
            "quality_status": "rejected",
            "remarks": "质量不合格"
        }"#;
        let request: ReceiveItemRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.received_quantity, 80.0);
        assert_eq!(request.quality_status, "rejected");
        assert_eq!(request.remarks.as_deref(), Some("质量不合格"));
    }

    #[test]
    fn test_approval_request_deserialize() {
        let json = r#"{
            "operator": "admin",
            "comment": "同意入库"
        }"#;
        let request: ApprovalRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.operator, "admin");
        assert_eq!(request.comment.as_deref(), Some("同意入库"));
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
            "comment": "数量不符，驳回"
        }"#;
        let request: ApprovalRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.operator, "auditor");
        assert_eq!(request.comment.as_deref(), Some("数量不符，驳回"));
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
        assert_eq!(like_pattern(Some("  PO-1 ")), Some("%PO-1%".to_string()));
        assert_eq!(like_pattern(Some("50%")), Some("%50\\%%".to_string()));
    }
}
