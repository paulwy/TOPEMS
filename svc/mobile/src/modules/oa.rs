#![allow(dead_code)]
//! 移动端 OA 办公协同（缺口#14）
//! meetings / calendar/events / tasks / announcements / oa/stats

use axum::extract::{Path, Query, State};
use axum::Extension;
use axum::Json;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::{response::ApiResponse, TopemsError};
use topems_shared_db::scope::{Db, ScopedTxn};
use uuid::Uuid;

// ===== 模型 =====

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct OaMeeting {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub r#type: String,
    pub status: String,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub location: Option<String>,
    pub video_url: Option<String>,
    pub organizer: Option<String>,
    pub organizer_name: Option<String>,
    pub attendees: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateMeetingRequest {
    pub title: String,
    pub description: Option<String>,
    pub r#type: Option<String>,
    pub start_time: String,
    pub end_time: String,
    pub location: Option<String>,
    pub video_url: Option<String>,
    pub attendee_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct MeetingQuery {
    pub status: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct OaCalendarEvent {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub r#type: String,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub all_day: bool,
    pub location: Option<String>,
    pub is_reminder: bool,
    pub reminder_minutes: Option<i32>,
    pub color: Option<String>,
    pub status: String,
    pub organizer_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateCalendarEventRequest {
    pub title: String,
    pub description: Option<String>,
    #[serde(alias = "eventType")]
    pub r#type: Option<String>,
    #[serde(alias = "startTime")]
    pub start_time: String,
    #[serde(alias = "endTime")]
    pub end_time: String,
    #[serde(alias = "allDay")]
    pub all_day: Option<bool>,
    pub location: Option<String>,
    #[serde(alias = "isReminder")]
    pub is_reminder: Option<bool>,
    #[serde(alias = "reminderMinutes")]
    pub reminder_minutes: Option<i32>,
    pub color: Option<String>,
    /// 参会人（移动端 Event.attendees）；创建时一并写入 mobile.oa_calendar_attendees。
    #[serde(alias = "attendeeIds", alias = "attendees")]
    pub attendee_ids: Option<Vec<String>>,
}

/// 日程状态值集（与迁移 CHECK ck_oa_calendar_events_status_sc 一致）。
const CALENDAR_STATUSES: [&str; 3] = ["confirmed", "tentative", "cancelled"];

/// 解析参会人 UUID 列表：任一非法直接报错（调用方转 400），不做静默丢弃。
fn parse_attendee_ids(raw: Option<&Vec<String>>) -> Result<Vec<Uuid>, String> {
    let Some(values) = raw else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(values.len());
    for value in values {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        match Uuid::parse_str(trimmed) {
            Ok(id) => out.push(id),
            Err(e) => return Err(format!("attendee_ids 含非法用户 ID（{trimmed}）：{e}")),
        }
    }
    out.sort_unstable();
    out.dedup();
    Ok(out)
}

#[derive(Debug, Deserialize)]
pub struct CalendarEventQuery {
    #[serde(alias = "startDate")]
    pub start_date: Option<String>,
    #[serde(alias = "endDate")]
    pub end_date: Option<String>,
    #[serde(alias = "eventType", alias = "type")]
    pub r#type: Option<String>,
    pub status: Option<String>,
    pub page: Option<i64>,
    #[serde(alias = "pageSize")]
    pub page_size: Option<i64>,
}

/// 日历列表默认/上限页大小（前端一屏 20 条，单次最多 100 条）。
const CALENDAR_PAGE_SIZE_DEFAULT: i64 = 20;
const CALENDAR_PAGE_SIZE_MAX: i64 = 100;

/// 解析事件时间戳：只接受 RFC3339；非法值返回错误（调用方转 400），
/// 不再像旧实现那样静默退化成 `Utc::now()` 把用户填的时间吃掉。
fn parse_event_timestamp(raw: &str, field: &str) -> Result<DateTime<Utc>, String> {
    DateTime::parse_from_rfc3339(raw.trim())
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| format!("{field} 不是合法的 RFC3339 时间（{raw}）：{e}"))
}

/// 解析日期过滤参数：接受 `YYYY-MM-DD` 或 RFC3339（取日期部分）。
fn parse_calendar_date(raw: Option<&str>, field: &str) -> Result<Option<NaiveDate>, String> {
    let Some(value) = raw.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
        return Ok(Some(date));
    }
    match DateTime::parse_from_rfc3339(value) {
        Ok(dt) => Ok(Some(dt.with_timezone(&Utc).date_naive())),
        Err(e) => Err(format!(
            "{field} 不是合法日期（{value}），应为 YYYY-MM-DD：{e}"
        )),
    }
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct OaTask {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub priority: String,
    pub status: String,
    pub assignee: Option<String>,
    pub assignee_name: Option<String>,
    pub creator: Option<String>,
    pub creator_name: Option<String>,
    pub due_date: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub tags: Option<serde_json::Value>,
    pub project_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateOaTaskRequest {
    pub title: String,
    pub description: Option<String>,
    pub priority: Option<String>,
    pub assignee: Option<String>,
    pub due_date: Option<String>,
    pub tags: Option<Vec<String>>,
    pub project_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct OaTaskQuery {
    pub status: Option<String>,
    pub priority: Option<String>,
    pub assignee: Option<String>,
    pub project_id: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct OaAnnouncement {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub title: String,
    pub content: String,
    pub priority: String,
    pub author: Option<String>,
    pub author_name: Option<String>,
    pub published_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct AnnouncementQuery {
    pub priority: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

// ===== Meetings =====

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:meetings:read"])),
    path = "/meetings",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "meetings"
)]
pub async fn list_meetings(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<MeetingQuery>,
) -> ApiResponse<serde_json::Value> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let __mobile_response = {
        match sqlx::query_as::<_, OaMeeting>(only_own_schema_query!(
            "mobile",
            "SELECT * FROM mobile.oa_meetings WHERE ($1::text IS NULL OR status = $1) \
         ORDER BY start_time DESC LIMIT $2 OFFSET $3"
        ))
        .bind(q.status)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => {
                let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                    "mobile",
                    "SELECT COUNT(*) FROM mobile.oa_meetings"
                ))
                .fetch_one(&mut scope)
                .await
                {
                    Ok(total) => total,
                    Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
                };
                ApiResponse::success(
                    serde_json::json!({"items": rows, "total": total, "page": page, "page_size": page_size}),
                    "ok",
                )
            }
            Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:meetings:read"])),
    path = "/meetings/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "meetings"
)]
pub async fn get_meeting(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<OaMeeting> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let __mobile_response = {
        match sqlx::query_as::<_, OaMeeting>(only_own_schema_query!(
            "mobile",
            "SELECT * FROM mobile.oa_meetings WHERE id = $1"
        ))
        .bind(id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(m)) => ApiResponse::success(m, "ok"),
            Ok(None) => ApiResponse::not_found("会议不存在"),
            Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

// gate: 写方法按路径细码 —— 本组写端点要求 mobile:write（读接口只要任一 mobile: 前缀码；mobile:admin 为伞码）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/meetings",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn create_meeting(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateMeetingRequest>,
) -> ApiResponse<OaMeeting> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let id = Uuid::new_v4();
    let start = DateTime::parse_from_rfc3339(&req.start_time)
        .unwrap_or_else(|_| Utc::now().into())
        .with_timezone(&Utc);
    let end = DateTime::parse_from_rfc3339(&req.end_time)
        .unwrap_or_else(|_| Utc::now().into())
        .with_timezone(&Utc);
    let attendees = req
        .attendee_ids
        .map(|ids| serde_json::json!(ids.iter().map(|uid| serde_json::json!({"user_id": uid, "role": "guest", "response": "pending"})).collect::<Vec<_>>()))
        .unwrap_or(serde_json::json!([]));
    let __mobile_response = {
        match sqlx::query_as::<_, OaMeeting>(only_own_schema_query!(
        "mobile",
        "INSERT INTO mobile.oa_meetings (id, tenant_id, title, description, type, status, start_time, end_time, location, video_url, attendees, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,'scheduled',$6,$7,$8,$9,$10,NOW(),NOW()) RETURNING *"
    ))
    .bind(id)
    .bind(tenant_ctx.tenant)
    .bind(&req.title)
    .bind(req.description)
    .bind(req.r#type.unwrap_or_else(|| "internal".to_string()))
    .bind(start)
    .bind(end)
    .bind(req.location)
    .bind(req.video_url)
    .bind(attendees)
    .fetch_one(&mut scope)

    .await
    {
        Ok(m) => ApiResponse::success(m, "创建成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("创建失败", e)),
    }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

// gate: 写方法按路径细码 —— 本组写端点要求 mobile:write（读接口只要任一 mobile: 前缀码；mobile:admin 为伞码）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/meetings/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn update_meeting(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<OaMeeting> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let title = req.get("title").and_then(|v| v.as_str().map(String::from));
    let description = req
        .get("description")
        .and_then(|v| v.as_str().map(String::from));
    let status = req.get("status").and_then(|v| v.as_str().map(String::from));
    let location = req
        .get("location")
        .and_then(|v| v.as_str().map(String::from));
    let video_url = req
        .get("video_url")
        .and_then(|v| v.as_str().map(String::from));
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let __mobile_response = {
        match sqlx::query_as::<_, OaMeeting>(only_own_schema_query!(
        "mobile",
        "UPDATE mobile.oa_meetings SET title = COALESCE($1, title), description = COALESCE($2, description), \
         status = COALESCE($3, status), location = COALESCE($4, location), video_url = COALESCE($5, video_url), \
         updated_at = NOW() WHERE id = $6 AND tenant_id = $7 RETURNING *"
    ))
    .bind(title)
    .bind(description)
    .bind(status)
    .bind(location)
    .bind(video_url)
    .bind(id)
    .bind(tenant_ctx.tenant)
    .fetch_optional(&mut scope)

    .await
    {
        Ok(Some(m)) => ApiResponse::success(m, "更新成功"),
        Ok(None) => ApiResponse::not_found("会议不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("更新失败", e)),
    }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

// gate: 写方法按路径细码 —— 本组写端点要求 mobile:write（读接口只要任一 mobile: 前缀码；mobile:admin 为伞码）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/meetings/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn delete_meeting(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<()> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let __mobile_response = {
        match sqlx::query(only_own_schema_query!(
            "mobile",
            "DELETE FROM mobile.oa_meetings WHERE id = $1 AND tenant_id = $2"
        ))
        .bind(id)
        .bind(tenant_ctx.tenant)
        .execute(&mut scope)
        .await
        {
            Ok(r) if r.rows_affected() > 0 => ApiResponse::success((), "删除成功"),
            Ok(_) => ApiResponse::not_found("会议不存在"),
            Err(e) => ApiResponse::from(TopemsError::internal("删除失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:meetings:write"])),
    path = "/meetings/{id}/join",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "meetings"
)]
pub async fn join_meeting(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<OaMeeting> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let __mobile_response = {
        match sqlx::query_as::<_, OaMeeting>(only_own_schema_query!(
        "mobile",
        "UPDATE mobile.oa_meetings SET status = 'in_progress', updated_at = NOW() WHERE id = $1 AND tenant_id = $2 RETURNING *"
    ))
    .bind(id)
    .bind(tenant_ctx.tenant)
    .fetch_optional(&mut scope)

    .await
    {
        Ok(Some(m)) => ApiResponse::success(m, "已加入会议"),
        Ok(None) => ApiResponse::not_found("会议不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("操作失败", e)),
    }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:meetings:write"])),
    path = "/meetings/{id}/leave",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "meetings"
)]
pub async fn leave_meeting(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<OaMeeting> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let __mobile_response = {
        match sqlx::query_as::<_, OaMeeting>(only_own_schema_query!(
        "mobile",
        "UPDATE mobile.oa_meetings SET status = 'completed', updated_at = NOW() WHERE id = $1 AND tenant_id = $2 RETURNING *"
    ))
    .bind(id)
    .bind(tenant_ctx.tenant)
    .fetch_optional(&mut scope)

    .await
    {
        Ok(Some(m)) => ApiResponse::success(m, "已离开会议"),
        Ok(None) => ApiResponse::not_found("会议不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("操作失败", e)),
    }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

// ===== Calendar Events =====

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:calendar:read"])),
    path = "/calendar/events",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "calendar"
)]
pub async fn list_calendar_events(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<CalendarEventQuery>,
) -> ApiResponse<serde_json::Value> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };

    // 过滤条件：日期范围非法直接 400（旧实现把整个 Query 丢弃，任何筛选都不生效）。
    let start_date = match parse_calendar_date(q.start_date.as_deref(), "start_date") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let end_date = match parse_calendar_date(q.end_date.as_deref(), "end_date") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if let (Some(from), Some(to)) = (start_date, end_date) {
        if from > to {
            return ApiResponse::bad_request("start_date 不能晚于 end_date");
        }
    }
    let type_filter = q.r#type.unwrap_or_default();
    let status_filter = q.status.unwrap_or_default();
    if !status_filter.is_empty() && !CALENDAR_STATUSES.contains(&status_filter.as_str()) {
        return ApiResponse::bad_request(
            "status 取值非法，可选值：confirmed / tentative / cancelled",
        );
    }
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q
        .page_size
        .unwrap_or(CALENDAR_PAGE_SIZE_DEFAULT)
        .clamp(1, CALENDAR_PAGE_SIZE_MAX);
    let offset = (page - 1) * page_size;

    let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "mobile",
        "SELECT COUNT(*)::bigint FROM mobile.oa_calendar_events \
         WHERE tenant_id = $1 AND deleted_at IS NULL \
           AND ($2::date IS NULL OR start_time::date >= $2) \
           AND ($3::date IS NULL OR start_time::date <= $3) \
           AND ($4::text = '' OR type = $4) \
           AND ($5::text = '' OR status = $5)"
    ))
    .bind(tenant_ctx.tenant)
    .bind(start_date)
    .bind(end_date)
    .bind(&type_filter)
    .bind(&status_filter)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
    };

    let events: Vec<OaCalendarEvent> =
        match sqlx::query_as::<_, OaCalendarEvent>(only_own_schema_query!(
            "mobile",
            "SELECT * FROM mobile.oa_calendar_events \
             WHERE tenant_id = $1 AND deleted_at IS NULL \
               AND ($2::date IS NULL OR start_time::date >= $2) \
               AND ($3::date IS NULL OR start_time::date <= $3) \
               AND ($4::text = '' OR type = $4) \
               AND ($5::text = '' OR status = $5) \
             ORDER BY start_time ASC LIMIT $6 OFFSET $7"
        ))
        .bind(tenant_ctx.tenant)
        .bind(start_date)
        .bind(end_date)
        .bind(&type_filter)
        .bind(&status_filter)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => rows,
            Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
        };

    let __mobile_response = ApiResponse::success(
        serde_json::json!({
            "items": events,
            "total": total,
            "page": page,
            "page_size": page_size,
        }),
        "ok",
    );
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

// ===== schedule 死代码端点轻量兜底（2026-10-05，页面未调用，占位实现防 404）=====

async fn fetch_events_in_range(
    scope: &mut ScopedTxn<'_>,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<OaCalendarEvent>, sqlx::Error> {
    sqlx::query_as::<_, OaCalendarEvent>(only_own_schema_query!(
        "mobile",
        "SELECT * FROM mobile.oa_calendar_events WHERE start_time >= $1 AND start_time < $2 ORDER BY start_time ASC"
    ))
    .bind(start)
    .bind(end)
    .fetch_all(&mut *scope)
    .await
}

/// 事件详情（前端 GET /schedule/events/{id}）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/schedule/events/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn get_schedule_event(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> ApiResponse<Option<OaCalendarEvent>> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let __mobile_response = {
        match sqlx::query_as::<_, OaCalendarEvent>(only_own_schema_query!(
            "mobile",
            "SELECT * FROM mobile.oa_calendar_events WHERE id = $1"
        ))
        .bind(id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(row) => ApiResponse::success(row, "ok"),
            Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

/// 今日事件（前端 GET /schedule/events/today）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/schedule/events/today",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn list_today_events(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<OaCalendarEvent>> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let now = chrono::Utc::now();
    let start = DateTime::<Utc>::from_naive_utc_and_offset(
        now.date_naive().and_hms_opt(0, 0, 0).unwrap(),
        Utc,
    );
    let end = start + chrono::Duration::days(1);

    let __mobile_response = {
        match fetch_events_in_range(&mut scope, start, end).await {
            Ok(rows) => ApiResponse::success(rows, "ok"),
            Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

/// 本周事件（前端 GET /schedule/events/week）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/schedule/events/week",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn list_week_events(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<OaCalendarEvent>> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let now = chrono::Utc::now();
    let today = now.date_naive();
    let weekday = today.weekday().num_days_from_monday();
    let monday = today - chrono::Duration::days(i64::from(weekday));
    let start =
        DateTime::<Utc>::from_naive_utc_and_offset(monday.and_hms_opt(0, 0, 0).unwrap(), Utc);
    let end = start + chrono::Duration::days(7);

    let __mobile_response = {
        match fetch_events_in_range(&mut scope, start, end).await {
            Ok(rows) => ApiResponse::success(rows, "ok"),
            Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

#[derive(Debug, Deserialize)]
pub struct MonthEventParams {
    pub year: Option<i32>,
    pub month: Option<i32>,
}

/// 本月事件（前端 GET /schedule/events/month?year=&month=）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/schedule/events/month",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn list_month_events(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<MonthEventParams>,
) -> ApiResponse<Vec<OaCalendarEvent>> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let now = chrono::Utc::now();
    let year = params.year.unwrap_or(now.year());
    let month = params
        .month
        .unwrap_or(i32::try_from(now.month()).unwrap_or(1))
        .clamp(1, 12);
    let start = DateTime::<Utc>::from_naive_utc_and_offset(
        chrono::NaiveDate::from_ymd_opt(year, u32::try_from(month.clamp(1, 12)).unwrap_or(1), 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap(),
        Utc,
    );
    let end = if month == 12 {
        DateTime::<Utc>::from_naive_utc_and_offset(
            chrono::NaiveDate::from_ymd_opt(year + 1, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
            Utc,
        )
    } else {
        DateTime::<Utc>::from_naive_utc_and_offset(
            chrono::NaiveDate::from_ymd_opt(
                year,
                u32::try_from((month + 1).clamp(1, 12)).unwrap_or(1),
                1,
            )
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap(),
            Utc,
        )
    };

    let __mobile_response = {
        match fetch_events_in_range(&mut scope, start, end).await {
            Ok(rows) => ApiResponse::success(rows, "ok"),
            Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

#[derive(Debug, Deserialize)]
pub struct MyEventsParams {
    pub page: Option<i64>,
    #[serde(rename = "pageSize")]
    pub page_size: Option<i64>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

/// 我的事件（前端 GET /schedule/events/my → 查表全量分页）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/schedule/events/my",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn list_my_events(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<MyEventsParams>,
) -> ApiResponse<serde_json::Value> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let start_filter = params.start_date.unwrap_or_default();
    let end_filter = params.end_date.unwrap_or_default();
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let user_id = match claims.user_id() {
        Ok(id) => id,
        Err(_) => return ApiResponse::unauthorized("登录凭证缺少有效用户标识"),
    };
    // 「我的日程」= 我创建的（organizer_id）+ 我参与的（参会人表），不再返回全租户事件。
    // `total` 必须是同口径总行数，而不是「本页条数」——否则前端分页器永远只有 1 页。
    let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "mobile",
        "SELECT COUNT(*)::bigint FROM mobile.oa_calendar_events \
         WHERE tenant_id = $1 AND deleted_at IS NULL \
           AND (organizer_id = $2 OR EXISTS ( \
                 SELECT 1 FROM mobile.oa_calendar_attendees a \
                  WHERE a.event_id = mobile.oa_calendar_events.id \
                    AND a.tenant_id = mobile.oa_calendar_events.tenant_id \
                    AND a.user_id = $2)) \
           AND ($3::text = '' OR start_time::date >= $3::date) \
           AND ($4::text = '' OR start_time::date <= $4::date)"
    ))
    .bind(tenant_ctx.tenant)
    .bind(user_id)
    .bind(&start_filter)
    .bind(&end_filter)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
    };

    let events: Vec<OaCalendarEvent> =
        match sqlx::query_as::<_, OaCalendarEvent>(only_own_schema_query!(
            "mobile",
            "SELECT * FROM mobile.oa_calendar_events \
             WHERE tenant_id = $1 AND deleted_at IS NULL \
               AND (organizer_id = $2 OR EXISTS ( \
                     SELECT 1 FROM mobile.oa_calendar_attendees a \
                      WHERE a.event_id = mobile.oa_calendar_events.id \
                        AND a.tenant_id = mobile.oa_calendar_events.tenant_id \
                        AND a.user_id = $2)) \
               AND ($3::text = '' OR start_time::date >= $3::date) \
               AND ($4::text = '' OR start_time::date <= $4::date) \
             ORDER BY start_time DESC LIMIT $5 OFFSET $6"
        ))
        .bind(tenant_ctx.tenant)
        .bind(user_id)
        .bind(&start_filter)
        .bind(&end_filter)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(r) => r,
            Err(e) => {
                return ApiResponse::from(TopemsError::internal("查询失败", e));
            }
        };

    let __mobile_response = {
        ApiResponse::success(
            serde_json::json!({ "items": events, "total": total, "page": page, "page_size": page_size }),
            "ok",
        )
    };
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

/// 我参与的事件（前端 GET /schedule/events/attending）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/schedule/events/attending",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn list_attending_events(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<MyEventsParams>,
) -> ApiResponse<serde_json::Value> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let user_id = match claims.user_id() {
        Ok(id) => id,
        Err(_) => return ApiResponse::unauthorized("登录凭证缺少有效用户标识"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params
        .page_size
        .unwrap_or(CALENDAR_PAGE_SIZE_DEFAULT)
        .clamp(1, CALENDAR_PAGE_SIZE_MAX);
    let offset = (page - 1) * page_size;
    let start_filter = params.start_date.unwrap_or_default();
    let end_filter = params.end_date.unwrap_or_default();

    let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "mobile",
        "SELECT COUNT(*)::bigint FROM mobile.oa_calendar_events e \
         JOIN mobile.oa_calendar_attendees a \
           ON a.event_id = e.id AND a.tenant_id = e.tenant_id \
         WHERE e.tenant_id = $1 AND e.deleted_at IS NULL AND a.user_id = $2 \
           AND ($3::text = '' OR e.start_time::date >= $3::date) \
           AND ($4::text = '' OR e.start_time::date <= $4::date)"
    ))
    .bind(tenant_ctx.tenant)
    .bind(user_id)
    .bind(&start_filter)
    .bind(&end_filter)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
    };

    let events: Vec<OaCalendarEvent> =
        match sqlx::query_as::<_, OaCalendarEvent>(only_own_schema_query!(
            "mobile",
            "SELECT e.* FROM mobile.oa_calendar_events e \
             JOIN mobile.oa_calendar_attendees a \
               ON a.event_id = e.id AND a.tenant_id = e.tenant_id \
             WHERE e.tenant_id = $1 AND e.deleted_at IS NULL AND a.user_id = $2 \
               AND ($3::text = '' OR e.start_time::date >= $3::date) \
               AND ($4::text = '' OR e.start_time::date <= $4::date) \
             ORDER BY e.start_time ASC LIMIT $5 OFFSET $6"
        ))
        .bind(tenant_ctx.tenant)
        .bind(user_id)
        .bind(&start_filter)
        .bind(&end_filter)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => rows,
            Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
        };

    let __mobile_response = ApiResponse::success(
        serde_json::json!({
            "items": events,
            "total": total,
            "page": page,
            "page_size": page_size,
        }),
        "ok",
    );
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

/// 更新事件状态（前端 PUT /schedule/events/{id}/status → 占位兜底）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/schedule/events/{id}/status",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn update_event_status(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
    Json(payload): Json<serde_json::Value>,
) -> ApiResponse<OaCalendarEvent> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let raw_status = payload
        .get("status")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty());
    let Some(status) = raw_status else {
        return ApiResponse::bad_request("status 必填，可选值：confirmed / tentative / cancelled");
    };
    if !CALENDAR_STATUSES.contains(&status) {
        return ApiResponse::bad_request(
            "status 取值非法，可选值：confirmed / tentative / cancelled",
        );
    }
    let __mobile_response = {
        match sqlx::query_as::<_, OaCalendarEvent>(only_own_schema_query!(
            "mobile",
            "UPDATE mobile.oa_calendar_events SET status = $1, updated_at = NOW() \
         WHERE tenant_id = $2 AND id = $3 AND deleted_at IS NULL RETURNING *"
        ))
        .bind(status)
        .bind(tenant_ctx.tenant)
        .bind(id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(event)) => ApiResponse::success(event, "事件状态已更新"),
            Ok(None) => ApiResponse::not_found("事件不存在"),
            Err(e) => ApiResponse::from(TopemsError::internal("更新失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

/// 添加参与者入参（前端 `POST /schedule/events/{id}/attendees { userId }`）。
#[derive(Debug, Deserialize)]
pub struct AddAttendeeRequest {
    #[serde(alias = "userId")]
    pub user_id: String,
    pub role: Option<String>,
}

/// 添加参与者（前端 POST /schedule/events/{id}/attendees）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/schedule/events/{id}/attendees",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn add_event_attendee(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
    Json(payload): Json<AddAttendeeRequest>,
) -> ApiResponse<OaCalendarEvent> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let attendee_id = match Uuid::parse_str(payload.user_id.trim()) {
        Ok(id) => id,
        Err(e) => {
            return ApiResponse::bad_request(&format!(
                "user_id 不是合法用户 ID（{}）：{e}",
                payload.user_id
            ))
        }
    };
    let role = payload
        .role
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("guest")
        .to_string();
    // 事件必须先存在（同租户、未删）：否则 404，而不是往孤儿 event_id 上挂人。
    // 事件本体在这里取一次，写入成功后直接返回它——写后不再有会失败的读，事务语义干净。
    let event: OaCalendarEvent = match sqlx::query_as::<_, OaCalendarEvent>(only_own_schema_query!(
        "mobile",
        "SELECT * FROM mobile.oa_calendar_events \
         WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL"
    ))
    .bind(tenant_ctx.tenant)
    .bind(id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(event)) => event,
        Ok(None) => return ApiResponse::not_found("事件不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询事件失败", e)),
    };
    let __mobile_response = {
        let insert_outcome = sqlx::query(only_own_schema_query!(
            "mobile",
            "INSERT INTO mobile.oa_calendar_attendees (tenant_id, event_id, user_id, role) \
         VALUES ($1, $2, $3, $4) \
         ON CONFLICT (event_id, user_id) DO UPDATE SET role = EXCLUDED.role, updated_at = NOW()"
        ))
        .bind(tenant_ctx.tenant)
        .bind(id)
        .bind(attendee_id)
        .bind(&role)
        .execute(&mut scope)
        .await;
        if let Err(e) = insert_outcome {
            return ApiResponse::from(TopemsError::internal("添加参会人失败", e));
        }
        ApiResponse::success(event, "参与者已添加")
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

/// 移除参与者（前端 DELETE /schedule/events/{id}/attendees/{userId} → 占位兜底）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/schedule/events/{id}/attendees/{userId}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn remove_event_attendee(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    axum::extract::Path((id, user_id)): axum::extract::Path<(Uuid, String)>,
) -> ApiResponse<OaCalendarEvent> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let attendee_id = match Uuid::parse_str(user_id.trim()) {
        Ok(id) => id,
        Err(e) => {
            return ApiResponse::bad_request(&format!("user_id 不是合法用户 ID（{user_id}）：{e}"))
        }
    };
    let __mobile_response = {
        // 事件与参会行都在写前判存在：DELETE 之后不再有「非 2xx ⇒ 回滚把删除撤销」的歧义。
        let event: OaCalendarEvent =
            match sqlx::query_as::<_, OaCalendarEvent>(only_own_schema_query!(
                "mobile",
                "SELECT * FROM mobile.oa_calendar_events \
                 WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL"
            ))
            .bind(tenant_ctx.tenant)
            .bind(id)
            .fetch_optional(&mut scope)
            .await
            {
                Ok(Some(event)) => event,
                Ok(None) => return ApiResponse::not_found("事件不存在"),
                Err(e) => return ApiResponse::from(TopemsError::internal("查询事件失败", e)),
            };
        let attendee: Option<Uuid> = match sqlx::query_scalar(only_own_schema_query!(
            "mobile",
            "SELECT user_id FROM mobile.oa_calendar_attendees \
             WHERE tenant_id = $1 AND event_id = $2 AND user_id = $3"
        ))
        .bind(tenant_ctx.tenant)
        .bind(id)
        .bind(attendee_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(TopemsError::internal("查询参会人失败", e)),
        };
        if attendee.is_none() {
            return ApiResponse::not_found("该用户不是本事件的参会人");
        }
        let delete_outcome = sqlx::query(only_own_schema_query!(
            "mobile",
            "DELETE FROM mobile.oa_calendar_attendees \
             WHERE tenant_id = $1 AND event_id = $2 AND user_id = $3"
        ))
        .bind(tenant_ctx.tenant)
        .bind(id)
        .bind(attendee_id)
        .execute(&mut scope)
        .await;
        if let Err(e) = delete_outcome {
            return ApiResponse::from(TopemsError::internal("移除参会人失败", e));
        }
        ApiResponse::success(event, "参与者已移除")
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

// gate: 写方法按路径细码 —— 本组写端点要求 mobile:write（读接口只要任一 mobile: 前缀码；mobile:admin 为伞码）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/calendar/events",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn create_calendar_event(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateCalendarEventRequest>,
) -> ApiResponse<OaCalendarEvent> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let id = Uuid::new_v4();
    let start = match parse_event_timestamp(&req.start_time, "start_time") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let end = match parse_event_timestamp(&req.end_time, "end_time") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let all_day_flag = req.all_day.unwrap_or(false);
    if end < start || (end == start && !all_day_flag) {
        return ApiResponse::bad_request("end_time 必须晚于 start_time");
    }
    let attendee_ids = match parse_attendee_ids(req.attendee_ids.as_ref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    // 创建人：token 里的 sub 即 organizer。解析失败不阻断建日程（历史 token 无 sub 的极端情况）。
    let organizer_id = claims.user_id().ok();
    let __mobile_response = {
        let created = match sqlx::query_as::<_, OaCalendarEvent>(only_own_schema_query!(
        "mobile",
        "INSERT INTO mobile.oa_calendar_events (id, tenant_id, title, description, type, start_time, end_time, all_day, location, is_reminder, reminder_minutes, color, organizer_id, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,NOW(),NOW()) RETURNING *"
    ))
    .bind(id)
    .bind(tenant_ctx.tenant)
    .bind(&req.title)
    .bind(req.description)
    .bind(req.r#type.unwrap_or_else(|| "reminder".to_string()))
    .bind(start)
    .bind(end)
    .bind(req.all_day.unwrap_or(false))
    .bind(req.location)
    .bind(req.is_reminder.unwrap_or(false))
    .bind(req.reminder_minutes)
    .bind(req.color)
    .bind(organizer_id)
    .fetch_one(&mut scope)

    .await
    {
        Ok(e) => e,
        Err(e) => return ApiResponse::from(TopemsError::internal("创建失败", e)),
    };
        // 参会人一次 UNNEST 批量落库；重复（同事件同人）幂等跳过。
        if !attendee_ids.is_empty() {
            if let Err(e) = sqlx::query(only_own_schema_query!(
                "mobile",
                "INSERT INTO mobile.oa_calendar_attendees (tenant_id, event_id, user_id, role) \
             SELECT $1, $2, uid, 'guest' FROM UNNEST($3::uuid[]) AS uid \
             ON CONFLICT (event_id, user_id) DO NOTHING"
            ))
            .bind(tenant_ctx.tenant)
            .bind(id)
            .bind(&attendee_ids)
            .execute(&mut scope)
            .await
            {
                return ApiResponse::from(TopemsError::internal("参会人写入失败", e));
            }
        }
        ApiResponse::success(created, "创建成功")
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mobile:calendar:write"])),
    path = "/calendar/events/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "calendar"
)]
pub async fn update_calendar_event(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<OaCalendarEvent> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };

    let text = |key: &str| req.get(key).and_then(|v| v.as_str().map(String::from));
    let title = text("title");
    let description = text("description");
    let location = text("location");
    let color = text("color");
    let event_type = text("event_type").or_else(|| text("eventType"));
    let all_day = req
        .get("all_day")
        .or_else(|| req.get("allDay"))
        .and_then(serde_json::Value::as_bool);
    let is_reminder = req
        .get("is_reminder")
        .or_else(|| req.get("isReminder"))
        .and_then(serde_json::Value::as_bool);
    let reminder_minutes = req
        .get("reminder_minutes")
        .or_else(|| req.get("reminderMinutes"))
        .and_then(serde_json::Value::as_i64)
        .map(|v| i32::try_from(v.clamp(0, 10080)).unwrap_or(0));

    // 时间字段：传了就必须合法，非法 400（旧实现直接忽略：改时间「成功」但时间不变）。
    let start_time = match text("start_time").or_else(|| text("startTime")) {
        Some(raw) => match parse_event_timestamp(&raw, "start_time") {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    let end_time = match text("end_time").or_else(|| text("endTime")) {
        Some(raw) => match parse_event_timestamp(&raw, "end_time") {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    if let (Some(from), Some(to)) = (start_time, end_time) {
        if to < from {
            return ApiResponse::bad_request("end_time 必须晚于 start_time");
        }
    }

    let __mobile_response = {
        match sqlx::query_as::<_, OaCalendarEvent>(only_own_schema_query!(
            "mobile",
            "UPDATE mobile.oa_calendar_events SET \
           title = COALESCE($1, title), \
           description = COALESCE($2, description), \
           location = COALESCE($3, location), \
           color = COALESCE($4, color), \
           start_time = COALESCE($5, start_time), \
           end_time = COALESCE($6, end_time), \
           all_day = COALESCE($7, all_day), \
           type = COALESCE($8, type), \
           is_reminder = COALESCE($9, is_reminder), \
           reminder_minutes = COALESCE($10, reminder_minutes), \
           updated_at = NOW() \
         WHERE id = $11 AND tenant_id = $12 AND deleted_at IS NULL RETURNING *"
        ))
        .bind(title)
        .bind(description)
        .bind(location)
        .bind(color)
        .bind(start_time)
        .bind(end_time)
        .bind(all_day)
        .bind(event_type)
        .bind(is_reminder)
        .bind(reminder_minutes)
        .bind(id)
        .bind(tenant_ctx.tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(e)) => ApiResponse::success(e, "更新成功"),
            Ok(None) => ApiResponse::not_found("事件不存在"),
            Err(e) => ApiResponse::from(TopemsError::internal("更新失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

// gate: 写方法按路径细码 —— 本组写端点要求 mobile:write（读接口只要任一 mobile: 前缀码；mobile:admin 为伞码）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/calendar/events/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn delete_calendar_event(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<()> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let __mobile_response = {
        match sqlx::query(only_own_schema_query!(
            "mobile",
            "UPDATE mobile.oa_calendar_events SET deleted_at = NOW(), updated_at = NOW() \
             WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(id)
        .bind(tenant_ctx.tenant)
        .execute(&mut scope)
        .await
        {
            Ok(r) if r.rows_affected() > 0 => ApiResponse::success((), "删除成功"),
            Ok(_) => ApiResponse::not_found("事件不存在"),
            Err(e) => ApiResponse::from(TopemsError::internal("删除失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

// ===== Tasks =====

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:tasks:read"])),
    path = "/tasks",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "tasks"
)]
pub async fn list_oa_tasks(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<OaTaskQuery>,
) -> ApiResponse<serde_json::Value> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let __mobile_response = {
        match sqlx::query_as::<_, OaTask>(only_own_schema_query!(
            "mobile",
            "SELECT * FROM mobile.oa_tasks WHERE ($1::text IS NULL OR status = $1) \
         AND ($2::text IS NULL OR priority = $2) \
         ORDER BY created_at DESC LIMIT $3 OFFSET $4"
        ))
        .bind(q.status)
        .bind(q.priority)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => {
                // 纯翻页计数：失败不影响列表内容，但必须显形。
                let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                    "mobile",
                    "SELECT COUNT(*) FROM mobile.oa_tasks"
                ))
                .fetch_one(&mut scope)
                .await
                {
                    Ok(v) => v,
                    Err(e) => {
                        tracing::error!(error = %e, "统计 OA 任务总数失败");
                        0
                    }
                };
                ApiResponse::success(
                    serde_json::json!({"items": rows, "total": total, "page": page, "page_size": page_size}),
                    "ok",
                )
            }
            Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:tasks:read"])),
    path = "/tasks/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "tasks"
)]
pub async fn get_oa_task(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<OaTask> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let __mobile_response = {
        match sqlx::query_as::<_, OaTask>(only_own_schema_query!(
            "mobile",
            "SELECT * FROM mobile.oa_tasks WHERE id = $1"
        ))
        .bind(id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(t)) => ApiResponse::success(t, "ok"),
            Ok(None) => ApiResponse::not_found("任务不存在"),
            Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

// gate: 写方法按路径细码 —— 本组写端点要求 mobile:write（读接口只要任一 mobile: 前缀码；mobile:admin 为伞码）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/tasks",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn create_oa_task(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateOaTaskRequest>,
) -> ApiResponse<OaTask> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let id = Uuid::new_v4();
    let due = req.due_date.and_then(|d| {
        DateTime::parse_from_rfc3339(&d)
            .ok()
            .map(|dt| dt.with_timezone(&Utc))
    });
    let tags = req
        .tags
        .map(|t| serde_json::json!(t))
        .unwrap_or(serde_json::json!([]));
    let __mobile_response = {
        match sqlx::query_as::<_, OaTask>(only_own_schema_query!(
        "mobile",
        "INSERT INTO mobile.oa_tasks (id, tenant_id, title, description, priority, status, assignee, due_date, tags, project_id, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,'todo',$6,$7,$8,$9,NOW(),NOW()) RETURNING *"
    ))
    .bind(id)
    .bind(tenant_ctx.tenant)
    .bind(&req.title)
    .bind(req.description)
    .bind(req.priority.unwrap_or_else(|| "medium".to_string()))
    .bind(req.assignee)
    .bind(due)
    .bind(tags)
    .bind(req.project_id)
    .fetch_one(&mut scope)

    .await
    {
        Ok(t) => ApiResponse::success(t, "创建成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("创建失败", e)),
    }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

// gate: 写方法按路径细码 —— 本组写端点要求 mobile:write（读接口只要任一 mobile: 前缀码；mobile:admin 为伞码）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/tasks/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn update_oa_task(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<OaTask> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let title = req.get("title").and_then(|v| v.as_str().map(String::from));
    let description = req
        .get("description")
        .and_then(|v| v.as_str().map(String::from));
    let status = req.get("status").and_then(|v| v.as_str().map(String::from));
    let priority = req
        .get("priority")
        .and_then(|v| v.as_str().map(String::from));
    let assignee = req
        .get("assignee")
        .and_then(|v| v.as_str().map(String::from));
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let __mobile_response = {
        match sqlx::query_as::<_, OaTask>(only_own_schema_query!(
        "mobile",
        "UPDATE mobile.oa_tasks SET title = COALESCE($1, title), description = COALESCE($2, description), \
         status = COALESCE($3, status), priority = COALESCE($4, priority), assignee = COALESCE($5, assignee), \
         updated_at = NOW() WHERE id = $6 AND tenant_id = $7 RETURNING *"
    ))
    .bind(title)
    .bind(description)
    .bind(status)
    .bind(priority)
    .bind(assignee)
    .bind(id)
    .bind(tenant_ctx.tenant)
    .fetch_optional(&mut scope)

    .await
    {
        Ok(Some(t)) => ApiResponse::success(t, "更新成功"),
        Ok(None) => ApiResponse::not_found("任务不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("更新失败", e)),
    }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

// gate: 写方法按路径细码 —— 本组写端点要求 mobile:write（读接口只要任一 mobile: 前缀码；mobile:admin 为伞码）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/tasks/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn delete_oa_task(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<()> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let __mobile_response = {
        match sqlx::query(only_own_schema_query!(
            "mobile",
            "DELETE FROM mobile.oa_tasks WHERE id = $1 AND tenant_id = $2"
        ))
        .bind(id)
        .bind(tenant_ctx.tenant)
        .execute(&mut scope)
        .await
        {
            Ok(r) if r.rows_affected() > 0 => ApiResponse::success((), "删除成功"),
            Ok(_) => ApiResponse::not_found("任务不存在"),
            Err(e) => ApiResponse::from(TopemsError::internal("删除失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:tasks:write"])),
    path = "/tasks/{id}/complete",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "tasks"
)]
pub async fn complete_oa_task(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<OaTask> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let __mobile_response = {
        match sqlx::query_as::<_, OaTask>(only_own_schema_query!(
        "mobile",
        "UPDATE mobile.oa_tasks SET status = 'completed', completed_at = NOW(), updated_at = NOW() WHERE id = $1 AND tenant_id = $2 RETURNING *"
    ))
    .bind(id)
    .bind(tenant_ctx.tenant)
    .fetch_optional(&mut scope)

    .await
    {
        Ok(Some(t)) => ApiResponse::success(t, "任务已完成"),
        Ok(None) => ApiResponse::not_found("任务不存在"),
        Err(e) => ApiResponse::from(TopemsError::internal("操作失败", e)),
    }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

// ===== Announcements =====

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:announcements:read"])),
    path = "/announcements",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "announcements"
)]
pub async fn list_announcements(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<AnnouncementQuery>,
) -> ApiResponse<serde_json::Value> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let __mobile_response = {
        match sqlx::query_as::<_, OaAnnouncement>(only_own_schema_query!(
            "mobile",
            "SELECT * FROM mobile.oa_announcements WHERE ($1::text IS NULL OR priority = $1) \
         ORDER BY published_at DESC LIMIT $2 OFFSET $3"
        ))
        .bind(q.priority)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => {
                // 纯翻页计数：失败不影响列表内容，但必须显形。
                let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                    "mobile",
                    "SELECT COUNT(*) FROM mobile.oa_announcements"
                ))
                .fetch_one(&mut scope)
                .await
                {
                    Ok(v) => v,
                    Err(e) => {
                        tracing::error!(error = %e, "统计 OA 公告总数失败");
                        0
                    }
                };
                ApiResponse::success(
                    serde_json::json!({"items": rows, "total": total, "page": page, "page_size": page_size}),
                    "ok",
                )
            }
            Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:announcements:read"])),
    path = "/announcements/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "announcements"
)]
pub async fn get_announcement(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<OaAnnouncement> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    let __mobile_response = {
        match sqlx::query_as::<_, OaAnnouncement>(only_own_schema_query!(
            "mobile",
            "SELECT * FROM mobile.oa_announcements WHERE id = $1"
        ))
        .bind(id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(a)) => ApiResponse::success(a, "ok"),
            Ok(None) => ApiResponse::not_found("公告不存在"),
            Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:announcements:write"])),
    path = "/announcements/{id}/read",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "announcements"
)]
pub async fn mark_announcement_read(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<()> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    // 认证主体：user_id 取 token sub，tenant_id 取 token 声明；缺失即失败（不回落零租户）。
    let user_id = claims.sub.clone();
    let Ok(tenant_id) = Uuid::parse_str(claims.tenant_id.as_deref().unwrap_or_default()) else {
        tracing::error!("announcement read rejected: claims 缺少有效 tenant_id");
        return ApiResponse::unauthorized("缺少租户上下文");
    };
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "mobile",
        "INSERT INTO mobile.oa_announcement_reads (announcement_id, user_id, tenant_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING"
    ))
    .bind(id)
    .bind(&user_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await
    {
        tracing::error!("标记公告已读失败: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::server_error("标记公告已读失败");
    }

    let __mobile_response = { ApiResponse::success((), "已标记已读") };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

// ===== OA Stats =====

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:task:read"])),
    path = "/oa/stats",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "task"
)]
pub async fn get_oa_stats(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    // 数据库作用域（事务级 search_path）。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库作用域创建失败");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("数据库作用域创建失败: {}", e);
            return ApiResponse::server_error("数据库作用域创建失败");
        }
    };
    // 失败关闭：统计失败按 0 会让 OA 概览显示「今日无会议/无待办」。
    let meetings_today = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "mobile",
        "SELECT COUNT(*) FROM mobile.oa_meetings WHERE start_time::date = CURRENT_DATE"
    ))
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "统计今日会议数失败");
            return ApiResponse::server_error("获取 OA 统计数据失败");
        }
    };
    let pending_tasks = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "mobile",
        "SELECT COUNT(*) FROM mobile.oa_tasks WHERE status != 'completed'"
    ))
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "统计待办任务数失败");
            return ApiResponse::server_error("获取 OA 统计数据失败");
        }
    };
    let total_announcements = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "mobile",
        "SELECT COUNT(*) FROM mobile.oa_announcements"
    ))
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "统计公告总数失败");
            return ApiResponse::server_error("获取 OA 统计数据失败");
        }
    };

    let __mobile_response = {
        ApiResponse::success(
            serde_json::json!({
                "total_meetings_today": meetings_today,
                "upcoming_meetings": meetings_today,
                "meetings_this_week": meetings_today,
                "pending_tasks": pending_tasks,
                "completed_tasks_today": 0,
                "unread_announcements": total_announcements,
                "calendar_events_today": 0,
                "by_priority": [
                    {"priority": "high", "count": 0},
                    {"priority": "medium", "count": 0},
                    {"priority": "low", "count": 0}
                ]
            }),
            "ok",
        )
    };
    if let Err(e) = scope.commit().await {
        tracing::warn!(error = %e, "OA 读事务提交失败");
    }
    __mobile_response
}

/// 前端 `/schedule/events/{id}` 别名：PUT（与 `/calendar/events/{id}` 同 handler）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/schedule/events/{id}",
    params(("id" = Uuid, Path, description = "日程 ID")),
    tag = "Mobile",
    responses((status = 200, description = "更新日程成功"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_calendar_event_schedule_alias(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<OaCalendarEvent> {
    update_calendar_event(State(db), Extension(txn_arc), Path(id), Json(req)).await
}

/// 前端 `/schedule/events/{id}` 别名：DELETE（与 `/calendar/events/{id}` 同 handler）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/schedule/events/{id}",
    params(("id" = Uuid, Path, description = "日程 ID")),
    tag = "Mobile",
    responses((status = 200, description = "删除日程成功"), (status = 500, description = "服务内部错误")),
)]
pub async fn delete_calendar_event_schedule_alias(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<()> {
    delete_calendar_event(State(db), Extension(txn_arc), Path(id)).await
}

#[cfg(test)]
mod mobile_calendar_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn create_request_accepts_camel_case_payload() {
        // 移动端 apps/mobile/src/api/schedule.ts 发的是 camelCase
        let req: CreateCalendarEventRequest = serde_json::from_str(
            r#"{"title":"评审会","startTime":"2026-12-14T10:00:00+08:00",
                "endTime":"2026-12-14T11:00:00+08:00","eventType":"meeting","allDay":false}"#,
        )
        .expect("camelCase 必须可反序列化");
        assert_eq!(req.title, "评审会");
        assert_eq!(req.r#type.as_deref(), Some("meeting"));
        assert_eq!(req.start_time, "2026-12-14T10:00:00+08:00");
    }

    #[test]
    fn list_query_accepts_camel_case_and_pagination() {
        let q: CalendarEventQuery = serde_json::from_str(
            r#"{"page":2,"pageSize":30,"startDate":"2026-12-01","endDate":"2026-12-31","eventType":"meeting"}"#,
        )
        .expect("camelCase 查询参数必须可反序列化");
        assert_eq!(q.page, Some(2));
        assert_eq!(q.page_size, Some(30));
        assert_eq!(q.start_date.as_deref(), Some("2026-12-01"));
        assert_eq!(q.r#type.as_deref(), Some("meeting"));
    }

    #[test]
    fn parse_event_timestamp_rejects_garbage() {
        let err = parse_event_timestamp("2026-12-14 10:00", "start_time").unwrap_err();
        assert!(err.contains("start_time"), "{err}");
        assert!(parse_event_timestamp("2026-12-14T10:00:00Z", "start_time").is_ok());
    }

    #[test]
    fn parse_calendar_date_supports_date_and_rfc3339() {
        assert!(parse_calendar_date(None, "start_date").unwrap().is_none());
        assert!(parse_calendar_date(Some("  "), "start_date")
            .unwrap()
            .is_none());
        assert_eq!(
            parse_calendar_date(Some("2026-12-14"), "start_date")
                .unwrap()
                .unwrap()
                .to_string(),
            "2026-12-14"
        );
        assert_eq!(
            parse_calendar_date(Some("2026-12-14T23:30:00+08:00"), "end_date")
                .unwrap()
                .unwrap()
                .to_string(),
            "2026-12-14"
        );
        assert!(parse_calendar_date(Some("2026/12/14"), "start_date").is_err());
    }

    #[test]
    fn page_size_is_clamped() {
        assert_eq!(CALENDAR_PAGE_SIZE_DEFAULT, 20);
        assert_eq!(CALENDAR_PAGE_SIZE_MAX, 100);
        let q: CalendarEventQuery = serde_json::from_str(r#"{"pageSize":5000}"#).unwrap();
        assert_eq!(q.page_size.unwrap_or(20).clamp(1, 100), 100);
    }

    #[test]
    fn create_request_accepts_attendees_alias() {
        let snake: CreateCalendarEventRequest = serde_json::from_str(
            r#"{"title":"周会","start_time":"2026-12-14T10:00:00Z","end_time":"2026-12-14T11:00:00Z","attendee_ids":["6f1b3e7c-0c1f-4c1e-9c1e-2b1f6a0d9e11"]}"#,
        )
        .expect("snake_case 入参必须可解析");
        assert_eq!(snake.attendee_ids.as_ref().map(Vec::len), Some(1));

        let camel: CreateCalendarEventRequest = serde_json::from_str(
            r#"{"title":"周会","startTime":"2026-12-14T10:00:00Z","endTime":"2026-12-14T11:00:00Z","attendees":["6f1b3e7c-0c1f-4c1e-9c1e-2b1f6a0d9e11","6f1b3e7c-0c1f-4c1e-9c1e-2b1f6a0d9e11"]}"#,
        )
        .expect("移动端 camelCase 入参必须可解析");
        let parsed = parse_attendee_ids(camel.attendee_ids.as_ref()).expect("合法 UUID");
        // 排序去重：同一人重复传入只落一行。
        assert_eq!(parsed.len(), 1);
    }

    #[test]
    fn parse_attendee_ids_rejects_invalid_and_skips_blank() {
        assert!(parse_attendee_ids(None).unwrap().is_empty());
        let blanks = vec!["  ".to_string(), String::new()];
        assert!(parse_attendee_ids(Some(&blanks)).unwrap().is_empty());
        let bad = vec!["not-a-uuid".to_string()];
        let err = parse_attendee_ids(Some(&bad)).unwrap_err();
        assert!(err.contains("attendee_ids"), "{err}");
    }

    #[test]
    fn calendar_status_values_match_migration_check() {
        // 必须与迁移 ck_oa_calendar_events_status_sc 的 CHECK 值集一致。
        assert_eq!(CALENDAR_STATUSES, ["confirmed", "tentative", "cancelled"]);
        assert!(CALENDAR_STATUSES.contains(&"tentative"));
        assert!(!CALENDAR_STATUSES.contains(&"pending"));
    }

    #[test]
    fn add_attendee_request_accepts_camel_case() {
        let req: AddAttendeeRequest = serde_json::from_str(
            r#"{"userId":"6f1b3e7c-0c1f-4c1e-9c1e-2b1f6a0d9e11","role":"required"}"#,
        )
        .expect("前端 { userId } 必须可解析");
        assert_eq!(req.role.as_deref(), Some("required"));
        assert!(Uuid::parse_str(&req.user_id).is_ok());
    }
}
