use std::collections::HashSet;

use axum::{
    extract::Extension,
    extract::Path,
    extract::Query,
    extract::State,
    routing::{get, put},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::{BigDecimal, Uuid};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::get_tenant_id_from_claims as get_tenant_id;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_db::decimal::big_decimal_to_f64_opt;

use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_core::cache::{record_cache_hit, record_cache_miss, record_cache_set};
use topems_shared_core::response::ApiResponse;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/process-routes",
            get(list_process_routes).post(create_process_route),
        )
        .route(
            "/process-routes/{id}",
            get(get_process_route)
                .put(update_process_route)
                .delete(delete_process_route),
        )
        .route(
            "/process-routes/{id}/steps",
            get(get_route_steps).post(add_route_step),
        )
        .route(
            "/process-routes/{id}/steps/reorder",
            put(reorder_route_steps),
        )
        .route(
            "/process-routes/{id}/steps/{step_id}",
            put(update_route_step).delete(remove_route_step),
        )
}

#[derive(Debug, Clone, Deserialize)]
pub struct ListProcessRoutesQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    status: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateProcessRouteRequest {
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub version: Option<String>,
    pub estimated_time_minutes: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateProcessRouteRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
    pub estimated_time_minutes: Option<f64>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessRouteResponse {
    pub id: String,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub version: Option<String>,
    pub status: String,
    pub estimated_time_minutes: Option<f64>,
    pub total_estimated_time_minutes: Option<f64>,
    pub process_count: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AddProcessRouteStepRequest {
    pub process_id: String,
    pub sequence: i32,
    pub estimated_time_minutes: Option<f64>,
    pub work_station_id: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateProcessRouteStepRequest {
    pub sequence: Option<i32>,
    pub estimated_time_minutes: Option<f64>,
    pub work_station_id: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReorderStepsRequest {
    pub step_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessRouteStepResponse {
    pub id: String,
    pub route_id: String,
    pub process_id: String,
    pub process_name: String,
    pub process_code: String,
    pub sequence: i32,
    pub estimated_time_minutes: Option<f64>,
    pub work_station_id: Option<String>,
    pub work_station_name: Option<String>,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// 工艺路线 / 步骤的 status 列在库里**没有** CHECK 约束：
/// `database/migrations/20261202000009_revert_borrowed_status_checks.sql` 已 DROP
/// `ck_process_routes_status_sc` 与 `ck_process_route_steps_status_sc`，契约
/// `fixtures/full_schema_contract.sql` 里只剩 `status varchar(20) DEFAULT 'active' NOT NULL`。
/// 所以新建行不显式写 status（让 DEFAULT 生效），写入侧只做形状校验；
/// 真实状态词表以 status-catalog 为准，不再在本地维护一份从工单类表借来的 9 值集合。
fn is_valid_route_status_shape(status: &str) -> bool {
    let mut chars = status.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() => {}
        _ => return false,
    }
    status.len() <= 20
        && status
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn normalize_optional_text(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 列表 / 详情 / 写回共用的工艺路线读模型。
/// `process_count` 与 `steps_total_minutes` 由标量子查询聚合，避免列表字段长期为 null。
#[derive(sqlx::FromRow)]
struct ProcessRouteRow {
    id: Uuid,
    code: String,
    name: String,
    description: Option<String>,
    version: Option<String>,
    status: String,
    total_time_minutes: Option<BigDecimal>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    process_count: i64,
    steps_total_minutes: Option<BigDecimal>,
}

impl ProcessRouteRow {
    fn into_response(self) -> ProcessRouteResponse {
        let steps_total = big_decimal_to_f64_opt(self.steps_total_minutes);
        // `total_time_minutes` 是冗余汇总列，缺失时回落到步骤累计；两者都无则返回 None 而不是 0。
        let total_time = big_decimal_to_f64_opt(self.total_time_minutes).or(steps_total);
        ProcessRouteResponse {
            id: self.id.to_string(),
            code: self.code,
            name: self.name,
            description: self.description,
            version: self.version,
            status: self.status,
            estimated_time_minutes: total_time,
            total_estimated_time_minutes: total_time,
            process_count: Some(self.process_count),
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

/// 工艺路线 SELECT 列清单，保证 `ProcessRouteRow` 的每个字段都有真实来源。
/// `pr` 必须是 `mes.process_routes` 的别名。
const ROUTE_SELECT_COLUMNS: &str = r#"
    pr.id, pr.route_code AS code, pr.route_name AS name, pr.description, pr.version, pr.status,
    pr.total_time_minutes, pr.created_at, pr.updated_at,
    (SELECT COUNT(*) FROM mes.process_route_steps x
      WHERE x.route_id = pr.id AND x.deleted_at IS NULL) AS process_count,
    (SELECT COALESCE(SUM(x.estimated_time_minutes), 0) FROM mes.process_route_steps x
      WHERE x.route_id = pr.id AND x.deleted_at IS NULL) AS steps_total_minutes
"#;

/// 新建路线时的 RETURNING 清单：新行没有步骤，聚合列直接给 0，
/// 不在 INSERT ... RETURNING 里嵌套子查询。
const ROUTE_RETURNING_MINIMAL: &str = r#"
    pr.id, pr.route_code AS code, pr.route_name AS name, pr.description, pr.version, pr.status,
    pr.total_time_minutes, pr.created_at, pr.updated_at,
    0::bigint AS process_count, pr.total_time_minutes AS steps_total_minutes
"#;

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/process-routes",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "mes"
)]
#[allow(clippy::as_conversions)]
pub async fn list_process_routes(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListProcessRoutesQuery>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

    // 分页必须收紧：page=0 会让 OFFSET 变成负数（PG 直接报错 500），
    // page_size 不设上限等于允许一次拉走全表。
    let page = query.page.unwrap_or(1).clamp(1, i32::MAX) as i64;
    let page_size = query.page_size.unwrap_or(10).clamp(1, 200) as i64;
    let offset = (page - 1) * page_size;

    let tenant_uuid = get_tenant_id(&claims);
    let tenant_scope_missing = tenant_uuid.is_nil();

    let status = normalize_optional_text(query.status);
    let search = normalize_optional_text(query.search).map(|s| format!("%{}%", s));

    // 缓存键必须与查询条件逐项一致：租户用解析后的 Uuid 表示，
    // 缺租户上下文时既不读也不写缓存，避免不同无租户调用方共用同一条 "default" 结果。
    let cache_key = if tenant_scope_missing {
        None
    } else {
        Some(format!(
            "mes:process_route:list:{}:page:{}:page_size:{}:search:{}:status:{}",
            tenant_uuid,
            page,
            page_size,
            search.as_deref().unwrap_or("none"),
            status.as_deref().unwrap_or("all")
        ))
    };

    if let Some(cache_key) = cache_key.as_deref() {
        if let Some(cached) = state.dict_cache.get(cache_key).await {
            record_cache_hit("mes", "process_route", "list");
            tracing::debug!(
                event_type = "cache_hit",
                service = "mes",
                entity = "process_route",
                operation = "list",
                tenant_id = %tenant_uuid,
                cache_key = %cache_key,
                "工艺路线列表缓存命中"
            );
            return ApiResponse::success(cached, "获取工艺路线列表成功");
        }
        // 缓存未命中，记录指标
        record_cache_miss("mes", "process_route", "list");
    }

    // 固定占位符：$1 tenant、$2 status、$3 search（两列共用）、$4/$5 LIMIT/OFFSET。
    macro_rules! pr_where {
        () => {
            " WHERE pr.deleted_at IS NULL \
             AND pr.tenant_id = $1::uuid \
             AND ($2::text IS NULL OR pr.status = $2::text) \
             AND ($3::text IS NULL OR pr.route_code ILIKE $3::text OR pr.route_name ILIKE $3::text)"
        };
    }

    // 租户作用域读：process_routes 受 RLS 保护，裸 pool 无 app.tenant_id GUC 会返回 0 行。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取工艺路线列表失败");
        }
    };

    let count_sql = format!("SELECT COUNT(*) FROM mes.process_routes pr{}", pr_where!());

    let count_query = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_sql.as_str()))
        .bind(tenant_uuid)
        .bind(status.as_deref())
        .bind(search.as_deref());

    let total: i64 = match count_query.fetch_one(&mut scope).await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count process routes: {}", e);
            return ApiResponse::server_error("获取工艺路线列表失败");
        }
    };

    let fetch_sql = format!(
        "SELECT {} FROM mes.process_routes pr{} ORDER BY pr.created_at DESC LIMIT $4 OFFSET $5",
        ROUTE_SELECT_COLUMNS,
        pr_where!()
    );

    let fetch_query = sqlx::query_as::<_, ProcessRouteRow>(sqlx::AssertSqlSafe(fetch_sql.as_str()))
        .bind(tenant_uuid)
        .bind(status.as_deref())
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset);

    let rows = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch process routes: {}", e);
            return ApiResponse::server_error("获取工艺路线列表失败");
        }
    };

    let routes: Vec<ProcessRouteResponse> = rows
        .into_iter()
        .map(ProcessRouteRow::into_response)
        .collect();

    let response_data = serde_json::json!({
        "routes": routes,
        "total": total,
        "page": page,
        "page_size": page_size,
    });

    // 写入缓存（仅在有租户上下文时）
    if let Some(cache_key) = cache_key.as_deref() {
        state
            .dict_cache
            .set(cache_key.to_string(), response_data.clone())
            .await;
        record_cache_set("mes", "process_route", "list");
        tracing::debug!(
            event_type = "cache_set",
            service = "mes",
            entity = "process_route",
            operation = "list",
            tenant_id = %tenant_uuid,
            cache_key = %cache_key,
            "工艺路线列表缓存写入"
        );
    }

    ApiResponse::success(response_data, "获取工艺路线列表成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/process-routes/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "mes"
)]
pub async fn get_process_route(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<ProcessRouteResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺路线ID");
        }
    };

    let tenant_uuid = get_tenant_id(&claims);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取工艺路线失败");
        }
    };

    // 显式带 tenant 与 deleted_at：不依赖 RLS 兜底，也不把已软删的路线当成「存在」。
    let sql = format!(
        "SELECT {} FROM mes.process_routes pr \
         WHERE pr.id = $1 AND pr.tenant_id = $2::uuid AND pr.deleted_at IS NULL",
        ROUTE_SELECT_COLUMNS
    );

    let result = sqlx::query_as::<_, ProcessRouteRow>(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(uuid)
        .bind(tenant_uuid)
        .fetch_optional(&mut scope)
        .await;

    match result {
        Ok(Some(row)) => ApiResponse::success(row.into_response(), "获取工艺路线成功"),
        Ok(None) => ApiResponse::not_found("工艺路线不存在"),
        Err(e) => {
            tracing::error!("Failed to get process route: {}", e);
            ApiResponse::server_error("获取工艺路线失败")
        }
    }
}

/// f64 → numeric 转换。NaN / 无穷 / 负数一律拒绝（返回 None 由调用方回 400），
/// 不再用 `.to_string().parse().ok()` 把坏值静默丢成 NULL。
fn f64_to_non_negative_decimal(value: f64) -> Option<BigDecimal> {
    if !value.is_finite() || value < 0.0 {
        return None;
    }
    value.to_string().parse::<BigDecimal>().ok()
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    post,
    path = "/api/mes/process-routes",
    tag = "mes",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn create_process_route(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateProcessRouteRequest>,
) -> ApiResponse<ProcessRouteResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    let code = body.code.trim().to_string();
    if code.is_empty() {
        return ApiResponse::bad_request("工艺路线编码不能为空");
    }
    if code.chars().count() > 100 {
        return ApiResponse::bad_request("工艺路线编码长度不能超过 100 个字符");
    }
    let name = body.name.trim().to_string();
    if name.is_empty() {
        return ApiResponse::bad_request("工艺路线名称不能为空");
    }
    if name.chars().count() > 255 {
        return ApiResponse::bad_request("工艺路线名称长度不能超过 255 个字符");
    }
    let description = normalize_optional_text(body.description);
    let version = match normalize_optional_text(body.version) {
        Some(v) if v.chars().count() > 20 => {
            return ApiResponse::bad_request("版本号长度不能超过 20 个字符");
        }
        other => other,
    };
    let total_time_minutes = match body.estimated_time_minutes {
        None => None,
        Some(v) => match f64_to_non_negative_decimal(v) {
            Some(d) => Some(d),
            None => return ApiResponse::bad_request("预计工时必须是非负有限数值"),
        },
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("创建工艺路线失败");
        }
    };

    // 创建失败的真因是 organization_id NOT NULL 且无 DEFAULT（20261007000013），
    // 口径与 mes 其他写路径一致取 tenant_id。status 不显式写：列 DEFAULT 是 'active'，
    // 库里也没有 CHECK 约束（`ck_process_routes_status_sc` 已在 20261202000009 撤掉），
    // 让默认值生效，避免把历史行的 `active` 与新建行的另一个值分成两套词表。
    let sql = format!(
        "INSERT INTO mes.process_routes AS pr \
         (route_code, route_name, description, version, total_time_minutes, tenant_id, organization_id) \
         VALUES ($1, $2, $3, COALESCE($4, '1.0'), $5, $6, $6) \
         RETURNING {}",
        ROUTE_RETURNING_MINIMAL
    );

    let result = sqlx::query_as::<_, ProcessRouteRow>(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(&code)
        .bind(&name)
        .bind(description)
        .bind(version)
        .bind(total_time_minutes)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await;

    match result {
        Ok(row) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺路线事务失败: {}", e);
                return ApiResponse::server_error("创建工艺路线失败");
            }
            // 失效列表缓存（创建后列表数据可能变化）
            state.dict_cache.clear_l1();

            // 发布缓存失效事件，通知其他服务失效相关缓存
            if let Some(ref publisher) = state.event_publisher {
                let publisher = publisher.clone();
                tokio::spawn(async move {
                    if let Err(e) = publisher
                        .publish_cache_invalidated(
                            "mes:process_route:*",
                            "pattern",
                            Some("process_route_created"),
                        )
                        .await
                    {
                        tracing::warn!("发布缓存失效事件失败: {}", e);
                    }
                });
            }

            ApiResponse::success(row.into_response(), "创建工艺路线成功")
        }
        Err(e) => {
            tracing::error!("Failed to create process route: {}", e);
            ApiResponse::server_error("创建工艺路线失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    put,
    path = "/api/mes/process-routes/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    tag = "mes",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn update_process_route(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<UpdateProcessRouteRequest>,
) -> ApiResponse<ProcessRouteResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺路线ID");
        }
    };

    // 传了 name 就必须是有效名称：COALESCE 挡不住空串，会把名称清空。
    let name = match body.name {
        None => None,
        Some(raw) => {
            let trimmed = raw.trim().to_string();
            if trimmed.is_empty() {
                return ApiResponse::bad_request("工艺路线名称不能为空");
            }
            if trimmed.chars().count() > 255 {
                return ApiResponse::bad_request("工艺路线名称长度不能超过 255 个字符");
            }
            Some(trimmed)
        }
    };
    let description = normalize_optional_text(body.description);
    let version = match normalize_optional_text(body.version) {
        Some(v) if v.chars().count() > 20 => {
            return ApiResponse::bad_request("版本号长度不能超过 20 个字符");
        }
        other => other,
    };
    let status = match normalize_optional_text(body.status) {
        None => None,
        Some(s) => {
            if !is_valid_route_status_shape(&s) {
                return ApiResponse::bad_request(&format!(
                    "无效的工艺路线状态：{}，只允许小写字母/数字/下划线且不超过 20 字符",
                    s
                ));
            }
            Some(s)
        }
    };
    let total_time_minutes = match body.estimated_time_minutes {
        None => None,
        Some(v) => match f64_to_non_negative_decimal(v) {
            Some(d) => Some(d),
            None => return ApiResponse::bad_request("预计工时必须是非负有限数值"),
        },
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("更新工艺路线失败");
        }
    };

    // version / total_time_minutes 原本被静默丢弃，这里补上写入路径；
    // WHERE 增加 deleted_at IS NULL，避免把已软删的路线改活。
    let update_result = sqlx::query_scalar::<_, Uuid>(
        "UPDATE mes.process_routes AS pr \
         SET route_name = COALESCE($1, pr.route_name), \
             description = COALESCE($2, pr.description), \
             version = COALESCE($3, pr.version), \
             total_time_minutes = COALESCE($4, pr.total_time_minutes), \
             status = COALESCE($5, pr.status), \
             updated_at = NOW() \
         WHERE pr.id = $6 AND pr.tenant_id = $7::uuid AND pr.deleted_at IS NULL \
         RETURNING pr.id",
    )
    .bind(name)
    .bind(description)
    .bind(version)
    .bind(total_time_minutes)
    .bind(status)
    .bind(uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let updated_id = match update_result {
        Ok(Some(id)) => id,
        Ok(None) => return ApiResponse::not_found("工艺路线不存在"),
        Err(e) => {
            tracing::error!("Failed to update process route: {}", e);
            return ApiResponse::server_error("更新工艺路线失败");
        }
    };

    // 单独回读聚合列（process_count / steps_total），避免在 UPDATE ... RETURNING 里嵌套子查询。
    let select_sql = format!(
        "SELECT {} FROM mes.process_routes pr \
         WHERE pr.id = $1 AND pr.tenant_id = $2::uuid AND pr.deleted_at IS NULL",
        ROUTE_SELECT_COLUMNS
    );

    let result = sqlx::query_as::<_, ProcessRouteRow>(sqlx::AssertSqlSafe(select_sql.as_str()))
        .bind(updated_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await;

    match result {
        Ok(row) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺路线事务失败: {}", e);
                return ApiResponse::server_error("更新工艺路线失败");
            }
            // 失效列表缓存（更新后列表数据可能变化）
            state.dict_cache.clear_l1();

            // 发布缓存失效事件，通知其他服务失效相关缓存
            if let Some(ref publisher) = state.event_publisher {
                let publisher = publisher.clone();
                tokio::spawn(async move {
                    if let Err(e) = publisher
                        .publish_cache_invalidated(
                            "mes:process_route:*",
                            "pattern",
                            Some("process_route_updated"),
                        )
                        .await
                    {
                        tracing::warn!("发布缓存失效事件失败: {}", e);
                    }
                });
            }

            ApiResponse::success(row.into_response(), "更新工艺路线成功")
        }
        Err(e) => {
            tracing::error!("Failed to reload process route: {}", e);
            ApiResponse::server_error("更新工艺路线失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    delete,
    path = "/api/mes/process-routes/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    tag = "mes",
    responses(
        (status = 200, description = "OK"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn delete_process_route(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺路线ID");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("删除工艺路线失败");
        }
    };

    // 先级联软删步骤：否则路线删除后 process_route_steps 仍保留，
    // 步骤接口会继续返回孤儿数据（本模块按 deleted_at 过滤，不做物理删除）。
    let step_result = sqlx::query(
        "UPDATE mes.process_route_steps SET deleted_at = NOW(), updated_at = NOW() \
         WHERE route_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(uuid)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    if let Err(e) = step_result {
        tracing::error!("Failed to soft delete route steps: {}", e);
        return ApiResponse::server_error("删除工艺路线失败");
    }

    let result = sqlx::query(
        "UPDATE mes.process_routes SET deleted_at = NOW(), updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(uuid)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    match result {
        // 0 行 = 路线不存在 / 已删除 / 不属于当前租户，不能回「删除成功」。
        Ok(outcome) if outcome.rows_affected() == 0 => ApiResponse::not_found("工艺路线不存在"),
        Ok(_) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺路线事务失败: {}", e);
                return ApiResponse::server_error("删除工艺路线失败");
            }
            // 失效列表缓存（删除后列表数据可能变化）
            state.dict_cache.clear_l1();

            // 发布缓存失效事件，通知其他服务失效相关缓存
            if let Some(ref publisher) = state.event_publisher {
                let publisher = publisher.clone();
                tokio::spawn(async move {
                    if let Err(e) = publisher
                        .publish_cache_invalidated(
                            "mes:process_route:*",
                            "pattern",
                            Some("process_route_deleted"),
                        )
                        .await
                    {
                        tracing::warn!("发布缓存失效事件失败: {}", e);
                    }
                });
            }

            ApiResponse::success(id, "删除工艺路线成功")
        }
        Err(e) => {
            tracing::error!("Failed to delete process route: {}", e);
            ApiResponse::server_error("删除工艺路线失败")
        }
    }
}

/// 工艺路线步骤读模型。`process_*` / `work_station_*` 来自 LEFT JOIN，
/// 必须是 Option，否则工序被软删或未指派工位时整页解码失败。
#[derive(sqlx::FromRow)]
struct ProcessRouteStepRow {
    id: Uuid,
    route_id: Uuid,
    process_id: Uuid,
    process_name: Option<String>,
    process_code: Option<String>,
    sequence: i32,
    estimated_time_minutes: Option<BigDecimal>,
    work_station_id: Option<Uuid>,
    work_station_name: Option<String>,
    created_at: DateTime<Utc>,
}

impl ProcessRouteStepRow {
    fn into_response(self) -> ProcessRouteStepResponse {
        ProcessRouteStepResponse {
            id: self.id.to_string(),
            route_id: self.route_id.to_string(),
            process_id: self.process_id.to_string(),
            // 工序被软删/跨租户时名称为空串，前端按空展示，不再 500。
            process_name: self.process_name.unwrap_or_default(),
            process_code: self.process_code.unwrap_or_default(),
            sequence: self.sequence,
            estimated_time_minutes: big_decimal_to_f64_opt(self.estimated_time_minutes),
            work_station_id: self.work_station_id.map(|u| u.to_string()),
            work_station_name: self.work_station_name,
            // 步骤表没有 description 列，字段为前端契约兼容保留，恒为 None。
            description: None,
            created_at: self.created_at,
        }
    }
}

/// 步骤 SELECT 列 + JOIN：JOIN 条件带 deleted_at，避免把已删工序/工位的属性带出来。
const ROUTE_STEP_SELECT: &str = r#"
    prs.id, prs.route_id, prs.process_id, prs.sequence, prs.estimated_time_minutes,
    prs.created_at,
    pp.process_name AS process_name, pp.process_code AS process_code,
    pp.work_station_id AS work_station_id, ws.station_name AS work_station_name
"#;

const ROUTE_STEP_FROM: &str = r#"
    FROM mes.process_route_steps prs
    LEFT JOIN mes.production_processes pp
           ON prs.process_id = pp.id AND pp.deleted_at IS NULL
    LEFT JOIN mes.work_stations ws
           ON pp.work_station_id = ws.id AND ws.deleted_at IS NULL
"#;

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/process-routes/{id}/steps",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "mes"
)]
pub async fn get_route_steps(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

    let route_uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺路线ID");
        }
    };

    let tenant_uuid = get_tenant_id(&claims);

    // 租户作用域读：process_route_steps 受 RLS 保护，裸 pool 会返回 0 行。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取工艺路线步骤失败");
        }
    };

    let sql = format!(
        "SELECT {} {} WHERE prs.route_id = $1 AND prs.tenant_id = $2::uuid \
         AND prs.deleted_at IS NULL ORDER BY prs.sequence ASC",
        ROUTE_STEP_SELECT, ROUTE_STEP_FROM
    );

    let result = sqlx::query_as::<_, ProcessRouteStepRow>(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(route_uuid)
        .bind(tenant_uuid)
        .fetch_all(&mut scope)
        .await;

    match result {
        Ok(steps) => {
            let step_responses: Vec<ProcessRouteStepResponse> = steps
                .into_iter()
                .map(ProcessRouteStepRow::into_response)
                .collect();

            ApiResponse::success(
                serde_json::json!({ "steps": step_responses }),
                "获取工艺路线步骤成功",
            )
        }
        Err(e) => {
            tracing::error!("Failed to get route steps: {}", e);
            ApiResponse::server_error("获取工艺路线步骤失败")
        }
    }
}

/// 工序主数据查询结果：新增/更新步骤时用于回填名称并校验工序归属。
#[derive(sqlx::FromRow)]
struct ProcessLookupRow {
    process_name: String,
    process_code: String,
    work_station_id: Option<Uuid>,
    work_station_name: Option<String>,
}

/// 步骤 INSERT/UPDATE 的 RETURNING 行（不含 JOIN 出来的工序/工位信息）。
#[derive(sqlx::FromRow)]
struct ProcessRouteStepWriteRow {
    id: Uuid,
    route_id: Uuid,
    process_id: Uuid,
    sequence: i32,
    estimated_time_minutes: Option<BigDecimal>,
    created_at: DateTime<Utc>,
}

const PROCESS_LOOKUP_SQL: &str = r#"
    SELECT pp.process_name, pp.process_code, pp.work_station_id,
           ws.station_name AS work_station_name
    FROM mes.production_processes pp
    LEFT JOIN mes.work_stations ws
           ON pp.work_station_id = ws.id AND ws.deleted_at IS NULL
    WHERE pp.id = $1 AND pp.tenant_id = $2::uuid AND pp.deleted_at IS NULL
"#;

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    post,
    path = "/api/mes/process-routes/{id}/steps",
    params(
("id" = String, Path, description = "id")
    ),
    tag = "mes",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn add_route_step(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<AddProcessRouteStepRequest>,
) -> ApiResponse<ProcessRouteStepResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    let route_uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺路线ID");
        }
    };

    let process_uuid = match Uuid::parse_str(&body.process_id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工序ID");
        }
    };

    if body.sequence < 1 {
        return ApiResponse::bad_request("工序顺序必须为大于 0 的整数");
    }

    // 步骤表没有 description / work_station_id 列：这两个入参目前无处落库。
    // 显式记录告警而不是静默丢弃，避免前端以为保存成功。
    if body.work_station_id.is_some() {
        tracing::warn!(
            route_id = %route_uuid,
            "process_route_steps 无 work_station_id 列，请求中的 work_station_id 未落库（工位以工序主数据为准）"
        );
    }
    if body.description.is_some() {
        tracing::warn!(
            route_id = %route_uuid,
            "process_route_steps 无 description 列，请求中的 description 未落库"
        );
    }

    let estimated_time_minutes = match body.estimated_time_minutes {
        None => None,
        Some(v) => match f64_to_non_negative_decimal(v) {
            Some(d) => Some(d),
            None => return ApiResponse::bad_request("预计工时必须是非负有限数值"),
        },
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("添加工艺路线步骤失败");
        }
    };

    // 路线必须存在且属于当前租户，否则会往其他租户/已软删的路线挂步骤。
    let route_exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM mes.process_routes \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL)",
    )
    .bind(route_uuid)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    match route_exists {
        Ok(true) => {}
        Ok(false) => return ApiResponse::not_found("工艺路线不存在"),
        Err(e) => {
            tracing::error!("Failed to check route existence: {}", e);
            return ApiResponse::server_error("添加工艺路线步骤失败");
        }
    }

    let process = sqlx::query_as::<_, ProcessLookupRow>(PROCESS_LOOKUP_SQL)
        .bind(process_uuid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;

    let process = match process {
        Ok(Some(p)) => p,
        Ok(None) => return ApiResponse::bad_request("工序不存在或不属于当前租户"),
        Err(e) => {
            tracing::error!("Failed to load process: {}", e);
            return ApiResponse::server_error("添加工艺路线步骤失败");
        }
    };

    // organization_id：NOT NULL 且无 DEFAULT（20261007000013），口径与 mes 其他写路径一致取 tenant_id。
    // status 不显式写：列 DEFAULT 'active'，库里的 ck_process_route_steps_status_sc 已在
    // 20261202000009 撤掉，交给默认值与 status-catalog。
    let result = sqlx::query_as::<_, ProcessRouteStepWriteRow>(
        "INSERT INTO mes.process_route_steps \
         (route_id, process_id, sequence, estimated_time_minutes, tenant_id, organization_id) \
         VALUES ($1, $2, $3, $4, $5, $5) \
         RETURNING id, route_id, process_id, sequence, estimated_time_minutes, created_at",
    )
    .bind(route_uuid)
    .bind(process_uuid)
    .bind(body.sequence)
    .bind(estimated_time_minutes)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(s) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺路线步骤事务失败: {}", e);
                return ApiResponse::server_error("添加工艺路线步骤失败");
            }

            ApiResponse::success(
                ProcessRouteStepResponse {
                    id: s.id.to_string(),
                    route_id: s.route_id.to_string(),
                    process_id: s.process_id.to_string(),
                    process_name: process.process_name,
                    process_code: process.process_code,
                    sequence: s.sequence,
                    estimated_time_minutes: big_decimal_to_f64_opt(s.estimated_time_minutes),
                    work_station_id: process.work_station_id.map(|u| u.to_string()),
                    work_station_name: process.work_station_name,
                    description: None,
                    created_at: s.created_at,
                },
                "添加工艺路线步骤成功",
            )
        }
        Err(e) => {
            tracing::error!("Failed to add route step: {}", e);
            ApiResponse::server_error("添加工艺路线步骤失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/process-routes/{id}/steps/{step_id}",
    params(
("id" = String, Path, description = "id"),
("step_id" = String, Path, description = "step_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "mes"
)]
pub async fn update_route_step(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((id, step_id)): Path<(String, String)>,
    Json(body): Json<UpdateProcessRouteStepRequest>,
) -> ApiResponse<ProcessRouteStepResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    // 路径里的路线 ID 必须参与定位：只用 step_id 会让 /routes/A/steps/X 改到路线 B 的步骤 X。
    let route_uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺路线ID");
        }
    };

    let step_uuid = match Uuid::parse_str(&step_id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的步骤ID");
        }
    };

    if let Some(sequence) = body.sequence {
        if sequence < 1 {
            return ApiResponse::bad_request("工序顺序必须为大于 0 的整数");
        }
    }

    if body.work_station_id.is_some() {
        tracing::warn!(
            step_id = %step_uuid,
            "process_route_steps 无 work_station_id 列，请求中的 work_station_id 未落库（工位以工序主数据为准）"
        );
    }
    if body.description.is_some() {
        tracing::warn!(
            step_id = %step_uuid,
            "process_route_steps 无 description 列，请求中的 description 未落库"
        );
    }

    let estimated_time_minutes = match body.estimated_time_minutes {
        None => None,
        Some(v) => match f64_to_non_negative_decimal(v) {
            Some(d) => Some(d),
            None => return ApiResponse::bad_request("预计工时必须是非负有限数值"),
        },
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("更新工艺路线步骤失败");
        }
    };

    let result = sqlx::query_as::<_, ProcessRouteStepWriteRow>(
        "UPDATE mes.process_route_steps \
         SET sequence = COALESCE($1, sequence), \
             estimated_time_minutes = COALESCE($2, estimated_time_minutes), \
             updated_at = NOW() \
         WHERE id = $3 AND route_id = $4 AND tenant_id = $5::uuid AND deleted_at IS NULL \
         RETURNING id, route_id, process_id, sequence, estimated_time_minutes, created_at",
    )
    .bind(body.sequence)
    .bind(estimated_time_minutes)
    .bind(step_uuid)
    .bind(route_uuid)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(s) => {
            let process = sqlx::query_as::<_, ProcessLookupRow>(PROCESS_LOOKUP_SQL)
                .bind(s.process_id)
                .bind(tenant_id)
                .fetch_optional(&mut scope)
                .await;

            let process = match process {
                Ok(p) => p,
                Err(e) => {
                    tracing::error!("Failed to load process: {}", e);
                    return ApiResponse::server_error("更新工艺路线步骤失败");
                }
            };

            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺路线步骤事务失败: {}", e);
                return ApiResponse::server_error("更新工艺路线步骤失败");
            }

            ApiResponse::success(
                ProcessRouteStepResponse {
                    id: s.id.to_string(),
                    route_id: s.route_id.to_string(),
                    process_id: s.process_id.to_string(),
                    // 工序已被软删/跨租户时为 None：名称留空串，其余信息照常返回。
                    process_name: process
                        .as_ref()
                        .map(|p| p.process_name.clone())
                        .unwrap_or_default(),
                    process_code: process
                        .as_ref()
                        .map(|p| p.process_code.clone())
                        .unwrap_or_default(),
                    sequence: s.sequence,
                    estimated_time_minutes: big_decimal_to_f64_opt(s.estimated_time_minutes),
                    work_station_id: process
                        .as_ref()
                        .and_then(|p| p.work_station_id)
                        .map(|u| u.to_string()),
                    work_station_name: process.and_then(|p| p.work_station_name),
                    description: None,
                    created_at: s.created_at,
                },
                "更新工艺路线步骤成功",
            )
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("工艺路线步骤不存在"),
        Err(e) => {
            tracing::error!("Failed to update route step: {}", e);
            ApiResponse::server_error("更新工艺路线步骤失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    delete,
    path = "/api/mes/process-routes/{id}/steps/{step_id}",
    params(
("id" = String, Path, description = "id"),
("step_id" = String, Path, description = "step_id")
    ),
    tag = "mes",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn remove_route_step(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((id, step_id)): Path<(String, String)>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    let route_uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺路线ID");
        }
    };

    let step_uuid = match Uuid::parse_str(&step_id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的步骤ID");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("删除工艺路线步骤失败");
        }
    };

    // 原实现是 `DELETE ... WHERE id = $1`：无租户、无 route_id 校验、不看影响行数，
    // 任何登录用户都能按步骤 ID 硬删其他租户的行。改为按 (id, route_id, tenant) 软删。
    let result = sqlx::query(
        "UPDATE mes.process_route_steps SET deleted_at = NOW(), updated_at = NOW() \
         WHERE id = $1 AND route_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL",
    )
    .bind(step_uuid)
    .bind(route_uuid)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    match result {
        Ok(outcome) if outcome.rows_affected() == 0 => ApiResponse::not_found("工艺路线步骤不存在"),
        Ok(_) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺路线步骤事务失败: {}", e);
                return ApiResponse::server_error("删除工艺路线步骤失败");
            }
            ApiResponse::success(step_id, "删除工艺路线步骤成功")
        }
        Err(e) => {
            tracing::error!("Failed to remove route step: {}", e);
            ApiResponse::server_error("删除工艺路线步骤失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/process-routes/{id}/steps/reorder",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 500, description = "Internal server error")
    ),
    tag = "mes"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn reorder_route_steps(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<ReorderStepsRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    let route_uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺路线ID");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    // 先完成全部入参校验（任一非法即 400，此时零写入），避免「部分步骤已写入后再报错」。
    let mut step_ids = Vec::with_capacity(body.step_ids.len());
    for step_id in &body.step_ids {
        match Uuid::parse_str(step_id) {
            Ok(u) => step_ids.push(u),
            Err(_) => return ApiResponse::bad_request("无效的步骤ID"),
        }
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut tx = match state.db.scope_with(txn).await {
        Ok(tx) => tx,
        Err(e) => {
            tracing::error!("Failed to begin transaction: {}", e);
            return ApiResponse::server_error("重排序工艺路线步骤失败");
        }
    };

    // 只允许对「该路线现有步骤」整体重排：少传/多传/重复都会留下无法解释的 sequence。
    let requested: HashSet<Uuid> = step_ids.iter().copied().collect();
    if requested.len() != step_ids.len() {
        return ApiResponse::bad_request("步骤ID列表存在重复项");
    }

    let existing = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM mes.process_route_steps \
         WHERE route_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(route_uuid)
    .bind(tenant_id)
    .fetch_all(&mut tx)
    .await;

    let existing = match existing {
        Ok(ids) => ids,
        Err(e) => {
            tracing::error!("Failed to load existing route steps: {}", e);
            return ApiResponse::server_error("重排序工艺路线步骤失败");
        }
    };

    let current: HashSet<Uuid> = existing.into_iter().collect();
    if requested != current {
        return ApiResponse::bad_request("步骤ID集合与该工艺路线现有步骤不一致，请刷新后重试");
    }

    let mut write_error: Option<sqlx::Error> = None;
    for (idx, step_uuid) in step_ids.iter().enumerate() {
        match sqlx::query(
            r#"
            UPDATE mes.process_route_steps
            SET sequence = $1
            WHERE id = $2 AND route_id = $3 AND tenant_id = $4::uuid
            "#,
        )
        .bind((idx + 1) as i32)
        .bind(step_uuid)
        .bind(route_uuid)
        .bind(tenant_id)
        .execute(&mut tx)
        .await
        {
            Ok(_) => {}
            Err(e) => {
                write_error = Some(e);
                break;
            }
        }
    }
    if let Some(e) = write_error {
        // 写入失败返回 500：事务归属 tenant_middleware，非 2xx 由其 finalizer 统一回滚，
        // 已写入的步骤不会落库（handler 持有的 ScopedTxn 无法自行回滚）。
        tracing::error!("Failed to reorder step: {}", e);
        return ApiResponse::server_error("重排序工艺路线步骤失败");
    }

    if let Err(e) = tx.commit().await {
        tracing::error!("Failed to commit transaction: {}", e);
        return ApiResponse::server_error("重排序工艺路线步骤失败");
    }

    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取重排序后的步骤失败");
        }
    };

    let reload_sql = format!(
        "SELECT {} {} WHERE prs.route_id = $1 AND prs.tenant_id = $2::uuid \
         AND prs.deleted_at IS NULL ORDER BY prs.sequence ASC",
        ROUTE_STEP_SELECT, ROUTE_STEP_FROM
    );

    let result = sqlx::query_as::<_, ProcessRouteStepRow>(sqlx::AssertSqlSafe(reload_sql.as_str()))
        .bind(route_uuid)
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await;

    match result {
        Ok(steps) => {
            let step_responses: Vec<ProcessRouteStepResponse> = steps
                .into_iter()
                .map(ProcessRouteStepRow::into_response)
                .collect();

            ApiResponse::success(
                serde_json::json!({ "steps": step_responses }),
                "重排序工艺路线步骤成功",
            )
        }
        Err(e) => {
            tracing::error!("Failed to fetch reordered steps: {}", e);
            ApiResponse::server_error("获取重排序后的步骤失败")
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn big_decimal_to_f64_some() {
        let bd: BigDecimal = "12.5".parse().unwrap();
        assert_eq!(big_decimal_to_f64_opt(Some(bd)), Some(12.5));
    }

    #[test]
    fn big_decimal_to_f64_none() {
        assert_eq!(big_decimal_to_f64_opt(None), None);
    }

    #[test]
    fn route_status_shape_validation() {
        // 库里已无 ck_*_status_sc 约束（20261202000009 撤掉），这里只校验形状：
        // 小写字母开头、仅小写/数字/下划线、长度 ≤ 20（列类型 varchar(20)）。
        assert!(is_valid_route_status_shape("active"));
        assert!(is_valid_route_status_shape("in_progress"));
        assert!(is_valid_route_status_shape("pending"));
        assert!(!is_valid_route_status_shape(""));
        assert!(!is_valid_route_status_shape("Active"));
        assert!(!is_valid_route_status_shape("in progress"));
        assert!(!is_valid_route_status_shape("1active"));
        assert!(!is_valid_route_status_shape(&"a".repeat(21)));
    }

    #[test]
    fn f64_to_decimal_rejects_invalid() {
        assert!(f64_to_non_negative_decimal(f64::NAN).is_none());
        assert!(f64_to_non_negative_decimal(f64::INFINITY).is_none());
        assert!(f64_to_non_negative_decimal(-1.0).is_none());
        assert_eq!(
            f64_to_non_negative_decimal(12.5).map(|d| d.to_string()),
            Some("12.5".to_string())
        );
    }

    #[test]
    fn normalize_optional_text_drops_blank() {
        assert_eq!(normalize_optional_text(Some("  ".to_string())), None);
        assert_eq!(
            normalize_optional_text(Some("  a b ".to_string())),
            Some("a b".to_string())
        );
    }
}
