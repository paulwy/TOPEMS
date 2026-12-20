use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use topems_shared_auth::auth::AuthState;
use topems_shared_core::error::TopemsError;
use topems_shared_service_client::service_client::{
    api::hrm_api::{HrmApi, HrmCheckInRequest, HrmCheckOutRequest, HrmCreateLeaveRequest},
    TypedServiceClient,
};

use super::auth_utils::extract_user_id_from_token;
use crate::modules::contract_util::{downstream_error, unwrap_data};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceRecord {
    pub id: String,
    pub user_id: String,
    pub date: String,
    pub check_in_time: Option<String>,
    pub check_out_time: Option<String>,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttendanceStats {
    pub total_days: i64,
    pub present_days: i64,
    pub absent_days: i64,
    pub late_days: i64,
    pub overtime_hours: f64,
    pub total_work_hours: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaveApplication {
    pub id: String,
    pub user_id: String,
    pub leave_type: String,
    pub start_date: String,
    pub end_date: String,
    pub duration_days: f64,
    pub reason: Option<String>,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct AttendanceQueryParams {
    pub month: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct LeaveQueryParams {
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct MobileCheckInRequest {
    pub lat: f64,
    pub lng: f64,
    pub address: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MobileCheckOutRequest {
    pub lat: f64,
    pub lng: f64,
    pub address: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct MobileCreateLeaveRequest {
    pub leave_type: String,
    pub start_date: String,
    pub end_date: String,
    pub reason: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:attendance:read"])),
    path = "/attendance",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "attendance"
)]
pub async fn get_attendance_overview(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    match client.get_attendance_overview(&user_id).await {
        Ok(data) => (
            StatusCode::OK,
            ApiResponse::success(unwrap_data(data), "获取考勤概览成功"),
        ),
        Err(e) => {
            // HRM 上游未启动时优雅降级：返回零值概览，与 workbench.rs 兜底口径一致。
            tracing::warn!("调用HRM服务获取考勤概览失败（降级空概览）: {}", e);
            (
                StatusCode::OK,
                ApiResponse::success(
                    serde_json::json!({
                        "today_status": "not_checked_in",
                        "this_month_total": 0,
                        "this_month_present": 0,
                        "this_month_leave": 0,
                        "this_month_late": 0,
                        "this_month_absent": 0,
                        "annual_leave_remaining": 0,
                        "annual_leave_total": 0,
                    }),
                    "获取考勤概览成功（HRM 服务未接入，返回空态）",
                ),
            )
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:attendance:read"])),
    path = "/attendance/stats",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "attendance"
)]
pub async fn get_attendance_stats(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    match client.get_attendance_stats(&user_id).await {
        Ok(stats) => (
            StatusCode::OK,
            ApiResponse::success(unwrap_data(stats), "获取考勤统计成功"),
        ),
        Err(e) => {
            tracing::warn!("调用HRM服务获取考勤统计失败（降级空统计）: {}", e);
            (
                StatusCode::OK,
                ApiResponse::success(
                    serde_json::json!({
                        "total_days": 0, "present_days": 0, "absent_days": 0,
                        "late_days": 0, "overtime_hours": 0.0, "total_work_hours": 0.0,
                    }),
                    "获取考勤统计成功（HRM 服务未接入，返回空态）",
                ),
            )
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:attendance:read"])),
    path = "/attendance/records",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "attendance"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub async fn list_attendance_records(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
    Query(params): Query<AttendanceQueryParams>,
) -> impl IntoResponse {
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    let page = params.page.unwrap_or(1) as i32;
    let page_size = params.page_size.unwrap_or(20) as i32;

    match client
        .list_attendance_records(&user_id, params.month.as_deref(), page, page_size)
        .await
    {
        Ok(data) => (
            StatusCode::OK,
            ApiResponse::success(unwrap_data(data), "获取考勤记录成功"),
        ),
        Err(e) => {
            tracing::warn!("调用HRM服务获取考勤记录失败（降级空列表）: {}", e);
            (
                StatusCode::OK,
                ApiResponse::success(
                    serde_json::json!({ "items": [], "total": 0 }),
                    "获取考勤记录成功（HRM 服务未接入，返回空态）",
                ),
            )
        }
    }
}

/// 今日考勤（前端 GET /attendance/today → HRM 考勤记录按日期过滤）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/attendance/today",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn get_today_attendance(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    let today = chrono::Utc::now().date_naive().to_string(); // YYYY-MM-DD
    match client.list_attendance_records(&user_id, None, 1, 100).await {
        Ok(data) => {
            // HRM 返回可能是 { items: [...] } 或纯数组，兼容两种结构
            let records = if let Some(items) = data.get("items").and_then(|v| v.as_array()) {
                items.clone()
            } else if let Some(arr) = data.as_array() {
                arr.clone()
            } else {
                Vec::new()
            };

            let today_records: Vec<serde_json::Value> = records
                .into_iter()
                .filter(|r| {
                    r.get("date")
                        .and_then(|d| d.as_str())
                        .map(|d| d.starts_with(&today))
                        .unwrap_or(false)
                })
                .collect();

            (
                StatusCode::OK,
                ApiResponse::success(
                    serde_json::json!({ "items": today_records, "total": today_records.len() }),
                    "获取今日考勤成功",
                ),
            )
        }
        Err(e) => {
            tracing::warn!("调用HRM服务获取今日考勤失败（降级空列表）: {}", e);
            (
                StatusCode::OK,
                ApiResponse::success(
                    serde_json::json!({ "items": [], "total": 0 }),
                    "获取今日考勤成功（HRM 服务未接入，返回空态）",
                ),
            )
        }
    }
}

// ===== 死代码端点轻量兜底（2026-10-05，页面未调用，占位实现防 404）=====

/// 考勤统计（前端 GET /attendance/statistics → HRM 统计，上游未接入时降级空统计）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:attendance:read"])),
    path = "/api/mobile/attendance/statistics",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn get_attendance_statistics(
    State(_auth_state): State<AuthState>,
    State(_client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &_auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };
    (
        StatusCode::OK,
        ApiResponse::success(
            serde_json::json!({
                "period": "",
                "total_days": 0, "present_days": 0, "leave_days": 0,
                "late_days": 0, "early_leave_days": 0, "absent_days": 0,
                "business_trip_days": 0, "remote_days": 0,
                "avg_work_hours": 0.0, "total_overtime_hours": 0.0,
                "by_day": [],
            }),
            "获取考勤统计成功（HRM 服务未接入，返回空态）",
        ),
    )
}

/// 班次列表（前端 GET /attendance/shifts → HRM 班次，上游未接入时降级空列表）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:attendance:read"])),
    path = "/api/mobile/attendance/shifts",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn list_attendance_shifts(
    State(_auth_state): State<AuthState>,
    State(_client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &_auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };
    (
        StatusCode::OK,
        ApiResponse::success(
            serde_json::json!([]),
            "获取班次列表成功（HRM 服务未接入，返回空态）",
        ),
    )
}

/// 考勤记录详情（前端 GET /attendance/{id} → HRM 记录按 id 过滤）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/attendance/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn get_attendance_record_by_id(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    match client.list_attendance_records(&user_id, None, 1, 100).await {
        Ok(data) => {
            let records = if let Some(items) = data.get("items").and_then(|v| v.as_array()) {
                items.clone()
            } else if let Some(arr) = data.as_array() {
                arr.clone()
            } else {
                Vec::new()
            };
            let found = records
                .iter()
                .find(|r| r.get("id").and_then(|v| v.as_str()) == Some(id.as_str()));
            (
                StatusCode::OK,
                ApiResponse::success(
                    found.cloned().unwrap_or(serde_json::Value::Null),
                    "获取考勤记录详情成功",
                ),
            )
        }
        Err(e) => {
            tracing::warn!("调用HRM服务获取考勤记录详情失败（降级 null）: {}", e);
            (
                StatusCode::OK,
                ApiResponse::success(
                    serde_json::Value::Null,
                    "获取考勤记录详情成功（HRM 服务未接入，返回空态）",
                ),
            )
        }
    }
}

/// 移动端考勤写请求。前端字段是 camelCase（`checkInTime` / `checkOutTime` / `note`），
/// HRM 的入参是 snake_case（`check_in` / `check_out` / `notes`），这里一并接住。
#[derive(Debug, Clone, Default, Deserialize)]
pub struct MobileAttendancePayload {
    /// `YYYY-MM-DD` 或 RFC3339；新建必填。
    pub date: Option<String>,
    #[serde(alias = "checkIn", alias = "checkInTime", alias = "check_in_time")]
    pub check_in: Option<String>,
    #[serde(alias = "checkOut", alias = "checkOutTime", alias = "check_out_time")]
    pub check_out: Option<String>,
    pub status: Option<String>,
    #[serde(alias = "note")]
    pub notes: Option<String>,
    pub work_hours: Option<f64>,
}

/// `date` 兼容 `YYYY-MM-DD` 与 RFC3339，统一成 UTC 零点 / 给定时点。
fn parse_attendance_date(raw: &str) -> Option<chrono::DateTime<Utc>> {
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw) {
        return Some(dt.with_timezone(&Utc));
    }
    chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|d| d.and_utc())
}

/// 组装 HRM `CreateAttendanceRequest`。`date` 缺失或非法时返回原因，由 handler 转 400。
fn build_create_body(
    employee_id: Uuid,
    payload: &MobileAttendancePayload,
) -> Result<serde_json::Value, String> {
    let raw = payload
        .date
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "date 不能为空（支持 YYYY-MM-DD 或 RFC3339）".to_string())?;
    let date = parse_attendance_date(raw)
        .ok_or_else(|| format!("date 不是合法日期（支持 YYYY-MM-DD 或 RFC3339）：{raw}"))?;
    Ok(serde_json::json!({
        "employee_id": employee_id,
        "date": date.to_rfc3339(),
        "check_in": payload.check_in,
        "check_out": payload.check_out,
        "status": payload.status,
        "work_hours": payload.work_hours,
        "notes": payload.notes,
    }))
}

/// 组装 HRM `UpdateAttendanceRequest`：只带本次真要改的字段，
/// 不把未提供的字段写成 null（否则 HRM 侧会把既有值覆盖为空）。
fn build_update_body(payload: &MobileAttendancePayload) -> serde_json::Value {
    let mut body = serde_json::Map::new();
    if let Some(v) = payload.check_in.as_ref() {
        body.insert("check_in".to_string(), serde_json::json!(v));
    }
    if let Some(v) = payload.check_out.as_ref() {
        body.insert("check_out".to_string(), serde_json::json!(v));
    }
    if let Some(v) = payload.status.as_ref() {
        body.insert("status".to_string(), serde_json::json!(v));
    }
    if let Some(v) = payload.notes.as_ref() {
        body.insert("notes".to_string(), serde_json::json!(v));
    }
    if let Some(v) = payload.work_hours {
        body.insert("work_hours".to_string(), serde_json::json!(v));
    }
    serde_json::Value::Object(body)
}

/// 从 HRM 返回的考勤记录里取 `employee_id`（兼容蛇形/驼峰与字符串/对象）：
/// list 口径是 `{"items":[...]}`，详情口径是 `{"data": {...}}`。
fn extract_employee_id(value: &serde_json::Value) -> Option<Uuid> {
    fn pick(v: &serde_json::Value) -> Option<Uuid> {
        ["employee_id", "employeeId"]
            .iter()
            .find_map(|k| v.get(*k))
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok())
    }
    let data = value.get("data").unwrap_or(value);
    pick(data).or_else(|| {
        data.get("items")
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first())
            .and_then(pick)
    })
}

/// 新建考勤记录：按登录用户解析员工档案后写入 HRM。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/attendance",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数非法或当前账号未绑定员工档案"),
        (status = 500, description = "Internal server error")
    )
)]
pub async fn create_attendance_record(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
    Json(payload): Json<MobileAttendancePayload>,
) -> impl IntoResponse {
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };
    let employee_id = match resolve_employee_id(&client, &user_id).await {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let body = match build_create_body(employee_id, &payload) {
        Ok(body) => body,
        Err(msg) => return (StatusCode::BAD_REQUEST, ApiResponse::bad_request(&msg)),
    };
    match client.create_attendance_record(&body).await {
        Ok(data) => (StatusCode::OK, ApiResponse::success(data, "考勤记录已登记")),
        Err(e) => (StatusCode::OK, downstream_error(&e, "新建考勤记录")),
    }
}

/// 更新考勤记录：只允许改本人档案下的记录。
#[utoipa::path(
    put,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/attendance/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 403, description = "无权修改他人考勤记录"),
        (status = 404, description = "Not found")
    )
)]
pub async fn update_attendance_record(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(payload): Json<MobileAttendancePayload>,
) -> impl IntoResponse {
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };
    let record_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                ApiResponse::bad_request("考勤记录 ID 不是合法 UUID"),
            );
        }
    };
    let employee_id = match resolve_employee_id(&client, &user_id).await {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match ensure_own_record(&client, record_id, employee_id).await {
        Ok(()) => {}
        Err(resp) => return resp,
    }
    let body = build_update_body(&payload);
    if body.as_object().is_some_and(|o| o.is_empty()) {
        return (
            StatusCode::BAD_REQUEST,
            ApiResponse::bad_request(
                "没有可更新的字段（check_in/check_out/status/notes/work_hours）",
            ),
        );
    }
    match client.update_attendance_record(record_id, &body).await {
        Ok(data) => (StatusCode::OK, ApiResponse::success(data, "考勤记录已更新")),
        Err(e) => (StatusCode::OK, downstream_error(&e, "更新考勤记录")),
    }
}

/// 删除考勤记录（软删）：同样只允许本人档案下的记录。
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/attendance/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 403, description = "无权删除他人考勤记录"),
        (status = 404, description = "Not found")
    )
)]
pub async fn delete_attendance_record(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };
    let record_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                ApiResponse::bad_request("考勤记录 ID 不是合法 UUID"),
            );
        }
    };
    let employee_id = match resolve_employee_id(&client, &user_id).await {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match ensure_own_record(&client, record_id, employee_id).await {
        Ok(()) => {}
        Err(resp) => return resp,
    }
    match client.delete_attendance_record(record_id).await {
        Ok(data) => (StatusCode::OK, ApiResponse::success(data, "考勤记录已删除")),
        Err(e) => (StatusCode::OK, downstream_error(&e, "删除考勤记录")),
    }
}

/// IAM user_id → HRM 员工档案。未绑定（或员工已删除）时返回 400 而不是写一条无主的考勤。
async fn resolve_employee_id(
    client: &TypedServiceClient<HrmApi>,
    user_id: &str,
) -> Result<Uuid, (StatusCode, ApiResponse<serde_json::Value>)> {
    let parsed = Uuid::parse_str(user_id.trim()).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            ApiResponse::bad_request("登录态里的用户 ID 不是合法 UUID"),
        )
    })?;
    match client.get_directory_by_user(parsed).await {
        Ok(Some(entry)) => Ok(entry.employee_id),
        Ok(None) => Err((
            StatusCode::BAD_REQUEST,
            ApiResponse::bad_request(
                "当前账号未绑定员工档案，无法登记考勤：请先在 HRM 绑定员工与账号",
            ),
        )),
        Err(e) => Err((StatusCode::OK, downstream_error(&e, "查询员工档案"))),
    }
}

/// 校验记录归属：查不到 → 404；员工不一致 → 403。
async fn ensure_own_record(
    client: &TypedServiceClient<HrmApi>,
    record_id: Uuid,
    employee_id: Uuid,
) -> Result<(), (StatusCode, ApiResponse<serde_json::Value>)> {
    match client.get_attendance_record(record_id).await {
        Ok(value) => match extract_employee_id(&value) {
            Some(owner) if owner == employee_id => Ok(()),
            Some(_) => Err((
                StatusCode::FORBIDDEN,
                ApiResponse::error(403, "无权操作他人的考勤记录"),
            )),
            None => Err((
                StatusCode::NOT_FOUND,
                ApiResponse::not_found("考勤记录不存在"),
            )),
        },
        Err(e) => Err((StatusCode::OK, downstream_error(&e, "查询考勤记录"))),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:attendance:write"])),
    path = "/attendance/check-in",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "attendance"
)]
pub async fn check_in(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
    Json(req): Json<MobileCheckInRequest>,
) -> impl IntoResponse {
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    let request = HrmCheckInRequest {
        user_id,
        lat: req.lat,
        lng: req.lng,
        address: req.address,
    };

    match client.check_in(&request).await {
        Ok(record) => (StatusCode::OK, ApiResponse::success(record, "打卡成功")),
        Err(e) => {
            // 4xx 业务错误透传；连接失败/5xx 降级为 503 未接入
            if let TopemsError::ServiceError { status_code, .. } = &e {
                if (400..500).contains(status_code) {
                    let resp = downstream_error(&e, "打卡失败");
                    let sc = StatusCode::from_u16(resp.code).unwrap_or(StatusCode::BAD_REQUEST);
                    return (sc, resp);
                }
            }
            tracing::warn!("调用HRM服务打卡失败（降级503未接入）: {}", e);
            (
                StatusCode::SERVICE_UNAVAILABLE,
                ApiResponse::unavailable("上游服务未接入：HRM，打卡未执行"),
            )
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:attendance:write"])),
    path = "/attendance/check-out",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "attendance"
)]
pub async fn check_out(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
    Json(req): Json<MobileCheckOutRequest>,
) -> impl IntoResponse {
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    let request = HrmCheckOutRequest {
        user_id,
        lat: req.lat,
        lng: req.lng,
        address: req.address,
    };

    match client.check_out(&request).await {
        Ok(record) => (StatusCode::OK, ApiResponse::success(record, "下班打卡成功")),
        Err(e) => {
            // 4xx 业务错误透传；连接失败/5xx 降级为 503 未接入
            if let TopemsError::ServiceError { status_code, .. } = &e {
                if (400..500).contains(status_code) {
                    let resp = downstream_error(&e, "下班打卡失败");
                    let sc = StatusCode::from_u16(resp.code).unwrap_or(StatusCode::BAD_REQUEST);
                    return (sc, resp);
                }
            }
            tracing::warn!("调用HRM服务下班打卡失败（降级503未接入）: {}", e);
            (
                StatusCode::SERVICE_UNAVAILABLE,
                ApiResponse::unavailable("上游服务未接入：HRM，下班打卡未执行"),
            )
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:attendance:read"])),
    path = "/attendance/leaves",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "attendance"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub async fn list_leave_applications(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
    Query(params): Query<LeaveQueryParams>,
) -> impl IntoResponse {
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    let page = params.page.unwrap_or(1) as i32;
    let page_size = params.page_size.unwrap_or(20) as i32;

    match client
        .list_leave_applications(&user_id, params.status.as_deref(), page, page_size)
        .await
    {
        Ok(data) => (
            StatusCode::OK,
            ApiResponse::success(unwrap_data(data), "获取请假申请成功"),
        ),
        Err(e) => {
            tracing::warn!("调用HRM服务获取请假申请失败（降级空列表）: {}", e);
            (
                StatusCode::OK,
                ApiResponse::success(
                    serde_json::json!({ "items": [], "total": 0 }),
                    "获取请假申请成功（HRM 服务未接入，返回空态）",
                ),
            )
        }
    }
}

// gate: 写方法按路径细码 —— 本组写端点要求 mobile:write（读接口只要任一 mobile: 前缀码；mobile:admin 为伞码）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/attendance/leaves",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn apply_leave(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
    Json(req): Json<MobileCreateLeaveRequest>,
) -> impl IntoResponse {
    let user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                ApiResponse::unauthorized("未授权"),
            );
        }
    };

    #[allow(clippy::cast_precision_loss, clippy::as_conversions)]
    let days = (chrono::NaiveDate::parse_from_str(&req.end_date, "%Y-%m-%d")
        .unwrap_or_else(|_| chrono::Local::now().date_naive())
        - chrono::NaiveDate::parse_from_str(&req.start_date, "%Y-%m-%d")
            .unwrap_or_else(|_| chrono::Local::now().date_naive()))
    .num_days()
    .max(1) as f64;

    let request = HrmCreateLeaveRequest {
        employee_id: None,
        user_id: Some(user_id.clone()),
        leave_type: req.leave_type,
        start_date: req.start_date,
        end_date: req.end_date,
        days,
        reason: req.reason,
    };

    match client.apply_leave(&request).await {
        Ok(application) => (
            StatusCode::OK,
            ApiResponse::success(application, "请假申请提交成功"),
        ),
        Err(e) => {
            tracing::warn!("调用HRM服务提交请假申请失败（降级503未接入）: {}", e);
            (
                StatusCode::SERVICE_UNAVAILABLE,
                ApiResponse::unavailable("上游服务未接入：HRM，请假申请未执行"),
            )
        }
    }
}

#[cfg(test)]
mod mobile_attendance_write_tests {
    use super::*;

    fn payload(date: Option<&str>) -> MobileAttendancePayload {
        MobileAttendancePayload {
            date: date.map(str::to_string),
            check_in: Some("09:00".to_string()),
            check_out: Some("18:00".to_string()),
            status: Some("normal".to_string()),
            notes: Some("补录".to_string()),
            work_hours: Some(8.0),
        }
    }

    #[test]
    fn camel_case_payload_is_accepted() {
        let p: MobileAttendancePayload = serde_json::from_str(
            r#"{"date":"2026-12-14","checkInTime":"09:00","checkOutTime":"18:00","note":"补录"}"#,
        )
        .expect("可反序列化");
        assert_eq!(p.check_in.as_deref(), Some("09:00"));
        assert_eq!(p.check_out.as_deref(), Some("18:00"));
        assert_eq!(p.notes.as_deref(), Some("补录"));
    }

    #[test]
    fn create_body_requires_date() {
        let employee = Uuid::new_v4();
        let err = build_create_body(employee, &MobileAttendancePayload::default()).unwrap_err();
        assert!(err.contains("date"));
        let err = build_create_body(employee, &payload(Some("2026-13-01"))).unwrap_err();
        assert!(err.contains("合法日期"), "非法日期必须报错：{err}");
    }

    #[test]
    fn create_body_date_only_becomes_midnight_utc() {
        let employee = Uuid::new_v4();
        let body = build_create_body(employee, &payload(Some("2026-12-14"))).expect("合法");
        assert_eq!(body["employee_id"], serde_json::json!(employee));
        assert_eq!(body["date"], serde_json::json!("2026-12-14T00:00:00+00:00"));
        assert_eq!(body["check_in"], serde_json::json!("09:00"));
    }

    #[test]
    fn create_body_keeps_rfc3339_instant() {
        let employee = Uuid::new_v4();
        let body =
            build_create_body(employee, &payload(Some("2026-12-14T08:30:00+08:00"))).expect("合法");
        assert_eq!(body["date"], serde_json::json!("2026-12-14T00:30:00+00:00"));
    }

    #[test]
    fn update_body_only_carries_given_fields() {
        let sparse = MobileAttendancePayload {
            check_in: Some("09:05".to_string()),
            ..Default::default()
        };
        let body = build_update_body(&sparse);
        assert_eq!(body, serde_json::json!({"check_in": "09:05"}));
        assert!(build_update_body(&MobileAttendancePayload::default())
            .as_object()
            .is_some_and(|o| o.is_empty()));
    }

    #[test]
    fn extract_employee_id_handles_envelope_and_items() {
        let id = Uuid::new_v4();
        let direct = serde_json::json!({"data": {"employee_id": id.to_string()}});
        assert_eq!(extract_employee_id(&direct), Some(id));
        let items = serde_json::json!({"items": [{"employeeId": id.to_string()}]});
        assert_eq!(extract_employee_id(&items), Some(id));
        assert_eq!(
            extract_employee_id(&serde_json::json!({"data": null})),
            None
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip<T: Serialize + for<'de> Deserialize<'de>>(item: &T) {
        let json = serde_json::to_string(item).unwrap();
        let v1: serde_json::Value = serde_json::from_str(&json).unwrap();
        let back: T = serde_json::from_str(&json).unwrap();
        // roundtrip verified by JSON comparison
        let json2 = serde_json::to_string(&back).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&json2).unwrap();
        assert_eq!(v1, v2);
    }

    #[test]
    fn attendance_record_roundtrip() {
        roundtrip(&AttendanceRecord {
            id: "1".into(),
            user_id: "u1".into(),
            date: "2026-01-01".into(),
            check_in_time: Some("09:00".into()),
            check_out_time: Some("18:00".into()),
            status: "normal".into(),
            created_at: "2026-01-01T09:00:00Z".into(),
            updated_at: "2026-01-01T18:00:00Z".into(),
        });
    }

    #[test]
    fn attendance_stats_roundtrip() {
        roundtrip(&AttendanceStats {
            total_days: 22,
            present_days: 20,
            absent_days: 1,
            late_days: 1,
            overtime_hours: 8.0,
            total_work_hours: 176.0,
        });
    }

    #[test]
    fn leave_application_roundtrip() {
        roundtrip(&LeaveApplication {
            id: "1".into(),
            user_id: "u1".into(),
            leave_type: "annual".into(),
            start_date: "2026-02-01".into(),
            end_date: "2026-02-03".into(),
            duration_days: 3.0,
            reason: None,
            status: "approved".into(),
            created_at: "2026-01-20T10:00:00Z".into(),
            updated_at: "2026-01-21T08:00:00Z".into(),
        });
    }
}

/// 前端 `clock-in` 别名：POST /api/mobile/attendance/clock-in（与 check-in 同 handler）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/attendance/clock-in",
    tag = "mobile",
    responses((status = 200, description = "OK")),
)]
pub async fn check_in_clock_alias(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
    Json(req): Json<MobileCheckInRequest>,
) -> impl IntoResponse {
    check_in(State(auth_state), State(client), headers, Json(req)).await
}

/// 前端 `clock-out` 别名：POST /api/mobile/attendance/clock-out（与 check-out 同 handler）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/attendance/clock-out",
    tag = "mobile",
    responses((status = 200, description = "OK")),
)]
pub async fn check_out_clock_alias(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
    Json(req): Json<MobileCheckOutRequest>,
) -> impl IntoResponse {
    check_out(State(auth_state), State(client), headers, Json(req)).await
}

/// 前端 `/attendance/overview` 别名：GET（与 `/attendance` 同 handler）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/attendance/overview",
    tag = "mobile",
    responses((status = 200, description = "OK")),
)]
pub async fn attendance_overview_alias(
    State(auth_state): State<AuthState>,
    State(client): State<TypedServiceClient<HrmApi>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    get_attendance_overview(State(auth_state), State(client), headers).await
}
