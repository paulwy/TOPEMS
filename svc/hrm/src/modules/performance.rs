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
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::performance_status::{PerformanceGoalStatus, PerformanceReviewStatus};
use super::ApiState;
use crate::shared::db_error::classify_write_violation;

/// 响应兜底：未知历史值回落枚举默认态
fn normalize_review(mut v: PerformanceReview) -> PerformanceReview {
    v.status = PerformanceReviewStatus::normalize(&v.status).to_string();
    v
}
fn normalize_goal(mut v: PerformanceGoal) -> PerformanceGoal {
    v.status = PerformanceGoalStatus::normalize(&v.status).to_string();
    v
}
use crate::modules::audit::log_audit_event;
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PerformanceReview {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub review_period: String,
    pub reviewer_id: Option<Uuid>,
    pub status: String,
    pub overall_rating: Option<BigDecimal>,
    pub self_rating: Option<BigDecimal>,
    pub manager_rating: Option<BigDecimal>,
    pub final_rating: Option<BigDecimal>,
    pub comments: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    /// 列表 JOIN 出来的展示字段：写路径 RETURNING 不带这些列，故取默认值
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub employee_no: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub employee_name: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub department_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct PerformanceGoal {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub target: Option<String>,
    pub weight: BigDecimal,
    pub achieved: Option<BigDecimal>,
    pub status: String,
    pub due_date: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreatePerformanceReviewRequest {
    pub employee_id: Uuid,
    pub review_period: String,
    pub reviewer_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UpdatePerformanceReviewRequest {
    pub reviewer_id: Option<Uuid>,
    pub status: Option<String>,
    pub overall_rating: Option<BigDecimal>,
    pub self_rating: Option<BigDecimal>,
    pub manager_rating: Option<BigDecimal>,
    pub final_rating: Option<BigDecimal>,
    pub comments: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreatePerformanceGoalRequest {
    pub employee_id: Uuid,
    pub title: String,
    pub description: Option<String>,
    pub target: Option<String>,
    pub weight: BigDecimal,
    pub due_date: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UpdatePerformanceGoalRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub target: Option<String>,
    pub weight: Option<BigDecimal>,
    pub achieved: Option<BigDecimal>,
    pub status: Option<String>,
    pub due_date: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct QueryParams {
    pub page: Option<i64>,
    #[serde(alias = "pageSize")]
    pub page_size: Option<i64>,
    pub employee_id: Option<Uuid>,
    pub review_period: Option<String>,
    pub status: Option<String>,
    /// 部门筛选：按员工所属部门过滤（此前前端传了被 serde 静默丢弃）
    pub department_id: Option<Uuid>,
    /// 关键词：员工姓名/工号/评核周期
    pub search: Option<String>,
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/performance-reviews",
            get(list_reviews).post(create_review),
        )
        .route(
            "/performance-reviews/{id}",
            get(get_review).put(update_review).delete(delete_review),
        )
        .route("/performance-reviews/{id}/submit", put(submit_review))
        .route("/performance-reviews/{id}/approve", put(approve_review))
        .route("/performance-goals", get(list_goals).post(create_goal))
        .route(
            "/performance-goals/{id}",
            get(get_goal).put(update_goal).delete(delete_goal),
        )
        .route(
            "/employees/{id}/performance-reviews",
            get(get_employee_reviews),
        )
        .route("/employees/{id}/performance-goals", get(get_employee_goals))
}

#[utoipa::path(
    get,
    path = "/performance-reviews",
    tag = "performance",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页大小"),
        ("employee_id" = Option<Uuid>, Query, description = "员工ID"),
        ("review_period" = Option<String>, Query, description = "评核周期"),
        ("status" = Option<String>, Query, description = "状态")
    ),
    responses(
        (status = 200, description = "获取绩效评核列表成功", body = serde_json::Value),
        (status = 500, description = "服务器错误")
    ),
    security(("bearerAuth" = []))
)]
pub async fn list_reviews(
    State(_state): State<ApiState>,
    Query(params): Query<QueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(10).min(100);
    let offset = (page - 1) * page_size;

    let emp_id = params.employee_id;
    let review_period = params.review_period.clone();
    let department_id = params.department_id;
    // 关键词：转义 LIKE 通配符，避免用户输入 % / _ 变成模糊全匹配
    let search_pattern: Option<String> = params
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            format!(
                "%{}%",
                s.replace('\\', "\\\\")
                    .replace('%', "\\%")
                    .replace('_', "\\_")
            )
        });
    let status_filter = match PerformanceReviewStatus::parse_filter(params.status.as_deref()) {
        Ok(v) => v.map(|x| x.as_db_str().to_string()),
        Err(_) => return ApiResponse::bad_request("非法的绩效评核状态筛选值"),
    };

    let result = sqlx::query_as::<_, PerformanceReview>(
        only_own_schema_query!("hrm", r#"
        SELECT r.id, r.employee_id, r.review_period, r.reviewer_id, r.status,
               r.overall_rating, r.self_rating, r.manager_rating, r.final_rating,
               r.comments, r.created_at, r.updated_at,
               e.employee_number AS employee_no, e.name AS employee_name, d.name AS department_name
        FROM hrm.performance_reviews r
        LEFT JOIN hrm.employees e ON e.id = r.employee_id AND e.deleted_at IS NULL
        LEFT JOIN hrm.departments d ON d.id = e.department_id AND d.deleted_at IS NULL
        WHERE r.deleted_at IS NULL
          AND ($1::uuid IS NULL OR r.employee_id = $1)
          AND ($2::text IS NULL OR $2 = '' OR r.review_period ILIKE '%' || $2 || '%')
          AND ($3::text IS NULL OR r.status = $3)
          AND ($6::uuid IS NULL OR e.department_id = $6)
          AND ($7::text IS NULL OR e.name ILIKE $7 OR e.employee_number ILIKE $7 OR r.review_period ILIKE $7)
        ORDER BY r.created_at DESC
        LIMIT $4 OFFSET $5
        "#),
    )
    .bind(emp_id)
    .bind(&review_period)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(department_id)
    .bind(&search_pattern)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "hrm",
                r#"
                SELECT COUNT(*)
                FROM hrm.performance_reviews r
                LEFT JOIN hrm.employees e ON e.id = r.employee_id AND e.deleted_at IS NULL
                WHERE r.deleted_at IS NULL
                  AND ($1::uuid IS NULL OR r.employee_id = $1)
                  AND ($2::text IS NULL OR $2 = '' OR r.review_period ILIKE '%' || $2 || '%')
                  AND ($3::text IS NULL OR r.status = $3)
                  AND ($4::uuid IS NULL OR e.department_id = $4)
                  AND ($5::text IS NULL OR e.name ILIKE $5 OR e.employee_number ILIKE $5 OR r.review_period ILIKE $5)
                "#
            ))
            .bind(emp_id)
            .bind(&review_period)
            .bind(&status_filter)
            .bind(department_id)
            .bind(&search_pattern)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "items": items.into_iter().map(normalize_review).collect::<Vec<_>>(),
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "查询成功",
            )
        }
        Err(e) => {
            tracing::error!("查询绩效评核列表失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("查询绩效评核列表失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["hrm:write"])),
    path = "/performance-reviews",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "hrm"
)]
pub async fn create_review(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreatePerformanceReviewRequest>,
) -> ApiResponse<PerformanceReview> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    if req.employee_id.is_nil() {
        return ApiResponse::from(TopemsError::ValidationFailed("员工ID不能为空".to_string()));
    }

    if req.review_period.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "评核周期不能为空".to_string(),
        ));
    }

    let id = Uuid::new_v4();
    let now = Utc::now();
    let claims_tenant = claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
        .unwrap_or_else(Uuid::nil);

    let result = sqlx::query_as::<_, PerformanceReview>(
        only_own_schema_query!("hrm", r#"
        INSERT INTO hrm.performance_reviews (id, tenant_id, employee_id, review_period, reviewer_id, status, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING id, employee_id, review_period, reviewer_id, status, overall_rating, self_rating, manager_rating, final_rating, comments, created_at, updated_at
        "#)
    )
    .bind(id)
    .bind(claims_tenant)
    .bind(req.employee_id)
    .bind(&req.review_period)
    .bind(req.reviewer_id)
    .bind(PerformanceReviewStatus::DEFAULT.as_db_str())
    .bind(now)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(review) => (
            ApiResponse::success(normalize_review(review.clone()), "绩效评核创建成功"),
            "success",
            None,
        ),
        Err(e) => {
            tracing::error!("创建绩效评核失败: {}", e);
            let err = classify_write_violation(&e)
                .unwrap_or_else(|| TopemsError::Internal("创建绩效评核失败".to_string()));
            (ApiResponse::from(err), "error", Some(e.to_string()))
        }
    };

    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(review) = &result {
        serde_json::to_value(review).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "create".to_string(),
        "performance_review".to_string(),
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
    security(("bearerAuth" = [])),
    path = "/performance-reviews/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "performance"
)]
pub async fn get_review(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PerformanceReview> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query_as::<_, PerformanceReview>(
        only_own_schema_query!("hrm", "SELECT id, employee_id, review_period, reviewer_id, status, overall_rating, self_rating, manager_rating, final_rating, comments, created_at, updated_at FROM hrm.performance_reviews WHERE deleted_at IS NULL AND id = $1")
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(review)) => ApiResponse::success(normalize_review(review), "查询成功"),
        Ok(None) => ApiResponse::<PerformanceReview>::not_found("绩效评核不存在"),
        Err(e) => {
            tracing::error!("查询绩效评核失败: {}", e);
            ApiResponse::<PerformanceReview>::server_error("查询绩效评核失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["hrm:write"])),
    path = "/performance-reviews/{id}",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "hrm"
)]
pub async fn update_review(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdatePerformanceReviewRequest>,
) -> ApiResponse<PerformanceReview> {
    let status = match req.status.as_deref().map(str::trim) {
        None => None,
        Some("") => None,
        Some(v) => match PerformanceReviewStatus::from_db_str(v) {
            // 审批态只能走 /submit 与 /approve：PUT 直接写 approved 会绕过审批人、
            // 审批时间与状态机校验，绩效结果凭空生效
            Some(PerformanceReviewStatus::Approved)
            | Some(PerformanceReviewStatus::Completed)
            | Some(PerformanceReviewStatus::Archived) => {
                return ApiResponse::bad_request("审批类状态请通过提交/审批接口流转，不能直接修改")
            }
            Some(s) => Some(s.as_db_str()),
            None => return ApiResponse::bad_request("非法的绩效评核状态"),
        },
    };
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let now = Utc::now();

    let result = sqlx::query_as::<_, PerformanceReview>(
        only_own_schema_query!("hrm", r#"
        UPDATE hrm.performance_reviews
        SET
            reviewer_id = COALESCE($1, reviewer_id),
            status = COALESCE($2, status),
            overall_rating = COALESCE($3, overall_rating),
            self_rating = COALESCE($4, self_rating),
            manager_rating = COALESCE($5, manager_rating),
            final_rating = COALESCE($6, final_rating),
            comments = COALESCE($7, comments),
            updated_at = $8
        WHERE id = $9 AND deleted_at IS NULL
        RETURNING id, employee_id, review_period, reviewer_id, status, overall_rating, self_rating, manager_rating, final_rating, comments, created_at, updated_at
        "#)
    )
    .bind(req.reviewer_id)
    .bind(status)
    .bind(&req.overall_rating)
    .bind(&req.self_rating)
    .bind(&req.manager_rating)
    .bind(&req.final_rating)
    .bind(&req.comments)
    .bind(now)
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(review)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(normalize_review(review), "绩效评核更新成功")
        }
        Ok(None) => ApiResponse::<PerformanceReview>::not_found("绩效评核不存在"),
        Err(e) => {
            tracing::error!("更新绩效评核失败: {}", e);
            ApiResponse::<PerformanceReview>::server_error("更新绩效评核失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["hrm:write"])),
    path = "/performance-reviews/{id}",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "hrm"
)]
pub async fn delete_review(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query(only_own_schema_query!(
        "hrm",
        "UPDATE hrm.performance_reviews SET deleted_at = NOW() WHERE id = $1 AND status = $2 AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(PerformanceReviewStatus::Draft.as_db_str())
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => (
            ApiResponse::success(id.to_string(), "绩效评核已删除"),
            "success".to_string(),
            None,
        ),
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound(
                "绩效评核不存在或状态不正确".to_string(),
            )),
            "error".to_string(),
            Some("绩效评核不存在或状态不正确".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除绩效评核失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("删除绩效评核失败".to_string())),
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
        "performance_review".to_string(),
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
    path = "/performance-reviews/{id}/submit",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "performance"
)]
pub async fn submit_review(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PerformanceReview> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let now = Utc::now();

    let result = sqlx::query_as::<_, PerformanceReview>(
        only_own_schema_query!("hrm", r#"
        UPDATE hrm.performance_reviews
        SET status = $3, updated_at = $2
        WHERE id = $1 AND status = $4 AND deleted_at IS NULL
        RETURNING id, employee_id, review_period, reviewer_id, status, overall_rating, self_rating, manager_rating, final_rating, comments, created_at, updated_at
        "#)
    )
    .bind(id)
    .bind(now)
    .bind(PerformanceReviewStatus::Submitted.as_db_str())
    .bind(PerformanceReviewStatus::Draft.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(review)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(normalize_review(review), "绩效评核已提交")
        }
        Ok(None) => ApiResponse::<PerformanceReview>::not_found("绩效评核不存在或状态不正确"),
        Err(e) => {
            tracing::error!("提交绩效评核失败: {}", e);
            ApiResponse::<PerformanceReview>::server_error("提交绩效评核失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("bearerAuth" = [])),
    path = "/performance-reviews/{id}/approve",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "performance"
)]
pub async fn approve_review(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PerformanceReview> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let now = Utc::now();

    let result = sqlx::query_as::<_, PerformanceReview>(
        only_own_schema_query!("hrm", r#"
        UPDATE hrm.performance_reviews
        SET status = $3, updated_at = $2
        WHERE id = $1 AND status = $4 AND deleted_at IS NULL
        RETURNING id, employee_id, review_period, reviewer_id, status, overall_rating, self_rating, manager_rating, final_rating, comments, created_at, updated_at
        "#)
    )
    .bind(id)
    .bind(now)
    .bind(PerformanceReviewStatus::Approved.as_db_str())
    .bind(PerformanceReviewStatus::Submitted.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(review)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(normalize_review(review), "绩效评核已批准")
        }
        Ok(None) => ApiResponse::<PerformanceReview>::not_found("绩效评核不存在或状态不正确"),
        Err(e) => {
            tracing::error!("批准绩效评核失败: {}", e);
            ApiResponse::<PerformanceReview>::server_error("批准绩效评核失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("bearerAuth" = [])),
    path = "/performance-goals",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "performance"
)]
pub async fn list_goals(
    State(_state): State<ApiState>,
    Query(params): Query<QueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(10).min(100);
    let offset = (page - 1) * page_size;

    let emp_id = params.employee_id;
    let status_filter = match PerformanceGoalStatus::parse_filter(params.status.as_deref()) {
        Ok(v) => v.map(|x| x.as_db_str().to_string()),
        Err(_) => return ApiResponse::bad_request("非法的绩效目标状态筛选值"),
    };

    let result = sqlx::query_as::<_, PerformanceGoal>(
        only_own_schema_query!("hrm", r#"
        SELECT id, employee_id, title, description, target, weight, achieved, status, due_date, created_at, updated_at
        FROM hrm.performance_goals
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
                SELECT COUNT(*) FROM hrm.performance_goals
                WHERE deleted_at IS NULL
                  AND ($1::uuid IS NULL OR employee_id = $1)
                  AND ($2::text IS NULL OR status = $2)
                "#
            ))
            .bind(emp_id)
            .bind(&status_filter)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "items": items.into_iter().map(normalize_goal).collect::<Vec<_>>(),
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "查询成功",
            )
        }
        Err(e) => {
            tracing::error!("查询绩效目标列表失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("查询绩效目标列表失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["hrm:write"])),
    path = "/performance-goals",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "hrm"
)]
pub async fn create_goal(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreatePerformanceGoalRequest>,
) -> ApiResponse<PerformanceGoal> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    if req.employee_id.is_nil() {
        return ApiResponse::from(TopemsError::ValidationFailed("员工ID不能为空".to_string()));
    }

    if req.title.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "目标标题不能为空".to_string(),
        ));
    }

    let id = Uuid::new_v4();
    let now = Utc::now();
    let claims_tenant = claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
        .unwrap_or_else(Uuid::nil);

    let result = sqlx::query_as::<_, PerformanceGoal>(
        only_own_schema_query!("hrm", r#"
        INSERT INTO hrm.performance_goals (id, tenant_id, employee_id, title, description, target, weight, status, due_date, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        RETURNING id, employee_id, title, description, target, weight, achieved, status, due_date, created_at, updated_at
        "#)
    )
    .bind(id)
    .bind(claims_tenant)
    .bind(req.employee_id)
    .bind(&req.title)
    .bind(&req.description)
    .bind(&req.target)
    .bind(&req.weight)
    .bind(PerformanceGoalStatus::DEFAULT.as_db_str())
    .bind(req.due_date)
    .bind(now)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(goal) => (
            ApiResponse::success(normalize_goal(goal.clone()), "绩效目标创建成功"),
            "success",
            None,
        ),
        Err(e) => {
            tracing::error!("创建绩效目标失败: {}", e);
            let err = classify_write_violation(&e)
                .unwrap_or_else(|| TopemsError::Internal("创建绩效目标失败".to_string()));
            (ApiResponse::from(err), "error", Some(e.to_string()))
        }
    };

    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(goal) = &result {
        serde_json::to_value(goal).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "create".to_string(),
        "performance_goal".to_string(),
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
    security(("bearerAuth" = [])),
    path = "/performance-goals/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "performance"
)]
pub async fn get_goal(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PerformanceGoal> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query_as::<_, PerformanceGoal>(
        only_own_schema_query!("hrm", "SELECT id, employee_id, title, description, target, weight, achieved, status, due_date, created_at, updated_at FROM hrm.performance_goals WHERE id = $1 AND deleted_at IS NULL")
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(goal)) => ApiResponse::success(normalize_goal(goal), "查询成功"),
        Ok(None) => ApiResponse::<PerformanceGoal>::not_found("绩效目标不存在"),
        Err(e) => {
            tracing::error!("查询绩效目标失败: {}", e);
            ApiResponse::<PerformanceGoal>::server_error("查询绩效目标失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["hrm:write"])),
    path = "/performance-goals/{id}",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "hrm"
)]
pub async fn update_goal(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdatePerformanceGoalRequest>,
) -> ApiResponse<PerformanceGoal> {
    let status = match req.status.as_deref().map(str::trim) {
        None => None,
        Some("") => None,
        Some(v) => match PerformanceGoalStatus::from_db_str(v) {
            Some(s) => Some(s.as_db_str()),
            None => return ApiResponse::bad_request("非法的绩效目标状态"),
        },
    };
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let now = Utc::now();

    let result = sqlx::query_as::<_, PerformanceGoal>(
        only_own_schema_query!("hrm", r#"
        UPDATE hrm.performance_goals
        SET
            title = COALESCE($1, title),
            description = COALESCE($2, description),
            target = COALESCE($3, target),
            weight = COALESCE($4, weight),
            achieved = COALESCE($5, achieved),
            status = COALESCE($6, status),
            due_date = COALESCE($7, due_date),
            updated_at = $8
        WHERE id = $9 AND deleted_at IS NULL
        RETURNING id, employee_id, title, description, target, weight, achieved, status, due_date, created_at, updated_at
        "#)
    )
    .bind(&req.title)
    .bind(&req.description)
    .bind(&req.target)
    .bind(&req.weight)
    .bind(&req.achieved)
    .bind(status)
    .bind(req.due_date)
    .bind(now)
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(goal)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(normalize_goal(goal), "绩效目标更新成功")
        }
        Ok(None) => ApiResponse::<PerformanceGoal>::not_found("绩效目标不存在"),
        Err(e) => {
            tracing::error!("更新绩效目标失败: {}", e);
            ApiResponse::<PerformanceGoal>::server_error("更新绩效目标失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["hrm:write"])),
    path = "/performance-goals/{id}",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "hrm"
)]
pub async fn delete_goal(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query(only_own_schema_query!(
        "hrm",
        "UPDATE hrm.performance_goals SET deleted_at = NOW() WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => (
            ApiResponse::success(id.to_string(), "绩效目标已删除"),
            "success".to_string(),
            None,
        ),
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("绩效目标不存在".to_string())),
            "error".to_string(),
            Some("绩效目标不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除绩效目标失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("删除绩效目标失败".to_string())),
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
        "performance_goal".to_string(),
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
    get,
    security(("bearerAuth" = [])),
    path = "/employees/{id}/performance-reviews",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "performance"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_employee_reviews(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query_as::<_, PerformanceReview>(
        only_own_schema_query!("hrm", "SELECT id, employee_id, review_period, reviewer_id, status, overall_rating, self_rating, manager_rating, final_rating, comments, created_at, updated_at FROM hrm.performance_reviews WHERE deleted_at IS NULL AND employee_id = $1 ORDER BY created_at DESC")
    )
    .bind(id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let total = items.len() as i64;
            ApiResponse::success(
                serde_json::json!({
                    "items": items.into_iter().map(normalize_review).collect::<Vec<_>>(),
                    "total": total
                }),
                "查询成功",
            )
        }
        Err(e) => {
            tracing::error!("查询员工绩效评核失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("查询员工绩效评核失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("bearerAuth" = [])),
    path = "/employees/{id}/performance-goals",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "performance"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_employee_goals(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = guard.as_mut().expect("rls txn missing");
    let result = sqlx::query_as::<_, PerformanceGoal>(
        only_own_schema_query!("hrm", "SELECT id, employee_id, title, description, target, weight, achieved, status, due_date, created_at, updated_at FROM hrm.performance_goals WHERE employee_id = $1 AND deleted_at IS NULL ORDER BY created_at DESC")
    )
    .bind(id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let total = items.len() as i64;
            ApiResponse::success(
                serde_json::json!({
                    "items": items.into_iter().map(normalize_goal).collect::<Vec<_>>(),
                    "total": total
                }),
                "查询成功",
            )
        }
        Err(e) => {
            tracing::error!("查询员工绩效目标失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("查询员工绩效目标失败")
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
    fn test_performance_review_roundtrip_full() {
        roundtrip(&PerformanceReview {
            id: Uuid::new_v4(),
            employee_id: Uuid::new_v4(),
            review_period: "2024-Q1".to_string(),
            reviewer_id: Some(Uuid::new_v4()),
            status: "draft".to_string(),
            overall_rating: Some(dec(85)),
            self_rating: Some(dec(80)),
            manager_rating: Some(dec(90)),
            final_rating: Some(dec(85)),
            comments: Some("Good performance".to_string()),
            created_at: now(),
            updated_at: now(),
            employee_no: None,
            employee_name: None,
            department_name: None,
        });
    }

    #[test]
    fn test_performance_review_roundtrip_minimal() {
        roundtrip(&PerformanceReview {
            id: Uuid::new_v4(),
            employee_id: Uuid::new_v4(),
            review_period: "2024-H1".to_string(),
            reviewer_id: None,
            status: "submitted".to_string(),
            overall_rating: None,
            self_rating: None,
            manager_rating: None,
            final_rating: None,
            comments: None,
            created_at: now(),
            updated_at: now(),
            employee_no: None,
            employee_name: None,
            department_name: None,
        });
    }

    #[test]
    fn test_performance_goal_roundtrip_full() {
        roundtrip(&PerformanceGoal {
            id: Uuid::new_v4(),
            employee_id: Uuid::new_v4(),
            title: "Increase sales by 20%".to_string(),
            description: Some("Q1 sales target".to_string()),
            target: Some("120% of Q4".to_string()),
            weight: dec(50),
            achieved: Some(dec(110)),
            status: "in_progress".to_string(),
            due_date: Some(now()),
            created_at: now(),
            updated_at: now(),
        });
    }

    #[test]
    fn test_performance_goal_roundtrip_minimal() {
        roundtrip(&PerformanceGoal {
            id: Uuid::new_v4(),
            employee_id: Uuid::new_v4(),
            title: "Complete training".to_string(),
            description: None,
            target: None,
            weight: dec(100),
            achieved: None,
            status: "pending".to_string(),
            due_date: None,
            created_at: now(),
            updated_at: now(),
        });
    }

    #[test]
    fn test_create_performance_review_request_roundtrip() {
        roundtrip(&CreatePerformanceReviewRequest {
            employee_id: Uuid::new_v4(),
            review_period: "2024-Q2".to_string(),
            reviewer_id: Some(Uuid::new_v4()),
        });
        roundtrip(&CreatePerformanceReviewRequest {
            employee_id: Uuid::new_v4(),
            review_period: "2024-Q2".to_string(),
            reviewer_id: None,
        });
    }

    #[test]
    fn test_update_performance_review_request_roundtrip_all_none() {
        roundtrip(&UpdatePerformanceReviewRequest {
            reviewer_id: None,
            status: None,
            overall_rating: None,
            self_rating: None,
            manager_rating: None,
            final_rating: None,
            comments: None,
        });
    }

    #[test]
    fn test_update_performance_review_request_roundtrip_all_some() {
        roundtrip(&UpdatePerformanceReviewRequest {
            reviewer_id: Some(Uuid::new_v4()),
            status: Some("approved".to_string()),
            overall_rating: Some(dec(95)),
            self_rating: Some(dec(90)),
            manager_rating: Some(dec(95)),
            final_rating: Some(dec(92)),
            comments: Some("Excellent work".to_string()),
        });
    }

    #[test]
    fn test_create_performance_goal_request_roundtrip() {
        roundtrip(&CreatePerformanceGoalRequest {
            employee_id: Uuid::new_v4(),
            title: "Improve code quality".to_string(),
            description: Some("Reduce bug count".to_string()),
            target: Some("50% fewer bugs".to_string()),
            weight: dec(30),
            due_date: Some(now()),
        });
        roundtrip(&CreatePerformanceGoalRequest {
            employee_id: Uuid::new_v4(),
            title: "New goal".to_string(),
            description: None,
            target: None,
            weight: dec(70),
            due_date: None,
        });
    }

    #[test]
    fn test_update_performance_goal_request_roundtrip_all_none() {
        roundtrip(&UpdatePerformanceGoalRequest {
            title: None,
            description: None,
            target: None,
            weight: None,
            achieved: None,
            status: None,
            due_date: None,
        });
    }

    #[test]
    fn test_update_performance_goal_request_roundtrip_all_some() {
        roundtrip(&UpdatePerformanceGoalRequest {
            title: Some("Updated goal".to_string()),
            description: Some("Updated desc".to_string()),
            target: Some("New target".to_string()),
            weight: Some(dec(40)),
            achieved: Some(dec(35)),
            status: Some("completed".to_string()),
            due_date: Some(now()),
        });
    }

    #[test]
    fn test_query_params_deserialize_all_none() {
        let json = r#"{}"#;
        let params: QueryParams = serde_json::from_str(json).expect("deserialize");
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
        assert!(params.employee_id.is_none());
        assert!(params.review_period.is_none());
        assert!(params.status.is_none());
    }

    #[test]
    fn test_query_params_deserialize_all_some() {
        let emp = Uuid::new_v4();
        let json = format!(
            r#"{{"page":1,"page_size":20,"employee_id":"{}","review_period":"2024-Q1","status":"draft"}}"#,
            emp
        );
        let params: QueryParams = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(params.page, Some(1));
        assert_eq!(params.page_size, Some(20));
        assert_eq!(params.employee_id, Some(emp));
        assert_eq!(params.review_period.as_deref(), Some("2024-Q1"));
        assert_eq!(params.status.as_deref(), Some("draft"));
    }

    #[test]
    fn test_create_routes_returns_router() {
        // Verify create_routes compiles and returns a Router without panic
        let _router = create_routes();
    }
}
