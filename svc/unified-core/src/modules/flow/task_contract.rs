//! Flow 任务协作端点（12-06 契约补真）。
//!
//! 这批端点原先是 `routes/flow.rs` 的 `stub_*` 兜底：列表返回空分页、写操作返回
//! `{"success": true}`、详情返回内层 404，全部不落库。本次改为真实实现：
//!
//! - 评论 `core_flow_task_comments`（新表，迁移 20261206093000）
//! - 附件 `core_flow_task_attachments`（新表，只登记元数据，字节由文件服务托管）
//! - 事件 `core_flow_task_events`（新表，history / timeline / urge 的数据来源）
//! - 任务变量复用 `core_flow_variables`（scope='task'），与 `/variables/task/{id}` 同源同表
//!
//! 门：读走 `workflow:read`、写走 `workflow:write`（由 `routes/flow.rs` 的 read/write
//! 两段 router 外层 `require_permission` 施加，与本模块其余读者一致）。

use axum::extract::{Extension, Path, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use crate::AppState;

fn tenant_of(claims: &Claims) -> Option<Uuid> {
    if claims.is_superuser {
        return None;
    }
    claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
}

#[derive(Debug, Deserialize)]
pub struct NewComment {
    pub content: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct NewAttachment {
    pub file_name: Option<String>,
    pub file_size: Option<i64>,
    pub content_type: Option<String>,
    pub storage_key: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SetTaskVariables {
    pub variables: Option<Value>,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub value: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct UrgeRequest {
    pub comment: Option<String>,
}

// ───────────────────────────── 评论 ─────────────────────────────

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/tasks/{id}/comments",
    tag = "Flow-Task",
    params(("id" = Uuid, Path, description = "任务ID")),
    responses(
        (status = 200, description = "评论列表"),
        (status = 500, description = "查询失败"),
    )
)]
pub async fn list_task_comments(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务评论事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询任务评论失败".to_string()));
        }
    };
    let rows = sqlx::query_as::<_, (Uuid, Option<Uuid>, String, chrono::DateTime<chrono::Utc>)>(
        r#"SELECT id, author_id, content, created_at
           FROM public.core_flow_task_comments
           WHERE task_id = $1 AND deleted_at IS NULL
           ORDER BY created_at DESC"#,
    )
    .bind(id)
    .fetch_all(&mut scope)
    .await;
    match rows {
        Ok(rows) => {
            let items: Vec<Value> = rows
                .into_iter()
                .map(|(cid, author, content, at)| {
                    json!({"id": cid, "author_id": author, "content": content, "created_at": at})
                })
                .collect();
            ApiResponse::success(json!({"items": items, "total": items.len()}), "查询成功")
        }
        Err(e) => {
            tracing::error!("查询任务评论失败: {}", e);
            ApiResponse::from(TopemsError::Internal("查询任务评论失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/tasks/{id}/comments",
    tag = "Flow-Task",
    params(("id" = Uuid, Path, description = "任务ID")),
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "评论已创建"),
        (status = 400, description = "内容为空"),
        (status = 500, description = "创建失败"),
    )
)]
pub async fn create_task_comment(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<NewComment>,
) -> ApiResponse<Value> {
    let content = payload.content.unwrap_or_default();
    if content.trim().is_empty() {
        return ApiResponse::from(TopemsError::Validation("评论内容不能为空".to_string()));
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务评论事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建任务评论失败".to_string()));
        }
    };
    match sqlx::query_as::<_, (Uuid, chrono::DateTime<chrono::Utc>)>(
        r#"INSERT INTO public.core_flow_task_comments (task_id, author_id, content, tenant_id)
           VALUES ($1, $2, $3, $4) RETURNING id, created_at"#,
    )
    .bind(id)
    .bind(Uuid::parse_str(&claims.sub).ok())
    .bind(content.trim())
    .bind(tenant_of(&claims))
    .fetch_one(&mut scope)
    .await
    {
        Ok((cid, at)) => ApiResponse::success(
            json!({"id": cid, "task_id": id, "content": content.trim(), "created_at": at}),
            "评论已创建",
        ),
        Err(e) => {
            tracing::error!("创建任务评论失败: {}", e);
            ApiResponse::from(TopemsError::Internal("创建任务评论失败".to_string()))
        }
    }
}

// ───────────────────────────── 附件 ─────────────────────────────

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/tasks/{id}/attachments",
    tag = "Flow-Task",
    params(("id" = Uuid, Path, description = "任务ID")),
    responses(
        (status = 200, description = "附件列表"),
        (status = 500, description = "查询失败"),
    )
)]
pub async fn list_task_attachments(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务附件事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询任务附件失败".to_string()));
        }
    };
    let rows = sqlx::query_as::<
        _,
        (
            Uuid,
            String,
            i64,
            Option<String>,
            Option<String>,
            Option<Uuid>,
            chrono::DateTime<chrono::Utc>,
        ),
    >(
        r#"SELECT id, file_name, file_size, content_type, storage_key, uploaded_by, created_at
           FROM public.core_flow_task_attachments
           WHERE task_id = $1 AND deleted_at IS NULL
           ORDER BY created_at DESC"#,
    )
    .bind(id)
    .fetch_all(&mut scope)
    .await;
    match rows {
        Ok(rows) => {
            let items: Vec<Value> = rows
                .into_iter()
                .map(|(aid, name, size, ctype, key, by, at)| {
                    json!({
                        "id": aid, "file_name": name, "file_size": size,
                        "content_type": ctype, "storage_key": key,
                        "uploaded_by": by, "created_at": at
                    })
                })
                .collect();
            ApiResponse::success(json!({"items": items, "total": items.len()}), "查询成功")
        }
        Err(e) => {
            tracing::error!("查询任务附件失败: {}", e);
            ApiResponse::from(TopemsError::Internal("查询任务附件失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/tasks/{id}/attachments",
    tag = "Flow-Task",
    params(("id" = Uuid, Path, description = "任务ID")),
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "附件已登记"),
        (status = 400, description = "缺少文件名"),
        (status = 500, description = "登记失败"),
    )
)]
pub async fn create_task_attachment(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<NewAttachment>,
) -> ApiResponse<Value> {
    let file_name = payload.file_name.unwrap_or_default();
    if file_name.trim().is_empty() {
        return ApiResponse::from(TopemsError::Validation("文件名不能为空".to_string()));
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务附件事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("登记任务附件失败".to_string()));
        }
    };
    match sqlx::query_as::<_, (Uuid, chrono::DateTime<chrono::Utc>)>(
        r#"INSERT INTO public.core_flow_task_attachments
               (task_id, file_name, file_size, content_type, storage_key, uploaded_by, tenant_id)
           VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id, created_at"#,
    )
    .bind(id)
    .bind(file_name.trim())
    .bind(payload.file_size.unwrap_or(0))
    .bind(payload.content_type)
    .bind(payload.storage_key)
    .bind(Uuid::parse_str(&claims.sub).ok())
    .bind(tenant_of(&claims))
    .fetch_one(&mut scope)
    .await
    {
        Ok((aid, at)) => ApiResponse::success(
            json!({"id": aid, "task_id": id, "file_name": file_name.trim(), "created_at": at}),
            "附件已登记",
        ),
        Err(e) => {
            tracing::error!("登记任务附件失败: {}", e);
            ApiResponse::from(TopemsError::Internal("登记任务附件失败".to_string()))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/tasks/{id}/attachments/{sub}",
    tag = "Flow-Task",
    params(
        ("id" = Uuid, Path, description = "任务ID"),
        ("sub" = Uuid, Path, description = "附件ID"),
    ),
    responses(
        (status = 200, description = "附件已删除"),
        (status = 404, description = "附件不存在"),
        (status = 500, description = "删除失败"),
    )
)]
pub async fn delete_task_attachment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((id, attachment_id)): Path<(Uuid, Uuid)>,
) -> ApiResponse<Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务附件事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("删除任务附件失败".to_string()));
        }
    };
    match sqlx::query_as::<_, (Uuid,)>(
        r#"UPDATE public.core_flow_task_attachments SET deleted_at = NOW()
           WHERE id = $2 AND task_id = $1 AND deleted_at IS NULL RETURNING id"#,
    )
    .bind(id)
    .bind(attachment_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok((aid,)) => ApiResponse::success(json!({"id": aid, "deleted": true}), "附件已删除"),
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("附件不存在".to_string()));
            }
            tracing::error!("删除任务附件失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除任务附件失败".to_string()))
        }
    }
}

// ───────────────────────────── 任务变量 ─────────────────────────────

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/tasks/{id}/variables",
    tag = "Flow-Task",
    params(("id" = Uuid, Path, description = "任务ID")),
    responses(
        (status = 200, description = "任务变量"),
        (status = 500, description = "查询失败"),
    )
)]
pub async fn list_task_variables(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务变量事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询任务变量失败".to_string()));
        }
    };
    let rows = sqlx::query_as::<_, (String, Option<Value>, Option<String>)>(
        r#"SELECT DISTINCT ON (var_key) var_key, var_value, value_type
           FROM public.core_flow_variables
           WHERE scope = 'task' AND task_id = $1 AND deleted_at IS NULL
           ORDER BY var_key, updated_at DESC"#,
    )
    .bind(id)
    .fetch_all(&mut scope)
    .await;
    match rows {
        Ok(rows) => {
            let items: Vec<Value> = rows
                .into_iter()
                .map(|(k, v, t)| json!({"key": k, "value": v, "value_type": t}))
                .collect();
            ApiResponse::success(json!({"items": items, "total": items.len()}), "查询成功")
        }
        Err(e) => {
            tracing::error!("查询任务变量失败: {}", e);
            ApiResponse::from(TopemsError::Internal("查询任务变量失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/tasks/{id}/variables",
    tag = "Flow-Task",
    params(("id" = Uuid, Path, description = "任务ID")),
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "变量已写入"),
        (status = 400, description = "参数为空"),
        (status = 500, description = "写入失败"),
    )
)]
pub async fn set_task_variables(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<SetTaskVariables>,
) -> ApiResponse<Value> {
    let mut pairs: Vec<(String, Value)> = Vec::new();
    if let Some(Value::Object(map)) = payload.variables {
        for (k, v) in map {
            pairs.push((k, v));
        }
    }
    if let (Some(k), Some(v)) = (payload.key, payload.value) {
        pairs.push((k, v));
    }
    if pairs.is_empty() {
        return ApiResponse::from(TopemsError::Validation(
            "请提供 variables 对象或 key/value".to_string(),
        ));
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务变量事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("写入任务变量失败".to_string()));
        }
    };
    let mut written = 0i64;
    for (k, v) in pairs {
        if k.trim().is_empty() {
            continue;
        }
        match crate::modules::flow::variable::upsert_variable(
            &mut scope,
            "task",
            None,
            Some(id),
            None,
            k.trim(),
            v,
            None,
        )
        .await
        {
            Ok(Some(_)) => written += 1,
            Ok(None) => {
                return ApiResponse::from(TopemsError::Internal("写入任务变量失败".to_string()));
            }
            Err(e) => {
                tracing::error!("写入任务变量失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("写入任务变量失败".to_string()));
            }
        }
    }
    ApiResponse::success(json!({"task_id": id, "written": written}), "变量已写入")
}

// ───────────────────────────── 历史 / 时间线 ─────────────────────────────

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/tasks/{id}/history",
    tag = "Flow-Task",
    params(("id" = Uuid, Path, description = "任务ID")),
    responses(
        (status = 200, description = "任务事件历史"),
        (status = 500, description = "查询失败"),
    )
)]
pub async fn get_task_history(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务历史事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询任务历史失败".to_string()));
        }
    };
    let rows = sqlx::query_as::<
        _,
        (
            Uuid,
            String,
            Option<Uuid>,
            Option<Value>,
            chrono::DateTime<chrono::Utc>,
        ),
    >(
        r#"SELECT id, event_type, actor_id, payload, created_at
           FROM public.core_flow_task_events
           WHERE task_id = $1
           ORDER BY created_at DESC"#,
    )
    .bind(id)
    .fetch_all(&mut scope)
    .await;
    match rows {
        Ok(rows) => {
            let items: Vec<Value> = rows
                .into_iter()
                .map(|(eid, etype, actor, payload, at)| {
                    json!({"id": eid, "event_type": etype, "actor_id": actor, "payload": payload, "created_at": at})
                })
                .collect();
            ApiResponse::success(json!({"items": items, "total": items.len()}), "查询成功")
        }
        Err(e) => {
            tracing::error!("查询任务历史失败: {}", e);
            ApiResponse::from(TopemsError::Internal("查询任务历史失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/tasks/{id}/timeline",
    tag = "Flow-Task",
    params(("id" = Uuid, Path, description = "任务ID")),
    responses(
        (status = 200, description = "任务时间线"),
        (status = 500, description = "查询失败"),
    )
)]
pub async fn get_task_timeline(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务时间线事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询任务时间线失败".to_string()));
        }
    };
    let task = sqlx::query_as::<
        _,
        (
            Option<Uuid>,
            Option<String>,
            chrono::DateTime<chrono::Utc>,
            Option<chrono::DateTime<chrono::Utc>>,
            Option<chrono::DateTime<chrono::Utc>>,
        ),
    >(
        r#"SELECT assignee_id, status, created_at, claimed_at, completed_at
           FROM public.core_workflow_tasks WHERE id = $1"#,
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await;
    let (assignee, status, created_at, claimed_at, completed_at) = match task {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("任务不存在".to_string()));
            }
            tracing::error!("查询任务时间线失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询任务时间线失败".to_string()));
        }
    };
    let events = sqlx::query_as::<
        _,
        (
            String,
            Option<Uuid>,
            Option<Value>,
            chrono::DateTime<chrono::Utc>,
        ),
    >(
        r#"SELECT event_type, actor_id, payload, created_at FROM public.core_flow_task_events
           WHERE task_id = $1 ORDER BY created_at"#,
    )
    .bind(id)
    .fetch_all(&mut scope)
    .await;
    let comments = sqlx::query_as::<_, (Option<Uuid>, String, chrono::DateTime<chrono::Utc>)>(
        r#"SELECT author_id, content, created_at FROM public.core_flow_task_comments
           WHERE task_id = $1 AND deleted_at IS NULL ORDER BY created_at"#,
    )
    .bind(id)
    .fetch_all(&mut scope)
    .await;
    let (events, comments) = match (events, comments) {
        (Ok(e), Ok(c)) => (e, c),
        (Err(e), _) | (_, Err(e)) => {
            tracing::error!("查询任务时间线失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询任务时间线失败".to_string()));
        }
    };

    let mut points: Vec<(chrono::DateTime<chrono::Utc>, Value)> = Vec::new();
    points.push((
        created_at,
        json!({"type": "created", "actor_id": null, "content": "任务创建", "status": status}),
    ));
    if let Some(at) = claimed_at {
        points.push((
            at,
            json!({"type": "claimed", "actor_id": assignee, "content": "任务认领"}),
        ));
    }
    if let Some(at) = completed_at {
        points.push((
            at,
            json!({"type": "completed", "actor_id": assignee, "content": "任务完成"}),
        ));
    }
    for (etype, actor, payload, at) in events {
        points.push((
            at,
            json!({"type": etype, "actor_id": actor, "payload": payload}),
        ));
    }
    for (author, content, at) in comments {
        points.push((
            at,
            json!({"type": "comment", "actor_id": author, "content": content}),
        ));
    }
    points.sort_by_key(|p| p.0);
    let items: Vec<Value> = points
        .into_iter()
        .map(|(at, mut v)| {
            if let Some(obj) = v.as_object_mut() {
                obj.insert("at".to_string(), json!(at));
            }
            v
        })
        .collect();
    ApiResponse::success(json!({"items": items, "total": items.len()}), "查询成功")
}

// ───────────────────────────── 催办 ─────────────────────────────

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/tasks/{id}/urge",
    tag = "Flow-Task",
    params(("id" = Uuid, Path, description = "任务ID")),
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "催办已记录"),
        (status = 404, description = "任务不存在"),
        (status = 500, description = "催办失败"),
    )
)]
pub async fn urge_task(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(payload): Json<UrgeRequest>,
) -> ApiResponse<Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("数据库事务上下文缺失".to_string()));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("初始化任务催办事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("催办任务失败".to_string()));
        }
    };
    let task = sqlx::query_as::<_, (Option<Uuid>, String)>(
        "SELECT assignee_id, status FROM public.core_workflow_tasks WHERE id = $1",
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await;
    let (assignee, status) = match task {
        Ok(v) => v,
        Err(e) => {
            if matches!(e, sqlx::Error::RowNotFound) {
                return ApiResponse::from(TopemsError::ResourceNotFound("任务不存在".to_string()));
            }
            tracing::error!("催办任务失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("催办任务失败".to_string()));
        }
    };
    if matches!(status.as_str(), "approved" | "rejected" | "completed") {
        return ApiResponse::from(TopemsError::Validation("任务已结束，无需催办".to_string()));
    }
    let payload = json!({"comment": payload.comment, "assignee_id": assignee, "status": status});
    match sqlx::query_as::<_, (Uuid, chrono::DateTime<chrono::Utc>)>(
        r#"INSERT INTO public.core_flow_task_events (task_id, event_type, actor_id, payload, tenant_id)
           VALUES ($1, 'urge', $2, $3, $4) RETURNING id, created_at"#,
    )
    .bind(id)
    .bind(Uuid::parse_str(&claims.sub).ok())
    .bind(&payload)
    .bind(tenant_of(&claims))
    .fetch_one(&mut scope)
    .await
    {
        Ok((eid, at)) => ApiResponse::success(
            json!({"event_id": eid, "task_id": id, "assignee_id": assignee, "urged_at": at}),
            "催办已记录",
        ),
        Err(e) => {
            tracing::error!("催办任务失败: {}", e);
            ApiResponse::from(TopemsError::Internal("催办任务失败".to_string()))
        }
    }
}
