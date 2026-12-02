#![allow(dead_code)]

use axum::{
    extract::{Extension, Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use serde::Deserialize;
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use super::auth_utils::extract_user_id_from_token;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::scope::Db;

use crate::modules::contract_util::unwrap_data;
use topems_shared_auth::auth::AuthState;
use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi, WorkflowTask};

#[derive(Debug, Deserialize)]
pub struct ApprovalListParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    #[serde(rename = "type")]
    pub approval_type: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ApprovalActionRequest {
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DelegateRequest {
    #[serde(rename = "userId")]
    pub user_id: String,
    pub reason: Option<String>,
}

fn map_task(t: &WorkflowTask) -> serde_json::Value {
    json!({
        "id": t.id,
        "title": t.instance_title,
        "description": t.comment,
        "type": t.workflow_name,
        "status": t.status,
        "priority": t.priority,
        "assigneeId": t.assignee_id,
        "createdAt": t.created_at,
        "updatedAt": t.created_at,
        "dueDate": t.due_time,
        "completedAt": t.completed_at,
    })
}

fn unauthorized() -> (StatusCode, ApiResponse<serde_json::Value>) {
    (
        StatusCode::UNAUTHORIZED,
        ApiResponse::unauthorized("未授权"),
    )
}

fn bad_request(msg: &str) -> (StatusCode, ApiResponse<serde_json::Value>) {
    (
        StatusCode::BAD_REQUEST,
        ApiResponse::<serde_json::Value>::bad_request(msg),
    )
}

fn server_error(msg: &str) -> (StatusCode, ApiResponse<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        ApiResponse::<serde_json::Value>::server_error(msg),
    )
}

fn internal_error(msg: &str) -> (StatusCode, ApiResponse<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        ApiResponse::server_error(msg),
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:approvals:read"])),
    path = "/approvals",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "approvals"
)]
pub async fn list_approval_tasks(
    State(auth_state): State<AuthState>,
    State(workflow_client): State<TypedServiceClient<WorkflowApi>>,
    headers: HeaderMap,
    Query(params): Query<ApprovalListParams>,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);

    let client = crate::modules::service_proxy::user_scoped_client(&workflow_client, &headers);

    match client.get_my_pending_tasks(page, page_size).await {
        Ok(result) => {
            let items: Vec<serde_json::Value> = result.items.iter().map(map_task).collect();
            let body = json!({ "items": items, "total": result.total });
            (
                StatusCode::OK,
                ApiResponse::success(body, "获取审批任务列表成功"),
            )
        }
        Err(e) => {
            // Workflow 上游未接入时优雅降级：返回空列表（与 inventory/production 列表兜底口径一致）。
            tracing::warn!("调用Workflow服务获取审批任务列表失败（降级空列表）: {}", e);
            (
                StatusCode::OK,
                ApiResponse::success(
                    json!({ "items": [], "total": 0 }),
                    "获取审批任务列表成功（Workflow 服务未接入，返回空态）",
                ),
            )
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:approvals:read"])),
    path = "/approvals/pending",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "approvals"
)]
pub async fn get_pending_approval_tasks(
    State(auth_state): State<AuthState>,
    State(workflow_client): State<TypedServiceClient<WorkflowApi>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    let client = crate::modules::service_proxy::user_scoped_client(&workflow_client, &headers);

    match client.get_my_pending_tasks(1, 100).await {
        Ok(result) => {
            let items: Vec<serde_json::Value> = result.items.iter().map(map_task).collect();
            (
                StatusCode::OK,
                ApiResponse::success(json!(items), "获取待审批任务成功"),
            )
        }
        Err(e) => {
            tracing::warn!("调用Workflow服务获取待审批任务失败（降级空列表）: {}", e);
            (
                StatusCode::OK,
                ApiResponse::success(
                    json!({ "items": [], "total": 0 }),
                    "获取待审批任务成功（Workflow 服务未接入，返回空态）",
                ),
            )
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:approvals:read"])),
    path = "/approvals/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "approvals"
)]
pub async fn get_approval_task(
    State(auth_state): State<AuthState>,
    State(workflow_client): State<TypedServiceClient<WorkflowApi>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    let client = crate::modules::service_proxy::user_scoped_client(&workflow_client, &headers);

    match client.get_task(id).await {
        Ok(task) => (
            StatusCode::OK,
            ApiResponse::success(map_task(&task), "获取审批任务详情成功"),
        ),
        Err(e) => {
            tracing::warn!("调用Workflow服务获取审批任务详情失败（降级空态）: {}", e);
            let msg = e.to_string();
            if msg.contains("404") || msg.contains("missing") {
                // 契约约定：业务层未找到一律 HTTP200 + 内层 code=404（对齐 announcements），
                // 避免前端/契约探测把业务 404 误判为路由缺失
                return (StatusCode::OK, ApiResponse::not_found("审批任务不存在"));
            }
            (
                StatusCode::OK,
                ApiResponse::success(
                    serde_json::Value::Null,
                    "获取审批任务详情成功（Workflow 服务未接入，返回空态）",
                ),
            )
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:approvals:write"])),
    path = "/approvals/{id}/approve",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "approvals"
)]
pub async fn approve_approval_task(
    State(auth_state): State<AuthState>,
    State(workflow_client): State<TypedServiceClient<WorkflowApi>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    body: Option<Json<ApprovalActionRequest>>,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    let comment = body.and_then(|Json(b)| b.comment).filter(|c| !c.is_empty());

    let client = crate::modules::service_proxy::user_scoped_client(&workflow_client, &headers);

    match client.approve_task_response(id, comment.as_deref()).await {
        Ok(resp) if resp.code == 200 => {
            let task = client.get_task(id).await.ok();
            let data = task
                .as_ref()
                .map(map_task)
                .unwrap_or_else(|| json!({ "id": id, "status": "approved" }));
            (
                StatusCode::OK,
                ApiResponse::success(unwrap_data(data), "审批通过成功"),
            )
        }
        Ok(resp) if resp.code == 404 => (StatusCode::OK, ApiResponse::not_found("审批任务不存在")),
        Ok(_) => internal_error("审批通过操作未成功"),
        Err(e) => {
            // 写操作上游未接入时降级为 503（操作未执行），绝不伪装 200 成功。
            tracing::warn!("调用Workflow服务审批通过失败（降级503未接入）: {}", e);
            let msg = e.to_string();
            if msg.contains("404") {
                return (StatusCode::OK, ApiResponse::not_found("审批任务不存在"));
            }
            (
                StatusCode::SERVICE_UNAVAILABLE,
                ApiResponse::unavailable("上游服务未接入：Workflow，审批通过未执行"),
            )
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:approvals:write"])),
    path = "/approvals/{id}/reject",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "approvals"
)]
pub async fn reject_approval_task(
    State(auth_state): State<AuthState>,
    State(workflow_client): State<TypedServiceClient<WorkflowApi>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    body: Option<Json<ApprovalActionRequest>>,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    let comment = body.and_then(|Json(b)| b.comment).filter(|c| !c.is_empty());

    let client = crate::modules::service_proxy::user_scoped_client(&workflow_client, &headers);

    match client.reject_task_response(id, comment.as_deref()).await {
        Ok(resp) if resp.code == 200 => {
            let task = client.get_task(id).await.ok();
            let data = task
                .as_ref()
                .map(map_task)
                .unwrap_or_else(|| json!({ "id": id, "status": "rejected" }));
            (
                StatusCode::OK,
                ApiResponse::success(unwrap_data(data), "审批驳回成功"),
            )
        }
        Ok(resp) if resp.code == 404 => (StatusCode::OK, ApiResponse::not_found("审批任务不存在")),
        Ok(_) => internal_error("审批驳回操作未成功"),
        Err(e) => {
            tracing::warn!("调用Workflow服务审批驳回失败（降级503未接入）: {}", e);
            let msg = e.to_string();
            if msg.contains("404") {
                return (StatusCode::OK, ApiResponse::not_found("审批任务不存在"));
            }
            (
                StatusCode::SERVICE_UNAVAILABLE,
                ApiResponse::unavailable("上游服务未接入：Workflow，审批驳回未执行"),
            )
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:approvals:write"])),
    path = "/approvals/{id}/delegate",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "approvals"
)]
pub async fn delegate_approval_task(
    State(auth_state): State<AuthState>,
    State(workflow_client): State<TypedServiceClient<WorkflowApi>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(payload): Json<DelegateRequest>,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    let attorney_id = match Uuid::parse_str(&payload.user_id) {
        Ok(u) => u,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                ApiResponse::bad_request("无效的用户ID"),
            );
        }
    };

    let reason = payload.reason.filter(|r| !r.is_empty());

    let client = crate::modules::service_proxy::user_scoped_client(&workflow_client, &headers);

    match client
        .delegate_task_response(id, attorney_id, reason.as_deref())
        .await
    {
        Ok(resp) if resp.code == 200 => {
            let task = client.get_task(id).await.ok();
            let data = task
                .as_ref()
                .map(map_task)
                .unwrap_or_else(|| json!({ "id": id, "status": "delegated" }));
            (
                StatusCode::OK,
                ApiResponse::success(unwrap_data(data), "审批委派成功"),
            )
        }
        Ok(resp) if resp.code == 404 => (
            StatusCode::NOT_FOUND,
            ApiResponse::not_found("审批任务不存在"),
        ),
        Ok(_) => internal_error("审批委派操作未成功"),
        Err(e) => {
            tracing::warn!("调用Workflow服务审批委派失败（降级503未接入）: {}", e);
            let msg = e.to_string();
            if msg.contains("404") {
                return (
                    StatusCode::NOT_FOUND,
                    ApiResponse::not_found("审批任务不存在"),
                );
            }
            (
                StatusCode::SERVICE_UNAVAILABLE,
                ApiResponse::unavailable("上游服务未接入：Workflow，审批委派未执行"),
            )
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:approvals:read"])),
    path = "/approvals/history",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "approvals"
)]
pub async fn get_approval_history(
    State(auth_state): State<AuthState>,
    State(workflow_client): State<TypedServiceClient<WorkflowApi>>,
    headers: HeaderMap,
    Query(params): Query<ApprovalListParams>,
) -> impl IntoResponse {
    let _user_id = match extract_user_id_from_token(&headers, &auth_state.jwt_secret) {
        Ok(id) => id,
        Err(_) => return unauthorized(),
    };

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);

    let client = crate::modules::service_proxy::user_scoped_client(&workflow_client, &headers);

    match client.get_my_completed_tasks(page, page_size).await {
        Ok(result) => {
            let items: Vec<serde_json::Value> = result.items.iter().map(map_task).collect();
            let body = json!({ "items": items, "total": result.total });
            (
                StatusCode::OK,
                ApiResponse::success(body, "获取审批历史成功"),
            )
        }
        Err(e) => {
            tracing::warn!("调用Workflow服务获取审批历史失败（降级空列表）: {}", e);
            (
                StatusCode::OK,
                ApiResponse::success(
                    json!({ "items": [], "total": 0 }),
                    "获取审批历史成功（Workflow 服务未接入，返回空态）",
                ),
            )
        }
    }
}

// ==================== 移动端审批：我的审批 / 我发起的 / 统计 / 批量（V91 补齐前端契约） ====================
// 数据源：public.core_workflow_tasks / public.core_workflow_instances（RLS 生效，口径与流程服务一致）

#[derive(Debug, Deserialize)]
pub struct MyApprovalQuery {
    pub status: Option<String>,
    pub priority: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct MyRequestQuery {
    pub status: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct BatchActionBody {
    pub ids: Vec<String>,
    pub comment: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:approvals:read"])),
    path = "/approvals/my-approvals",
    params(
        ("status" = Option<String>, Query, description = "任务状态"),
        ("priority" = Option<String>, Query, description = "优先级"),
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页条数")
    ),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn list_my_approvals(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Query(q): Query<MyApprovalQuery>,
) -> impl IntoResponse {
    let user_id = match Uuid::parse_str(&claims.sub) {
        Ok(u) => u,
        Err(_) => return bad_request("无效的用户标识"),
    };
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let status = q.status.clone().filter(|s| !s.is_empty());
    let priority = q.priority.clone().filter(|s| !s.is_empty());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建我的审批查询作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM public.core_workflow_tasks t \
         WHERE t.deleted_at IS NULL AND t.assignee_id = $1 \
           AND ($2::text IS NULL OR t.status = $2) \
           AND ($3::text IS NULL OR t.priority = $3)",
    )
    .bind(user_id)
    .bind(&status)
    .bind(&priority)
    .fetch_one(&mut scope)
    .await
    .unwrap_or(0);

    let rows = sqlx::query(
        "SELECT jsonb_build_object( \
            'id', t.id, 'instanceId', t.instance_id, 'instanceTitle', i.title, \
            'nodeId', t.node_id, 'assigneeId', t.assignee_id, 'status', t.status, \
            'comment', t.comment, 'priority', t.priority, 'dueTime', t.due_time, \
            'createdAt', t.created_at, 'completedAt', t.completed_at \
         ) AS item \
         FROM public.core_workflow_tasks t \
         LEFT JOIN public.core_workflow_instances i ON i.id = t.instance_id \
         WHERE t.deleted_at IS NULL AND t.assignee_id = $1 \
           AND ($2::text IS NULL OR t.status = $2) \
           AND ($3::text IS NULL OR t.priority = $3) \
         ORDER BY t.created_at DESC LIMIT $4 OFFSET $5",
    )
    .bind(user_id)
    .bind(&status)
    .bind(&priority)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let items: Vec<serde_json::Value> = rows
                .iter()
                .map(|r| r.get::<serde_json::Value, _>("item"))
                .collect();
            (
                StatusCode::OK,
                ApiResponse::success(
                    json!({ "items": items, "total": total, "page": page, "page_size": page_size }),
                    "获取我的审批成功",
                ),
            )
        }
        Err(e) => {
            tracing::error!("查询我的审批失败: {}", e);
            server_error("查询我的审批失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:approvals:read"])),
    path = "/approvals/my-requests",
    params(
        ("status" = Option<String>, Query, description = "实例状态"),
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页条数")
    ),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn list_my_requests(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Query(q): Query<MyRequestQuery>,
) -> impl IntoResponse {
    let user_id = match Uuid::parse_str(&claims.sub) {
        Ok(u) => u,
        Err(_) => return bad_request("无效的用户标识"),
    };
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let status = q.status.clone().filter(|s| !s.is_empty());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建我发起的查询作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM public.core_workflow_instances i \
         WHERE i.deleted_at IS NULL AND i.initiator_id = $1 \
           AND ($2::text IS NULL OR i.status = $2)",
    )
    .bind(user_id)
    .bind(&status)
    .fetch_one(&mut scope)
    .await
    .unwrap_or(0);

    let rows = sqlx::query(
        "SELECT jsonb_build_object( \
            'id', i.id, 'workflowId', i.workflow_id, 'title', i.title, \
            'initiatorId', i.initiator_id, 'currentNodeId', i.current_node_id, \
            'status', i.status, 'startedAt', i.started_at, \
            'completedAt', i.completed_at, 'createdAt', i.created_at \
         ) AS item \
         FROM public.core_workflow_instances i \
         WHERE i.deleted_at IS NULL AND i.initiator_id = $1 \
           AND ($2::text IS NULL OR i.status = $2) \
         ORDER BY i.created_at DESC LIMIT $3 OFFSET $4",
    )
    .bind(user_id)
    .bind(&status)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let items: Vec<serde_json::Value> = rows
                .iter()
                .map(|r| r.get::<serde_json::Value, _>("item"))
                .collect();
            (
                StatusCode::OK,
                ApiResponse::success(
                    json!({ "items": items, "total": total, "page": page, "page_size": page_size }),
                    "获取我发起的审批成功",
                ),
            )
        }
        Err(e) => {
            tracing::error!("查询我发起的审批失败: {}", e);
            server_error("查询我发起的审批失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:approvals:read"])),
    path = "/approvals/stats",
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn get_approval_stats(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
) -> impl IntoResponse {
    let user_id = match Uuid::parse_str(&claims.sub) {
        Ok(u) => u,
        Err(_) => return bad_request("无效的用户标识"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建审批统计作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let row = sqlx::query(
        "SELECT jsonb_build_object( \
            'total_pending', (SELECT COUNT(*) FROM public.core_workflow_tasks t \
                WHERE t.deleted_at IS NULL AND t.assignee_id = $1 AND t.status IN ('pending','claimed')), \
            'total_approved_this_month', (SELECT COUNT(*) FROM public.core_workflow_tasks t \
                WHERE t.deleted_at IS NULL AND t.assignee_id = $1 AND t.status = 'approved' \
                  AND t.completed_at >= date_trunc('month', now())), \
            'total_rejected_this_month', (SELECT COUNT(*) FROM public.core_workflow_tasks t \
                WHERE t.deleted_at IS NULL AND t.assignee_id = $1 AND t.status = 'rejected' \
                  AND t.completed_at >= date_trunc('month', now())), \
            'avg_approval_time_hours', COALESCE((SELECT ROUND((AVG(EXTRACT(EPOCH FROM (t.completed_at - t.created_at)) / 3600.0))::numeric, 1) \
                FROM public.core_workflow_tasks t WHERE t.deleted_at IS NULL AND t.assignee_id = $1 \
                  AND t.status IN ('approved','rejected') AND t.completed_at >= date_trunc('month', now())), 0), \
            'by_priority', COALESCE((SELECT jsonb_agg(jsonb_build_object('priority', p.priority, 'count', p.cnt)) \
                FROM (SELECT COALESCE(t.priority,'normal') AS priority, COUNT(*) AS cnt FROM public.core_workflow_tasks t \
                      WHERE t.deleted_at IS NULL AND t.assignee_id = $1 AND t.status IN ('pending','claimed') \
                      GROUP BY 1) p), '[]'::jsonb), \
            'by_type', COALESCE((SELECT jsonb_agg(jsonb_build_object('type', x.tp, 'count', x.cnt)) \
                FROM (SELECT COALESCE(i.workflow_id::text,'unknown') AS tp, COUNT(*) AS cnt \
                      FROM public.core_workflow_tasks t \
                      LEFT JOIN public.core_workflow_instances i ON i.id = t.instance_id \
                      WHERE t.deleted_at IS NULL AND t.assignee_id = $1 AND t.status IN ('pending','claimed') \
                      GROUP BY 1) x), '[]'::jsonb), \
            'delegations_active', (SELECT COUNT(*) FROM mobile.approval_delegations d \
                WHERE d.status = 'active') \
         ) AS stats",
    )
    .bind(user_id)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(row) => (
            StatusCode::OK,
            ApiResponse::success(row.get::<serde_json::Value, _>("stats"), "获取审批统计成功"),
        ),
        Err(e) => {
            tracing::error!("查询审批统计失败: {}", e);
            server_error("查询审批统计失败")
        }
    }
}

async fn batch_decide(
    claims: Claims,
    txn_arc: RlsTxnCell,
    db: Db,
    body: BatchActionBody,
    target_status: &'static str,
    action_label: &'static str,
) -> (StatusCode, ApiResponse<serde_json::Value>) {
    let user_id = match Uuid::parse_str(&claims.sub) {
        Ok(u) => u,
        Err(_) => return bad_request("无效的用户标识"),
    };
    let mut ids: Vec<Uuid> = Vec::new();
    let mut invalid = 0usize;
    for raw in &body.ids {
        match Uuid::parse_str(raw.trim()) {
            Ok(u) => ids.push(u),
            Err(_) => invalid += 1,
        }
    }
    if ids.is_empty() {
        return bad_request("ids 不能为空");
    }
    let comment = body.comment.filter(|c| !c.trim().is_empty());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建批量审批作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let updated = sqlx::query(
        "UPDATE public.core_workflow_tasks t SET status = $2, comment = COALESCE($3, t.comment), \
                completed_at = NOW(), updated_at = NOW() \
         WHERE t.id = ANY($1) AND t.assignee_id = $4 \
           AND t.status IN ('pending','claimed') AND t.deleted_at IS NULL \
         RETURNING t.id",
    )
    .bind(&ids)
    .bind(target_status)
    .bind(&comment)
    .bind(user_id)
    .fetch_all(&mut scope)
    .await;

    match updated {
        Ok(rows) => {
            let processed = rows.len();
            let failed = invalid + ids.len() - processed;
            (
                StatusCode::OK,
                ApiResponse::success(
                    json!({ "processed": processed, "failed": failed }),
                    action_label,
                ),
            )
        }
        Err(e) => {
            tracing::error!("批量审批执行失败: {}", e);
            server_error("批量审批执行失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:approvals:write"])),
    path = "/approvals/batch/approve",
    request_body = serde_json::Value,
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn batch_approve_approvals(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Json(body): Json<BatchActionBody>,
) -> impl IntoResponse {
    batch_decide(claims, txn_arc, db, body, "approved", "批量审批通过完成").await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:approvals:write"])),
    path = "/approvals/batch/reject",
    request_body = serde_json::Value,
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn batch_reject_approvals(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Json(body): Json<BatchActionBody>,
) -> impl IntoResponse {
    batch_decide(claims, txn_arc, db, body, "rejected", "批量审批驳回完成").await
}
