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
}

#[derive(Debug, Deserialize)]
pub struct CalendarEventQuery {
    #[serde(alias = "startDate")]
    pub start_date: Option<String>,
    #[serde(alias = "endDate")]
    pub end_date: Option<String>,
    #[serde(alias = "eventType", alias = "type")]
    pub r#type: Option<String>,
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
    // 过滤条件：日期范围非法直接 400（与 list_calendar_events 同口径）。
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
    let status_filter = q.status.filter(|s| !s.trim().is_empty());
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let __mobile_response = {
        match sqlx::query_as::<_, OaMeeting>(only_own_schema_query!(
            "mobile",
            "SELECT * FROM mobile.oa_meetings WHERE deleted_at IS NULL \
             AND ($1::text IS NULL OR status = $1) \
             AND ($2::date IS NULL OR start_time::date >= $2) \
             AND ($3::date IS NULL OR start_time::date <= $3) \
             ORDER BY start_time DESC LIMIT $4 OFFSET $5"
        ))
        .bind(&status_filter)
        .bind(start_date)
        .bind(end_date)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => {
                // 与列表同条件计数：否则带筛选时 total 是全表数，前端分页器会按总数翻页。
                let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                    "mobile",
                    "SELECT COUNT(*) FROM mobile.oa_meetings WHERE deleted_at IS NULL \
                     AND ($1::text IS NULL OR status = $1) \
                     AND ($2::date IS NULL OR start_time::date >= $2) \
                     AND ($3::date IS NULL OR start_time::date <= $3)"
                ))
                .bind(&status_filter)
                .bind(start_date)
                .bind(end_date)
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
    // 时间严格解析：非法值直接 400，不再静默退化成 `Utc::now()` 把用户填的时间吃掉
    // （同文件 `parse_event_timestamp` 的既定口径，`list_calendar_events` 已按此实现）。
    let start = match parse_event_timestamp(&req.start_time, "start_time") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let end = match parse_event_timestamp(&req.end_time, "end_time") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if end <= start {
        return ApiResponse::bad_request("end_time 必须晚于 start_time");
    }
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
    // 前端 updateMeeting 传的是 Partial<CreateMeetingRequest>，type/start_time/end_time
    // 一直在请求体里但旧实现整段丢弃——改时间、改会议类型全部静默无效。
    let meeting_type = req.get("type").and_then(|v| v.as_str().map(String::from));
    let start_time = match req.get("start_time").and_then(|v| v.as_str()) {
        Some(raw) => match parse_event_timestamp(raw, "start_time") {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    let end_time = match req.get("end_time").and_then(|v| v.as_str()) {
        Some(raw) => match parse_event_timestamp(raw, "end_time") {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    if let (Some(s), Some(e)) = (start_time, end_time) {
        if e <= s {
            return ApiResponse::bad_request("end_time 必须晚于 start_time");
        }
    }
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let __mobile_response = {
        match sqlx::query_as::<_, OaMeeting>(only_own_schema_query!(
        "mobile",
        "UPDATE mobile.oa_meetings SET title = COALESCE($1, title), description = COALESCE($2, description), \
         status = COALESCE($3, status), location = COALESCE($4, location), video_url = COALESCE($5, video_url), \
         type = COALESCE($6, type), start_time = COALESCE($7, start_time), end_time = COALESCE($8, end_time), \
         updated_at = NOW() \
         WHERE id = $9 AND tenant_id = $10 \
           AND COALESCE($7, start_time) < COALESCE($8, end_time) RETURNING *"
    ))
    .bind(title)
    .bind(description)
    .bind(status)
    .bind(location)
    .bind(video_url)
    .bind(meeting_type)
    .bind(start_time)
    .bind(end_time)
    .bind(id)
    .bind(tenant_ctx.tenant)
    .fetch_optional(&mut scope)

    .await
    {
        Ok(Some(m)) => ApiResponse::success(m, "更新成功"),
        Ok(None) => {
            // 区分「会议不存在」与「只改一侧时间导致区间非法」。
            match sqlx::query_scalar::<_, bool>(only_own_schema_query!(
                "mobile",
                "SELECT EXISTS(SELECT 1 FROM mobile.oa_meetings WHERE id = $1 AND tenant_id = $2)"
            ))
            .bind(id)
            .bind(tenant_ctx.tenant)
            .fetch_one(&mut scope)
            .await
            {
                Ok(true) => ApiResponse::bad_request("end_time 必须晚于 start_time"),
                Ok(false) => ApiResponse::not_found("会议不存在"),
                Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
            }
        }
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

/// 把某个用户在 `attendees` 里的应答改成 `response`。
///
/// 参会/离开是**个人动作**，只改 `attendees` 里自己的那条，不触碰会议生命周期
/// 状态（旧实现把整场会议置为 in_progress/completed，一个人点「离开」全组都看到
/// 会议已结束）。`append_if_missing=false` 表示用户本不在名单里时保持原状（幂等）。
async fn set_attendee_response(
    scope: &mut ScopedTxn<'_>,
    meeting_id: Uuid,
    tenant: Uuid,
    user_id: &str,
    response: &str,
    append_if_missing: bool,
) -> Result<Option<OaMeeting>, sqlx::Error> {
    let current = sqlx::query_scalar::<_, Option<serde_json::Value>>(only_own_schema_query!(
        "mobile",
        "SELECT attendees FROM mobile.oa_meetings WHERE id = $1 AND tenant_id = $2 FOR UPDATE"
    ))
    .bind(meeting_id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await?;
    let Some(current) = current else {
        return Ok(None);
    };
    let mut attendees: Vec<serde_json::Value> = match current {
        Some(serde_json::Value::Array(items)) => items,
        _ => Vec::new(),
    };
    let stamp = Utc::now().to_rfc3339();
    let mut matched = false;
    for attendee in attendees.iter_mut() {
        if attendee.get("user_id").and_then(|v| v.as_str()) == Some(user_id) {
            matched = true;
            if let Some(obj) = attendee.as_object_mut() {
                obj.insert("response".to_string(), serde_json::json!(response));
                obj.insert("joined_at".to_string(), serde_json::json!(stamp.as_str()));
            }
        }
    }
    if !matched {
        if !append_if_missing {
            // 不在名单里：不改数据，直接返回会议当前状态。
            return sqlx::query_as::<_, OaMeeting>(only_own_schema_query!(
                "mobile",
                "SELECT * FROM mobile.oa_meetings WHERE id = $1 AND tenant_id = $2"
            ))
            .bind(meeting_id)
            .bind(tenant)
            .fetch_optional(&mut *scope)
            .await;
        }
        attendees.push(serde_json::json!({
            "user_id": user_id,
            "role": "guest",
            "response": response,
            "joined_at": stamp,
        }));
    }
    let attendees = serde_json::Value::Array(attendees);
    sqlx::query_as::<_, OaMeeting>(only_own_schema_query!(
        "mobile",
        "UPDATE mobile.oa_meetings SET attendees = $3, updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2 RETURNING *"
    ))
    .bind(meeting_id)
    .bind(tenant)
    .bind(&attendees)
    .fetch_optional(&mut *scope)
    .await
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
    Extension(claims): Extension<Claims>,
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
    // 参会只记录自己的应答与加入时间，不改会议状态（否则一个人「加入」全组都看到进行中）。
    let user_id = claims.sub.clone();
    let __mobile_response = {
        match set_attendee_response(
            &mut scope,
            id,
            tenant_ctx.tenant,
            &user_id,
            "accepted",
            true,
        )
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
    Extension(claims): Extension<Claims>,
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
    // 离开同样只改自己的应答，不改会议状态；不在名单里时幂等返回会议当前状态。
    let user_id = claims.sub.clone();
    let __mobile_response = {
        match set_attendee_response(
            &mut scope,
            id,
            tenant_ctx.tenant,
            &user_id,
            "declined",
            false,
        )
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
           AND ($4::text = '' OR type = $4)"
    ))
    .bind(tenant_ctx.tenant)
    .bind(start_date)
    .bind(end_date)
    .bind(&type_filter)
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
             ORDER BY start_time ASC LIMIT $5 OFFSET $6"
        ))
        .bind(tenant_ctx.tenant)
        .bind(start_date)
        .bind(end_date)
        .bind(&type_filter)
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

    // `total` 必须是同口径总行数，而不是「本页条数」——否则前端分页器永远只有 1 页。
    let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "mobile",
        "SELECT COUNT(*)::bigint FROM mobile.oa_calendar_events \
         WHERE tenant_id = $1 AND deleted_at IS NULL \
           AND ($2::text = '' OR start_time::date >= $2::date) \
           AND ($3::text = '' OR start_time::date <= $3::date)"
    ))
    .bind(tenant_ctx.tenant)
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
               AND ($2::text = '' OR start_time::date >= $2::date) \
               AND ($3::text = '' OR start_time::date <= $3::date) \
             ORDER BY start_time DESC LIMIT $4 OFFSET $5"
        ))
        .bind(tenant_ctx.tenant)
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

/// 我参与的事件（前端 GET /schedule/events/attending → 空列表占位，需 attendees 表）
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
pub async fn list_attending_events() -> ApiResponse<Vec<OaCalendarEvent>> {
    ApiResponse::success(Vec::new(), "ok")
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
    let status = payload
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("confirmed");
    let __mobile_response = {
        match sqlx::query(only_own_schema_query!(
        "mobile",
        "UPDATE mobile.oa_calendar_events SET updated_at = NOW() WHERE tenant_id = $1 AND id = $2"
    ))
        .bind(tenant_ctx.tenant)
        .bind(id)
        .execute(&mut scope)
        .await
        {
            Ok(_) => ApiResponse::success(
                (),
                &("事件状态已更新（占位：status=".to_owned() + status + "）"),
            ),
            Err(e) => ApiResponse::from(TopemsError::internal("更新失败", e)),
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "OA 事务提交失败");
        return ApiResponse::server_error("事务提交失败");
    }
    __mobile_response
}

/// 添加参与者（前端 POST /schedule/events/{id}/attendees → 占位兜底）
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
    Json(_payload): Json<serde_json::Value>,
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
        "UPDATE mobile.oa_calendar_events SET updated_at = NOW() WHERE tenant_id = $1 AND id = $2"
    ))
        .bind(tenant_ctx.tenant)
        .bind(id)
        .execute(&mut scope)
        .await
        {
            Ok(_) => ApiResponse::success((), "参与者已添加（占位实现，待 attendees 表）"),
            Err(e) => ApiResponse::from(TopemsError::internal("更新失败", e)),
        }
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
    axum::extract::Path((id, _user_id)): axum::extract::Path<(Uuid, String)>,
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
        "UPDATE mobile.oa_calendar_events SET updated_at = NOW() WHERE tenant_id = $1 AND id = $2"
    ))
        .bind(tenant_ctx.tenant)
        .bind(id)
        .execute(&mut scope)
        .await
        {
            Ok(_) => ApiResponse::success((), "参与者已移除（占位实现，待 attendees 表）"),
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
    let __mobile_response = {
        match sqlx::query_as::<_, OaCalendarEvent>(only_own_schema_query!(
        "mobile",
        "INSERT INTO mobile.oa_calendar_events (id, tenant_id, title, description, type, start_time, end_time, all_day, location, is_reminder, reminder_minutes, color, created_at, updated_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,NOW(),NOW()) RETURNING *"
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
    .fetch_one(&mut scope)

    .await
    {
        Ok(e) => ApiResponse::success(e, "创建成功"),
        Err(e) => ApiResponse::from(TopemsError::internal("创建失败", e)),
    }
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
    // 空串按「不筛选」处理：前端清空下拉常传空字符串，按字面值匹配会返回 0 条。
    let status_filter = q.status.filter(|s| !s.trim().is_empty());
    let priority_filter = q.priority.filter(|s| !s.trim().is_empty());
    let assignee_filter = q.assignee.filter(|s| !s.trim().is_empty());
    let project_filter = q.project_id.filter(|s| !s.trim().is_empty());
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let __mobile_response = {
        match sqlx::query_as::<_, OaTask>(only_own_schema_query!(
            "mobile",
            "SELECT * FROM mobile.oa_tasks WHERE deleted_at IS NULL \
             AND ($1::text IS NULL OR status = $1) \
             AND ($2::text IS NULL OR priority = $2) \
             AND ($3::text IS NULL OR assignee = $3) \
             AND ($4::text IS NULL OR project_id = $4) \
             ORDER BY created_at DESC LIMIT $5 OFFSET $6"
        ))
        .bind(&status_filter)
        .bind(&priority_filter)
        .bind(&assignee_filter)
        .bind(&project_filter)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => {
                // 与列表同条件计数：否则带筛选时 total 是全表数。
                let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                    "mobile",
                    "SELECT COUNT(*) FROM mobile.oa_tasks WHERE deleted_at IS NULL \
                     AND ($1::text IS NULL OR status = $1) \
                     AND ($2::text IS NULL OR priority = $2) \
                     AND ($3::text IS NULL OR assignee = $3) \
                     AND ($4::text IS NULL OR project_id = $4)"
                ))
                .bind(&status_filter)
                .bind(&priority_filter)
                .bind(&assignee_filter)
                .bind(&project_filter)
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
    // 截止时间严格解析：非法值 400，不再 `.ok()` 静默变成「无截止日」。
    let due = match req.due_date.as_deref() {
        Some(raw) => match parse_event_timestamp(raw, "due_date") {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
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
    // 前端 updateTask 传 Partial<CreateOaTaskRequest & {status}>，这三个字段旧实现整段丢弃。
    let due_date = match req.get("due_date").and_then(|v| v.as_str()) {
        Some(raw) => match parse_event_timestamp(raw, "due_date") {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    let tags = req.get("tags").cloned();
    let project_id = req
        .get("project_id")
        .and_then(|v| v.as_str().map(String::from));
    let Some(tenant_ctx) = topems_shared_auth::middleware::tenant::current_request_tenant() else {
        return ApiResponse::server_error("RLS context missing: 无租户上下文");
    };
    let __mobile_response = {
        match sqlx::query_as::<_, OaTask>(only_own_schema_query!(
        "mobile",
        "UPDATE mobile.oa_tasks SET title = COALESCE($1, title), description = COALESCE($2, description), \
         status = COALESCE($3, status), priority = COALESCE($4, priority), assignee = COALESCE($5, assignee), \
         due_date = COALESCE($6::timestamptz, due_date), tags = COALESCE($7::jsonb, tags), \
         project_id = COALESCE($8, project_id), \
         updated_at = NOW() WHERE id = $9 AND tenant_id = $10 RETURNING *"
    ))
    .bind(title)
    .bind(description)
    .bind(status)
    .bind(priority)
    .bind(assignee)
    .bind(due_date)
    .bind(tags)
    .bind(project_id)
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
    // 空串按「不筛选」处理（前端清空下拉常传空字符串）。
    let priority_filter = q.priority.filter(|s| !s.trim().is_empty());
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let __mobile_response = {
        match sqlx::query_as::<_, OaAnnouncement>(only_own_schema_query!(
            "mobile",
            "SELECT * FROM mobile.oa_announcements WHERE deleted_at IS NULL \
             AND ($1::text IS NULL OR priority = $1) \
             ORDER BY published_at DESC LIMIT $2 OFFSET $3"
        ))
        .bind(&priority_filter)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => {
                // 与列表同条件计数：否则带筛选时 total 是全表数。
                let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                    "mobile",
                    "SELECT COUNT(*) FROM mobile.oa_announcements WHERE deleted_at IS NULL \
                     AND ($1::text IS NULL OR priority = $1)"
                ))
                .bind(&priority_filter)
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

/// OA 概览的一次性标量统计结果（每条都来自真实表，不再用「今日会议数」复用多个字段）。
#[derive(sqlx::FromRow)]
struct OaStatsRow {
    meetings_today: i64,
    upcoming_meetings: i64,
    meetings_this_week: i64,
    pending_tasks: i64,
    completed_tasks_today: i64,
    unread_announcements: i64,
    calendar_events_today: i64,
}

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
    Extension(claims): Extension<Claims>,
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
    // 一次往返取全部标量，每个字段各查各的表，不再用「今日会议数」冒充本周/即将开始。
    let user_id = claims.sub.clone();
    let row = match sqlx::query_as::<_, OaStatsRow>(only_own_schema_query!(
        "mobile",
        r#"SELECT
            (SELECT COUNT(*) FROM mobile.oa_meetings
              WHERE deleted_at IS NULL AND start_time::date = CURRENT_DATE) AS meetings_today,
            (SELECT COUNT(*) FROM mobile.oa_meetings
              WHERE deleted_at IS NULL AND status = 'scheduled' AND start_time > NOW()) AS upcoming_meetings,
            (SELECT COUNT(*) FROM mobile.oa_meetings
              WHERE deleted_at IS NULL
                AND start_time >= date_trunc('week', NOW())
                AND start_time < date_trunc('week', NOW()) + interval '7 days') AS meetings_this_week,
            (SELECT COUNT(*) FROM mobile.oa_tasks
              WHERE deleted_at IS NULL AND status IN ('todo', 'in_progress')) AS pending_tasks,
            (SELECT COUNT(*) FROM mobile.oa_tasks
              WHERE deleted_at IS NULL AND status = 'completed'
                AND completed_at::date = CURRENT_DATE) AS completed_tasks_today,
            (SELECT COUNT(*) FROM mobile.oa_announcements a
              WHERE a.deleted_at IS NULL
                AND NOT EXISTS (
                  SELECT 1 FROM mobile.oa_announcement_reads r
                  WHERE r.announcement_id = a.id
                    AND r.tenant_id = a.tenant_id
                    AND r.user_id = $1
                )) AS unread_announcements,
            (SELECT COUNT(*) FROM mobile.oa_calendar_events
              WHERE deleted_at IS NULL AND start_time::date = CURRENT_DATE) AS calendar_events_today"#
    ))
    .bind(&user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "OA 统计查询失败");
            return ApiResponse::server_error("获取 OA 统计数据失败");
        }
    };
    // 待办按优先级分布，口径与 pending_tasks 完全一致，未出现的档位补 0。
    let priority_rows = match sqlx::query_as::<_, (String, i64)>(only_own_schema_query!(
        "mobile",
        "SELECT priority, COUNT(*) FROM mobile.oa_tasks \
         WHERE deleted_at IS NULL AND status IN ('todo', 'in_progress') GROUP BY priority"
    ))
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "统计待办任务优先级失败");
            return ApiResponse::server_error("获取 OA 统计数据失败");
        }
    };
    let count_of = |priority: &str| -> i64 {
        priority_rows
            .iter()
            .find(|(key, _)| key == priority)
            .map(|(_, count)| *count)
            .unwrap_or(0)
    };

    let __mobile_response = {
        ApiResponse::success(
            serde_json::json!({
                "total_meetings_today": row.meetings_today,
                "upcoming_meetings": row.upcoming_meetings,
                "meetings_this_week": row.meetings_this_week,
                "pending_tasks": row.pending_tasks,
                "completed_tasks_today": row.completed_tasks_today,
                "unread_announcements": row.unread_announcements,
                "calendar_events_today": row.calendar_events_today,
                "by_priority": [
                    {"priority": "urgent", "count": count_of("urgent")},
                    {"priority": "high", "count": count_of("high")},
                    {"priority": "medium", "count": count_of("medium")},
                    {"priority": "low", "count": count_of("low")}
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
}
