#![allow(dead_code)]

use axum::{
    extract::{Extension, Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde::Deserialize;
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::scope::Db;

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

/// 任务 + 实例的统一 JSON 投影（字段同时兼容 ApprovalTask 与 /approvals/my-* 的 item 结构）
const TASK_ITEM_JSON: &str = "jsonb_build_object(\
     'id', t.id, 'instanceId', t.instance_id, 'instanceTitle', i.title, \
     'title', COALESCE(i.title, t.node_id), 'name', COALESCE(i.title, t.node_id), \
     'description', t.comment, 'type', COALESCE(i.workflow_id::text, 'unknown'), \
     'nodeId', t.node_id, 'assigneeId', t.assignee_id, 'status', t.status, \
     'comment', t.comment, 'priority', t.priority, 'dueTime', t.due_time, 'dueDate', t.due_time, \
     'createdAt', t.created_at, 'updatedAt', t.updated_at, \
     'completedAt', t.completed_at, 'claimedAt', t.claimed_at)";

fn assert_sql(sql: String) -> sqlx::AssertSqlSafe<String> {
    sqlx::AssertSqlSafe(sql)
}

fn task_not_found() -> (StatusCode, ApiResponse<serde_json::Value>) {
    (StatusCode::OK, ApiResponse::not_found("审批任务不存在"))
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
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Query(params): Query<ApprovalListParams>,
) -> impl IntoResponse {
    let user_id = match Uuid::parse_str(&claims.sub) {
        Ok(u) => u,
        Err(_) => return bad_request("无效的用户标识"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let status = match params.status.filter(|s| !s.trim().is_empty()) {
        Some(s) => s,
        None => "pending,claimed".to_string(),
    };
    let workflow_type = params.approval_type.filter(|s| !s.trim().is_empty());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建审批列表查询作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let total: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM public.core_workflow_tasks t \
         LEFT JOIN public.core_workflow_instances i ON i.id = t.instance_id \
         WHERE t.deleted_at IS NULL AND t.assignee_id = $1 \
           AND t.status = ANY(string_to_array($2, ',')) \
           AND ($3::text IS NULL OR i.workflow_id::text = $3)",
    )
    .bind(user_id)
    .bind(&status)
    .bind(&workflow_type)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("审批任务列表总数统计失败: {}", e);
            return server_error("查询审批任务列表失败");
        }
    };

    let rows = sqlx::query(assert_sql(format!(
        "SELECT {TASK_ITEM_JSON} AS item FROM public.core_workflow_tasks t \
         LEFT JOIN public.core_workflow_instances i ON i.id = t.instance_id \
         WHERE t.deleted_at IS NULL AND t.assignee_id = $1 \
           AND t.status = ANY(string_to_array($2, ',')) \
           AND ($3::text IS NULL OR i.workflow_id::text = $3) \
         ORDER BY t.created_at DESC LIMIT $4 OFFSET $5"
    )))
    .bind(user_id)
    .bind(&status)
    .bind(&workflow_type)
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
                    "获取审批任务列表成功",
                ),
            )
        }
        Err(e) => {
            tracing::error!("查询审批任务列表失败: {}", e);
            server_error("查询审批任务列表失败")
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
            tracing::error!("创建待审批查询作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let rows = sqlx::query(assert_sql(format!(
        "SELECT {TASK_ITEM_JSON} AS item FROM public.core_workflow_tasks t \
         LEFT JOIN public.core_workflow_instances i ON i.id = t.instance_id \
         WHERE t.deleted_at IS NULL AND t.assignee_id = $1 \
           AND t.status IN ('pending','claimed') \
         ORDER BY t.created_at DESC LIMIT 100"
    )))
    .bind(user_id)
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
                ApiResponse::success(json!(items), "获取待审批任务成功"),
            )
        }
        Err(e) => {
            tracing::error!("查询待审批任务失败: {}", e);
            server_error("查询待审批任务失败")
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
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Path(id): Path<Uuid>,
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
            tracing::error!("创建审批详情查询作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let row = sqlx::query(assert_sql(format!(
        "SELECT {TASK_ITEM_JSON} AS item FROM public.core_workflow_tasks t \
         LEFT JOIN public.core_workflow_instances i ON i.id = t.instance_id \
         WHERE t.id = $1 AND t.deleted_at IS NULL \
           AND (t.assignee_id = $2 OR i.initiator_id = $2)"
    )))
    .bind(id)
    .bind(user_id)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(r)) => (
            StatusCode::OK,
            ApiResponse::success(
                r.get::<serde_json::Value, _>("item"),
                "获取审批任务详情成功",
            ),
        ),
        Ok(None) => task_not_found(),
        Err(e) => {
            tracing::error!("查询审批任务详情失败: {}", e);
            server_error("查询审批任务详情失败")
        }
    }
}

/// 单条审批决策（通过 / 驳回）
async fn decide_task(
    _claims: Claims,
    txn_arc: RlsTxnCell,
    db: Db,
    id: Uuid,
    comment: Option<String>,
    target_status: &'static str,
    success_msg: &'static str,
) -> (StatusCode, ApiResponse<serde_json::Value>) {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建审批决策作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let updated = sqlx::query(
        "UPDATE public.core_workflow_tasks SET status = $2, \
                comment = COALESCE($3, comment), completed_at = NOW(), updated_at = NOW() \
         WHERE id = $1 AND deleted_at IS NULL AND status IN ('pending','claimed') \
         RETURNING id",
    )
    .bind(id)
    .bind(target_status)
    .bind(&comment)
    .fetch_optional(&mut scope)
    .await;

    match updated {
        Ok(Some(_)) => {
            let detail = sqlx::query(assert_sql(format!(
                "SELECT {TASK_ITEM_JSON} AS item FROM public.core_workflow_tasks t \
                 LEFT JOIN public.core_workflow_instances i ON i.id = t.instance_id \
                 WHERE t.id = $1 AND t.deleted_at IS NULL"
            )))
            .bind(id)
            .fetch_optional(&mut scope)
            .await;
            match detail {
                Ok(Some(r)) => (
                    StatusCode::OK,
                    ApiResponse::success(r.get::<serde_json::Value, _>("item"), success_msg),
                ),
                Ok(None) => task_not_found(),
                Err(e) => {
                    tracing::error!("读取审批结果失败: {}", e);
                    server_error("审批已完成，但读取结果失败")
                }
            }
        }
        Ok(None) => task_not_found(),
        Err(e) => {
            tracing::error!("审批决策执行失败: {}", e);
            server_error("审批决策执行失败")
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
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Path(id): Path<Uuid>,
    body: Option<Json<ApprovalActionRequest>>,
) -> impl IntoResponse {
    let comment = body.and_then(|Json(b)| b.comment).filter(|c| !c.is_empty());
    decide_task(claims, txn_arc, db, id, comment, "approved", "审批通过成功").await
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
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Path(id): Path<Uuid>,
    body: Option<Json<ApprovalActionRequest>>,
) -> impl IntoResponse {
    let comment = body.and_then(|Json(b)| b.comment).filter(|c| !c.is_empty());
    decide_task(claims, txn_arc, db, id, comment, "rejected", "审批驳回成功").await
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
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Path(id): Path<Uuid>,
    Json(payload): Json<DelegateRequest>,
) -> impl IntoResponse {
    let _user_id = match Uuid::parse_str(&claims.sub) {
        Ok(u) => u,
        Err(_) => return bad_request("无效的用户标识"),
    };
    let attorney_id = match Uuid::parse_str(&payload.user_id) {
        Ok(u) => u,
        Err(_) => return bad_request("无效的用户ID"),
    };
    let reason = payload.reason.filter(|r| !r.is_empty());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建审批委派作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let updated = sqlx::query(
        "UPDATE public.core_workflow_tasks SET assignee_id = $2, status = 'pending', \
                comment = COALESCE($3, comment), updated_at = NOW() \
         WHERE id = $1 AND deleted_at IS NULL AND status IN ('pending','claimed') \
         RETURNING id",
    )
    .bind(id)
    .bind(attorney_id)
    .bind(&reason)
    .fetch_optional(&mut scope)
    .await;

    match updated {
        Ok(Some(_)) => {
            let detail = sqlx::query(assert_sql(format!(
                "SELECT {TASK_ITEM_JSON} AS item FROM public.core_workflow_tasks t \
                 LEFT JOIN public.core_workflow_instances i ON i.id = t.instance_id \
                 WHERE t.id = $1 AND t.deleted_at IS NULL"
            )))
            .bind(id)
            .fetch_optional(&mut scope)
            .await;
            match detail {
                Ok(Some(r)) => (
                    StatusCode::OK,
                    ApiResponse::success(r.get::<serde_json::Value, _>("item"), "审批委派成功"),
                ),
                Ok(None) => task_not_found(),
                Err(e) => {
                    tracing::error!("读取审批结果失败: {}", e);
                    server_error("委派已完成，但读取结果失败")
                }
            }
        }
        Ok(None) => task_not_found(),
        Err(e) => {
            tracing::error!("审批委派失败: {}", e);
            server_error("审批委派失败")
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
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Query(params): Query<ApprovalListParams>,
) -> impl IntoResponse {
    let user_id = match Uuid::parse_str(&claims.sub) {
        Ok(u) => u,
        Err(_) => return bad_request("无效的用户标识"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建审批历史查询作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let total: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM public.core_workflow_tasks t \
         WHERE t.deleted_at IS NULL AND t.assignee_id = $1 \
           AND t.status IN ('approved','rejected','completed')",
    )
    .bind(user_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("审批历史总数统计失败: {}", e);
            return server_error("查询审批历史失败");
        }
    };

    let rows = sqlx::query(assert_sql(format!(
        "SELECT {TASK_ITEM_JSON} AS item FROM public.core_workflow_tasks t \
         LEFT JOIN public.core_workflow_instances i ON i.id = t.instance_id \
         WHERE t.deleted_at IS NULL AND t.assignee_id = $1 \
           AND t.status IN ('approved','rejected','completed') \
         ORDER BY COALESCE(t.completed_at, t.updated_at) DESC LIMIT $2 OFFSET $3"
    )))
    .bind(user_id)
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
                    "获取审批历史成功",
                ),
            )
        }
        Err(e) => {
            tracing::error!("查询审批历史失败: {}", e);
            server_error("查询审批历史失败")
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

    let total: i64 = match sqlx::query_scalar(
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
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("我的审批总数统计失败: {}", e);
            return server_error("查询我的审批失败");
        }
    };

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

    let total: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM public.core_workflow_instances i \
         WHERE i.deleted_at IS NULL AND i.initiator_id = $1 \
           AND ($2::text IS NULL OR i.status = $2)",
    )
    .bind(user_id)
    .bind(&status)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("我的申请总数统计失败: {}", e);
            return server_error("查询我的申请失败");
        }
    };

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
