use super::ApiState;
use crate::models::{Asset, CreateAssetRequest, UpdateAssetRequest};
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
    // clamp 而不是 min：page_size=0 会让 LIMIT 0 静默返回空列表，负数直接让 PG 报错
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    // 空白搜索词视同不筛选，避免 " " 拼成 % % 只匹配名字里带空格的记录
    let search_pattern = blank_to_none(params.search.clone()).map(|s| format!("%{}%", s));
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
          AND ($1::text IS NULL OR name ILIKE $1 OR asset_number ILIKE $1 OR category ILIKE $1)
          -- 历史行的 status 可能还是旧值 active，SELECT 里已归一成 in_use 输出，
          -- 过滤时也要同口径，否则按「在用」筛会漏掉这批老数据。
          AND ($2::text IS NULL OR status = $2 OR ($2 = 'in_use' AND status = 'active'))
          AND ($5::text IS NULL OR category = $5)
        ORDER BY created_at DESC, id DESC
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
                WHERE deleted_at IS NULL AND ($1::text IS NULL OR name ILIKE $1 OR asset_number ILIKE $1 OR category ILIKE $1)
                  AND ($2::text IS NULL OR status = $2 OR ($2 = 'in_use' AND status = 'active'))
                  AND ($3::text IS NULL OR category = $3)
                "),
            )
            .bind(&search_pattern)
            .bind(&status_filter)
            .bind(&category_filter)
            .fetch_one(&mut **txn)
            .await;
            let total = match count_result {
                Ok(v) => v,
                Err(e) => {
                    // 计数失败不能当 0 条：那会让台账看起来「一条都没有」
                    tracing::error!("统计资产总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "统计资产总数失败".to_string(),
                    ));
                }
            };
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
    // trim 后判空：此前 " " 能通过 is_empty，落库成空白名称/编号
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "资产名称不能为空".to_string(),
        ));
    }
    let asset_number = req.asset_number.trim().to_string();
    if asset_number.is_empty() {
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
    .bind(&asset_number)
    .bind(&name)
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
        FROM erp.assets WHERE id = $1 AND deleted_at IS NULL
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
           FROM erp.assets WHERE id = $1 AND deleted_at IS NULL"),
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
    // 名称不能被改成空白：create 已挡，update 之前只 unwrap_or，传 "" 会把名字清空
    let name = match req.name.map(|v| v.trim().to_string()) {
        Some(v) if v.is_empty() => return ApiResponse::bad_request("资产名称不能为空"),
        Some(v) => v,
        None => existing.name,
    };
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
        -- 租户隔离交给 RLS（与 delete 一致）。此前这里显式写 tenant_id = app.tenant_id，
        -- 会让超管创建的 tenant_id IS NULL 公共资产永远更新不到，fetch_one 直接变 500。
        WHERE id = $1 AND deleted_at IS NULL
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
    .fetch_optional(&mut **txn)
    .await;
    // fetch_one 会把「WHERE 没命中」变成 RowNotFound→500；改成 optional 后能把
    // 「并发下已被软删」按 404 回，而不是让用户看到「资产更新失败」。
    let result = match result {
        Ok(Some(asset)) => Ok(asset),
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("资产不存在".to_string()));
        }
        Err(e) => Err(e),
    };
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
        "UPDATE erp.assets SET deleted_at = NOW() WHERE id = $1 AND deleted_at IS NULL"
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
