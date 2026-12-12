use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::*,
    Json, Router,
};
use chrono::Utc;
use serde::Deserialize;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::vehicle_status::{VehicleRequestStatus, VehicleStatus};
use super::ApiState;
use crate::models::{
    CreateVehicleRequest, CreateVehicleRequestRequest, UpdateVehicleRequest,
    UpdateVehicleRequestRequest, Vehicle, VehicleApplication, VehicleListItem,
};
use crate::modules::audit::{log_audit_event, AuditEventParams};
use crate::utils::validate_required_field;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::try_tenant_id_from_claims;
use topems_shared_core::response::PaginatedResponse;
use topems_shared_core::{response::ApiResponse, TopemsError};

#[derive(Debug, Deserialize)]
pub struct VehicleQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub vehicle_type: Option<String>,
    /// 含已删除（回收站）。仅超管可用；默认 false，列表口径为 `deleted_at IS NULL`。
    pub include_deleted: Option<bool>,
    /// 只看已删除。仅超管可用；与 `include_deleted` 同时为真时以本参数为准。
    pub only_deleted: Option<bool>,
}

/// 车辆响应归一：未知历史值回落默认态
fn normalize_vehicle(mut vehicle: Vehicle) -> Vehicle {
    vehicle.status = VehicleStatus::normalize(&vehicle.status).to_string();
    vehicle
}

/// 列表行归一：与 [`normalize_vehicle`] 同一口径
fn normalize_vehicle_item(mut item: VehicleListItem) -> VehicleListItem {
    item.status = VehicleStatus::normalize(&item.status).to_string();
    item
}

/// 用车申请响应归一：未知历史值回落默认态
fn normalize_vehicle_request(mut request: VehicleApplication) -> VehicleApplication {
    request.status = VehicleRequestStatus::normalize(&request.status).to_string();
    request
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/vehicles", get(list_vehicles).post(create_vehicle))
        .route(
            "/vehicles/{id}",
            get(get_vehicle).put(update_vehicle).delete(delete_vehicle),
        )
        .route("/vehicles/{id}/restore", post(restore_vehicle))
        .route(
            "/vehicle-requests",
            get(list_vehicle_requests).post(create_vehicle_request),
        )
        .route(
            "/vehicle-requests/{id}",
            get(get_vehicle_request)
                .put(update_vehicle_request)
                .delete(delete_vehicle_request),
        )
        .route("/vehicles/{id}/requests", get(get_vehicle_requests))
}

/// 列表 SQL 抽成常量，供 handler 与 db-tests 共用同一份口径（K3）。
///
/// `$4` 为回收站口径：`active`（默认，只取未删）/ `all`（含已删）/ `deleted`（只看已删）。
/// 计数 SQL 必须用同一个 CASE，否则又会出现「有行但 total 为 0」。
const LIST_VEHICLES_SQL: &str = only_own_schema_query!(
    "erp",
    r#"
        SELECT id, plate_number, brand, model, vehicle_type, status, driver, last_service, mileage, fuel_type, created_at, updated_at, deleted_at
        FROM erp.vehicles
        WHERE CASE $4::text
                WHEN 'deleted' THEN deleted_at IS NOT NULL
                WHEN 'all' THEN TRUE
                ELSE deleted_at IS NULL
              END
          AND ($1::text IS NULL OR plate_number ILIKE $1 OR brand ILIKE $1 OR model ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::text IS NULL OR vehicle_type = $3)
        ORDER BY created_at DESC
        LIMIT $5 OFFSET $6
        "#
);

const COUNT_VEHICLES_SQL: &str = only_own_schema_query!(
    "erp",
    r#"
                SELECT COUNT(*) FROM erp.vehicles
                WHERE CASE $4::text
                        WHEN 'deleted' THEN deleted_at IS NOT NULL
                        WHEN 'all' THEN TRUE
                        ELSE deleted_at IS NULL
                      END
                  AND ($1::text IS NULL OR plate_number ILIKE $1 OR brand ILIKE $1 OR model ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND ($3::text IS NULL OR vehicle_type = $3)
                "#
);

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/vehicles",
    responses(
        (status = 200, description = "list_vehicles OK")
    ),
    tag = "ERP/vehicles"
)]
pub async fn list_vehicles(
    State(_state): State<ApiState>,
    Query(params): Query<VehicleQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<PaginatedResponse<VehicleListItem>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    // 回收站口径：`active`（默认）/ `all`（含已删除）/ `deleted`（只看已删除）。
    // 越过默认口径属管理员视野：与还原入口同一判据（超管或 `erp:delete`），
    // 否则会出现「能还原但看不到回收站」的半截权限。
    let deleted_scope = if params.only_deleted.unwrap_or(false) {
        "deleted"
    } else if params.include_deleted.unwrap_or(false) {
        "all"
    } else {
        "active"
    };
    if deleted_scope != "active" && !can_manage_vehicle_recycle_bin(&claims) {
        return ApiResponse::error(403, "无权查看已删除车辆：需要 erp:delete 权限");
    }

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter: Option<String> = match VehicleStatus::parse_filter(params.status.as_deref())
    {
        Ok(Some(status)) => Some(status.as_db_str().to_string()),
        Ok(None) => None,
        Err(_) => {
            return ApiResponse::error(
                400,
                "status 取值非法，允许 available/in_use/maintenance/unavailable",
            )
        }
    };
    let type_filter = params.vehicle_type.clone();

    let result = sqlx::query_as::<_, VehicleListItem>(LIST_VEHICLES_SQL)
        .bind(&search_pattern)
        .bind(&status_filter)
        .bind(&type_filter)
        .bind(deleted_scope)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut **txn)
        .await;

    match result {
        Ok(vehicles) => {
            // 列表 SELECT 原先漏了 `deleted_at IS NULL`，而 COUNT 有：库里有 1 条软删车
            // 就出现「有行 + 分页 0-0 共 0 条」。现在两边口径一致；统计出错也不再
            // unwrap_or(0) 静默清零，而是明确报错。
            let count_result = sqlx::query_scalar::<_, i64>(COUNT_VEHICLES_SQL)
                .bind(&search_pattern)
                .bind(&status_filter)
                .bind(&type_filter)
                .bind(deleted_scope)
                .fetch_one(&mut **txn)
                .await;

            let total = match count_result {
                Ok(total) => total,
                Err(e) => {
                    tracing::error!("统计车辆总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "统计车辆总数失败".to_string(),
                    ));
                }
            };

            ApiResponse::success(
                PaginatedResponse::new(
                    vehicles
                        .into_iter()
                        .map(normalize_vehicle_item)
                        .collect::<Vec<_>>(),
                    total,
                    page,
                    page_size,
                ),
                "获取车辆列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取车辆列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取车辆列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/erp/vehicles",
    request_body = CreateVehicleRequest,
    responses(
        (status = 200, description = "create_vehicle OK")
    ),
    tag = "ERP/vehicles"
)]
pub async fn create_vehicle(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateVehicleRequest>,
) -> ApiResponse<Vehicle> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = validate_required_field("车牌号", &req.plate_number) {
        return ApiResponse::from(TopemsError::ValidationFailed(e.to_string()));
    }
    // 写入必须绑定真实租户：表已 FORCE RLS，NULL 行会被策略当共享行放行（跨租户可见）。
    // 只认 claims 里的租户（超管的 x-tenant-id 已由 tenant_middleware 写入 claims）；
    // 不采信请求头覆盖，claims 无租户即 400。
    let tenant_id = match try_tenant_id_from_claims(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let id = Uuid::new_v4();
    let now = Utc::now();

    let result = sqlx::query_as::<_, Vehicle>(
        only_own_schema_query!("erp", r#"
        INSERT INTO erp.vehicles (id, plate_number, brand, model, vehicle_type, status, driver, mileage, fuel_type, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
        RETURNING id, plate_number, brand, model, vehicle_type, status, driver, last_service, mileage, fuel_type, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(&req.plate_number)
    .bind(&req.brand)
    .bind(&req.model)
    .bind(&req.vehicle_type)
    .bind(VehicleStatus::DEFAULT.as_db_str())
    .bind(&req.driver)
    .bind(req.mileage)
    .bind(&req.fuel_type)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(vehicle) => (
            ApiResponse::success(normalize_vehicle(vehicle.clone()), "车辆创建成功"),
            "success".to_string(),
            None,
        ),
        Err(e) => {
            tracing::error!("创建车辆失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("车辆创建失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(vehicle) = &result {
        serde_json::to_value(vehicle).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "create".to_string(),
            entity_type: "vehicle".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: request_data,
            response_details: response_data,
            status,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/vehicles/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "get_vehicle OK")
    ),
    tag = "ERP/vehicles"
)]
pub async fn get_vehicle(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vehicle> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let result = sqlx::query_as::<_, Vehicle>(
        only_own_schema_query!("erp", r#"
        SELECT id, plate_number, brand, model, vehicle_type, status, driver, last_service, mileage, fuel_type, created_at, updated_at
        FROM erp.vehicles WHERE id = $1 AND deleted_at IS NULL
        "#),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(vehicle)) => ApiResponse::success(normalize_vehicle(vehicle), "获取车辆成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("车辆不存在".to_string())),
        Err(e) => {
            tracing::error!("获取车辆失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取车辆失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/erp/vehicles/{id}",
    request_body = UpdateVehicleRequest,
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "update_vehicle OK")
    ),
    tag = "ERP/vehicles"
)]
pub async fn update_vehicle(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<UpdateVehicleRequest>,
) -> ApiResponse<Vehicle> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let existing = sqlx::query_as::<_, Vehicle>(
        only_own_schema_query!("erp", "SELECT id, plate_number, brand, model, vehicle_type, status, driver, last_service, mileage, fuel_type, created_at, updated_at FROM erp.vehicles WHERE deleted_at IS NULL AND id = $1"),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(v)) => v,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("车辆不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询车辆失败: {}", e)),
    };

    let request_data = serde_json::to_value(&req).ok();

    let plate_number = req.plate_number.unwrap_or(existing.plate_number);
    let brand = req.brand.or(existing.brand);
    let model = req.model.or(existing.model);
    let vehicle_type = req.vehicle_type.or(existing.vehicle_type);
    let status: Option<String> = match req.status.as_deref() {
        None => Some(existing.status.clone()),
        Some(raw) => match VehicleStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str().to_string()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "status 取值非法，允许 available/in_use/maintenance/unavailable".to_string(),
                ))
            }
        },
    };
    let driver = req.driver.or(existing.driver);
    let last_service = req.last_service.or(existing.last_service);
    let mileage = req.mileage.or(existing.mileage);
    let fuel_type = req.fuel_type.or(existing.fuel_type);
    let now = Utc::now();

    let result = sqlx::query_as::<_, Vehicle>(
        only_own_schema_query!("erp", r#"
        UPDATE erp.vehicles SET
            plate_number = $2, brand = $3, model = $4, vehicle_type = $5, status = $6, driver = $7, last_service = $8, mileage = $9, fuel_type = $10, updated_at = $11
        WHERE id = $1
        RETURNING id, plate_number, brand, model, vehicle_type, status, driver, last_service, mileage, fuel_type, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(&plate_number)
    .bind(&brand)
    .bind(&model)
    .bind(&vehicle_type)
    .bind(&status)
    .bind(&driver)
    .bind(last_service)
    .bind(mileage)
    .bind(&fuel_type)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(vehicle) => (
            ApiResponse::success(normalize_vehicle(vehicle.clone()), "车辆更新成功"),
            "success".to_string(),
            None,
        ),
        Err(e) => {
            tracing::error!("更新车辆失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("车辆更新失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let response_data = if let Ok(vehicle) = &result {
        serde_json::to_value(vehicle).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "update".to_string(),
            entity_type: "vehicle".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: request_data,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:delete"])),
    path = "/erp/vehicles/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "delete_vehicle OK")
    ),
    tag = "ERP/vehicles"
)]
pub async fn delete_vehicle(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let result = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.vehicles SET deleted_at = NOW() WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => (
            ApiResponse::success("".to_string(), "车辆删除成功"),
            "success".to_string(),
            None,
        ),
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("车辆不存在".to_string())),
            "error".to_string(),
            Some("车辆不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除车辆失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("车辆删除失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let response_data = if let Ok(r) = &result {
        Some(serde_json::json!({ "rows_affected": r.rows_affected() }))
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "delete".to_string(),
            entity_type: "vehicle".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: None,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

/// 回收站视野（`include_deleted` / `only_deleted`）与还原动作共用同一判据：超管或持有
/// `erp:delete`。`Claims::has_permission` 已对超管短路，这里不重复判 `is_superuser`，
/// 否则两处判据会各写一遍、改一处漏一处。
fn can_manage_vehicle_recycle_bin(claims: &Claims) -> bool {
    claims.has_permission("erp:delete")
}

/// 还原软删车辆 SQL：只对 `deleted_at IS NOT NULL` 的行生效，因此重复还原自然落到
/// 「0 行命中 → 404」，不需要额外状态位。handler 与回归用例共用同一份，避免漂移。
const RESTORE_VEHICLE_SQL: &str = only_own_schema_query!(
    "erp",
    r#"
    UPDATE erp.vehicles SET deleted_at = NULL, updated_at = NOW()
    WHERE id = $1 AND deleted_at IS NOT NULL
    RETURNING id, plate_number, brand, model, vehicle_type, status, driver, last_service, mileage, fuel_type, created_at, updated_at
    "#
);

/// 还原软删车辆。
///
/// 删除是软删（`deleted_at`），没有还原入口的话数据只能进库改——这是「删除」语义
/// 只剩一半的根本原因。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:delete"])),
    path = "/api/erp/vehicles/{id}/restore",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "restore_vehicle OK")
    ),
    tag = "ERP/vehicles"
)]
pub async fn restore_vehicle(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Vehicle> {
    if !can_manage_vehicle_recycle_bin(&claims) {
        return ApiResponse::error(403, "无权还原车辆：需要 erp:delete 权限");
    }

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let result = sqlx::query_as::<_, Vehicle>(RESTORE_VEHICLE_SQL)
        .bind(id)
        .fetch_optional(&mut **txn)
        .await;

    // 未命中行（404）与执行失败（500）都在返回非 2xx 前显式回滚：
    // 请求事务按响应码决定提交/回滚，先 take 再返回，语义是「主动中止」而不是「写了又被丢」。
    if !matches!(&result, Ok(Some(_))) {
        if let Some(t) = guard.take() {
            if let Err(e) = t.rollback().await {
                tracing::error!("事务回滚失败: {}", e);
            }
        }
    }

    let (response, status_str, error_msg) = match &result {
        Ok(Some(vehicle)) => (
            ApiResponse::success(normalize_vehicle(vehicle.clone()), "车辆已还原"),
            "success".to_string(),
            None,
        ),
        Ok(None) => (
            ApiResponse::from(TopemsError::ResourceNotFound(
                "车辆不存在或未被删除".to_string(),
            )),
            "error".to_string(),
            Some("车辆不存在或未被删除".to_string()),
        ),
        Err(e) => {
            tracing::error!("还原车辆失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("还原车辆失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if let Ok(Some(_)) = &result {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let response_data = match &result {
        Ok(Some(vehicle)) => serde_json::to_value(vehicle).ok(),
        _ => None,
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "restore".to_string(),
            entity_type: "vehicle".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: None,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

/// 车辆申请列表 SQL（handler 与模块内回归用例共用同一份，避免用例与实现漂移）。
/// `deleted_at IS NULL` 与同模块其他列表口径一致（K3）。
const LIST_VEHICLE_REQUESTS_SQL: &str = only_own_schema_query!(
    "erp",
    r#"
        SELECT id, vehicle_id, vehicle_plate, requester, purpose, start_time, end_time, driver_required, status, approved_by, approved_at, rejected_reason, created_at, updated_at
        FROM erp.vehicle_requests
        WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR vehicle_plate ILIKE $1 OR requester ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#
);

/// 与 [`LIST_VEHICLE_REQUESTS_SQL`] 同口径的计数 SQL（K3：软删行不计入 total）。
const COUNT_VEHICLE_REQUESTS_SQL: &str = only_own_schema_query!(
    "erp",
    r#"
                SELECT COUNT(*) FROM erp.vehicle_requests
                WHERE deleted_at IS NULL
                  AND ($1::text IS NULL OR vehicle_plate ILIKE $1 OR requester ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                "#
);

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/vehicle-requests",
    responses(
        (status = 200, description = "list_vehicle_requests OK")
    ),
    tag = "ERP/vehicle-requests"
)]
pub async fn list_vehicle_requests(
    State(_state): State<ApiState>,
    Query(params): Query<VehicleQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<VehicleApplication>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter: Option<String> =
        match VehicleRequestStatus::parse_filter(params.status.as_deref()) {
            Ok(Some(status)) => Some(status.as_db_str().to_string()),
            Ok(None) => None,
            Err(_) => {
                return ApiResponse::error(
                    400,
                    "status 取值非法，允许 pending/approved/rejected/completed",
                )
            }
        };

    let result = sqlx::query_as::<_, VehicleApplication>(LIST_VEHICLE_REQUESTS_SQL)
        .bind(&search_pattern)
        .bind(&status_filter)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut **txn)
        .await;

    match result {
        Ok(requests) => {
            let count_result = sqlx::query_scalar::<_, i64>(COUNT_VEHICLE_REQUESTS_SQL)
                .bind(&search_pattern)
                .bind(&status_filter)
                .fetch_one(&mut **txn)
                .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                PaginatedResponse::new(
                    requests
                        .into_iter()
                        .map(normalize_vehicle_request)
                        .collect::<Vec<_>>(),
                    total,
                    page,
                    page_size,
                ),
                "获取车辆申请列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取车辆申请列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取车辆申请列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/erp/vehicle-requests",
    request_body = CreateVehicleRequestRequest,
    responses(
        (status = 200, description = "create_vehicle_request OK")
    ),
    tag = "ERP/vehicle-requests"
)]
pub async fn create_vehicle_request(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateVehicleRequestRequest>,
) -> ApiResponse<VehicleApplication> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = validate_required_field("申请人", &req.requester) {
        return ApiResponse::from(TopemsError::ValidationFailed(e.to_string()));
    }
    // 写入必须绑定真实租户（同 vehicles：NULL 行会被策略当共享行放行）。
    let tenant_id = match try_tenant_id_from_claims(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    // 显式列出 Vehicle 全部字段：query_as 按列名映射，投影缺列会直接报
    // `no column found for name: ...` 并把创建用车申请打成 500（K2）。
    let vehicle_result = sqlx::query_as::<_, Vehicle>(
        only_own_schema_query!("erp", "SELECT id, plate_number, brand, model, vehicle_type, status, driver, last_service, mileage, fuel_type, created_at, updated_at FROM erp.vehicles WHERE deleted_at IS NULL AND id = $1 AND status = $2"),
    )
    .bind(req.vehicle_id)
    .bind(VehicleStatus::Available.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    let vehicle = match vehicle_result {
        Ok(Some(v)) => v,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "车辆不可用或不存在".to_string(),
            ))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询车辆失败: {}", e)),
    };

    let overlapping = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "erp",
        r#"
        SELECT COUNT(*) FROM erp.vehicle_requests
        WHERE vehicle_id = $1 AND status = $4
          AND ((start_time < $2 AND end_time > $2) OR (start_time < $3 AND end_time > $3))
        "#
    ))
    .bind(req.vehicle_id)
    .bind(req.end_time)
    .bind(req.start_time)
    .bind(VehicleRequestStatus::Approved.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    if let Ok(count) = overlapping {
        if count > 0 {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "该时间段车辆已被申请".to_string(),
            ));
        }
    }

    let id = Uuid::new_v4();
    let now = Utc::now();

    let result = sqlx::query_as::<_, VehicleApplication>(
        only_own_schema_query!("erp", r#"
        INSERT INTO erp.vehicle_requests (id, vehicle_id, vehicle_plate, requester, purpose, start_time, end_time, driver_required, status, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
        RETURNING id, vehicle_id, vehicle_plate, requester, purpose, start_time, end_time, driver_required, status, approved_by, approved_at, rejected_reason, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(req.vehicle_id)
    .bind(&vehicle.plate_number)
    .bind(&req.requester)
    .bind(&req.purpose)
    .bind(req.start_time)
    .bind(req.end_time)
    .bind(req.driver_required)
    .bind(VehicleRequestStatus::DEFAULT.as_db_str())
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(request) => (
            ApiResponse::success(
                normalize_vehicle_request(request.clone()),
                "车辆申请创建成功",
            ),
            "success".to_string(),
            None,
        ),
        Err(e) => {
            tracing::error!("创建车辆申请失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("车辆申请创建失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(request) = &result {
        serde_json::to_value(request).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "create".to_string(),
            entity_type: "vehicle_request".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: request_data,
            response_details: response_data,
            status,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/vehicle-requests/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "get_vehicle_request OK")
    ),
    tag = "ERP/vehicle-requests"
)]
pub async fn get_vehicle_request(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<VehicleApplication> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let result = sqlx::query_as::<_, VehicleApplication>(
        only_own_schema_query!("erp", r#"
        SELECT id, vehicle_id, vehicle_plate, requester, purpose, start_time, end_time, driver_required, status, approved_by, approved_at, rejected_reason, created_at, updated_at
        FROM erp.vehicle_requests WHERE id = $1
        "#),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(request)) => {
            ApiResponse::success(normalize_vehicle_request(request), "获取车辆申请成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("车辆申请不存在".to_string())),
        Err(e) => {
            tracing::error!("获取车辆申请失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取车辆申请失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/erp/vehicle-requests/{id}",
    request_body = UpdateVehicleRequestRequest,
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "update_vehicle_request OK")
    ),
    tag = "ERP/vehicle-requests"
)]
pub async fn update_vehicle_request(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<UpdateVehicleRequestRequest>,
) -> ApiResponse<VehicleApplication> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let existing = sqlx::query_as::<_, VehicleApplication>(
        only_own_schema_query!("erp", "SELECT id, vehicle_id, vehicle_plate, requester, purpose, start_time, end_time, driver_required, status, approved_by, approved_at, rejected_reason, created_at, updated_at FROM erp.vehicle_requests WHERE id = $1"),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("车辆申请不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询车辆申请失败: {}", e)),
    };

    let request_data = serde_json::to_value(&req).ok();

    let status: Option<String> = match req.status.as_deref() {
        None => Some(existing.status.clone()),
        Some(raw) => match VehicleRequestStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str().to_string()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "status 取值非法，允许 pending/approved/rejected/completed".to_string(),
                ))
            }
        },
    };
    let approved_by = req.approved_by.or(existing.approved_by);
    let approved_at = req.approved_at.or(existing.approved_at);
    let rejected_reason = req.rejected_reason.or(existing.rejected_reason);
    let now = Utc::now();

    let result = sqlx::query_as::<_, VehicleApplication>(
        only_own_schema_query!("erp", r#"
        UPDATE erp.vehicle_requests SET
            status = $2, approved_by = $3, approved_at = $4, rejected_reason = $5, updated_at = $6
        WHERE id = $1
        RETURNING id, vehicle_id, vehicle_plate, requester, purpose, start_time, end_time, driver_required, status, approved_by, approved_at, rejected_reason, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(&status)
    .bind(&approved_by)
    .bind(approved_at)
    .bind(&rejected_reason)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(request) => (
            ApiResponse::success(
                normalize_vehicle_request(request.clone()),
                "车辆申请更新成功",
            ),
            "success".to_string(),
            None,
        ),
        Err(e) => {
            tracing::error!("更新车辆申请失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("车辆申请更新失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let response_data = if let Ok(request) = &result {
        serde_json::to_value(request).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "update".to_string(),
            entity_type: "vehicle_request".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: request_data,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:delete"])),
    path = "/erp/vehicle-requests/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "delete_vehicle_request OK")
    ),
    tag = "ERP/vehicle-requests"
)]
pub async fn delete_vehicle_request(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let result = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.vehicle_requests SET deleted_at = NOW() WHERE id = $1"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => (
            ApiResponse::success("".to_string(), "车辆申请删除成功"),
            "success".to_string(),
            None,
        ),
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("车辆申请不存在".to_string())),
            "error".to_string(),
            Some("车辆申请不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除车辆申请失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("车辆申请删除失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let response_data = if let Ok(r) = &result {
        Some(serde_json::json!({ "rows_affected": r.rows_affected() }))
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "delete".to_string(),
            entity_type: "vehicle_request".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: None,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/vehicles/{id}/requests",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "get_vehicle_requests OK")
    ),
    tag = "ERP/vehicle-requests"
)]
pub async fn get_vehicle_requests(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<VehicleApplication>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let result = sqlx::query_as::<_, VehicleApplication>(
        only_own_schema_query!("erp", r#"
        SELECT id, vehicle_id, vehicle_plate, requester, purpose, start_time, end_time, driver_required, status, approved_by, approved_at, rejected_reason, created_at, updated_at
        FROM erp.vehicle_requests WHERE vehicle_id = $1 ORDER BY start_time ASC
        "#),
    )
    .bind(id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(requests) => ApiResponse::success(
            requests
                .into_iter()
                .map(normalize_vehicle_request)
                .collect::<Vec<_>>(),
            "获取车辆申请列表成功",
        ),
        Err(e) => {
            tracing::error!("获取车辆申请列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取车辆申请列表失败".to_string()))
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    #![cfg(feature = "db-tests")]
    use super::*;
    use chrono::DateTime;

    /// 建表：`purpose` 可空（对齐生产库历史形状），`deleted_at` 用于软删过滤用例。
    async fn setup_vehicle_requests(pool: &sqlx::PgPool) {
        sqlx::query("CREATE SCHEMA IF NOT EXISTS erp")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            r#"CREATE TABLE IF NOT EXISTS erp.vehicle_requests (
                id UUID PRIMARY KEY,
                vehicle_id UUID,
                vehicle_plate VARCHAR(64),
                requester VARCHAR(128) NOT NULL,
                purpose TEXT,
                start_time TIMESTAMPTZ NOT NULL,
                end_time TIMESTAMPTZ NOT NULL,
                driver_required BOOLEAN NOT NULL DEFAULT false,
                status VARCHAR(32),
                approved_by VARCHAR(128),
                approved_at TIMESTAMPTZ,
                rejected_reason TEXT,
                created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                deleted_at TIMESTAMPTZ
            )"#,
        )
        .execute(pool)
        .await
        .unwrap();
    }

    async fn insert_vehicle_request(
        pool: &sqlx::PgPool,
        purpose: Option<&str>,
        deleted: bool,
    ) -> Uuid {
        let id = Uuid::new_v4();
        let deleted_at = if deleted { Some(Utc::now()) } else { None };
        sqlx::query(
            r#"INSERT INTO erp.vehicle_requests
               (id, vehicle_id, vehicle_plate, requester, purpose, start_time, end_time,
                driver_required, status, created_at, updated_at, deleted_at)
               VALUES ($1, $2, '京A00001', '申请人', $3, NOW(), NOW(), false, 'pending', NOW(), NOW(), $4)"#,
        )
        .bind(id)
        .bind(Uuid::new_v4())
        .bind(purpose)
        .bind(deleted_at)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    /// 按 handler 相同 SQL（同一常量）取列表与计数；查询失败即等价于 handler 的 500 分支。
    async fn fetch_vehicle_requests(
        pool: &sqlx::PgPool,
        status: Option<&str>,
    ) -> (Vec<VehicleApplication>, i64) {
        let mut conn = pool.acquire().await.unwrap();
        sqlx::query("SET search_path TO erp, public")
            .execute(&mut *conn)
            .await
            .unwrap();
        let search_pattern: Option<String> = None;
        let status_filter: Option<String> = status.map(str::to_string);
        let rows = sqlx::query_as::<_, VehicleApplication>(LIST_VEHICLE_REQUESTS_SQL)
            .bind(&search_pattern)
            .bind(&status_filter)
            .bind(20_i64)
            .bind(0_i64)
            .fetch_all(pool)
            .await
            .expect("列表查询应成功（handler 侧转换为 200）");
        let total: i64 = sqlx::query_scalar(COUNT_VEHICLE_REQUESTS_SQL)
            .bind(&search_pattern)
            .bind(&status_filter)
            .fetch_one(pool)
            .await
            .unwrap();
        (rows, total)
    }

    #[test]
    fn test_vehicle_query_params_deserialize() {
        let query = "page=1&page_size=20&search=car&status=active&vehicle_type=sedan";
        let params: VehicleQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.page, Some(1));
        assert_eq!(params.page_size, Some(20));
        assert_eq!(params.search.as_deref(), Some("car"));
        assert_eq!(params.status.as_deref(), Some("active"));
        assert_eq!(params.vehicle_type.as_deref(), Some("sedan"));
    }

    #[test]
    fn test_vehicle_query_params_default() {
        let query = "";
        let params: VehicleQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
        assert!(params.search.is_none());
        assert!(params.status.is_none());
        assert!(params.vehicle_type.is_none());
    }

    topems_test_support::sqlx_dsn_guard!();
    /// K3：软删行不得出现在列表与总数里。
    #[sqlx::test(migrations = false)]
    async fn list_vehicle_requests_excludes_soft_deleted(pool: sqlx::PgPool) {
        setup_vehicle_requests(&pool).await;
        let alive = insert_vehicle_request(&pool, Some("接送客户"), false).await;
        insert_vehicle_request(&pool, Some("已删除申请"), true).await;

        let (rows, total) = fetch_vehicle_requests(&pool, None).await;
        assert_eq!(total, 1, "软删行不应计入 total");
        assert_eq!(rows.len(), 1, "软删行不应出现在列表");
        assert_eq!(rows[0].id, alive);
    }

    /// K4：`purpose IS NULL` 的行不应让列表解码失败（handler 返回 500）。
    #[sqlx::test(migrations = false)]
    async fn list_vehicle_requests_allows_null_purpose(pool: sqlx::PgPool) {
        setup_vehicle_requests(&pool).await;
        insert_vehicle_request(&pool, None, false).await;

        let (rows, total) = fetch_vehicle_requests(&pool, None).await;
        assert_eq!(total, 1);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].purpose, None);
    }

    /// 建表：车辆列表用例只需列表 SQL 用到的列，`deleted_at` 用于软删过滤断言。
    async fn setup_vehicles(pool: &sqlx::PgPool) {
        sqlx::query("CREATE SCHEMA IF NOT EXISTS erp")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            r#"CREATE TABLE IF NOT EXISTS erp.vehicles (
                id UUID PRIMARY KEY,
                plate_number VARCHAR(64) NOT NULL,
                brand VARCHAR(64),
                model VARCHAR(64),
                vehicle_type VARCHAR(32),
                status VARCHAR(32) NOT NULL,
                driver VARCHAR(64),
                last_service TIMESTAMPTZ,
                mileage INTEGER,
                fuel_type VARCHAR(32),
                created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                deleted_at TIMESTAMPTZ
            )"#,
        )
        .execute(pool)
        .await
        .unwrap();
    }

    async fn insert_vehicle(pool: &sqlx::PgPool, plate: &str, deleted: bool) -> Uuid {
        let id = Uuid::new_v4();
        let deleted_at = if deleted { Some(Utc::now()) } else { None };
        sqlx::query(
            r#"INSERT INTO erp.vehicles
               (id, plate_number, status, created_at, updated_at, deleted_at)
               VALUES ($1, $2, 'available', NOW(), NOW(), $3)"#,
        )
        .bind(id)
        .bind(plate)
        .bind(deleted_at)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    /// 与 handler 同一份 SQL 常量取列表与计数，口径不一致会在这里断掉。
    /// `scope` 对应回收站口径（active / all / deleted）。
    async fn fetch_vehicles(pool: &sqlx::PgPool, scope: &str) -> (Vec<VehicleListItem>, i64) {
        // 表名已全限定（`erp.*`），直接用 `&PgPool`，避免裸 `pool.acquire()`（连接治理门禁会判未登记）。
        let rows = sqlx::query_as::<_, VehicleListItem>(LIST_VEHICLES_SQL)
            .bind(None::<String>)
            .bind(None::<String>)
            .bind(None::<String>)
            .bind(scope)
            .bind(20_i64)
            .bind(0_i64)
            .fetch_all(pool)
            .await
            .expect("车辆列表查询应成功");
        let total: i64 = sqlx::query_scalar(COUNT_VEHICLES_SQL)
            .bind(None::<String>)
            .bind(None::<String>)
            .bind(None::<String>)
            .bind(scope)
            .fetch_one(pool)
            .await
            .expect("车辆计数应成功");
        (rows, total)
    }

    /// 列表 SELECT 与 COUNT 必须同口径：软删车既不出现在列表，也不计入 total。
    #[sqlx::test(migrations = false)]
    async fn list_vehicles_excludes_soft_deleted(pool: sqlx::PgPool) {
        setup_vehicles(&pool).await;
        let alive = insert_vehicle(&pool, "京A00001", false).await;
        insert_vehicle(&pool, "京A00002", true).await;

        let (rows, total) = fetch_vehicles(&pool, "active").await;
        assert_eq!(total, 1, "软删车不应计入 total");
        assert_eq!(rows.len(), 1, "软删车不应出现在列表");
        assert_eq!(rows[0].id, alive);
    }

    /// 回收站口径：`deleted` 只返回软删行，`all` 两者都返回；三者 change 后 total 与行数一致。
    #[sqlx::test(migrations = false)]
    async fn list_vehicles_recycle_bin_scope(pool: sqlx::PgPool) {
        setup_vehicles(&pool).await;
        insert_vehicle(&pool, "京A00001", false).await;
        let deleted = insert_vehicle(&pool, "京A00002", true).await;

        let (rows, total) = fetch_vehicles(&pool, "deleted").await;
        assert_eq!(total, 1, "回收站只应有 1 条软删车");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, deleted);
        assert!(rows[0].deleted_at.is_some(), "回收站行必须带 deleted_at");

        let (rows, total) = fetch_vehicles(&pool, "all").await;
        assert_eq!(total, 2, "含已删除应统计两条");
        assert_eq!(rows.len(), 2);
    }

    /// 与 handler 同一份 SQL 执行还原；返回 `None` 等价 handler 的 404 分支。
    async fn restore_vehicle_row(pool: &sqlx::PgPool, id: Uuid) -> Option<Vehicle> {
        sqlx::query_as::<_, Vehicle>(RESTORE_VEHICLE_SQL)
            .bind(id)
            .fetch_optional(pool)
            .await
            .expect("还原 SQL 应可执行")
    }

    async fn vehicle_deleted_at(pool: &sqlx::PgPool, id: Uuid) -> Option<DateTime<Utc>> {
        sqlx::query_scalar::<_, Option<DateTime<Utc>>>(
            "SELECT deleted_at FROM erp.vehicles WHERE id = $1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    /// 还原命中软删行：`deleted_at` 清空，行重新回到在用口径。
    #[sqlx::test(migrations = false)]
    async fn restore_vehicle_revives_soft_deleted(pool: sqlx::PgPool) {
        setup_vehicles(&pool).await;
        let deleted = insert_vehicle(&pool, "京A00002", true).await;

        let restored = restore_vehicle_row(&pool, deleted)
            .await
            .expect("软删车应可还原");
        assert_eq!(restored.id, deleted);
        assert_eq!(
            vehicle_deleted_at(&pool, deleted).await,
            None,
            "还原后 deleted_at 必须为 NULL"
        );

        let (rows, total) = fetch_vehicles(&pool, "active").await;
        assert_eq!(total, 1, "还原后应回到在用列表");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, deleted);

        let (rows, _) = fetch_vehicles(&pool, "deleted").await;
        assert!(rows.is_empty(), "还原后不应再出现在回收站");
    }

    /// 重复还原（与对在用行直接还原）都落到 0 行命中，handler 侧即 404，不会二次改数据。
    #[sqlx::test(migrations = false)]
    async fn restore_vehicle_twice_misses_second_time(pool: sqlx::PgPool) {
        setup_vehicles(&pool).await;
        let deleted = insert_vehicle(&pool, "京A00002", true).await;
        let alive = insert_vehicle(&pool, "京A00001", false).await;

        assert!(restore_vehicle_row(&pool, deleted).await.is_some());
        assert!(
            restore_vehicle_row(&pool, deleted).await.is_none(),
            "重复还原必须 0 行命中（404）"
        );
        assert!(
            restore_vehicle_row(&pool, alive).await.is_none(),
            "对未删除车辆还原必须 0 行命中（404）"
        );

        let (_, total) = fetch_vehicles(&pool, "active").await;
        assert_eq!(total, 2, "两次 404 不得改动数据");
    }

    fn test_claims(permissions: &[&str], is_superuser: bool) -> Claims {
        Claims {
            sub: Uuid::new_v4().to_string(),
            username: "tester".to_string(),
            role: "tester".to_string(),
            roles: vec!["tester".to_string()],
            permissions: permissions.iter().map(|p| p.to_string()).collect(),
            is_superuser,
            exp: 0,
            iat: 0,
            email: None,
            department: None,
            tenant_id: None,
            department_id: None,
            position_id: None,
            position_code: None,
            must_change_password: false,
        }
    }

    /// 回收站视野与还原共用判据：超管或 `erp:delete`，其他权限码一律不放行。
    #[test]
    fn recycle_bin_permission_matches_delete_semantics() {
        assert!(can_manage_vehicle_recycle_bin(&test_claims(&[], true)));
        assert!(can_manage_vehicle_recycle_bin(&test_claims(
            &["erp:delete"],
            false
        )));
        assert!(!can_manage_vehicle_recycle_bin(&test_claims(&[], false)));
        assert!(!can_manage_vehicle_recycle_bin(&test_claims(
            &["erp:read"],
            false
        )));
        assert!(!can_manage_vehicle_recycle_bin(&test_claims(
            &["erp:update"],
            false
        )));
    }
}
