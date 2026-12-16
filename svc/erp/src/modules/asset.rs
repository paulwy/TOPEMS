use super::ApiState;
use crate::models::{
    Asset, AssetTransfer, CreateAssetRequest, CreateAssetTransferRequest, UpdateAssetRequest,
};
use crate::modules::audit::{log_audit_event, AuditEventParams};
use crate::modules::content_status::{AssetCategory, AssetStatus};
use crate::shared::permission::{check_permission, ModulePermission};
use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::*,
    Json, Router,
};
use chrono::Utc;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::resolve_create_tenant;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::PaginatedResponse;
use topems_shared_core::{response::ApiResponse, TopemsError};
use uuid::Uuid;
pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/assets", get(list_assets).post(create_asset))
        .route(
            "/assets/transfers",
            get(list_asset_transfers).post(create_asset_transfer),
        )
        .route(
            "/assets/{id}",
            get(get_asset).put(update_asset).delete(delete_asset),
        )
}
#[derive(Debug, serde::Deserialize)]
pub struct AssetListQuery {
    pub page: Option<i64>,
    #[serde(alias = "pagesize")]
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub category: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/assets",
    tag = "Assets",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页数量"),
        ("search" = Option<String>, Query, description = "搜索关键词"),
        ("status" = Option<String>, Query, description = "状态过滤"),
        ("category" = Option<String>, Query, description = "类别过滤（码值）"),
    ),
    responses(
        (status = 200, description = "资产列表", body = ApiResponse<PaginatedResponse<Asset>>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_assets(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AssetListQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<Asset>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::AssetRead).await {
        return e.0;
    }
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter = match params.status.as_deref() {
        Some(raw) if raw != "all" => match AssetStatus::from_db_str(raw) {
            Some(v) => Some(v.as_db_str().to_string()),
            None => return ApiResponse::bad_request("无效的资产状态"),
        },
        _ => None,
    };
    let category_filter = match params.category.as_deref() {
        Some(raw) if raw != "all" => match AssetCategory::from_db_str(raw) {
            Some(v) => Some(v.as_db_str().to_string()),
            None => return ApiResponse::bad_request("无效的资产类别"),
        },
        _ => None,
    };
    let result = sqlx::query_as::<_, Asset>(
        only_own_schema_query!("erp", "
        SELECT id, asset_number, name, category, brand, model, purchase_date, purchase_amount, location, responsible_id, CASE WHEN status = 'active' THEN 'in_use' ELSE status END AS status, created_at, updated_at,
               serial_number, manufacturer, rated_power, rated_voltage, rated_current, specifications, image_url, department
        FROM erp.assets
        WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR name ILIKE $1 OR asset_number ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($5::text IS NULL OR category = $5)
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "),
    )
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(&category_filter)
    .fetch_all(&mut **txn)
    .await;
    match result {
        Ok(assets) => {
            let count_result = sqlx::query_scalar::<_, i64>(
                only_own_schema_query!("erp", "
                SELECT COUNT(*) FROM erp.assets
                WHERE deleted_at IS NULL AND ($1::text IS NULL OR name ILIKE $1 OR asset_number ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND ($3::text IS NULL OR category = $3)
                "),
            )
            .bind(&search_pattern)
            .bind(&status_filter)
            .bind(&category_filter)
            .fetch_one(&mut **txn)
            .await;
            let total = count_result.unwrap_or(0);
            ApiResponse::success(
                PaginatedResponse::new(assets, total, page, page_size),
                "获取资产列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取资产列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取资产列表失败".to_string()))
        }
    }
}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/assets",
    tag = "Assets",
    request_body = CreateAssetRequest,
    responses(
        (status = 200, description = "资产创建成功", body = ApiResponse<Asset>),
        (status = 400, description = "请求参数错误"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn create_asset(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateAssetRequest>,
) -> ApiResponse<Asset> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::AssetWrite).await {
        return e.0;
    }
    if req.name.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "资产名称不能为空".to_string(),
        ));
    }
    if req.asset_number.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "资产编号不能为空".to_string(),
        ));
    }
    let category = match req.category.as_deref() {
        Some(raw) if !raw.trim().is_empty() => match AssetCategory::from_db_str(raw) {
            Some(v) => Some(v.as_db_str().to_string()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(format!(
                    "invalid asset category \"{}\", allowed: {}",
                    raw,
                    AssetCategory::DB_VALUES.join("/")
                )))
            }
        },
        _ => None,
    };
    // 超管落公共行（NULL）；普通用户绑定 claims.tenant_id，缺失/非法直接 400，禁止落全零
    let tenant_id = match resolve_create_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let id = Uuid::new_v4();
    let now = Utc::now();
    let result = sqlx::query_as::<_, Asset>(
        only_own_schema_query!("erp", "
        INSERT INTO erp.assets (id, asset_number, name, category, brand, model, purchase_date, purchase_amount, location, responsible_id, status, created_at, updated_at,
                                 serial_number, manufacturer, rated_power, rated_voltage, rated_current, specifications, image_url, department, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $22, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21)
        RETURNING id, asset_number, name, category, brand, model, purchase_date, purchase_amount, location, responsible_id, CASE WHEN status = 'active' THEN 'in_use' ELSE status END AS status, created_at, updated_at,
                  serial_number, manufacturer, rated_power, rated_voltage, rated_current, specifications, image_url, department
        "),
    )
    .bind(id)
    .bind(&req.asset_number)
    .bind(&req.name)
    .bind(&category)
    .bind(&req.brand)
    .bind(&req.model)
    .bind(req.purchase_date)
    .bind(req.purchase_amount)
    .bind(&req.location)
    .bind(req.responsible_id)
    .bind(now)
    .bind(now)
    .bind(&req.serial_number)
    .bind(&req.manufacturer)
    .bind(req.rated_power)
    .bind(req.rated_voltage)
    .bind(req.rated_current)
    .bind(&req.specifications)
    .bind(&req.image_url)
    .bind(&req.department)
    .bind(tenant_id)
    .bind(AssetStatus::DEFAULT.as_db_str())
    .fetch_one(&mut **txn)
    .await;
    let (response, status, error_msg) = match &result {
        Ok(asset) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success(asset.clone(), "资产创建成功"),
                "success".to_string(),
                None,
            )
        }
        Err(e) => {
            tracing::error!("创建资产失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("资产创建失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(asset) = &result {
        serde_json::to_value(asset).ok()
    } else {
        None
    };
    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "create".to_string(),
            entity_type: "asset".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: Some(claims.sub.clone()),
            user_name: Some(claims.username.clone()),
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
    path = "/assets/{id}",
    tag = "Assets",
    params(
        ("id" = Uuid, Path, description = "资产ID"),
    ),
    responses(
        (status = 200, description = "资产详情", body = ApiResponse<Asset>),
        (status = 404, description = "资产不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_asset(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Asset> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::AssetRead).await {
        return e.0;
    }
    let result = sqlx::query_as::<_, Asset>(
        only_own_schema_query!("erp", "
        SELECT id, asset_number, name, category, brand, model, purchase_date, purchase_amount, location, responsible_id, CASE WHEN status = 'active' THEN 'in_use' ELSE status END AS status, created_at, updated_at,
               serial_number, manufacturer, rated_power, rated_voltage, rated_current, specifications, image_url, department
        FROM erp.assets WHERE id = $1
        "),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;
    match result {
        Ok(Some(asset)) => ApiResponse::success(asset, "获取资产成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("资产不存在".to_string())),
        Err(e) => {
            tracing::error!("获取资产失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取资产失败".to_string()))
        }
    }
}
#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/assets/{id}",
    tag = "Assets",
    params(
        ("id" = Uuid, Path, description = "资产ID"),
    ),
    request_body = UpdateAssetRequest,
    responses(
        (status = 200, description = "资产更新成功", body = ApiResponse<Asset>),
        (status = 404, description = "资产不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn update_asset(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateAssetRequest>,
) -> ApiResponse<Asset> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::AssetWrite).await {
        return e.0;
    }
    let existing = sqlx::query_as::<_, Asset>(
        only_own_schema_query!("erp", "SELECT id, asset_number, name, category, brand, model, purchase_date, purchase_amount, location, responsible_id, CASE WHEN status = 'active' THEN 'in_use' ELSE status END AS status, created_at, updated_at,
                  serial_number, manufacturer, rated_power, rated_voltage, rated_current, specifications, image_url, department
           FROM erp.assets WHERE id = $1"),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;
    let existing = match existing {
        Ok(Some(a)) => a,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("资产不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询资产失败: {}", e)),
    };
    let request_data = serde_json::to_value(&req).ok();
    let name = req.name.unwrap_or(existing.name);
    let category = match req.category.as_deref() {
        None => existing.category.clone(),
        Some(raw) => match AssetCategory::from_db_str(raw) {
            Some(v) => Some(v.as_db_str().to_string()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(format!(
                    "invalid asset category \"{}\", allowed: {}",
                    raw,
                    AssetCategory::DB_VALUES.join("/")
                )))
            }
        },
    };
    let brand = req.brand.or(existing.brand);
    let model = req.model.or(existing.model);
    let purchase_date = req.purchase_date.or(existing.purchase_date);
    let purchase_amount = req.purchase_amount.or(existing.purchase_amount);
    let location = req.location.or(existing.location);
    let responsible_id = req.responsible_id.or(existing.responsible_id);
    let status = match req.status.as_deref() {
        None => existing.status.clone(),
        Some(raw) => match AssetStatus::from_db_str(raw) {
            Some(v) => v.as_db_str().to_string(),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(format!(
                    "invalid asset status \"{}\", allowed: {}",
                    raw,
                    AssetStatus::DB_VALUES.join("/")
                )))
            }
        },
    };
    let serial_number = req.serial_number.or(existing.serial_number);
    let manufacturer = req.manufacturer.or(existing.manufacturer);
    let rated_power = req.rated_power.or(existing.rated_power);
    let rated_voltage = req.rated_voltage.or(existing.rated_voltage);
    let rated_current = req.rated_current.or(existing.rated_current);
    let specifications = req.specifications.or(existing.specifications);
    let image_url = req.image_url.or(existing.image_url);
    let department = req.department.or(existing.department);
    let now = Utc::now();
    let result = sqlx::query_as::<_, Asset>(
        only_own_schema_query!("erp", "
        UPDATE erp.assets SET
            name = $2, category = $3, brand = $4, model = $5, purchase_date = $6, purchase_amount = $7, location = $8, responsible_id = $9, status = $10, updated_at = $11,
            serial_number = $12, manufacturer = $13, rated_power = $14, rated_voltage = $15, rated_current = $16, specifications = $17, image_url = $18, department = $19
        WHERE id = $1 AND (tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
        RETURNING id, asset_number, name, category, brand, model, purchase_date, purchase_amount, location, responsible_id, CASE WHEN status = 'active' THEN 'in_use' ELSE status END AS status, created_at, updated_at,
                  serial_number, manufacturer, rated_power, rated_voltage, rated_current, specifications, image_url, department
        "),
    )
    .bind(id)
    .bind(&name)
    .bind(&category)
    .bind(&brand)
    .bind(&model)
    .bind(purchase_date)
    .bind(purchase_amount)
    .bind(&location)
    .bind(responsible_id)
    .bind(&status)
    .bind(now)
    .bind(&serial_number)
    .bind(&manufacturer)
    .bind(rated_power)
    .bind(rated_voltage)
    .bind(rated_current)
    .bind(&specifications)
    .bind(&image_url)
    .bind(&department)
    .fetch_one(&mut **txn)
    .await;
    let (response, status_str, error_msg) = match &result {
        Ok(asset) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success(asset.clone(), "资产更新成功"),
                "success".to_string(),
                None,
            )
        }
        Err(e) => {
            tracing::error!("更新资产失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("资产更新失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    let response_data = if let Ok(asset) = &result {
        serde_json::to_value(asset).ok()
    } else {
        None
    };
    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "update".to_string(),
            entity_type: "asset".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: Some(claims.sub.clone()),
            user_name: Some(claims.username.clone()),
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
    path = "/assets/{id}",
    tag = "Assets",
    params(
        ("id" = Uuid, Path, description = "资产ID"),
    ),
    responses(
        (status = 200, description = "资产删除成功", body = ApiResponse<String>),
        (status = 404, description = "资产不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn delete_asset(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::AssetWrite).await {
        return e.0;
    }
    let result = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.assets SET deleted_at = NOW() WHERE id = $1"
    ))
    .bind(id)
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
                ApiResponse::success("".to_string(), "资产删除成功"),
                "success".to_string(),
                None,
            )
        }
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("资产不存在".to_string())),
            "error".to_string(),
            Some("资产不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除资产失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("资产删除失败".to_string())),
                "error".to_string(),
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
        &state.system_pool,
        AuditEventParams {
            action: "delete".to_string(),
            entity_type: "asset".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: Some(claims.sub.clone()),
            user_name: Some(claims.username.clone()),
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

fn blank_to_none(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/assets/transfers",
    tag = "Assets",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页数量"),
        ("asset_id" = Option<Uuid>, Query, description = "按资产过滤"),
    ),
    responses(
        (status = 200, description = "调拨记录列表", body = ApiResponse<PaginatedResponse<AssetTransfer>>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_asset_transfers(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<AssetTransferListQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<AssetTransfer>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::AssetRead).await {
        return e.0;
    }
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let result = sqlx::query_as::<_, AssetTransfer>(only_own_schema_query!(
        "erp",
        "SELECT id, tenant_id, company_id, asset_id, asset_number, asset_name,
                from_department_id, from_department_name, from_location,
                to_department_id, to_department_name, to_location,
                responsible_id, responsible_name, transfer_date, reason, description,
                applicant_id, applicant_name, created_at, updated_at, deleted_at
         FROM erp.asset_transfers
         WHERE deleted_at IS NULL
           AND ($1::uuid IS NULL OR asset_id = $1)
         ORDER BY transfer_date DESC, created_at DESC
         LIMIT $2 OFFSET $3"
    ))
    .bind(params.asset_id)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let total = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "erp",
                "SELECT COUNT(*) FROM erp.asset_transfers
                 WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR asset_id = $1)"
            ))
            .bind(params.asset_id)
            .fetch_one(&mut **txn)
            .await
            .unwrap_or(0);
            ApiResponse::success(
                PaginatedResponse::new(items, total, page, page_size),
                "获取资产调拨记录成功",
            )
        }
        Err(e) => {
            tracing::error!("获取资产调拨记录失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取资产调拨记录失败".to_string()))
        }
    }
}

#[derive(Debug, serde::Deserialize)]
pub struct AssetTransferListQuery {
    pub page: Option<i64>,
    #[serde(alias = "pagesize")]
    pub page_size: Option<i64>,
    pub asset_id: Option<Uuid>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:write"])),
    path = "/assets/transfers",
    tag = "Assets",
    request_body = CreateAssetTransferRequest,
    responses(
        (status = 200, description = "调拨成功", body = ApiResponse<AssetTransfer>),
        (status = 400, description = "请求参数错误"),
        (status = 404, description = "资产不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn create_asset_transfer(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateAssetTransferRequest>,
) -> ApiResponse<AssetTransfer> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::AssetWrite).await {
        return e.0;
    }

    // 在任何字段被 move 之前固化请求快照，供审计日志使用。
    let request_data = serde_json::to_value(&req).ok();

    let reason = req.reason.trim();
    if reason.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "调拨原因不能为空".to_string(),
        ));
    }
    let to_department_name = blank_to_none(req.to_department);
    let to_department_id = req.to_department_id;
    if to_department_name.is_none() && to_department_id.is_none() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "调入部门不能为空".to_string(),
        ));
    }

    // 锁定资产并读取当前归属；from_* 未显式传入时用当前值回填。
    let current = sqlx::query_as::<
        _,
        (
            Uuid,
            String,
            String,
            Option<String>,
            Option<Uuid>,
            Option<String>,
            Option<Uuid>,
        ),
    >(only_own_schema_query!(
        "erp",
        "SELECT id, asset_number, name, department, department_id, location, responsible_id
         FROM erp.assets
         WHERE id = $1 AND deleted_at IS NULL
         FOR UPDATE"
    ))
    .bind(req.asset_id)
    .fetch_optional(&mut **txn)
    .await;

    let (
        asset_number,
        asset_name,
        cur_department,
        cur_department_id,
        cur_location,
        cur_responsible_id,
    ) = match current {
        Ok(Some(row)) => (Some(row.1), Some(row.2), row.3, row.4, row.5, row.6),
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "资产不存在或已删除".to_string(),
            ))
        }
        Err(e) => {
            tracing::error!("查询待调拨资产失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询待调拨资产失败".to_string()));
        }
    };

    let from_department_name =
        blank_to_none(req.from_department).or_else(|| cur_department.clone());
    let from_department_id = req.from_department_id.or(cur_department_id);
    let from_location = blank_to_none(req.from_location).or_else(|| cur_location.clone());

    // 调入位置/责任人未填时保留原值，避免空串把现有归属清空。
    let to_location = blank_to_none(req.to_location).or_else(|| cur_location.clone());
    let responsible_id = req.responsible_id.or(cur_responsible_id);
    let responsible_name = blank_to_none(req.responsible_person);
    let description = blank_to_none(req.description);

    let tenant_id = match resolve_create_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let applicant_id = Uuid::parse_str(&claims.sub).ok();
    let applicant_name = Some(claims.username.clone());
    let now = Utc::now();
    let transfer_id = Uuid::new_v4();

    let insert_result = sqlx::query_as::<_, AssetTransfer>(only_own_schema_query!(
        "erp",
        "INSERT INTO erp.asset_transfers (
            id, tenant_id, company_id, asset_id, asset_number, asset_name,
            from_department_id, from_department_name, from_location,
            to_department_id, to_department_name, to_location,
            responsible_id, responsible_name, transfer_date, reason, description,
            applicant_id, applicant_name, created_at, updated_at
         ) VALUES (
            $1, $2, NULL, $3, $4, $5,
            $6, $7, $8, $9, $10, $11,
            $12, $13, $14, $15, $16,
            $17, $18, $19, $20
         )
         RETURNING id, tenant_id, company_id, asset_id, asset_number, asset_name,
                   from_department_id, from_department_name, from_location,
                   to_department_id, to_department_name, to_location,
                   responsible_id, responsible_name, transfer_date, reason, description,
                   applicant_id, applicant_name, created_at, updated_at, deleted_at"
    ))
    .bind(transfer_id)
    .bind(tenant_id)
    .bind(req.asset_id)
    .bind(&asset_number)
    .bind(&asset_name)
    .bind(from_department_id)
    .bind(&from_department_name)
    .bind(&from_location)
    .bind(to_department_id)
    .bind(&to_department_name)
    .bind(&to_location)
    .bind(responsible_id)
    .bind(&responsible_name)
    .bind(req.transfer_date)
    .bind(reason)
    .bind(&description)
    .bind(applicant_id)
    .bind(&applicant_name)
    .bind(now)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let transfer = match insert_result {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("创建资产调拨记录失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建资产调拨记录失败".to_string()));
        }
    };

    // 台账写入成功后，同事务更新资产当前归属（部门文本 + 部门 id + 位置 + 责任人）。
    let update_result = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.assets SET
             department = COALESCE($2, department),
             department_id = COALESCE($3, department_id),
             location = COALESCE($4, location),
             responsible_id = COALESCE($5, responsible_id),
             updated_at = $6
         WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(req.asset_id)
    .bind(&to_department_name)
    .bind(to_department_id)
    .bind(&to_location)
    .bind(responsible_id)
    .bind(now)
    .execute(&mut **txn)
    .await;

    if let Err(e) = update_result {
        tracing::error!("调拨后更新资产归属失败: {}", e);
        return ApiResponse::from(TopemsError::Internal("调拨后更新资产归属失败".to_string()));
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    let response_data = serde_json::to_value(&transfer).ok();
    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "transfer".to_string(),
            entity_type: "asset_transfer".to_string(),
            entity_id: Some(transfer_id),
            entity_ids: Some(serde_json::json!([req.asset_id])),
            tenant_id: claims.tenant_id,
            user_id: Some(claims.sub.clone()),
            user_name: Some(claims.username.clone()),
            request_details: request_data,
            response_details: response_data,
            status: "success".to_string(),
            error_message: None,
        },
        &headers,
    )
    .await;

    ApiResponse::success(transfer, "资产调拨成功")
}
