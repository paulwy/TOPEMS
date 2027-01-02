//! Production Plan handlers (migrated from APS)
//! 生产计划管理：创建、查询、更新、删除、提交审批、审批通过/拒绝

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::modules::production_plan_status::ProductionPlanStatus;
use crate::shared::aps_fsm::production_plan_can_transition;
use crate::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::get_tenant_id_from_claims as get_tenant_id;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::{response::ApiResponse, TopemsError};
use utoipa::ToSchema;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/production-plans", get(list_plans).post(create_plan))
        .route(
            "/production-plans/{id}",
            get(get_plan).put(update_plan).delete(delete_plan),
        )
        .route("/production-plans/{id}/submit", post(submit_plan))
        .route("/production-plans/{id}/approve", post(approve_plan))
        .route("/production-plans/{id}/reject", post(reject_plan))
        .route(
            "/production-plans/{id}/execution-comparison",
            get(get_execution_comparison),
        )
}

// ==================== Data Types ====================

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, ToSchema)]
pub struct ProductionPlan {
    pub id: Uuid,
    pub plan_no: String,
    pub plan_name: String,
    pub plan_type: Option<String>,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub status: Option<String>,
    pub product_id: Option<Uuid>,
    pub product_name: Option<String>,
    pub target_quantity: Option<f64>,
    pub notes: Option<String>,
    pub tenant_id: Option<Uuid>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ListPlansQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    status: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreatePlanRequest {
    pub plan_no: String,
    pub plan_name: String,
    #[serde(default = "default_plan_type")]
    pub plan_type: String,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub product_id: Option<Uuid>,
    pub product_name: Option<String>,
    pub target_quantity: Option<f64>,
    pub notes: Option<String>,
}

fn default_plan_type() -> String {
    "monthly".to_string()
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdatePlanRequest {
    pub plan_name: Option<String>,
    pub plan_type: Option<String>,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub status: Option<String>,
    pub product_id: Option<Uuid>,
    pub product_name: Option<String>,
    pub target_quantity: Option<f64>,
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ApprovalRequest {
    pub operator: String,
    pub comment: Option<String>,
}

// ==================== Database Init ====================

// ==================== Helpers ====================

fn can_transition(from: &str, to: &str) -> bool {
    production_plan_can_transition(from, to).is_ok()
}

// ==================== Handlers ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:production-plan:read"])),
    path = "/production-plans",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ProductionPlan"
)]
pub async fn list_plans(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<ListPlansQuery>,
) -> ApiResponse<serde_json::Value> {
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    let tenant_id = get_tenant_id(&claims);
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立生产计划作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter = match params.status.as_deref() {
        None => None,
        Some(raw) => match ProductionPlanStatus::from_db_str(raw) {
            Some(v) => Some(v.as_db_str().to_string()),
            None => return ApiResponse::bad_request("无效的生产计划状态"),
        },
    };

    let result = sqlx::query_as::<_, ProductionPlan>(
        r#"
        SELECT id, plan_no, plan_name, plan_type, start_date, end_date, status,
               product_id, product_name, target_quantity::float8, notes, tenant_id, created_at, updated_at
        FROM mes.production_plans
        WHERE tenant_id = $1
          AND status IN ('draft','pending_approval','approved','in_progress','completed','cancelled')
          AND ($2::text IS NULL OR plan_no ILIKE $2 OR plan_name ILIKE $2)
          AND ($3::text IS NULL OR status = $3)
        ORDER BY created_at DESC
        LIMIT $4 OFFSET $5
        "#,
    )
    .bind(tenant_id)
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    match result {
        Ok(plans) => {
            let total = sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*) FROM mes.production_plans
                WHERE tenant_id = $1
                  AND status IN ('draft','pending_approval','approved','in_progress','completed','cancelled')
                  AND ($2::text IS NULL OR plan_no ILIKE $2 OR plan_name ILIKE $2)
                  AND ($3::text IS NULL OR status = $3)
                "#,
            )
            .bind(tenant_id)
            .bind(&search_pattern)
            .bind(&status_filter)
            .fetch_one(&mut scope)
            .await;
            let total = match total {
                Ok(t) => t,
                Err(e) => {
                    tracing::error!("[mes] 生产计划计数失败: {}", e);
                    return ApiResponse::server_error("获取生产计划列表失败");
                }
            };

            ApiResponse::success(
                serde_json::json!({
                    "plans": plans,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取生产计划列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取生产计划列表失败: {}", e);
            ApiResponse::server_error("获取生产计划列表失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:production-plan:read"])),
    path = "/production-plans/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ProductionPlan"
)]
pub async fn get_plan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ProductionPlan> {
    let tenant_id = get_tenant_id(&claims);
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立生产计划作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let result = sqlx::query_as::<_, ProductionPlan>(
        r#"
        SELECT id, plan_no, plan_name, plan_type, start_date, end_date, status,
               product_id, product_name, target_quantity::float8, notes, tenant_id, created_at, updated_at
        FROM mes.production_plans
        WHERE id = $1 AND status IN ('draft','pending_approval','approved','in_progress','completed','cancelled') AND tenant_id = $2
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(plan)) => ApiResponse::success(plan, "获取生产计划成功"),
        Ok(None) => ApiResponse::not_found("生产计划不存在"),
        Err(e) => {
            tracing::error!("获取生产计划失败: {}", e);
            ApiResponse::server_error("获取生产计划失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:production_schedule:create"])),
    post,
    path = "/production-plans",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn create_plan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreatePlanRequest>,
) -> ApiResponse<ProductionPlan> {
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
            tracing::error!("建立生产计划作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let result = sqlx::query_as::<_, ProductionPlan>(
        r#"
        INSERT INTO mes.production_plans
            (id, plan_no, plan_name, plan_type, start_date, end_date, status,
             product_id, product_name, target_quantity, notes, tenant_id, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, 'draft', $7, $8, $9, $10, $11, $12, $13)
        RETURNING id, plan_no, plan_name, plan_type, start_date, end_date, status,
                  product_id, product_name, target_quantity::float8, notes, tenant_id, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(&req.plan_no)
    .bind(&req.plan_name)
    .bind(&req.plan_type)
    .bind(req.start_date)
    .bind(req.end_date)
    .bind(req.product_id)
    .bind(&req.product_name)
    .bind(req.target_quantity)
    .bind(&req.notes)
    .bind(tenant_id)
    .bind(now)
    .bind(now)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(plan) => ApiResponse::success(plan, "生产计划创建成功"),
        Err(e) => {
            tracing::error!("创建生产计划失败: {}", e);
            ApiResponse::server_error("创建生产计划失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:production_schedule:update"])),
    put,
    path = "/production-plans/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn update_plan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdatePlanRequest>,
) -> ApiResponse<ProductionPlan> {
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
            tracing::error!("建立生产计划作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = sqlx::query_as::<_, ProductionPlan>(
        r#"
        SELECT id, plan_no, plan_name, plan_type, start_date, end_date, status,
               product_id, product_name, target_quantity::float8, notes, tenant_id, created_at, updated_at
        FROM mes.production_plans
        WHERE id = $1 AND status IN ('draft','pending_approval','approved','in_progress','completed','cancelled') AND tenant_id = $2
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let existing = match existing {
        Ok(Some(p)) => p,
        Ok(None) => return ApiResponse::not_found("生产计划不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询生产计划失败", e)),
    };

    let plan_name = req.plan_name.unwrap_or(existing.plan_name);
    let plan_type = req.plan_type.or(existing.plan_type).unwrap_or_default();
    let start_date = req.start_date.or(existing.start_date);
    let end_date = req.end_date.or(existing.end_date);
    if let Some(raw) = req.status.as_deref() {
        match ProductionPlanStatus::from_db_str(raw) {
            Some(v) if Some(v.as_db_str()) == existing.status.as_deref() => {}
            Some(_) => {
                return ApiResponse::bad_request("生产计划状态只能通过审批流变更");
            }
            None => return ApiResponse::bad_request("无效的生产计划状态"),
        }
    }
    let product_id = req.product_id.or(existing.product_id);
    let product_name = req.product_name.or(existing.product_name);
    let notes = req.notes.or(existing.notes);
    let target_quantity = req.target_quantity.or(existing.target_quantity);
    let now = Utc::now();

    let result = sqlx::query_as::<_, ProductionPlan>(
        r#"
        UPDATE mes.production_plans SET
            plan_name = $1, plan_type = $2, start_date = $3, end_date = $4,
            status = COALESCE($5, status), product_id = $6, product_name = $7, target_quantity = $8,
            notes = $9, updated_at = $10
        WHERE id = $11 AND tenant_id = $12
          AND status IN ('draft','pending_approval','approved','in_progress','completed','cancelled')
        RETURNING id, plan_no, plan_name, plan_type, start_date, end_date, status,
                  product_id, product_name, target_quantity::float8, notes, tenant_id, created_at, updated_at
        "#,
    )
    .bind(&plan_name)
    .bind(&plan_type)
    .bind(start_date)
    .bind(end_date)
    .bind(existing.status)
    .bind(product_id)
    .bind(&product_name)
    .bind(target_quantity)
    .bind(&notes)
    .bind(now)
    .bind(id)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(plan) => ApiResponse::success(plan, "生产计划更新成功"),
        Err(e) => {
            tracing::error!("更新生产计划失败: {}", e);
            ApiResponse::server_error("更新生产计划失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:production_schedule:delete"])),
    delete,
    path = "/production-plans/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_plan(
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
            tracing::error!("建立生产计划作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let result = sqlx::query("DELETE FROM mes.production_plans WHERE id = $1 AND tenant_id = $2")
        .bind(id)
        .bind(tenant_id)
        .execute(&mut scope)
        .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            ApiResponse::success(serde_json::json!({"id": id}), "生产计划删除成功")
        }
        Ok(_) => ApiResponse::not_found("生产计划不存在"),
        Err(e) => {
            tracing::error!("删除生产计划失败: {}", e);
            ApiResponse::server_error("删除生产计划失败")
        }
    }
}

// ==================== State Machine Handlers ====================

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:production-plan:write"])),
    path = "/production-plans/{id}/submit",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ProductionPlan"
)]
pub async fn submit_plan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ProductionPlan> {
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
            tracing::error!("建立生产计划作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = match sqlx::query_as::<_, ProductionPlan>(
        "SELECT id, plan_no, plan_name, plan_type, start_date, end_date, status, product_id, product_name, target_quantity::float8, notes, tenant_id, created_at, updated_at FROM mes.production_plans WHERE id = $1 AND status IN ('draft','pending_approval','approved','in_progress','completed','cancelled') AND tenant_id = $2::uuid",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(p)) => p,
        Ok(None) => return ApiResponse::not_found("生产计划不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
    };

    if !can_transition(existing.status.as_deref().unwrap_or(""), "pending_approval") {
        return ApiResponse::bad_request(&format!(
            "当前状态 {} 不允许提交审批",
            existing.status.as_deref().unwrap_or("")
        ));
    }

    let now = Utc::now();
    let result = sqlx::query_as::<_, ProductionPlan>(
        "UPDATE mes.production_plans SET status = 'pending_approval', updated_at = $1 WHERE id = $2 AND status = 'draft' AND tenant_id = $3::uuid RETURNING id, plan_no, plan_name, plan_type, start_date, end_date, status, product_id, product_name, target_quantity::float8, notes, tenant_id, created_at, updated_at",
    )
    .bind(now)
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(plan)) => ApiResponse::success(plan, "生产计划提交成功"),
        Ok(None) => ApiResponse::conflict("生产计划状态已变更，请刷新后重试"),
        Err(e) => {
            tracing::error!("提交生产计划失败: {}", e);
            ApiResponse::server_error("提交生产计划失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:production-plan:write"])),
    path = "/production-plans/{id}/approve",
    request_body = ApprovalRequest,
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ProductionPlan"
)]
pub async fn approve_plan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(_req): Json<ApprovalRequest>,
) -> ApiResponse<ProductionPlan> {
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
            tracing::error!("建立生产计划作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = match sqlx::query_as::<_, ProductionPlan>(
        "SELECT id, plan_no, plan_name, plan_type, start_date, end_date, status, product_id, product_name, target_quantity::float8, notes, tenant_id, created_at, updated_at FROM mes.production_plans WHERE id = $1 AND status IN ('draft','pending_approval','approved','in_progress','completed','cancelled') AND tenant_id = $2::uuid",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(p)) => p,
        Ok(None) => return ApiResponse::not_found("生产计划不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
    };

    if !can_transition(existing.status.as_deref().unwrap_or(""), "approved") {
        return ApiResponse::bad_request(&format!(
            "当前状态 {} 不允许审批通过",
            existing.status.as_deref().unwrap_or("")
        ));
    }

    let now = Utc::now();
    let result = sqlx::query_as::<_, ProductionPlan>(
        "UPDATE mes.production_plans SET status = 'approved', updated_at = $1 WHERE id = $2 AND status = 'pending_approval' AND tenant_id = $3::uuid RETURNING id, plan_no, plan_name, plan_type, start_date, end_date, status, product_id, product_name, target_quantity::float8, notes, tenant_id, created_at, updated_at",
    )
    .bind(now)
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(plan)) => ApiResponse::success(plan, "生产计划审批通过"),
        Ok(None) => ApiResponse::conflict("生产计划状态已变更，请刷新后重试"),
        Err(e) => {
            tracing::error!("审批生产计划失败: {}", e);
            ApiResponse::server_error("审批生产计划失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:production-plan:write"])),
    path = "/production-plans/{id}/reject",
    request_body = ApprovalRequest,
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "ProductionPlan"
)]
pub async fn reject_plan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(_req): Json<ApprovalRequest>,
) -> ApiResponse<ProductionPlan> {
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
            tracing::error!("建立生产计划作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let existing = match sqlx::query_as::<_, ProductionPlan>(
        "SELECT id, plan_no, plan_name, plan_type, start_date, end_date, status, product_id, product_name, target_quantity::float8, notes, tenant_id, created_at, updated_at FROM mes.production_plans WHERE id = $1 AND status IN ('draft','pending_approval','approved','in_progress','completed','cancelled') AND tenant_id = $2::uuid",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(p)) => p,
        Ok(None) => return ApiResponse::not_found("生产计划不存在"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询失败", e)),
    };

    if !can_transition(existing.status.as_deref().unwrap_or(""), "draft") {
        return ApiResponse::bad_request(&format!(
            "当前状态 {} 不允许驳回",
            existing.status.as_deref().unwrap_or("")
        ));
    }

    let now = Utc::now();
    let result = sqlx::query_as::<_, ProductionPlan>(
        "UPDATE mes.production_plans SET status = 'draft', updated_at = $1 WHERE id = $2 AND status = 'pending_approval' AND tenant_id = $3::uuid RETURNING id, plan_no, plan_name, plan_type, start_date, end_date, status, product_id, product_name, target_quantity::float8, notes, tenant_id, created_at, updated_at",
    )
    .bind(now)
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(plan)) => ApiResponse::success(plan, "生产计划已驳回"),
        Ok(None) => ApiResponse::conflict("生产计划状态已变更，请刷新后重试"),
        Err(e) => {
            tracing::error!("驳回生产计划失败: {}", e);
            ApiResponse::server_error("驳回生产计划失败")
        }
    }
}

// ==================== 计划执行对比（计划 vs 实际产出） ====================

/// 时间粒度：`day` / `week`（周一为周首）/ `month`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExecutionGranularity {
    Day,
    Week,
    Month,
}

impl ExecutionGranularity {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "day" | "daily" => Some(Self::Day),
            "week" | "weekly" => Some(Self::Week),
            "month" | "monthly" => Some(Self::Month),
            _ => None,
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }
}

/// 一次请求最多返回的时间桶数量：日粒度跨年会把响应撑到上千桶，直接拒绝
const MAX_EXECUTION_PERIODS: usize = 400;

/// 计划执行对比查询参数
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ExecutionComparisonQuery {
    /// 时间粒度：`day` / `week` / `month`，默认 `week`
    pub granularity: Option<String>,
}

/// 单个时间桶的计划 / 实际产出
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ExecutionPeriod {
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub label: String,
    /// 计划量：按自然日在计划窗口内分摊（`target_quantity × 本桶天数 / 窗口天数`）
    pub planned_quantity: f64,
    /// 实际产出：窗口内报工 `output_quantity`（排除 rejected、cancelled 与已删除报工）
    pub actual_quantity: f64,
    /// 已审核产出：仅统计 `status = 'approved'` 的报工
    pub approved_quantity: f64,
    pub cumulative_planned: f64,
    pub cumulative_actual: f64,
    pub report_count: i64,
}

/// 生产计划执行对比结果
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ExecutionComparison {
    pub plan_id: Uuid,
    pub plan_no: String,
    pub plan_name: String,
    pub granularity: String,
    /// `product`：按计划绑定产品统计；`all_products`：计划未绑定产品，统计窗口内全部报工
    pub scope: String,
    pub product_id: Option<Uuid>,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub target_quantity: f64,
    pub total_actual: f64,
    pub total_approved: f64,
    /// `total_actual / target_quantity × 100`，目标为 0 时按 0 返回
    pub adherence_rate: f64,
    pub reports_included: i64,
    pub periods: Vec<ExecutionPeriod>,
    pub warnings: Vec<String>,
}

/// `mes.work_reports` 按日聚合的一行（SQL 只做按日汇总，分桶在内存完成，
/// 这样 day/week/month 三种粒度共用同一份数据、口径一致）
#[derive(Debug, Clone, FromRow)]
struct DailyActualRow {
    day: NaiveDate,
    output_quantity: f64,
    approved_quantity: f64,
    report_count: i64,
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// 月份边界（当月 1 日 ~ 当月最后一日）
fn month_bounds(day: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let first = NaiveDate::from_ymd_opt(day.year(), day.month(), 1)?;
    let (next_year, next_month) = if day.month() == 12 {
        (day.year() + 1, 1)
    } else {
        (day.year(), day.month() + 1)
    };
    let next_first = NaiveDate::from_ymd_opt(next_year, next_month, 1)?;
    Some((first, next_first - Duration::days(1)))
}

/// 把 [start, end] 按粒度切成连续、覆盖完整的时间桶（首尾桶可被窗口裁切）
fn execution_periods(
    start: NaiveDate,
    end: NaiveDate,
    granularity: ExecutionGranularity,
) -> Result<Vec<(NaiveDate, NaiveDate)>, &'static str> {
    if end < start {
        return Err("生产计划结束日期早于开始日期");
    }
    let mut cursor = match granularity {
        ExecutionGranularity::Day => start,
        ExecutionGranularity::Week => {
            start - Duration::days(i64::from(start.weekday().num_days_from_monday()))
        }
        ExecutionGranularity::Month => month_bounds(start).ok_or("生产计划开始日期非法")?.0,
    };

    let mut periods: Vec<(NaiveDate, NaiveDate)> = Vec::new();
    while cursor <= end {
        let bucket_end = match granularity {
            ExecutionGranularity::Day => cursor,
            ExecutionGranularity::Week => cursor + Duration::days(6),
            ExecutionGranularity::Month => month_bounds(cursor).ok_or("生产计划日期非法")?.1,
        };
        let clamped_start = cursor.max(start);
        let clamped_end = bucket_end.min(end);
        periods.push((clamped_start, clamped_end));
        if periods.len() > MAX_EXECUTION_PERIODS {
            return Err("时间窗口过大：请改用更粗的粒度或缩短计划周期");
        }
        cursor = bucket_end + Duration::days(1);
    }
    Ok(periods)
}

fn period_label(start: NaiveDate, end: NaiveDate, granularity: ExecutionGranularity) -> String {
    match granularity {
        ExecutionGranularity::Day => start.format("%Y-%m-%d").to_string(),
        ExecutionGranularity::Week => {
            format!("{}~{}", start.format("%Y-%m-%d"), end.format("%m-%d"))
        }
        ExecutionGranularity::Month => start.format("%Y-%m").to_string(),
    }
}

/// 闭区间自然日天数（含首尾）；天数超出 i32 视为上限，避免 `as` 截断
fn inclusive_days(start: NaiveDate, end: NaiveDate) -> f64 {
    let days = end.signed_duration_since(start).num_days() + 1;
    f64::from(i32::try_from(days).unwrap_or(i32::MAX))
}

/// 计划量按自然日占比分摊到各桶，实际量按报工日期落桶，累计值逐桶递推
fn aggregate_execution(
    periods: &[(NaiveDate, NaiveDate)],
    daily: &[DailyActualRow],
    target_quantity: f64,
    granularity: ExecutionGranularity,
) -> Vec<ExecutionPeriod> {
    let total_days: f64 = periods.iter().map(|(s, e)| inclusive_days(*s, *e)).sum();

    let mut out = Vec::with_capacity(periods.len());
    let mut cumulative_planned = 0.0;
    let mut cumulative_actual = 0.0;

    for (index, (period_start, period_end)) in periods.iter().enumerate() {
        let planned_days = inclusive_days(*period_start, *period_end);
        let planned = if total_days > 0.0 {
            target_quantity * planned_days / total_days
        } else {
            0.0
        };

        let mut actual = 0.0;
        let mut approved = 0.0;
        let mut reports = 0_i64;
        for row in daily {
            if row.day >= *period_start && row.day <= *period_end {
                actual += row.output_quantity;
                approved += row.approved_quantity;
                reports += row.report_count;
            }
        }

        cumulative_planned += planned;
        cumulative_actual += actual;
        let last = index + 1 == periods.len();
        out.push(ExecutionPeriod {
            period_start: *period_start,
            period_end: *period_end,
            label: period_label(*period_start, *period_end, granularity),
            planned_quantity: round2(planned),
            actual_quantity: round2(actual),
            approved_quantity: round2(approved),
            // 末桶用总量回填，避免分摊舍入让累计值与目标量出现分位差
            cumulative_planned: if last {
                round2(target_quantity)
            } else {
                round2(cumulative_planned)
            },
            cumulative_actual: round2(cumulative_actual),
            report_count: reports,
        });
    }
    out
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:production-plan:read"])),
    path = "/production-plans/{id}/execution-comparison",
    params(
        ("id" = String, Path, description = "生产计划 ID"),
        ("granularity" = Option<String>, Query, description = "时间粒度：day/week/month，默认 week"),
    ),
    responses(
        (status = 200, description = "计划执行对比结果（字段见 ExecutionComparison）", body = serde_json::Value),
        (status = 400, description = "粒度或计划窗口非法"),
        (status = 404, description = "生产计划不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
    tag = "ProductionPlan"
)]
pub async fn get_execution_comparison(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Query(query): Query<ExecutionComparisonQuery>,
) -> ApiResponse<ExecutionComparison> {
    let granularity = match query.granularity.as_deref().map(str::trim) {
        None | Some("") => ExecutionGranularity::Week,
        Some(raw) => match ExecutionGranularity::parse(raw) {
            Some(value) => value,
            None => return ApiResponse::bad_request("时间粒度仅支持 day/week/month"),
        },
    };

    let tenant_id = get_tenant_id(&claims);
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立生产计划执行对比作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务上下文缺失");
        }
    };

    let plan = match sqlx::query_as::<_, ProductionPlan>(
        r#"
        SELECT id, plan_no, plan_name, plan_type, start_date, end_date, status,
               product_id, product_name, target_quantity::float8, notes, tenant_id, created_at, updated_at
        FROM mes.production_plans
        WHERE id = $1
          AND status IN ('draft','pending_approval','approved','in_progress','completed','cancelled')
          AND tenant_id = $2
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(plan)) => plan,
        Ok(None) => return ApiResponse::not_found("生产计划不存在"),
        Err(e) => {
            tracing::error!("查询生产计划失败: {}", e);
            return ApiResponse::server_error("获取计划执行对比失败");
        }
    };

    let (Some(start_date), Some(end_date)) = (plan.start_date, plan.end_date) else {
        return ApiResponse::bad_request("生产计划未设置起止日期，无法计算执行对比");
    };

    let periods = match execution_periods(start_date, end_date, granularity) {
        Ok(value) => value,
        Err(message) => return ApiResponse::bad_request(message),
    };

    // 实际产出：按报工日期汇总。`rejected`、`cancelled` 与已删除报工不计入；`approved_quantity`
    // 单独统计，让「报出去的量」和「审核通过的量」不混成同一个数。
    let daily_rows = match sqlx::query_as::<_, DailyActualRow>(
        r#"
        SELECT wr.report_date::date AS day,
               COALESCE(SUM(wr.output_quantity), 0)::float8 AS output_quantity,
               COALESCE(SUM(CASE WHEN wr.status = 'approved' THEN wr.output_quantity ELSE 0 END), 0)::float8
                   AS approved_quantity,
               COUNT(*)::bigint AS report_count
        FROM mes.work_reports wr
        LEFT JOIN mes.production_orders po
               ON po.id = wr.order_id AND po.tenant_id = $1::uuid
        WHERE wr.tenant_id = $1::uuid
          AND wr.deleted_at IS NULL
          AND wr.status NOT IN ('rejected', 'cancelled')
          AND wr.report_date >= $2::date
          AND wr.report_date <= $3::date
          AND ($4::uuid IS NULL OR po.product_id = $4::uuid)
        GROUP BY wr.report_date
        ORDER BY wr.report_date
        "#,
    )
    .bind(tenant_id)
    .bind(start_date)
    .bind(end_date)
    .bind(plan.product_id)
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("汇总报工产出失败: {}", e);
            return ApiResponse::server_error("获取计划执行对比失败");
        }
    };

    let target_quantity = plan.target_quantity.unwrap_or(0.0);
    let series = aggregate_execution(&periods, &daily_rows, target_quantity, granularity);

    let total_actual: f64 = series.iter().map(|p| p.actual_quantity).sum();
    let total_approved: f64 = series.iter().map(|p| p.approved_quantity).sum();
    let reports_included: i64 = series.iter().map(|p| p.report_count).sum();
    let adherence_rate = if target_quantity > 0.0 {
        round2(total_actual / target_quantity * 100.0)
    } else {
        0.0
    };

    let mut warnings: Vec<String> = Vec::new();
    let scope_label = if plan.product_id.is_some() {
        "product"
    } else {
        warnings.push("计划未绑定产品，实际产出按窗口内全部报工统计，可能混入其他产品".to_string());
        "all_products"
    };
    if target_quantity <= 0.0 {
        warnings.push("计划未设置目标数量，计划量按 0 计算，达成率为 0".to_string());
    }
    if reports_included == 0 {
        warnings.push("计划窗口内没有报工记录，实际产出为 0".to_string());
    }
    if end_date > Utc::now().date_naive() {
        warnings.push("计划窗口尚未结束，后续时间桶的计划量为预排值".to_string());
    }

    let result = ExecutionComparison {
        plan_id: plan.id,
        plan_no: plan.plan_no,
        plan_name: plan.plan_name,
        granularity: granularity.as_str().to_string(),
        scope: scope_label.to_string(),
        product_id: plan.product_id,
        start_date,
        end_date,
        target_quantity: round2(target_quantity),
        total_actual: round2(total_actual),
        total_approved: round2(total_approved),
        adherence_rate,
        reports_included,
        periods: series,
        warnings,
    };

    ApiResponse::success(result, "获取计划执行对比成功")
}

// ==================== Tests ====================

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_default_plan_type() {
        assert_eq!(default_plan_type(), "monthly");
    }

    #[test]
    fn test_can_transition_valid() {
        assert!(can_transition("draft", "pending_approval"));
        assert!(can_transition("pending_approval", "approved"));
        assert!(can_transition("pending_approval", "draft"));
        assert!(can_transition("approved", "in_progress"));
        assert!(can_transition("in_progress", "completed"));
        assert!(can_transition("draft", "cancelled"));
    }

    #[test]
    fn test_can_transition_invalid() {
        assert!(!can_transition("draft", "approved"));
        assert!(!can_transition("approved", "pending_approval"));
        assert!(!can_transition("completed", "draft"));
        assert!(!can_transition("cancelled", "draft"));
    }

    // ---- 计划执行对比 ----

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn test_execution_periods_week_clamps_to_window() {
        let periods = execution_periods(
            date(2026, 12, 2),
            date(2026, 12, 15),
            ExecutionGranularity::Week,
        )
        .unwrap();
        assert_eq!(periods.len(), 3);
        assert_eq!(periods[0], (date(2026, 12, 2), date(2026, 12, 6)));
        assert_eq!(periods[1], (date(2026, 12, 7), date(2026, 12, 13)));
        assert_eq!(periods[2], (date(2026, 12, 14), date(2026, 12, 15)));
    }

    #[test]
    fn test_execution_periods_month_and_day() {
        let months = execution_periods(
            date(2026, 1, 15),
            date(2026, 3, 2),
            ExecutionGranularity::Month,
        )
        .unwrap();
        assert_eq!(months.len(), 3);
        assert_eq!(months[0], (date(2026, 1, 15), date(2026, 1, 31)));
        assert_eq!(months[1], (date(2026, 2, 1), date(2026, 2, 28)));
        assert_eq!(months[2], (date(2026, 3, 1), date(2026, 3, 2)));

        let days = execution_periods(
            date(2026, 3, 1),
            date(2026, 3, 3),
            ExecutionGranularity::Day,
        )
        .unwrap();
        assert_eq!(days.len(), 3);
        assert_eq!(days[2], (date(2026, 3, 3), date(2026, 3, 3)));
    }

    #[test]
    fn test_execution_periods_rejects_inverted_and_oversized_window() {
        assert!(execution_periods(
            date(2026, 3, 5),
            date(2026, 3, 1),
            ExecutionGranularity::Day
        )
        .is_err());
        assert!(execution_periods(
            date(2024, 1, 1),
            date(2026, 1, 1),
            ExecutionGranularity::Day
        )
        .is_err());
        // 同一窗口换成月粒度即可通过：粒度选择才是拒绝的原因
        assert!(execution_periods(
            date(2024, 1, 1),
            date(2026, 1, 1),
            ExecutionGranularity::Month
        )
        .is_ok());
    }

    #[test]
    fn test_aggregate_execution_splits_plan_by_days_and_carries_approved() {
        let periods = execution_periods(
            date(2026, 12, 1),
            date(2026, 12, 10),
            ExecutionGranularity::Day,
        )
        .unwrap();
        let daily = vec![
            DailyActualRow {
                day: date(2026, 12, 1),
                output_quantity: 30.0,
                approved_quantity: 20.0,
                report_count: 2,
            },
            DailyActualRow {
                day: date(2026, 12, 7),
                output_quantity: 60.0,
                approved_quantity: 0.0,
                report_count: 1,
            },
        ];
        let series = aggregate_execution(&periods, &daily, 100.0, ExecutionGranularity::Day);
        assert_eq!(series.len(), 10);
        assert_eq!(series[0].planned_quantity, 10.0);
        assert_eq!(series[0].actual_quantity, 30.0);
        assert_eq!(series[0].approved_quantity, 20.0);
        assert_eq!(series[0].report_count, 2);
        assert_eq!(series[6].actual_quantity, 60.0);
        assert_eq!(series[9].cumulative_planned, 100.0);
        assert_eq!(series[9].cumulative_actual, 90.0);
        assert_eq!(series[0].label, "2026-12-01");
    }

    #[test]
    fn test_aggregate_execution_zero_target_keeps_zero_plan() {
        let periods = execution_periods(
            date(2026, 12, 1),
            date(2026, 12, 2),
            ExecutionGranularity::Day,
        )
        .unwrap();
        let series = aggregate_execution(&periods, &[], 0.0, ExecutionGranularity::Day);
        assert!(series.iter().all(|p| p.planned_quantity == 0.0));
        assert!(series.iter().all(|p| p.actual_quantity == 0.0));
    }

    #[test]
    fn test_requires_approval() {
        assert!(crate::shared::aps_fsm::production_plan_requires_approval(
            "pending_approval",
            "approved"
        ));
        assert!(!crate::shared::aps_fsm::production_plan_requires_approval(
            "draft",
            "pending_approval"
        ));
        assert!(!crate::shared::aps_fsm::production_plan_requires_approval(
            "approved",
            "in_progress"
        ));
    }
}
