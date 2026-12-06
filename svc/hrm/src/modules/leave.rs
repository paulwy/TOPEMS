use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::*,
    Json, Router,
};
use bigdecimal::BigDecimal;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use utoipa::ToSchema;
use uuid::Uuid;

use super::leave_status::{LeaveApprovalStatus, LeaveRecordStatus};
use super::ApiState;
use crate::modules::audit::log_audit_event;
use crate::shared::db_error::classify_write_violation;
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow, ToSchema)]
pub struct LeaveRequest {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub leave_type: String,
    pub start_date: chrono::DateTime<chrono::Utc>,
    pub end_date: chrono::DateTime<chrono::Utc>,
    pub days: BigDecimal,
    pub reason: Option<String>,
    pub status: String,
    pub approver_id: Option<Uuid>,
    pub approved_at: Option<chrono::DateTime<chrono::Utc>>,
    pub rejection_reason: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

/// 响应归一：`status` 列落库值必须属于枚举集合，未知历史值回落到默认态
fn normalize_leave(mut leave: LeaveRequest) -> LeaveRequest {
    leave.status = LeaveRecordStatus::normalize(&leave.status).to_string();
    leave
}

/// 兼容前端日期字符串（"2026-10-05"）与 RFC3339 时间戳
fn deserialize_date<'de, D>(deserializer: D) -> Result<chrono::DateTime<chrono::Utc>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let s = String::deserialize(deserializer)?;
    chrono::DateTime::parse_from_rfc3339(&s)
        .map(|d| d.with_timezone(&chrono::Utc))
        .or_else(|_| {
            chrono::NaiveDate::parse_from_str(&s, "%Y-%m-%d").map(|d| {
                d.and_hms_opt(0u32, 0u32, 0u32)
                    .unwrap_or(chrono::NaiveDateTime::MIN)
                    .and_utc()
            })
        })
        .map_err(serde::de::Error::custom)
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct CreateLeaveRequest {
    pub employee_id: Option<Uuid>,
    pub user_id: Option<String>,
    pub leave_type: String,
    #[serde(deserialize_with = "deserialize_date")]
    pub start_date: chrono::DateTime<chrono::Utc>,
    #[serde(deserialize_with = "deserialize_date")]
    pub end_date: chrono::DateTime<chrono::Utc>,
    pub days: BigDecimal,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct UpdateLeaveRequest {
    pub leave_type: Option<String>,
    pub start_date: Option<chrono::DateTime<chrono::Utc>>,
    pub end_date: Option<chrono::DateTime<chrono::Utc>>,
    pub days: Option<BigDecimal>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ApproveLeaveRequest {
    pub approver_id: Uuid,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RejectLeaveRequest {
    pub approver_id: Uuid,
    pub reason: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QueryParams {
    pub page: Option<i64>,
    #[serde(alias = "page_size")]
    pub page_size: Option<i64>,
    pub employee_id: Option<Uuid>,
    pub user_id: Option<String>,
    pub status: Option<String>,
}

/// 统一解析 user_id -> employee_id（与 attendance 模块同口径）
async fn resolve_leave_employee_id(
    db: &topems_shared_db::scope::Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    user_id: Option<&str>,
    employee_id: Option<Uuid>,
) -> Result<Option<Uuid>, TopemsError> {
    let mut scope = db
        .scope_with(txn)
        .await
        .map_err(|e| TopemsError::Internal(format!("建立休假员工解析作用域失败: {e}")))?;
    if let Some(uid) = user_id {
        sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM hrm.employees WHERE user_id = $1::uuid AND deleted_at IS NULL LIMIT 1",
        )
        .bind(uid)
        .fetch_optional(&mut scope)
        .await
        .map_err(|e| TopemsError::ValidationFailed(format!("user_id 解析 employee_id 失败: {}", e)))
    } else {
        Ok(employee_id.filter(|e| !e.is_nil()))
    }
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/leaves", get(list_leaves).post(create_leave))
        .route(
            "/leaves/{id}",
            get(get_leave).put(update_leave).delete(delete_leave),
        )
        .route("/leaves/{id}/approve", put(approve_leave))
        .route("/leaves/{id}/reject", put(reject_leave))
}

#[utoipa::path(
    get,
    path = "/leaves",
    tag = "leave",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页大小"),
        ("employee_id" = Option<Uuid>, Query, description = "员工ID"),
        ("status" = Option<String>, Query, description = "状态")
    ),
    responses(
        (status = 200, description = "获取请假记录列表成功", body = serde_json::Value),
        (status = 500, description = "服务器错误")
    ),
    security(("bearerAuth" = []))
)]
pub async fn list_leaves(
    State(state): State<ApiState>,
    Query(params): Query<QueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(10).min(100);
    let offset = (page - 1) * page_size;

    let emp_id = match resolve_leave_employee_id(
        &state.db,
        txn,
        params.user_id.as_deref(),
        params.employee_id,
    )
    .await
    {
        Ok(eid) => eid,
        Err(msg) => {
            tracing::error!("解析员工信息失败: {}", msg);
            return ApiResponse::<serde_json::Value>::server_error("解析员工信息失败");
        }
    };
    let status_filter: Option<String> =
        match LeaveRecordStatus::parse_filter(params.status.as_deref()) {
            Ok(Some(status)) => Some(status.as_db_str().to_string()),
            Ok(None) => None,
            Err(_) => {
                return ApiResponse::<serde_json::Value>::error(
                    400,
                    "status 取值非法，允许 pending/approved/rejected/cancelled",
                )
            }
        };

    let result = sqlx::query_as::<_, LeaveRequest>(
        only_own_schema_query!("hrm", r#"
        SELECT id, employee_id, leave_type, start_date::timestamptz AS start_date, end_date::timestamptz AS end_date, days, reason, status, approver_id, approval_date::timestamptz AS approved_at, rejection_reason, created_at, updated_at
        FROM hrm.leave_records
        WHERE deleted_at IS NULL
          AND ($1::uuid IS NULL OR employee_id = $1)
          AND ($2::text IS NULL OR status = $2)
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#),
    )
    .bind(emp_id)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "hrm",
                r#"
                SELECT COUNT(*) FROM hrm.leave_records
                WHERE deleted_at IS NULL AND ($1::uuid IS NULL OR employee_id = $1)
                  AND ($2::text IS NULL OR status = $2)
                "#
            ))
            .bind(emp_id)
            .bind(&status_filter)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);
            let items: Vec<LeaveRequest> = items.into_iter().map(normalize_leave).collect();

            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "查询成功",
            )
        }
        Err(e) => {
            tracing::error!("查询请假列表失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("查询请假列表失败")
        }
    }
}

#[utoipa::path(
    post,
    path = "/leaves",
    tag = "leave",
    request_body = CreateLeaveRequest,
    responses(
        (status = 200, description = "请假记录创建成功", body = LeaveRequest),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 403, description = "权限不足"),
        (status = 500, description = "服务器错误")
    ),
    security(("bearerAuth" = []))
)]
pub async fn create_leave(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateLeaveRequest>,
) -> ApiResponse<LeaveRequest> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let employee_id =
        match resolve_leave_employee_id(&state.db, txn, req.user_id.as_deref(), req.employee_id)
            .await
        {
            Ok(Some(eid)) => eid,
            Ok(None) => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "员工ID不能为空".to_string(),
                ))
            }
            Err(msg) => {
                tracing::error!("解析员工信息失败: {}", msg);
                return ApiResponse::from(TopemsError::Internal("解析员工信息失败".to_string()));
            }
        };

    if req.leave_type.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "请假类型不能为空".to_string(),
        ));
    }

    let id = Uuid::new_v4();
    let now = Utc::now();
    let org_id = match claims
        .tenant_id
        .as_ref()
        .and_then(|s| Uuid::parse_str(s).ok())
        .filter(|t| !t.is_nil())
    {
        Some(t) => t,
        None => return ApiResponse::error(400, "缺少租户上下文：拒绝创建请假记录"),
    };

    let result = sqlx::query_as::<_, LeaveRequest>(
        only_own_schema_query!("hrm", r#"
        INSERT INTO hrm.leave_records (id, employee_id, leave_type, start_date, end_date, days, reason, status, tenant_id, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        RETURNING id, employee_id, leave_type, start_date::timestamptz AS start_date, end_date::timestamptz AS end_date, days, reason, status, approver_id, approval_date::timestamptz AS approved_at, rejection_reason, created_at, updated_at
        "#)
    )
    .bind(id)
    .bind(employee_id)
    .bind(&req.leave_type)
    .bind(req.start_date)
    .bind(req.end_date)
    .bind(&req.days)
    .bind(&req.reason)
    .bind(LeaveRecordStatus::DEFAULT.as_db_str())
    .bind(org_id)
    .bind(now)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(leave) => (
            ApiResponse::success(normalize_leave(leave.clone()), "请假申请提交成功"),
            "success",
            None,
        ),
        Err(e) => {
            tracing::error!("创建请假申请失败: {}", e);
            let err = classify_write_violation(&e)
                .unwrap_or_else(|| TopemsError::Internal("创建请假申请失败".to_string()));
            (ApiResponse::from(err), "error", Some(e.to_string()))
        }
    };

    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(leave) = &result {
        serde_json::to_value(leave).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "create".to_string(),
        "leave".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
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

#[utoipa::path(
    get,
    path = "/leaves/{id}",
    tag = "leave",
    params(
        ("id" = Uuid, Path, description = "请假记录ID")
    ),
    responses(
        (status = 200, description = "获取请假记录成功", body = LeaveRequest),
        (status = 404, description = "请假记录不存在"),
        (status = 500, description = "服务器错误")
    ),
    security(("bearerAuth" = []))
)]
pub async fn get_leave(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<LeaveRequest> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query_as::<_, LeaveRequest>(
        only_own_schema_query!("hrm", "SELECT id, employee_id, leave_type, start_date::timestamptz AS start_date, end_date::timestamptz AS end_date, days, reason, status, approver_id, approval_date::timestamptz AS approved_at, rejection_reason, created_at, updated_at FROM hrm.leave_records WHERE deleted_at IS NULL AND id = $1")
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(leave)) => ApiResponse::success(normalize_leave(leave), "查询成功"),
        Ok(None) => ApiResponse::<LeaveRequest>::not_found("请假申请不存在"),
        Err(e) => {
            tracing::error!("查询请假申请失败: {}", e);
            ApiResponse::<LeaveRequest>::server_error("查询请假申请失败")
        }
    }
}

#[utoipa::path(
    put,
    path = "/leaves/{id}",
    tag = "leave",
    params(
        ("id" = Uuid, Path, description = "请假记录ID")
    ),
    request_body = UpdateLeaveRequest,
    responses(
        (status = 200, description = "请假记录更新成功", body = LeaveRequest),
        (status = 400, description = "请求参数错误"),
        (status = 404, description = "请假记录不存在"),
        (status = 500, description = "服务器错误")
    ),
    security(("bearerAuth" = []))
)]
pub async fn update_leave(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateLeaveRequest>,
) -> ApiResponse<LeaveRequest> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let now = Utc::now();

    let result = sqlx::query_as::<_, LeaveRequest>(
        only_own_schema_query!("hrm", r#"
        UPDATE hrm.leave_records
        SET
            leave_type = COALESCE($1, leave_type),
            start_date = COALESCE($2, start_date),
            end_date = COALESCE($3, end_date),
            days = COALESCE($4, days),
            reason = COALESCE($5, reason),
            updated_at = $6
        WHERE id = $7 AND status = $8
        RETURNING id, employee_id, leave_type, start_date::timestamptz AS start_date, end_date::timestamptz AS end_date, days, reason, status, approver_id, approval_date::timestamptz AS approved_at, rejection_reason, created_at, updated_at
        "#)
    )
    .bind(&req.leave_type)
    .bind(req.start_date)
    .bind(req.end_date)
    .bind(&req.days)
    .bind(&req.reason)
    .bind(now)
    .bind(id)
    .bind(LeaveRecordStatus::Pending.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(leave)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(normalize_leave(leave), "请假申请更新成功")
        }
        Ok(None) => ApiResponse::<LeaveRequest>::not_found("请假申请不存在或已处理"),
        Err(e) => {
            tracing::error!("更新请假申请失败: {}", e);
            let err = classify_write_violation(&e)
                .unwrap_or_else(|| TopemsError::Internal("更新请假申请失败".to_string()));
            ApiResponse::<LeaveRequest>::from(err)
        }
    }
}

#[utoipa::path(
    delete,
    path = "/leaves/{id}",
    tag = "leave",
    params(
        ("id" = Uuid, Path, description = "请假记录ID")
    ),
    responses(
        (status = 200, description = "请假记录删除成功", body = String),
        (status = 404, description = "请假记录不存在"),
        (status = 500, description = "服务器错误")
    ),
    security(("bearerAuth" = []))
)]
pub async fn delete_leave(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query(only_own_schema_query!(
        "hrm",
        "UPDATE hrm.leave_records SET deleted_at = NOW() WHERE id = $1 AND status = $2"
    ))
    .bind(id)
    .bind(LeaveRecordStatus::Pending.as_db_str())
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => (
            ApiResponse::success(id.to_string(), "请假申请已取消"),
            "success".to_string(),
            None,
        ),
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound(
                "请假申请不存在或已处理".to_string(),
            )),
            "error".to_string(),
            Some("请假申请不存在或已处理".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除请假申请失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("删除请假申请失败".to_string())),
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
        "delete".to_string(),
        "leave".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        response_data,
        status_str,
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

#[utoipa::path(
    put,
    security(("bearerAuth" = [])),
    path = "/leaves/{id}/approve",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "leave"
)]
pub async fn approve_leave(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApproveLeaveRequest>,
) -> ApiResponse<LeaveRequest> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let now = Utc::now();

    let result = sqlx::query_as::<_, LeaveRequest>(
        only_own_schema_query!("hrm", r#"
        UPDATE hrm.leave_records
        SET
            status = $2,
            approval_status = $6,
            approver_id = $3,
            approval_date = $4::date,
            updated_at = $4::timestamptz
        WHERE id = $1 AND status = $5
        RETURNING id, employee_id, leave_type, start_date::timestamptz AS start_date, end_date::timestamptz AS end_date, days, reason, status, approver_id, approval_date::timestamptz AS approved_at, rejection_reason, created_at, updated_at
        "#)
    )
    .bind(id)
    .bind(LeaveRecordStatus::Approved.as_db_str())
    .bind(req.approver_id)
    .bind(now)
    .bind(LeaveRecordStatus::Pending.as_db_str())
    .bind(LeaveApprovalStatus::Approved.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(leave)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(normalize_leave(leave), "请假已批准")
        }
        Ok(None) => ApiResponse::<LeaveRequest>::not_found("请假申请不存在或已处理"),
        Err(e) => {
            tracing::error!("批准请假失败: {}", e);
            ApiResponse::<LeaveRequest>::server_error("批准请假失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("bearerAuth" = [])),
    path = "/leaves/{id}/reject",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "leave"
)]
pub async fn reject_leave(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<RejectLeaveRequest>,
) -> ApiResponse<LeaveRequest> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let now = Utc::now();

    let result = sqlx::query_as::<_, LeaveRequest>(
        only_own_schema_query!("hrm", r#"
        UPDATE hrm.leave_records
        SET
            status = $2,
            approval_status = $7,
            approver_id = $3,
            approval_date = $4::date,
            rejection_reason = $5,
            updated_at = $4::timestamptz
        WHERE id = $1 AND status = $6
        RETURNING id, employee_id, leave_type, start_date::timestamptz AS start_date, end_date::timestamptz AS end_date, days, reason, status, approver_id, approval_date::timestamptz AS approved_at, rejection_reason, created_at, updated_at
        "#)
    )
    .bind(id)
    .bind(LeaveRecordStatus::Rejected.as_db_str())
    .bind(req.approver_id)
    .bind(now)
    .bind(&req.reason)
    .bind(LeaveRecordStatus::Pending.as_db_str())
    .bind(LeaveApprovalStatus::Rejected.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(leave)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(normalize_leave(leave), "请假已拒绝")
        }
        Ok(None) => ApiResponse::<LeaveRequest>::not_found("请假申请不存在或已处理"),
        Err(e) => {
            tracing::error!("拒绝请假失败: {}", e);
            ApiResponse::<LeaveRequest>::server_error("拒绝请假失败")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;

    fn now() -> chrono::DateTime<chrono::Utc> {
        Utc::now()
    }

    fn dec(n: i64) -> BigDecimal {
        BigDecimal::from(n)
    }

    fn roundtrip<T: Serialize + DeserializeOwned + std::fmt::Debug>(item: &T) {
        let json = serde_json::to_string(item).expect("serialize");
        let v1: serde_json::Value = serde_json::from_str(&json).expect("to_value");
        let back: T = serde_json::from_str(&json).expect("deserialize");
        let json2 = serde_json::to_string(&back).expect("re-serialize");
        let v2: serde_json::Value = serde_json::from_str(&json2).expect("to_value2");
        assert_eq!(v1, v2, "roundtrip mismatch");
    }

    #[test]
    fn test_leave_request_roundtrip_full() {
        roundtrip(&LeaveRequest {
            id: Uuid::new_v4(),
            employee_id: Uuid::new_v4(),
            leave_type: "annual".to_string(),
            start_date: now(),
            end_date: now(),
            days: dec(3),
            reason: Some("Family vacation".to_string()),
            status: "pending".to_string(),
            approver_id: Some(Uuid::new_v4()),
            approved_at: Some(now()),
            rejection_reason: None,
            created_at: now(),
            updated_at: now(),
        });
    }

    #[test]
    fn test_leave_request_roundtrip_minimal() {
        roundtrip(&LeaveRequest {
            id: Uuid::new_v4(),
            employee_id: Uuid::new_v4(),
            leave_type: "sick".to_string(),
            start_date: now(),
            end_date: now(),
            days: dec(1),
            reason: None,
            status: "approved".to_string(),
            approver_id: None,
            approved_at: None,
            rejection_reason: None,
            created_at: now(),
            updated_at: now(),
        });
    }

    #[test]
    fn test_leave_request_roundtrip_rejected() {
        roundtrip(&LeaveRequest {
            id: Uuid::new_v4(),
            employee_id: Uuid::new_v4(),
            leave_type: "personal".to_string(),
            start_date: now(),
            end_date: now(),
            days: dec(2),
            reason: Some("Personal matter".to_string()),
            status: "rejected".to_string(),
            approver_id: Some(Uuid::new_v4()),
            approved_at: Some(now()),
            rejection_reason: Some("Not enough notice".to_string()),
            created_at: now(),
            updated_at: now(),
        });
    }

    #[test]
    fn test_create_leave_request_roundtrip() {
        roundtrip(&CreateLeaveRequest {
            employee_id: Some(Uuid::new_v4()),
            user_id: None,
            leave_type: "annual".to_string(),
            start_date: now(),
            end_date: now(),
            days: dec(5),
            reason: Some("Summer break".to_string()),
        });
        roundtrip(&CreateLeaveRequest {
            employee_id: Some(Uuid::new_v4()),
            user_id: None,
            leave_type: "sick".to_string(),
            start_date: now(),
            end_date: now(),
            days: dec(1),
            reason: None,
        });
    }

    #[test]
    fn test_update_leave_request_roundtrip_all_none() {
        roundtrip(&UpdateLeaveRequest {
            leave_type: None,
            start_date: None,
            end_date: None,
            days: None,
            reason: None,
        });
    }

    #[test]
    fn test_update_leave_request_roundtrip_all_some() {
        roundtrip(&UpdateLeaveRequest {
            leave_type: Some("annual".to_string()),
            start_date: Some(now()),
            end_date: Some(now()),
            days: Some(dec(4)),
            reason: Some("Extended vacation".to_string()),
        });
    }

    #[test]
    fn test_approve_leave_request_roundtrip() {
        roundtrip(&ApproveLeaveRequest {
            approver_id: Uuid::new_v4(),
        });
    }

    #[test]
    fn test_reject_leave_request_roundtrip() {
        roundtrip(&RejectLeaveRequest {
            approver_id: Uuid::new_v4(),
            reason: "Insufficient staffing".to_string(),
        });
    }

    #[test]
    fn test_query_params_deserialize_all_none() {
        let json = r#"{}"#;
        let params: QueryParams = serde_json::from_str(json).expect("deserialize");
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
        assert!(params.employee_id.is_none());
        assert!(params.status.is_none());
    }

    #[test]
    fn test_query_params_deserialize_all_some() {
        let emp = Uuid::new_v4();
        let json = format!(
            r#"{{"page":2,"page_size":15,"employee_id":"{}","status":"pending"}}"#,
            emp
        );
        let params: QueryParams = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(params.page, Some(2));
        assert_eq!(params.page_size, Some(15));
        assert_eq!(params.employee_id, Some(emp));
        assert_eq!(params.status.as_deref(), Some("pending"));
    }

    #[test]
    fn test_create_routes_returns_router() {
        let _router = create_routes();
    }
}
