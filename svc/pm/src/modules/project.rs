use axum::{
    extract::{Extension, Path, State},
    http::HeaderMap,
    routing::get,
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::sync::Arc;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::{RlsTxnCell, TenantContext};
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::locale::Locale;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::scope::Db;
use topems_shared_event::event::{
    commit_retry, EventPublisher, EventType, PmProjectCompletedPayload, PmProjectCreatedPayload,
    PmProjectStatusChangedPayload,
};

use crate::modules::effective_tenant_id;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::models::project::{CreateProjectRequest, Project, ProjectStatus, UpdateProjectRequest};
use crate::services::audit::PmAuditService;

// ==================== Pure functions ====================

/// Validates a project status transition.
///
/// Allowed transitions:
/// - draft    -> pending, cancelled
/// - pending  -> active, cancelled, draft
/// - active   -> completed, cancelled, pending
/// - completed -> closed, active
/// - cancelled -> draft
/// - Same-state transitions are always valid (no-op).
pub fn is_valid_project_transition(from: &str, to: &str) -> bool {
    if from == to {
        return true;
    }
    match from {
        "draft" => matches!(to, "pending" | "cancelled"),
        "pending" => matches!(to, "active" | "cancelled" | "draft"),
        "active" => matches!(to, "completed" | "cancelled" | "pending"),
        "completed" => matches!(to, "closed" | "active"),
        "cancelled" => matches!(to, "draft"),
        "closed" => false,
        _ => false,
    }
}

/// 判断数据库错误是否为唯一约束冲突（SQLSTATE 23505）。
///
/// 项目编码 `code` 在租户内建有部分唯一索引，更新时编码撞到同租户其它项目会抛 23505；
/// 该错误应映射为 409 业务冲突，而不是落到通用 500。
fn is_unique_violation(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .and_then(|db| db.code())
        .map(|code| code == "23505")
        .unwrap_or(false)
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
/// Calculates project completion percentage based on completed vs total phases.
///
/// Returns a value in the range `[0.0, 100.0]`.
/// Returns `0.0` when `total_phases` is zero.
pub fn project_completion_pct(completed_phases: usize, total_phases: usize) -> f64 {
    if total_phases == 0 {
        return 0.0;
    }
    let pct = (completed_phases as f64 / total_phases as f64) * 100.0;
    pct.clamp(0.0, 100.0)
}

#[derive(Clone)]
pub struct AppState {
    pub pool: Db,
    pub event_publisher: Option<Arc<EventPublisher>>,
}

#[derive(Deserialize, ToSchema, IntoParams)]
pub struct ProjectQuery {
    pub project_type: Option<String>,
    pub status: Option<String>,
    pub page: Option<i32>,
    pub page_size: Option<i32>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProjectListResponse {
    /// 兼容字段（原名），新调用方请使用 items
    pub projects: Vec<Project>,
    /// 统一列表契约字段
    pub items: Vec<Project>,
    pub total: i32,
    pub page: i32,
    pub page_size: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProjectDashboardResponse {
    pub project: Project,
    pub progress: serde_json::Value,
    pub budget: serde_json::Value,
    pub members: Vec<serde_json::Value>,
    pub equipment: Vec<serde_json::Value>,
    pub benefits: serde_json::Value,
    pub risks: Vec<serde_json::Value>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GanttPhase {
    pub id: Uuid,
    pub name: String,
    pub project_id: Uuid,
    pub start_date: Option<chrono::DateTime<Utc>>,
    pub end_date: Option<chrono::DateTime<Utc>>,
    pub progress: i32,
    pub status: String,
    pub predecessor_ids: Vec<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GanttMilestone {
    pub id: Uuid,
    pub name: String,
    pub project_id: Uuid,
    pub date: chrono::DateTime<Utc>,
    pub status: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct GanttResource {
    pub id: Uuid,
    pub resource_type: String,
    pub name: String,
    pub assignments: Vec<serde_json::Value>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProjectGanttResponse {
    pub phases: Vec<GanttPhase>,
    pub milestones: Vec<GanttMilestone>,
    pub resources: Vec<GanttResource>,
}

pub fn create_routes(db: Db, event_publisher: Option<Arc<EventPublisher>>) -> Router {
    let state = AppState {
        pool: db,
        event_publisher,
    };
    Router::new()
        .route("/projects", get(list_projects).post(create_project))
        .route(
            "/projects/{id}",
            get(get_project).put(update_project).delete(delete_project),
        )
        .route("/projects/{id}/dashboard", get(get_project_dashboard))
        .route("/projects/{id}/gantt", get(get_project_gantt))
        .route("/projects/kanban-board", get(get_kanban_board))
        .route(
            "/projects/milestones/timeline",
            get(get_milestones_timeline),
        )
        .with_state(state)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:read"])),
    path = "/api/pm/projects",
    tag = "projects",
    params(
        ProjectQuery,
    ),
    responses(
        (status = 200, description = "获取项目列表成功", body = ApiResponse<ProjectListResponse>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
async fn list_projects(
    State(state): State<AppState>,
    headers: HeaderMap,
    axum::extract::Query(query): axum::extract::Query<ProjectQuery>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ProjectListResponse> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(50).clamp(1, 1000);
    let filter_status = match query.status.as_deref() {
        None => None,
        Some(raw) => match ProjectStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str().to_string()),
            None => return ApiResponse::bad_request(
                "status 仅支持 draft/pending_approval/active/paused/completed/cancelled/rejected",
            ),
        },
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match state.pool.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };

    let result = sqlx::query_as::<_, Project>(only_own_schema_query!(
        "pm",
        r#"
        SELECT id,
               CASE WHEN $1 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name,
               code, description, project_type, status, leader, start_date, end_date,
               budget, progress, project_config, benefit_target, risk_level, priority, tags,
               parent_id, workspace_id, cost_center_id, cost_center_name,
               created_by, created_at, updated_at
        FROM pm.projects
        
        ORDER BY created_at DESC
        "#
    ))
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_all(&mut scope)
    .await;

    let projects = match result {
        Ok(p) => p,
        Err(e) => {
            tracing::error!("获取项目列表失败: {}", e);
            return ApiResponse::server_error("获取项目列表失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交数据库事务失败: {}", e);
        return ApiResponse::server_error("提交数据库事务失败");
    }

    let filtered_projects: Vec<Project> = projects
        .into_iter()
        .filter(|p| {
            let type_ok = query
                .project_type
                .as_ref()
                .is_none_or(|t| &p.project_type == t);
            let status_ok = filter_status
                .as_deref()
                .is_none_or(|status| p.status == status);
            type_ok && status_ok
        })
        .collect();

    let total = filtered_projects.len() as i32;

    ApiResponse::success(
        ProjectListResponse {
            projects: filtered_projects.clone(),
            items: filtered_projects,
            total,
            page,
            page_size,
        },
        "获取项目列表成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["pm:write"])),
    path = "/api/pm/projects",
    tag = "projects",
    request_body = CreateProjectRequest,
    responses(
        (status = 200, description = "创建项目成功", body = ApiResponse<Project>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn create_project(
    State(state): State<AppState>,
    Extension(audit): Extension<PmAuditService>,
    Extension(ctx): Extension<TenantContext>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateProjectRequest>,
) -> ApiResponse<Project> {
    let id = Uuid::new_v4();
    let now = Utc::now();
    let tenant_id = effective_tenant_id(&ctx, &claims);
    // 事件里的租户必须真实可归属：nil 说明没有上下文，直接拒绝而不是落不可见行/发 nil 事件。
    if tenant_id.is_nil() {
        return ApiResponse::bad_request("缺少租户上下文，无法创建项目");
    }
    let user_id = headers.get("x-username").and_then(|v| v.to_str().ok());
    let details = Some(
        serde_json::json!({"name": req.name, "code": req.code, "project_type": req.project_type}),
    );

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match state.pool.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };

    let result = sqlx::query_as::<_, Project>(
        only_own_schema_query!("pm", r#"
        INSERT INTO pm.projects (
            id, name, code, description, project_type, status, leader,
            start_date, end_date, budget, progress, project_config, benefit_target,
            risk_level, priority, tags, parent_id, workspace_id, tenant_id, created_by,
            created_at, updated_at, name_en
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16::jsonb, $17, $18, $19, $20, $21, $22, $23)
        ON CONFLICT (tenant_id, code) WHERE deleted_at IS NULL DO NOTHING
        RETURNING id,
                  CASE WHEN $24 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name,
                  code, description, project_type, status, leader, start_date, end_date,
                  budget, progress, project_config, benefit_target, risk_level, priority, tags,
                  parent_id, workspace_id, cost_center_id, cost_center_name,
                  created_by, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(&req.name)
    .bind(&req.code)
    .bind(&req.description)
    .bind(&req.project_type)
    .bind(ProjectStatus::DEFAULT.as_db_str())
    .bind(&req.leader)
    .bind(req.start_date)
    .bind(req.end_date)
    .bind(req.budget)
    .bind(0)
    .bind(&req.project_config)
    .bind(&req.benefit_target)
    .bind(&req.risk_level)
    .bind(req.priority)
    .bind(&req.tags)
    .bind(req.parent_id)
    .bind(req.workspace_id)
    .bind(tenant_id)
    .bind(Some("system"))
    .bind(now)
    .bind(now)
    .bind(&req.name_en)
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(project) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交数据库事务失败: {}", e);
                return ApiResponse::server_error("提交数据库事务失败");
            }
            let entity_id = Some(project.id);
            if let Err(e) = audit
                .log_project_operation(
                    "create_project",
                    entity_id,
                    user_id,
                    details.clone(),
                    "success",
                    None,
                )
                .await
            {
                tracing::warn!("pm audit failed: {e}");
            }
            if let Some(ref publisher) = state.event_publisher {
                let publisher = publisher.clone();
                let project_id = project.id;
                let project_name = project.name.clone();
                let owner_id = project
                    .leader
                    .as_deref()
                    .and_then(|s| Uuid::parse_str(s).ok())
                    .unwrap_or(Uuid::nil());
                tokio::spawn(async move {
                    let payload = PmProjectCreatedPayload {
                        tenant_id,
                        project_id,
                        project_name,
                        owner_id,
                    };
                    let et = EventType::PmProjectCreated;
                    match publisher.publish_event(et, &payload).await {
                        Ok(_) => tracing::info!(
                            "[pm] PmProjectCreated 事件发布成功 - project_id={}",
                            project_id
                        ),
                        Err(e) => {
                            tracing::warn!("[pm] PmProjectCreated 事件发布失败: {}，入重试队列", e);
                            commit_retry::push_retry_typed("pm", et, &payload).await;
                        }
                    }
                });
            }

            ApiResponse::success(project, "创建项目成功")
        }
        Err(sqlx::Error::RowNotFound) => {
            let _ = scope.rollback().await;
            if let Err(e) = audit
                .log_project_operation(
                    "create_project",
                    Some(id),
                    user_id,
                    details.clone(),
                    "failed",
                    Some("项目代码已存在"),
                )
                .await
            {
                tracing::warn!("pm audit failed: {e}");
            }
            ApiResponse::conflict("项目代码已存在")
        }
        Err(e) => {
            let _ = scope.rollback().await;
            if let Err(audit_err) = audit
                .log_project_operation(
                    "create_project",
                    Some(id),
                    user_id,
                    details,
                    "failed",
                    Some(&e.to_string()),
                )
                .await
            {
                tracing::warn!("pm audit failed: {audit_err}");
            }
            tracing::error!("创建项目失败: {}", e);
            ApiResponse::server_error("创建项目失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:read"])),
    path = "/api/pm/projects/{id}",
    tag = "projects",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "获取项目成功", body = ApiResponse<Project>),
        (status = 404, description = "项目不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn get_project(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Project> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match state.pool.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };

    let result = sqlx::query_as::<_, Project>(only_own_schema_query!(
        "pm",
        r#"
        SELECT id,
               CASE WHEN $2 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name,
               code, description, project_type, status, leader, start_date, end_date,
               budget, progress, project_config, benefit_target, risk_level, priority, tags,
               parent_id, workspace_id, cost_center_id, cost_center_name,
               created_by, created_at, updated_at
        FROM pm.projects WHERE deleted_at IS NULL AND id = $1
        
        "#
    ))
    .bind(id)
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(project)) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交数据库事务失败: {}", e);
                return ApiResponse::server_error("提交数据库事务失败");
            }
            ApiResponse::success(project, "获取项目成功")
        }
        Ok(None) => ApiResponse::not_found("项目不存在"),
        Err(e) => {
            tracing::error!("获取项目失败: {}", e);
            ApiResponse::server_error("获取项目失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["pm:update"])),
    path = "/api/pm/projects/{id}",
    tag = "projects",
    request_body = UpdateProjectRequest,
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "更新项目成功", body = ApiResponse<Project>),
        (status = 404, description = "项目不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn update_project(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Extension(audit): Extension<PmAuditService>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateProjectRequest>,
) -> ApiResponse<Project> {
    let now = Utc::now();
    let user_id = headers.get("x-username").and_then(|v| v.to_str().ok());
    let requested_status = match req.status.as_deref() {
        None => None,
        Some(raw) => match ProjectStatus::from_db_str(raw) {
            Some(status) => Some(status),
            None => return ApiResponse::bad_request(
                "status 仅支持 draft/pending_approval/active/paused/completed/cancelled/rejected",
            ),
        },
    };
    let details = Some(serde_json::json!({"status": requested_status.map(|s| s.as_db_str())}));

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match state.pool.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };

    // 更新前状态与租户：用于判断是否真的「流转到 completed」，事件只在真实流转时发布。
    let previous: Option<(String, Uuid)> = match sqlx::query_as(only_own_schema_query!(
        "pm",
        "SELECT status, tenant_id FROM pm.projects WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(previous) => previous,
        Err(e) => {
            let _ = scope.rollback().await;
            tracing::error!("查询项目原状态失败: {}", e);
            return ApiResponse::server_error("查询项目原状态失败");
        }
    };

    if let (Some(target), Some((current_raw, _))) = (requested_status, previous.as_ref()) {
        let Some(current) = ProjectStatus::from_db_str(current_raw) else {
            let _ = scope.rollback().await;
            return ApiResponse::server_error("项目当前状态非法");
        };
        if !current.can_transition_to(target) {
            let _ = scope.rollback().await;
            return ApiResponse::bad_request(&format!(
                "项目状态不允许从 {} 流转到 {}",
                current.as_db_str(),
                target.as_db_str()
            ));
        }
    }

    let result = sqlx::query_as::<_, Project>(only_own_schema_query!(
        "pm",
        r#"
        UPDATE pm.projects
        SET name = COALESCE($1, name),
            code = COALESCE($2, code),
            project_type = COALESCE($3, project_type),
            description = COALESCE($4, description),
            status = COALESCE($5, status),
            leader = COALESCE($6, leader),
            start_date = COALESCE($7, start_date),
            end_date = COALESCE($8, end_date),
            budget = COALESCE($9, budget),
            progress = COALESCE($10, progress),
            project_config = COALESCE($11, project_config),
            benefit_target = COALESCE($12, benefit_target),
            risk_level = COALESCE($13, risk_level),
            priority = COALESCE($14, priority),
            tags = COALESCE($15::jsonb, tags),
            parent_id = COALESCE($16, parent_id),
            workspace_id = COALESCE($17, workspace_id),
            name_en = COALESCE($18, name_en),
            updated_at = $19
        WHERE id = $20 AND deleted_at IS NULL
        RETURNING id,
                  CASE WHEN $21 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name,
                  code, description, project_type, status, leader, start_date, end_date,
                  budget, progress, project_config, benefit_target, risk_level, priority, tags,
                  parent_id, workspace_id, cost_center_id, cost_center_name,
                  created_by, created_at, updated_at
        "#
    ))
    .bind(&req.name)
    .bind(&req.code)
    .bind(&req.project_type)
    .bind(&req.description)
    .bind(requested_status.map(|s| s.as_db_str()))
    .bind(&req.leader)
    .bind(req.start_date)
    .bind(req.end_date)
    .bind(req.budget)
    .bind(req.progress)
    .bind(&req.project_config)
    .bind(&req.benefit_target)
    .bind(&req.risk_level)
    .bind(req.priority)
    .bind(&req.tags)
    .bind(req.parent_id)
    .bind(req.workspace_id)
    .bind(&req.name_en)
    .bind(now)
    .bind(id)
    .bind(Locale::from_headers(&headers).as_sql())
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(project)) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交数据库事务失败: {}", e);
                return ApiResponse::server_error("提交数据库事务失败");
            }
            if let Err(e) = audit
                .log_project_operation(
                    "update_project",
                    Some(project.id),
                    user_id,
                    details.clone(),
                    "success",
                    None,
                )
                .await
            {
                tracing::warn!("pm audit failed: {e}");
            }

            // 只在真实流转到 completed 时发布一次 PmProjectCompleted（重复 PUT 同一状态不重发）。
            let became_completed = project.status == "completed"
                && previous.as_ref().map(|(status, _)| status.as_str()) != Some("completed");
            if became_completed {
                if let Some(ref publisher) = state.event_publisher {
                    let payload = PmProjectCompletedPayload {
                        project_id: project.id,
                        project_name: project.name.clone(),
                        completed_by: user_id.map(str::to_string),
                        completed_at: Some(now),
                        tenant_id: previous.as_ref().map(|(_, tenant_id)| *tenant_id),
                    };
                    let et = EventType::PmProjectCompleted;
                    if let Err(e) = publisher.publish_event(et, &payload).await {
                        tracing::warn!("[pm] PmProjectCompleted 事件发布失败: {}，入重试队列", e);
                        commit_retry::push_retry_typed("pm", et, &payload).await;
                    } else {
                        tracing::info!(
                            "[pm] PmProjectCompleted 事件发布成功 - project_id={}",
                            payload.project_id
                        );
                    }
                }
            }

            // active/cancelled/rejected 为非完成态流转：只在真实变化时发布一次，
            // 供 RD 关联项目补齐 in_progress/cancelled；completed 已有专用事件，不重复发布。
            let previous_status = previous.as_ref().map(|(status, _)| status.as_str());
            let became_active = project.status == "active" && previous_status != Some("active");
            let became_cancelled = matches!(project.status.as_str(), "cancelled" | "rejected")
                && previous_status != Some(project.status.as_str());
            if became_active || became_cancelled {
                if let Some(ref publisher) = state.event_publisher {
                    let payload = PmProjectStatusChangedPayload {
                        project_id: project.id,
                        project_name: project.name.clone(),
                        status: project.status.clone(),
                        changed_by: user_id.map(str::to_string),
                        changed_at: Some(now),
                        tenant_id: previous.as_ref().map(|(_, tenant_id)| *tenant_id),
                    };
                    let et = EventType::PmProjectStatusChanged;
                    if let Err(e) = publisher.publish_event(et, &payload).await {
                        tracing::warn!(
                            "[pm] PmProjectStatusChanged 事件发布失败: {}，入重试队列",
                            e
                        );
                        commit_retry::push_retry_typed("pm", et, &payload).await;
                    } else {
                        tracing::info!(
                            "[pm] PmProjectStatusChanged 事件发布成功 - project_id={}, status={}",
                            payload.project_id,
                            payload.status
                        );
                    }
                }
            }

            ApiResponse::success(project, "更新项目成功")
        }
        Ok(None) => {
            let _ = scope.rollback().await;
            if let Err(e) = audit
                .log_project_operation(
                    "update_project",
                    Some(id),
                    user_id,
                    details.clone(),
                    "failed",
                    Some("项目不存在"),
                )
                .await
            {
                tracing::warn!("pm audit failed: {e}");
            }
            ApiResponse::not_found("项目不存在")
        }
        Err(e) if is_unique_violation(&e) => {
            let _ = scope.rollback().await;
            if let Err(audit_err) = audit
                .log_project_operation(
                    "update_project",
                    Some(id),
                    user_id,
                    details,
                    "failed",
                    Some("项目编码已存在"),
                )
                .await
            {
                tracing::warn!("pm audit failed: {audit_err}");
            }
            ApiResponse::conflict("项目编码已存在或与其他项目冲突")
        }
        Err(e) => {
            let _ = scope.rollback().await;
            if let Err(audit_err) = audit
                .log_project_operation(
                    "update_project",
                    Some(id),
                    user_id,
                    details,
                    "failed",
                    Some(&e.to_string()),
                )
                .await
            {
                tracing::warn!("pm audit failed: {audit_err}");
            }
            tracing::error!("更新项目失败: {}", e);
            ApiResponse::server_error("更新项目失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["pm:delete"])),
    path = "/api/pm/projects/{id}",
    tag = "projects",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "删除项目成功", body = ApiResponse<bool>),
        (status = 404, description = "项目不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn delete_project(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Extension(audit): Extension<PmAuditService>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<bool> {
    let user_id = headers.get("x-username").and_then(|v| v.to_str().ok());
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match state.pool.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };
    let result = sqlx::query(only_own_schema_query!(
        "pm",
        "UPDATE pm.projects SET deleted_at = NOW() WHERE id = $1"
    ))
    .bind(id)
    .execute(&mut scope)
    .await;

    match result {
        Ok(result) if result.rows_affected() > 0 => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交数据库事务失败: {}", e);
                return ApiResponse::server_error("提交数据库事务失败");
            }
            if let Err(e) = audit
                .log_project_operation("delete_project", Some(id), user_id, None, "success", None)
                .await
            {
                tracing::warn!("pm audit failed: {e}");
            }
            ApiResponse::success(true, "删除项目成功")
        }
        Ok(_) => {
            let _ = scope.rollback().await;
            if let Err(e) = audit
                .log_project_operation(
                    "delete_project",
                    Some(id),
                    user_id,
                    None,
                    "failed",
                    Some("项目不存在"),
                )
                .await
            {
                tracing::warn!("pm audit failed: {e}");
            }
            ApiResponse::not_found("项目不存在")
        }
        Err(e) => {
            let _ = scope.rollback().await;
            if let Err(audit_err) = audit
                .log_project_operation(
                    "delete_project",
                    Some(id),
                    user_id,
                    None,
                    "failed",
                    Some(&e.to_string()),
                )
                .await
            {
                tracing::warn!("pm audit failed: {audit_err}");
            }
            tracing::error!("删除项目失败: {}", e);
            ApiResponse::server_error("删除项目失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:read"])),
    path = "/api/pm/projects/{id}/dashboard",
    tag = "projects",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "获取项目仪表盘成功", body = ApiResponse<ProjectDashboardResponse>),
        (status = 404, description = "项目不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
async fn get_project_dashboard(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ProjectDashboardResponse> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match state.pool.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };

    let project_result = sqlx::query_as::<_, Project>(only_own_schema_query!(
        "pm",
        "SELECT * FROM pm.projects WHERE deleted_at IS NULL AND id = $1"
    ))
    .bind(id)
    .fetch_optional(&mut scope)
    .await;

    let project = match project_result {
        Ok(Some(p)) => p,
        Ok(None) => return ApiResponse::not_found("项目不存在"),
        Err(e) => {
            tracing::error!("获取项目失败: {}", e);
            return ApiResponse::server_error("获取项目失败");
        }
    };

    let phases_result =
        sqlx::query_as::<_, crate::models::project_phase::ProjectPhase>(only_own_schema_query!(
            "pm",
            "SELECT * FROM pm.project_phases WHERE project_id = $1"
        ))
        .bind(id)
        .fetch_all(&mut scope)
        .await;

    let phases = phases_result.unwrap_or_default();
    let completed_phases = phases.iter().filter(|p| p.status == "completed").count();
    let total_phases = phases.len();
    let avg_progress = if total_phases > 0 {
        phases.iter().map(|p| p.progress).sum::<i32>() / total_phases as i32
    } else {
        project.progress
    };

    let progress_data = serde_json::json!({
        "planned": project.progress,
        "actual": avg_progress,
        "completed_phases": completed_phases,
        "total_phases": total_phases,
        "trend": if avg_progress >= project.progress { "ahead" } else { "behind" }
    });

    let budget_data = serde_json::json!({
        "total": project.budget,
        "spent": 0.0,
        "remaining": project.budget,
        "utilization_rate": 0.0
    });

    let members_result =
        sqlx::query_as::<_, crate::models::project_member::ProjectMember>(only_own_schema_query!(
            "pm",
            "SELECT * FROM pm.project_members WHERE project_id = $1"
        ))
        .bind(id)
        .fetch_all(&mut scope)
        .await;

    let members: Vec<serde_json::Value> = members_result
        .unwrap_or_default()
        .into_iter()
        .map(|m| {
            serde_json::json!({
                "user_id": m.user_id,
                "role": m.role
            })
        })
        .collect();

    if let Err(e) = scope.commit().await {
        tracing::error!("提交数据库事务失败: {}", e);
        return ApiResponse::server_error("提交数据库事务失败");
    }

    let mut risks = Vec::new();
    if let Some(risk_level) = &project.risk_level {
        if risk_level == "high" || risk_level == "critical" {
            risks.push(serde_json::json!({
                "level": risk_level,
                "description": "风险等级较高，建议关注"
            }));
        }
    }
    if avg_progress < project.progress - 10 {
        risks.push(serde_json::json!({
            "level": "medium",
            "description": format!("进度落后计划 {}%", project.progress - avg_progress)
        }));
    }

    let benefits = serde_json::json!({
        "cpi": 1.0,
        "spi": avg_progress as f64 / project.progress.max(1) as f64,
        "roi": 0.0,
        "eac": project.budget,
        "milestones_achieved": 0,
        "total_milestones": 0
    });

    let response = ProjectDashboardResponse {
        project,
        progress: progress_data,
        budget: budget_data,
        members,
        equipment: Vec::new(),
        benefits,
        risks,
    };

    ApiResponse::success(response, "获取项目仪表盘成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:read"])),
    path = "/api/pm/projects/{id}/gantt",
    tag = "projects",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "获取甘特图数据成功", body = ApiResponse<ProjectGanttResponse>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn get_project_gantt(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ProjectGanttResponse> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match state.pool.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };

    let phases_result =
        sqlx::query_as::<_, crate::models::project_phase::ProjectPhase>(only_own_schema_query!(
            "pm",
            "SELECT * FROM pm.project_phases WHERE project_id = $1 ORDER BY sequence_number ASC"
        ))
        .bind(id)
        .fetch_all(&mut scope)
        .await;

    let phases: Vec<GanttPhase> = match phases_result {
        Ok(phase_rows) => phase_rows
            .into_iter()
            .map(|row| GanttPhase {
                id: row.id,
                name: row.name,
                project_id: row.project_id,
                start_date: row.start_date,
                end_date: row.end_date,
                progress: row.progress,
                status: row.status,
                predecessor_ids: row.predecessor_ids.unwrap_or_default(),
            })
            .collect(),
        Err(e) => {
            tracing::error!("获取阶段数据失败: {}", e);
            Vec::new()
        }
    };

    let milestones_result =
        sqlx::query_as::<_, crate::models::project_milestone::ProjectMilestone>(
            only_own_schema_query!(
                "pm",
                "SELECT * FROM pm.project_milestones WHERE project_id = $1 ORDER BY date ASC"
            ),
        )
        .bind(id)
        .fetch_all(&mut scope)
        .await;

    let milestones: Vec<GanttMilestone> = match milestones_result {
        Ok(milestone_rows) => milestone_rows
            .into_iter()
            .map(|row| GanttMilestone {
                id: row.id,
                name: row.name,
                project_id: row.project_id,
                date: row.date,
                status: row.status,
            })
            .collect(),
        Err(e) => {
            tracing::error!("获取里程碑数据失败: {}", e);
            Vec::new()
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交数据库事务失败: {}", e);
        return ApiResponse::server_error("提交数据库事务失败");
    }

    let response = ProjectGanttResponse {
        phases,
        milestones,
        resources: Vec::new(),
    };

    ApiResponse::success(response, "获取甘特图数据成功")
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- is_valid_project_transition ----

    #[test]
    fn test_same_state_transition_is_valid() {
        assert!(is_valid_project_transition("draft", "draft"));
        assert!(is_valid_project_transition("active", "active"));
        assert!(is_valid_project_transition("completed", "completed"));
    }

    #[test]
    fn test_draft_transitions() {
        assert!(is_valid_project_transition("draft", "pending"));
        assert!(is_valid_project_transition("draft", "cancelled"));
        assert!(!is_valid_project_transition("draft", "active"));
        assert!(!is_valid_project_transition("draft", "completed"));
    }

    #[test]
    fn test_pending_transitions() {
        assert!(is_valid_project_transition("pending", "active"));
        assert!(is_valid_project_transition("pending", "cancelled"));
        assert!(is_valid_project_transition("pending", "draft"));
        assert!(!is_valid_project_transition("pending", "completed"));
    }

    #[test]
    fn test_active_transitions() {
        assert!(is_valid_project_transition("active", "completed"));
        assert!(is_valid_project_transition("active", "cancelled"));
        assert!(is_valid_project_transition("active", "pending"));
        assert!(!is_valid_project_transition("active", "draft"));
    }

    #[test]
    fn test_completed_transitions() {
        assert!(is_valid_project_transition("completed", "closed"));
        assert!(is_valid_project_transition("completed", "active"));
        assert!(!is_valid_project_transition("completed", "cancelled"));
    }

    #[test]
    fn test_cancelled_and_closed_transitions() {
        assert!(is_valid_project_transition("cancelled", "draft"));
        assert!(!is_valid_project_transition("cancelled", "active"));
        assert!(!is_valid_project_transition("closed", "draft"));
        assert!(!is_valid_project_transition("closed", "active"));
    }

    #[test]
    fn test_unknown_status_transitions() {
        assert!(!is_valid_project_transition("unknown", "draft"));
        assert!(!is_valid_project_transition("draft", "unknown"));
        assert!(!is_valid_project_transition("foo", "bar"));
    }

    // ---- project_completion_pct ----

    #[test]
    fn test_completion_zero_total() {
        assert_eq!(project_completion_pct(0, 0), 0.0);
        assert_eq!(project_completion_pct(5, 0), 0.0);
    }

    #[test]
    fn test_completion_no_phases_done() {
        assert_eq!(project_completion_pct(0, 10), 0.0);
    }

    #[test]
    fn test_completion_all_phases_done() {
        assert_eq!(project_completion_pct(10, 10), 100.0);
    }

    #[test]
    fn test_completion_partial() {
        assert_eq!(project_completion_pct(3, 4), 75.0);
        let result = project_completion_pct(1, 3);
        assert!((result - (100.0 / 3.0)).abs() < 1e-9);
    }

    #[test]
    fn test_completion_clamps_overflow() {
        assert_eq!(project_completion_pct(15, 10), 100.0);
    }

    // ---- Response struct serialization tests ----

    fn uid() -> Uuid {
        Uuid::parse_str("123e4567-e89b-12d3-a456-426614174000").unwrap()
    }

    fn now() -> chrono::DateTime<Utc> {
        Utc::now()
    }

    fn sample_project() -> Project {
        Project {
            id: uid(),
            name: "测试项目".to_string(),
            code: "TEST-001".to_string(),
            description: Some("d".to_string()),
            project_type: "internal".to_string(),
            status: "active".to_string(),
            leader: Some("leader".to_string()),
            start_date: Some(now()),
            end_date: Some(now()),
            budget: Some(rust_decimal::Decimal::from(100_000)),
            progress: 50,
            project_config: Some(serde_json::json!({"key": "value"})),
            benefit_target: Some(serde_json::json!({"target": 200000})),
            risk_level: Some("medium".to_string()),
            priority: Some(1),
            tags: Some(serde_json::json!(["urgent"])),
            parent_id: None,
            workspace_id: None,
            cost_center_id: None,
            cost_center_name: None,
            created_by: Some("admin".to_string()),
            created_at: now(),
            updated_at: now(),
        }
    }

    #[test]
    fn test_project_query_deserialize() {
        let json = r#"{"project_type":"internal","status":"active","page":1,"page_size":20}"#;
        let q: ProjectQuery = serde_json::from_str(json).unwrap();
        assert_eq!(q.project_type, Some("internal".to_string()));
        assert_eq!(q.status, Some("active".to_string()));
        assert_eq!(q.page, Some(1));
        assert_eq!(q.page_size, Some(20));
    }

    #[test]
    fn test_project_query_deserialize_all_none() {
        let json = r#"{}"#;
        let q: ProjectQuery = serde_json::from_str(json).unwrap();
        assert!(q.project_type.is_none());
        assert!(q.status.is_none());
        assert!(q.page.is_none());
        assert!(q.page_size.is_none());
    }

    #[test]
    fn test_project_list_response_serialization() {
        let p = sample_project();
        let resp = ProjectListResponse {
            projects: vec![p.clone()],
            items: vec![p.clone()],
            total: 1,
            page: 1,
            page_size: 20,
        };
        let s = serde_json::to_string(&resp).unwrap();
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["total"], 1);
        assert_eq!(v["page"], 1);
        assert_eq!(v["page_size"], 20);
        assert_eq!(v["projects"][0]["name"], "测试项目");
    }

    #[test]
    fn test_project_list_response_empty() {
        let resp = ProjectListResponse {
            projects: vec![],
            items: vec![],
            total: 0,
            page: 1,
            page_size: 20,
        };
        let s = serde_json::to_string(&resp).unwrap();
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["total"], 0);
        assert!(v["projects"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_gantt_phase_serialization() {
        let g = GanttPhase {
            id: uid(),
            name: "设计阶段".to_string(),
            project_id: uid(),
            start_date: Some(now()),
            end_date: Some(now()),
            progress: 75,
            status: "in_progress".to_string(),
            predecessor_ids: vec![uid(), uid()],
        };
        let s = serde_json::to_string(&g).unwrap();
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["name"], "设计阶段");
        assert_eq!(v["progress"], 75);
        assert_eq!(v["predecessor_ids"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn test_gantt_phase_no_dates() {
        let g = GanttPhase {
            id: uid(),
            name: "n".to_string(),
            project_id: uid(),
            start_date: None,
            end_date: None,
            progress: 0,
            status: "pending".to_string(),
            predecessor_ids: vec![],
        };
        let s = serde_json::to_string(&g).unwrap();
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert!(v["start_date"].is_null());
        assert!(v["end_date"].is_null());
        assert_eq!(v["predecessor_ids"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn test_gantt_milestone_serialization() {
        let m = GanttMilestone {
            id: uid(),
            name: "里程碑1".to_string(),
            project_id: uid(),
            date: now(),
            status: "completed".to_string(),
        };
        let s = serde_json::to_string(&m).unwrap();
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["name"], "里程碑1");
        assert_eq!(v["status"], "completed");
    }

    #[test]
    fn test_gantt_resource_serialization() {
        let r = GanttResource {
            id: uid(),
            resource_type: "human".to_string(),
            name: "张三".to_string(),
            assignments: vec![serde_json::json!({"phase": "p1"})],
        };
        let s = serde_json::to_string(&r).unwrap();
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["resource_type"], "human");
        assert_eq!(v["name"], "张三");
        assert_eq!(v["assignments"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn test_gantt_resource_empty_assignments() {
        let r = GanttResource {
            id: uid(),
            resource_type: "equipment".to_string(),
            name: "n".to_string(),
            assignments: vec![],
        };
        let s = serde_json::to_string(&r).unwrap();
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert!(v["assignments"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_project_gantt_response_serialization() {
        let resp = ProjectGanttResponse {
            phases: vec![GanttPhase {
                id: uid(),
                name: "p1".to_string(),
                project_id: uid(),
                start_date: None,
                end_date: None,
                progress: 50,
                status: "active".to_string(),
                predecessor_ids: vec![],
            }],
            milestones: vec![GanttMilestone {
                id: uid(),
                name: "m1".to_string(),
                project_id: uid(),
                date: now(),
                status: "pending".to_string(),
            }],
            resources: vec![],
        };
        let s = serde_json::to_string(&resp).unwrap();
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["phases"].as_array().unwrap().len(), 1);
        assert_eq!(v["milestones"].as_array().unwrap().len(), 1);
        assert!(v["resources"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_project_dashboard_response_serialization() {
        let p = sample_project();
        let resp = ProjectDashboardResponse {
            project: p,
            progress: serde_json::json!({"planned": 50, "actual": 60}),
            budget: serde_json::json!({"total": 100000, "spent": 50000}),
            members: vec![serde_json::json!({"user_id": "u1", "role": "manager"})],
            equipment: vec![],
            benefits: serde_json::json!({"cpi": 1.2, "roi": 0.15}),
            risks: vec![serde_json::json!({"level": "high"})],
        };
        let s = serde_json::to_string(&resp).unwrap();
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["project"]["name"], "测试项目");
        assert_eq!(v["progress"]["planned"], 50);
        assert_eq!(v["budget"]["total"], 100000);
        assert_eq!(v["members"].as_array().unwrap().len(), 1);
        assert!(v["equipment"].as_array().unwrap().is_empty());
        assert_eq!(v["benefits"]["cpi"], 1.2);
        assert_eq!(v["risks"].as_array().unwrap().len(), 1);
    }

    // ---- 项目编号唯一键租户化：迁移 ↔ 代码冲突目标一致性（无库契约测试）----
    // 背景：ON CONFLICT 的推断目标必须能被一个列与谓词完全匹配的部分唯一索引支撑，
    // 否则 Postgres 在规划期报 42P10；迁移与应用代码须同批发布。此测试防止二者漂移，
    // 不依赖数据库（本机无完整迁移链时也可在 cargo test 中运行）。
    #[test]
    fn project_code_unique_index_and_conflict_target_are_tenant_scoped() {
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mig_dir = manifest_dir.join("../../database/migrations");

        let mig_files: Vec<std::path::PathBuf> = std::fs::read_dir(&mig_dir)
            .expect("读取 database/migrations 目录")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| {
                        name.ends_with(".sql") && name.contains("pm_projects_code_tenant_unique")
                    })
            })
            .collect();
        assert_eq!(
            mig_files.len(),
            1,
            "应恰好存在一个 pm_projects_code_tenant_unique 迁移文件"
        );
        let migration = std::fs::read_to_string(&mig_files[0]).expect("读取项目编号租户化迁移 SQL");
        let migration = migration.replace("\r\n", "\n");

        // 新索引：租户内、仅活跃行唯一。
        assert!(
            migration.contains("CREATE UNIQUE INDEX IF NOT EXISTS ux_projects_tenant_code_active"),
            "迁移应创建 ux_projects_tenant_code_active"
        );
        assert!(
            migration.contains("ON pm.projects (tenant_id, code)"),
            "新唯一索引键应为 (tenant_id, code)"
        );
        assert!(
            migration.contains("WHERE deleted_at IS NULL"),
            "新唯一索引应为仅活跃行的部分索引"
        );
        // 旧的全局 code 唯一对象必须被幂等清理（覆盖约束 / 全量索引 / 硬化部分索引三种形态）。
        for legacy_object in [
            "DROP INDEX IF EXISTS pm.ux_projects_4b74f7_active",
            "DROP INDEX IF EXISTS pm.idx_projects_code_unique",
            "DROP CONSTRAINT IF EXISTS projects_code_key",
        ] {
            assert!(
                migration.contains(legacy_object),
                "迁移应清理旧全局唯一对象: {legacy_object}"
            );
        }

        // 代码侧冲突目标必须与新索引的列和谓词完全匹配。
        // 注意：本测试也在 project.rs 内，include_str! 会读到测试源码自身，
        // 因此期望串与旧串都拆成两段拼接，避免测试字面量让断言恒真或自相矛盾。
        let source = include_str!("project.rs").replace("\r\n", "\n");
        let expected_target =
            "ON CONFLICT (tenant_id, code) WHERE deleted_at IS ".to_string() + "NULL DO NOTHING";
        assert!(
            source.contains(&expected_target),
            "create_project 的 ON CONFLICT 目标应租户化并匹配部分唯一索引"
        );
        let legacy_target =
            "ON CONFLICT (code) WHERE deleted_at IS ".to_string() + "NULL DO NOTHING";
        assert!(
            !source.contains(&legacy_target),
            "project.rs 不应再保留全局 code 冲突目标: {legacy_target}"
        );
    }
}

#[derive(Debug, Serialize, ToSchema)]
pub struct KanbanCard {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub priority: Option<String>,
    pub status: String,
    pub assignee: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct KanbanColumn {
    pub id: String,
    pub title: String,
    pub status: String,
    pub cards: Vec<KanbanCard>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct KanbanBoardResponse {
    pub columns: Vec<KanbanColumn>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:read"])),
    path = "/api/pm/projects/kanban-board",
    tag = "projects",
    responses(
        (status = 200, description = "获取看板成功", body = ApiResponse<KanbanBoardResponse>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
async fn get_kanban_board(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<KanbanBoardResponse> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match state.pool.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "pm",
        "SELECT id::TEXT, title, description, priority, status, assignee, COALESCE(progress, 0) AS progress FROM pm.pm_tasks WHERE deleted_at IS NULL ORDER BY created_at DESC"
    ))
    .fetch_all(&mut scope)
    .await;

    let rows = match result {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("获取看板任务失败: {}", e);
            return ApiResponse::server_error("获取看板任务失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交数据库事务失败: {}", e);
        return ApiResponse::server_error("提交数据库事务失败");
    }

    let mut backlog: Vec<KanbanCard> = Vec::new();
    let mut in_progress: Vec<KanbanCard> = Vec::new();
    let mut review: Vec<KanbanCard> = Vec::new();
    let mut completed: Vec<KanbanCard> = Vec::new();

    for row in rows {
        let status: String = row.get("status");
        let card = KanbanCard {
            id: row.get("id"),
            title: row.get("title"),
            description: row.get("description"),
            priority: row.get("priority"),
            status: status.clone(),
            assignee: row.try_get("assignee").unwrap_or(None),
        };
        match status.as_str() {
            "in-progress" => in_progress.push(card),
            "review" => review.push(card),
            "completed" => completed.push(card),
            _ => backlog.push(card),
        }
    }

    ApiResponse::success(
        KanbanBoardResponse {
            columns: vec![
                KanbanColumn {
                    id: "backlog".into(),
                    title: "待办".into(),
                    status: "backlog".into(),
                    cards: backlog,
                },
                KanbanColumn {
                    id: "in-progress".into(),
                    title: "进行中".into(),
                    status: "in-progress".into(),
                    cards: in_progress,
                },
                KanbanColumn {
                    id: "review".into(),
                    title: "评审".into(),
                    status: "review".into(),
                    cards: review,
                },
                KanbanColumn {
                    id: "completed".into(),
                    title: "已完成".into(),
                    status: "completed".into(),
                    cards: completed,
                },
            ],
        },
        "获取看板成功",
    )
}

/// 项目里程碑时间线：聚合 pm.project_milestones + pm.projects 名称
#[utoipa::path(
    get,
    security(("BearerAuth" = ["pm:read"])),
    path = "/projects/milestones/timeline",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "project"
)]
async fn get_milestones_timeline(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Vec<serde_json::Value>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失：请求事务未注入");
    };
    let mut scope = match state.pool.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化数据库作用域失败: {}", e);
            return ApiResponse::server_error("初始化数据库作用域失败");
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "pm",
        r#"
            SELECT m.id::TEXT AS milestone_id, m.project_id::TEXT AS project_id,
                   p.name AS project_name, p.code AS project_code,
                   m.name AS milestone_name, m.description,
                   m.due_date, m.completed_date, m.status, m.phase_id::TEXT AS phase_id
            FROM pm.project_milestones m
            LEFT JOIN pm.projects p ON p.id = m.project_id
            WHERE m.deleted_at IS NULL
            ORDER BY m.due_date NULLS LAST, m.created_at
            "#
    ))
    .fetch_all(&mut scope)
    .await;

    let rows = match result {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("获取里程碑时间线失败: {}", e);
            return ApiResponse::server_error("获取里程碑时间线失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交数据库事务失败: {}", e);
        return ApiResponse::server_error("提交数据库事务失败");
    }

    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|row| {
            serde_json::json!({
                "id": row.get::<String, _>("milestone_id"),
                "project_id": row.get::<String, _>("project_id"),
                "project_name": row.try_get::<Option<String>, _>("project_name").unwrap_or(None),
                "project_code": row.try_get::<Option<String>, _>("project_code").unwrap_or(None),
                "name": row.get::<String, _>("milestone_name"),
                "description": row.try_get::<Option<String>, _>("description").unwrap_or(None),
                "due_date": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("due_date").unwrap_or(None),
                "completed_date": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("completed_date").unwrap_or(None),
                "status": row.get::<String, _>("status"),
                "phase_id": row.try_get::<Option<String>, _>("phase_id").unwrap_or(None),
            })
        })
        .collect();

    ApiResponse::success(items, "里程碑时间线获取成功")
}
