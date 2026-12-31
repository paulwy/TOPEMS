use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Duration, Utc};
use serde::Deserialize;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use crate::models::inventory_alert::{
    normalize_count_frequency, CreateCycleCountConfigRequest, CycleCountConfig,
    UpdateCycleCountConfigRequest,
};
use crate::modules::audit::log_audit_event;
use crate::modules::stock_take_status::StockTakeStatus;
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::scope::{tenant_of, wms_db};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

/// 按盘点频率推算下次盘点时间；取值域与前端 `count_frequency` 一致。
fn next_count_from(now: DateTime<Utc>, count_frequency: Option<&str>) -> DateTime<Utc> {
    match count_frequency
        .map(|f| f.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("daily") => now + Duration::days(1),
        Some("weekly") => now + Duration::days(7),
        Some("quarterly") => now + Duration::days(90),
        Some("yearly") => now + Duration::days(365),
        // monthly 与未知值都按 30 天（create / update 会先拦掉未知值）。
        _ => now + Duration::days(30),
    }
}

/// 盘点单号里的配置短码（uuid 前 6 位）。
fn short_id(id: Uuid) -> String {
    id.simple().to_string().chars().take(6).collect()
}

/// 查同范围（仓库 + 库位 + 物料类别）未结束的循环盘点单，用于生成幂等。
///
/// 范围判重兼容历史数据：修复前生成逻辑把物料类别写进了 `material_code`，
/// 所以 `material_code` 也参与类别比对。
async fn find_open_cycle_take(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
    config: &CycleCountConfig,
) -> Result<Option<String>, sqlx::Error> {
    let open_statuses: Vec<String> = vec![
        StockTakeStatus::Planned.as_db_str().to_string(),
        StockTakeStatus::InProgress.as_db_str().to_string(),
    ];
    sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "wms",
        r#"
        SELECT COALESCE(stock_take_number, id::text) FROM wms.stock_takes
        WHERE tenant_id = $1::uuid
          AND stock_take_type = 'cycle'
          AND deleted_at IS NULL
          AND status = ANY($2)
          AND ($3::uuid IS NULL OR warehouse_id = $3)
          AND ($4::uuid IS NULL OR location_id = $4)
          AND ($5::text IS NULL OR material_category = $5 OR material_code = $5)
        ORDER BY created_at DESC
        LIMIT 1
        "#
    ))
    .bind(tenant)
    .bind(&open_statuses)
    .bind(config.warehouse_id)
    .bind(config.location_id)
    .bind(&config.material_category)
    .fetch_optional(txn)
    .await
}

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
        ORDER BY CASE lower(COALESCE(priority_level, 'normal'))
                     WHEN 'critical' THEN 0
                     WHEN 'high' THEN 1
                     WHEN 'medium' THEN 2
                     WHEN 'normal' THEN 3
                     WHEN 'low' THEN 4
                     ELSE 5
                 END,
                 next_count_date NULLS LAST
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
    path = "/api/wms/cycle-counts",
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

    // 频率按固定取值域校验：原来未知值静默按 30 天算，quarterly / yearly 会被悄悄折成月盘。
    let count_frequency = match normalize_count_frequency(&req.count_frequency) {
        Some(f) => f,
        None => {
            return ApiResponse::bad_request(
                "count_frequency 只支持 daily / weekly / monthly / quarterly / yearly",
            )
        }
    };
    let priority_level = req
        .priority_level
        .clone()
        .unwrap_or_else(|| "normal".to_string());
    let next_count_date = next_count_from(now, Some(count_frequency.as_str()));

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
    .bind(&count_frequency)
    .bind(&priority_level)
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
    path = "/api/wms/cycle-counts/{id}",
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
    path = "/api/wms/cycle-counts/{id}",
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
    Json(req): Json<UpdateCycleCountConfigRequest>,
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

    // 先取旧行做合并：PUT 允许只传要改的字段。原实现要求整份 body（warehouse_id 必填、
    // 且不能改 is_active），前端「启用/停用」与单字段修改都会被 422 拒掉。
    let existing = sqlx::query_as::<_, CycleCountConfig>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id, warehouse_id, location_id, material_category, count_frequency, priority_level,
               last_count_date, next_count_date, is_active, created_at, updated_at
        FROM wms.cycle_count_configs
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;
    let existing = match existing {
        Ok(Some(c)) => c,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "循环盘点配置不存在".to_string(),
            ))
        }
        Err(e) => {
            tracing::error!("查询循环盘点配置失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("循环盘点配置更新失败".to_string()));
        }
    };

    let (count_frequency, frequency_changed) = match req.count_frequency.as_deref() {
        Some(raw) => match normalize_count_frequency(raw) {
            Some(f) => (f, true),
            None => {
                return ApiResponse::bad_request(
                    "count_frequency 只支持 daily / weekly / monthly / quarterly / yearly",
                )
            }
        },
        None => (
            existing
                .count_frequency
                .clone()
                .unwrap_or_else(|| "monthly".to_string()),
            false,
        ),
    };
    // 频率没改就保留原来的下次盘点时间；脏行（NULL）才按频率重算。
    let next_count_date = match (frequency_changed, existing.next_count_date) {
        (false, Some(d)) => d,
        _ => next_count_from(now, Some(count_frequency.as_str())),
    };
    let warehouse_id = match req.warehouse_id.or(existing.warehouse_id) {
        Some(v) => v,
        None => return ApiResponse::conflict("循环盘点配置未绑定仓库，请指定 warehouse_id"),
    };
    let location_id = req.location_id.or(existing.location_id);
    let material_category = req
        .material_category
        .clone()
        .or_else(|| existing.material_category.clone());
    let priority_level = req
        .priority_level
        .clone()
        .or_else(|| existing.priority_level.clone())
        .unwrap_or_else(|| "normal".to_string());
    let is_active = req.is_active.or(existing.is_active).unwrap_or(true);

    // 仓库可能被换掉：组织必须跟着重算，否则 organization_id 指向旧仓库的组织。
    let org_id = {
        let mut scope = match wms_db(&state.db).scope_with(txn).await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::error!("建立 RLS 事务作用域失败: {}", e);
                return ApiResponse::from(TopemsError::Internal(
                    "循环盘点配置更新失败".to_string(),
                ));
            }
        };
        sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
            "wms",
            r#"SELECT org_id FROM wms.warehouses
               WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
        ))
        .bind(warehouse_id)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
    };
    let org_id = match org_id {
        Ok(Some(Some(v))) => v,
        Ok(Some(None)) => return ApiResponse::conflict("仓库组织为空，无法更新循环盘点配置"),
        Ok(None) => return ApiResponse::conflict("仓库不存在，无法更新循环盘点配置"),
        Err(e) => {
            tracing::error!("查询仓库组织失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("循环盘点配置更新失败".to_string()));
        }
    };

    let result = sqlx::query_as::<_, CycleCountConfig>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.cycle_count_configs SET
            warehouse_id = $2, location_id = $3, material_category = $4, count_frequency = $5,
            priority_level = $6, next_count_date = $7, updated_at = $8, is_active = $9, org_id = $10
        WHERE id = $1 AND tenant_id = $11::uuid AND deleted_at IS NULL
        RETURNING id, tenant_id, warehouse_id, location_id, material_category, count_frequency, priority_level,
                  last_count_date, next_count_date, is_active, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(warehouse_id)
    .bind(location_id)
    .bind(&material_category)
    .bind(&count_frequency)
    .bind(&priority_level)
    .bind(next_count_date)
    .bind(now)
    .bind(is_active)
    .bind(org_id)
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
    path = "/api/wms/cycle-counts/{id}",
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
    path = "/api/wms/cycle-counts/{id}/generate",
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

    // 单号带配置短码：原来只精确到分钟，同分钟内多个配置生成会撞号。
    let stock_take_number = format!(
        "CC-{}-{}",
        Utc::now().format("%Y%m%d%H%M%S"),
        short_id(config.id)
    );
    let now = Utc::now();

    // 同一配置同时只允许一张未结束的循环盘点单：连点两次「生成」会造出两张
    // 各自都能调账的盘点单。并发请求用事务级咨询锁串行化。
    let lock_key = format!("wms:cycle_count:{}", config.id);
    if let Err(e) = sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(&lock_key)
        .execute(&mut **txn)
        .await
    {
        tracing::error!("循环盘点生成加锁失败: {}", e);
        return ApiResponse::from(TopemsError::Internal("循环盘点生成失败".to_string()));
    }
    match find_open_cycle_take(&mut **txn, tenant, &config).await {
        Ok(Some(number)) => {
            let msg = format!("该配置已有未完成的循环盘点单（{number}），请先完成或取消后再生成");
            return ApiResponse::conflict(&msg);
        }
        Ok(None) => {}
        Err(e) => {
            tracing::error!("查询未完成循环盘点单失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("循环盘点生成失败".to_string()));
        }
    }

    let Some(warehouse_id) = config.warehouse_id else {
        return ApiResponse::conflict("循环盘点配置未绑定仓库，无法生成盘点单");
    };

    // 盘点单组织取仓库组织：直接写 tenant_id 会让 organization_id 指向租户而非组织。
    let org_id = {
        let mut scope = match wms_db(&state.db).scope_with(txn).await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::error!("建立 RLS 事务作用域失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("循环盘点生成失败".to_string()));
            }
        };
        sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
            "wms",
            r#"SELECT org_id FROM wms.warehouses
               WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
        ))
        .bind(warehouse_id)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
    };
    let org_id = match org_id {
        Ok(Some(Some(v))) => v,
        Ok(Some(None)) => return ApiResponse::conflict("仓库组织为空，无法生成循环盘点单"),
        Ok(None) => return ApiResponse::conflict("仓库不存在，无法生成循环盘点单"),
        Err(e) => {
            tracing::error!("查询仓库组织失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("循环盘点生成失败".to_string()));
        }
    };

    // 单头只带范围（仓库 / 库位 / 物料类别），不再把物料类别塞进 material_code / material_name：
    // 那样单头字段语义失真，`start` 按 material_code 精确匹配时一条明细都盘不到。
    let stock_take_id = Uuid::new_v4();
    let planned_by = if claims.username.trim().is_empty() {
        "system".to_string()
    } else {
        claims.username.clone()
    };
    let planned_by_id = Uuid::parse_str(&claims.sub).ok();
    let result = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.stock_takes (id, stock_take_number, stock_take_type, warehouse_id, warehouse_name,
                                     location_id, location_code, material_category,
                                     status, planned_date, planned_by, planned_by_id, created_at, updated_at,
                                     tenant_id, organization_id, org_id)
        VALUES ($1, $2, 'cycle', $3, NULL, $4, NULL, $5,
                'planned', CURRENT_DATE, $6, $7, $8, $9, $10, $11, $11)
        RETURNING id
        "#
    ))
    .bind(stock_take_id)
    .bind(&stock_take_number)
    .bind(warehouse_id)
    .bind(config.location_id)
    .bind(&config.material_category)
    .bind(&planned_by)
    .bind(planned_by_id)
    .bind(now)
    .bind(now)
    .bind(tenant)
    .bind(org_id)
    .fetch_one(&mut **txn)
    .await;

    let new_stock_take_id = match result {
        Ok(id) => id,
        Err(e) => return ApiResponse::from(TopemsError::internal("创建盘点单失败", e)),
    };

    // 更新配置的最后盘点日期和下次盘点日期
    let next_count_date = next_count_from(now, config.count_frequency.as_deref());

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
    path = "/api/wms/cycle-counts/generate-all",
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
        WHERE is_active = true AND (next_count_date IS NULL OR next_count_date <= $1)
          AND deleted_at IS NULL
          AND tenant_id = $2::uuid
        ORDER BY CASE lower(COALESCE(priority_level, 'normal'))
                     WHEN 'critical' THEN 0
                     WHEN 'high' THEN 1
                     WHEN 'medium' THEN 2
                     WHEN 'normal' THEN 3
                     WHEN 'low' THEN 4
                     ELSE 5
                 END,
                 next_count_date NULLS LAST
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

    let planned_by = if claims.username.trim().is_empty() {
        "system".to_string()
    } else {
        claims.username.clone()
    };
    let mut generated: Vec<serde_json::Value> = Vec::new();
    let mut skipped: Vec<serde_json::Value> = Vec::new();

    for config in configs {
        let Some(warehouse_id) = config.warehouse_id else {
            skipped.push(serde_json::json!({
                "config_id": config.id,
                "reason": "配置未绑定仓库"
            }));
            continue;
        };

        // 与单条生成同口径：同范围已有未结束的循环盘点单就跳过，不重复造单。
        match find_open_cycle_take(&mut **txn, tenant_id, &config).await {
            Ok(Some(number)) => {
                skipped.push(serde_json::json!({
                    "config_id": config.id,
                    "reason": format!("已有未完成的循环盘点单 {number}")
                }));
                continue;
            }
            Ok(None) => {}
            Err(e) => {
                tracing::error!("批量生成前判重失败: config={} err={}", config.id, e);
                skipped.push(serde_json::json!({
                    "config_id": config.id,
                    "reason": format!("查询未完成盘点单失败: {e}")
                }));
                continue;
            }
        }

        let stock_take_number =
            format!("CC-{}-{}", now.format("%Y%m%d%H%M%S"), short_id(config.id));
        let stock_take_id = Uuid::new_v4();

        let create_result = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
            "wms",
            r#"
            INSERT INTO wms.stock_takes (id, stock_take_number, stock_take_type, warehouse_id,
                                         location_id, material_category, status, planned_date,
                                         planned_by, created_at, updated_at, tenant_id, organization_id)
            VALUES ($1, $2, 'cycle', $3, $4, $5, 'planned', CURRENT_DATE, $6, $7, $8, $9, $9)
            RETURNING id
            "#
        ))
        .bind(stock_take_id)
        .bind(&stock_take_number)
        .bind(warehouse_id)
        .bind(config.location_id)
        .bind(&config.material_category)
        .bind(&planned_by)
        .bind(now)
        .bind(now)
        .bind(tenant_id)
        .fetch_one(&mut **txn)
        .await;

        let created = match create_result {
            Ok(id) => id,
            Err(e) => {
                // 原来 `if create_result.is_ok()` 把失败整条吞掉，批量部分成功无从察觉。
                tracing::error!("批量生成循环盘点单失败: config={} err={}", config.id, e);
                skipped.push(serde_json::json!({
                    "config_id": config.id,
                    "reason": format!("创建盘点单失败: {e}")
                }));
                continue;
            }
        };

        let next_count_date = next_count_from(now, config.count_frequency.as_deref());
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
            Ok(_) => {
                // 配置被并发删除：整批回滚，不留没有配置来源的盘点单。
                return ApiResponse::conflict("周期盘点配置状态已变化，批量生成未生效");
            }
            Err(e) => {
                tracing::error!("更新周期盘点配置失败: {}", e);
                return ApiResponse::from(TopemsError::Internal(
                    "更新周期盘点配置失败".to_string(),
                ));
            }
        }

        generated.push(serde_json::json!({
            "config_id": config.id,
            "stock_take_id": created,
            "stock_take_number": stock_take_number
        }));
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
            "generated_count": generated.len(),
            "results": generated,
            "skipped_count": skipped.len(),
            "skipped": skipped
        }),
        &format!("成功生成 {} 个循环盘点", generated.len()),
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
