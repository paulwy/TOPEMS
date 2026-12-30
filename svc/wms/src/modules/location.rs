use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use crate::models::{CreateLocationRequest, Location, UpdateLocationRequest};
use crate::modules::audit::log_audit_event;
use crate::modules::location_status::{readable_values, LocationStatus};
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::scope::tenant_of;
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

#[derive(Debug, Deserialize)]
pub struct LocationPaginationParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub warehouse_id: Option<String>,
    pub zone_id: Option<String>,
    pub location_type: Option<String>,
    pub storage_type: Option<String>,
    pub isactive: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationStatusSummary {
    pub warehouse_id: String,
    pub total_locations: i64,
    pub empty_locations: i64,
    pub partially_filled: i64,
    pub full_locations: i64,
    pub inactive_locations: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BatchUpdateRequest {
    pub ids: Vec<String>,
    pub updates: UpdateLocationRequest,
}

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route("/locations", get(list_locations).post(create_location))
        .route(
            "/locations/{id}",
            get(get_location)
                .put(update_location)
                .delete(delete_location),
        )
        .route("/locations/status", get(get_location_status))
        .route(
            "/locations/batch",
            post(batch_create_locations).put(batch_update_locations),
        )
        .route("/locations/batch-delete", post(batch_delete_locations))
}

/// 批量写入条数上限，与其它 WMS 批量接口保持一致。
const MAX_BATCH_ITEMS: usize = 500;

/// 容量入参校验：必须有限且非负。
fn validate_capacity(capacity: Option<f64>) -> Result<(), String> {
    if let Some(capacity) = capacity {
        if !capacity.is_finite() || capacity < 0.0 {
            return Err("库位容量必须为非负数".to_string());
        }
    }
    Ok(())
}

/// 库位编码与容量入参校验。
fn validate_location_input(code: &str, capacity: Option<f64>) -> Result<(), String> {
    if code.trim().is_empty() {
        return Err("库位编码不能为空".to_string());
    }
    validate_capacity(capacity)
}

/// 仓库归属校验：仓库必须存在、未软删且属于当前租户。
///
/// `wms.locations.warehouse_id` 上没有外键，不校验就能挂到别的租户或不存在的仓库上。
async fn ensure_warehouse_owned(
    conn: &mut sqlx::PgConnection,
    tenant: Uuid,
    warehouse_id: Uuid,
) -> Result<(), String> {
    let exists = sqlx::query_scalar::<_, bool>(only_own_schema_query!(
        "wms",
        "SELECT EXISTS(SELECT 1 FROM wms.warehouses WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid)"
    ))
    .bind(warehouse_id)
    .bind(tenant)
    .fetch_one(conn)
    .await
    .map_err(|e| format!("校验仓库归属失败: {e}"))?;
    if exists {
        Ok(())
    } else {
        Err("仓库不存在或不属于当前租户".to_string())
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:location:read"])),
    path = "/api/wms/locations",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn list_locations(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Query(params): Query<LocationPaginationParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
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
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    // wms.locations 上没有 zone_id / storage_type 列，静默忽略会让前端筛选「看起来生效」。
    if params
        .zone_id
        .as_deref()
        .is_some_and(|value| !value.trim().is_empty())
        || params
            .storage_type
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
    {
        return ApiResponse::bad_request("暂不支持按 zone_id / storage_type 过滤库位");
    }
    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter: Option<Vec<String>> = match params.status.as_deref() {
        Some(raw) if raw != "all" && !raw.trim().is_empty() => {
            match LocationStatus::from_read_str(raw.trim()) {
                Ok(status) => Some(status.read_values_owned()),
                Err(msg) => return ApiResponse::bad_request(&msg),
            }
        }
        _ => None,
    };
    // 读侧接受规范值与历史别名，否则旧行在列表里查不到也改不了。
    let readable_statuses: Vec<String> = readable_values();
    let location_type = params
        .location_type
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let is_active = params.isactive;
    let warehouse_id: Option<Uuid> = match params.warehouse_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => match Uuid::parse_str(raw.trim()) {
            Ok(id) => Some(id),
            Err(_) => return ApiResponse::bad_request("无效的仓库ID"),
        },
        _ => None,
    };

    let result = sqlx::query_as::<_, Location>(
        only_own_schema_query!("wms", r#"
        SELECT id, COALESCE(tenant_id, '00000000-0000-0000-0000-000000000000') AS tenant_id, warehouse_id, location_code AS code, location_name AS name, location_type AS type, capacity::float8 AS capacity, status, created_at, updated_at
        FROM wms.locations
        WHERE ($1::text IS NULL OR location_name ILIKE $1 OR location_code ILIKE $1)
          AND ($2::text[] IS NULL OR status = ANY($2))
          AND ($3::uuid IS NULL OR warehouse_id = $3)
          AND status = ANY($6::text[])
          AND ($8::text IS NULL OR location_type = $8)
          AND ($9::boolean IS NULL OR COALESCE(is_active, true) = $9)
          AND deleted_at IS NULL
          AND tenant_id = $7::uuid
        ORDER BY created_at DESC
        LIMIT $4 OFFSET $5
        "#),
    )
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(warehouse_id)
    .bind(page_size)
    .bind(offset)
    .bind(&readable_statuses)
    .bind(tenant)
    .bind(location_type)
    .bind(is_active)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(locations) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.locations
                WHERE deleted_at IS NULL AND ($1::text IS NULL OR location_name ILIKE $1 OR location_code ILIKE $1)
                  AND ($2::text[] IS NULL OR status = ANY($2))
                  AND ($3::uuid IS NULL OR warehouse_id = $3)
                  AND status = ANY($4::text[])
                  AND ($5::text IS NULL OR location_type = $5)
                  AND ($6::boolean IS NULL OR COALESCE(is_active, true) = $6)
                  AND tenant_id = $7::uuid
                "#
            ))
            .bind(&search_pattern)
            .bind(&status_filter)
            .bind(warehouse_id)
            .bind(&readable_statuses)
            .bind(location_type)
            .bind(is_active)
            .bind(tenant)
            .fetch_one(&mut **txn)
            .await;

            let total = match count_result {
                Ok(total) => total,
                Err(e) => {
                    tracing::error!("统计库位总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "统计库位总数失败".to_string(),
                    ));
                }
            };

            ApiResponse::success(
                serde_json::json!({
                    "items": locations,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取库位列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取库位列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取库位列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:location:admin"])),
    path = "/api/wms/locations",
    tag = "wms",
    responses(
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn create_location(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateLocationRequest>,
) -> ApiResponse<Location> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let request_data = serde_json::to_value(&req).ok();
    let id = Uuid::new_v4();
    let now = Utc::now();

    // 租户一律来自 tenant_of：超管必须显式携带 x-tenant-id，绝不落 NULL 公共行。
    let tenant_id: Uuid = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    if let Err(msg) = validate_location_input(&req.code, req.capacity) {
        return ApiResponse::bad_request(&msg);
    }
    if let Some(warehouse_id) = req.warehouse_id {
        if let Err(msg) = ensure_warehouse_owned(&mut **txn, tenant_id, warehouse_id).await {
            return ApiResponse::bad_request(&msg);
        }
    }

    let result = sqlx::query_as::<_, Location>(
        only_own_schema_query!("wms", r#"
        INSERT INTO wms.locations (id, warehouse_id, location_code, location_name, location_type, capacity, status, created_at, updated_at, tenant_id, organization_id, org_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $10, $10)
        RETURNING id, COALESCE(tenant_id, '00000000-0000-0000-0000-000000000000') AS tenant_id, warehouse_id, location_code AS code, location_name AS name, location_type AS type, capacity::float8 AS capacity, status, created_at, updated_at
        "#),
    )

    .bind(id)
    .bind(req.warehouse_id)
    .bind(&req.code)
    .bind(&req.name)
    .bind(&req.r#type)
    .bind(req.capacity)
    .bind(LocationStatus::DEFAULT.as_db_str())
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(location) => (
            ApiResponse::success(location.clone(), "库位创建成功"),
            "success",
            None,
        ),
        Err(e) => {
            tracing::error!("创建库位失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("库位创建失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(location) = &result {
        serde_json::to_value(location).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "create".to_string(),
        "location".to_string(),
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
    security(("BearerAuth" = ["wms:location:read"])),
    path = "/api/wms/locations/{id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn get_location(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Location> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let location_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的库位ID".to_string()))
        }
    };

    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let readable_statuses: Vec<String> = readable_values();
    let result = sqlx::query_as::<_, Location>(
        only_own_schema_query!("wms", r#"
        SELECT id, COALESCE(tenant_id, '00000000-0000-0000-0000-000000000000') AS tenant_id, warehouse_id, location_code AS code, location_name AS name, location_type AS type, capacity::float8 AS capacity, status, created_at, updated_at
        FROM wms.locations WHERE id = $1 AND status = ANY($2::text[]) AND deleted_at IS NULL AND tenant_id = $3::uuid
        "#),
    )
    .bind(location_id)
    .bind(&readable_statuses)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(location)) => ApiResponse::success(location, "获取库位成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("库位不存在".to_string())),
        Err(e) => {
            tracing::error!("获取库位失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取库位失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:location:admin"])),
    path = "/api/wms/locations/{id}",
    tag = "wms",
    responses(
        (status = 200, description = "更新成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn update_location(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateLocationRequest>,
) -> ApiResponse<Location> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let location_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的库位ID".to_string()))
        }
    };

    let request_data = serde_json::to_value(&req).ok();
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    if let Some(code) = req.code.as_deref() {
        if code.trim().is_empty() {
            return ApiResponse::bad_request("库位编码不能为空");
        }
    }
    if let Err(msg) = validate_capacity(req.capacity) {
        return ApiResponse::bad_request(&msg);
    }
    if let Some(warehouse_id) = req.warehouse_id {
        if let Err(msg) = ensure_warehouse_owned(&mut **txn, tenant, warehouse_id).await {
            return ApiResponse::bad_request(&msg);
        }
    }
    // 容量下调到低于在库数量会让 current_quantity > capacity，先拦在入口。
    if let Some(capacity) = req.capacity {
        let current_quantity = sqlx::query_scalar::<_, f64>(only_own_schema_query!(
            "wms",
            "SELECT COALESCE(current_quantity, 0)::float8 FROM wms.locations WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
        ))
        .bind(location_id)
        .bind(tenant)
        .fetch_optional(&mut **txn)
        .await;
        match current_quantity {
            Ok(Some(current)) if current > capacity => {
                return ApiResponse::bad_request("库位容量不能小于当前库存数量");
            }
            Ok(_) => {}
            Err(e) => return ApiResponse::from(TopemsError::internal("查询库位库存失败", e)),
        }
    }

    let readable_statuses: Vec<String> = readable_values();
    let existing = sqlx::query_as::<_, Location>(
        only_own_schema_query!("wms", r#"
        SELECT id, COALESCE(tenant_id, '00000000-0000-0000-0000-000000000000') AS tenant_id, warehouse_id, location_code AS code, location_name AS name, location_type AS type, capacity::float8 AS capacity, status, created_at, updated_at FROM wms.locations WHERE deleted_at IS NULL AND id = $1 AND status = ANY($2::text[]) AND tenant_id = $3::uuid
        "#),
    )
    .bind(location_id)
    .bind(&readable_statuses)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(l)) => l,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("库位不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询库位失败", e)),
    };

    let warehouse_id = req.warehouse_id.or(existing.warehouse_id);
    let code = req.code.unwrap_or(existing.code);
    let name = req.name.or(existing.name);
    let r#type = req.r#type.or(existing.r#type);
    let capacity = req.capacity.or(existing.capacity);
    // 旧行可能存的是历史别名（empty / partially_filled），读侧按别名归一，写侧仍只落规范值。
    let current_status = match LocationStatus::from_read_str(&existing.status) {
        Ok(status) => status,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let requested_status = match req.status.as_deref() {
        Some(raw) => match LocationStatus::from_db_str(raw) {
            Ok(status) => status,
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => current_status,
    };
    let status = requested_status.as_db_str().to_string();
    // 乐观锁条件用库里原值，否则别名行永远匹配不上、更新恒 conflict。
    let previous_status = existing.status.clone();
    let now = Utc::now();

    let result = sqlx::query_as::<_, Location>(
        only_own_schema_query!("wms", r#"
        UPDATE wms.locations SET
            warehouse_id = $2, location_code = $3, location_name = $4, location_type = $5, capacity = $6,
            status = $7, updated_at = $8
        WHERE id = $1 AND status = $9 AND deleted_at IS NULL AND tenant_id = $10::uuid
        RETURNING id, COALESCE(tenant_id, '00000000-0000-0000-0000-000000000000') AS tenant_id, warehouse_id, location_code AS code, location_name AS name, location_type AS type, capacity::float8 AS capacity, status, created_at, updated_at
        "#),
    )
    .bind(location_id)
    .bind(warehouse_id)
    .bind(&code)
    .bind(&name)
    .bind(&r#type)
    .bind(capacity)
    .bind(&status)
    .bind(now)
    .bind(&previous_status)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(location) => (
            ApiResponse::success(location.clone(), "库位更新成功"),
            "success",
            None,
        ),
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::conflict("库位状态已变化，请刷新后重试"),
            "conflict",
            None,
        ),
        Err(e) => {
            tracing::error!("更新库位失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("库位更新失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(location) = &result {
        serde_json::to_value(location).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "location".to_string(),
        Some(location_id),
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

// gate: admin-only
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["wms:location:admin"])),
    path = "/api/wms/locations/{id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_location(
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

    let location_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的库位ID".to_string()))
        }
    };

    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    // 库位上还有库存时不允许删除：删除只是软删库位，库存行会继续指着它，
    // 之后盘点/出库按库位取行就会落到一个「已删除」的库位上。
    let occupied = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "wms",
        "SELECT COUNT(*) FROM wms.inventory WHERE location_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL AND quantity <> 0"
    ))
    .bind(location_id)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await;
    match occupied {
        Ok(0) => {}
        Ok(_) => {
            return ApiResponse::conflict("库位仍有库存，请先移库后再删除");
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("校验库位库存失败", e)),
    }

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        "UPDATE wms.locations SET deleted_at = NOW() WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid"
    ))
    .bind(location_id)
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
                ApiResponse::success("".to_string(), "库位删除成功"),
                "success",
                None,
            )
        }
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("库位不存在".to_string())),
            "error",
            Some("库位不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除库位失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("库位删除失败".to_string())),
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
        "location".to_string(),
        Some(location_id),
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

#[derive(Debug, Deserialize)]
pub struct LocationStatusParams {
    pub warehouse_id: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:location:read"])),
    path = "/api/wms/locations/status",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn get_location_status(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Query(params): Query<LocationStatusParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<LocationStatusSummary> {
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
    let warehouse_id: Option<Uuid> = match params.warehouse_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => match Uuid::parse_str(raw.trim()) {
            Ok(id) => Some(id),
            Err(_) => return ApiResponse::bad_request("无效的仓库ID"),
        },
        _ => None,
    };

    // 状态口径取自 LocationStatus 单一事实来源，并并入历史别名，避免旧行不计入任何桶。
    let available = LocationStatus::Available.read_values_owned();
    let partial = LocationStatus::Partial.read_values_owned();
    let full = LocationStatus::Full.read_values_owned();
    let inactive = LocationStatus::Inactive.read_values_owned();
    let result = sqlx::query_as::<_, (i64, i64, i64, i64, i64)>(only_own_schema_query!(
        "wms",
        r#"
        SELECT
            COUNT(*)::bigint AS total_locations,
            COUNT(*) FILTER (WHERE status = ANY($3))::bigint AS empty_locations,
            COUNT(*) FILTER (WHERE status = ANY($4))::bigint AS partially_filled,
            COUNT(*) FILTER (WHERE status = ANY($5))::bigint AS full_locations,
            COUNT(*) FILTER (WHERE status = ANY($6))::bigint AS inactive_locations
        FROM wms.locations
        WHERE deleted_at IS NULL
          AND tenant_id = $2::uuid
          AND ($1::uuid IS NULL OR warehouse_id = $1::uuid)
        "#
    ))
    .bind(warehouse_id)
    .bind(tenant)
    .bind(available)
    .bind(partial)
    .bind(full)
    .bind(inactive)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok((total, empty, partially, full_count, inactive_count)) => {
            let summary = LocationStatusSummary {
                warehouse_id: warehouse_id.map(|id| id.to_string()).unwrap_or_default(),
                total_locations: total,
                empty_locations: empty,
                partially_filled: partially,
                full_locations: full_count,
                inactive_locations: inactive_count,
            };
            ApiResponse::success(summary, "获取库位状态统计成功")
        }
        Err(e) => {
            tracing::error!("获取库位状态统计失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取库位状态统计失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:location:admin"])),
    path = "/api/wms/locations/batch",
    tag = "wms",
    responses(
        (status = 201, description = "批量创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn batch_create_locations(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<Vec<CreateLocationRequest>>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let mut created_locations = Vec::new();
    let now = Utc::now();
    // 租户一律来自 tenant_of：超管必须显式携带 x-tenant-id，绝不落 NULL 公共行。
    let tenant_id: Uuid = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    if req.is_empty() {
        return ApiResponse::bad_request("批量创建库位列表不能为空");
    }
    if req.len() > MAX_BATCH_ITEMS {
        return ApiResponse::bad_request("单次批量创建不能超过 500 条");
    }

    // 先整批校验再写入：原来对单条失败静默跳过，会把部分失败报成全部成功。
    for (index, item) in req.iter().enumerate() {
        if let Err(msg) = validate_location_input(&item.code, item.capacity) {
            return ApiResponse::bad_request(&format!("第 {} 条：{msg}", index + 1));
        }
    }
    let mut warehouse_ids: Vec<Uuid> = req.iter().filter_map(|item| item.warehouse_id).collect();
    warehouse_ids.sort();
    warehouse_ids.dedup();
    for warehouse_id in warehouse_ids {
        if let Err(msg) = ensure_warehouse_owned(&mut **txn, tenant_id, warehouse_id).await {
            return ApiResponse::bad_request(&format!("{msg}：{warehouse_id}"));
        }
    }

    let default_status = LocationStatus::DEFAULT.as_db_str();
    for item in req {
        let id = Uuid::new_v4();
        let result = sqlx::query_as::<_, Location>(
            only_own_schema_query!("wms", r#"
            INSERT INTO wms.locations (id, warehouse_id, location_code, location_name, location_type, capacity, status, created_at, updated_at, tenant_id, organization_id, org_id)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $10, $10)
            RETURNING id, COALESCE(tenant_id, '00000000-0000-0000-0000-000000000000') AS tenant_id, warehouse_id, location_code AS code, location_name AS name, location_type AS type, capacity::float8 AS capacity, status, created_at, updated_at
            "#),
        )
        .bind(id)
        .bind(item.warehouse_id)
        .bind(&item.code)
        .bind(&item.name)
        .bind(&item.r#type)
        .bind(item.capacity)
        .bind(default_status)
        .bind(now)
        .bind(now)
        .bind(tenant_id)
        .fetch_one(&mut **txn)
        .await;

        match result {
            Ok(location) => created_locations.push(location),
            Err(e) => {
                tracing::error!("批量创建库位失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("批量创建库位失败".to_string()));
            }
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(
        serde_json::json!({
            "created_count": created_locations.len(),
            "locations": created_locations
        }),
        "批量创建库位成功",
    )
}

// gate: admin-only
#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:location:admin"])),
    path = "/api/wms/locations/batch",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn batch_update_locations(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<BatchUpdateRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    if req.ids.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "无效的库位ID列表".to_string(),
        ));
    }
    if req.ids.len() > MAX_BATCH_ITEMS {
        return ApiResponse::bad_request("单次批量更新不能超过 500 条");
    }
    // 逐个解析，任一条非法即 400；原来静默丢弃会把「改 3 条成功 1 条」报成成功。
    let mut ids: Vec<Uuid> = Vec::with_capacity(req.ids.len());
    for raw in &req.ids {
        match Uuid::parse_str(raw.trim()) {
            Ok(id) => ids.push(id),
            Err(_) => return ApiResponse::bad_request(&format!("无效的库位ID：{raw}")),
        }
    }

    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    if let Some(code) = req.updates.code.as_deref() {
        if code.trim().is_empty() {
            return ApiResponse::bad_request("库位编码不能为空");
        }
    }
    if let Err(msg) = validate_capacity(req.updates.capacity) {
        return ApiResponse::bad_request(&msg);
    }
    if let Some(warehouse_id) = req.updates.warehouse_id {
        if let Err(msg) = ensure_warehouse_owned(&mut **txn, tenant, warehouse_id).await {
            return ApiResponse::bad_request(&msg);
        }
    }
    // 状态必须落在 LocationStatus 规范集内，原实现把前端字符串原样写库。
    let status = match req.updates.status.as_deref() {
        Some(raw) => match LocationStatus::from_db_str(raw) {
            Ok(status) => Some(status.as_db_str()),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    let now = Utc::now();

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.locations SET
            warehouse_id = COALESCE($1, warehouse_id),
            location_code = COALESCE($2, location_code),
            location_name = COALESCE($3, location_name),
            location_type = COALESCE($4, location_type),
            capacity = COALESCE($5, capacity),
            status = COALESCE($6, status),
            updated_at = $7
        WHERE id = ANY($8) AND deleted_at IS NULL AND tenant_id = $9::uuid
        "#
    ))
    .bind(req.updates.warehouse_id)
    .bind(&req.updates.code)
    .bind(&req.updates.name)
    .bind(&req.updates.r#type)
    .bind(req.updates.capacity)
    .bind(status)
    .bind(now)
    .bind(&ids)
    .bind(tenant)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(r) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(
                serde_json::json!({ "updated_count": r.rows_affected() }),
                "批量更新库位成功",
            )
        }
        Err(e) => {
            tracing::error!("批量更新库位失败: {}", e);
            ApiResponse::from(TopemsError::Internal("批量更新库位失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:location:admin"])),
    path = "/api/wms/locations/batch-delete",
    tag = "wms",
    responses(
        (status = 200, description = "批量删除成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn batch_delete_locations(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let raw_ids = match req.get("ids").and_then(|v| v.as_array()) {
        Some(arr) if !arr.is_empty() => arr,
        _ => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的库位ID列表".to_string(),
            ))
        }
    };
    if raw_ids.len() > MAX_BATCH_ITEMS {
        return ApiResponse::bad_request("单次批量删除不能超过 500 条");
    }
    // 逐个解析，任一条非法即 400：原来静默丢弃会让「删 3 条成功 1 条」报成成功。
    let mut ids: Vec<Uuid> = Vec::with_capacity(raw_ids.len());
    for raw in raw_ids {
        match raw.as_str().and_then(|s| Uuid::parse_str(s.trim()).ok()) {
            Some(id) => ids.push(id),
            None => return ApiResponse::bad_request("ids 必须是非空 UUID 字符串数组"),
        }
    }

    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let occupied = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "wms",
        "SELECT COUNT(DISTINCT location_id) FROM wms.inventory WHERE location_id = ANY($1) AND tenant_id = $2::uuid AND deleted_at IS NULL AND quantity > 0"
    ))
    .bind(&ids)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await;
    match occupied {
        Ok(0) => {}
        Ok(count) => {
            return ApiResponse::conflict(&format!("{count} 个库位仍有库存，请先移库后再删除"));
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("校验库位库存失败", e)),
    }

    // 批量删除同样要守住「库位上还有库存」：只要有占用就整批拒绝，
    // 不做「删一部分、跳一部分」的静默取舍。
    let occupied = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "wms",
        "SELECT COUNT(*) FROM wms.inventory \
         WHERE location_id = ANY($1) AND deleted_at IS NULL AND quantity <> 0"
    ))
    .bind(&ids)
    .fetch_one(&mut **txn)
    .await;
    match occupied {
        Ok(c) if c > 0 => {
            return ApiResponse::conflict(&format!(
                "选中的库位中有 {} 条库存占用，请先移库或清空后再删除",
                c
            ))
        }
        Ok(_) => {}
        Err(e) => {
            tracing::error!("检查库位占用失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("批量删除库位失败".to_string()));
        }
    }

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        "UPDATE wms.locations SET deleted_at = NOW() WHERE id = ANY($1) AND deleted_at IS NULL AND tenant_id = $2::uuid"
    ))
    .bind(&ids)
    .bind(tenant)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(r) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(
                serde_json::json!({ "deleted_count": r.rows_affected() }),
                "批量删除库位成功",
            )
        }
        Err(e) => {
            tracing::error!("批量删除库位失败: {}", e);
            ApiResponse::from(TopemsError::Internal("批量删除库位失败".to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_location_pagination_params_deserialize() {
        let query = "search=A01&status=active&warehouse_id=WH001&zone_id=Z01&location_type=storage&storage_type=pallet&isactive=true";
        let params: LocationPaginationParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.search.as_deref(), Some("A01"));
        assert_eq!(params.status.as_deref(), Some("active"));
        assert_eq!(params.warehouse_id.as_deref(), Some("WH001"));
        assert_eq!(params.zone_id.as_deref(), Some("Z01"));
        assert_eq!(params.location_type.as_deref(), Some("storage"));
        assert_eq!(params.storage_type.as_deref(), Some("pallet"));
        assert_eq!(params.isactive, Some(true));
    }

    #[test]
    fn test_location_pagination_params_default() {
        let query = "";
        let params: LocationPaginationParams = serde_urlencoded::from_str(query).unwrap();
        assert!(params.search.is_none());
        assert!(params.status.is_none());
        assert!(params.warehouse_id.is_none());
        assert!(params.zone_id.is_none());
        assert!(params.location_type.is_none());
        assert!(params.storage_type.is_none());
        assert!(params.isactive.is_none());
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
    }

    #[test]
    fn test_location_status_summary_serialization() {
        let summary = LocationStatusSummary {
            warehouse_id: "WH001".to_string(),
            total_locations: 100,
            empty_locations: 20,
            partially_filled: 30,
            full_locations: 40,
            inactive_locations: 10,
        };
        let json = serde_json::to_value(&summary).unwrap();
        assert_eq!(json["warehouse_id"], "WH001");
        assert_eq!(json["total_locations"], 100);
        assert_eq!(json["empty_locations"], 20);
        assert_eq!(json["partially_filled"], 30);
        assert_eq!(json["full_locations"], 40);
        assert_eq!(json["inactive_locations"], 10);
    }

    #[test]
    fn test_location_status_summary_clone() {
        let summary = LocationStatusSummary {
            warehouse_id: "WH001".to_string(),
            total_locations: 50,
            empty_locations: 10,
            partially_filled: 15,
            full_locations: 20,
            inactive_locations: 5,
        };
        let cloned = summary.clone();
        assert_eq!(summary.warehouse_id, cloned.warehouse_id);
        assert_eq!(summary.total_locations, cloned.total_locations);
        assert_eq!(summary.empty_locations, cloned.empty_locations);
    }

    #[test]
    fn test_batch_update_request_deserialize() {
        let json = r#"{
            "ids": ["loc1", "loc2", "loc3"],
            "updates": {
                "status": "active",
                "zone_id": "Z01"
            }
        }"#;
        let request: BatchUpdateRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.ids.len(), 3);
        assert_eq!(request.ids[0], "loc1");
        assert_eq!(request.ids[1], "loc2");
        assert_eq!(request.ids[2], "loc3");
    }

    #[test]
    fn test_batch_update_request_empty_ids() {
        let json = r#"{
            "ids": [],
            "updates": {
                "status": "inactive"
            }
        }"#;
        let request: BatchUpdateRequest = serde_json::from_str(json).unwrap();
        assert!(request.ids.is_empty());
    }

    #[test]
    fn test_location_status_params_deserialize() {
        let query = "warehouse_id=WH001";
        let params: LocationStatusParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.warehouse_id.as_deref(), Some("WH001"));
    }

    #[test]
    fn test_location_status_params_default() {
        let query = "";
        let params: LocationStatusParams = serde_urlencoded::from_str(query).unwrap();
        assert!(params.warehouse_id.is_none());
    }

    #[test]
    fn test_validate_capacity_rejects_negative_and_non_finite() {
        assert!(validate_capacity(None).is_ok());
        assert!(validate_capacity(Some(0.0)).is_ok());
        assert!(validate_capacity(Some(12.5)).is_ok());
        assert!(validate_capacity(Some(-1.0)).is_err());
        assert!(validate_capacity(Some(f64::NAN)).is_err());
        assert!(validate_capacity(Some(f64::INFINITY)).is_err());
    }

    #[test]
    fn test_validate_location_input_requires_code() {
        assert!(validate_location_input("A-01", None).is_ok());
        assert!(validate_location_input("   ", None).is_err());
        assert!(validate_location_input("", Some(1.0)).is_err());
        assert!(validate_location_input("A-01", Some(-0.5)).is_err());
    }
}
