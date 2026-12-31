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
use crate::shared::permission::{check_permission, check_subdomain_permission, ModulePermission};
use crate::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::scope::ScopedTxn;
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

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct AllocateRequest {
    /// 可选：分配/释放工时。
    /// allocate 缺省按 0（前端审批式调用只带 operator/comment），release 缺省按当前已用工时（即全部释放）。
    pub hours: Option<f64>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct SubmitCapacityRequest {
    pub operator: Option<String>,
    pub comment: Option<String>,
}

// ==================== SQL ====================
//
// `mes.capacities` 的工时列是 numeric，而 `Capacity` 的工时字段本轮仍由 f64 承载，因此
// 这几处必须显式 `::float8`，否则 sqlx 把 numeric 解码成 f64 会直接报类型不兼容；
// 原实现的 5 处 `SELECT *` 就是 update/allocate/release/maintenance/submit 全部 500 的根因。
//
// 口径边界（重要）：本 PR **不动** `utilization_rate` 的承载类型，保留现状 `Option<f64>` +
// `::float8`，等 #2550（改成 `Option<Decimal>`、去掉 8 处 `::float8`、`calc_utilization` 走
// `round_dp_with_strategy(MidpointAwayFromZero)`）合入后再在那边统一收口，避免两个 PR 各立
// 一套数值口径。金额类列一律不走 float8：本文件没有金额列。

const SQL_SELECT_ONE: &str = r#"
SELECT id, work_center_id, work_center_name, capacity_date,
       available_hours::float8 AS available_hours,
       used_hours::float8 AS used_hours,
       utilization_rate::float8 AS utilization_rate,
       status, tenant_id,
       created_at::timestamptz AS created_at,
       updated_at::timestamptz AS updated_at
FROM mes.capacities
WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
"#;

const SQL_WORK_STATION_NAME: &str = r#"
SELECT station_name FROM mes.work_stations
WHERE id = $1
  AND deleted_at IS NULL
  AND (organization_id IS NULL OR organization_id = $2)
"#;

const SQL_INSERT: &str = r#"
INSERT INTO mes.capacities
    (id, work_center_id, work_center_name, capacity_date, available_hours,
     used_hours, utilization_rate, status, tenant_id, created_at, updated_at)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
RETURNING id, work_center_id, work_center_name, capacity_date,
          available_hours::float8 AS available_hours,
          used_hours::float8 AS used_hours,
          utilization_rate::float8 AS utilization_rate,
          status, tenant_id,
          created_at::timestamptz AS created_at,
          updated_at::timestamptz AS updated_at
"#;

/// status 不在此处更新：状态只能通过分配/释放/维护流程变更。
const SQL_UPDATE: &str = r#"
UPDATE mes.capacities SET
    work_center_name = $1, capacity_date = $2, available_hours = $3,
    used_hours = $4, utilization_rate = $5, updated_at = $6
WHERE id = $7 AND tenant_id = $8 AND deleted_at IS NULL
RETURNING id, work_center_id, work_center_name, capacity_date,
          available_hours::float8 AS available_hours,
          used_hours::float8 AS used_hours,
          utilization_rate::float8 AS utilization_rate,
          status, tenant_id,
          created_at::timestamptz AS created_at,
          updated_at::timestamptz AS updated_at
"#;

const SQL_SOFT_DELETE: &str = r#"
UPDATE mes.capacities SET deleted_at = $3, updated_at = $3
WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
"#;

const SQL_ALLOCATE: &str = r#"
UPDATE mes.capacities SET
    used_hours = $1, utilization_rate = $2, status = 'allocated', updated_at = $3
WHERE id = $4 AND status = ANY($5::text[]) AND tenant_id = $6 AND deleted_at IS NULL
RETURNING id, work_center_id, work_center_name, capacity_date,
          available_hours::float8 AS available_hours,
          used_hours::float8 AS used_hours,
          utilization_rate::float8 AS utilization_rate,
          status, tenant_id,
          created_at::timestamptz AS created_at,
          updated_at::timestamptz AS updated_at
"#;

const SQL_RELEASE: &str = r#"
UPDATE mes.capacities SET
    used_hours = $1, utilization_rate = $2, status = 'released', updated_at = $3
WHERE id = $4 AND status = ANY($5::text[]) AND tenant_id = $6 AND deleted_at IS NULL
RETURNING id, work_center_id, work_center_name, capacity_date,
          available_hours::float8 AS available_hours,
          used_hours::float8 AS used_hours,
          utilization_rate::float8 AS utilization_rate,
          status, tenant_id,
          created_at::timestamptz AS created_at,
          updated_at::timestamptz AS updated_at
"#;

const SQL_MAINTENANCE: &str = r#"
UPDATE mes.capacities SET status = $1, updated_at = $2
WHERE id = $3 AND status = ANY($4::text[]) AND tenant_id = $5 AND deleted_at IS NULL
RETURNING id, work_center_id, work_center_name, capacity_date,
          available_hours::float8 AS available_hours,
          used_hours::float8 AS used_hours,
          utilization_rate::float8 AS utilization_rate,
          status, tenant_id,
          created_at::timestamptz AS created_at,
          updated_at::timestamptz AS updated_at
"#;

const SQL_SUBMIT: &str = r#"
UPDATE mes.capacities SET status = 'allocated', updated_at = $1
WHERE id = $2 AND status = ANY($3::text[]) AND tenant_id = $4 AND deleted_at IS NULL
RETURNING id, work_center_id, work_center_name, capacity_date,
          available_hours::float8 AS available_hours,
          used_hours::float8 AS used_hours,
          utilization_rate::float8 AS utilization_rate,
          status, tenant_id,
          created_at::timestamptz AS created_at,
          updated_at::timestamptz AS updated_at
"#;

/// $1 tenant、$2 search、$3 status、$4 work_center_id、$5 状态白名单、$6 LIMIT、$7 OFFSET
const SQL_LIST: &str = r#"
SELECT id, work_center_id, work_center_name, capacity_date,
       available_hours::float8 AS available_hours,
       used_hours::float8 AS used_hours,
       utilization_rate::float8 AS utilization_rate,
       status, tenant_id,
       created_at::timestamptz AS created_at,
       updated_at::timestamptz AS updated_at
FROM mes.capacities
WHERE tenant_id = $1
  AND deleted_at IS NULL
  AND status = ANY($5::text[])
  AND ($2::text IS NULL OR work_center_name ILIKE $2)
  AND ($3::text IS NULL OR status = $3)
  AND ($4::uuid IS NULL OR work_center_id = $4)
ORDER BY capacity_date DESC, created_at DESC
LIMIT $6 OFFSET $7
"#;

/// 与 SQL_LIST 同口径（$1..$5）
const SQL_COUNT: &str = r#"
SELECT COUNT(*) FROM mes.capacities
WHERE tenant_id = $1
  AND deleted_at IS NULL
  AND status = ANY($5::text[])
  AND ($2::text IS NULL OR work_center_name ILIKE $2)
  AND ($3::text IS NULL OR status = $3)
  AND ($4::uuid IS NULL OR work_center_id = $4)
"#;

// ==================== Helpers ====================

/// 读侧租户：缺租户时显式 401，不再用 `Uuid::nil()` 伪装成「空列表」。
fn require_tenant_id(claims: &Claims) -> Result<Uuid, &'static str> {
    match claims.tenant_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() => match Uuid::parse_str(raw.trim()) {
            Ok(id) if !id.is_nil() => Ok(id),
            _ => Err("租户标识无效"),
        },
        _ => Err("缺少租户上下文，请重新登录"),
    }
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

/// 工时字段校验：拒绝 NaN / Inf / 负数。
fn hours_error(label: &str, v: Option<f64>) -> Option<String> {
    match v {
        Some(x) if !x.is_finite() => Some(format!("{label}必须为有限数值")),
        Some(x) if x < 0.0 => Some(format!("{label}不能为负数")),
        _ => None,
    }
}

fn trim_to_opt(v: Option<&str>) -> Option<String> {
    v.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn as_text_array(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| (*v).to_string()).collect()
}

/// 状态白名单（唯一值源 CapacityStatus::DB_VALUES），供 `status = ANY($n::text[])` 绑定。
fn status_values() -> Vec<String> {
    as_text_array(&CapacityStatus::DB_VALUES)
}

async fn load_existing(
    scope: &mut ScopedTxn<'_>,
    id: Uuid,
    tenant_id: Uuid,
) -> Result<Option<Capacity>, sqlx::Error> {
    sqlx::query_as::<_, Capacity>(SQL_SELECT_ONE)
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(scope)
        .await
}

/// 状态变更后必须失效列表缓存：原先只有 create/update/delete 清缓存，
/// allocate/release/maintenance/submit 四个流转全都不清，列表会长时间停在旧状态。
async fn invalidate_capacity_cache(state: &AppState, reason: &str) {
    state.dict_cache.invalidate_pattern("mes:capacity:*").await;
    if let Some(ref publisher) = state.event_publisher {
        let publisher = publisher.clone();
        let reason = reason.to_string();
        tokio::spawn(async move {
            if let Err(e) = publisher
                .publish_cache_invalidated("mes:capacity:*", "pattern", Some(reason.as_str()))
                .await
            {
                tracing::warn!("发布缓存失效事件失败: {}", e);
            }
        });
    }
}

// ==================== Handlers ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:capacity:read"])),
    path = "/api/mes/capacities",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 401, description = "缺少租户上下文"),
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
    if let Err(e) = check_subdomain_permission(&claims, "mes:capacity:read").await {
        return e;
    }
    let tenant_id = match require_tenant_id(&claims) {
        Ok(t) => t,
        Err(msg) => return ApiResponse::unauthorized(msg),
    };

    let page = params.page.unwrap_or(1).max(1);
    // page_size 原先只 clamp 上限：传 0 或负数会生成 LIMIT 0 / LIMIT -1（PG 直接报错）
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = i64::from(page - 1) * i64::from(page_size);
    let limit = i64::from(page_size);

    let status_filter = match params.status.as_deref().map(str::trim) {
        None => None,
        Some(raw) if raw.is_empty() || raw.eq_ignore_ascii_case("all") => None,
        Some(raw) => match CapacityStatus::from_db_str(raw) {
            Some(v) => Some(v.as_db_str().to_string()),
            None => return ApiResponse::bad_request("无效的产能状态"),
        },
    };
    // 关键词先 trim，避免 "   " 退化成 %% 全表扫描
    let search_pattern = params
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let wc_filter = params.work_center_id;
    let statuses = status_values();

    // 缓存 Key 遵循 {service}:{entity}:list:{tenant_id}:page:{page}:page_size:{page_size}:{params}
    // v2：软删过滤 + search 归一后旧 key 语义已变，换版本号避免命中脏缓存
    let cache_key = format!(
        "mes:capacity:list:v2:{}:page:{}:page_size:{}:search:{}:status:{}:work_center_id:{}",
        tenant_id,
        page,
        page_size,
        search_pattern.as_deref().unwrap_or("none"),
        status_filter.as_deref().unwrap_or("all"),
        wc_filter
            .map(|id| id.to_string())
            .unwrap_or_else(|| "none".to_string())
    );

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
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

<<<<<<< HEAD
    let result = sqlx::query_as::<_, Capacity>(SQL_LIST)
        .bind(tenant_id)
        .bind(&search_pattern)
        .bind(&status_filter)
        .bind(wc_filter)
        .bind(statuses.clone())
        .bind(limit)
        .bind(offset)
        .fetch_all(&mut scope)
        .await;
=======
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
>>>>>>> origin/mainT

    match result {
        Ok(capacities) => {
            let total = sqlx::query_scalar::<_, i64>(SQL_COUNT)
                .bind(tenant_id)
                .bind(&search_pattern)
                .bind(&status_filter)
                .bind(wc_filter)
                .bind(statuses)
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
    path = "/api/mes/capacities/{id}",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "Not found"),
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
    if let Err(e) = check_subdomain_permission(&claims, "mes:capacity:read").await {
        return e;
    }
    let tenant_id = match require_tenant_id(&claims) {
        Ok(t) => t,
        Err(msg) => return ApiResponse::unauthorized(msg),
    };

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

<<<<<<< HEAD
    match load_existing(&mut scope, id, tenant_id).await {
=======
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
>>>>>>> origin/mainT
        Ok(Some(cap)) => ApiResponse::success(cap, "获取产能详情成功"),
        Ok(None) => ApiResponse::not_found("产能记录不存在"),
        Err(e) => {
            tracing::error!("获取产能详情失败: {}", e);
            ApiResponse::server_error("获取产能详情失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/capacities",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数错误"),
        (status = 500, description = "Internal server error")
    ),
    tag = "Capacity"
)]
pub async fn create_capacity(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateCapacityRequest>,
) -> ApiResponse<Capacity> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    if let Some(msg) = hours_error("可用工时", req.available_hours)
        .or_else(|| hours_error("已用工时", req.used_hours))
    {
        return ApiResponse::bad_request(&msg);
    }
    let used_hours = req.used_hours.unwrap_or(0.0);
    if let Some(a) = req.available_hours {
        if used_hours > a {
            return ApiResponse::bad_request("已用工时不能超过可用工时");
        }
    }

    let id = Uuid::new_v4();
    let now = Utc::now();
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };
    let status = match req.status.as_deref().map(str::trim) {
        None => CapacityStatus::DEFAULT.as_db_str().to_string(),
        Some(raw) if raw.is_empty() => CapacityStatus::DEFAULT.as_db_str().to_string(),
        Some(raw) => match CapacityStatus::from_db_str(raw) {
            Some(v) => v.as_db_str().to_string(),
            None => return ApiResponse::bad_request("无效的产能状态"),
        },
    };
    let utilization_rate = calc_utilization(req.available_hours, Some(used_hours));

    // 工作中心名称缺省时按 work_center_id 从 mes.work_stations 反查：
    // 前端表单的工作中心是下拉选择（只能选真实工位），名称由后端补全，避免让用户手填。
    let work_center_name = match trim_to_opt(req.work_center_name.as_deref()) {
        Some(v) => Some(v),
        None => {
            let found: Result<Option<String>, sqlx::Error> =
                sqlx::query_scalar(SQL_WORK_STATION_NAME)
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

<<<<<<< HEAD
    let result = sqlx::query_as::<_, Capacity>(SQL_INSERT)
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
=======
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
>>>>>>> origin/mainT

    match result {
        Ok(cap) => {
            // 失效列表缓存：只清 L1 会让 Redis 里的旧列表继续命中，用户建完看不到新行
            invalidate_capacity_cache(&state, "capacity_created").await;
            ApiResponse::success(cap, "产能记录创建成功")
        }
        Err(e) => {
            tracing::error!("创建产能记录失败: {}", e);
            ApiResponse::server_error("创建产能记录失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/capacities/{id}",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "Capacity"
)]
pub async fn update_capacity(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateCapacityRequest>,
) -> ApiResponse<Capacity> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    if let Some(msg) = hours_error("可用工时", req.available_hours)
        .or_else(|| hours_error("已用工时", req.used_hours))
    {
        return ApiResponse::bad_request(&msg);
    }

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = match load_existing(&mut scope, id, tenant_id).await {
        Ok(Some(c)) => c,
        Ok(None) => return ApiResponse::not_found("产能记录不存在"),
        Err(e) => {
            tracing::error!("查询产能记录失败: {}", e);
            return ApiResponse::server_error("查询产能记录失败");
        }
    };

    let work_center_name =
        trim_to_opt(req.work_center_name.as_deref()).or(existing.work_center_name.clone());
    let capacity_date = req.capacity_date.or(existing.capacity_date);
    let available_hours = req.available_hours.or(existing.available_hours);
    let used_hours = req.used_hours.or(existing.used_hours);
    if let (Some(a), Some(u)) = (available_hours, used_hours) {
        if u > a {
            return ApiResponse::bad_request("已用工时不能超过可用工时");
        }
    }
    if let Some(raw) = req.status.as_deref().map(str::trim) {
        if !raw.is_empty() {
            match CapacityStatus::from_db_str(raw) {
                Some(v) if existing.status.as_deref() == Some(v.as_db_str()) => {}
                Some(_) => {
                    return ApiResponse::bad_request("产能状态只能通过分配/释放/维护流程变更")
                }
                None => return ApiResponse::bad_request("无效的产能状态"),
            }
        }
    }
    let utilization_rate = calc_utilization(available_hours, used_hours);
    let now = Utc::now();

<<<<<<< HEAD
    let result = sqlx::query_as::<_, Capacity>(SQL_UPDATE)
        .bind(&work_center_name)
        .bind(capacity_date)
        .bind(available_hours)
        .bind(used_hours)
        .bind(utilization_rate)
        .bind(now)
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;
=======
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
>>>>>>> origin/mainT

    match result {
        Ok(Some(cap)) => {
            invalidate_capacity_cache(&state, "capacity_updated").await;
            ApiResponse::success(cap, "产能记录更新成功")
        }
        Ok(None) => ApiResponse::not_found("产能记录不存在"),
        Err(e) => {
            tracing::error!("更新产能记录失败: {}", e);
            ApiResponse::server_error("更新产能记录失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/capacities/{id}",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "Capacity"
)]
pub async fn delete_capacity(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    // 表有 deleted_at，全仓范式是软删：物理 DELETE 会丢审计痕迹，且与其它模块查询口径不一致。
    let now = Utc::now();
    let result = sqlx::query(SQL_SOFT_DELETE)
        .bind(id)
        .bind(tenant_id)
        .bind(now)
        .execute(&mut scope)
        .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            invalidate_capacity_cache(&state, "capacity_deleted").await;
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
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/capacities/{id}/allocate",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "状态或工时不允许"),
        (status = 409, description = "状态已变更"),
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
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let hours = match req.hours {
        None => 0.0,
        Some(h) if h.is_finite() && h >= 0.0 => h,
        Some(_) => return ApiResponse::bad_request("分配工时必须为不小于 0 的有限数值"),
    };

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = match load_existing(&mut scope, id, tenant_id).await {
        Ok(Some(c)) => c,
        Ok(None) => return ApiResponse::not_found("产能记录不存在"),
        Err(e) => {
            tracing::error!("查询产能记录失败: {}", e);
            return ApiResponse::server_error("查询产能记录失败");
        }
    };

    let current_status = existing.status.as_deref().unwrap_or("(空)").to_string();
    if !can_transition(&current_status, CapacityStatus::Allocated.as_db_str()) {
        return ApiResponse::bad_request(&format!("当前状态 {current_status} 不允许分配产能"));
    }

    let available = existing.available_hours.unwrap_or(0.0);
    let current_used = existing.used_hours.unwrap_or(0.0);
    let new_used = current_used + hours;

    if new_used > available {
        return ApiResponse::bad_request(&format!(
            "分配工时 {hours} 超过可用工时 {available}（当前已用 {current_used}）"
        ));
    }

    let utilization_rate = calc_utilization(Some(available), Some(new_used));
    let now = Utc::now();

<<<<<<< HEAD
    let result = sqlx::query_as::<_, Capacity>(SQL_ALLOCATE)
        .bind(Some(new_used))
        .bind(utilization_rate)
        .bind(now)
        .bind(id)
        .bind(as_text_array(CapacityStatus::allocate_from()))
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;
=======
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
>>>>>>> origin/mainT

    match result {
        Ok(Some(cap)) => {
            invalidate_capacity_cache(&state, "capacity_allocated").await;
            ApiResponse::success(cap, "产能分配成功")
        }
        Ok(None) => ApiResponse::conflict("产能状态已变更，请刷新后重试"),
        Err(e) => {
            tracing::error!("分配产能失败: {}", e);
            ApiResponse::server_error("分配产能失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/capacities/{id}/release",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "状态或工时不允许"),
        (status = 409, description = "状态已变更"),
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
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = match load_existing(&mut scope, id, tenant_id).await {
        Ok(Some(c)) => c,
        Ok(None) => return ApiResponse::not_found("产能记录不存在"),
        Err(e) => {
            tracing::error!("查询产能记录失败: {}", e);
            return ApiResponse::server_error("查询产能记录失败");
        }
    };

    let current_status = existing.status.as_deref().unwrap_or("(空)").to_string();
    if !can_transition(&current_status, CapacityStatus::Released.as_db_str()) {
        return ApiResponse::bad_request(&format!("当前状态 {current_status} 不允许释放产能"));
    }

    let available = existing.available_hours.unwrap_or(0.0);
    let current_used = existing.used_hours.unwrap_or(0.0);
    // 缺省释放全部；显式传入必须 > 0，负数会把 release 变成「偷偷加回已用工时」
    let release_hours = match req.hours {
        None => current_used,
        Some(h) if h.is_finite() && h > 0.0 => h.min(current_used),
        Some(_) => return ApiResponse::bad_request("释放工时必须大于 0"),
    };
    let new_used = (current_used - release_hours).max(0.0);
    let utilization_rate = calc_utilization(Some(available), Some(new_used));
    let now = Utc::now();

<<<<<<< HEAD
    let result = sqlx::query_as::<_, Capacity>(SQL_RELEASE)
        .bind(Some(new_used))
        .bind(utilization_rate)
        .bind(now)
        .bind(id)
        .bind(as_text_array(CapacityStatus::release_from()))
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;
=======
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
>>>>>>> origin/mainT

    match result {
        Ok(Some(cap)) => {
            invalidate_capacity_cache(&state, "capacity_released").await;
            ApiResponse::success(cap, "产能释放成功")
        }
        Ok(None) => ApiResponse::conflict("产能状态已变更，请刷新后重试"),
        Err(e) => {
            tracing::error!("释放产能失败: {}", e);
            ApiResponse::server_error("释放产能失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/capacities/{id}/maintenance",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "状态不允许"),
        (status = 409, description = "状态已变更"),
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
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = match load_existing(&mut scope, id, tenant_id).await {
        Ok(Some(c)) => c,
        Ok(None) => return ApiResponse::not_found("产能记录不存在"),
        Err(e) => {
            tracing::error!("查询产能记录失败: {}", e);
            return ApiResponse::server_error("查询产能记录失败");
        }
    };

    let current_status = existing.status.as_deref().unwrap_or("(空)").to_string();
    let (target, allowed_from) = if current_status == CapacityStatus::Maintenance.as_db_str() {
        (CapacityStatus::Available, CapacityStatus::restore_from())
    } else {
        (
            CapacityStatus::Maintenance,
            CapacityStatus::maintenance_from(),
        )
    };
    let target_status = target.as_db_str();

    if !can_transition(&current_status, target_status) {
        return ApiResponse::bad_request(&format!(
            "当前状态 {current_status} 不允许切换到 {target_status}"
        ));
    }

    let now = Utc::now();
<<<<<<< HEAD
    let result = sqlx::query_as::<_, Capacity>(SQL_MAINTENANCE)
        .bind(target_status)
        .bind(now)
        .bind(id)
        .bind(as_text_array(allowed_from))
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;
=======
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
>>>>>>> origin/mainT

    match result {
        Ok(Some(cap)) => {
            let msg = if target_status == CapacityStatus::Maintenance.as_db_str() {
                "产能已标记为维护中"
            } else {
                "产能已从维护恢复"
            };
            invalidate_capacity_cache(&state, "capacity_maintenance").await;
            ApiResponse::success(cap, msg)
        }
        Ok(None) => ApiResponse::conflict("产能状态已变更，请刷新后重试"),
        Err(e) => {
            tracing::error!("切换产能维护状态失败: {}", e);
            ApiResponse::server_error("切换产能维护状态失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/capacities/{id}/submit",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "状态不允许"),
        (status = 409, description = "状态已变更"),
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
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立产能作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = match load_existing(&mut scope, id, tenant_id).await {
        Ok(Some(c)) => c,
        Ok(None) => return ApiResponse::not_found("产能记录不存在"),
        Err(e) => {
            tracing::error!("查询产能记录失败: {}", e);
            return ApiResponse::server_error("查询产能记录失败");
        }
    };

    let current_status = existing.status.as_deref().unwrap_or("(空)").to_string();
    if !can_transition(&current_status, CapacityStatus::Allocated.as_db_str()) {
        return ApiResponse::conflict(&format!("当前状态 {current_status} 不允许提交产能"));
    }

    let now = Utc::now();
    let result = sqlx::query_as::<_, Capacity>(SQL_SUBMIT)
        .bind(now)
        .bind(id)
        .bind(as_text_array(CapacityStatus::allocate_from()))
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;

    match result {
        Ok(Some(cap)) => {
            invalidate_capacity_cache(&state, "capacity_submitted").await;
            ApiResponse::success(cap, "产能提交成功")
        }
        Ok(None) => ApiResponse::conflict("产能状态已变更，请刷新后重试"),
        Err(e) => {
            tracing::error!("提交产能失败: {}", e);
            ApiResponse::server_error("提交产能失败")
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

    #[test]
    fn hours_error_rejects_negative_and_non_finite() {
        assert!(hours_error("可用工时", Some(-1.0)).is_some());
        assert!(hours_error("可用工时", Some(f64::NAN)).is_some());
        assert!(hours_error("可用工时", Some(f64::INFINITY)).is_some());
        assert!(hours_error("可用工时", Some(0.0)).is_none());
        assert!(hours_error("可用工时", None).is_none());
    }

<<<<<<< HEAD
    #[test]
    fn trim_to_opt_normalizes_blank() {
        assert_eq!(trim_to_opt(Some("  a  ")), Some("a".to_string()));
        assert_eq!(trim_to_opt(Some("   ")), None);
        assert_eq!(trim_to_opt(None), None);
    }
=======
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
>>>>>>> origin/mainT

    #[test]
    fn status_values_match_enum() {
        let v = status_values();
        assert_eq!(v.len(), CapacityStatus::DB_VALUES.len());
        for raw in CapacityStatus::DB_VALUES {
            assert!(v.iter().any(|s| s == raw));
        }
    }

    #[test]
    fn transition_source_lists_match_fsm() {
        // 状态流转白名单必须与 aps_fsm 的 CAPACITY 转移表同口径
        for from in CapacityStatus::allocate_from() {
            assert!(can_transition(from, "allocated"));
        }
        for from in CapacityStatus::release_from() {
            assert!(can_transition(from, "released"));
        }
        for from in CapacityStatus::maintenance_from() {
            assert!(can_transition(from, "maintenance"));
        }
        for from in CapacityStatus::restore_from() {
            assert!(can_transition(from, "available"));
        }
    }

    #[test]
    fn sql_fragments_cast_numeric_columns() {
        // SELECT * 曾让 5 个 handler 解码 numeric 到 f64 直接失败，守住显式 cast
        for sql in [
            SQL_SELECT_ONE,
            SQL_LIST,
            SQL_INSERT,
            SQL_UPDATE,
            SQL_ALLOCATE,
            SQL_RELEASE,
            SQL_MAINTENANCE,
            SQL_SUBMIT,
        ] {
            assert!(sql.contains("available_hours::float8"), "{sql}");
            assert!(sql.contains("used_hours::float8"), "{sql}");
        }
        // 刻意**不**断言 `utilization_rate::float8`：本 PR 只是保留现状，不把 f64 口径焊死。
        // 该列的去 float8 由 #2550 负责，谁先合一都不该把对方打红。
    }

    #[test]
    fn sql_fragments_filter_soft_deleted() {
        for sql in [
            SQL_SELECT_ONE,
            SQL_LIST,
            SQL_COUNT,
            SQL_UPDATE,
            SQL_SOFT_DELETE,
            SQL_ALLOCATE,
            SQL_RELEASE,
            SQL_MAINTENANCE,
            SQL_SUBMIT,
            SQL_WORK_STATION_NAME,
        ] {
            assert!(sql.contains("deleted_at"), "{sql}");
        }
    }

    #[test]
    fn status_array_helper_matches_db_values() {
        assert_eq!(
            as_text_array(&CapacityStatus::DB_VALUES),
            status_values(),
            "两种构造必须完全一致"
        );
    }
}
