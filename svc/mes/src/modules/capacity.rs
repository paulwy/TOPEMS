//! Capacity handlers (migrated from APS)
//! 产能计划管理：工作中心产能记录、分配、释放、维护

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::modules::capacity_status::CapacityStatus;
use crate::shared::aps_fsm::capacity_can_transition;
use crate::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::{response::ApiResponse, TopemsError};
use utoipa::ToSchema;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/capacities", get(list_capacities).post(create_capacity))
        .route(
            "/capacities/{id}",
            get(get_capacity)
                .put(update_capacity)
                .delete(delete_capacity),
        )
        .route("/capacities/{id}/allocate", post(allocate_capacity))
        .route("/capacities/{id}/submit", post(submit_capacity))
        .route("/capacities/{id}/release", post(release_capacity))
        .route("/capacities/{id}/maintenance", post(maintenance_capacity))
}

// ==================== Data Types ====================

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct Capacity {
    pub id: Uuid,
    pub work_center_id: Uuid,
    pub work_center_name: Option<String>,
    pub capacity_date: Option<NaiveDate>,
    pub available_hours: Option<f64>,
    pub used_hours: Option<f64>,
    /// 列 `numeric(5,2)`、刻度 0–100；按 §2「列类型优先」以 `Decimal` 读、出网 JSON 字符串。
    pub utilization_rate: Option<Decimal>,
    pub status: Option<String>,
    pub tenant_id: Option<Uuid>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ListCapacitiesQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    status: Option<String>,
    work_center_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateCapacityRequest {
    pub work_center_id: Uuid,
    pub work_center_name: Option<String>,
    pub capacity_date: Option<NaiveDate>,
    pub available_hours: Option<f64>,
    pub used_hours: Option<f64>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateCapacityRequest {
    pub work_center_name: Option<String>,
    pub capacity_date: Option<NaiveDate>,
    pub available_hours: Option<f64>,
    pub used_hours: Option<f64>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct AllocateRequest {
    /// 可选：分配/释放工时；缺省时 allocate 按 0、release 按当前已用工时处理（兼容前端 ApprovalRequest body）
    pub hours: Option<f64>,
}

// ==================== Database Init ====================

// ==================== Helpers ====================

fn get_tenant_id(claims: &Claims) -> Uuid {
    claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
        .unwrap_or(Uuid::nil())
}

fn can_transition(from: &str, to: &str) -> bool {
    capacity_can_transition(from, to).is_ok()
}

/// 产能利用率（0–100 百分数，字段名带 `_rate` 的刻度）。
///
/// `mes.capacities.utilization_rate` 是 `numeric(5,2)`：按
/// `money-type-convention.md` §2「列类型优先」必须在 `Decimal` 域算完并**以 `Decimal`
/// 读回**，禁止 `::float8` / `row.get::<f64>` 过渡。入参工时仍是 `f64`（`numeric(10,2)`
/// 的工时列不在契约强制范围内），在这里一次性转 `Decimal` 后相除，按
/// `MidpointAwayFromZero` 舍入到 2 位对齐列精度。
///
/// 舍入口径必须与列一致：`numeric(5,2)` 落库时 PostgreSQL 是「半数远离零」，
/// 而 `Decimal::round_dp()` 是银行家舍入（半数取偶）。62.505 前者落 62.51、
/// 后者落 62.50，差 0.01 会让「接口返回值」与「库里的值」对不上，也违反
/// `money-type-convention.md` 关于取整策略的口径（参见 #2259）。
fn calc_utilization(available: Option<f64>, used: Option<f64>) -> Option<Decimal> {
    match (available, used) {
        (Some(a), Some(u)) if a > 0.0 => {
            let used_dec = Decimal::from_f64_retain(u)?;
            let available_dec = Decimal::from_f64_retain(a)?;
            Some(
                used_dec
                    .checked_div(available_dec)?
                    .checked_mul(Decimal::from(100i32))?
                    .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero),
            )
        }
        _ => None,
    }
}

// ==================== Handlers ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:capacity:read"])),
    path = "/capacities",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Capacity"
)]
pub async fn list_capacities(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<ListCapacitiesQuery>,
) -> ApiResponse<serde_json::Value> {
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    let tenant_id = get_tenant_id(&claims);
    let status_filter = match params.status.as_deref() {
        None => None,
        Some(raw) => match CapacityStatus::from_db_str(raw) {
            Some(v) => Some(v.as_db_str().to_string()),
            None => return ApiResponse::bad_request("无效的产能状态"),
        },
    };

    // 构建缓存 Key（遵循统一命名规范：{service}:{entity}:list:{tenant_id}:page:{page}:page_size:{page_size}:{params}）
    let cache_key = format!(
        "mes:capacity:list:{}:page:{}:page_size:{}:search:{}:status:{}:work_center_id:{}",
        tenant_id,
        page,
        page_size,
        params.search.clone().unwrap_or_else(|| "none".to_string()),
        status_filter.clone().unwrap_or_else(|| "all".to_string()),
        params
            .work_center_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "none".to_string())
    );

    // 检查缓存
    if let Some(cached) = state.dict_cache.get(&cache_key).await {
        tracing::debug!(
            event_type = "cache_hit",
            service = "mes",
            entity = "capacity",
            operation = "list",
            tenant_id = %tenant_id,
            cache_key = %cache_key,
            "产能列表缓存命中"
        );
        return ApiResponse::success(cached, "获取产能列表成功");
    }

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };
    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let wc_filter = params.work_center_id;

    let result = sqlx::query_as::<_, Capacity>(
        r#"
        SELECT id, work_center_id, work_center_name, capacity_date,
               available_hours::float8, used_hours::float8, utilization_rate,
               status, tenant_id, created_at::timestamptz, updated_at::timestamptz
        FROM mes.capacities
        WHERE tenant_id = $1
          AND status IN ('available','allocated','consumed','maintenance','released')
          AND ($2::text IS NULL OR work_center_name ILIKE $2)
          AND ($3::text IS NULL OR status = $3)
          AND ($4::uuid IS NULL OR work_center_id = $4)
        ORDER BY capacity_date DESC, created_at DESC
        LIMIT $5 OFFSET $6
        "#,
    )
    .bind(tenant_id)
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(wc_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    match result {
        Ok(capacities) => {
            let total = sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*) FROM mes.capacities
                WHERE tenant_id = $1
                  AND status IN ('available','allocated','consumed','maintenance','released')
                  AND ($2::text IS NULL OR work_center_name ILIKE $2)
                  AND ($3::text IS NULL OR status = $3)
                  AND ($4::uuid IS NULL OR work_center_id = $4)
                "#,
            )
            .bind(tenant_id)
            .bind(&search_pattern)
            .bind(&status_filter)
            .bind(wc_filter)
            .fetch_one(&mut scope)
            .await;
            let total = match total {
                Ok(t) => t,
                Err(e) => {
                    tracing::error!("[mes] 产能计数失败: {}", e);
                    return ApiResponse::server_error("获取产能列表失败");
                }
            };

            let response_data = serde_json::json!({
                "items": capacities,
                "total": total,
                "page": page,
                "page_size": page_size
            });

            // 写入缓存
            state
                .dict_cache
                .set(cache_key.clone(), response_data.clone())
                .await;
            tracing::debug!(
                event_type = "cache_set",
                service = "mes",
                entity = "capacity",
                operation = "list",
                tenant_id = %tenant_id,
                cache_key = %cache_key,
                "产能列表缓存写入"
            );

            ApiResponse::success(response_data, "获取产能列表成功")
        }
        Err(e) => {
            tracing::error!("获取产能列表失败: {}", e);
            ApiResponse::server_error("获取产能列表失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:capacity:read"])),
    path = "/capacities/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Capacity"
)]
pub async fn get_capacity(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Capacity> {
    let tenant_id = get_tenant_id(&claims);
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let result = sqlx::query_as::<_, Capacity>(
        r#"
        SELECT id, work_center_id, work_center_name, capacity_date,
               available_hours::float8, used_hours::float8, utilization_rate,
               status, tenant_id, created_at::timestamptz, updated_at::timestamptz
        FROM mes.capacities
        WHERE id = $1 AND status IN ('available','allocated','consumed','maintenance','released') AND tenant_id = $2
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(cap)) => ApiResponse::success(cap, "获取产能详情成功"),
        Ok(None) => ApiResponse::not_found("产能记录不存在"),
        Err(e) => {
            tracing::error!("获取产能详情失败: {}", e);
            ApiResponse::server_error("获取产能详情失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    post,
    path = "/capacities",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn create_capacity(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateCapacityRequest>,
) -> ApiResponse<Capacity> {
    let id = Uuid::new_v4();
    let now = Utc::now();
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };
    let status = match req.status.as_deref() {
        None => CapacityStatus::DEFAULT.as_db_str().to_string(),
        Some(raw) => match CapacityStatus::from_db_str(raw) {
            Some(v) => v.as_db_str().to_string(),
            None => return ApiResponse::bad_request("无效的产能状态"),
        },
    };
    let used_hours = req.used_hours.unwrap_or(0.0);
    let utilization_rate = calc_utilization(req.available_hours, Some(used_hours));

    // 工作中心名称缺省时按 work_center_id 从 mes.work_stations 反查：
    // 前端表单的工作中心是下拉选择（只能选真实工位），名称由后端补全，避免让用户手填。
    let work_center_name = match req.work_center_name.as_deref().map(str::trim) {
        Some(v) if !v.is_empty() => Some(v.to_string()),
        _ => {
            let found: Result<Option<String>, sqlx::Error> = sqlx::query_scalar(
                "SELECT station_name FROM mes.work_stations WHERE id = $1 AND (organization_id IS NULL OR organization_id = $2)",
            )
            .bind(req.work_center_id)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await;
            match found {
                Ok(Some(name)) if !name.trim().is_empty() => Some(name),
                Ok(_) => return ApiResponse::bad_request("工作中心不存在，请从列表中选择"),
                Err(e) => {
                    tracing::error!("查询工作中心失败: {}", e);
                    return ApiResponse::server_error("查询工作中心失败");
                }
            }
        }
    };

    let result = sqlx::query_as::<_, Capacity>(
        r#"
        INSERT INTO mes.capacities
            (id, work_center_id, work_center_name, capacity_date, available_hours,
             used_hours, utilization_rate, status, tenant_id, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        RETURNING id, work_center_id, work_center_name, capacity_date,
                  available_hours::float8, used_hours::float8, utilization_rate,
                  status, tenant_id, created_at::timestamptz, updated_at::timestamptz
        "#,
    )
    .bind(id)
    .bind(req.work_center_id)
    .bind(&work_center_name)
    .bind(req.capacity_date)
    .bind(req.available_hours)
    .bind(Some(used_hours))
    .bind(utilization_rate)
    .bind(&status)
    .bind(tenant_id)
    .bind(now)
    .bind(now)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(cap) => {
            // 失效列表缓存：只清 L1 会让 Redis 里的旧列表继续命中，用户建完看不到新行
            state.dict_cache.invalidate_pattern("mes:capacity:*").await;

            // 发布缓存失效事件，通知其他服务失效相关缓存
            if let Some(ref publisher) = state.event_publisher {
                let publisher = publisher.clone();
                tokio::spawn(async move {
                    if let Err(e) = publisher
                        .publish_cache_invalidated(
                            "mes:capacity:*",
                            "pattern",
                            Some("capacity_created"),
                        )
                        .await
                    {
                        tracing::warn!("发布缓存失效事件失败: {}", e);
                    }
                });
            }

            ApiResponse::success(cap, "产能记录创建成功")
        }
        Err(e) => {
            tracing::error!("创建产能记录失败: {}", e);
            ApiResponse::server_error("创建产能记录失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:capacity:update"])),
    put,
    path = "/capacities/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn update_capacity(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateCapacityRequest>,
) -> ApiResponse<Capacity> {
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = sqlx::query_as::<_, Capacity>(
        "SELECT * FROM mes.capacities WHERE id = $1 AND status IN ('available','allocated','consumed','maintenance','released') AND tenant_id = $2",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let existing = match existing {
        Ok(Some(c)) => c,
        Ok(None) => return ApiResponse::not_found("产能记录不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
    };

    let work_center_name = req.work_center_name.or(existing.work_center_name);
    let capacity_date = req.capacity_date.or(existing.capacity_date);
    let available_hours = req.available_hours.or(existing.available_hours);
    let used_hours = req.used_hours.or(existing.used_hours);
    if let Some(raw) = req.status.as_deref() {
        match CapacityStatus::from_db_str(raw) {
            Some(v) if existing.status.as_deref() == Some(v.as_db_str()) => {}
            Some(_) => return ApiResponse::bad_request("产能状态只能通过分配/释放/维护流程变更"),
            None => return ApiResponse::bad_request("无效的产能状态"),
        }
    }
    let utilization_rate = calc_utilization(available_hours, used_hours);
    let now = Utc::now();

    let result = sqlx::query_as::<_, Capacity>(
        r#"
        UPDATE mes.capacities SET
            work_center_name = $1, capacity_date = $2, available_hours = $3,
            used_hours = $4, utilization_rate = $5, status = $6, updated_at = $7
        WHERE id = $8 AND tenant_id = $9
          AND status IN ('available','allocated','consumed','maintenance','released')
        RETURNING id, work_center_id, work_center_name, capacity_date,
                  available_hours::float8, used_hours::float8, utilization_rate,
                  status, tenant_id, created_at::timestamptz, updated_at::timestamptz
        "#,
    )
    .bind(&work_center_name)
    .bind(capacity_date)
    .bind(available_hours)
    .bind(used_hours)
    .bind(utilization_rate)
    .bind(Option::<String>::None)
    .bind(now)
    .bind(id)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(cap) => {
            // 失效列表缓存（更新后列表数据可能变化）
            state.dict_cache.invalidate_pattern("mes:capacity:*").await;

            // 发布缓存失效事件，通知其他服务失效相关缓存
            if let Some(ref publisher) = state.event_publisher {
                let publisher = publisher.clone();
                tokio::spawn(async move {
                    if let Err(e) = publisher
                        .publish_cache_invalidated(
                            "mes:capacity:*",
                            "pattern",
                            Some("capacity_updated"),
                        )
                        .await
                    {
                        tracing::warn!("发布缓存失效事件失败: {}", e);
                    }
                });
            }

            ApiResponse::success(cap, "产能记录更新成功")
        }
        Err(e) => {
            tracing::error!("更新产能记录失败: {}", e);
            ApiResponse::server_error("更新产能记录失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:delete"])),
    delete,
    path = "/capacities/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_capacity(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let result = sqlx::query("DELETE FROM mes.capacities WHERE id = $1 AND tenant_id = $2")
        .bind(id)
        .bind(tenant_id)
        .execute(&mut scope)
        .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            // 失效列表缓存（删除后列表数据可能变化）
            state.dict_cache.invalidate_pattern("mes:capacity:*").await;

            // 发布缓存失效事件，通知其他服务失效相关缓存
            if let Some(ref publisher) = state.event_publisher {
                let publisher = publisher.clone();
                tokio::spawn(async move {
                    if let Err(e) = publisher
                        .publish_cache_invalidated(
                            "mes:capacity:*",
                            "pattern",
                            Some("capacity_deleted"),
                        )
                        .await
                    {
                        tracing::warn!("发布缓存失效事件失败: {}", e);
                    }
                });
            }

            ApiResponse::success(serde_json::json!({"id": id}), "产能记录删除成功")
        }
        Ok(_) => ApiResponse::not_found("产能记录不存在"),
        Err(e) => {
            tracing::error!("删除产能记录失败: {}", e);
            ApiResponse::server_error("删除产能记录失败")
        }
    }
}

// ==================== State Machine Handlers ====================

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:capacity:write"])),
    path = "/capacities/{id}/allocate",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Capacity"
)]
pub async fn allocate_capacity(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<AllocateRequest>,
) -> ApiResponse<Capacity> {
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = match sqlx::query_as::<_, Capacity>(
        "SELECT * FROM mes.capacities WHERE id = $1 AND status IN ('available','allocated','consumed','maintenance','released') AND tenant_id = $2",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(c)) => c,
        Ok(None) => return ApiResponse::not_found("产能记录不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
    };

    let current_status = existing.status.as_deref().unwrap_or("(空)").to_string();
    if !can_transition(&current_status, "allocated") {
        return ApiResponse::bad_request(&format!("当前状态 {} 不允许分配产能", current_status));
    }

    let available = existing.available_hours.unwrap_or(0.0);
    let current_used = existing.used_hours.unwrap_or(0.0);
    let new_used = current_used + req.hours.unwrap_or(0.0);

    if new_used > available {
        return ApiResponse::bad_request(&format!(
            "分配工时 {} 超过可用工时 {}（当前已用 {}）",
            new_used, available, current_used
        ));
    }

    let utilization_rate = calc_utilization(Some(available), Some(new_used));
    let now = Utc::now();

    let result = sqlx::query_as::<_, Capacity>(
        r#"
        UPDATE mes.capacities SET
            used_hours = $1, utilization_rate = $2, status = 'allocated', updated_at = $3
        WHERE id = $4 AND status = 'available' AND tenant_id = $5
        RETURNING id, work_center_id, work_center_name, capacity_date,
                  available_hours::float8, used_hours::float8, utilization_rate,
                  status, tenant_id, created_at::timestamptz, updated_at::timestamptz
        "#,
    )
    .bind(Some(new_used))
    .bind(utilization_rate)
    .bind(now)
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(cap)) => ApiResponse::success(cap, "产能分配成功"),
        Ok(None) => ApiResponse::conflict("产能状态已变更，请刷新后重试"),
        Err(e) => {
            tracing::error!("分配产能失败: {}", e);
            ApiResponse::server_error("分配产能失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:capacity:write"])),
    path = "/capacities/{id}/release",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Capacity"
)]
pub async fn release_capacity(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<AllocateRequest>,
) -> ApiResponse<Capacity> {
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = match sqlx::query_as::<_, Capacity>(
        "SELECT * FROM mes.capacities WHERE id = $1 AND status IN ('available','allocated','consumed','maintenance','released') AND tenant_id = $2",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(c)) => c,
        Ok(None) => return ApiResponse::not_found("产能记录不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
    };

    let current_status = existing.status.as_deref().unwrap_or("(空)").to_string();
    if !can_transition(&current_status, "released") {
        return ApiResponse::bad_request(&format!("当前状态 {} 不允许释放产能", current_status));
    }

    let available = existing.available_hours.unwrap_or(0.0);
    let current_used = existing.used_hours.unwrap_or(0.0);
    let new_used = (current_used - req.hours.unwrap_or(current_used)).max(0.0);
    let utilization_rate = calc_utilization(Some(available), Some(new_used));
    let now = Utc::now();

    let result = sqlx::query_as::<_, Capacity>(
        r#"
        UPDATE mes.capacities SET
            used_hours = $1, utilization_rate = $2, status = 'released', updated_at = $3
        WHERE id = $4 AND status = 'allocated' AND tenant_id = $5
        RETURNING id, work_center_id, work_center_name, capacity_date,
                  available_hours::float8, used_hours::float8, utilization_rate,
                  status, tenant_id, created_at::timestamptz, updated_at::timestamptz
        "#,
    )
    .bind(Some(new_used))
    .bind(utilization_rate)
    .bind(now)
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(cap)) => ApiResponse::success(cap, "产能释放成功"),
        Ok(None) => ApiResponse::conflict("产能状态已变更，请刷新后重试"),
        Err(e) => {
            tracing::error!("释放产能失败: {}", e);
            ApiResponse::server_error("释放产能失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:capacity:write"])),
    path = "/capacities/{id}/maintenance",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Capacity"
)]
pub async fn maintenance_capacity(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Capacity> {
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = match sqlx::query_as::<_, Capacity>(
        "SELECT * FROM mes.capacities WHERE id = $1 AND status IN ('available','allocated','consumed','maintenance','released') AND tenant_id = $2",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(c)) => c,
        Ok(None) => return ApiResponse::not_found("产能记录不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
    };

    let current_status = existing.status.as_deref().unwrap_or("(空)").to_string();
    let (target_status, allowed_from) = if current_status == "maintenance" {
        ("available", CapacityStatus::restore_from())
    } else {
        ("maintenance", CapacityStatus::maintenance_from())
    };

    if !can_transition(&current_status, target_status) {
        return ApiResponse::bad_request(&format!(
            "当前状态 {} 不允许切换到 {}",
            current_status, target_status
        ));
    }

    let now = Utc::now();
    let result = sqlx::query_as::<_, Capacity>(
        r#"
        UPDATE mes.capacities SET status = $1, updated_at = $2
        WHERE id = $3 AND status = ANY($5::text[]) AND tenant_id = $4
        RETURNING id, work_center_id, work_center_name, capacity_date,
                  available_hours::float8, used_hours::float8, utilization_rate,
                  status, tenant_id, created_at::timestamptz, updated_at::timestamptz
        "#,
    )
    .bind(target_status)
    .bind(now)
    .bind(id)
    .bind(tenant_id)
    .bind(allowed_from)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(cap)) => {
            let msg = if target_status == "maintenance" {
                "产能已标记为维护中"
            } else {
                "产能已从维护恢复"
            };
            ApiResponse::success(cap, msg)
        }
        Ok(None) => ApiResponse::conflict("产能状态已变更，请刷新后重试"),
        Err(e) => {
            tracing::error!("切换产能维护状态失败: {}", e);
            ApiResponse::server_error("切换产能维护状态失败")
        }
    }
}

// ==================== Tests ====================

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_calc_utilization() {
        assert_eq!(
            calc_utilization(Some(100.0), Some(50.0)),
            Some(Decimal::from(50))
        );
        assert_eq!(
            calc_utilization(Some(100.0), Some(0.0)),
            Some(Decimal::ZERO)
        );
        assert_eq!(calc_utilization(Some(0.0), Some(50.0)), None);
        assert_eq!(calc_utilization(None, Some(50.0)), None);
        assert_eq!(calc_utilization(Some(100.0), None), None);
        // 3 小时 / 8 小时 = 37.5%，列精度 numeric(5,2) ⇒ 保留两位
        assert_eq!(
            calc_utilization(Some(8.0), Some(3.0)),
            Some(Decimal::new(3750, 2))
        );
    }

    #[test]
    fn test_can_transition_valid() {
        assert!(can_transition("available", "allocated"));
        assert!(can_transition("allocated", "consumed"));
        assert!(can_transition("allocated", "released"));
        assert!(can_transition("available", "maintenance"));
        assert!(can_transition("maintenance", "available"));
        assert!(can_transition("released", "available"));
    }

    #[test]
    fn test_can_transition_invalid() {
        assert!(!can_transition("available", "consumed"));
        assert!(!can_transition("allocated", "available"));
        assert!(!can_transition("consumed", "available"));
        assert!(!can_transition("maintenance", "allocated"));
    }
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct SubmitCapacityRequest {
    pub operator: Option<String>,
    pub comment: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:capacity:write"])),
    path = "/capacities/{id}/submit",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Capacity"
)]
pub async fn submit_capacity(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(_req): Json<SubmitCapacityRequest>,
) -> ApiResponse<Capacity> {
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = match sqlx::query_as::<_, Capacity>(
        "SELECT * FROM mes.capacities WHERE id = $1 AND status IN ('available','allocated','consumed','maintenance','released') AND tenant_id = $2",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(c)) => c,
        Ok(None) => return ApiResponse::not_found("产能记录不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
    };

    let current_status = existing.status.as_deref().unwrap_or("(空)").to_string();
    if !can_transition(&current_status, "allocated") {
        return ApiResponse::conflict(&format!("当前状态 {} 不允许提交产能", current_status));
    }

    let now = Utc::now();
    let result = sqlx::query_as::<_, Capacity>(
        r#"
        UPDATE mes.capacities SET
            status = 'allocated', updated_at = $1
        WHERE id = $2 AND status = 'available' AND tenant_id = $3
        RETURNING id, work_center_id, work_center_name, capacity_date,
                  available_hours::float8, used_hours::float8, utilization_rate,
                  status, tenant_id, created_at::timestamptz, updated_at::timestamptz
        "#,
    )
    .bind(now)
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(cap)) => ApiResponse::success(cap, "产能提交成功"),
        Ok(None) => ApiResponse::conflict("产能状态已变更，请刷新后重试"),
        Err(e) => {
            tracing::error!("提交产能失败: {}", e);
            ApiResponse::server_error("提交产能失败")
        }
    }
}
