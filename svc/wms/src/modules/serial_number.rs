use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use crate::models::{
    CreateSerialNumberRequest, SerialNumber, SerialNumberQueryParams, SerialNumberStatistics,
    TransferLocationRequest, UpdateSerialNumberRequest,
};
use crate::modules::serial_number_status::{SerialNumberQualityStatus, SerialNumberStatus};
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::scope::tenant_of;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::{BindTenantScope, TenantScope};
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route(
            "/serial-numbers",
            get(list_serial_numbers).post(create_serial_number),
        )
        .route("/serial-numbers/bulk", post(bulk_create_serial_numbers))
        .route(
            "/serial-numbers/statistics",
            get(get_serial_number_statistics),
        )
        .route("/serial-numbers/by-batch/{batch_no}", get(get_by_batch))
        .route(
            "/serial-numbers/by-serial/{serial_no}",
            get(get_by_serial_no),
        )
        .route(
            "/serial-numbers/{id}",
            get(get_serial_number)
                .put(update_serial_number)
                .delete(delete_serial_number),
        )
        .route(
            "/serial-numbers/{id}/transfer-location",
            post(transfer_location),
        )
        .route("/serial-numbers/{id}/trace", get(get_trace))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:serial_number:read"])),
    path = "/api/wms/serial-numbers",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn list_serial_numbers(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: axum::http::HeaderMap,
    Query(params): Query<SerialNumberQueryParams>,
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
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let quality_filter = match params.quality_status.as_deref() {
        None => None,
        Some(raw) => match SerialNumberQualityStatus::from_db_str(raw) {
            Ok(status) => Some(status.as_db_str()),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
    };
    let status_filter = match params.status.as_deref() {
        None => None,
        Some(raw) => match SerialNumberStatus::from_db_str(raw) {
            Ok(status) => Some(status.as_db_str()),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
    };

    let result = sqlx::query_as::<_, SerialNumber>(
        only_own_schema_query!("wms", r#"
        SELECT id, tenant_id, serial_no, sku, material_name, specification, unit, warehouse_id, warehouse_name, location_id, location_code, supplier_id, supplier_name, batch_no, production_date, expiry_date, quality_status, status, warranty_start_date, warranty_end_date, inbound_order_no, outbound_order_no, current_owner, unit_price, remark, created_at, updated_at FROM wms.serial_numbers
        WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR warehouse_id = $1)
          AND ($2::text IS NULL OR sku ILIKE $2)
          AND ($3::text IS NULL OR serial_no ILIKE $3)
          AND ($4::uuid IS NULL OR supplier_id = $4)
          AND ($5::text IS NULL OR batch_no ILIKE $5)
          AND ($6::text IS NULL OR quality_status = $6)
          AND ($7::text IS NULL OR status = $7)
          AND status = ANY(ARRAY['in_stock','reserved','out_stock','frozen','scrapped'])
          AND quality_status = ANY(ARRAY['pending','inspecting','qualified','unqualified'])
          AND tenant_id = $10::uuid
        ORDER BY created_at DESC
        LIMIT $8 OFFSET $9
        "#),
    )
    .bind(params.warehouse_id)
    .bind(params.sku.as_ref().map(|s| format!("%{}%", s)))
    .bind(params.serial_no.as_ref().map(|s| format!("%{}%", s)))
    .bind(params.supplier_id)
    .bind(params.batch_no.as_ref().map(|s| format!("%{}%", s)))
    .bind(quality_filter)
    .bind(status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(serials) => {
            let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.serial_numbers
                WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR warehouse_id = $1)
                  AND ($2::text IS NULL OR sku ILIKE $2)
                  AND ($3::text IS NULL OR serial_no ILIKE $3)
                  AND ($4::uuid IS NULL OR supplier_id = $4)
                  AND ($5::text IS NULL OR batch_no ILIKE $5)
                  AND ($6::text IS NULL OR quality_status = $6)
                  AND ($7::text IS NULL OR status = $7)
                  AND status = ANY(ARRAY['in_stock','reserved','out_stock','frozen','scrapped'])
                  AND quality_status = ANY(ARRAY['pending','inspecting','qualified','unqualified'])
                  AND tenant_id = $8::uuid
                "#
            ))
            .bind(params.warehouse_id)
            .bind(params.sku.as_ref().map(|s| format!("%{}%", s)))
            .bind(params.serial_no.as_ref().map(|s| format!("%{}%", s)))
            .bind(params.supplier_id)
            .bind(params.batch_no.as_ref().map(|s| format!("%{}%", s)))
            .bind(quality_filter)
            .bind(status_filter)
            .bind(tenant)
            .fetch_one(&mut **txn)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("获取序列号总数失败: {}", e);
                    return ApiResponse::server_error("获取序列号总数失败");
                }
            };

            ApiResponse::success(
                serde_json::json!({
                    "items": serials,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取序列号列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取序列号列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取序列号列表失败".to_string()))
        }
    }
}

/// 写入前的仓库归属校验：返回不属于当前租户（或已删除/不存在）的 warehouse_id。
///
/// `wms.serial_numbers.warehouse_id` 是非空 uuid 但表上没有外键，写入口必须自己拦，
/// 否则可以挂到不存在的仓库或他租户的仓库上。单条 / 更新 / 批量三个入口共用本函数，
/// 批量只查一次，避免逐条 N 次往返。
async fn missing_warehouses(
    txn: &mut sqlx::PgConnection,
    warehouse_ids: &[Uuid],
    tenant_id: Uuid,
) -> Result<Vec<Uuid>, sqlx::Error> {
    let mut ids: Vec<Uuid> = warehouse_ids.to_vec();
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let found: Vec<Uuid> = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
        "wms",
        "SELECT id FROM wms.warehouses WHERE id = ANY($1::uuid[]) AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(&ids)
    .bind(tenant_id)
    .fetch_all(&mut *txn)
    .await?;
    Ok(ids.into_iter().filter(|id| !found.contains(id)).collect())
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:serial_number:create"])),
    path = "/api/wms/serial-numbers",
    tag = "wms",
    responses(
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn create_serial_number(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateSerialNumberRequest>,
) -> ApiResponse<SerialNumber> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    // 序列号是业务数据，必须落调用方租户；统一走 tenant_of（超管经 x-tenant-id 解析）。
    // 原实现只读 claims.tenant_id，超管即便带了 header 也会被 400 拦下。
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::error(400, &msg),
    };
    // wms.serial_numbers.warehouse_id 是非空 uuid 但表上没有外键，
    // 之前可以挂到不存在的仓库或他租户的仓库上。
    match missing_warehouses(&mut **txn, &[req.warehouse_id], tenant_id).await {
        Ok(missing) if missing.is_empty() => {}
        Ok(_) => return ApiResponse::bad_request("仓库不存在或不属于当前租户"),
        Err(e) => {
            tracing::error!("校验序列号仓库失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建序列号失败".to_string()));
        }
    }

    let id = Uuid::new_v4();
    let now = Utc::now();

    let quality_status = match req.quality_status.as_deref() {
        None => SerialNumberQualityStatus::DEFAULT,
        Some(raw) => match SerialNumberQualityStatus::from_db_str(raw) {
            Ok(status) => status,
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
    };

    let result = sqlx::query_as::<_, SerialNumber>(
        only_own_schema_query!("wms", r#"
        INSERT INTO wms.serial_numbers (
            id, serial_no, sku, material_name, specification, unit,
            warehouse_id, location_id, supplier_id, batch_no,
            production_date, expiry_date, quality_status, status,
            warranty_start_date, warranty_end_date, inbound_order_no,
            unit_price, remark, created_at, updated_at, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11::date, $12::date, $13, $14, $15::date, $16::date, $17, $18, $19, $20, $21, $22)
        RETURNING *
        "#),
    )
    .bind(id)
    .bind(&req.serial_no)
    .bind(&req.sku)
    .bind(&req.material_name)
    .bind(&req.specification)
    .bind(&req.unit)
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(req.supplier_id)
    .bind(&req.batch_no)
    .bind(&req.production_date)
    .bind(&req.expiry_date)
    .bind(quality_status.as_db_str())
    .bind(SerialNumberStatus::DEFAULT.as_db_str())
    .bind(&req.warranty_start_date)
    .bind(&req.warranty_end_date)
    .bind(&req.inbound_order_no)
    .bind(req.unit_price)
    .bind(&req.remark)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(serial) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(serial, "创建序列号成功")
        }
        Err(e) => {
            tracing::error!("创建序列号失败: {}", e);
            ApiResponse::from(TopemsError::Internal("创建序列号失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:serial_number:create"])),
    path = "/api/wms/serial-numbers/bulk",
    tag = "wms",
    responses(
        (status = 201, description = "批量创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn bulk_create_serial_numbers(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<Vec<CreateSerialNumberRequest>>,
) -> ApiResponse<Vec<SerialNumber>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let mut created_serials = Vec::new();
    let now = Utc::now();
    // 与单条创建一致：统一走 tenant_of，超管经 x-tenant-id 解析。
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::error(400, &msg),
    };

    // 原实现把 JSON 数组原样逐条插入，没有条数上限也没有空数组校验：
    // 一个请求可以插入任意多条（内存与事务时长都不可控）。
    const MAX_BULK_SERIALS: usize = 500;
    if req.is_empty() {
        return ApiResponse::bad_request("批量创建不能为空数组");
    }
    if req.len() > MAX_BULK_SERIALS {
        return ApiResponse::bad_request(&format!(
            "单次最多创建 {} 条序列号，本次 {} 条",
            MAX_BULK_SERIALS,
            req.len()
        ));
    }

    // 与单条创建同口径：先一次性核对所有目标仓库都在当前租户且未删除。
    // 原实现只在单条 / 更新入口校验仓库归属，批量入口可把序列号写到不存在或他租户的仓库。
    let warehouse_ids: Vec<Uuid> = req.iter().map(|item| item.warehouse_id).collect();
    match missing_warehouses(&mut **txn, &warehouse_ids, tenant_id).await {
        Ok(missing) if missing.is_empty() => {}
        Ok(missing) => {
            let listed = missing
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return ApiResponse::bad_request(&format!("仓库不存在或不属于当前租户：{listed}"));
        }
        Err(e) => {
            tracing::error!("校验序列号仓库失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("批量创建序列号失败".to_string()));
        }
    }

    // 先全量校验质量状态，避免第一条写入成功后因后续非法值留下部分结果。
    for item in &req {
        if let Some(raw) = item.quality_status.as_deref() {
            if let Err(msg) = SerialNumberQualityStatus::from_db_str(raw) {
                return ApiResponse::bad_request(&msg);
            }
        }
    }

    for item in req {
        let id = Uuid::new_v4();
        let quality_status = match item.quality_status.as_deref() {
            None => SerialNumberQualityStatus::DEFAULT,
            Some(raw) => match SerialNumberQualityStatus::from_db_str(raw) {
                Ok(status) => status,
                Err(msg) => return ApiResponse::bad_request(&msg),
            },
        };
        let result = sqlx::query_as::<_, SerialNumber>(
            only_own_schema_query!("wms", r#"
            INSERT INTO wms.serial_numbers (
                id, serial_no, sku, material_name, specification, unit,
                warehouse_id, location_id, supplier_id, batch_no,
                production_date, expiry_date, quality_status, status,
                warranty_start_date, warranty_end_date, inbound_order_no,
                unit_price, remark, created_at, updated_at, tenant_id
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11::date, $12::date, $13, $14, $15::date, $16::date, $17, $18, $19, $20, $21, $22)
            RETURNING *
            "#),
        )
        .bind(id)
        .bind(&item.serial_no)
        .bind(&item.sku)
        .bind(&item.material_name)
        .bind(&item.specification)
        .bind(&item.unit)
        .bind(item.warehouse_id)
        .bind(item.location_id)
        .bind(item.supplier_id)
        .bind(&item.batch_no)
        .bind(&item.production_date)
        .bind(&item.expiry_date)
        .bind(quality_status.as_db_str())
        .bind(SerialNumberStatus::DEFAULT.as_db_str())
        .bind(&item.warranty_start_date)
        .bind(&item.warranty_end_date)
        .bind(&item.inbound_order_no)
        .bind(item.unit_price)
        .bind(&item.remark)
        .bind(now)
        .bind(now)
        .bind(tenant_id)
        .fetch_one(&mut **txn)
        .await;

        match result {
            Ok(serial) => created_serials.push(serial),
            Err(e) => {
                tracing::error!("批量创建序列号失败: {}", e);
                // 不提交请求事务，前面已写入的行随事务回滚，避免部分成功。
                return ApiResponse::from(TopemsError::Internal(
                    "批量创建序列号失败，已回滚".to_string(),
                ));
            }
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(created_serials, "批量创建序列号成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:serial_number:read"])),
    path = "/api/wms/serial-numbers/{id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn get_serial_number(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<SerialNumber> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let serial_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的序列号ID".to_string()))
        }
    };

    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let result = sqlx::query_as::<_, SerialNumber>(
        only_own_schema_query!("wms", "SELECT id, tenant_id, serial_no, sku, material_name, specification, unit, warehouse_id, warehouse_name, location_id, location_code, supplier_id, supplier_name, batch_no, production_date, expiry_date, quality_status, status, warranty_start_date, warranty_end_date, inbound_order_no, outbound_order_no, current_owner, unit_price, remark, created_at, updated_at FROM wms.serial_numbers WHERE deleted_at IS NULL AND tenant_id = $2::uuid AND id = $1 AND status = ANY(ARRAY['in_stock','reserved','out_stock','frozen','scrapped']) AND quality_status = ANY(ARRAY['pending','inspecting','qualified','unqualified'])"),
    )
    .bind(serial_id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(serial)) => ApiResponse::success(serial, "获取序列号成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("序列号不存在".to_string())),
        Err(e) => {
            tracing::error!("获取序列号失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取序列号失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:serial_number:read"])),
    path = "/serial-numbers/by-serial/{serial_no}",
    tag = "serial_number",
    operation_id = "get_by_serial_no",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_by_serial_no(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(serial_no): Path<String>,
    headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<SerialNumber> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let result = sqlx::query_as::<_, SerialNumber>(
        only_own_schema_query!("wms", "SELECT id, tenant_id, serial_no, sku, material_name, specification, unit, warehouse_id, warehouse_name, location_id, location_code, supplier_id, supplier_name, batch_no, production_date, expiry_date, quality_status, status, warranty_start_date, warranty_end_date, inbound_order_no, outbound_order_no, current_owner, unit_price, remark, created_at, updated_at FROM wms.serial_numbers WHERE deleted_at IS NULL AND tenant_id = $2::uuid AND serial_no = $1 AND status = ANY(ARRAY['in_stock','reserved','out_stock','frozen','scrapped']) AND quality_status = ANY(ARRAY['pending','inspecting','qualified','unqualified'])"),
    )
    .bind(serial_no)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(serial)) => ApiResponse::success(serial, "获取序列号成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("序列号不存在".to_string())),
        Err(e) => {
            tracing::error!("获取序列号失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取序列号失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:serial_number:read"])),
    path = "/serial-numbers/by-batch/{batch_no}",
    tag = "serial_number",
    operation_id = "get_by_batch",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_by_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(batch_no): Path<String>,
    headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<SerialNumber>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let result = sqlx::query_as::<_, SerialNumber>(
        only_own_schema_query!("wms", "SELECT id, tenant_id, serial_no, sku, material_name, specification, unit, warehouse_id, warehouse_name, location_id, location_code, supplier_id, supplier_name, batch_no, production_date, expiry_date, quality_status, status, warranty_start_date, warranty_end_date, inbound_order_no, outbound_order_no, current_owner, unit_price, remark, created_at, updated_at FROM wms.serial_numbers WHERE deleted_at IS NULL AND tenant_id = $2::uuid AND batch_no = $1 AND status = ANY(ARRAY['in_stock','reserved','out_stock','frozen','scrapped']) AND quality_status = ANY(ARRAY['pending','inspecting','qualified','unqualified']) ORDER BY created_at DESC"),
    )
    .bind(batch_no)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(serials) => ApiResponse::success(serials, "获取批次序列号成功"),
        Err(e) => {
            tracing::error!("获取批次序列号失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取批次序列号失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:serial_number:update"])),
    path = "/api/wms/serial-numbers/{id}",
    tag = "wms",
    responses(
        (status = 200, description = "更新成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn update_serial_number(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateSerialNumberRequest>,
) -> ApiResponse<SerialNumber> {
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    // fail-closed RLS 后必须复用请求事务（带 app.tenant_id），裸池会读 0 行
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };

    let serial_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的序列号ID".to_string()))
        }
    };

    let now = Utc::now();

    // C 类写路径：序列号更新只允许本租户用户，缺租户即 400。
    let tenant_scope = match TenantScope::require_tenant(&claims) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return ApiResponse::from(TopemsError::ValidationFailed(message));
        }
    };

    // 更新允许改 warehouse_id，但此前不校验目标仓归属，可把序列号挪到他租户仓库。
    if let Some(warehouse_id) = req.warehouse_id {
        let warehouse_existed = sqlx::query_scalar::<_, i32>(only_own_schema_query!(
            "wms",
            "SELECT 1 FROM wms.warehouses WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
        ))
        .bind(warehouse_id)
        .bind_tenant_scope(&tenant_scope)
        .fetch_optional(&mut **txn)
        .await;
        match warehouse_existed {
            Ok(Some(_)) => {}
            Ok(None) => return ApiResponse::bad_request("仓库不存在或不属于当前租户"),
            Err(e) => {
                tracing::error!("校验序列号仓库失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("更新序列号失败".to_string()));
            }
        }
    }

    let requested_quality = match req.quality_status.as_deref() {
        None => None,
        Some(raw) => match SerialNumberQualityStatus::from_db_str(raw) {
            Ok(status) => Some(status.as_db_str()),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
    };
    let requested_status = match req.status.as_deref() {
        None => None,
        Some(raw) => match SerialNumberStatus::from_db_str(raw) {
            Ok(status) => Some(status.as_db_str()),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
    };

    let result = sqlx::query_as::<_, SerialNumber>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.serial_numbers SET
            sku = COALESCE($1, sku),
            material_name = COALESCE($2, material_name),
            specification = COALESCE($3, specification),
            unit = COALESCE($4, unit),
            warehouse_id = COALESCE($5, warehouse_id),
            location_id = COALESCE($6, location_id),
            supplier_id = COALESCE($7, supplier_id),
            batch_no = COALESCE($8, batch_no),
            production_date = COALESCE($9::date, production_date),
            expiry_date = COALESCE($10::date, expiry_date),
            quality_status = COALESCE($11, quality_status),
            status = COALESCE($12, status),
            warranty_start_date = COALESCE($13::date, warranty_start_date),
            warranty_end_date = COALESCE($14::date, warranty_end_date),
            outbound_order_no = COALESCE($15, outbound_order_no),
            current_owner = COALESCE($16, current_owner),
            unit_price = COALESCE($17, unit_price),
            remark = COALESCE($18, remark),
            updated_at = $19
        WHERE id = $20 AND tenant_id = $21::uuid AND deleted_at IS NULL
          AND status = ANY(ARRAY['in_stock','reserved','out_stock','frozen','scrapped'])
          AND quality_status = ANY(ARRAY['pending','inspecting','qualified','unqualified'])
          AND (
              $11::text IS NULL OR $11 = quality_status
              OR CASE quality_status
                  WHEN 'pending' THEN $11 IN ('inspecting','qualified','unqualified')
                  WHEN 'inspecting' THEN $11 IN ('qualified','unqualified')
                  WHEN 'qualified' THEN $11 IN ('inspecting','unqualified')
                  WHEN 'unqualified' THEN $11 IN ('inspecting','qualified')
                  ELSE FALSE
              END
          )
          AND (
              $12::text IS NULL OR $12 = status
              OR CASE status
                  WHEN 'in_stock' THEN $12 IN ('reserved','out_stock','frozen','scrapped')
                  WHEN 'reserved' THEN $12 IN ('in_stock','out_stock','frozen','scrapped')
                  WHEN 'out_stock' THEN $12 IN ('in_stock','scrapped')
                  WHEN 'frozen' THEN $12 IN ('in_stock','scrapped')
                  ELSE FALSE
              END
          )
        RETURNING *
        "#
    ))
    .bind(&req.sku)
    .bind(&req.material_name)
    .bind(&req.specification)
    .bind(&req.unit)
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(req.supplier_id)
    .bind(&req.batch_no)
    .bind(&req.production_date)
    .bind(&req.expiry_date)
    .bind(requested_quality)
    .bind(requested_status)
    .bind(&req.warranty_start_date)
    .bind(&req.warranty_end_date)
    .bind(&req.outbound_order_no)
    .bind(&req.current_owner)
    .bind(req.unit_price)
    .bind(&req.remark)
    .bind(now)
    .bind(serial_id)
    .bind_tenant_scope(&tenant_scope)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(serial) => ApiResponse::success(serial, "更新序列号成功"),
        Err(sqlx::Error::RowNotFound) => {
            ApiResponse::conflict("序列号不存在、当前状态非法或不允许该状态流转")
        }
        Err(e) => {
            tracing::error!("更新序列号失败: {}", e);
            ApiResponse::from(TopemsError::Internal("更新序列号失败".to_string()))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["wms:serial_number:delete"])),
    path = "/api/wms/serial-numbers/{id}",
    tag = "wms",
    responses(
        (status = 200, description = "删除成功"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn delete_serial_number(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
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

    let serial_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的序列号ID".to_string()))
        }
    };

    let tenant_scope = match TenantScope::require_tenant(&claims) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return ApiResponse::from(TopemsError::ValidationFailed(message));
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        "UPDATE wms.serial_numbers SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL AND status = 'in_stock'"
    ))
    .bind(serial_id)
    .bind_tenant_scope(&tenant_scope)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success("".to_string(), "删除序列号成功")
        }
        Ok(_) => ApiResponse::conflict("序列号不存在、已删除或不允许删除当前状态"),
        Err(e) => {
            tracing::error!("删除序列号失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除序列号失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:serial_number:read"])),
    path = "/api/wms/serial-numbers/statistics",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn get_serial_number_statistics(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: axum::http::HeaderMap,
    Query(params): Query<serde_json::Value>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<SerialNumberStatistics> {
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

    // 非法 UUID 原先被静默忽略 → 退回「不限仓库」的全仓统计，这里显式 400
    let warehouse_id = match params.get("warehouse_id").and_then(|v| v.as_str()) {
        Some(raw) if !raw.trim().is_empty() => match Uuid::parse_str(raw.trim()) {
            Ok(u) => Some(u),
            Err(_) => return ApiResponse::bad_request("warehouse_id 不是合法 UUID"),
        },
        _ => None,
    };

    let result = sqlx::query(
        only_own_schema_query!("wms", r#"
        SELECT
            COUNT(*)::bigint as total_serials,
            COALESCE(SUM(CASE WHEN status = 'in_stock' THEN 1 ELSE 0 END), 0)::bigint as in_stock_count,
            COALESCE(SUM(CASE WHEN status = 'out_stock' THEN 1 ELSE 0 END), 0)::bigint as out_stock_count,
            COALESCE(SUM(CASE WHEN quality_status = 'pending' THEN 1 ELSE 0 END), 0)::bigint as quality_pending_count,
            COALESCE(SUM(CASE WHEN warranty_end_date IS NOT NULL AND warranty_end_date > NOW() AND warranty_end_date <= NOW() + INTERVAL '30 days' THEN 1 ELSE 0 END), 0)::bigint as warranty_expiring_soon_count
        FROM wms.serial_numbers
        WHERE deleted_at IS NULL
          AND ($1::uuid IS NULL OR warehouse_id = $1::uuid)
          AND tenant_id = $2::uuid
          AND status = ANY(ARRAY['in_stock','reserved','out_stock','frozen','scrapped'])
          AND quality_status = ANY(ARRAY['pending','inspecting','qualified','unqualified'])
        "#),
    )
    .bind(warehouse_id)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(row) => {
            let statistics = SerialNumberStatistics {
                total_serials: row.try_get::<i64, _>("total_serials").unwrap_or(0),
                in_stock_count: row.try_get::<i64, _>("in_stock_count").unwrap_or(0),
                out_stock_count: row.try_get::<i64, _>("out_stock_count").unwrap_or(0),
                quality_pending_count: row.try_get::<i64, _>("quality_pending_count").unwrap_or(0),
                warranty_expiring_soon_count: row
                    .try_get::<i64, _>("warranty_expiring_soon_count")
                    .unwrap_or(0),
            };
            ApiResponse::success(statistics, "获取序列号统计成功")
        }
        Err(e) => {
            tracing::error!("获取序列号统计失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取序列号统计失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    // 本服务权限粒度只有 wms:read / wms:write（见 shared/permission.rs 的映射），
    // 此前注解写 wms:transfer:write 在权限表里根本不存在，与真实校验口径不一致。
    security(("BearerAuth" = ["wms:write"])),
    path = "/serial-numbers/{id}/transfer-location",
    tag = "serial_number",
    operation_id = "transfer_location",
    request_body = TransferLocationRequest,
    responses(
        (status = 200, description = "移库成功，返回更新后的序列号"),
        (status = 400, description = "序列号 ID 非法、目标库位缺失/不存在/跨仓"),
        (status = 409, description = "序列号状态不允许移库，或目标库位已冻结"),
    ),
)]
pub async fn transfer_location(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<TransferLocationRequest>,
) -> ApiResponse<SerialNumber> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let serial_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的序列号ID".to_string()))
        }
    };

    let tenant_scope = match TenantScope::require_tenant(&claims) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return ApiResponse::from(TopemsError::ValidationFailed(message));
        }
    };

    // 目标库位必须在同一租户、同一仓库、未删除、启用且未冻结——
    // 此前只 UPDATE location_id，跨仓库/冻结库位/不存在的 UUID 都会「成功」。
    let target = sqlx::query(
        r#"
        SELECT id, warehouse_id, COALESCE(is_active, true) AS is_active,
               COALESCE(is_blocked, false) AS is_blocked
        FROM wms.locations
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#,
    )
    .bind(req.to_location_id)
    .bind_tenant_scope(&tenant_scope)
    .fetch_optional(&mut **txn)
    .await;

    let (target_warehouse, target_active, target_blocked) = match target {
        Ok(Some(row)) => (
            row.try_get::<Option<Uuid>, _>("warehouse_id")
                .ok()
                .flatten(),
            row.try_get::<bool, _>("is_active").unwrap_or(true),
            row.try_get::<bool, _>("is_blocked").unwrap_or(false),
        ),
        Ok(None) => return ApiResponse::bad_request("目标库位不存在或不属于当前租户"),
        Err(e) => {
            tracing::error!("查询目标库位失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询目标库位失败".to_string()));
        }
    };
    if target_blocked {
        return ApiResponse::conflict("目标库位已冻结，不允许移入");
    }
    if !target_active {
        return ApiResponse::conflict("目标库位已停用，不允许移入");
    }

    let current = sqlx::query("SELECT warehouse_id FROM wms.serial_numbers WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL AND status IN ('in_stock', 'reserved')")
        .bind(serial_id)
        .bind_tenant_scope(&tenant_scope)
        .fetch_optional(&mut **txn)
        .await;
    let current_warehouse = match current {
        Ok(Some(row)) => row
            .try_get::<Option<Uuid>, _>("warehouse_id")
            .ok()
            .flatten(),
        Ok(None) => return ApiResponse::conflict("序列号不存在或当前状态不允许转移库位"),
        Err(e) => {
            tracing::error!("查询序列号所属仓库失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("转移库位失败".to_string()));
        }
    };
    if let (Some(from), Some(to)) = (current_warehouse, target_warehouse) {
        if from != to {
            return ApiResponse::bad_request("目标库位与序列号不在同一仓库，请走调拨单");
        }
    }

    let result = sqlx::query_as::<_, SerialNumber>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.serial_numbers SET
            location_id = $1,
            updated_at = NOW()
        WHERE id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL
          AND status IN ('in_stock', 'reserved')
        RETURNING *
        "#
    ))
    .bind(req.to_location_id)
    .bind(serial_id)
    .bind_tenant_scope(&tenant_scope)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(serial) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(serial, "转移库位成功")
        }
        Err(sqlx::Error::RowNotFound) => {
            ApiResponse::conflict("序列号不存在或当前状态不允许转移库位")
        }
        Err(e) => {
            tracing::error!("转移库位失败: {}", e);
            ApiResponse::from(TopemsError::Internal("转移库位失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/serial-numbers/{id}/trace",
    tag = "serial_number",
    operation_id = "get_trace",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_trace(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let serial_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的序列号ID".to_string()))
        }
    };

    // C 类：追踪查询只允许本租户用户，缺租户即 400。
    let tenant_scope = match TenantScope::require_tenant(&claims) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return ApiResponse::from(TopemsError::ValidationFailed(message));
        }
    };

    // S2：接真实 serial_number 表返回追踪记录（非空）
    // fail-closed RLS 后必须复用请求事务（带 app.tenant_id），裸池会读 0 行
    let row = sqlx::query(only_own_schema_query!(
        "wms",
        r#"SELECT id, serial_no, batch_no, status, location_code, created_at, updated_at
           FROM wms.serial_numbers WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
             AND status = ANY(ARRAY['in_stock','reserved','out_stock','frozen','scrapped'])
             AND quality_status = ANY(ARRAY['pending','inspecting','qualified','unqualified'])"#,
        "core"
    ))
    .bind(serial_id)
    .bind_tenant_scope(&tenant_scope)
    .fetch_optional(&mut **txn)
    .await;

    match row {
        Ok(Some(r)) => {
            // 原来用 Row::get 强解，status（列可空）/location_code 为 NULL 时会直接 panic；
            // 追踪查询不该因为一行历史数据把请求打成 500。
            let record = serde_json::json!({
                "id": r.try_get::<Uuid, _>("id").ok(),
                "serial_no": r.try_get::<String, _>("serial_no").unwrap_or_default(),
                "batch_no": r.try_get::<Option<String>, _>("batch_no").unwrap_or(None),
                "status": r.try_get::<Option<String>, _>("status").unwrap_or(None),
                "location": r.try_get::<Option<String>, _>("location_code").unwrap_or(None),
                "created_at": r.try_get::<chrono::DateTime<Utc>, _>("created_at").ok(),
                "updated_at": r.try_get::<chrono::DateTime<Utc>, _>("updated_at").ok(),
                "event_type": "lifecycle",
            });
            ApiResponse::success(vec![record], "获取序列号追踪成功")
        }
        Ok(None) => ApiResponse::success(vec![], "序列号不存在"),
        Err(e) => ApiResponse::server_error(&format!("查询失败: {e}")),
    }
}
