use crate::AppState;
use axum::{
    extract::{Extension, Path, Query, State},
    Json,
};
use serde::Deserialize;
use topems_shared_core::TopemsError;
use utoipa::ToSchema;

use uuid::Uuid;

use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::PaginatedResponse;

use super::models::{
    TaskActionRequest, TaskBatchRequest, TaskBatchResult, TaskFailure, TaskStats, WorkflowTask,
};
use super::workflow_task_status::WorkflowTaskStatus;

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = TaskQueryParams)]
pub struct TaskQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub assignee_id: Option<String>,
    pub workflow_id: Option<String>,
    pub instance_id: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:task:read"])),
    path = "/api/core/flow/tasks",
    tag = "Flow-Task",
    params(
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20，最大100"),
        ("search" = Option<String>, Query, description = "搜索关键词"),
        ("status" = Option<String>, Query, description = "任务状态筛选"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
        ("workflow_id" = Option<String>, Query, description = "流程ID"),
        ("instance_id" = Option<String>, Query, description = "实例ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowTask>>),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn list_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<TaskQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowTask>> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务列表事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询任务列表失败".to_string()));
        }
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let search = params.search.clone().unwrap_or_default();
    let status = match params.status.as_deref() {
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
    let assignee_id = params.assignee_id.clone();
    let instance_id = params.instance_id.clone();

    let has_filters =
        !search.is_empty() || status.is_some() || assignee_id.is_some() || instance_id.is_some();

    let total: i64 = if !has_filters {
        sqlx::query_scalar("SELECT COUNT(*) FROM public.core_workflow_tasks")
            .fetch_one(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, metric = "total", "工作流任务按 0 计");
                0
            })
    } else {
        let assignee_uuid = assignee_id.clone().and_then(|s| Uuid::parse_str(&s).ok());
        let instance_uuid = instance_id.clone().and_then(|s| Uuid::parse_str(&s).ok());

        let result = sqlx::query_scalar(
            r#"SELECT COUNT(*) FROM public.core_workflow_tasks 
               WHERE (node_id ILIKE $1 OR comment ILIKE $1 OR $1 = '')
                 AND (status = $2 OR $2 = '')
                 AND (assignee_id = $3 OR $3 IS NULL)
                 AND (instance_id = $4 OR $4 IS NULL)"#,
        )
        .bind(format!("%{}%", search.clone()))
        .bind(status.unwrap_or_default())
        .bind(assignee_uuid)
        .bind(instance_uuid)
        .fetch_one(&mut scope)
        .await;

        match result {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询任务总数失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("查询任务总数失败".to_string()));
            }
        }
    };

    // BE-09 3c：assignee_name LEFT JOIN iam.users；node_name 经 public.core_workflow_instances
    // → public.core_workflow_versions.definition->'nodes' JSON 提取 e->>'name'，
    // COALESCE 兜底 node_id（全部 public schema，无跨域）。
    let items: Vec<WorkflowTask> = if !has_filters {
        match sqlx::query_as::<_, WorkflowTask>(
            r#"SELECT t.id, t.tenant_id, t.instance_id, t.node_id, t.assignee_id, t.status, t.comment, t.priority, t.due_time, t.created_at, t.completed_at, t.claimed_at,
                      COALESCE(u.full_name, u.username) AS assignee_name,
                      COALESCE(nd.node_display, t.node_id) AS node_name
               FROM public.core_workflow_tasks t
               LEFT JOIN iam.users u ON u.id = t.assignee_id
               LEFT JOIN LATERAL (
                   SELECT v.definition AS def
                   FROM public.core_workflow_instances i
                   JOIN public.core_workflow_versions v ON v.workflow_id = i.workflow_id AND v.isactive = true
                   WHERE i.id = t.instance_id
                   LIMIT 1
               ) inst ON TRUE
               LEFT JOIN LATERAL (
                   SELECT e->>'name' AS node_display
                   FROM jsonb_array_elements(inst.def->'nodes') e
                   WHERE e->>'id' = t.node_id
                   LIMIT 1
               ) nd ON TRUE
               ORDER BY t.created_at DESC LIMIT $1 OFFSET $2"#
        )
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询任务列表失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("查询任务列表失败".to_string()));
            }
        }
    } else {
        let assignee_uuid = assignee_id.and_then(|s| Uuid::parse_str(&s).ok());
        let instance_uuid = instance_id.and_then(|s| Uuid::parse_str(&s).ok());

        match sqlx::query_as::<_, WorkflowTask>(
            r#"SELECT t.id, t.tenant_id, t.instance_id, t.node_id, t.assignee_id, t.status, t.comment, t.priority, t.due_time, t.created_at, t.completed_at, t.claimed_at,
                      COALESCE(u.full_name, u.username) AS assignee_name,
                      COALESCE(nd.node_display, t.node_id) AS node_name
               FROM public.core_workflow_tasks t
               LEFT JOIN iam.users u ON u.id = t.assignee_id
               LEFT JOIN LATERAL (
                   SELECT v.definition AS def
                   FROM public.core_workflow_instances i
                   JOIN public.core_workflow_versions v ON v.workflow_id = i.workflow_id AND v.isactive = true
                   WHERE i.id = t.instance_id
                   LIMIT 1
               ) inst ON TRUE
               LEFT JOIN LATERAL (
                   SELECT e->>'name' AS node_display
                   FROM jsonb_array_elements(inst.def->'nodes') e
                   WHERE e->>'id' = t.node_id
                   LIMIT 1
               ) nd ON TRUE
               WHERE (t.node_id ILIKE $1 OR t.comment ILIKE $1 OR $1 = '')
                 AND (t.status = $2 OR $2 = '')
                 AND (t.assignee_id = $3 OR $3 IS NULL)
                 AND (t.instance_id = $4 OR $4 IS NULL)
               ORDER BY t.created_at DESC LIMIT $5 OFFSET $6"#
        )
        .bind(format!("%{}%", search))
        .bind(status.unwrap_or_default())
        .bind(assignee_uuid)
        .bind(instance_uuid)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询任务列表失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("查询任务列表失败".to_string()));
            }
        }
    };

    ApiResponse::success(
        PaginatedResponse::new(items, total, page, page_size),
        "查询成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:task:read"])),
    path = "/api/core/flow/tasks/{id}",
    tag = "Flow-Task",
    params(
        ("id" = Uuid, Path, description = "任务ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<WorkflowTask>),
        (status = 404, description = "任务不存在"),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkflowTask> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务详情事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询任务失败".to_string()));
        }
    };
    let task = match sqlx::query_as::<_, WorkflowTask>(
        r#"SELECT t.id, t.tenant_id, t.instance_id, t.node_id, t.assignee_id, t.status, t.comment, t.priority, t.due_time, t.created_at, t.completed_at, t.claimed_at,
                  COALESCE(u.full_name, u.username) AS assignee_name,
                  COALESCE(nd.node_display, t.node_id) AS node_name
           FROM public.core_workflow_tasks t
           LEFT JOIN iam.users u ON u.id = t.assignee_id
           LEFT JOIN LATERAL (
               SELECT v.definition AS def
               FROM public.core_workflow_instances i
               JOIN public.core_workflow_versions v ON v.workflow_id = i.workflow_id AND v.isactive = true
               WHERE i.id = t.instance_id
               LIMIT 1
           ) inst ON TRUE
           LEFT JOIN LATERAL (
               SELECT e->>'name' AS node_display
               FROM jsonb_array_elements(inst.def->'nodes') e
               WHERE e->>'id' = t.node_id
               LIMIT 1
           ) nd ON TRUE
           WHERE t.id = $1"#,
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("任务不存在".to_string()));
            }
            tracing::error!("查询任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询任务失败".to_string()));
        }
    };

    ApiResponse::success(task, "查询成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/tasks/{id}/claim",
    tag = "Flow-Task",
    params(
        ("id" = Uuid, Path, description = "任务ID"),
    ),
    responses(
        (status = 200, description = "认领成功", body = ApiResponse<WorkflowTask>),
        (status = 404, description = "任务不存在"),
        (status = 500, description = "认领失败"),
    ),
)]
pub async fn claim_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkflowTask> {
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
    let task = match sqlx::query_as::<_, WorkflowTask>(
        "UPDATE public.core_workflow_tasks SET status = $2, claimed_at = NOW() WHERE id = $1 RETURNING id, instance_id, node_id, assignee_id, status, comment, priority, due_time, created_at, completed_at, claimed_at, tenant_id",
    )
    .bind(id)
    .bind(WorkflowTaskStatus::Claimed.as_db_str())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("任务不存在".to_string()));
            }
            tracing::error!("认领任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("认领任务失败".to_string()));
        }
    };

    ApiResponse::success(task, "认领成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/tasks/{id}/unclaim",
    tag = "Flow-Task",
    params(
        ("id" = Uuid, Path, description = "任务ID"),
    ),
    responses(
        (status = 200, description = "取消认领成功", body = ApiResponse<WorkflowTask>),
        (status = 404, description = "任务不存在"),
        (status = 500, description = "取消认领失败"),
    ),
)]
pub async fn unclaim_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkflowTask> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化取消认领事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("取消认领任务失败".to_string()));
        }
    };
    let task = match sqlx::query_as::<_, WorkflowTask>(
        "UPDATE public.core_workflow_tasks SET status = $2, claimed_at = NULL WHERE id = $1 RETURNING id, instance_id, node_id, assignee_id, status, comment, priority, due_time, created_at, completed_at, claimed_at, tenant_id",
    )
    .bind(id)
    .bind(WorkflowTaskStatus::Pending.as_db_str())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("任务不存在".to_string()));
            }
            tracing::error!("取消认领任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("取消认领任务失败".to_string()));
        }
    };

    ApiResponse::success(task, "取消认领成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/tasks/{id}/approve",
    tag = "Flow-Task",
    params(
        ("id" = Uuid, Path, description = "任务ID"),
    ),
    request_body = TaskActionRequest,
    responses(
        (status = 200, description = "审批成功", body = ApiResponse<WorkflowTask>),
        (status = 404, description = "任务不存在"),
        (status = 500, description = "审批失败"),
    ),
)]
pub async fn approve_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<TaskActionRequest>,
) -> ApiResponse<WorkflowTask> {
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
    let task = match sqlx::query_as::<_, WorkflowTask>(
        "UPDATE public.core_workflow_tasks SET status = $3, comment = COALESCE($2, comment), completed_at = NOW() WHERE id = $1 RETURNING id, instance_id, node_id, assignee_id, status, comment, priority, due_time, created_at, completed_at, claimed_at, tenant_id",
    )
    .bind(id)
    .bind(payload.comment)
    .bind(WorkflowTaskStatus::Approved.as_db_str())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("任务不存在".to_string()));
            }
            tracing::error!("审批任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("审批任务失败".to_string()));
        }
    };

    ApiResponse::success(task, "审批通过")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/tasks/{id}/reject",
    tag = "Flow-Task",
    params(
        ("id" = Uuid, Path, description = "任务ID"),
    ),
    request_body = TaskActionRequest,
    responses(
        (status = 200, description = "拒绝成功", body = ApiResponse<WorkflowTask>),
        (status = 404, description = "任务不存在"),
        (status = 500, description = "拒绝失败"),
    ),
)]
pub async fn reject_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<TaskActionRequest>,
) -> ApiResponse<WorkflowTask> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务拒绝事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("拒绝任务失败".to_string()));
        }
    };
    let task = match sqlx::query_as::<_, WorkflowTask>(
        "UPDATE public.core_workflow_tasks SET status = $3, comment = COALESCE($2, comment), completed_at = NOW() WHERE id = $1 RETURNING id, instance_id, node_id, assignee_id, status, comment, priority, due_time, created_at, completed_at, claimed_at, tenant_id",
    )
    .bind(id)
    .bind(payload.comment)
    .bind(WorkflowTaskStatus::Rejected.as_db_str())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("任务不存在".to_string()));
            }
            tracing::error!("拒绝任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("拒绝任务失败".to_string()));
        }
    };

    ApiResponse::success(task, "已拒绝")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/tasks/{id}/complete",
    tag = "Flow-Task",
    params(
        ("id" = Uuid, Path, description = "任务ID"),
    ),
    request_body = TaskActionRequest,
    responses(
        (status = 200, description = "完成成功", body = ApiResponse<WorkflowTask>),
        (status = 404, description = "任务不存在"),
        (status = 500, description = "完成任务失败"),
    ),
)]
pub async fn complete_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<TaskActionRequest>,
) -> ApiResponse<WorkflowTask> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务完成事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("完成任务失败".to_string()));
        }
    };
    let task = match sqlx::query_as::<_, WorkflowTask>(
        "UPDATE public.core_workflow_tasks SET status = $3, comment = COALESCE($2, comment), completed_at = NOW() WHERE id = $1 RETURNING id, instance_id, node_id, assignee_id, status, comment, priority, due_time, created_at, completed_at, claimed_at, tenant_id",
    )
    .bind(id)
    .bind(payload.comment)
    .bind(WorkflowTaskStatus::Completed.as_db_str())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("任务不存在".to_string()));
            }
            tracing::error!("完成任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("完成任务失败".to_string()));
        }
    };

    ApiResponse::success(task, "完成成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:task:write"])),
    path = "/api/core/flow/tasks/{id}/delegate",
    tag = "Flow-Task",
    params(
        ("id" = Uuid, Path, description = "任务ID"),
    ),
    request_body = TaskActionRequest,
    responses(
        (status = 200, description = "委托成功", body = ApiResponse<WorkflowTask>),
        (status = 404, description = "任务不存在"),
        (status = 500, description = "委托任务失败"),
    ),
)]
pub async fn delegate_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<TaskActionRequest>,
) -> ApiResponse<WorkflowTask> {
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
    let task = match sqlx::query_as::<_, WorkflowTask>(
        "UPDATE public.core_workflow_tasks SET status = $3, comment = COALESCE($2, comment) WHERE id = $1 RETURNING id, instance_id, node_id, assignee_id, status, comment, priority, due_time, created_at, completed_at, claimed_at, tenant_id",
    )
    .bind(id)
    .bind(payload.comment)
    .bind(WorkflowTaskStatus::Delegated.as_db_str())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("任务不存在".to_string()));
            }
            tracing::error!("委托任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("委托任务失败".to_string()));
        }
    };

    ApiResponse::success(task, "委托成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified_core:write"])),
    path = "/api/core/flow/tasks/batch/approve",
    tag = "Flow-Task",
    request_body = TaskBatchRequest,
    responses(
        (status = 200, description = "批量操作完成", body = ApiResponse<TaskBatchResult>),
        (status = 500, description = "批量操作失败，整批已回滚"),
    ),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn batch_approve(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<TaskBatchRequest>,
) -> ApiResponse<TaskBatchResult> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化批量审批事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("批量操作失败".to_string()));
        }
    };
    let mut success_count = 0;
    let mut failed_tasks = Vec::new();
    let mut fatal_error: Option<(String, String)> = None;

    for task_id_str in &payload.task_ids {
        if let Ok(task_id) = Uuid::parse_str(task_id_str) {
            let result = sqlx::query(
                "UPDATE public.core_workflow_tasks SET status = $3, comment = COALESCE($2, comment), completed_at = NOW() WHERE id = $1",
            )
            .bind(task_id)
            .bind(&payload.comment)
            .bind(WorkflowTaskStatus::Approved.as_db_str())
            .execute(&mut scope)
            .await;

            match result {
                Ok(r) => {
                    if r.rows_affected() > 0 {
                        success_count += 1;
                    } else {
                        failed_tasks.push(TaskFailure {
                            task_id: task_id_str.clone(),
                            error: "任务不存在或不在当前租户范围内".to_string(),
                        });
                    }
                }
                Err(e) => {
                    fatal_error = Some((task_id_str.clone(), e.to_string()));
                    break;
                }
            }
        } else {
            failed_tasks.push(TaskFailure {
                task_id: task_id_str.clone(),
                error: "无效的任务ID".to_string(),
            });
        }
    }

    if let Some((task_id, error)) = fatal_error {
        drop(scope);
        if let Some(txn) = guard.take() {
            let _ = txn.rollback().await;
        }
        tracing::error!(task_id = %task_id, error = %error, "批量操作写入失败，请求事务已整体回滚");
        return ApiResponse::from(TopemsError::Internal(
            "批量操作失败，已整体回滚".to_string(),
        ));
    }

    ApiResponse::success(
        TaskBatchResult {
            success_count,
            failed_count: failed_tasks.len() as i32,
            failed_tasks,
        },
        "批量操作完成",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified_core:write"])),
    path = "/api/core/flow/tasks/batch/complete",
    tag = "Flow-Task",
    request_body = TaskBatchRequest,
    responses(
        (status = 200, description = "批量操作完成", body = ApiResponse<TaskBatchResult>),
        (status = 500, description = "批量操作失败，整批已回滚"),
    ),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn batch_complete(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<TaskBatchRequest>,
) -> ApiResponse<TaskBatchResult> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化批量完成任务事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("批量操作失败".to_string()));
        }
    };
    let mut success_count = 0;
    let mut failed_tasks = Vec::new();
    let mut fatal_error: Option<(String, String)> = None;

    for task_id_str in &payload.task_ids {
        if let Ok(task_id) = Uuid::parse_str(task_id_str) {
            let result = sqlx::query(
                "UPDATE public.core_workflow_tasks SET status = $3, comment = COALESCE($2, comment), completed_at = NOW() WHERE id = $1",
            )
            .bind(task_id)
            .bind(&payload.comment)
            .bind(WorkflowTaskStatus::Completed.as_db_str())
            .execute(&mut scope)
            .await;

            match result {
                Ok(r) => {
                    if r.rows_affected() > 0 {
                        success_count += 1;
                    } else {
                        failed_tasks.push(TaskFailure {
                            task_id: task_id_str.clone(),
                            error: "任务不存在或不在当前租户范围内".to_string(),
                        });
                    }
                }
                Err(e) => {
                    fatal_error = Some((task_id_str.clone(), e.to_string()));
                    break;
                }
            }
        } else {
            failed_tasks.push(TaskFailure {
                task_id: task_id_str.clone(),
                error: "无效的任务ID".to_string(),
            });
        }
    }

    if let Some((task_id, error)) = fatal_error {
        drop(scope);
        if let Some(txn) = guard.take() {
            let _ = txn.rollback().await;
        }
        tracing::error!(task_id = %task_id, error = %error, "批量操作写入失败，请求事务已整体回滚");
        return ApiResponse::from(TopemsError::Internal(
            "批量操作失败，已整体回滚".to_string(),
        ));
    }

    ApiResponse::success(
        TaskBatchResult {
            success_count,
            failed_count: failed_tasks.len() as i32,
            failed_tasks,
        },
        "批量操作完成",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified_core:write"])),
    path = "/api/core/flow/tasks/batch/delegate",
    tag = "Flow-Task",
    request_body = TaskBatchRequest,
    responses(
        (status = 200, description = "批量操作完成", body = ApiResponse<TaskBatchResult>),
        (status = 500, description = "批量操作失败，整批已回滚"),
    ),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn batch_delegate(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<TaskBatchRequest>,
) -> ApiResponse<TaskBatchResult> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化批量委托事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("批量操作失败".to_string()));
        }
    };
    let mut success_count = 0;
    let mut failed_tasks = Vec::new();
    let mut fatal_error: Option<(String, String)> = None;

    for task_id_str in &payload.task_ids {
        if let Ok(task_id) = Uuid::parse_str(task_id_str) {
            let result = sqlx::query(
                "UPDATE public.core_workflow_tasks SET status = $3, comment = COALESCE($2, comment) WHERE id = $1",
            )
            .bind(task_id)
            .bind(&payload.comment)
            .bind(WorkflowTaskStatus::Delegated.as_db_str())
            .execute(&mut scope)
            .await;

            match result {
                Ok(r) => {
                    if r.rows_affected() > 0 {
                        success_count += 1;
                    } else {
                        failed_tasks.push(TaskFailure {
                            task_id: task_id_str.clone(),
                            error: "任务不存在或不在当前租户范围内".to_string(),
                        });
                    }
                }
                Err(e) => {
                    fatal_error = Some((task_id_str.clone(), e.to_string()));
                    break;
                }
            }
        } else {
            failed_tasks.push(TaskFailure {
                task_id: task_id_str.clone(),
                error: "无效的任务ID".to_string(),
            });
        }
    }

    if let Some((task_id, error)) = fatal_error {
        drop(scope);
        if let Some(txn) = guard.take() {
            let _ = txn.rollback().await;
        }
        tracing::error!(task_id = %task_id, error = %error, "批量操作写入失败，请求事务已整体回滚");
        return ApiResponse::from(TopemsError::Internal(
            "批量操作失败，已整体回滚".to_string(),
        ));
    }

    ApiResponse::success(
        TaskBatchResult {
            success_count,
            failed_count: failed_tasks.len() as i32,
            failed_tasks,
        },
        "批量操作完成",
    )
}

/// GET /tasks/my/involved（B 套别名，复用 [`my_tasks`]；A 套 `/tasks/my` 见 `my_tasks`）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:task:read"])),
    path = "/api/core/flow/tasks/my/involved",
    tag = "Flow-Task",
    params(
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20"),
        ("status" = Option<String>, Query, description = "任务状态筛选"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowTask>>),
    ),
)]
pub async fn my_involved_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<TaskQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowTask>> {
    my_tasks(State(state), Extension(txn_arc), Query(params)).await
}

/// GET /tasks/my/created（B 套别名，复用 [`my_tasks`]）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:task:read"])),
    path = "/api/core/flow/tasks/my/created",
    tag = "Flow-Task",
    params(
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20"),
        ("status" = Option<String>, Query, description = "任务状态筛选"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowTask>>),
    ),
)]
pub async fn my_created_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<TaskQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowTask>> {
    my_tasks(State(state), Extension(txn_arc), Query(params)).await
}

/// GET /tasks/my/cc（B 套别名，复用 [`my_tasks`]）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:task:read"])),
    path = "/api/core/flow/tasks/my/cc",
    tag = "Flow-Task",
    params(
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20"),
        ("status" = Option<String>, Query, description = "任务状态筛选"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowTask>>),
    ),
)]
pub async fn my_cc_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<TaskQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowTask>> {
    my_tasks(State(state), Extension(txn_arc), Query(params)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:task:read"])),
    path = "/api/core/flow/tasks/my",
    tag = "Flow-Task",
    params(
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20"),
        ("status" = Option<String>, Query, description = "任务状态筛选"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowTask>>),
    ),
)]
pub async fn my_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<TaskQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowTask>> {
    list_tasks(State(state), Extension(txn_arc), Query(params)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:task:read"])),
    path = "/api/core/flow/tasks/my/pending",
    tag = "Flow-Task",
    params(
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowTask>>),
    ),
)]
pub async fn my_pending_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(mut params): Query<TaskQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowTask>> {
    params.status = Some("pending".to_string());
    list_tasks(State(state), Extension(txn_arc), Query(params)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:task:read"])),
    path = "/api/core/flow/tasks/my/completed",
    tag = "Flow-Task",
    params(
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowTask>>),
    ),
)]
pub async fn my_completed_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(mut params): Query<TaskQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowTask>> {
    params.status = Some("completed".to_string());
    list_tasks(State(state), Extension(txn_arc), Query(params)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:task:read"])),
    path = "/api/core/flow/tasks/candidate",
    tag = "Flow-Task",
    params(
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowTask>>),
    ),
)]
pub async fn candidate_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<TaskQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowTask>> {
    list_tasks(State(state), Extension(txn_arc), Query(params)).await
}

/// GET /tasks/my/count（B 套别名，复用 [`get_task_count`]；A 套 `/tasks/count` 见 `get_task_count`）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified_core:read"])),
    path = "/api/core/flow/tasks/my/count",
    tag = "Flow-Task",
    params(
        ("status" = Option<String>, Query, description = "任务状态筛选"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<i64>),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn my_task_count(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<TaskQueryParams>,
) -> ApiResponse<i64> {
    get_task_count(State(state), Extension(txn_arc), Query(params)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified_core:read"])),
    path = "/api/core/flow/tasks/count",
    tag = "Flow-Task",
    params(
        ("status" = Option<String>, Query, description = "任务状态筛选"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<i64>),
        (status = 500, description = "查询失败"),
    ),
)]
pub async fn get_task_count(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<TaskQueryParams>,
) -> ApiResponse<i64> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务数量事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询任务数量失败".to_string()));
        }
    };
    let status = params.status.clone();
    let assignee_id = params.assignee_id.clone();

    let count_result = if status.is_none() && assignee_id.is_none() {
        sqlx::query_scalar("SELECT COUNT(*) FROM public.core_workflow_tasks")
            .fetch_one(&mut scope)
            .await
    } else {
        let assignee_uuid = assignee_id.and_then(|s| Uuid::parse_str(&s).ok());

        sqlx::query_scalar(
            r#"SELECT COUNT(*) FROM public.core_workflow_tasks 
               WHERE (status = $1 OR $1 = '')
                 AND (assignee_id = $2 OR $2 IS NULL)"#,
        )
        .bind(status.unwrap_or_default())
        .bind(assignee_uuid)
        .fetch_one(&mut scope)
        .await
    };

    let count: i64 = match count_result {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询任务数量失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询任务数量失败".to_string()));
        }
    };

    ApiResponse::success(count, "查询成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:file:read"])),
    path = "/api/core/flow/tasks/my/stats",
    tag = "Flow-Task",
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<TaskStats>),
    ),
)]
pub async fn get_task_stats(State(_state): State<AppState>) -> ApiResponse<TaskStats> {
    ApiResponse::success(
        TaskStats {
            todo: 0,
            done: 0,
            sent: 0,
            cc: 0,
            my_pending: 0,
            my_completed: 0,
            my_involved: 0,
            my_created: 0,
            candidate: 0,
        },
        "查询成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:task:read"])),
    path = "/api/core/flow/tasks/high-priority",
    tag = "Flow-Task",
    params(
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowTask>>),
    ),
)]
pub async fn high_priority_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(mut params): Query<TaskQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowTask>> {
    params.status = Some("pending".to_string());
    list_tasks(State(state), Extension(txn_arc), Query(params)).await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:task:read"])),
    path = "/api/core/flow/tasks/overdue",
    tag = "Flow-Task",
    params(
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowTask>>),
    ),
)]
pub async fn overdue_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<TaskQueryParams>,
) -> ApiResponse<PaginatedResponse<WorkflowTask>> {
    list_tasks(State(state), Extension(txn_arc), Query(params)).await
}

#[derive(Debug, Deserialize)]
pub struct DueSoonParams {
    pub hours: Option<i64>,
    pub assignee_id: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:task:read"])),
    path = "/api/core/flow/tasks/due-soon",
    tag = "Flow-Task",
    params(
        ("hours" = Option<i64>, Query, description = "到期窗口小时数，默认72，范围1-720"),
        ("assignee_id" = Option<String>, Query, description = "处理人ID"),
        ("page" = Option<i64>, Query, description = "页码，默认1"),
        ("page_size" = Option<i64>, Query, description = "每页条数，默认20，最大100"),
    ),
    responses(
        (status = 200, description = "查询成功", body = ApiResponse<PaginatedResponse<WorkflowTask>>),
    ),
)]
pub async fn due_soon_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<DueSoonParams>,
) -> ApiResponse<PaginatedResponse<WorkflowTask>> {
    let hours = params.hours.unwrap_or(72).clamp(1, 720);
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let assignee_uuid = params
        .assignee_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化即将到期任务事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询即将到期任务失败".to_string()));
        }
    };

    let total: i64 = match sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM public.core_workflow_tasks t
           WHERE t.deleted_at IS NULL
             AND t.status IN ('pending','claimed')
             AND t.due_time IS NOT NULL
             AND t.due_time >= NOW()
             AND t.due_time <= NOW() + ($1 * INTERVAL '1 hour')
             AND ($2::uuid IS NULL OR t.assignee_id = $2)"#,
    )
    .bind(hours)
    .bind(assignee_uuid)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询即将到期任务总数失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询即将到期任务失败".to_string()));
        }
    };

    let items = match sqlx::query_as::<_, WorkflowTask>(
        r#"SELECT t.id, t.tenant_id, t.instance_id, t.node_id, t.assignee_id, t.status, t.comment, t.priority, t.due_time, t.created_at, t.completed_at, t.claimed_at,
                  COALESCE(u.full_name, u.username) AS assignee_name,
                  COALESCE(nd.node_display, t.node_id) AS node_name
           FROM public.core_workflow_tasks t
           LEFT JOIN iam.users u ON u.id = t.assignee_id
           LEFT JOIN LATERAL (
               SELECT v.definition AS def
               FROM public.core_workflow_instances i
               JOIN public.core_workflow_versions v ON v.workflow_id = i.workflow_id AND v.isactive = true
               WHERE i.id = t.instance_id
               LIMIT 1
           ) inst ON TRUE
           LEFT JOIN LATERAL (
               SELECT e->>'name' AS node_display
               FROM jsonb_array_elements(inst.def->'nodes') e
               WHERE e->>'id' = t.node_id
               LIMIT 1
           ) nd ON TRUE
           WHERE t.deleted_at IS NULL
             AND t.status IN ('pending','claimed')
             AND t.due_time IS NOT NULL
             AND t.due_time >= NOW()
             AND t.due_time <= NOW() + ($1 * INTERVAL '1 hour')
             AND ($2::uuid IS NULL OR t.assignee_id = $2)
           ORDER BY t.due_time ASC
           LIMIT $3 OFFSET $4"#,
    )
    .bind(hours)
    .bind(assignee_uuid)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询即将到期任务列表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "查询即将到期任务失败".to_string(),
            ));
        }
    };

    ApiResponse::success(
        PaginatedResponse::new(items, total, page, page_size),
        "查询成功",
    )
}
