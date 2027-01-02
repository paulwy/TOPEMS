//! 流程实例扩展动作：激活 / 终止 / 变量读写 / 任务 / 轨迹 / 日志 / 流程图
//! （2026-12-08）
//!
//! 前端 `apps/web/src/api/workflow/instance.ts` 与 `monitor.ts` 里这 8 个调用
//! （monitor 侧同样 4 个）后端都没有路由。这里一次补齐，monitor 路由直接复用同一 handler。

use axum::response::{IntoResponse, Response};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Extension, Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use uuid::Uuid;

use crate::AppState;
use utoipa::ToSchema;

fn fail(code: u16, msg: &str) -> Response {
    let status = StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (
        status,
        Json(json!({ "code": code, "message": msg, "data": null })),
    )
        .into_response()
}

fn ok(data: Value) -> Response {
    Json(json!({ "code": 0, "message": "", "data": data })).into_response()
}

fn parse_id(raw: &str) -> Result<Uuid, Response> {
    Uuid::parse_str(raw).map_err(|_| fail(400, "无效的 ID"))
}

macro_rules! with_scope {
    ($state:ident, $txn:ident, |$scope:ident| $body:block) => {{
        let mut guard = $txn.lock().await;
        let Some(txn) = guard.as_mut() else {
            return fail(500, "数据库事务上下文缺失");
        };
        let mut $scope = match $state.db.scope_with(txn).await {
            Ok(s) => s,
            Err(_) => return fail(500, "初始化事务作用域失败"),
        };
        $body
    }};
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TerminateBody {
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PageQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

impl PageQuery {
    fn bounds(&self) -> (i64, i64) {
        let size = self.page_size.or(self.limit).unwrap_or(20).clamp(1, 500);
        let offset = self
            .offset
            .unwrap_or_else(|| {
                let page = self.page.unwrap_or(1).max(1);
                (page - 1) * size
            })
            .max(0);
        (size, offset)
    }
}

async fn instance_status(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    id: Uuid,
) -> Result<String, Response> {
    match sqlx::query(
        "SELECT COALESCE(status, '') AS status FROM public.core_workflow_instances WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => Ok(r.get("status")),
        Ok(None) => Err(fail(404, "流程实例不存在")),
        Err(e) => {
            tracing::error!("instance_status 失败: {}", e);
            Err(fail(500, "查询流程实例失败"))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/instances/{id}/activate",
    tag = "Flow-Instance",
    params(("id" = String, Path, description = "实例 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn activate_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    with_scope!(state, txn_arc, |scope| {
        let status = match instance_status(&mut scope, iid).await {
            Ok(s) => s,
            Err(e) => return e,
        };
        if status == "completed" || status == "terminated" || status == "cancelled" {
            return fail(409, &format!("实例已结束（{status}），不能激活"));
        }
        match sqlx::query(
            "UPDATE public.core_workflow_instances SET status = 'running', \
                    started_at = COALESCE(started_at, now()), updated_at = now() WHERE id = $1",
        )
        .bind(iid)
        .execute(&mut scope)
        .await
        {
            Ok(_) => ok(json!({ "id": iid, "status": "running" })),
            Err(e) => {
                tracing::error!("activate_instance 失败: {}", e);
                fail(500, "激活失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = TerminateBody,
    path = "/api/core/flow/instances/{id}/terminate",
    tag = "Flow-Instance",
    params(("id" = String, Path, description = "实例 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn terminate_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<TerminateBody>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    with_scope!(state, txn_arc, |scope| {
        let status = match instance_status(&mut scope, iid).await {
            Ok(s) => s,
            Err(e) => return e,
        };
        if status == "completed" || status == "terminated" || status == "cancelled" {
            return fail(409, &format!("实例已结束（{status}），不能终止"));
        }
        // 终止原因写进 variables._terminate，避免为审计加列。
        let reason = body.reason.clone().unwrap_or_default();
        let res = sqlx::query(
            "UPDATE public.core_workflow_instances SET status = 'terminated', completed_at = now(), \
                    variables = COALESCE(variables, '{}') || jsonb_build_object('_terminate', \
                        jsonb_build_object('reason', $2, 'at', to_jsonb(now()))), \
                    updated_at = now() WHERE id = $1",
        )
        .bind(iid)
        .bind(&reason)
        .execute(&mut scope)
        .await;
        match res {
            Ok(_) => ok(json!({ "id": iid, "status": "terminated", "reason": reason })),
            Err(e) => {
                tracing::error!("terminate_instance 失败: {}", e);
                fail(500, "终止失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/instances/{id}/variables",
    tag = "Flow-Instance",
    params(("id" = String, Path, description = "实例 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_instance_variables(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    with_scope!(state, txn_arc, |scope| {
        let row = sqlx::query("SELECT COALESCE(variables, '{}') AS variables FROM public.core_workflow_instances WHERE id = $1 AND deleted_at IS NULL")
            .bind(iid)
            .fetch_optional(&mut scope)
            .await;
        match row {
            Ok(Some(r)) => ok(r.get::<Value, _>("variables")),
            Ok(None) => fail(404, "流程实例不存在"),
            Err(e) => {
                tracing::error!("get_instance_variables 失败: {}", e);
                fail(500, "查询变量失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/api/core/flow/instances/{id}/variables",
    tag = "Flow-Instance",
    params(("id" = String, Path, description = "实例 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn set_instance_variables(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if !body.is_object() {
        return fail(400, "请求体必须是 JSON 对象");
    }
    with_scope!(state, txn_arc, |scope| {
        match instance_status(&mut scope, iid).await {
            Ok(_) => {}
            Err(e) => return e,
        }
        match sqlx::query(
            "UPDATE public.core_workflow_instances SET variables = COALESCE(variables, '{}') || $2, \
                    updated_at = now() WHERE id = $1 RETURNING COALESCE(variables, '{}') AS variables",
        )
        .bind(iid)
        .bind(&body)
        .fetch_one(&mut scope)
        .await
        {
            Ok(r) => ok(r.get::<Value, _>("variables")),
            Err(e) => {
                tracing::error!("set_instance_variables 失败: {}", e);
                fail(500, "保存变量失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/instances/{id}/tasks",
    tag = "Flow-Instance",
    params(("id" = String, Path, description = "实例 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_instance_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
    Query(q): Query<PageQuery>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (limit, offset) = q.bounds();
    with_scope!(state, txn_arc, |scope| {
        let total: i64 = sqlx::query(
            "SELECT COUNT(*) FROM public.core_workflow_tasks WHERE instance_id = $1 AND deleted_at IS NULL",
        )
        .bind(iid)
        .fetch_one(&mut scope)
        .await
        .map(|r| r.get(0))
        .unwrap_or(0);
        match sqlx::query(
            "SELECT id, node_id, assignee_id, COALESCE(status, '') AS status, priority, comment, due_time, claimed_at, \
                    created_at, completed_at FROM public.core_workflow_tasks \
             WHERE instance_id = $1 AND deleted_at IS NULL \
             ORDER BY created_at ASC LIMIT $2 OFFSET $3",
        )
        .bind(iid)
        .bind(limit)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => {
                let items: Vec<Value> = rows
                    .iter()
                    .map(|r| {
                        json!({
                            "id": r.get::<Uuid, _>("id"),
                            // node_id 是节点编码（写入侧固定 'start' 等字面量），列为 varchar，
                            // 按 Uuid 解会 Err 后被 `.ok()` 吞成 null，前端拿不到节点。
                            "node_id": r.try_get::<Option<String>, _>("node_id").ok().flatten(),
                            "assignee_id": r.try_get::<Option<Uuid>, _>("assignee_id").ok().flatten(),
                            "status": r.try_get::<String, _>("status").ok().unwrap_or_default(),
                            // priority 列是 text（WorkflowTask.priority 亦为 Option<String>），
                            // 按 i32 解同样恒 null。
                            "priority": r.try_get::<Option<String>, _>("priority").ok().flatten(),
                            "comment": r.try_get::<Option<String>, _>("comment").ok().flatten(),
                            "due_time": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("due_time").ok().flatten(),
                            "claimed_at": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("claimed_at").ok().flatten(),
                            "created_at": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at").ok().flatten(),
                            "completed_at": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("completed_at").ok().flatten(),
                        })
                    })
                    .collect();
                ok(json!({ "items": items, "total": total, "limit": limit, "offset": offset }))
            }
            Err(e) => {
                tracing::error!("get_instance_tasks 失败: {}", e);
                fail(500, "查询实例任务失败")
            }
        }
    })
}

fn task_events(rows: &[sqlx::postgres::PgRow]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for r in rows {
        let id: Uuid = r.get("id");
        let node: Option<String> = r.try_get("node_id").ok().flatten();
        let assignee: Option<Uuid> = r.try_get("assignee_id").ok().flatten();
        let created: Option<chrono::DateTime<chrono::Utc>> = r.try_get("created_at").ok().flatten();
        let completed: Option<chrono::DateTime<chrono::Utc>> =
            r.try_get("completed_at").ok().flatten();
        let status: String = r.try_get("status").unwrap_or_default();
        let comment: Option<String> = r.try_get("comment").ok().flatten();
        out.push(json!({
            "at": created, "event": "task_created", "task_id": id,
            "node_id": node, "assignee_id": assignee, "status": status,
            "source": "core_workflow_tasks", "comment": null
        }));
        if let Some(at) = completed {
            out.push(json!({
                "at": at, "event": "task_finished", "task_id": id,
                "node_id": node, "assignee_id": assignee, "status": status,
                "source": "core_workflow_tasks", "comment": comment
            }));
        }
    }
    out
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/instances/{id}/history",
    tag = "Flow-Instance",
    params(("id" = String, Path, description = "实例 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_instance_history(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    with_scope!(state, txn_arc, |scope| {
        let head = sqlx::query(
            "SELECT COALESCE(status, '') AS status, started_at, completed_at, created_at, current_node_id \
             FROM public.core_workflow_instances WHERE id = $1 AND deleted_at IS NULL",
        )
        .bind(iid)
        .fetch_optional(&mut scope)
        .await;
        let head = match head {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "流程实例不存在"),
            Err(e) => {
                tracing::error!("get_instance_history 失败: {}", e);
                return fail(500, "查询实例历史失败");
            }
        };
        let rows = match sqlx::query(
            "SELECT id, node_id, assignee_id, COALESCE(status, '') AS status, created_at, completed_at, comment \
             FROM public.core_workflow_tasks WHERE instance_id = $1 AND deleted_at IS NULL",
        )
        .bind(iid)
        .fetch_all(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询实例任务历史失败: {}", e);
                return fail(500, "查询实例任务历史失败");
            }
        };
        let mut events: Vec<Value> = vec![json!({
            "at": head.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at").ok().flatten(),
            "event": "instance_created", "source": "core_workflow_instances",
            "status": head.try_get::<String, _>("status").ok().unwrap_or_default(),
            "node_id": head.try_get::<Option<String>, _>("current_node_id").ok().flatten(),
        })];
        if let Some(at) = head
            .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("started_at")
            .ok()
            .flatten()
        {
            events.push(json!({ "at": at, "event": "instance_started", "source": "core_workflow_instances" }));
        }
        events.extend(task_events(&rows));
        if let Some(at) = head
            .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("completed_at")
            .ok()
            .flatten()
        {
            events.push(json!({ "at": at, "event": "instance_completed", "source": "core_workflow_instances" }));
        }
        events.sort_by(|a, b| {
            let ka = a.get("at").and_then(|v| v.as_str()).unwrap_or("");
            let kb = b.get("at").and_then(|v| v.as_str()).unwrap_or("");
            ka.cmp(kb)
        });
        ok(json!({
            "instance_id": iid,
            "events": events,
            "note": "轨迹由 core_workflow_instances 与 core_workflow_tasks 派生，非独立审计表"
        }))
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/instances/{id}/logs",
    tag = "Flow-Instance",
    params(("id" = String, Path, description = "实例 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_instance_logs(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
    Query(q): Query<PageQuery>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let (limit, offset) = q.bounds();
    with_scope!(state, txn_arc, |scope| {
        match instance_status(&mut scope, iid).await {
            Ok(_) => {}
            Err(e) => return e,
        }
        let rows = sqlx::query(
            "SELECT id, node_id, assignee_id, COALESCE(status, '') AS status, created_at, completed_at, comment \
             FROM public.core_workflow_tasks WHERE instance_id = $1 AND deleted_at IS NULL",
        )
        .bind(iid)
        .fetch_all(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "实例任务列表查询失败，返回空列表");
            Vec::<sqlx::postgres::PgRow>::new()
        });
        let events = task_events(&rows);
        let total = i64::try_from(events.len()).unwrap_or(i64::MAX);
        // q.bounds() 已把 limit clamp 到 1..=500、offset 压到 >=0，这里只是补类型转换。
        let offset_usize = usize::try_from(offset).unwrap_or(0);
        let limit_usize = usize::try_from(limit).unwrap_or(500);
        let items: Vec<Value> = events
            .into_iter()
            .skip(offset_usize)
            .take(limit_usize)
            .collect();
        ok(
            json!({ "items": items, "total": total, "limit": limit, "offset": offset,
                   "note": "日志由任务表派生" }),
        )
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/instances/{id}/diagram",
    tag = "Flow-Instance",
    params(("id" = String, Path, description = "实例 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_instance_diagram(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    with_scope!(state, txn_arc, |scope| {
        let row = sqlx::query(
            "SELECT i.workflow_id, i.current_node_id, COALESCE(i.status, '') AS instance_status, w.definition \
             FROM public.core_workflow_instances i \
             LEFT JOIN public.core_workflows w ON w.id = i.workflow_id \
             WHERE i.id = $1 AND i.deleted_at IS NULL",
        )
        .bind(iid)
        .fetch_optional(&mut scope)
        .await;
        let row = match row {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "流程实例不存在"),
            Err(e) => {
                tracing::error!("get_instance_diagram 失败: {}", e);
                return fail(500, "查询流程图失败");
            }
        };
        let definition: Value = row
            .try_get::<Option<Value>, _>("definition")
            .ok()
            .flatten()
            .unwrap_or(Value::Null);
        if definition.is_null() {
            return fail(404, "实例未关联可用的流程定义");
        }
        ok(json!({
            "instance_id": iid,
            "workflow_id": row.try_get::<Option<Uuid>, _>("workflow_id").ok().flatten(),
            "status": row.try_get::<String, _>("instance_status").ok().unwrap_or_default(),
            "current_node_id": row.try_get::<Option<String>, _>("current_node_id").ok().flatten(),
            "definition": definition,
        }))
    })
}

// ===== K21 C 类：monitor 侧双路由复用别名（独立 utoipa 注解，函数体转发主实现） =====

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/instances/{id}/diagram",
    tag = "Flow-Monitor",
    params(("id" = String, Path, description = "实例 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn monitor_instance_diagram(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    get_instance_diagram(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Path(id),
    )
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/instances/{id}/history",
    tag = "Flow-Monitor",
    params(("id" = String, Path, description = "实例 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn monitor_instance_history(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    get_instance_history(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Path(id),
    )
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/instances/{id}/tasks",
    tag = "Flow-Monitor",
    params(("id" = String, Path, description = "实例 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn monitor_instance_tasks(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Query(q): Query<PageQuery>,
) -> Response {
    get_instance_tasks(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Path(id),
        Query(q),
    )
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/monitor/instances/{id}/variables",
    tag = "Flow-Monitor",
    params(("id" = String, Path, description = "实例 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn monitor_instance_variables(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    get_instance_variables(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Path(id),
    )
    .await
}
