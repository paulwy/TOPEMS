use axum::{
    extract::Extension,
    extract::Path,
    extract::Query,
    extract::State,
    http::HeaderMap,
    routing::{delete, get},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::get_tenant_id_from_claims as get_tenant_id;
use topems_shared_auth::middleware::require_tenant;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use utoipa::ToSchema;

use crate::modules::team_status::{TeamMemberStatus, TeamStatus};
use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_core::response::ApiResponse;

/// 读路径的租户断言：`get_tenant_id` 在超管无默认租户时返回 nil，
/// 直接拿去过滤会得到「查询恒空 → 404 班组不存在」，把配置问题伪装成业务不存在。
fn require_read_tenant<T>(claims: &Claims) -> Result<Uuid, ApiResponse<T>> {
    let tenant_id = get_tenant_id(claims);
    if tenant_id.is_nil() {
        return Err(ApiResponse::error(400, "缺少租户上下文"));
    }
    Ok(tenant_id)
}

/// 可选 UUID 入参：空串/None 视为「未设置」，非法非空串必须报错，
/// 不能静默丢弃（否则用户以为关联了工位/负责人，实际写进去的是 NULL）。
fn parse_optional_uuid(field: &str, raw: Option<&str>) -> Result<Option<Uuid>, String> {
    match raw.map(str::trim) {
        None | Some("") => Ok(None),
        Some(value) => Uuid::parse_str(value)
            .map(Some)
            .map_err(|_| format!("{field}不是合法的 UUID")),
    }
}

/// 必填文本：trim 后不得为空，且不得超过列宽（超宽会以 22001 冒成 500）。
fn require_text(field: &str, raw: &str, max_len: usize) -> Result<String, String> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(format!("{field}不能为空"));
    }
    if value.chars().count() > max_len {
        return Err(format!("{field}长度不能超过 {max_len} 个字符"));
    }
    Ok(value.to_string())
}

/// 可选文本：trim 后为空按 None 处理，超宽 400。
fn optional_text(field: &str, raw: Option<&str>, max_len: usize) -> Result<Option<String>, String> {
    match raw.map(str::trim) {
        None | Some("") => Ok(None),
        Some(value) => {
            if value.chars().count() > max_len {
                return Err(format!("{field}长度不能超过 {max_len} 个字符"));
            }
            Ok(Some(value.to_string()))
        }
    }
}

/// 班组/成员状态写入被 `ck_teams_status_sc` / `ck_team_members_status_sc`（9 值业务集）
/// 拒绝时给出可诊断的 409，而不是笼统的 500。
fn describe_check_violation(err: &sqlx::Error, entity: &str) -> Option<String> {
    let db_err = err.as_database_error()?;
    let code = db_err.code()?;
    if code == "23514" {
        return Some(format!(
            "{entity}状态值被数据库约束拒绝（ck_status_sc 只允许 9 个业务状态词，\n\
             而列默认值是 active）：请撤回借用约束 20261202000009 或人工 DROP CONSTRAINT"
        ));
    }
    None
}

#[derive(Debug, sqlx::FromRow)]
struct TeamMemberRow {
    id: Uuid,
    team_id: Uuid,
    employee_id: String,
    employee_name: String,
    employee_code: Option<String>,
    position: Option<String>,
    join_date: Option<DateTime<Utc>>,
    status: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct TeamDetailRow {
    id: Uuid,
    team_code: String,
    team_name: String,
    team_type: Option<String>,
    work_station_id: Option<Uuid>,
    leader_id: Option<Uuid>,
    leader_name: Option<String>,
    member_count: i32,
    status: String,
    description: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    work_station_name: Option<String>,
}

#[derive(Debug, sqlx::FromRow)]
struct TeamRow {
    id: Uuid,
    team_code: String,
    team_name: String,
    team_type: Option<String>,
    work_station_id: Option<Uuid>,
    leader_id: Option<Uuid>,
    leader_name: Option<String>,
    member_count: Option<i32>,
    status: Option<String>,
    description: Option<String>,
    created_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
    work_station_name: Option<String>,
}

/// 工位归属校验/名称回查的公共 SQL 片段（必须带租户与软删过滤）。
const WORK_STATION_JOIN: &str = " LEFT JOIN mes.work_stations ws \
     ON t.work_station_id = ws.id AND ws.tenant_id = $1::uuid AND ws.deleted_at IS NULL";

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/teams", get(list_teams).post(create_team))
        .route(
            "/teams/{id}",
            get(get_team).put(update_team).delete(delete_team),
        )
        .route(
            "/teams/{id}/members",
            get(get_team_members).post(add_team_member),
        )
        .route(
            "/teams/{id}/members/{member_id}",
            delete(remove_team_member),
        )
}

#[derive(Debug, Clone, Deserialize)]
pub struct ListTeamsQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    status: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateTeamRequest {
    pub team_code: String,
    pub team_name: String,
    pub team_type: Option<String>,
    pub work_station_id: Option<String>,
    pub leader_id: Option<String>,
    pub leader_name: Option<String>,
    pub description: Option<String>,
    pub members: Option<Vec<TeamMemberCreateRequest>>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct TeamMemberCreateRequest {
    pub employee_id: String,
    pub employee_name: String,
    pub employee_code: Option<String>,
    pub position: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateTeamRequest {
    pub team_name: Option<String>,
    pub team_type: Option<String>,
    pub work_station_id: Option<String>,
    pub leader_id: Option<String>,
    pub leader_name: Option<String>,
    pub status: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TeamResponse {
    pub id: String,
    pub team_code: String,
    pub team_name: String,
    pub team_type: Option<String>,
    pub work_station_id: Option<String>,
    pub work_station_name: Option<String>,
    pub leader_id: Option<String>,
    pub leader_name: Option<String>,
    pub member_count: i32,
    pub status: String,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ListTeamsResponse {
    pub teams: Vec<TeamResponse>,
    pub total: i64,
    pub page: i32,
    pub page_size: i32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TeamMemberResponse {
    pub id: String,
    pub team_id: String,
    pub employee_id: String,
    pub employee_name: String,
    pub employee_code: Option<String>,
    pub position: Option<String>,
    pub join_date: Option<String>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ListTeamMembersResponse {
    pub members: Vec<TeamMemberResponse>,
}

impl From<TeamMemberRow> for TeamMemberResponse {
    fn from(row: TeamMemberRow) -> Self {
        Self {
            id: row.id.to_string(),
            team_id: row.team_id.to_string(),
            employee_id: row.employee_id,
            employee_name: row.employee_name,
            employee_code: row.employee_code,
            position: row.position,
            join_date: row.join_date.map(|d| d.to_rfc3339()),
            // 成员状态缺失时按在册兜底（列默认 active），不再借用班组状态枚举。
            status: row
                .status
                .unwrap_or_else(|| TeamMemberStatus::DEFAULT.as_db_str().to_string()),
        }
    }
}

impl From<TeamDetailRow> for TeamResponse {
    fn from(row: TeamDetailRow) -> Self {
        Self {
            id: row.id.to_string(),
            team_code: row.team_code,
            team_name: row.team_name,
            team_type: row.team_type,
            work_station_id: row.work_station_id.map(|u| u.to_string()),
            work_station_name: row.work_station_name,
            leader_id: row.leader_id.map(|u| u.to_string()),
            leader_name: row.leader_name,
            member_count: row.member_count,
            status: row.status,
            description: row.description,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

impl From<TeamRow> for TeamResponse {
    fn from(row: TeamRow) -> Self {
        Self {
            id: row.id.to_string(),
            team_code: row.team_code,
            team_name: row.team_name,
            team_type: row.team_type,
            work_station_id: row.work_station_id.map(|u| u.to_string()),
            work_station_name: row.work_station_name,
            leader_id: row.leader_id.map(|u| u.to_string()),
            leader_name: row.leader_name,
            member_count: row.member_count.unwrap_or(0),
            status: row
                .status
                .unwrap_or_else(|| TeamStatus::DEFAULT.as_db_str().to_string()),
            description: row.description,
            created_at: row.created_at.unwrap_or_else(Utc::now),
            updated_at: row.updated_at.unwrap_or_else(Utc::now),
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/teams",
    params(
        ("page" = Option<i32>, Query, description = "页码，默认 1"),
        ("page_size" = Option<i32>, Query, description = "每页数量，默认 10，上限 200"),
        ("search" = Option<String>, Query, description = "班组编码或名称关键词"),
        ("status" = Option<String>, Query, description = "班组状态 active/inactive，all 表示不过滤"),
    ),
    responses(
        (status = 200, description = "班组列表", body = ApiResponse<ListTeamsResponse>),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "服务器内部错误")
    ),
    tag = "mes"
)]
pub async fn list_teams(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListTeamsQuery>,
) -> ApiResponse<ListTeamsResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

    let tenant_uuid = match require_read_tenant(&claims) {
        Ok(t) => t,
        Err(e) => return e,
    };

    // 分页收缩：page=0 会让 OFFSET 变负（PG 报错 500），page_size 无上限等于拉全表。
    let page = query.page.unwrap_or(1).clamp(1, i32::MAX);
    let page_size = query.page_size.unwrap_or(10).clamp(1, 200);
    let offset = i64::from(page - 1) * i64::from(page_size);

    let status: Option<String> = match query.status.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() && !raw.eq_ignore_ascii_case("all") => {
            let Some(status) = TeamStatus::from_db_str(raw) else {
                return ApiResponse::bad_request("无效的班组状态");
            };
            Some(status.as_db_str().to_string())
        }
        _ => None,
    };
    let search: Option<String> = query
        .search
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));

    macro_rules! t_where {
        () => {
            " WHERE t.deleted_at IS NULL \
             AND t.tenant_id = $1::uuid \
             AND ($2::text IS NULL OR t.status = $2::text) \
             AND ($3::text IS NULL OR t.team_code ILIKE $3::text OR t.team_name ILIKE $3::text)"
        };
    }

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
            return ApiResponse::server_error("获取班组列表失败");
        }
    };

    let count_sql = concat!("SELECT COUNT(*) FROM mes.teams t", t_where!());
    let count_result = sqlx::query_scalar::<_, i64>(count_sql)
        .bind(tenant_uuid)
        .bind(status.as_deref())
        .bind(search.as_deref())
        .fetch_one(&mut scope)
        .await;
    let total: i64 = match count_result {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count teams: {}", e);
            return ApiResponse::server_error("获取班组列表失败");
        }
    };

    // 工位名必须在 JOIN 里带租户与软删过滤，否则会拼出其他租户/已删工位的名称。
    let fetch_sql = format!(
        "SELECT t.id, t.team_code, t.team_name, t.team_type, t.work_station_id, \
         t.leader_id, t.leader_name, t.member_count, t.status, t.description, \
         t.created_at, t.updated_at, ws.station_name AS work_station_name \
         FROM mes.teams t{}{} ORDER BY t.created_at DESC LIMIT $4 OFFSET $5",
        WORK_STATION_JOIN,
        t_where!()
    );

    let teams = sqlx::query_as::<_, TeamRow>(sqlx::AssertSqlSafe(fetch_sql.as_str()))
        .bind(tenant_uuid)
        .bind(status.as_deref())
        .bind(search.as_deref())
        .bind(i64::from(page_size))
        .bind(offset)
        .fetch_all(&mut scope)
        .await;

    let teams: Vec<TeamResponse> = match teams {
        Ok(rows) => rows.into_iter().map(TeamResponse::from).collect(),
        Err(e) => {
            tracing::error!("Failed to fetch teams: {}", e);
            return ApiResponse::server_error("获取班组列表失败");
        }
    };

    ApiResponse::success(
        ListTeamsResponse {
            teams,
            total,
            page,
            page_size,
        },
        "获取班组列表成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/teams/{id}",
    params(
        ("id" = Uuid, Path, description = "班组ID")
    ),
    responses(
        (status = 200, description = "班组详情", body = ApiResponse<TeamResponse>),
        (status = 400, description = "缺少租户上下文"),
        (status = 404, description = "班组不存在"),
        (status = 500, description = "服务器内部错误")
    ),
    tag = "mes"
)]
pub async fn get_team(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<TeamResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

    let tenant_id = match require_read_tenant(&claims) {
        Ok(t) => t,
        Err(e) => return e,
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
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取班组失败");
        }
    };

    let sql = format!(
        "SELECT t.id, t.team_code, t.team_name, t.team_type, t.work_station_id, \
         t.leader_id, t.leader_name, t.member_count, t.status, t.description, \
         t.created_at, t.updated_at, ws.station_name AS work_station_name \
         FROM mes.teams t{} WHERE t.id = $2 AND t.deleted_at IS NULL AND t.tenant_id = $1::uuid",
        WORK_STATION_JOIN
    );

    let result = sqlx::query_as::<_, TeamDetailRow>(sqlx::AssertSqlSafe(sql.as_str()))
        .bind(tenant_id)
        .bind(id)
        .fetch_optional(&mut scope)
        .await;

    match result {
        Ok(Some(row)) => ApiResponse::success(TeamResponse::from(row), "获取班组成功"),
        Ok(None) => ApiResponse::not_found("班组不存在"),
        Err(e) => {
            tracing::error!("Failed to fetch team: {}", e);
            ApiResponse::server_error("获取班组失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    post,
    path = "/api/mes/teams",
    tag = "mes",
    request_body = CreateTeamRequest,
    responses(
        (status = 200, description = "班组创建成功", body = ApiResponse<TeamResponse>),
        (status = 400, description = "参数不合法"),
        (status = 409, description = "班组编码重复 / 成员重复 / 状态值被约束拒绝"),
        (status = 500, description = "服务器内部错误"),
    )
)]
pub async fn create_team(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(req): Json<CreateTeamRequest>,
) -> ApiResponse<TeamResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    // teams 是业务表：服务身份缺租户头同样 400，写路径必须有确定租户。
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    // 入参先全部校验，再进事务：避免「一半校验、一半落库」。
    let team_code = match require_text("班组编码", &req.team_code, 100) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let team_name = match require_text("班组名称", &req.team_name, 200) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let team_type = match optional_text("班组类型", req.team_type.as_deref(), 50) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let leader_name = match optional_text("负责人姓名", req.leader_name.as_deref(), 128) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let work_station_id = match parse_optional_uuid("工位ID", req.work_station_id.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let leader_id = match parse_optional_uuid("负责人ID", req.leader_id.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

    // 成员预校验：employee_id 是 varchar(64) 工号，不再强转 UUID（强转失败会写 NULL 撞 NOT NULL）。
    let members = match req.members {
        Some(rows) => {
            let mut checked = Vec::with_capacity(rows.len());
            let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
            for (idx, row) in rows.into_iter().enumerate() {
                let employee_id = match require_text(
                    &format!("第 {} 位成员的员工ID", idx + 1),
                    &row.employee_id,
                    64,
                ) {
                    Ok(v) => v,
                    Err(msg) => return ApiResponse::bad_request(&msg),
                };
                let employee_name = match require_text(
                    &format!("第 {} 位成员的姓名", idx + 1),
                    &row.employee_name,
                    128,
                ) {
                    Ok(v) => v,
                    Err(msg) => return ApiResponse::bad_request(&msg),
                };
                let employee_code = match optional_text(
                    &format!("第 {} 位成员的工号", idx + 1),
                    row.employee_code.as_deref(),
                    64,
                ) {
                    Ok(v) => v,
                    Err(msg) => return ApiResponse::bad_request(&msg),
                };
                let position = match optional_text(
                    &format!("第 {} 位成员的岗位", idx + 1),
                    row.position.as_deref(),
                    128,
                ) {
                    Ok(v) => v,
                    Err(msg) => return ApiResponse::bad_request(&msg),
                };
                if !seen.insert(employee_id.clone()) {
                    return ApiResponse::bad_request(&format!(
                        "第 {} 位成员的员工ID {employee_id} 在同一请求中重复",
                        idx + 1
                    ));
                }
                checked.push((employee_id, employee_name, employee_code, position));
            }
            checked
        }
        None => Vec::new(),
    };

    let now = Utc::now();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to begin scope for create_team: {}", e);
            return ApiResponse::server_error("创建班组失败");
        }
    };

    // 工位归属校验 + 名称回查（同一租户、未软删）。
    let mut work_station_name: Option<String> = None;
    if let Some(station_id) = work_station_id {
        let station = sqlx::query_scalar::<_, String>(
            "SELECT station_name FROM mes.work_stations \
             WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
        )
        .bind(station_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;

        match station {
            Ok(Some(name)) => work_station_name = Some(name),
            Ok(None) => {
                let _ = scope.rollback().await;
                return ApiResponse::bad_request("工位不存在或不属于当前租户");
            }
            Err(e) => {
                tracing::error!("Failed to check work station: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("创建班组失败");
            }
        }
    }

    let result = sqlx::query_as::<_, TeamRow>(
        r#"
        INSERT INTO mes.teams (
            team_code, team_name, team_type, work_station_id,
            leader_id, leader_name, member_count, status, description,
            created_at, updated_at, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, 0, $7, $8, $9, $9, $10)
        RETURNING
            id, team_code, team_name, team_type, work_station_id,
            leader_id, leader_name, member_count, status, description,
            created_at, updated_at,
            NULL::text AS work_station_name
        "#,
    )
    .bind(&team_code)
    .bind(&team_name)
    .bind(team_type.as_deref())
    .bind(work_station_id)
    .bind(leader_id)
    .bind(leader_name.as_deref())
    .bind(TeamStatus::DEFAULT.as_db_str())
    .bind(req.description.as_deref())
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            let _ = scope.rollback().await;
            if let Some(msg) = describe_check_violation(&e, "班组") {
                tracing::warn!("创建班组状态被约束拒绝: {}", e);
                return ApiResponse::conflict(&msg);
            }
            // team_code 上存在 UNIQUE(team_code)（20261114150000 收敛为全局唯一）：
            // 重复编码必须以 409 暴露，不能笼统 500。
            if let Some(db_err) = e.as_database_error() {
                if db_err.is_unique_violation() {
                    tracing::warn!("创建班组编码冲突: {}", e);
                    return ApiResponse::conflict("班组编码已存在（team_code 重复）");
                }
            }
            tracing::error!("Failed to create team: {}", e);
            return ApiResponse::server_error("创建班组失败");
        }
    };

    for (employee_id, employee_name, employee_code, position) in &members {
        let inserted = sqlx::query(
            r#"
            INSERT INTO mes.team_members (
                team_id, employee_id, employee_name, employee_code, position,
                join_date, tenant_id, status
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            "#,
        )
        .bind(result.id)
        .bind(employee_id)
        .bind(employee_name)
        .bind(employee_code.as_deref())
        .bind(position.as_deref())
        .bind(now)
        .bind(tenant_id)
        .bind(TeamMemberStatus::DEFAULT.as_db_str())
        .execute(&mut scope)
        .await;

        if let Err(e) = inserted {
            // 原实现在这里直接 return 不 rollback，已插入的成员会留在未结束的事务里。
            let _ = scope.rollback().await;
            if let Some(msg) = describe_check_violation(&e, "班组成员") {
                tracing::warn!("创建班组成员状态被约束拒绝: {}", e);
                return ApiResponse::conflict(&msg);
            }
            tracing::error!(error = %e, "创建班组成员失败");
            return ApiResponse::server_error("创建班组成员失败");
        }
    }

    // member_count 口径与 add/remove 一致：只统计在册（active）且未软删的成员。
    if !members.is_empty() {
        let count_updated = sqlx::query(
            r#"
            UPDATE mes.teams SET member_count = (
                SELECT COUNT(*) FROM mes.team_members
                WHERE team_id = $1 AND status = $4 AND deleted_at IS NULL
            ), updated_at = $2
            WHERE id = $1 AND tenant_id = $3::uuid
            "#,
        )
        .bind(result.id)
        .bind(now)
        .bind(tenant_id)
        .bind(TeamMemberStatus::DEFAULT.as_db_str())
        .execute(&mut scope)
        .await;

        if let Err(e) = count_updated {
            let _ = scope.rollback().await;
            tracing::error!(error = %e, "回填班组成员数失败");
            return ApiResponse::server_error("创建班组失败");
        }
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit team: {}", e);
        return ApiResponse::server_error("创建班组失败");
    }

    let mut team = TeamResponse::from(result);
    team.work_station_name = work_station_name;
    team.member_count = i32::try_from(members.len()).unwrap_or(i32::MAX);

    ApiResponse::success(team, "班组创建成功")
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    put,
    path = "/api/mes/teams/{id}",
    tag = "mes",
    params(
        ("id" = Uuid, Path, description = "班组ID")
    ),
    request_body = UpdateTeamRequest,
    responses(
        (status = 200, description = "班组更新成功", body = ApiResponse<TeamResponse>),
        (status = 400, description = "参数不合法"),
        (status = 404, description = "班组不存在"),
        (status = 409, description = "状态值被约束拒绝"),
        (status = 500, description = "服务器内部错误"),
    )
)]
pub async fn update_team(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateTeamRequest>,
) -> ApiResponse<TeamResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    // 非法 UUID 必须报错：静默 None 会让 COALESCE 保住旧值，用户以为改成功了。
    let work_station_id = match parse_optional_uuid("工位ID", req.work_station_id.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let leader_id = match parse_optional_uuid("负责人ID", req.leader_id.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let team_name = match optional_text("班组名称", req.team_name.as_deref(), 200) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let team_type = match optional_text("班组类型", req.team_type.as_deref(), 50) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let leader_name = match optional_text("负责人姓名", req.leader_name.as_deref(), 128) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let status = match req.status.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) => match TeamStatus::from_db_str(raw) {
            Some(status) => Some(status),
            None => return ApiResponse::bad_request("无效的班组状态"),
        },
    };

    let now = Utc::now();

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
            return ApiResponse::server_error("更新班组失败");
        }
    };

    let mut work_station_name: Option<String> = None;
    if let Some(station_id) = work_station_id {
        let station = sqlx::query_scalar::<_, String>(
            "SELECT station_name FROM mes.work_stations \
             WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
        )
        .bind(station_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;

        match station {
            Ok(Some(name)) => work_station_name = Some(name),
            Ok(None) => {
                let _ = scope.rollback().await;
                return ApiResponse::bad_request("工位不存在或不属于当前租户");
            }
            Err(e) => {
                tracing::error!("Failed to check work station: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("更新班组失败");
            }
        }
    }

    // deleted_at IS NULL：已软删的班组不允许再被改写。
    let result = sqlx::query_as::<_, TeamRow>(
        r#"
        UPDATE mes.teams SET
            team_name = COALESCE($2, team_name),
            team_type = COALESCE($3, team_type),
            work_station_id = COALESCE($4, work_station_id),
            leader_id = COALESCE($5, leader_id),
            leader_name = COALESCE($6, leader_name),
            status = COALESCE($7, status),
            description = COALESCE($8, description),
            updated_at = $9
        WHERE id = $1
          AND tenant_id = $10::uuid
          AND deleted_at IS NULL
        RETURNING
            id, team_code, team_name, team_type, work_station_id,
            leader_id, leader_name, member_count, status, description,
            created_at, updated_at,
            NULL::text AS work_station_name
        "#,
    )
    .bind(id)
    .bind(team_name.as_deref())
    .bind(team_type.as_deref())
    .bind(work_station_id)
    .bind(leader_id)
    .bind(leader_name.as_deref())
    .bind(status.map(TeamStatus::as_db_str))
    .bind(req.description.as_deref())
    .bind(now)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            let _ = scope.rollback().await;
            if let Some(msg) = describe_check_violation(&e, "班组") {
                tracing::warn!("更新班组状态被约束拒绝: {}", e);
                return ApiResponse::conflict(&msg);
            }
            tracing::error!("Failed to update team: {}", e);
            return ApiResponse::server_error("更新班组失败");
        }
    };

    // 未改工位时保留原名称：在提交前回查（提交后事务不可再用于查询）。
    if work_station_name.is_none() {
        if let Some(station_id) = result.as_ref().and_then(|row| row.work_station_id) {
            let name = sqlx::query_scalar::<_, String>(
                "SELECT station_name FROM mes.work_stations \
                 WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
            )
            .bind(station_id)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await;

            match name {
                Ok(Some(name)) => work_station_name = Some(name),
                Ok(None) => {}
                Err(e) => {
                    tracing::error!("Failed to reload work station name: {}", e);
                    let _ = scope.rollback().await;
                    return ApiResponse::server_error("更新班组失败");
                }
            }
        }
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit team update: {}", e);
        return ApiResponse::server_error("更新班组失败");
    }

    match result {
        Some(row) => {
            let mut team = TeamResponse::from(row);
            team.work_station_name = work_station_name;
            ApiResponse::success(team, "班组更新成功")
        }
        None => ApiResponse::not_found("班组不存在"),
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    delete,
    path = "/api/mes/teams/{id}",
    tag = "mes",
    params(
        ("id" = Uuid, Path, description = "班组ID")
    ),
    responses(
        (status = 200, description = "班组删除成功"),
        (status = 404, description = "班组不存在"),
        (status = 500, description = "服务器内部错误")
    )
)]
pub async fn delete_team(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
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
            return ApiResponse::server_error("删除班组失败");
        }
    };

    // deleted_at IS NULL：重复删除第二次应得 404，而不是把已删行再「删」一次。
    let result = sqlx::query(
        r#"
        UPDATE mes.teams SET deleted_at = NOW(), updated_at = NOW()
        WHERE id = $1
          AND tenant_id = $2::uuid
          AND deleted_at IS NULL
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            let _ = scope.rollback().await;
            tracing::error!("Failed to delete team: {}", e);
            return ApiResponse::server_error("删除班组失败");
        }
    };

    if result.rows_affected() == 0 {
        // 未命中就没有要提交的写，回滚掉空事务，避免留下空提交。
        let _ = scope.rollback().await;
        return ApiResponse::not_found("班组不存在");
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit team delete: {}", e);
        return ApiResponse::server_error("删除班组失败");
    }

    ApiResponse::success(String::new(), "班组删除成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/teams/{id}/members",
    params(
        ("id" = Uuid, Path, description = "班组ID")
    ),
    responses(
        (status = 200, description = "班组成员列表", body = ApiResponse<ListTeamMembersResponse>),
        (status = 400, description = "缺少租户上下文"),
        (status = 500, description = "服务器内部错误")
    ),
    tag = "mes"
)]
pub async fn get_team_members(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ListTeamMembersResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

    let tenant_id = match require_read_tenant(&claims) {
        Ok(t) => t,
        Err(e) => return e,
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
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取班组成员失败");
        }
    };

    // team_members 自 20261112091000 起有 tenant_id 列（历史 NULL 行由 20261112092000 回填），
    // 因此改为直接按 tenant_id 过滤；保留 teams 的 EXISTS 兜底，防止未回填的 NULL 行被跨租户读到。
    let result = sqlx::query_as::<_, TeamMemberRow>(
        r#"
        SELECT
            tm.id, tm.team_id, tm.employee_id, tm.employee_name, tm.employee_code,
            tm.position, tm.join_date, tm.status
        FROM mes.team_members tm
        WHERE tm.team_id = $1
          AND (tm.status IS NULL OR tm.status = $3)
          AND tm.deleted_at IS NULL
          AND (tm.tenant_id = $2::uuid OR tm.tenant_id IS NULL)
          AND EXISTS (
              SELECT 1 FROM mes.teams t
              WHERE t.id = tm.team_id AND t.deleted_at IS NULL
                AND t.tenant_id = $2::uuid
          )
        ORDER BY tm.join_date DESC NULLS LAST, tm.id
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .bind(TeamMemberStatus::Active.as_db_str())
    .fetch_all(&mut scope)
    .await;

    let members = match result {
        Ok(rows) => rows
            .into_iter()
            .map(TeamMemberResponse::from)
            .collect::<Vec<_>>(),
        Err(e) => {
            tracing::error!("Failed to fetch team members: {}", e);
            return ApiResponse::server_error("获取班组成员失败");
        }
    };

    ApiResponse::success(ListTeamMembersResponse { members }, "获取班组成员成功")
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    post,
    path = "/api/mes/teams/{id}/members",
    tag = "mes",
    params(
        ("id" = Uuid, Path, description = "班组ID")
    ),
    request_body = TeamMemberCreateRequest,
    responses(
        (status = 200, description = "班组成员添加成功", body = ApiResponse<TeamMemberResponse>),
        (status = 400, description = "参数不合法"),
        (status = 404, description = "班组不存在"),
        (status = 409, description = "该员工已在班组内 / 状态值被约束拒绝"),
        (status = 500, description = "服务器内部错误"),
    )
)]
pub async fn add_team_member(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<TeamMemberCreateRequest>,
) -> ApiResponse<TeamMemberResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    // team_members 是业务表：服务身份缺租户头同样 400，写路径必须有确定租户。
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    let employee_id = match require_text("员工ID", &req.employee_id, 64) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let employee_name = match require_text("员工姓名", &req.employee_name, 128) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let employee_code = match optional_text("工号", req.employee_code.as_deref(), 64) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let position = match optional_text("岗位", req.position.as_deref(), 128) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

    let now = Utc::now();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to begin scope for add_team_member: {}", e);
            return ApiResponse::server_error("添加班组成员失败");
        }
    };

    // 先校验目标班组归属本租户，防止跨租户写入。
    let team_exists = sqlx::query_scalar::<_, Uuid>(
        r#"
        SELECT id FROM mes.teams
        WHERE id = $1 AND deleted_at IS NULL
          AND tenant_id = $2::uuid
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    match team_exists {
        Ok(Some(_)) => {}
        Ok(None) => {
            let _ = scope.rollback().await;
            return ApiResponse::not_found("班组不存在");
        }
        Err(e) => {
            let _ = scope.rollback().await;
            tracing::error!("Failed to check team: {}", e);
            return ApiResponse::server_error("添加班组成员失败");
        }
    }

    // 同一班组内同一员工重复在册：表上无唯一约束，必须在写入前拦，否则会产生重复成员行。
    let duplicated = sqlx::query_scalar::<_, bool>(
        r#"
        SELECT EXISTS(
            SELECT 1 FROM mes.team_members
            WHERE team_id = $1
              AND employee_id = $2
              AND deleted_at IS NULL
              AND (status IS NULL OR status = $3)
        )
        "#,
    )
    .bind(id)
    .bind(&employee_id)
    .bind(TeamMemberStatus::Active.as_db_str())
    .fetch_one(&mut scope)
    .await;

    match duplicated {
        Ok(false) => {}
        Ok(true) => {
            let _ = scope.rollback().await;
            return ApiResponse::conflict("该员工已在班组中");
        }
        Err(e) => {
            let _ = scope.rollback().await;
            tracing::error!("Failed to check duplicated team member: {}", e);
            return ApiResponse::server_error("添加班组成员失败");
        }
    }

    let result = sqlx::query_as::<_, TeamMemberRow>(
        r#"
        INSERT INTO mes.team_members (
            team_id, employee_id, employee_name, employee_code, position,
            join_date, tenant_id, status
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING
            id, team_id, employee_id, employee_name, employee_code,
            position, join_date, status
        "#,
    )
    .bind(id)
    .bind(&employee_id)
    .bind(&employee_name)
    .bind(employee_code.as_deref())
    .bind(position.as_deref())
    .bind(now)
    .bind(tenant_id)
    .bind(TeamMemberStatus::DEFAULT.as_db_str())
    .fetch_one(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            let _ = scope.rollback().await;
            if let Some(msg) = describe_check_violation(&e, "班组成员") {
                tracing::warn!("添加班组成员状态被约束拒绝: {}", e);
                return ApiResponse::conflict(&msg);
            }
            tracing::error!("Failed to add team member: {}", e);
            return ApiResponse::server_error("添加班组成员失败");
        }
    };

    let counted = sqlx::query(
        r#"
        UPDATE mes.teams SET member_count = (
            SELECT COUNT(*) FROM mes.team_members
            WHERE team_id = $1 AND status = $4 AND deleted_at IS NULL
        ), updated_at = $2 WHERE id = $1
          AND tenant_id = $3::uuid
        "#,
    )
    .bind(id)
    .bind(now)
    .bind(tenant_id)
    .bind(TeamMemberStatus::DEFAULT.as_db_str())
    .execute(&mut scope)
    .await;

    if let Err(e) = counted {
        let _ = scope.rollback().await;
        tracing::error!(error = %e, "回填班组成员数失败");
        return ApiResponse::server_error("添加班组成员失败");
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit team member: {}", e);
        return ApiResponse::server_error("添加班组成员失败");
    }

    ApiResponse::success(TeamMemberResponse::from(result), "班组成员添加成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/teams/{id}/members/{member_id}",
    params(
        ("id" = Uuid, Path, description = "班组ID"),
        ("member_id" = Uuid, Path, description = "成员ID")
    ),
    responses(
        (status = 200, description = "班组成员移除成功"),
        (status = 404, description = "班组成员不存在"),
        (status = 409, description = "状态值被约束拒绝"),
        (status = 500, description = "服务器内部错误")
    ),
    tag = "mes"
)]
pub async fn remove_team_member(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path((id, member_id)): Path<(Uuid, Uuid)>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    let now = Utc::now();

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
            return ApiResponse::server_error("移除班组成员失败");
        }
    };

    // 只对「在册且未软删」的成员生效：原实现无条件 SET status='inactive'，
    // 重复移除同一成员第二次仍返回成功。teams 侧同时要求未软删。
    let result = sqlx::query(
        r#"
        UPDATE mes.team_members SET status = $4
        WHERE id = $1 AND team_id = $2
          AND deleted_at IS NULL
          AND (status IS NULL OR status = $5)
          AND (tenant_id = $3::uuid OR tenant_id IS NULL)
          AND EXISTS (
              SELECT 1 FROM mes.teams t
              WHERE t.id = $2
                AND t.deleted_at IS NULL
                AND t.tenant_id = $3::uuid
          )
        "#,
    )
    .bind(member_id)
    .bind(id)
    .bind(tenant_id)
    .bind(TeamMemberStatus::Inactive.as_db_str())
    .bind(TeamMemberStatus::Active.as_db_str())
    .execute(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            let _ = scope.rollback().await;
            if let Some(msg) = describe_check_violation(&e, "班组成员") {
                tracing::warn!("移除班组成员状态被约束拒绝: {}", e);
                return ApiResponse::conflict(&msg);
            }
            tracing::error!("Failed to remove team member: {}", e);
            return ApiResponse::server_error("移除班组成员失败");
        }
    };

    if result.rows_affected() == 0 {
        let _ = scope.rollback().await;
        return ApiResponse::not_found("班组成员不存在");
    }

    let counted = sqlx::query(
        r#"
        UPDATE mes.teams SET member_count = (
            SELECT COUNT(*) FROM mes.team_members
            WHERE team_id = $1 AND status = $4 AND deleted_at IS NULL
        ), updated_at = $2 WHERE id = $1
          AND tenant_id = $3::uuid
        "#,
    )
    .bind(id)
    .bind(now)
    .bind(tenant_id)
    .bind(TeamMemberStatus::Active.as_db_str())
    .execute(&mut scope)
    .await;

    if let Err(e) = counted {
        let _ = scope.rollback().await;
        tracing::error!(error = %e, "回填班组成员数失败");
        return ApiResponse::server_error("移除班组成员失败");
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit team member removal: {}", e);
        return ApiResponse::server_error("移除班组成员失败");
    }

    ApiResponse::success(String::new(), "班组成员移除成功")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn parse_optional_uuid_treats_blank_as_unset() {
        assert_eq!(parse_optional_uuid("工位ID", None).unwrap(), None);
        assert_eq!(parse_optional_uuid("工位ID", Some("   ")).unwrap(), None);
    }

    #[test]
    fn parse_optional_uuid_rejects_malformed_value() {
        // 回归点：原实现用 .ok() 静默丢弃非法 UUID，写入的是 NULL 而不是报错。
        assert!(parse_optional_uuid("工位ID", Some("not-a-uuid")).is_err());
        let ok =
            parse_optional_uuid("工位ID", Some("3f1a6f2e-0f3d-4a5b-8c7d-9e0f1a2b3c4d")).unwrap();
        assert!(ok.is_some());
    }

    #[test]
    fn require_text_trims_and_enforces_bounds() {
        assert_eq!(require_text("班组编码", "  T-001  ", 100).unwrap(), "T-001");
        assert!(require_text("班组编码", "   ", 100).is_err());
        assert!(require_text("班组编码", &"x".repeat(101), 100).is_err());
        assert!(require_text("班组名称", &"班".repeat(200), 200).is_ok());
    }

    #[test]
    fn optional_text_maps_blank_to_none() {
        assert_eq!(optional_text("岗位", None, 128).unwrap(), None);
        assert_eq!(optional_text("岗位", Some(""), 128).unwrap(), None);
        assert_eq!(
            optional_text("岗位", Some(" 班长 "), 128).unwrap(),
            Some("班长".to_string())
        );
        assert!(optional_text("岗位", Some(&"岗".repeat(129)), 128).is_err());
    }

    #[test]
    fn describe_check_violation_ignores_non_database_errors() {
        // 非数据库错误不得被误报为「状态值被约束拒绝」。
        assert!(describe_check_violation(&sqlx::Error::RowNotFound, "班组").is_none());
    }

    #[test]
    fn team_response_from_row_falls_back_only_for_optional_fields() {
        let dt = Utc.with_ymd_and_hms(2024, 7, 1, 9, 45, 0).unwrap();
        let row = TeamRow {
            id: Uuid::nil(),
            team_code: "T-001".to_string(),
            team_name: "一号班组".to_string(),
            team_type: None,
            work_station_id: None,
            leader_id: None,
            leader_name: None,
            member_count: None,
            status: None,
            description: None,
            created_at: None,
            updated_at: None,
            work_station_name: None,
        };
        let response = TeamResponse::from(row);
        // 缺失的 status 回落到班组默认值（只在读侧兜底，写侧必须显式给值）。
        assert_eq!(response.status, TeamStatus::DEFAULT.as_db_str());
        assert_eq!(response.member_count, 0);
        assert!(response.created_at > dt);
    }
}
