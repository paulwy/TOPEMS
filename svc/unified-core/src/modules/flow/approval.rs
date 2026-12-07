use crate::AppState;
use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use topems_shared_core::TopemsError;
use utoipa::ToSchema;
use uuid::Uuid;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::locale::Locale;
use topems_shared_core::response::ApiResponse;

use super::models::{TaskActionRequest, Workflow, WorkflowInstance, WorkflowTask};
use super::workflow_instance_status::WorkflowInstanceStatus;
use super::workflow_task_status::WorkflowTaskStatus;

#[derive(Debug, FromRow)]
pub struct ApprovalTaskRow {
    pub task_id: Uuid,
    pub task_instance_id: Uuid,
    pub task_node_id: String,
    pub task_assignee_id: Uuid,
    pub task_status: String,
    pub task_comment: Option<String>,
    pub task_created_at: DateTime<Utc>,
    pub task_completed_at: Option<DateTime<Utc>>,
    #[sqlx(default)]
    pub instance_id: Option<Uuid>,
    #[sqlx(default)]
    pub instance_workflow_id: Option<Uuid>,
    #[sqlx(default)]
    pub instance_title: Option<String>,
    #[sqlx(default)]
    pub instance_initiator_id: Option<Uuid>,
    #[sqlx(default)]
    pub instance_status: Option<String>,
    #[sqlx(default)]
    pub instance_started_at: Option<DateTime<Utc>>,
    #[sqlx(default)]
    pub instance_completed_at: Option<DateTime<Utc>>,
    #[sqlx(default)]
    pub workflow_id: Option<Uuid>,
    #[sqlx(default)]
    pub workflow_name: Option<String>,
    #[sqlx(default)]
    pub workflow_description: Option<String>,
    #[sqlx(default)]
    pub workflow_definition: Option<serde_json::Value>,
    #[sqlx(default)]
    pub workflow_status: Option<String>,
    #[sqlx(default)]
    pub workflow_version: Option<i32>,
    #[sqlx(default)]
    pub workflow_created_by: Option<Uuid>,
    #[sqlx(default)]
    pub workflow_created_at: Option<DateTime<Utc>>,
    #[sqlx(default)]
    pub workflow_updated_at: Option<DateTime<Utc>>,
    #[sqlx(default)]
    pub workflow_published_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ApprovalTaskQuery)]
pub struct ApprovalTaskQuery {
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub assignee_id: Option<String>,
    pub initiator_id: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ApprovalTask)]
pub struct ApprovalTask {
    pub id: String,
    pub workflow_instance_id: Option<String>,
    pub workflow_id: Option<String>,
    pub workflow_name: Option<String>,
    pub node_id: Option<String>,
    pub node_name: Option<String>,
    pub task_name: String,
    pub assignee_id: Option<String>,
    pub assignee_name: Option<String>,
    pub initiator_id: Option<String>,
    pub initiator_name: Option<String>,
    pub status: String,
    pub approval_type: Option<String>,
    pub comment: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: Option<DateTime<Utc>>,
    pub priority: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ApprovalTaskListResponse)]
pub struct ApprovalTaskListResponse {
    pub items: Vec<ApprovalTask>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:approval:read"])),
    path = "/api/core/flow/approval-tasks",
    tag = "Flow-Approval",
    params(
        ("status" = Option<String>, Query, description = "任务状态筛选"),
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认10"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
        ("initiator_id" = Option<String>, Query, description = "发起人ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<ApprovalTaskListResponse>),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_approval_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<ApprovalTaskQuery>,
    headers: HeaderMap,
) -> ApiResponse<ApprovalTaskListResponse> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化审批任务列表事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询审批任务列表失败".to_string()));
        }
    };
    let locale = Locale::from_headers(&headers).as_sql();
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(10).min(100);
    let offset = (page - 1) * page_size;

    let status = match query.status.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => match WorkflowTaskStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的工作流任务状态".to_string(),
                ))
            }
        },
    };
    let assignee_id = query.assignee_id.clone().filter(|s| !s.is_empty());

    let total: i64 = match sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON t.instance_id = i.id
           JOIN public.core_workflows w ON i.workflow_id = w.id
           WHERE ($1::text IS NULL OR t.status = $1)
             AND ($2::text IS NULL OR t.assignee_id = $2::UUID)"#,
    )
    .bind(status)
    .bind(assignee_id.clone())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询审批任务总数失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询审批任务总数失败".to_string()));
        }
    };

    let tasks: Vec<ApprovalTaskRow> = match sqlx::query_as(
        r#"SELECT t.id as task_id, t.instance_id as task_instance_id, t.node_id as task_node_id, t.assignee_id as task_assignee_id, t.status as task_status, t.comment as task_comment, t.created_at as task_created_at, t.completed_at as task_completed_at,
                  i.id as instance_id, i.workflow_id as instance_workflow_id, i.title as instance_title, i.initiator_id as instance_initiator_id, i.status as instance_status, i.started_at as instance_started_at, i.completed_at as instance_completed_at,
                  w.id as workflow_id, CASE WHEN $5='en' THEN COALESCE(w.name_en, w.name) ELSE w.name END AS workflow_name, w.description as workflow_description, w.definition as workflow_definition, w.status as workflow_status, w.version as workflow_version, w.created_by as workflow_created_by, w.created_at as workflow_created_at, w.updated_at as workflow_updated_at, w.published_at as workflow_published_at
           FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON t.instance_id = i.id
           JOIN public.core_workflows w ON i.workflow_id = w.id
           WHERE ($1::text IS NULL OR t.status = $1)
             AND ($2::text IS NULL OR t.assignee_id = $2::UUID)
           ORDER BY t.created_at DESC
           LIMIT $3 OFFSET $4"#,
    )
    .bind(status)
    .bind(assignee_id.clone())
    .bind(page_size)
    .bind(offset)
    .bind(locale)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询审批任务列表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询审批任务列表失败".to_string()));
        }
    };

    let items: Vec<ApprovalTask> = tasks
        .into_iter()
        .map(|row| ApprovalTask {
            id: row.task_id.to_string(),
            workflow_instance_id: row.instance_id.map(|id| id.to_string()),
            workflow_id: row.workflow_id.map(|id| id.to_string()),
            workflow_name: row.workflow_name,
            node_id: Some(row.task_node_id.clone()),
            node_name: Some(row.task_node_id),
            task_name: row.instance_title.unwrap_or_default(),
            assignee_id: Some(row.task_assignee_id.to_string()),
            assignee_name: None,
            initiator_id: row.instance_initiator_id.map(|id| id.to_string()),
            initiator_name: None,
            status: row.task_status,
            approval_type: None,
            comment: row.task_comment,
            created_at: row.task_created_at,
            updated_at: row.task_completed_at,
            priority: None,
        })
        .collect();

    ApiResponse::success(
        ApprovalTaskListResponse {
            items,
            total,
            page,
            page_size,
        },
        "查询成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:approval:read"])),
    path = "/api/core/flow/approval-tasks/{id}",
    tag = "Flow-Approval",
    params(
        ("id" = String, Path, description = "审批任务ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<ApprovalTask>),
        (status = 400, description = "无效的任务ID"),
        (status = 404, description = "审批任务不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_approval_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResponse<ApprovalTask> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化审批任务详情事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询审批任务失败".to_string()));
        }
    };
    let locale = Locale::from_headers(&headers).as_sql();
    let task_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的任务ID".to_string()))
        }
    };

    let result: Option<ApprovalTaskRow> = match sqlx::query_as(
        r#"SELECT t.id as task_id, t.instance_id as task_instance_id, t.node_id as task_node_id, t.assignee_id as task_assignee_id, t.status as task_status, t.comment as task_comment, t.created_at as task_created_at, t.completed_at as task_completed_at,
                  i.id as instance_id, i.workflow_id as instance_workflow_id, i.title as instance_title, i.initiator_id as instance_initiator_id, i.status as instance_status, i.started_at as instance_started_at, i.completed_at as instance_completed_at,
                  w.id as workflow_id, CASE WHEN $2='en' THEN COALESCE(w.name_en, w.name) ELSE w.name END AS workflow_name, w.description as workflow_description, w.definition as workflow_definition, w.status as workflow_status, w.version as workflow_version, w.created_by as workflow_created_by, w.created_at as workflow_created_at, w.updated_at as workflow_updated_at, w.published_at as workflow_published_at
           FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON t.instance_id = i.id
           JOIN public.core_workflows w ON i.workflow_id = w.id
           WHERE t.id = $1"#,
    )
    .bind(task_id)
    .bind(locale)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询审批任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询审批任务失败".to_string()));
        }
    };

    match result {
        Some(row) => ApiResponse::success(
            ApprovalTask {
                id: row.task_id.to_string(),
                workflow_instance_id: row.instance_id.map(|id| id.to_string()),
                workflow_id: row.workflow_id.map(|id| id.to_string()),
                workflow_name: row.workflow_name,
                node_id: Some(row.task_node_id.clone()),
                node_name: Some(row.task_node_id),
                task_name: row.instance_title.unwrap_or_default(),
                assignee_id: Some(row.task_assignee_id.to_string()),
                assignee_name: None,
                initiator_id: row.instance_initiator_id.map(|id| id.to_string()),
                initiator_name: None,
                status: row.task_status,
                approval_type: None,
                comment: row.task_comment,
                created_at: row.task_created_at,
                updated_at: row.task_completed_at,
                priority: None,
            },
            "查询成功",
        ),
        None => ApiResponse::from(TopemsError::ResourceNotFound("审批任务不存在".to_string())),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:approval:read"])),
    path = "/api/core/flow/approvals/pending",
    tag = "Flow-Approval",
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<Vec<ApprovalTask>>),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_pending_approvals(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
) -> ApiResponse<Vec<ApprovalTask>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化待审批任务事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询待审批任务失败".to_string()));
        }
    };
    let locale = Locale::from_headers(&headers).as_sql();
    let tasks: Vec<ApprovalTaskRow> = match sqlx::query_as(
        r#"SELECT t.id as task_id, t.instance_id as task_instance_id, t.node_id as task_node_id, t.assignee_id as task_assignee_id, t.status as task_status, t.comment as task_comment, t.created_at as task_created_at, t.completed_at as task_completed_at,
                  i.id as instance_id, i.workflow_id as instance_workflow_id, i.title as instance_title, i.initiator_id as instance_initiator_id, i.status as instance_status, i.started_at as instance_started_at, i.completed_at as instance_completed_at,
                  w.id as workflow_id, CASE WHEN $1='en' THEN COALESCE(w.name_en, w.name) ELSE w.name END AS workflow_name, w.description as workflow_description, w.definition as workflow_definition, w.status as workflow_status, w.version as workflow_version, w.created_by as workflow_created_by, w.created_at as workflow_created_at, w.updated_at as workflow_updated_at, w.published_at as workflow_published_at
           FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON t.instance_id = i.id
           JOIN public.core_workflows w ON i.workflow_id = w.id
           WHERE t.status = 'pending'
           ORDER BY t.created_at DESC
           LIMIT 20"#,
    )
    .bind(locale)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询待审批任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询待审批任务失败".to_string()));
        }
    };

    let items: Vec<ApprovalTask> = tasks
        .into_iter()
        .map(|row| ApprovalTask {
            id: row.task_id.to_string(),
            workflow_instance_id: row.instance_id.map(|id| id.to_string()),
            workflow_id: row.workflow_id.map(|id| id.to_string()),
            workflow_name: row.workflow_name,
            node_id: Some(row.task_node_id.clone()),
            node_name: Some(row.task_node_id),
            task_name: row.instance_title.unwrap_or_default(),
            assignee_id: Some(row.task_assignee_id.to_string()),
            assignee_name: None,
            initiator_id: row.instance_initiator_id.map(|id| id.to_string()),
            initiator_name: None,
            status: row.task_status,
            approval_type: None,
            comment: row.task_comment,
            created_at: row.task_created_at,
            updated_at: row.task_completed_at,
            priority: None,
        })
        .collect();

    ApiResponse::success(items, "查询成功")
}

/// POST /approval-tasks/{id}/approve（B 套别名，复用 [`approve_task`]；A 套 `/approvals/{id}/approve`）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/approval-tasks/{id}/approve",
    tag = "Flow-Approval",
    params(
        ("id" = String, Path, description = "审批任务ID"),
    ),
    request_body = TaskActionRequest,
    responses(
        (status = 200, description = "审批成功", body = ApiResponse<ApprovalTask>),
        (status = 400, description = "无效的任务ID"),
        (status = 404, description = "审批任务不存在或状态不正确"),
        (status = 500, description = "审批失败"),
    ),
)]
pub async fn approve_approval_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(payload): Json<TaskActionRequest>,
) -> ApiResponse<ApprovalTask> {
    approve_task(
        State(state),
        Extension(txn_arc),
        Path(id),
        headers,
        Json(payload),
    )
    .await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/approvals/{id}/approve",
    tag = "Flow-Approval",
    params(
        ("id" = String, Path, description = "审批任务ID"),
    ),
    request_body = TaskActionRequest,
    responses(
        (status = 200, description = "审批成功", body = ApiResponse<ApprovalTask>),
        (status = 400, description = "无效的任务ID"),
        (status = 404, description = "审批任务不存在或状态不正确"),
        (status = 500, description = "审批失败"),
    ),
)]
pub async fn approve_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(payload): Json<TaskActionRequest>,
) -> ApiResponse<ApprovalTask> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务审批事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("审批任务失败".to_string()));
        }
    };
    let locale = Locale::from_headers(&headers).as_sql();
    let task_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的任务ID".to_string()))
        }
    };

    let result: Option<ApprovalTaskRow> = match sqlx::query_as(
        r#"UPDATE public.core_workflow_tasks
           SET status = $3,
               comment = COALESCE($1, comment),
               completed_at = NOW(),
               updated_at = NOW()
           WHERE id = $2 AND status = 'pending'
           RETURNING id as task_id, instance_id as task_instance_id, node_id as task_node_id, assignee_id as task_assignee_id, status as task_status, comment as task_comment, created_at as task_created_at, completed_at as task_completed_at"#,
    )
    .bind(payload.comment)
    .bind(task_id)
    .bind(WorkflowTaskStatus::Approved.as_db_str())
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("审批任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("审批任务失败".to_string()));
        }
    };

    match result {
        Some(row) => {
            let instance = match sqlx::query_as::<_, WorkflowInstance>(
                "SELECT id, workflow_id, title, initiator_id, current_node_id, variables, status, started_at, completed_at, created_at, updated_at FROM public.core_workflow_instances WHERE id = $1",
            )
            .bind(row.task_instance_id)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => return ApiResponse::from(TopemsError::Internal("获取工作流实例失败".to_string())),
            };

            let workflow = match sqlx::query_as::<_, Workflow>(
                "SELECT id, tenant_id, CASE WHEN $2='en' THEN COALESCE(name_en, name) ELSE name END AS name, code, description, definition, status, version, created_by, created_at, updated_at, published_at FROM public.core_workflows WHERE id = $1",
            )
            .bind(instance.workflow_id)
            .bind(locale)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => return ApiResponse::from(TopemsError::Internal("获取工作流定义失败".to_string())),
            };

            ApiResponse::success(
                ApprovalTask {
                    id: row.task_id.to_string(),
                    workflow_instance_id: Some(instance.id.to_string()),
                    workflow_id: Some(workflow.id.to_string()),
                    workflow_name: Some(workflow.name),
                    node_id: Some(row.task_node_id.clone()),
                    node_name: Some(row.task_node_id),
                    task_name: instance.title,
                    assignee_id: Some(row.task_assignee_id.to_string()),
                    assignee_name: None,
                    initiator_id: Some(instance.initiator_id.to_string()),
                    initiator_name: None,
                    status: row.task_status,
                    approval_type: None,
                    comment: row.task_comment,
                    created_at: row.task_created_at,
                    updated_at: row.task_completed_at,
                    priority: None,
                },
                "审批成功",
            )
        }
        None => ApiResponse::from(TopemsError::ResourceNotFound(
            "审批任务不存在或状态不正确".to_string(),
        )),
    }
}

/// POST /approval-tasks/{id}/reject（B 套别名，复用 [`reject_task`]；A 套 `/approvals/{id}/reject`）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/approval-tasks/{id}/reject",
    tag = "Flow-Approval",
    params(
        ("id" = String, Path, description = "审批任务ID"),
    ),
    request_body = TaskActionRequest,
    responses(
        (status = 200, description = "驳回成功", body = ApiResponse<ApprovalTask>),
        (status = 400, description = "无效的任务ID"),
        (status = 404, description = "审批任务不存在或状态不正确"),
        (status = 500, description = "驳回失败"),
    ),
)]
pub async fn reject_approval_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(payload): Json<TaskActionRequest>,
) -> ApiResponse<ApprovalTask> {
    reject_task(
        State(state),
        Extension(txn_arc),
        Path(id),
        headers,
        Json(payload),
    )
    .await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/approvals/{id}/reject",
    tag = "Flow-Approval",
    params(
        ("id" = String, Path, description = "审批任务ID"),
    ),
    request_body = TaskActionRequest,
    responses(
        (status = 200, description = "驳回成功", body = ApiResponse<ApprovalTask>),
        (status = 400, description = "无效的任务ID"),
        (status = 404, description = "审批任务不存在或状态不正确"),
        (status = 500, description = "驳回失败"),
    ),
)]
pub async fn reject_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(payload): Json<TaskActionRequest>,
) -> ApiResponse<ApprovalTask> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务驳回事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("驳回任务失败".to_string()));
        }
    };
    let locale = Locale::from_headers(&headers).as_sql();
    let task_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的任务ID".to_string()))
        }
    };

    let result: Option<ApprovalTaskRow> = match sqlx::query_as(
        r#"UPDATE public.core_workflow_tasks
           SET status = $3,
               comment = COALESCE($1, comment),
               completed_at = NOW(),
               updated_at = NOW()
           WHERE id = $2 AND status = 'pending'
           RETURNING id as task_id, instance_id as task_instance_id, node_id as task_node_id, assignee_id as task_assignee_id, status as task_status, comment as task_comment, created_at as task_created_at, completed_at as task_completed_at"#,
    )
    .bind(payload.comment)
    .bind(task_id)
    .bind(WorkflowTaskStatus::Rejected.as_db_str())
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("驳回任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("驳回任务失败".to_string()));
        }
    };

    match result {
        Some(row) => {
            let instance = match sqlx::query_as::<_, WorkflowInstance>(
                "SELECT id, workflow_id, title, initiator_id, current_node_id, variables, status, started_at, completed_at, created_at, updated_at FROM public.core_workflow_instances WHERE id = $1",
            )
            .bind(row.task_instance_id)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => return ApiResponse::from(TopemsError::Internal("获取工作流实例失败".to_string())),
            };

            let workflow = match sqlx::query_as::<_, Workflow>(
                "SELECT id, tenant_id, CASE WHEN $2='en' THEN COALESCE(name_en, name) ELSE name END AS name, code, description, definition, status, version, created_by, created_at, updated_at, published_at FROM public.core_workflows WHERE id = $1",
            )
            .bind(instance.workflow_id)
            .bind(locale)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => return ApiResponse::from(TopemsError::Internal("获取工作流定义失败".to_string())),
            };

            ApiResponse::success(
                ApprovalTask {
                    id: row.task_id.to_string(),
                    workflow_instance_id: Some(instance.id.to_string()),
                    workflow_id: Some(workflow.id.to_string()),
                    workflow_name: Some(workflow.name),
                    node_id: Some(row.task_node_id.clone()),
                    node_name: Some(row.task_node_id),
                    task_name: instance.title,
                    assignee_id: Some(row.task_assignee_id.to_string()),
                    assignee_name: None,
                    initiator_id: Some(instance.initiator_id.to_string()),
                    initiator_name: None,
                    status: row.task_status,
                    approval_type: None,
                    comment: row.task_comment,
                    created_at: row.task_created_at,
                    updated_at: row.task_completed_at,
                    priority: None,
                },
                "驳回成功",
            )
        }
        None => ApiResponse::from(TopemsError::ResourceNotFound(
            "审批任务不存在或状态不正确".to_string(),
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/approval-tasks/{id}/claim",
    tag = "Flow-Approval",
    params(
        ("id" = String, Path, description = "审批任务ID"),
    ),
    responses(
        (status = 200, description = "认领成功", body = ApiResponse<ApprovalTask>),
        (status = 400, description = "无效的任务ID"),
        (status = 404, description = "审批任务不存在或状态不正确"),
        (status = 500, description = "认领失败"),
    ),
)]
pub async fn claim_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResponse<ApprovalTask> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务认领事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("认领任务失败".to_string()));
        }
    };
    let locale = Locale::from_headers(&headers).as_sql();
    let task_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的任务ID".to_string()))
        }
    };

    let result: Option<ApprovalTaskRow> = match sqlx::query_as(
        r#"UPDATE public.core_workflow_tasks
           SET status = $2,
               updated_at = NOW()
           WHERE id = $1 AND status = 'pending'
           RETURNING id as task_id, instance_id as task_instance_id, node_id as task_node_id, assignee_id as task_assignee_id, status as task_status, comment as task_comment, created_at as task_created_at, completed_at as task_completed_at"#,
    )
    .bind(task_id)
    .bind(WorkflowTaskStatus::Claimed.as_db_str())
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("认领任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("认领任务失败".to_string()));
        }
    };

    match result {
        Some(row) => {
            let instance = match sqlx::query_as::<_, WorkflowInstance>(
                "SELECT id, workflow_id, title, initiator_id, current_node_id, variables, status, started_at, completed_at, created_at, updated_at FROM public.core_workflow_instances WHERE id = $1",
            )
            .bind(row.task_instance_id)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => return ApiResponse::from(TopemsError::Internal("获取工作流实例失败".to_string())),
            };

            let workflow = match sqlx::query_as::<_, Workflow>(
                "SELECT id, tenant_id, CASE WHEN $2='en' THEN COALESCE(name_en, name) ELSE name END AS name, code, description, definition, status, version, created_by, created_at, updated_at, published_at FROM public.core_workflows WHERE id = $1",
            )
            .bind(instance.workflow_id)
            .bind(locale)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => return ApiResponse::from(TopemsError::Internal("获取工作流定义失败".to_string())),
            };

            ApiResponse::success(
                ApprovalTask {
                    id: row.task_id.to_string(),
                    workflow_instance_id: Some(instance.id.to_string()),
                    workflow_id: Some(workflow.id.to_string()),
                    workflow_name: Some(workflow.name),
                    node_id: Some(row.task_node_id.clone()),
                    node_name: Some(row.task_node_id),
                    task_name: instance.title,
                    assignee_id: Some(row.task_assignee_id.to_string()),
                    assignee_name: None,
                    initiator_id: Some(instance.initiator_id.to_string()),
                    initiator_name: None,
                    status: row.task_status,
                    approval_type: None,
                    comment: row.task_comment,
                    created_at: row.task_created_at,
                    updated_at: None,
                    priority: None,
                },
                "认领成功",
            )
        }
        None => ApiResponse::from(TopemsError::ResourceNotFound(
            "审批任务不存在或状态不正确".to_string(),
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/approval-tasks/{id}/unclaim",
    tag = "Flow-Approval",
    params(
        ("id" = String, Path, description = "审批任务ID"),
    ),
    responses(
        (status = 200, description = "取消认领成功", body = ApiResponse<ApprovalTask>),
        (status = 400, description = "无效的任务ID"),
        (status = 404, description = "审批任务不存在或状态不正确"),
        (status = 500, description = "取消认领失败"),
    ),
)]
pub async fn unclaim_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResponse<ApprovalTask> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务取消认领事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("取消认领任务失败".to_string()));
        }
    };
    let locale = Locale::from_headers(&headers).as_sql();
    let task_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的任务ID".to_string()))
        }
    };

    let result: Option<ApprovalTaskRow> = match sqlx::query_as(
        r#"UPDATE public.core_workflow_tasks
           SET status = $2,
               updated_at = NOW()
           WHERE id = $1 AND status = 'claimed'
           RETURNING id as task_id, instance_id as task_instance_id, node_id as task_node_id, assignee_id as task_assignee_id, status as task_status, comment as task_comment, created_at as task_created_at, completed_at as task_completed_at"#,
    )
    .bind(task_id)
    .bind(WorkflowTaskStatus::Pending.as_db_str())
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("取消认领任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("取消认领任务失败".to_string()));
        }
    };

    match result {
        Some(row) => {
            let instance = match sqlx::query_as::<_, WorkflowInstance>(
                "SELECT id, workflow_id, title, initiator_id, current_node_id, variables, status, started_at, completed_at, created_at, updated_at FROM public.core_workflow_instances WHERE id = $1",
            )
            .bind(row.task_instance_id)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => return ApiResponse::from(TopemsError::Internal("获取工作流实例失败".to_string())),
            };

            let workflow = match sqlx::query_as::<_, Workflow>(
                "SELECT id, tenant_id, CASE WHEN $2='en' THEN COALESCE(name_en, name) ELSE name END AS name, code, description, definition, status, version, created_by, created_at, updated_at, published_at FROM public.core_workflows WHERE id = $1",
            )
            .bind(instance.workflow_id)
            .bind(locale)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => return ApiResponse::from(TopemsError::Internal("获取工作流定义失败".to_string())),
            };

            ApiResponse::success(
                ApprovalTask {
                    id: row.task_id.to_string(),
                    workflow_instance_id: Some(instance.id.to_string()),
                    workflow_id: Some(workflow.id.to_string()),
                    workflow_name: Some(workflow.name),
                    node_id: Some(row.task_node_id.clone()),
                    node_name: Some(row.task_node_id),
                    task_name: instance.title,
                    assignee_id: Some(row.task_assignee_id.to_string()),
                    assignee_name: None,
                    initiator_id: Some(instance.initiator_id.to_string()),
                    initiator_name: None,
                    status: row.task_status,
                    approval_type: None,
                    comment: row.task_comment,
                    created_at: row.task_created_at,
                    updated_at: None,
                    priority: None,
                },
                "取消认领成功",
            )
        }
        None => ApiResponse::from(TopemsError::ResourceNotFound(
            "审批任务不存在或状态不正确".to_string(),
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/approval-tasks/{id}/delegate",
    tag = "Flow-Approval",
    params(
        ("id" = String, Path, description = "审批任务ID"),
    ),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "委托成功", body = ApiResponse<ApprovalTask>),
        (status = 400, description = "参数错误"),
        (status = 404, description = "审批任务不存在"),
        (status = 500, description = "委托失败"),
    ),
)]
pub async fn delegate_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(payload): Json<serde_json::Value>,
) -> ApiResponse<ApprovalTask> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务委托事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("委托任务失败".to_string()));
        }
    };
    let locale = Locale::from_headers(&headers).as_sql();
    let task_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的任务ID".to_string()))
        }
    };

    let delegate_to = match payload.get("delegate_to") {
        Some(v) => v.as_str().unwrap_or_default(),
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "缺少delegate_to参数".to_string(),
            ))
        }
    };

    let delegate_to_id = match Uuid::parse_str(delegate_to) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的被委托人ID".to_string(),
            ))
        }
    };

    let result: Option<ApprovalTaskRow> = match sqlx::query_as(
        r#"UPDATE public.core_workflow_tasks
           SET assignee_id = $1,
               updated_at = NOW()
           WHERE id = $2
           RETURNING id as task_id, instance_id as task_instance_id, node_id as task_node_id, assignee_id as task_assignee_id, status as task_status, comment as task_comment, created_at as task_created_at, completed_at as task_completed_at"#,
    )
    .bind(delegate_to_id)
    .bind(task_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("委托任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("委托任务失败".to_string()));
        }
    };

    match result {
        Some(row) => {
            let instance = match sqlx::query_as::<_, WorkflowInstance>(
                "SELECT id, workflow_id, title, initiator_id, current_node_id, variables, status, started_at, completed_at, created_at, updated_at FROM public.core_workflow_instances WHERE id = $1",
            )
            .bind(row.task_instance_id)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => return ApiResponse::from(TopemsError::Internal("获取工作流实例失败".to_string())),
            };

            let workflow = match sqlx::query_as::<_, Workflow>(
                "SELECT id, tenant_id, CASE WHEN $2='en' THEN COALESCE(name_en, name) ELSE name END AS name, code, description, definition, status, version, created_by, created_at, updated_at, published_at FROM public.core_workflows WHERE id = $1",
            )
            .bind(instance.workflow_id)
            .bind(locale)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => return ApiResponse::from(TopemsError::Internal("获取工作流定义失败".to_string())),
            };

            ApiResponse::success(
                ApprovalTask {
                    id: row.task_id.to_string(),
                    workflow_instance_id: Some(instance.id.to_string()),
                    workflow_id: Some(workflow.id.to_string()),
                    workflow_name: Some(workflow.name),
                    node_id: Some(row.task_node_id.clone()),
                    node_name: Some(row.task_node_id),
                    task_name: instance.title,
                    assignee_id: Some(row.task_assignee_id.to_string()),
                    assignee_name: None,
                    initiator_id: Some(instance.initiator_id.to_string()),
                    initiator_name: None,
                    status: row.task_status,
                    approval_type: None,
                    comment: row.task_comment,
                    created_at: row.task_created_at,
                    updated_at: None,
                    priority: None,
                },
                "委托成功",
            )
        }
        None => ApiResponse::from(TopemsError::ResourceNotFound("审批任务不存在".to_string())),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/approval-tasks/{id}/reassign",
    tag = "Flow-Approval",
    params(
        ("id" = String, Path, description = "审批任务ID"),
    ),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "重新分配成功", body = ApiResponse<ApprovalTask>),
        (status = 400, description = "参数错误"),
        (status = 404, description = "审批任务不存在"),
        (status = 500, description = "重新分配失败"),
    ),
)]
pub async fn reassign_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(payload): Json<serde_json::Value>,
) -> ApiResponse<ApprovalTask> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务重新分配事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("重新分配任务失败".to_string()));
        }
    };
    let locale = Locale::from_headers(&headers).as_sql();
    let task_id = match Uuid::parse_str(&id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的任务ID".to_string()))
        }
    };

    let assignee_id = match payload.get("assignee_id") {
        Some(v) => v.as_str().unwrap_or_default(),
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "缺少assignee_id参数".to_string(),
            ))
        }
    };

    let assignee_uuid = match Uuid::parse_str(assignee_id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的被分配人ID".to_string(),
            ))
        }
    };

    let result: Option<ApprovalTaskRow> = match sqlx::query_as(
        r#"UPDATE public.core_workflow_tasks
           SET assignee_id = $1,
               updated_at = NOW()
           WHERE id = $2
           RETURNING id as task_id, instance_id as task_instance_id, node_id as task_node_id, assignee_id as task_assignee_id, status as task_status, comment as task_comment, created_at as task_created_at, completed_at as task_completed_at"#,
    )
    .bind(assignee_uuid)
    .bind(task_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("重新分配任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("重新分配任务失败".to_string()));
        }
    };

    match result {
        Some(row) => {
            let instance = match sqlx::query_as::<_, WorkflowInstance>(
                "SELECT id, workflow_id, title, initiator_id, current_node_id, variables, status, started_at, completed_at, created_at, updated_at FROM public.core_workflow_instances WHERE id = $1",
            )
            .bind(row.task_instance_id)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => return ApiResponse::from(TopemsError::Internal("获取工作流实例失败".to_string())),
            };

            let workflow = match sqlx::query_as::<_, Workflow>(
                "SELECT id, tenant_id, CASE WHEN $2='en' THEN COALESCE(name_en, name) ELSE name END AS name, code, description, definition, status, version, created_by, created_at, updated_at, published_at FROM public.core_workflows WHERE id = $1",
            )
            .bind(instance.workflow_id)
            .bind(locale)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(_) => return ApiResponse::from(TopemsError::Internal("获取工作流定义失败".to_string())),
            };

            ApiResponse::success(
                ApprovalTask {
                    id: row.task_id.to_string(),
                    workflow_instance_id: Some(instance.id.to_string()),
                    workflow_id: Some(workflow.id.to_string()),
                    workflow_name: Some(workflow.name),
                    node_id: Some(row.task_node_id.clone()),
                    node_name: Some(row.task_node_id),
                    task_name: instance.title,
                    assignee_id: Some(row.task_assignee_id.to_string()),
                    assignee_name: None,
                    initiator_id: Some(instance.initiator_id.to_string()),
                    initiator_name: None,
                    status: row.task_status,
                    approval_type: None,
                    comment: row.task_comment,
                    created_at: row.task_created_at,
                    updated_at: None,
                    priority: None,
                },
                "重新分配成功",
            )
        }
        None => ApiResponse::from(TopemsError::ResourceNotFound("审批任务不存在".to_string())),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:approval:read"])),
    path = "/api/core/flow/approvals",
    tag = "Flow-Approval",
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<Vec<ApprovalTask>>),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_approvals(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
) -> ApiResponse<Vec<ApprovalTask>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化审批列表事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询审批列表失败".to_string()));
        }
    };
    let locale = Locale::from_headers(&headers).as_sql();
    let tasks: Vec<ApprovalTaskRow> = match sqlx::query_as(
        r#"SELECT t.id as task_id, t.instance_id as task_instance_id, t.node_id as task_node_id, t.assignee_id as task_assignee_id, t.status as task_status, t.comment as task_comment, t.created_at as task_created_at, t.completed_at as task_completed_at,
                  i.id as instance_id, i.workflow_id as instance_workflow_id, i.title as instance_title, i.initiator_id as instance_initiator_id, i.status as instance_status, i.started_at as instance_started_at, i.completed_at as instance_completed_at,
                  w.id as workflow_id, CASE WHEN $1='en' THEN COALESCE(w.name_en, w.name) ELSE w.name END AS workflow_name, w.description as workflow_description, w.definition as workflow_definition, w.status as workflow_status, w.version as workflow_version, w.created_by as workflow_created_by, w.created_at as workflow_created_at, w.updated_at as workflow_updated_at, w.published_at as workflow_published_at
           FROM public.core_workflow_tasks t
           JOIN public.core_workflow_instances i ON t.instance_id = i.id
           JOIN public.core_workflows w ON i.workflow_id = w.id
           ORDER BY t.created_at DESC
           LIMIT 20"#,
    )
    .bind(locale)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询审批列表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询审批列表失败".to_string()));
        }
    };

    let items: Vec<ApprovalTask> = tasks
        .into_iter()
        .map(|row| ApprovalTask {
            id: row.task_id.to_string(),
            workflow_instance_id: row.instance_id.map(|id| id.to_string()),
            workflow_id: row.workflow_id.map(|id| id.to_string()),
            workflow_name: row.workflow_name,
            node_id: Some(row.task_node_id.clone()),
            node_name: Some(row.task_node_id),
            task_name: row.instance_title.unwrap_or_default(),
            assignee_id: Some(row.task_assignee_id.to_string()),
            assignee_name: None,
            initiator_id: row.instance_initiator_id.map(|id| id.to_string()),
            initiator_name: None,
            status: row.task_status,
            approval_type: None,
            comment: row.task_comment,
            created_at: row.task_created_at,
            updated_at: row.task_completed_at,
            priority: None,
        })
        .collect();

    ApiResponse::success(items, "查询成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:approval:read"])),
    path = "/api/core/flow/approvals/{id}",
    tag = "Flow-Approval",
    params(
        ("id" = String, Path, description = "审批ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<ApprovalTask>),
        (status = 400, description = "无效的任务ID"),
        (status = 404, description = "审批任务不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_approval(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResponse<ApprovalTask> {
    get_approval_task(State(state), Extension(txn_arc), Path(id), headers).await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:approval:write"])),
    path = "/api/core/flow/approvals",
    tag = "Flow-Approval",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "创建成功", body = ApiResponse<ApprovalTask>),
        (status = 400, description = "参数错误"),
        (status = 500, description = "创建失败"),
    ),
)]
#[allow(clippy::unwrap_used)]
pub async fn create_approval(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(payload): Json<serde_json::Value>,
) -> ApiResponse<ApprovalTask> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化创建审批事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建审批失败".to_string()));
        }
    };
    let locale = Locale::from_headers(&headers).as_sql();
    // 租户绑定对齐 nil 上下文惯例（超管/无 claims → None/SQL NULL；普通用户 → Some(claims.tenant_id)）。
    let tenant_opt: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        claims
            .tenant_id
            .as_deref()
            .and_then(|t| Uuid::parse_str(t).ok())
    };
    let workflow_id_str = match payload.get("workflow_id") {
        Some(v) => v.as_str().unwrap_or_default(),
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "缺少workflow_id参数".to_string(),
            ))
        }
    };

    let workflow_id = match Uuid::parse_str(workflow_id_str) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的工作流ID".to_string()))
        }
    };

    let title = payload
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("审批申请");
    let initiator_id_str = match payload.get("initiator_id") {
        Some(v) => v.as_str().unwrap_or_default(),
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "缺少initiator_id参数".to_string(),
            ))
        }
    };

    let initiator_id = match Uuid::parse_str(initiator_id_str) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的发起人ID".to_string()))
        }
    };

    let instance = match sqlx::query_as::<_, WorkflowInstance>(
        r#"INSERT INTO public.core_workflow_instances (workflow_id, title, initiator_id, status, started_at, tenant_id)
           VALUES ($1, $2, $3, $4, NOW(), $5)
           RETURNING id, workflow_id, title, initiator_id, current_node_id, variables, status, started_at, completed_at, created_at, updated_at, tenant_id"#,
    )
    .bind(workflow_id)
    .bind(title)
    .bind(initiator_id)
    .bind(WorkflowInstanceStatus::DEFAULT.as_db_str())
    .bind(tenant_opt)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("创建工作流实例失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建工作流实例失败".to_string()));
        }
    };

    let assignee_id_str = match payload.get("assignee_id") {
        Some(v) => v.as_str().unwrap_or_default(),
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "缺少assignee_id参数".to_string(),
            ))
        }
    };

    let assignee_id = match Uuid::parse_str(assignee_id_str) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("无效的审批人ID".to_string()))
        }
    };

    let task = match sqlx::query_as::<_, WorkflowTask>(
        r#"INSERT INTO public.core_workflow_tasks (instance_id, node_id, assignee_id, status, tenant_id)
           VALUES ($1, 'start', $2, $3, $4)
           RETURNING id, instance_id, node_id, assignee_id, status, comment, priority, due_time, claimed_at, created_at, completed_at, tenant_id"#,
    )
    .bind(instance.id)
    .bind(assignee_id)
    .bind(WorkflowTaskStatus::DEFAULT.as_db_str())
    .bind(tenant_opt)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("创建审批任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建审批任务失败".to_string()));
        }
    };

    let workflow = match sqlx::query_as::<_, Workflow>(
        "SELECT id, tenant_id, CASE WHEN $2='en' THEN COALESCE(name_en, name) ELSE name END AS name, code, description, definition, status, version, created_by, created_at, updated_at, published_at FROM public.core_workflows WHERE id = $1",
    )
    .bind(workflow_id)
    .bind(locale)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::Internal("获取工作流定义失败".to_string())),
    };

    ApiResponse::success(
        ApprovalTask {
            id: task.id.to_string(),
            workflow_instance_id: Some(instance.id.to_string()),
            workflow_id: Some(workflow.id.to_string()),
            workflow_name: Some(workflow.name),
            node_id: Some(task.node_id.clone()),
            node_name: Some(task.node_id),
            task_name: instance.title,
            assignee_id: Some(task.assignee_id.to_string()),
            assignee_name: None,
            initiator_id: Some(instance.initiator_id.to_string()),
            initiator_name: None,
            status: task.status,
            approval_type: None,
            comment: task.comment,
            created_at: task.created_at,
            updated_at: None,
            priority: None,
        },
        "创建成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:approval:write"])),
    path = "/api/core/flow/approvals/{id}/process",
    tag = "Flow-Approval",
    params(
        ("id" = String, Path, description = "审批ID"),
    ),
    request_body = TaskActionRequest,
    responses(
        (status = 200, description = "处理成功", body = ApiResponse<ApprovalTask>),
        (status = 400, description = "参数错误"),
        (status = 404, description = "审批任务不存在或状态不正确"),
        (status = 500, description = "处理失败"),
    ),
)]
pub async fn process_approval(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(payload): Json<TaskActionRequest>,
) -> ApiResponse<ApprovalTask> {
    let action = match payload.variables.as_ref().and_then(|v| v.get("action")) {
        Some(v) => v.as_str().unwrap_or_default(),
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed("缺少action参数".to_string()))
        }
    };

    match action {
        "approve" => {
            approve_task(
                State(state),
                Extension(txn_arc),
                Path(id),
                headers,
                Json(payload),
            )
            .await
        }
        "reject" => {
            reject_task(
                State(state),
                Extension(txn_arc),
                Path(id),
                headers,
                Json(payload),
            )
            .await
        }
        _ => ApiResponse::from(TopemsError::ValidationFailed("无效的操作类型".to_string())),
    }
}
