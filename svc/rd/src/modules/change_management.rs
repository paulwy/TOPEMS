//! RD 变更管理：变更请求（CR）/ 变更单（CO）
//!
//! 纯逻辑（可单测）：
//! - `change_request_can_transition`：CR 状态机合法性校验
//! - `assess_change_impact`：变更影响评分（优先级 + 关联文档数 + 关联阶段数）
//!
//! HTTP（挂载于 /api/rd）：
//! - POST/GET /change-requests、GET/PUT/DELETE /change-requests/{id}
//! - POST /change-requests/{id}/transition（状态流转，非法流转 400）
//! - POST /change-requests/{id}/change-orders（仅 Approved 可建变更单）、GET /change-orders

use axum::{
    extract::{Extension, Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::{try_tenant_id_from_claims, RlsTxnCell};
use utoipa::ToSchema;
use uuid::Uuid;

use super::ApiState;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::{ApiResponse, PaginatedResponse};

// ==================== 纯逻辑引擎 ====================

/// 变更请求状态（DB 契约固定小写英文，与迁移 CHECK 同源）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeRequestStatus {
    Submitted,
    UnderReview,
    Approved,
    Rejected,
    Closed,
}

impl ChangeRequestStatus {
    pub const DB_VALUES: [&'static str; 5] = [
        "submitted",
        "under_review",
        "approved",
        "rejected",
        "closed",
    ];
    pub const DEFAULT: Self = Self::Submitted;

    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Submitted => "submitted",
            Self::UnderReview => "under_review",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Closed => "closed",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "submitted" => Some(Self::Submitted),
            "under_review" => Some(Self::UnderReview),
            "approved" => Some(Self::Approved),
            "rejected" => Some(Self::Rejected),
            "closed" => Some(Self::Closed),
            _ => None,
        }
    }

    /// 兼容常见历史/外部别名；未知值返回 None，由调用方 fail-closed。
    #[must_use]
    pub fn normalize(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "submitted" => Some(Self::Submitted),
            "under_review" | "in_review" | "reviewing" => Some(Self::UnderReview),
            "approved" => Some(Self::Approved),
            "rejected" | "denied" => Some(Self::Rejected),
            "closed" | "done" => Some(Self::Closed),
            _ => None,
        }
    }

    /// 合法流转：提交可进入评审或驳回；评审中可批准/驳回；
    /// 已批准仅可关闭；已驳回可重新提交；关闭为终态；同值幂等。
    #[must_use]
    pub const fn can_transition_to(self, target: Self) -> bool {
        matches!(
            (self, target),
            (
                Self::Submitted,
                Self::Submitted | Self::UnderReview | Self::Rejected
            ) | (
                Self::UnderReview,
                Self::UnderReview | Self::Approved | Self::Rejected
            ) | (Self::Approved, Self::Approved | Self::Closed)
                | (Self::Rejected, Self::Rejected | Self::Submitted)
                | (Self::Closed, Self::Closed)
        )
    }
}

/// 兼容旧调用点的字符串入口；未知状态一率判为非法。
pub fn change_request_can_transition(from: &str, to: &str) -> bool {
    match (
        ChangeRequestStatus::from_db_str(from),
        ChangeRequestStatus::from_db_str(to),
    ) {
        (Some(from), Some(to)) => from.can_transition_to(to),
        _ => false,
    }
}

/// 变更单执行状态（与 `rs.change_orders.status` 约束同源）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeOrderStatus {
    Planned,
    InProgress,
    Completed,
    Cancelled,
}

impl ChangeOrderStatus {
    pub const DB_VALUES: [&'static str; 4] = ["planned", "in_progress", "completed", "cancelled"];
    pub const DEFAULT: Self = Self::Planned;

    #[must_use]
    pub const fn as_db_str(self) -> &'static str {
        match self {
            Self::Planned => "planned",
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
        }
    }

    #[must_use]
    pub fn from_db_str(raw: &str) -> Option<Self> {
        match raw {
            "planned" => Some(Self::Planned),
            "in_progress" => Some(Self::InProgress),
            "completed" => Some(Self::Completed),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    #[must_use]
    pub fn normalize(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "planned" | "new" | "pending" => Some(Self::Planned),
            "in_progress" | "executing" | "ongoing" => Some(Self::InProgress),
            "completed" | "done" | "implemented" => Some(Self::Completed),
            "cancelled" | "canceled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Cancelled)
    }

    /// 计划可开始或取消；执行中可完成或取消；终态封闭；同值幂等。
    #[must_use]
    pub const fn can_transition_to(self, target: Self) -> bool {
        matches!(
            (self, target),
            (
                Self::Planned,
                Self::Planned | Self::InProgress | Self::Cancelled
            ) | (
                Self::InProgress,
                Self::InProgress | Self::Completed | Self::Cancelled
            ) | (Self::Completed, Self::Completed)
                | (Self::Cancelled, Self::Cancelled)
        )
    }
}

/// 变更优先级权重
pub fn change_priority_weight(priority: &str) -> i32 {
    match priority {
        "critical" => 10,
        "high" => 6,
        "medium" => 3,
        "low" => 1,
        _ => 0,
    }
}

#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
/// 变更影响评分 = 优先级权重 + 关联文档数×1 + 关联阶段数×2
pub fn assess_change_impact(priority: &str, scope_docs: u32, scope_phases: u32) -> i32 {
    change_priority_weight(priority) + scope_docs as i32 + (scope_phases as i32) * 2
}

/// 依据评分给出影响等级：>=10 高 / >=5 中 / 否则低
pub fn impact_level(score: i32) -> &'static str {
    if score >= 10 {
        "high"
    } else if score >= 5 {
        "medium"
    } else {
        "low"
    }
}

// ==================== 数据模型 ====================

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ChangeRequest {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub project_id: Option<Uuid>,
    pub title: String,
    pub description: Option<String>,
    pub change_type: String,
    pub priority: String,
    pub status: String,
    pub impact_score: i32,
    pub scope_docs: i32,
    pub scope_phases: i32,
    pub proposed_by: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateChangeRequest {
    pub project_id: Option<Uuid>,
    pub title: String,
    pub description: Option<String>,
    pub change_type: String,
    pub priority: Option<String>,
    pub scope_docs: Option<i32>,
    pub scope_phases: Option<i32>,
    pub proposed_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateChangeRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub change_type: Option<String>,
    pub priority: Option<String>,
    pub scope_docs: Option<i32>,
    pub scope_phases: Option<i32>,
    pub proposed_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct TransitionRequest {
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ChangeOrder {
    pub id: Uuid,
    pub change_request_id: Uuid,
    pub title: String,
    pub execution_plan: Option<String>,
    pub status: String,
    pub executed_by: Option<String>,
    pub executed_at: Option<DateTime<Utc>>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateChangeOrder {
    pub title: String,
    pub execution_plan: Option<String>,
    pub executed_by: Option<String>,
    pub notes: Option<String>,
}

const CHANGE_REQUEST_RETURN: &str = r#"id, tenant_id, project_id, title, description, change_type,
    priority, status, impact_score, scope_docs, scope_phases, proposed_by, created_at, updated_at"#;
const CHANGE_ORDER_RETURN: &str = r#"id, change_request_id, title, execution_plan, status,
    executed_by, executed_at, notes, created_at, updated_at"#;

// ==================== Handlers ====================

#[allow(clippy::as_conversions, clippy::cast_sign_loss)]
#[utoipa::path(
    post,
    security(("BearerAuth" = ["rd:write"])),
    path = "/change-requests",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "rd"
)]
pub async fn create_change_request(
    State(_state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateChangeRequest>,
) -> impl IntoResponse {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<ChangeRequest>::server_error("rls transaction unavailable"),
            )
        }
    };
    let id = Uuid::new_v4();
    let tenant_id = match try_tenant_id_from_claims(&claims) {
        Ok(t) => t,
        Err((code, msg)) => {
            return (
                StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_REQUEST),
                ApiResponse::<ChangeRequest>::bad_request(&msg),
            )
        }
    };
    let now = Utc::now();
    let priority = req.priority.unwrap_or_else(|| "medium".to_string());
    let scope_docs = req.scope_docs.unwrap_or(0).max(0);
    let scope_phases = req.scope_phases.unwrap_or(0).max(0);
    let impact_score = assess_change_impact(&priority, scope_docs as u32, scope_phases as u32);

    let result: Result<ChangeRequest, sqlx::Error> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO rs.change_requests
            (id, tenant_id, project_id, title, description, change_type, priority, status,
             impact_score, scope_docs, scope_phases, proposed_by, created_at, updated_at)
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$13)
            RETURNING {CHANGE_REQUEST_RETURN}"#
    )))
    .bind(id)
    .bind(tenant_id)
    .bind(req.project_id)
    .bind(&req.title)
    .bind(&req.description)
    .bind(&req.change_type)
    .bind(&priority)
    .bind(ChangeRequestStatus::DEFAULT.as_db_str())
    .bind(impact_score)
    .bind(scope_docs)
    .bind(scope_phases)
    .bind(&req.proposed_by)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(cr) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        ApiResponse::server_error("事务提交失败"),
                    );
                }
            }
            (
                StatusCode::CREATED,
                ApiResponse::success(cr, "变更请求创建成功"),
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::<ChangeRequest>::from(TopemsError::internal("创建变更请求失败", e)),
        ),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/change-requests",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "change_management"
)]
pub async fn list_change_requests(
    State(_state): State<ApiState>,
    axum::extract::Query(params): axum::extract::Query<serde_json::Value>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> impl IntoResponse {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<PaginatedResponse<ChangeRequest>>::error(
                    500,
                    "rls transaction unavailable",
                ),
            )
        }
    };
    let page = params
        .get("page")
        .and_then(|v| v.as_i64())
        .unwrap_or(1)
        .max(1);
    let page_size = params
        .get("page_size")
        .and_then(|v| v.as_i64())
        .unwrap_or(20)
        .min(100);
    let offset = (page - 1) * page_size;
    let status_filter = match params.get("status").and_then(|v| v.as_str()) {
        None => None,
        Some(raw) => match ChangeRequestStatus::normalize(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    ApiResponse::<PaginatedResponse<ChangeRequest>>::bad_request(
                        "status 仅支持 submitted / under_review / approved / rejected / closed",
                    ),
                )
            }
        },
    };

    let result: Result<Vec<ChangeRequest>, sqlx::Error> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT {CHANGE_REQUEST_RETURN} FROM rs.change_requests
         WHERE ($1::text IS NULL OR status = $1)
         ORDER BY created_at DESC LIMIT $2 OFFSET $3"
        )))
        .bind(status_filter)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut **txn)
        .await;

    let total: Result<i64, sqlx::Error> =
        sqlx::query_scalar("SELECT COUNT(*) FROM rs.change_requests")
            .fetch_one(&mut **txn)
            .await;

    match (result, total) {
        (Ok(items), Ok(total_count)) => (
            StatusCode::OK,
            ApiResponse::success(
                PaginatedResponse::new(items, total_count, page, page_size),
                "变更请求列表获取成功",
            ),
        ),
        (_, Err(e)) | (Err(e), _) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::<PaginatedResponse<ChangeRequest>>::error(
                500,
                &format!("获取变更请求列表失败: {}", e),
            ),
        ),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/change-requests/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "change_management"
)]
pub async fn get_change_request(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> impl IntoResponse {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<ChangeRequest>::server_error("rls transaction unavailable"),
            )
        }
    };
    let result: Result<Option<ChangeRequest>, sqlx::Error> = sqlx::query_as(sqlx::AssertSqlSafe(
        format!("SELECT {CHANGE_REQUEST_RETURN} FROM rs.change_requests WHERE id = $1"),
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(cr)) => (StatusCode::OK, ApiResponse::success(cr, "变更请求获取成功")),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            ApiResponse::<ChangeRequest>::not_found("变更请求不存在"),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::<ChangeRequest>::from(TopemsError::internal("获取变更请求失败", e)),
        ),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["rd:write"])),
    path = "/change-requests/{id}",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "rd"
)]
pub async fn update_change_request(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateChangeRequest>,
) -> impl IntoResponse {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<ChangeRequest>::server_error("rls transaction unavailable"),
            )
        }
    };
    let now = Utc::now();
    let result: Result<Option<ChangeRequest>, sqlx::Error> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            r#"UPDATE rs.change_requests SET
           title = COALESCE($2, title),
           description = COALESCE($3, description),
           change_type = COALESCE($4, change_type),
           priority = COALESCE($5, priority),
           scope_docs = COALESCE($6, scope_docs),
           scope_phases = COALESCE($7, scope_phases),
           proposed_by = COALESCE($8, proposed_by),
           impact_score = (
             CASE COALESCE($5, priority)
               WHEN 'critical' THEN 10 WHEN 'high' THEN 6
               WHEN 'medium' THEN 3 WHEN 'low' THEN 1 ELSE 0 END
             + COALESCE($6, scope_docs) + 2 * COALESCE($7, scope_phases)
           ),
           updated_at = $9
           WHERE id = $1
           RETURNING {CHANGE_REQUEST_RETURN}"#
        )))
        .bind(id)
        .bind(&req.title)
        .bind(&req.description)
        .bind(&req.change_type)
        .bind(&req.priority)
        .bind(req.scope_docs)
        .bind(req.scope_phases)
        .bind(&req.proposed_by)
        .bind(now)
        .fetch_optional(&mut **txn)
        .await;

    match result {
        Ok(Some(cr)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        ApiResponse::server_error("事务提交失败"),
                    );
                }
            }
            (StatusCode::OK, ApiResponse::success(cr, "变更请求更新成功"))
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            ApiResponse::<ChangeRequest>::not_found("变更请求不存在"),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::<ChangeRequest>::from(TopemsError::internal("更新变更请求失败", e)),
        ),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["rd:write"])),
    path = "/change-requests/{id}",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "rd"
)]
pub async fn delete_change_request(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> impl IntoResponse {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<serde_json::Value>::server_error("rls transaction unavailable"),
            )
        }
    };
    match sqlx::query("DELETE FROM rs.change_requests WHERE id = $1")
        .bind(id)
        .execute(&mut **txn)
        .await
    {
        Ok(res) if res.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        ApiResponse::server_error("事务提交失败"),
                    );
                }
            }
            (
                StatusCode::OK,
                ApiResponse::success(serde_json::json!({"deleted": true}), "变更请求已删除"),
            )
        }
        Ok(_) => (
            StatusCode::NOT_FOUND,
            ApiResponse::<serde_json::Value>::not_found("变更请求不存在"),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::<serde_json::Value>::from(TopemsError::internal("删除变更请求失败", e)),
        ),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["rd:write"])),
    path = "/change-requests/{id}/transition",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "change_management"
)]
pub async fn transition_change_request(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<TransitionRequest>,
) -> impl IntoResponse {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<ChangeRequest>::server_error("rls transaction unavailable"),
            )
        }
    };
    let current: Result<Option<String>, sqlx::Error> =
        sqlx::query_scalar("SELECT status FROM rs.change_requests WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut **txn)
            .await;

    let current = match current {
        Ok(Some(s)) => match ChangeRequestStatus::from_db_str(&s) {
            Some(status) => status,
            None => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ApiResponse::<ChangeRequest>::server_error("变更请求状态未标准化，拒绝流转"),
                )
            }
        },
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                ApiResponse::<ChangeRequest>::not_found("变更请求不存在"),
            )
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<ChangeRequest>::from(TopemsError::internal("查询变更请求失败", e)),
            )
        }
    };

    let target = match ChangeRequestStatus::normalize(&req.to) {
        Some(status) => status,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                ApiResponse::<ChangeRequest>::bad_request(
                    "to 仅支持 submitted / under_review / approved / rejected / closed",
                ),
            )
        }
    };
    if !current.can_transition_to(target) {
        return (
            StatusCode::BAD_REQUEST,
            ApiResponse::<ChangeRequest>::bad_request(&format!(
                "非法状态流转: {} -> {}",
                current.as_db_str(),
                target.as_db_str()
            )),
        );
    }

    let now = Utc::now();
    let result: Result<Option<ChangeRequest>, sqlx::Error> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "UPDATE rs.change_requests SET status = $2, updated_at = $3 WHERE id = $1
         RETURNING {CHANGE_REQUEST_RETURN}"
        )))
        .bind(id)
        .bind(target.as_db_str())
        .bind(now)
        .fetch_optional(&mut **txn)
        .await;

    match result {
        Ok(Some(cr)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        ApiResponse::server_error("提交事务失败"),
                    );
                }
            }
            (StatusCode::OK, ApiResponse::success(cr, "状态流转成功"))
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            ApiResponse::<ChangeRequest>::not_found("变更请求不存在"),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::<ChangeRequest>::from(TopemsError::internal("状态流转失败", e)),
        ),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["rd:write"])),
    path = "/change-requests/{id}/change-orders",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "change_management"
)]
pub async fn create_change_order(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateChangeOrder>,
) -> impl IntoResponse {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<ChangeOrder>::server_error("rls transaction unavailable"),
            )
        }
    };
    // 仅 Approved 状态可创建变更单
    let status: Result<Option<String>, sqlx::Error> =
        sqlx::query_scalar("SELECT status FROM rs.change_requests WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut **txn)
            .await;

    let approved = match status {
        Ok(Some(s)) => ChangeRequestStatus::normalize(&s) == Some(ChangeRequestStatus::Approved),
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                ApiResponse::<ChangeOrder>::not_found("变更请求不存在"),
            )
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<ChangeOrder>::from(TopemsError::internal("查询变更请求失败", e)),
            )
        }
    };
    if !approved {
        return (
            StatusCode::BAD_REQUEST,
            ApiResponse::<ChangeOrder>::bad_request("仅已批准的变更请求可创建变更单"),
        );
    }

    let co_id = Uuid::new_v4();
    let now = Utc::now();
    let tenant_id = match try_tenant_id_from_claims(&claims) {
        Ok(t) => t,
        Err((code, msg)) => {
            return (
                StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_REQUEST),
                ApiResponse::<ChangeOrder>::bad_request(&msg),
            )
        }
    };
    let result: Result<ChangeOrder, sqlx::Error> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        r#"INSERT INTO rs.change_orders
        (id, change_request_id, title, execution_plan, status, executed_by, notes, created_at, updated_at, tenant_id)
        VALUES ($1,$2,$3,$4,$9,$5,$6,$7,$7,$8)
        RETURNING {CHANGE_ORDER_RETURN}"#
    )))
    .bind(co_id)
    .bind(id)
    .bind(&req.title)
    .bind(&req.execution_plan)
    .bind(&req.executed_by)
    .bind(&req.notes)
    .bind(now)
    .bind(tenant_id)
    .bind(ChangeOrderStatus::DEFAULT.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(co) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        ApiResponse::server_error("事务提交失败"),
                    );
                }
            }
            (
                StatusCode::CREATED,
                ApiResponse::success(co, "变更单创建成功"),
            )
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::<ChangeOrder>::from(TopemsError::internal("创建变更单失败", e)),
        ),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["rd:write"])),
    path = "/change-orders/{id}/transition",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "change_management"
)]
pub async fn transition_change_order(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<TransitionRequest>,
) -> impl IntoResponse {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::<ChangeOrder>::server_error("rls transaction unavailable"),
        );
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(&mut *txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("变更单事务作用域开启失败: {}", e);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<ChangeOrder>::from(TopemsError::internal(
                    "变更单事务作用域开启失败",
                    e,
                )),
            );
        }
    };

    let current: Result<Option<String>, sqlx::Error> =
        sqlx::query_scalar("SELECT status FROM rs.change_orders WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut scope)
            .await;
    let current = match current {
        Ok(Some(raw)) => match ChangeOrderStatus::from_db_str(&raw) {
            Some(status) => status,
            None => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ApiResponse::<ChangeOrder>::server_error("变更单状态未标准化，拒绝流转"),
                )
            }
        },
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                ApiResponse::<ChangeOrder>::not_found("变更单不存在"),
            )
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<ChangeOrder>::from(TopemsError::internal("查询变更单失败", e)),
            )
        }
    };

    let target = match ChangeOrderStatus::normalize(&req.to) {
        Some(status) => status,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                ApiResponse::<ChangeOrder>::bad_request(
                    "to 仅支持 planned / in_progress / completed / cancelled",
                ),
            )
        }
    };
    if !current.can_transition_to(target) {
        return (
            StatusCode::BAD_REQUEST,
            ApiResponse::<ChangeOrder>::bad_request(&format!(
                "非法状态流转: {} -> {}",
                current.as_db_str(),
                target.as_db_str()
            )),
        );
    }

    let now = Utc::now();
    let result: Result<Option<ChangeOrder>, sqlx::Error> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "UPDATE rs.change_orders
             SET status = $2,
                 executed_at = CASE WHEN $2 = 'completed' THEN COALESCE(executed_at, $3) ELSE executed_at END,
                 updated_at = $3
             WHERE id = $1
             RETURNING {CHANGE_ORDER_RETURN}"
        )))
        .bind(id)
        .bind(target.as_db_str())
        .bind(now)
        .fetch_optional(&mut scope)
        .await;

    drop(scope);

    match result {
        Ok(Some(co)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        ApiResponse::server_error("提交事务失败"),
                    );
                }
            }
            (
                StatusCode::OK,
                ApiResponse::success(co, "变更单状态流转成功"),
            )
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            ApiResponse::<ChangeOrder>::not_found("变更单不存在"),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::<ChangeOrder>::from(TopemsError::internal("变更单状态流转失败", e)),
        ),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/change-orders",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "change_management"
)]
pub async fn list_change_orders(
    State(_state): State<ApiState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> impl IntoResponse {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                ApiResponse::<Vec<ChangeOrder>>::error(500, "rls transaction unavailable"),
            )
        }
    };
    let result: Result<Vec<ChangeOrder>, sqlx::Error> = sqlx::query_as(sqlx::AssertSqlSafe(
        format!("SELECT {CHANGE_ORDER_RETURN} FROM rs.change_orders ORDER BY created_at DESC"),
    ))
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => (
            StatusCode::OK,
            ApiResponse::success(items, "变更单列表获取成功"),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            ApiResponse::<Vec<ChangeOrder>>::error(500, &format!("获取变更单列表失败: {}", e)),
        ),
    }
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/change-requests",
            get(list_change_requests).post(create_change_request),
        )
        .route(
            "/change-requests/{id}",
            get(get_change_request)
                .put(update_change_request)
                .delete(delete_change_request),
        )
        .route(
            "/change-requests/{id}/transition",
            post(transition_change_request),
        )
        .route(
            "/change-requests/{id}/change-orders",
            post(create_change_order),
        )
        .route("/change-orders", get(list_change_orders))
        .route(
            "/change-orders/{id}/transition",
            post(transition_change_order),
        )
}

// ==================== Tests ====================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_db_contract_and_aliases() {
        assert_eq!(ChangeRequestStatus::DB_VALUES.len(), 5);
        assert_eq!(ChangeRequestStatus::DEFAULT.as_db_str(), "submitted");
        for value in ChangeRequestStatus::DB_VALUES {
            let parsed = ChangeRequestStatus::from_db_str(value).expect("db value must parse");
            assert_eq!(parsed.as_db_str(), value);
        }
        assert_eq!(
            ChangeRequestStatus::normalize("in_review"),
            Some(ChangeRequestStatus::UnderReview)
        );
        assert_eq!(
            ChangeRequestStatus::normalize("denied"),
            Some(ChangeRequestStatus::Rejected)
        );
        assert_eq!(
            ChangeRequestStatus::normalize("done"),
            Some(ChangeRequestStatus::Closed)
        );
        assert_eq!(ChangeRequestStatus::normalize("unknown"), None);
    }

    #[test]
    fn transition_valid_paths() {
        assert!(change_request_can_transition("submitted", "under_review"));
        assert!(change_request_can_transition("submitted", "rejected"));
        assert!(change_request_can_transition("under_review", "approved"));
        assert!(change_request_can_transition("under_review", "rejected"));
        assert!(change_request_can_transition("approved", "closed"));
        assert!(change_request_can_transition("rejected", "submitted"));
    }

    #[test]
    fn transition_invalid_paths() {
        assert!(!change_request_can_transition("submitted", "approved"));
        assert!(!change_request_can_transition("submitted", "closed"));
        assert!(!change_request_can_transition("approved", "under_review"));
        assert!(!change_request_can_transition("closed", "submitted"));
        assert!(!change_request_can_transition("approved", "rejected"));
        assert!(!change_request_can_transition("rejected", "approved"));
    }

    #[test]
    fn change_order_status_db_contract_and_aliases() {
        assert_eq!(ChangeOrderStatus::DB_VALUES.len(), 4);
        assert_eq!(ChangeOrderStatus::DEFAULT.as_db_str(), "planned");
        for value in ChangeOrderStatus::DB_VALUES {
            let parsed = ChangeOrderStatus::from_db_str(value).expect("db value must parse");
            assert_eq!(parsed.as_db_str(), value);
        }
        assert_eq!(
            ChangeOrderStatus::normalize("executing"),
            Some(ChangeOrderStatus::InProgress)
        );
        assert_eq!(
            ChangeOrderStatus::normalize("implemented"),
            Some(ChangeOrderStatus::Completed)
        );
        assert_eq!(
            ChangeOrderStatus::normalize("canceled"),
            Some(ChangeOrderStatus::Cancelled)
        );
        assert_eq!(ChangeOrderStatus::normalize("unknown"), None);
    }

    #[test]
    fn change_order_transition_paths() {
        use ChangeOrderStatus::*;
        assert!(Planned.can_transition_to(InProgress));
        assert!(Planned.can_transition_to(Cancelled));
        assert!(InProgress.can_transition_to(Completed));
        assert!(InProgress.can_transition_to(Cancelled));
        assert!(Planned.can_transition_to(Planned));
        assert!(!Planned.can_transition_to(Completed));
        assert!(!Completed.can_transition_to(InProgress));
        assert!(!Cancelled.can_transition_to(Planned));
        assert!(Completed.is_terminal());
        assert!(Cancelled.is_terminal());
        assert!(!InProgress.is_terminal());
    }

    #[test]
    fn impact_priority_weights() {
        assert_eq!(change_priority_weight("critical"), 10);
        assert_eq!(change_priority_weight("high"), 6);
        assert_eq!(change_priority_weight("medium"), 3);
        assert_eq!(change_priority_weight("low"), 1);
        assert_eq!(change_priority_weight("unknown"), 0);
    }

    #[test]
    fn impact_score_scales_with_scope() {
        let base = assess_change_impact("medium", 0, 0);
        assert_eq!(base, 3);
        let with_docs = assess_change_impact("medium", 2, 0);
        assert_eq!(with_docs, 5);
        let with_phases = assess_change_impact("medium", 0, 2);
        assert_eq!(with_phases, 7);
    }

    #[test]
    fn impact_score_critical_high() {
        let score = assess_change_impact("critical", 3, 2);
        assert_eq!(score, 17);
        assert_eq!(impact_level(score), "high");
    }

    #[test]
    fn impact_level_thresholds() {
        assert_eq!(impact_level(10), "high");
        assert_eq!(impact_level(9), "medium");
        assert_eq!(impact_level(5), "medium");
        assert_eq!(impact_level(4), "low");
    }

    #[test]
    fn impact_zero_scope_low() {
        let score = assess_change_impact("low", 0, 0);
        assert_eq!(score, 1);
        assert_eq!(impact_level(score), "low");
    }
}
