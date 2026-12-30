use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::models::transfer_order::*;
use crate::modules::transfer_status::{TransferItemStatus, TransferOrderStatus};
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::publish::publish_all_after_commit;
use crate::shared::scope::{arm_short_txn, movement_no, tenant_of, wms_db, ShortTxnTimer};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::require_tenant;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use topems_shared_event::event::{EventType, WmsWarehouseTransferCompletedPayload};

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route("/transfers", get(list_transfers).post(create_transfer))
        .route(
            "/transfers/{id}",
            get(get_transfer)
                .put(update_transfer)
                .delete(delete_transfer),
        )
        .route("/transfers/{id}/items", get(list_transfer_items))
        .route("/transfers/{id}/confirm", post(confirm_transfer))
        .route("/transfers/{id}/ship", post(ship_transfer))
        .route("/transfers/{id}/receive", post(receive_transfer))
        .route("/transfers/{id}/complete", post(complete_transfer))
        .route(
            "/transfers/{id}/approval/start",
            post(start_transfer_approval),
        )
        .route("/transfers/{id}/approval/approve", post(approve_transfer))
        .route("/transfers/{id}/approval/reject", post(reject_transfer))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:transfer:read"])),
    path = "/api/wms/transfers",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn list_transfers(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<TransferOrderQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let status_filter: Option<String> = match params.status.as_deref() {
        Some(raw) if raw != "all" && !raw.trim().is_empty() => {
            match TransferOrderStatus::from_db_str(raw) {
                Ok(status) => Some(status.as_db_str().to_string()),
                Err(msg) => return ApiResponse::bad_request(&msg),
            }
        }
        _ => None,
    };
    let canonical_statuses: Vec<String> = TransferOrderStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();

    let result = sqlx::query_as::<_, TransferOrder>(
        only_own_schema_query!("wms", r#"
        SELECT id, tenant_id, order_number, transfer_type, from_warehouse_id, to_warehouse_id, status, created_by, approved_by, approved_at, created_at, updated_at FROM wms.transfer_orders
        WHERE deleted_at IS NULL AND ($1::text IS NULL OR transfer_type = $1)
          AND ($2::uuid IS NULL OR from_warehouse_id = $2)
          AND ($3::uuid IS NULL OR to_warehouse_id = $3)
          AND ($4::text IS NULL OR status = $4)
          AND status = ANY($7::text[])
        ORDER BY created_at DESC
        LIMIT $5 OFFSET $6
        "#),
    )
    .bind(&params.transfer_type)
    .bind(params.from_warehouse_id)
    .bind(params.to_warehouse_id)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(&canonical_statuses)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(transfers) => {
            let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.transfer_orders
                WHERE deleted_at IS NULL AND ($1::text IS NULL OR transfer_type = $1)
                  AND ($2::uuid IS NULL OR from_warehouse_id = $2)
                  AND ($3::uuid IS NULL OR to_warehouse_id = $3)
                  AND ($4::text IS NULL OR status = $4)
                  AND status = ANY($5::text[])
                "#
            ))
            .bind(&params.transfer_type)
            .bind(params.from_warehouse_id)
            .bind(params.to_warehouse_id)
            .bind(&status_filter)
            .bind(&canonical_statuses)
            .fetch_one(&mut **txn)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("获取调拨单总数失败: {}", e);
                    return ApiResponse::server_error("获取调拨单总数失败");
                }
            };

            // 姓名解析是一次外部只读调用，先释放 RLS 事务锁再解析，避免把 HTTP 拖进事务。
            drop(guard);
            let mut transfers = transfers;
            let approver_ids: Vec<Uuid> =
                transfers.iter().filter_map(|row| row.approved_by).collect();
            let approver_names =
                crate::shared::user_directory::resolve_names(&headers, &approver_ids).await;
            for row in &mut transfers {
                row.approved_by_name = row
                    .approved_by
                    .and_then(|id| approver_names.get(&id).cloned());
            }
            ApiResponse::success(
                serde_json::json!({
                    "items": transfers,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取调拨单列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取调拨单列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取调拨单列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:transfer:write"])),
    path = "/api/wms/transfers",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn create_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateTransferOrderRequest>,
) -> ApiResponse<TransferOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let id = Uuid::new_v4();
    let order_number = format!(
        "TF{}{}",
        chrono::Local::now().format("%Y%m%d%H%M%S"),
        id.simple().to_string().get(..4).unwrap_or("0000")
    );
    let now = Utc::now();
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    // wms.transfer_orders 上没有外键，起止仓存在性/归属/同仓在这里兜住，
    // 否则可创建出指向不存在仓库、或他租户仓库的调拨单。
    if req.from_warehouse_id == req.to_warehouse_id {
        return ApiResponse::bad_request("调出仓库与调入仓库不能相同");
    }
    for (label, warehouse_id) in [
        ("调出仓库", req.from_warehouse_id),
        ("调入仓库", req.to_warehouse_id),
    ] {
        let existed = sqlx::query_scalar::<_, i32>(only_own_schema_query!(
            "wms",
            "SELECT 1 FROM wms.warehouses WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(warehouse_id)
        .bind(tenant_id)
        .fetch_optional(&mut **txn)
        .await;
        match existed {
            Ok(Some(_)) => {}
            Ok(None) => {
                return ApiResponse::bad_request(&format!("{}不存在或不属于当前租户", label))
            }
            Err(e) => {
                tracing::error!("校验{}失败: {}", label, e);
                return ApiResponse::from(TopemsError::Internal("创建调拨单失败".to_string()));
            }
        }
    }

    let result = sqlx::query_as::<_, TransferOrder>(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.transfer_orders (
            id, order_number, transfer_type, from_warehouse_id, from_location_id,
            to_warehouse_id, to_location_id, status, planned_date, transporter,
            priority, remarks, created_at, updated_at, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
        RETURNING *
        "#
    ))
    .bind(id)
    .bind(&order_number)
    .bind(req.transfer_type.as_deref().unwrap_or("inter_warehouse"))
    .bind(req.from_warehouse_id)
    .bind(req.from_location_id)
    .bind(req.to_warehouse_id)
    .bind(req.to_location_id)
    .bind(TransferOrderStatus::DEFAULT.as_db_str())
    .bind(&req.planned_date)
    .bind(&req.transporter)
    .bind(&req.priority)
    .bind(&req.remarks)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(mut transfer) => {
            let mut line_number = 1;
            for item in req.items {
                let item_id = Uuid::new_v4();
                let total_amount = item
                    .unit_price
                    .map(|p| p * rust_decimal::Decimal::from(item.planned_quantity));

                let inserted = sqlx::query(
                    only_own_schema_query!("wms", r#"
                    INSERT INTO wms.transfer_order_items (
                        id, transfer_id, line_number, sku, material_name, specification,
                        batch_number, unit, planned_quantity, shipped_quantity, received_quantity,
                        unit_price, total_amount, from_location_id, to_location_id, remarks,
                        status, created_at, updated_at, tenant_id
                    ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20)
                    "#),
                )
                .bind(item_id)
                .bind(id)
                .bind(line_number)
                .bind(&item.sku)
                .bind(&item.material_name)
                .bind(&item.specification)
                .bind(&item.batch_number)
                .bind(&item.unit)
                .bind(item.planned_quantity)
                .bind(0)
                .bind(0)
                .bind(item.unit_price)
                .bind(total_amount)
                .bind(item.from_location_id)
                .bind(item.to_location_id)
                .bind(&item.remarks)
                .bind(TransferItemStatus::DEFAULT.as_db_str())
                .bind(now)
                .bind(now)
                .bind(tenant_id)
                .execute(&mut **txn)
                .await;

                if let Err(e) = inserted {
                    tracing::error!("写入调拨明细失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "创建调拨单失败：明细写入失败".to_string(),
                    ));
                }

                line_number += 1;
            }

            // SUM(bigint) 在 PostgreSQL 返回 numeric，必须显式收敛到 bigint/numeric(18,4) 才能解码
            let totals = sqlx::query_as::<_, (i64, rust_decimal::Decimal)>(only_own_schema_query!(
                "wms",
                "SELECT COALESCE(SUM(planned_quantity), 0)::bigint,
                        COALESCE(SUM(total_amount), 0)::numeric(18,4)
                 FROM wms.transfer_order_items
                 WHERE transfer_id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
            ))
            .bind(id)
            .bind(tenant_id)
            .fetch_one(&mut **txn)
            .await;
            let (total_qty, total_amount) = match totals {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("汇总调拨明细失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "创建调拨单失败：汇总明细失败".to_string(),
                    ));
                }
            };

            // 汇总值必须回写主表，否则列表/详情恒为 0/NULL（此前只改了内存里的响应对象）
            let totals_written = sqlx::query(only_own_schema_query!(
                "wms",
                "UPDATE wms.transfer_orders SET total_quantity = $2, total_amount = $3, updated_at = $4
                 WHERE id = $1 AND tenant_id = $5 AND deleted_at IS NULL"
            ))
            .bind(id)
            .bind(total_qty)
            .bind(total_amount)
            .bind(now)
            .bind(tenant_id)
            .execute(&mut **txn)
            .await;
            match totals_written {
                Ok(r) if r.rows_affected() == 1 => {}
                Ok(_) => {
                    return ApiResponse::from(TopemsError::Internal(
                        "创建调拨单失败：汇总回写失败".to_string(),
                    ))
                }
                Err(e) => {
                    tracing::error!("回写调拨汇总失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "创建调拨单失败：汇总回写失败".to_string(),
                    ));
                }
            }

            transfer.total_quantity = Some(total_qty);
            transfer.total_amount = Some(total_amount);

            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(transfer, "创建调拨单成功")
        }
        Err(e) => {
            tracing::error!("创建调拨单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("创建调拨单失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:transfer:read"])),
    path = "/api/wms/transfers/{id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn get_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
) -> ApiResponse<TransferOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let transfer_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的调拨单ID".to_string()))
        }
    };

    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let canonical_statuses: Vec<String> = TransferOrderStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let result = sqlx::query_as::<_, TransferOrder>(
        only_own_schema_query!("wms", "SELECT id, tenant_id, order_number, transfer_type, from_warehouse_id, to_warehouse_id, status, created_by, approved_by, approved_at, created_at, updated_at FROM wms.transfer_orders WHERE deleted_at IS NULL AND tenant_id = $3 AND status = ANY($2::text[]) AND id = $1"),
    )
    .bind(transfer_id)
    .bind(&canonical_statuses)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(mut transfer)) => {
            drop(guard);
            let approver_ids: Vec<Uuid> = transfer.approved_by.into_iter().collect();
            let approver_names =
                crate::shared::user_directory::resolve_names(&headers, &approver_ids).await;
            transfer.approved_by_name = transfer
                .approved_by
                .and_then(|id| approver_names.get(&id).cloned());
            ApiResponse::success(transfer, "获取调拨单成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("调拨单不存在".to_string())),
        Err(e) => {
            tracing::error!("获取调拨单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取调拨单失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:transfer:read"])),
    path = "/api/wms/transfers/{id}/items",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn list_transfer_items(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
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
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let transfer_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的调拨单ID".to_string()))
        }
    };

    let result = sqlx::query_as::<_, TransferOrderItem>(only_own_schema_query!(
        "wms",
        r#"
            SELECT id, COALESCE(tenant_id, $2::uuid) AS tenant_id, transfer_id, line_number,
                   sku, material_name, specification, batch_number, unit,
                   planned_quantity, shipped_quantity, received_quantity,
                   unit_price, total_amount, from_location_id, to_location_id,
                   status, remarks, created_at, updated_at
            FROM wms.transfer_order_items
            WHERE transfer_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
            ORDER BY line_number
            "#
    ))
    .bind(transfer_id)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => ApiResponse::success(
            serde_json::json!({
                "items": items,
                "total": items.len()
            }),
            "获取调拨单明细成功",
        ),
        Err(e) => {
            tracing::error!("获取调拨单明细失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取调拨单明细失败".to_string()))
        }
    }
}

/// 宽松解析可选 UUID 字段：缺省/`null` 视为 None，非 UUID 字符串与错误类型显式报错。
///
/// 放在模块级而不是 handler 内部：`check-request-txn` 按 `fn` 行切块统计裸 `&mut **txn`，
/// 嵌套 fn 会把 handler 块截断，导致同块内的 `txn_arc.lock()` 失配、请求事务复用被误判为裸 txn。
fn optional_uuid(req: &serde_json::Value, key: &str) -> Result<Option<Uuid>, String> {
    match req.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(raw)) => Uuid::parse_str(raw)
            .map(Some)
            .map_err(|_| format!("{} 不是合法 UUID", key)),
        Some(_) => Err(format!("{} 必须是 UUID 字符串", key)),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:transfer:write"])),
    path = "/api/wms/transfers/{id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn update_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<TransferOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let transfer_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的调拨单ID".to_string()))
        }
    };

    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    // 原来 `req.get(k).and_then(as_str).and_then(parse.ok())` 在 UUID 非法/类型不是字符串时
    // 直接变成 None，等价于「静默忽略该字段」并返回成功；这里改成显式 400。
    let from_warehouse_id = match optional_uuid(&req, "from_warehouse_id") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let from_location_id = match optional_uuid(&req, "from_location_id") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let to_warehouse_id = match optional_uuid(&req, "to_warehouse_id") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let to_location_id = match optional_uuid(&req, "to_location_id") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    for (label, warehouse_id) in [
        ("调出仓库", from_warehouse_id),
        ("调入仓库", to_warehouse_id),
    ] {
        let Some(warehouse_id) = warehouse_id else {
            continue;
        };
        let existed = sqlx::query_scalar::<_, i32>(only_own_schema_query!(
            "wms",
            "SELECT 1 FROM wms.warehouses WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(warehouse_id)
        .bind(tenant)
        .fetch_optional(&mut **txn)
        .await;
        match existed {
            Ok(Some(_)) => {}
            Ok(None) => {
                return ApiResponse::bad_request(&format!("{}不存在或不属于当前租户", label))
            }
            Err(e) => {
                tracing::error!("校验{}失败: {}", label, e);
                return ApiResponse::from(TopemsError::Internal("更新调拨单失败".to_string()));
            }
        }
    }

    if req.get("status").is_some() {
        return ApiResponse::bad_request("调拨单状态请使用确认/发货/收货/完成接口");
    }
    let editable_statuses: Vec<String> = vec![
        TransferOrderStatus::Pending.as_db_str().to_string(),
        TransferOrderStatus::Confirmed.as_db_str().to_string(),
    ];

    let now = Utc::now();

    let result = sqlx::query_as::<_, TransferOrder>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.transfer_orders SET
            transfer_type = COALESCE($1, transfer_type),
            from_warehouse_id = COALESCE($2, from_warehouse_id),
            from_location_id = COALESCE($3, from_location_id),
            to_warehouse_id = COALESCE($4, to_warehouse_id),
            to_location_id = COALESCE($5, to_location_id),
            planned_date = COALESCE($6::date, planned_date),
            transporter = COALESCE($7, transporter),
            tracking_number = COALESCE($8, tracking_number),
            priority = COALESCE($9, priority),
            remarks = COALESCE($10, remarks),
            updated_at = $11
        WHERE id = $12 AND status = ANY($13::text[]) AND tenant_id = $14 AND deleted_at IS NULL
        RETURNING *
        "#
    ))
    .bind(req.get("transfer_type").and_then(|v| v.as_str()))
    .bind(from_warehouse_id)
    .bind(from_location_id)
    .bind(to_warehouse_id)
    .bind(to_location_id)
    .bind(req.get("planned_date").and_then(|v| v.as_str()))
    .bind(req.get("transporter").and_then(|v| v.as_str()))
    .bind(req.get("tracking_number").and_then(|v| v.as_str()))
    .bind(req.get("priority").and_then(|v| v.as_str()))
    .bind(req.get("remarks").and_then(|v| v.as_str()))
    .bind(now)
    .bind(transfer_id)
    .bind(&editable_statuses)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(transfer) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(transfer, "更新调拨单成功")
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::conflict("调拨单状态已变化，请刷新后重试"),
        Err(e) => {
            tracing::error!("更新调拨单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("更新调拨单失败".to_string()))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["wms:transfer:write"])),
    path = "/api/wms/transfers/{id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let transfer_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的调拨单ID".to_string()))
        }
    };

    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let deletable_statuses: Vec<String> = vec![
        TransferOrderStatus::Pending.as_db_str().to_string(),
        TransferOrderStatus::Cancelled.as_db_str().to_string(),
    ];

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        "UPDATE wms.transfer_orders SET deleted_at = NOW() WHERE id = $1 AND status = ANY($2::text[]) AND tenant_id = $3 AND deleted_at IS NULL"
    ))
    .bind(transfer_id)
    .bind(&deletable_statuses)
    .bind(tenant)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            // 主单是软删，明细原来物理 DELETE 且不带租户；改成同样软删并限定租户，
            // 避免历史单据的明细被真实抹掉、也无法追溯。
            let result = sqlx::query(only_own_schema_query!(
                "wms",
                "UPDATE wms.transfer_order_items SET deleted_at = NOW(), updated_at = NOW()
                 WHERE transfer_id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
            ))
            .bind(transfer_id)
            .bind(tenant)
            .execute(&mut **txn)
            .await;

            if let Err(e) = result {
                tracing::error!("删除调拨单明细失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("删除调拨单失败".to_string()));
            }
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success("".to_string(), "删除调拨单成功")
        }
        Ok(_) => ApiResponse::conflict("调拨单不存在或当前状态不允许删除"),
        Err(e) => {
            tracing::error!("删除调拨单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除调拨单失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:transfer:write"])),
    path = "/api/wms/transfers/{id}/confirm",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn confirm_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<TransferOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let transfer_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的调拨单ID".to_string()))
        }
    };

    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let now = Utc::now();

    let result = sqlx::query_as::<_, TransferOrder>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.transfer_orders SET
            status = $1,
            updated_at = $2
        WHERE id = $3 AND status = $4 AND tenant_id = $5 AND deleted_at IS NULL
        RETURNING *
        "#
    ))
    .bind(TransferOrderStatus::Confirmed.as_db_str())
    .bind(now)
    .bind(transfer_id)
    .bind(TransferOrderStatus::Pending.as_db_str())
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(transfer)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(transfer, "确认调拨单成功")
        }
        Ok(None) => ApiResponse::conflict("调拨单不存在或当前状态不允许确认"),
        Err(e) => {
            tracing::error!("确认调拨单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("确认调拨单失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:transfer:write"])),
    path = "/api/wms/transfers/{id}/ship",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn ship_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<TransferOrder> {
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let transfer_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的调拨单ID".to_string()))
        }
    };
    let now = Utc::now();

    // B 路线（DEC-WMS-B-01 窗口已开）：写路径并入请求事务，行锁持有期延长到请求收尾。
    let txn_timer = ShortTxnTimer::start("transfer.ship");
    let db = wms_db(&state.db);
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("请求事务不可用");
    };
    let mut scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启调拨发货作用域失败: {}", e);
            return ApiResponse::server_error("开启事务失败");
        }
    };
    if let Err(e) = arm_short_txn(&mut scope).await {
        tracing::error!("设置短事务 lock_timeout 失败: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::server_error("开启事务失败");
    }

    let order: Option<(String, Uuid)> = match sqlx::query_as(only_own_schema_query!(
        "wms",
        r#"
        SELECT status, from_warehouse_id FROM wms.transfer_orders
        WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(transfer_id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("锁定调拨单失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::Internal("发货失败".to_string()));
        }
    };
    let (status, from_warehouse_id) = match order {
        Some(v) => v,
        None => {
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::ResourceNotFound("调拨单不存在".to_string()));
        }
    };
    let current_status = match TransferOrderStatus::from_db_str(&status) {
        Ok(status) => status,
        Err(msg) => {
            let _ = scope.rollback().await;
            return ApiResponse::conflict(&msg);
        }
    };
    if current_status != TransferOrderStatus::Confirmed {
        let _ = scope.rollback().await;
        return ApiResponse::conflict(&format!("调拨单当前状态不允许发货: {}", status));
    }
    let operator = claims.username.clone();

    // D1：发货真正扣减来源仓库存（带行锁，一次只锁一行）。
    let organization_id = sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
        "wms",
        r#"SELECT organization_id FROM wms.warehouses WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
    ))
    .bind(from_warehouse_id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;
    let organization_id = match organization_id {
        Ok(Some(Some(v))) => v,
        Ok(Some(None)) => return ApiResponse::conflict("仓库组织为空，无法继续"),
        Ok(None) => {
            let _ = scope.rollback().await;
            return ApiResponse::conflict("来源仓库不存在，无法发货");
        }
        Err(e) => {
            tracing::error!("查询来源仓库失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::Internal("发货失败".to_string()));
        }
    };

    let items: Vec<(Uuid, String, String, Option<String>, i64, Option<Uuid>)> =
        match sqlx::query_as(only_own_schema_query!(
            "wms",
            r#"
            SELECT id, sku, material_name, batch_number, planned_quantity, from_location_id
            FROM wms.transfer_order_items
            WHERE transfer_id = $1 AND tenant_id = $2 AND deleted_at IS NULL AND status = $3
            ORDER BY line_number
            "#
        ))
        .bind(transfer_id)
        .bind(tenant)
        .bind(TransferItemStatus::Pending.as_db_str())
        .fetch_all(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询调拨明细失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::from(TopemsError::Internal("发货失败".to_string()));
            }
        };
    if items.is_empty() {
        let _ = scope.rollback().await;
        return ApiResponse::conflict("调拨单没有待发货明细");
    }

    for (item_id, sku, material_name, batch_number, planned, from_location_id) in items {
        let stock_id = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
            "wms",
            r#"
            SELECT id FROM wms.inventory
            WHERE organization_id = $1
              AND warehouse_id = $2
              AND tenant_id = $3
              AND material_code = $4
              AND deleted_at IS NULL
              AND ($5::varchar IS NULL OR batch_number = $5::varchar)
              AND ($6::uuid IS NULL OR location_id = $6::uuid)
              AND available_quantity >= $7
            ORDER BY expiry_date NULLS LAST, created_at, id
            LIMIT 1
            FOR UPDATE
            "#
        ))
        .bind(organization_id)
        .bind(from_warehouse_id)
        .bind(tenant)
        .bind(&sku)
        .bind(batch_number.as_deref())
        .bind(from_location_id)
        .bind(planned)
        .fetch_optional(&mut scope)
        .await;
        let stock_id = match stock_id {
            Ok(Some(v)) => v,
            Ok(None) => {
                tracing::warn!(
                    "调拨发货可用库存不足: sku={}, batch={:?}, 需={}",
                    sku,
                    batch_number,
                    planned
                );
                let _ = scope.rollback().await;
                return ApiResponse::from(TopemsError::BusinessLogic(format!(
                    "可用库存不足，无法调拨发货（物料 {}，需 {}）",
                    sku, planned
                )));
            }
            Err(e) => {
                tracing::error!("锁定库存行失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::from(TopemsError::Internal("发货失败".to_string()));
            }
        };

        let deducted = sqlx::query(only_own_schema_query!(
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
        .bind(planned)
        .bind(now)
        .bind(tenant)
        .execute(&mut scope)
        .await;
        match deducted {
            Ok(r) if r.rows_affected() == 1 => {}
            Ok(_) => {
                tracing::error!("调拨扣减 0 行（已锁行）: stock_id={}", stock_id);
                let _ = scope.rollback().await;
                return ApiResponse::from(TopemsError::Internal("发货失败".to_string()));
            }
            Err(e) => {
                tracing::error!("调拨扣减库存失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::from(TopemsError::Internal("发货失败".to_string()));
            }
        }

        let item_updated = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            UPDATE wms.transfer_order_items SET
                shipped_quantity = planned_quantity,
                status = $1,
                updated_at = $2
            WHERE id = $3 AND transfer_id = $4 AND tenant_id = $5 AND deleted_at IS NULL AND status = $6
            "#
        ))
        .bind(TransferItemStatus::Shipped.as_db_str())
        .bind(now)
        .bind(item_id)
        .bind(transfer_id)
        .bind(tenant)
        // 这里比的是明细状态，不能借订单枚举的字符串
        .bind(TransferItemStatus::Pending.as_db_str())
        .execute(&mut scope)
        .await;
        match item_updated {
            Ok(r) if r.rows_affected() == 1 => {}
            Ok(_) => {
                let _ = scope.rollback().await;
                return ApiResponse::conflict(&format!("调拨明细状态已变化: {}", item_id));
            }
            Err(e) => {
                tracing::error!("更新调拨明细失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::from(TopemsError::Internal("发货失败".to_string()));
            }
        }

        let movement = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            INSERT INTO wms.inventory_movements (
                id, movement_no, tenant_id, movement_type, reference_id, reference_type,
                material_id, material_code, material_name, quantity,
                from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
                status, performed_at, notes, created_at, updated_at
            ) VALUES ($1, $2, $3, 'transfer_out', $4, 'transfer_order', NULL, $5, $6, $7, $8, NULL, $9, NULL, 'completed', $10, $11, $12, $12)
            "#
        ))

        .bind(Uuid::new_v4())
        .bind(movement_no(now))
        .bind(tenant)
        .bind(transfer_id.to_string())
        .bind(&sku)
        .bind(&material_name)
        .bind(planned as f64)
        .bind(from_location_id)
        .bind(from_warehouse_id)
        .bind(now)
        .bind(format!("调拨出库：单 {}", transfer_id))
        .bind(now)
        .execute(&mut scope)
        .await;
        if let Err(e) = movement {
            tracing::error!("调拨出库 movement 写入失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::Internal("发货失败".to_string()));
        }
    }

    let order_updated = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.transfer_orders SET
            status = $1,
            shipped_at = COALESCE(shipped_at, $2),
            shipped_by = COALESCE(shipped_by, $7),
            updated_at = $3
        WHERE id = $4 AND tenant_id = $5 AND deleted_at IS NULL AND status = $6
        "#
    ))
    .bind(TransferOrderStatus::Shipped.as_db_str())
    .bind(now)
    .bind(now)
    .bind(transfer_id)
    .bind(tenant)
    .bind(TransferOrderStatus::Confirmed.as_db_str())
    .bind(operator.as_str())
    .execute(&mut scope)
    .await;
    match order_updated {
        Ok(r) if r.rows_affected() == 1 => {}
        Ok(_) => {
            let _ = scope.rollback().await;
            return ApiResponse::conflict("调拨单状态已变化，发货未生效");
        }
        Err(e) => {
            tracing::error!("更新调拨单失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::Internal("发货失败".to_string()));
        }
    }

    // B 路线：提交归请求中间件（2xx 才落库），这里只结束写入作用域。
    drop(scope);
    txn_timer.finish();

    // 回读与写入同一请求事务，读自己刚写未提交的行，无「提交后空窗」。
    let mut read_scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启调拨回读作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("发货失败".to_string()));
        }
    };

    let result = sqlx::query_as::<_, TransferOrder>(only_own_schema_query!(
        "wms",
        r#"
        SELECT * FROM wms.transfer_orders WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        "#
    ))
    .bind(transfer_id)
    .bind(tenant)
    .fetch_one(&mut read_scope)
    .await;

    match result {
        Ok(transfer) => ApiResponse::success(transfer, "发货成功"),
        Err(e) => {
            tracing::error!("读取调拨单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("发货失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:transfer:write"])),
    path = "/api/wms/transfers/{id}/receive",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn receive_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(data): Json<serde_json::Value>,
) -> ApiResponse<TransferOrder> {
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let transfer_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的调拨单ID".to_string()))
        }
    };
    let now = Utc::now();

    // B 路线（DEC-WMS-B-01 窗口已开）：写路径并入请求事务，行锁持有期延长到请求收尾。
    let txn_timer = ShortTxnTimer::start("transfer.receive");
    let db = wms_db(&state.db);
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("请求事务不可用");
    };
    let mut scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启调拨收货作用域失败: {}", e);
            return ApiResponse::server_error("开启事务失败");
        }
    };
    if let Err(e) = arm_short_txn(&mut scope).await {
        tracing::error!("设置短事务 lock_timeout 失败: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::server_error("开启事务失败");
    }

    let order: Option<(String, Uuid)> = match sqlx::query_as(only_own_schema_query!(
        "wms",
        r#"
        SELECT status, to_warehouse_id FROM wms.transfer_orders
        WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(transfer_id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("锁定调拨单失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::Internal("收货失败".to_string()));
        }
    };
    let (status, to_warehouse_id) = match order {
        Some(v) => v,
        None => {
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::ResourceNotFound("调拨单不存在".to_string()));
        }
    };
    let current_status = match TransferOrderStatus::from_db_str(&status) {
        Ok(status) => status,
        Err(msg) => {
            let _ = scope.rollback().await;
            return ApiResponse::conflict(&msg);
        }
    };
    // 允许 shipped（首轮）与 received（前一轮部分收货后仍有余量）两种状态，
    // 否则一次性部分收货后订单立刻转 received，后续收货被永久拒绝，剩余明细永远完不成。
    if !matches!(
        current_status,
        TransferOrderStatus::Shipped | TransferOrderStatus::Received
    ) {
        let _ = scope.rollback().await;
        return ApiResponse::conflict(&format!("调拨单当前状态不允许收货: {}", status));
    }
    let operator = claims.username.clone();

    let organization_id = sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
        "wms",
        r#"SELECT organization_id FROM wms.warehouses WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
    ))
    .bind(to_warehouse_id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;
    let organization_id = match organization_id {
        Ok(Some(Some(v))) => v,
        Ok(Some(None)) => return ApiResponse::conflict("仓库组织为空，无法继续"),
        Ok(None) => {
            let _ = scope.rollback().await;
            return ApiResponse::conflict("目的仓库不存在，无法收货");
        }
        Err(e) => {
            tracing::error!("查询目的仓库失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::Internal("收货失败".to_string()));
        }
    };

    // 解析请求明细；格式非法直接 400，不静默跳过。
    let payload_items = match data.get("items").and_then(|v| v.as_array()) {
        Some(v) if !v.is_empty() => v,
        Some(_) => {
            let _ = scope.rollback().await;
            return ApiResponse::bad_request("收货明细不能为空");
        }
        None => {
            let _ = scope.rollback().await;
            return ApiResponse::bad_request("缺少 items 收货明细");
        }
    };

    for item in payload_items {
        let item_id = match item
            .get("item_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok())
        {
            Some(v) => v,
            None => {
                let _ = scope.rollback().await;
                return ApiResponse::bad_request("收货明细 item_id 非法");
            }
        };
        let received_qty = match item.get("received_quantity").and_then(|v| v.as_i64()) {
            Some(v) if v > 0 => v,
            _ => {
                let _ = scope.rollback().await;
                return ApiResponse::bad_request(&format!(
                    "收货数量必须为正整数（明细 {}）",
                    item_id
                ));
            }
        };

        let line: Option<(
            String,
            String,
            Option<String>,
            Option<String>,
            String,
            i64,
            i64,
            Option<Uuid>,
        )> = match sqlx::query_as(only_own_schema_query!(
            "wms",
            r#"
                SELECT sku, material_name, specification, batch_number, unit,
                       planned_quantity, received_quantity, to_location_id
                FROM wms.transfer_order_items
                WHERE id = $1 AND transfer_id = $2 AND tenant_id = $3 AND deleted_at IS NULL
                FOR UPDATE
                "#
        ))
        .bind(item_id)
        .bind(transfer_id)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("锁定调拨明细失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::from(TopemsError::Internal("收货失败".to_string()));
            }
        };
        let (
            sku,
            material_name,
            specification,
            batch_number,
            unit,
            planned,
            already_received,
            to_location_id,
        ) = match line {
            Some(v) => v,
            None => {
                let _ = scope.rollback().await;
                return ApiResponse::not_found(&format!(
                    "调拨明细不存在或不属于该调拨单: {}",
                    item_id
                ));
            }
        };
        if already_received + received_qty > planned {
            let _ = scope.rollback().await;
            return ApiResponse::conflict(&format!(
                "收货数量超出计划：明细 {} 计划 {} 已收 {} 本次 {}",
                item_id, planned, already_received, received_qty
            ));
        }

        // D1：收货真正增加目的仓库存（按 org+物料+批次 upsert，带租户）。
        let upserted = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            INSERT INTO wms.inventory (organization_id, warehouse_id, location_id,
                                      material_code, material_name, specification,
                                      batch_number, quantity, unit, available_quantity,
                                      quality_status, created_at, updated_at, tenant_id)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'qualified', $11, $12, $13)
            ON CONFLICT (organization_id, warehouse_id, material_code, (COALESCE(batch_number, '')))
                WHERE deleted_at IS NULL
            DO UPDATE SET
                quantity = wms.inventory.quantity + EXCLUDED.quantity,
                available_quantity = wms.inventory.available_quantity + EXCLUDED.available_quantity,
                updated_at = $12
            WHERE wms.inventory.tenant_id = $13
            "#
        ))
        .bind(organization_id)
        .bind(to_warehouse_id)
        .bind(to_location_id)
        .bind(&sku)
        .bind(&material_name)
        .bind(specification.as_deref())
        .bind(batch_number.as_deref())
        .bind(received_qty)
        .bind(unit.as_str())
        .bind(received_qty)
        .bind(now)
        .bind(now)
        .bind(tenant)
        .execute(&mut scope)
        .await;
        match upserted {
            Ok(r) if r.rows_affected() == 1 => {}
            Ok(_) => {
                tracing::error!(
                    "调拨收货库存写入 0 行（疑似跨仓同物料同批次命中他仓库存行）: item_id={}",
                    item_id
                );
                let _ = scope.rollback().await;
                return ApiResponse::conflict(&format!(
                    "收货失败：物料 {} 批次 {:?} 在目的仓不存在独立库存行，且组织内已有其他仓的同批次库存行（库存唯一索引未含 warehouse_id），请先清理或调整批次号",
                    sku, batch_number
                ));
            }
            Err(e) => {
                tracing::error!("调拨收货库存写入失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::from(TopemsError::Internal("收货库存写入失败".to_string()));
            }
        }

        let item_updated = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            UPDATE wms.transfer_order_items SET
                received_quantity = received_quantity + $1,
                status = CASE WHEN received_quantity + $1 >= planned_quantity THEN $7 ELSE $8 END,
                updated_at = $2
            WHERE id = $3 AND transfer_id = $4 AND tenant_id = $5 AND deleted_at IS NULL
              AND status = ANY($6::text[])
            "#
        ))
        .bind(received_qty)
        .bind(now)
        .bind(item_id)
        .bind(transfer_id)
        .bind(tenant)
        .bind(vec![
            TransferItemStatus::Shipped.as_db_str().to_string(),
            TransferItemStatus::Partial.as_db_str().to_string(),
        ])
        .bind(TransferItemStatus::Completed.as_db_str())
        .bind(TransferItemStatus::Partial.as_db_str())
        .execute(&mut scope)
        .await;
        match item_updated {
            Ok(r) if r.rows_affected() == 1 => {}
            Ok(_) => {
                let _ = scope.rollback().await;
                return ApiResponse::conflict(&format!("调拨明细状态已变化: {}", item_id));
            }
            Err(e) => {
                tracing::error!("更新调拨明细失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::from(TopemsError::Internal("收货失败".to_string()));
            }
        }

        let movement = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            INSERT INTO wms.inventory_movements (
                id, movement_no, tenant_id, movement_type, reference_id, reference_type,
                material_id, material_code, material_name, quantity,
                from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
                status, performed_at, notes, created_at, updated_at
            ) VALUES ($1, $2, $3, 'transfer_in', $4, 'transfer_order', NULL, $5, $6, $7, NULL, $8, NULL, $9, 'completed', $10, $11, $12, $12)
            "#
        ))

        .bind(Uuid::new_v4())
        .bind(movement_no(now))
        .bind(tenant)
        .bind(transfer_id.to_string())
        .bind(&sku)
        .bind(&material_name)
        .bind(received_qty as f64)
        .bind(to_location_id)
        .bind(to_warehouse_id)
        .bind(now)
        .bind(format!("调拨入库：单 {}", transfer_id))
        .bind(now)
        .execute(&mut scope)
        .await;
        if let Err(e) = movement {
            tracing::error!("调拨入库 movement 写入失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::Internal("收货失败".to_string()));
        }
    }

    // 部分收货放行：只要有明细还没收完（status 不在 completed/cancelled），
    // 单据就留在 shipped，允许再次调用本接口收剩下的量；
    // 之前无条件置 received，剩余明细再也收不了，也不满足 complete 的全完成条件。
    let unfinished = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "wms",
        r#"
        SELECT COUNT(*) FROM wms.transfer_order_items i
        WHERE i.transfer_id = $1 AND i.tenant_id = $2 AND i.deleted_at IS NULL
          AND COALESCE(i.status, 'pending') NOT IN ($3, $4)
        "#
    ))
    .bind(transfer_id)
    .bind(tenant)
    .bind(TransferItemStatus::Completed.as_db_str())
    .bind(TransferItemStatus::Cancelled.as_db_str())
    .fetch_one(&mut scope)
    .await;
    let unfinished = match unfinished {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("统计调拨未收完明细失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::Internal("收货失败".to_string()));
        }
    };
    let next_status = if unfinished == 0 {
        TransferOrderStatus::Received
    } else {
        TransferOrderStatus::Shipped
    };

    let order_updated = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.transfer_orders SET
            status = $1,
            received_at = COALESCE(received_at, $2),
            received_by = COALESCE(received_by, $7),
            updated_at = $3
        WHERE id = $4 AND tenant_id = $5 AND deleted_at IS NULL AND status = ANY($6::text[])
        "#
    ))
    .bind(next_status.as_db_str())
    .bind(now)
    .bind(now)
    .bind(transfer_id)
    .bind(tenant)
    .bind(vec![
        TransferOrderStatus::Shipped.as_db_str().to_string(),
        TransferOrderStatus::Received.as_db_str().to_string(),
    ])
    .bind(operator.as_str())
    .execute(&mut scope)
    .await;
    match order_updated {
        Ok(r) if r.rows_affected() == 1 => {}
        Ok(_) => {
            let _ = scope.rollback().await;
            return ApiResponse::conflict("调拨单状态已变化，收货未生效");
        }
        Err(e) => {
            tracing::error!("更新调拨单失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::Internal("收货失败".to_string()));
        }
    }

    // B 路线：提交归请求中间件（2xx 才落库），这里只结束写入作用域。
    drop(scope);
    txn_timer.finish();

    // 回读与写入同一请求事务，读自己刚写未提交的行，无「提交后空窗」。
    let mut read_scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启调拨回读作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("收货失败".to_string()));
        }
    };

    let result = sqlx::query_as::<_, TransferOrder>(only_own_schema_query!(
        "wms",
        r#"
        SELECT * FROM wms.transfer_orders WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        "#
    ))
    .bind(transfer_id)
    .bind(tenant)
    .fetch_one(&mut read_scope)
    .await;

    match result {
        Ok(transfer) => ApiResponse::success(transfer, "收货成功"),
        Err(e) => {
            tracing::error!("读取调拨单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("收货失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:transfer:write"])),
    path = "/api/wms/transfers/{id}/complete",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn complete_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<TransferOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let transfer_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的调拨单ID".to_string()))
        }
    };
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let now = Utc::now();

    let result = sqlx::query_as::<_, TransferOrder>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.transfer_orders SET
            status = $1,
            actual_date = CURRENT_DATE,
            updated_at = $2
        WHERE id = $3 AND status = $4 AND tenant_id = $5 AND deleted_at IS NULL
          AND NOT EXISTS (
              SELECT 1 FROM wms.transfer_order_items i
              WHERE i.transfer_id = $3 AND i.tenant_id = $5 AND i.deleted_at IS NULL
                AND COALESCE(i.status, 'pending') <> $6
                AND COALESCE(i.status, 'pending') <> $7
          )
        RETURNING *
        "#
    ))
    .bind(TransferOrderStatus::Completed.as_db_str())
    .bind(now)
    .bind(transfer_id)
    .bind(TransferOrderStatus::Received.as_db_str())
    .bind(tenant)
    .bind(TransferItemStatus::Completed.as_db_str())
    .bind(TransferItemStatus::Cancelled.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(transfer)) => {
            // D6（对齐 erp c843ad423）：本 handler 写 guard 事务但此前缺显式 commit，
            // UPDATE 随 Drop 回滚而事件已发=幽灵事件。先 commit，成功后再发布。
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("完成调拨事务提交失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal("完成调拨单失败".to_string()));
                }
            }
            // P3 事件驱动规范化：调拨完成时发布 WmsWarehouseTransferCompleted 事件，
            // 通知 SCM（库存可见性）/Finance（仓间成本结转）。
            if let Some(ref publisher) = state.event_publisher {
                // B 路线：写已并入请求事务（提交在 handler 返回之后），事件改挂提交后发布。
                let payload = WmsWarehouseTransferCompletedPayload {
                    transfer_id: transfer.id,
                    transfer_no: transfer.order_number.clone(),
                    from_warehouse_id: transfer.from_warehouse_id,
                    from_warehouse_name: transfer.from_warehouse_name.clone(),
                    to_warehouse_id: transfer.to_warehouse_id,
                    to_warehouse_name: transfer.to_warehouse_name.clone(),
                    material_code: String::new(),
                    material_name: "汇总调拨".to_string(),
                    quantity: transfer.total_quantity.unwrap_or(0) as f64,
                    unit: None,
                    status: transfer.status.clone(),
                    transferred_by: transfer
                        .created_by
                        .as_deref()
                        .and_then(|s| Uuid::parse_str(s).ok()),
                    completed_at: Some(now),
                };
                publish_all_after_commit(
                    publisher,
                    EventType::WmsWarehouseTransferCompleted,
                    vec![payload],
                )
                .await;
            }

            ApiResponse::success(transfer, "完成调拨单成功")
        }
        Ok(None) => {
            let exists = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
                "wms",
                r#"SELECT id FROM wms.transfer_orders WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
            ))
            .bind(transfer_id)
            .bind(tenant)
            .fetch_optional(&mut **txn)
            .await;
            match exists {
                Ok(Some(_)) => ApiResponse::conflict("调拨单当前状态不允许完成"),
                Ok(None) => {
                    ApiResponse::from(TopemsError::ResourceNotFound("调拨单不存在".to_string()))
                }
                Err(e) => {
                    tracing::error!("查询调拨单失败: {}", e);
                    ApiResponse::from(TopemsError::Internal("完成调拨单失败".to_string()))
                }
            }
        }
        Err(e) => {
            tracing::error!("完成调拨单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("完成调拨单失败".to_string()))
        }
    }
}

#[derive(Debug, serde::Deserialize, ToSchema)]
pub struct ApprovalRequest {
    pub operator: String,
    pub comment: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:transfer:write"])),
    path = "/api/wms/transfers/{id}/approval/start",
    tag = "WMS - Transfer",
    request_body = ApprovalRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn start_transfer_approval(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::TransferApprove).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let transfer_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => return ApiResponse::bad_request("无效的调拨单ID"),
    };
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let current = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "wms",
        "SELECT status FROM wms.transfer_orders WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(transfer_id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    let current_status = match current {
        Ok(Some(raw)) => match TransferOrderStatus::from_db_str(&raw) {
            Ok(status) => status,
            Err(msg) => return ApiResponse::conflict(&msg),
        },
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("调拨单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("查询调拨单状态失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询调拨单失败".to_string()));
        }
    };
    if !current_status.requires_approval(TransferOrderStatus::Shipped) {
        return ApiResponse::conflict("当前状态无需审批");
    }
    if let Err(e) = crate::models::audit_log::log_approval_event(
        &mut **txn,
        &tenant_id.to_string(),
        "transfer_order",
        &transfer_id.to_string(),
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
        serde_json::json!({"status": current_status.as_db_str(), "approval_started": true}),
        "审批启动成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:transfer:write"])),
    path = "/api/wms/transfers/{id}/approval/approve",
    tag = "WMS - Transfer",
    request_body = ApprovalRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn approve_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::TransferApprove).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let transfer_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => return ApiResponse::bad_request("无效的调拨单ID"),
    };
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let current = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "wms",
        "SELECT status FROM wms.transfer_orders WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(transfer_id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    let current_status = match current {
        Ok(Some(raw)) => match TransferOrderStatus::from_db_str(&raw) {
            Ok(status) => status,
            Err(msg) => return ApiResponse::conflict(&msg),
        },
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("调拨单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("查询调拨单状态失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("审批失败".to_string()));
        }
    };
    if current_status != TransferOrderStatus::Confirmed {
        return ApiResponse::conflict("当前状态不允许审批通过");
    }

    // 审批只记录批准痕迹，不直接改 shipped：库存扣减只能发生在 ship，
    // 否则会出现“状态已发货、库存未动”的幽灵流转。
    // approved_by 是 uuid 列，claims.sub 是 String：先解析再绑定，
    // 否则 sqlx 以 TEXT 下发参数，PREPARE 阶段即报类型错。
    let approved_by = match Uuid::parse_str(&claims.sub) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无法识别当前操作人，请重新登录后重试");
        }
    };
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.transfer_orders SET
            approved_by = $1,
            approved_at = NOW(),
            updated_at = NOW()
        WHERE id = $2 AND tenant_id = $3 AND status = $4 AND deleted_at IS NULL
        RETURNING id, status
        "#
    ))
    .bind(approved_by)
    .bind(transfer_id)
    .bind(tenant_id)
    .bind(TransferOrderStatus::Confirmed.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(_)) => {
            if let Err(e) = crate::models::audit_log::log_approval_event(
                &mut **txn,
                &tenant_id.to_string(),
                "transfer_order",
                &transfer_id.to_string(),
                "approve",
                &req.operator,
                current_status.as_db_str(),
                current_status.as_db_str(),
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
                serde_json::json!({
                    "id": transfer_id,
                    "status": current_status.as_db_str(),
                    "approved": true
                }),
                "审批通过，待发货",
            )
        }
        Ok(None) => ApiResponse::conflict("调拨单状态已变化，审批未生效"),
        Err(e) => {
            tracing::error!("审批调拨单失败: {}", e);
            ApiResponse::server_error("审批失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:transfer:write"])),
    path = "/api/wms/transfers/{id}/approval/reject",
    tag = "WMS - Transfer",
    request_body = ApprovalRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn reject_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::TransferApprove).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let transfer_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => return ApiResponse::bad_request("无效的调拨单ID"),
    };
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let current = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "wms",
        "SELECT status FROM wms.transfer_orders WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(transfer_id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    let current_status = match current {
        Ok(Some(raw)) => match TransferOrderStatus::from_db_str(&raw) {
            Ok(status) => status,
            Err(msg) => return ApiResponse::conflict(&msg),
        },
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("调拨单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("查询调拨单状态失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("驳回失败".to_string()));
        }
    };
    if current_status != TransferOrderStatus::Confirmed {
        return ApiResponse::conflict("当前状态不允许驳回回流");
    }

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.transfer_orders SET
            status = $1,
            updated_at = NOW()
        WHERE id = $2 AND tenant_id = $3 AND status = $4 AND deleted_at IS NULL
        RETURNING id, status
        "#
    ))
    .bind(TransferOrderStatus::Pending.as_db_str())
    .bind(transfer_id)
    .bind(tenant_id)
    .bind(TransferOrderStatus::Confirmed.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(_)) => {
            if let Err(e) = crate::models::audit_log::log_approval_event(
                &mut **txn,
                &tenant_id.to_string(),
                "transfer_order",
                &transfer_id.to_string(),
                "reject",
                &req.operator,
                current_status.as_db_str(),
                TransferOrderStatus::Pending.as_db_str(),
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
                serde_json::json!({
                    "id": transfer_id,
                    "status": TransferOrderStatus::Pending.as_db_str()
                }),
                "审批驳回，回流至 pending",
            )
        }
        Ok(None) => ApiResponse::conflict("调拨单状态已变化，驳回未生效"),
        Err(e) => {
            tracing::error!("驳回调拨单失败: {}", e);
            ApiResponse::server_error("驳回失败")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_approval_request_deserialize() {
        let json = r#"{
            "operator": "admin",
            "comment": "同意调拨"
        }"#;
        let request: ApprovalRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.operator, "admin");
        assert_eq!(request.comment.as_deref(), Some("同意调拨"));
    }

    #[test]
    fn test_approval_request_no_comment() {
        let json = r#"{"operator": "manager"}"#;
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
}
