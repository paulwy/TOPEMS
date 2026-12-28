use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use chrono::{Duration, Utc};
use serde::Deserialize;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use crate::models::inventory_alert::{CreateCycleCountConfigRequest, CycleCountConfig};
use crate::modules::audit::log_audit_event;
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::scope::{tenant_of, wms_db};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

#[derive(Debug, Deserialize)]
pub struct CycleCountQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub warehouse_id: Option<Uuid>,
    pub is_active: Option<bool>,
}

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route(
            "/cycle-counts",
            get(list_cycle_count_configs).post(create_cycle_count_config),
        )
        .route(
            "/cycle-counts/{id}",
            get(get_cycle_count_config)
                .put(update_cycle_count_config)
                .delete(delete_cycle_count_config),
        )
        .route("/cycle-counts/{id}/generate", post(generate_cycle_count))
        .route(
            "/cycle-counts/generate-all",
            post(generate_all_cycle_counts),
        )
}

/// 获取循环盘点配置列表
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inventory_cycle:read"])),
    path = "/api/wms/cycle-counts",
    responses((status = 200, description = "List cycle count configs")),
    tag = "wms"
)]
pub async fn list_cycle_count_configs(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Query(params): Query<CycleCountQueryParams>,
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    let warehouse_id = params.warehouse_id;
    let is_active = params.is_active;

    let result = sqlx::query_as::<_, CycleCountConfig>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id, warehouse_id, location_id, material_category, count_frequency, priority_level,
               last_count_date, next_count_date, is_active, created_at, updated_at
        FROM wms.cycle_count_configs
        WHERE ($1::uuid IS NULL OR warehouse_id = $1)
          AND ($2::boolean IS NULL OR is_active = $2)
          AND deleted_at IS NULL
          AND tenant_id = $5::uuid
        ORDER BY priority_level, next_count_date
        LIMIT $3 OFFSET $4
        "#
    ))
    .bind(warehouse_id)
    .bind(is_active)
    .bind(page_size)
    .bind(offset)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(configs) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.cycle_count_configs
                WHERE ($1::uuid IS NULL OR warehouse_id = $1)
                  AND ($2::boolean IS NULL OR is_active = $2)
                  AND deleted_at IS NULL
                  AND tenant_id = $3::uuid
                "#
            ))
            .bind(warehouse_id)
            .bind(is_active)
            .bind(tenant)
            .fetch_one(&mut **txn)
            .await;

            let total = match count_result {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("统计循环盘点配置失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "获取循环盘点配置列表失败".to_string(),
                    ));
                }
            };

            ApiResponse::success(
                serde_json::json!({
                    "configs": configs,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取循环盘点配置列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取循环盘点配置列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal(
                "获取循环盘点配置列表失败".to_string(),
            ))
        }
    }
}

/// 创建循环盘点配置
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inventory_cycle:write"])),
    path = "/cycle-counts",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "wms"
)]
pub async fn create_cycle_count_config(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateCycleCountConfigRequest>,
) -> ApiResponse<CycleCountConfig> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let request_data = serde_json::to_value(&req).ok();
    let id = Uuid::new_v4();
    let now = Utc::now();

    // 计算下次盘点日期
    let next_count_date = match req.count_frequency.as_str() {
        "daily" => now + Duration::days(1),
        "weekly" => now + Duration::weeks(1),
        "monthly" => now + Duration::days(30),
        _ => now + Duration::days(30),
    };

    // 租户解析统一走 tenant_of：超管由中间件按 x-tenant-id 写入 claims，这里再兜一次；
    // 直读 claims.tenant_id 会让超管代操作（x-tenant-id）失效。
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let org_id = {
        let mut scope = match wms_db(&state.db).scope_with(txn).await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::error!("建立 RLS 事务作用域失败: {}", e);
                return ApiResponse::from(TopemsError::Internal(
                    "循环盘点配置创建失败".to_string(),
                ));
            }
        };
        sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
            "wms",
            r#"SELECT org_id FROM wms.warehouses
               WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
        ))
        .bind(req.warehouse_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
    };
    let org_id = match org_id {
        Ok(Some(Some(v))) => v,
        Ok(Some(None)) => return ApiResponse::conflict("仓库组织为空，无法继续"),
        Ok(None) => return ApiResponse::conflict("仓库不存在，无法创建循环盘点配置"),
        Err(e) => {
            tracing::error!("查询仓库组织失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("循环盘点配置创建失败".to_string()));
        }
    };

    let result = sqlx::query_as::<_, CycleCountConfig>(
        only_own_schema_query!("wms", r#"
        INSERT INTO wms.cycle_count_configs (id, warehouse_id, location_id, material_category, count_frequency, priority_level, next_count_date, is_active, created_at, updated_at, tenant_id, organization_id, org_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, true, $8, $9, $10, $10, $11)
        RETURNING id, tenant_id, warehouse_id, location_id, material_category, count_frequency, priority_level, last_count_date, next_count_date, is_active, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(&req.material_category)
    .bind(&req.count_frequency)
    .bind(&req.priority_level)
    .bind(next_count_date)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .bind(org_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(config) => (
            ApiResponse::success(config.clone(), "循环盘点配置创建成功"),
            "success",
            None,
        ),
        Err(e) => {
            tracing::error!("创建循环盘点配置失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("循环盘点配置创建失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(config) = &result {
        serde_json::to_value(config).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "create".to_string(),
        "cycle_count_config".to_string(),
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

/// 获取循环盘点配置详情
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inventory_cycle:read"])),
    path = "/cycle-counts/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "wms"
)]
pub async fn get_cycle_count_config(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<CycleCountConfig> {
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let result = sqlx::query_as::<_, CycleCountConfig>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id, warehouse_id, location_id, material_category, count_frequency, priority_level,
               last_count_date, next_count_date, is_active, created_at, updated_at
        FROM wms.cycle_count_configs
        WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(config)) => ApiResponse::success(config, "获取循环盘点配置成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound(
            "循环盘点配置不存在".to_string(),
        )),
        Err(e) => {
            tracing::error!("获取循环盘点配置失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取循环盘点配置失败".to_string()))
        }
    }
}

/// 更新循环盘点配置
#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:inventory_cycle:write"])),
    path = "/cycle-counts/{id}",
    params(
        ("id" = String, Path, description = "盘点配置 ID")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "wms"
)]
pub async fn update_cycle_count_config(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateCycleCountConfigRequest>,
) -> ApiResponse<CycleCountConfig> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let request_data = serde_json::to_value(&req).ok();
    let now = Utc::now();

    // 计算新的下次盘点日期
    let next_count_date = match req.count_frequency.as_str() {
        "daily" => now + Duration::days(1),
        "weekly" => now + Duration::weeks(1),
        "monthly" => now + Duration::days(30),
        _ => now + Duration::days(30),
    };

    let result = sqlx::query_as::<_, CycleCountConfig>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.cycle_count_configs SET
            warehouse_id = $2, location_id = $3, material_category = $4, count_frequency = $5,
            priority_level = $6, next_count_date = $7, updated_at = $8
        WHERE id = $1 AND tenant_id = $9::uuid AND deleted_at IS NULL
        RETURNING id, tenant_id, warehouse_id, location_id, material_category, count_frequency, priority_level,
                  last_count_date, next_count_date, is_active, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(&req.material_category)
    .bind(&req.count_frequency)
    .bind(&req.priority_level)
    .bind(next_count_date)
    .bind(now)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    let result = match result {
        Ok(Some(config)) => Ok(config),
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "循环盘点配置不存在".to_string(),
            ))
        }
        Err(e) => Err(e),
    };

    let (response, status, error_msg) = match &result {
        Ok(config) => (
            ApiResponse::success(config.clone(), "循环盘点配置更新成功"),
            "success",
            None,
        ),
        Err(e) => {
            tracing::error!("更新循环盘点配置失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("循环盘点配置更新失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(config) = &result {
        serde_json::to_value(config).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "cycle_count_config".to_string(),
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

/// 删除循环盘点配置
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["wms:inventory_cycle:write"])),
    path = "/cycle-counts/{id}",
    params(
        ("id" = String, Path, description = "盘点配置 ID")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "wms"
)]
pub async fn delete_cycle_count_config(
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.cycle_count_configs
        SET deleted_at = $2, is_active = false, updated_at = $2
        WHERE id = $1 AND tenant_id = $3::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(Utc::now())
    .bind(tenant)
    .execute(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success("".to_string(), "循环盘点配置删除成功"),
                "success",
                None,
            )
        }
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound(
                "循环盘点配置不存在".to_string(),
            )),
            "error",
            Some("不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除循环盘点配置失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("循环盘点配置删除失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    log_audit_event(
        &state.db,
        "delete".to_string(),
        "cycle_count_config".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        None,
        status.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

/// 根据配置生成循环盘点
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inventory_cycle:write"])),
    path = "/cycle-counts/{id}/generate",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "wms"
)]
pub async fn generate_cycle_count(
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    // 获取配置
    let config = sqlx::query_as::<_, CycleCountConfig>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id, warehouse_id, location_id, material_category, count_frequency, priority_level,
               last_count_date, next_count_date, is_active, created_at, updated_at
        FROM wms.cycle_count_configs
        WHERE id = $1 AND is_active = true AND deleted_at IS NULL AND tenant_id = $2::uuid
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    let config = match config {
        Ok(Some(c)) => c,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "循环盘点配置不存在或已停用".to_string(),
            ))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询配置失败", e)),
    };

    // 生成盘点单号
    let stock_take_number = format!("CC-{}", Utc::now().format("%Y%m%d%H%M"));
    let now = Utc::now();

    // 创建盘点单
    let stock_take_id = Uuid::new_v4();
    // 租户解析统一走 tenant_of：超管由中间件按 x-tenant-id 写入 claims，这里再兜一次；
    // 直读 claims.tenant_id 会让超管代操作（x-tenant-id）失效。
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let result = sqlx::query!(
        r#"
        INSERT INTO wms.stock_takes (id, stock_take_number, stock_take_type, warehouse_id, warehouse_name,
                                     location_id, location_code, material_code, material_name,
                                     status, planned_date, planned_by, planned_by_id, created_at, updated_at, tenant_id, organization_id)
        VALUES ($1, $2, 'cycle', $3, NULL, $4, NULL, $5, $6,
                'planned', CURRENT_DATE, $7, $8, $9, $10, $11, $11)
        RETURNING id
        "#,
        stock_take_id,
        stock_take_number,
        config.warehouse_id,
        config.location_id,
        config.material_category,
        config.material_category,
        "system",
        Uuid::nil(),
        now,
        now,
        tenant_id
    )
    .fetch_one(&mut **txn)
    .await;

    let new_stock_take_id = match result {
        Ok(r) => r.id,
        Err(e) => return ApiResponse::from(TopemsError::internal("创建盘点单失败", e)),
    };

    // 更新配置的最后盘点日期和下次盘点日期
    let next_count_date = match config.count_frequency.as_str() {
        "daily" => now + Duration::days(1),
        "weekly" => now + Duration::weeks(1),
        "monthly" => now + Duration::days(30),
        _ => now + Duration::days(30),
    };

    let cfg_updated = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.cycle_count_configs
        SET last_count_date = $2, next_count_date = $3, updated_at = $4
        WHERE id = $1 AND tenant_id = $5 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(now)
    .bind(next_count_date)
    .bind(now)
    .bind(tenant)
    .execute(&mut **txn)
    .await;
    match cfg_updated {
        Ok(r) if r.rows_affected() == 1 => {}
        Ok(_) => return ApiResponse::conflict("周期盘点配置状态已变化，生成未生效"),
        Err(e) => {
            tracing::error!("更新周期盘点配置失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("更新周期盘点配置失败".to_string()));
        }
    }

    log_audit_event(
        &state.db,
        "generate".to_string(),
        "cycle_count".to_string(),
        Some(id),
        None,
        None,
        Some(new_stock_take_id.to_string()),
        None,
        None,
        "success".to_string(),
        None,
        &headers,
    )
    .await;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(
        serde_json::json!({
            "stock_take_id": new_stock_take_id,
            "stock_take_number": stock_take_number
        }),
        "循环盘点生成成功",
    )
}

/// 生成所有到期的循环盘点
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inventory_cycle:write"])),
    path = "/cycle-counts/generate-all",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "wms"
)]
pub async fn generate_all_cycle_counts(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let now = Utc::now();
    // 租户解析统一走 tenant_of：超管由中间件按 x-tenant-id 写入 claims，这里再兜一次；
    // 直读 claims.tenant_id 会让超管代操作（x-tenant-id）失效。
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    // 查询所有到期的配置
    let configs = sqlx::query_as::<_, CycleCountConfig>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id, warehouse_id, location_id, material_category, count_frequency, priority_level,
               last_count_date, next_count_date, is_active, created_at, updated_at
        FROM wms.cycle_count_configs
        WHERE is_active = true AND next_count_date <= $1 AND deleted_at IS NULL
          AND tenant_id = $2::uuid
        ORDER BY priority_level DESC, next_count_date
        "#
    ))
    .bind(now)
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await;

    let configs = match configs {
        Ok(c) => c,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询配置失败", e)),
    };

    let mut generated_count = 0;
    let mut results: Vec<serde_json::Value> = Vec::new();

    for config in configs {
        let stock_take_number = format!("CC-{}", Utc::now().format("%Y%m%d%H%M%S"));
        let stock_take_id = Uuid::new_v4();

        // 创建盘点单
        let create_result = sqlx::query!(
            r#"
            INSERT INTO wms.stock_takes (id, stock_take_number, stock_take_type, warehouse_id,
                                         location_id, material_category, status, planned_date,
                                         planned_by, created_at, updated_at, tenant_id, organization_id)
            VALUES ($1, $2, 'cycle', $3, $4, $5, 'planned', CURRENT_DATE, $6, $7, $8, $9, $9)
            RETURNING id
            "#,
            stock_take_id,
            stock_take_number,
            config.warehouse_id,
            config.location_id,
            config.material_category,
            "system",
            now,
            now,
            tenant_id
        )
        .fetch_one(&mut **txn)
        .await;

        if create_result.is_ok() {
            // 更新配置的盘点日期
            let next_count_date = match config.count_frequency.as_str() {
                "daily" => now + Duration::days(1),
                "weekly" => now + Duration::weeks(1),
                "monthly" => now + Duration::days(30),
                _ => now + Duration::days(30),
            };

            let cfg_updated = sqlx::query(only_own_schema_query!(
                "wms",
                r#"
                UPDATE wms.cycle_count_configs
                SET last_count_date = $2, next_count_date = $3, updated_at = $4
                WHERE id = $1 AND tenant_id = $5 AND deleted_at IS NULL
                "#
            ))
            .bind(config.id)
            .bind(now)
            .bind(next_count_date)
            .bind(now)
            .bind(tenant_id)
            .execute(&mut **txn)
            .await;
            match cfg_updated {
                Ok(r) if r.rows_affected() == 1 => {}
                Ok(_) => return ApiResponse::conflict("周期盘点配置状态已变化，批量生成未生效"),
                Err(e) => {
                    tracing::error!("更新周期盘点配置失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "更新周期盘点配置失败".to_string(),
                    ));
                }
            }

            generated_count += 1;
            results.push(serde_json::json!({
                "config_id": config.id,
                "stock_take_id": stock_take_id,
                "stock_take_number": stock_take_number
            }));
        }
    }

    log_audit_event(
        &state.db,
        "generate_all".to_string(),
        "cycle_count".to_string(),
        None,
        None,
        None,
        None,
        None,
        None,
        "success".to_string(),
        None,
        &headers,
    )
    .await;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(
        serde_json::json!({
            "generated_count": generated_count,
            "results": results
        }),
        &format!("成功生成 {} 个循环盘点", generated_count),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cycle_count_query_params_deserialize() {
        let query = "is_active=true";
        let params: CycleCountQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.is_active, Some(true));
    }

    #[test]
    fn test_cycle_count_query_params_inactive() {
        let query = "is_active=false";
        let params: CycleCountQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.is_active, Some(false));
    }

    #[test]
    fn test_cycle_count_query_params_default() {
        let query = "";
        let params: CycleCountQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
        assert!(params.warehouse_id.is_none());
        assert!(params.is_active.is_none());
    }

    #[test]
    fn test_cycle_count_query_params_all_fields() {
        let query = "page=1&page_size=20&is_active=true";
        let params: CycleCountQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.page, Some(1));
        assert_eq!(params.page_size, Some(20));
        assert_eq!(params.is_active, Some(true));
        assert!(params.warehouse_id.is_none());
    }
}
