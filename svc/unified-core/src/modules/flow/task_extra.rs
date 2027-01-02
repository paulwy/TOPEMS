//! Flow tasks 扩展动作：加签 / 会签 / 转派 / 转交 / 撤回 / 退回 / 跳转 / 任务表单
//! （2026-12-08）
//!
//! 对应前端 `apps/web/src/api/workflow/task.ts` 缺失的 9 个调用。
//! 设计原则：只做「当前引擎能表达的动作」——加签/会签就是在同节点追加待办任务，
//! 退回/跳转就是在新节点生成待办任务；不伪造流程引擎的节点流转。

use axum::response::{IntoResponse, Response};
use axum::{
    extract::{Path, State},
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

fn user_of(claims: &Claims) -> Option<Uuid> {
    Uuid::parse_str(&claims.sub).ok()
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
pub struct AddSignBody {
    pub assignees: Vec<String>,
    pub assignee_names: Option<Vec<String>>,
    pub comment: Option<String>,
    pub sign_type: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CounterSignBody {
    pub assignees: Vec<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReassignBody {
    pub assignee_id: String,
    pub assignee_name: Option<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TransferBody {
    pub transfer_to: String,
    pub transfer_to_name: Option<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct WithdrawBody {
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ReturnBody {
    pub target_node_id: Option<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct JumpBody {
    pub target_node_id: String,
    pub comment: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct FormBody {
    pub data: Option<Value>,
}

struct TaskCtx {
    instance_id: Uuid,
    /// `core_workflow_tasks.node_id` 是 character varying（节点业务 ID，如 `node_approve_1`），
    /// 不是 uuid；此前按 `Option<Uuid>` 解码会把每个节点的 node_id 解成 None，
    /// 导致加签/会签新任务的节点归属丢成 NULL。
    node_id: Option<String>,
    assignee_id: Option<Uuid>,
    status: String,
}

async fn load_task(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    task_id: Uuid,
) -> Result<TaskCtx, Response> {
    match sqlx::query(
        "SELECT instance_id, node_id, assignee_id, status FROM public.core_workflow_tasks WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(task_id)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(row)) => Ok(TaskCtx {
            instance_id: row.get("instance_id"),
            node_id: row
                .try_get::<Option<String>, _>("node_id")
                .ok()
                .flatten(),
            assignee_id: row.try_get("assignee_id").ok(),
            status: row.get("status"),
        }),
        Ok(None) => Err(fail(404, "任务不存在")),
        Err(e) => {
            tracing::error!("load_task 失败: {}", e);
            Err(fail(500, "查询任务失败"))
        }
    }
}

async fn spawn_task(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    instance_id: Uuid,
    node_id: Option<String>,
    assignee: Uuid,
    tenant: Option<Uuid>,
    priority: Option<i32>,
) -> Result<Uuid, sqlx::Error> {
    let row = sqlx::query(
        "INSERT INTO public.core_workflow_tasks (instance_id, node_id, assignee_id, status, priority, tenant_id) \
         VALUES ($1, $2, $3, 'pending', $4, $5) RETURNING id",
    )
    .bind(instance_id)
    .bind(node_id.as_deref())
    .bind(assignee)
    .bind(priority.unwrap_or(1))
    .bind(tenant)
    .fetch_one(&mut *scope)
    .await?;
    Ok(row.get("id"))
}

fn parse_assignees(raw: &[String]) -> Vec<Uuid> {
    raw.iter()
        .filter_map(|s| Uuid::parse_str(s.trim()).ok())
        .collect()
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = AddSignBody,
    path = "/api/core/flow/tasks/{id}/add-sign",
    tag = "Flow-Task",
    params(("id" = String, Path, description = "任务 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn add_sign(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<AddSignBody>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let assignees = parse_assignees(&body.assignees);
    if assignees.is_empty() {
        return fail(400, "assignees 不能为空");
    }
    let tenant = claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok());
    let sign_type = body.sign_type.as_deref().unwrap_or("after");
    if sign_type != "before" && sign_type != "after" {
        return fail(400, "sign_type 只能是 before 或 after");
    }
    with_scope!(state, txn_arc, |scope| {
        let task = match load_task(&mut scope, tid).await {
            Ok(t) => t,
            Err(e) => return e,
        };
        if task.status == "approved" || task.status == "completed" || task.status == "rejected" {
            return fail(409, "任务已结束，不能加签");
        }
        let mut created: Vec<Uuid> = Vec::new();
        for user in assignees {
            match spawn_task(
                &mut scope,
                task.instance_id,
                task.node_id.clone(),
                user,
                tenant,
                None,
            )
            .await
            {
                Ok(new_id) => created.push(new_id),
                Err(e) => {
                    tracing::error!("add_sign 创建任务失败: {}", e);
                    return fail(500, "加签失败");
                }
            }
        }
        // 加签后原任务保留 pending 由原处理人继续；sign_type 记录在备注里供审计阅读。
        let note = format!(
            "加签({sign_type}) {} 人{}",
            created.len(),
            body.comment
                .as_deref()
                .map(|c| format!("：{c}"))
                .unwrap_or_default()
        );
        if let Err(e) = sqlx::query(
            "UPDATE public.core_workflow_tasks SET comment = COALESCE(comment || ' | ', '') || $2, updated_at = now() WHERE id = $1",
        )
        .bind(tid)
        .bind(&note)
        .execute(&mut scope)
        .await
        {
            tracing::error!(error = %e, "加签备注写入失败");
            return fail(500, "加签备注写入失败");
        }
        ok(json!({ "created_task_ids": created, "sign_type": sign_type }))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = CounterSignBody,
    path = "/api/core/flow/tasks/{id}/counter-sign",
    tag = "Flow-Task",
    params(("id" = String, Path, description = "任务 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn counter_sign(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<CounterSignBody>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let assignees = parse_assignees(&body.assignees);
    if assignees.is_empty() {
        return fail(400, "assignees 不能为空");
    }
    let tenant = claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok());
    with_scope!(state, txn_arc, |scope| {
        let task = match load_task(&mut scope, tid).await {
            Ok(t) => t,
            Err(e) => return e,
        };
        if task.status == "approved" || task.status == "completed" || task.status == "rejected" {
            return fail(409, "任务已结束，不能会签");
        }
        let mut created: Vec<Uuid> = Vec::new();
        for user in assignees {
            match spawn_task(
                &mut scope,
                task.instance_id,
                task.node_id.clone(),
                user,
                tenant,
                None,
            )
            .await
            {
                Ok(new_id) => created.push(new_id),
                Err(e) => {
                    tracing::error!("counter_sign 创建任务失败: {}", e);
                    return fail(500, "会签失败");
                }
            }
        }
        let note = format!(
            "会签 {} 人{}",
            created.len(),
            body.comment
                .as_deref()
                .map(|c| format!("：{c}"))
                .unwrap_or_default()
        );
        if let Err(e) = sqlx::query(
            "UPDATE public.core_workflow_tasks SET comment = COALESCE(comment || ' | ', '') || $2, updated_at = now() WHERE id = $1",
        )
        .bind(tid)
        .bind(&note)
        .execute(&mut scope)
        .await
        {
            tracing::error!(error = %e, "会签备注写入失败");
            return fail(500, "会签备注写入失败");
        }
        ok(json!({ "created_task_ids": created }))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = ReassignBody,
    path = "/api/core/flow/tasks/{id}/reassign",
    tag = "Flow-Task",
    params(("id" = String, Path, description = "任务 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn reassign(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<ReassignBody>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let assignee = match parse_id(&body.assignee_id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let _claims = claims;
    with_scope!(state, txn_arc, |scope| {
        let task = match load_task(&mut scope, tid).await {
            Ok(t) => t,
            Err(e) => return e,
        };
        if task.status == "approved" || task.status == "completed" || task.status == "rejected" {
            return fail(409, "任务已结束，不能转派");
        }
        let note = format!(
            "转派给 {}{}",
            body.assignee_name.as_deref().unwrap_or(&body.assignee_id),
            body.comment
                .as_deref()
                .map(|c| format!("：{c}"))
                .unwrap_or_default()
        );
        match sqlx::query(
            "UPDATE public.core_workflow_tasks SET assignee_id = $2, status = 'pending', claimed_at = NULL, \
                    comment = COALESCE(comment || ' | ', '') || $3, updated_at = now() WHERE id = $1",
        )
        .bind(tid)
        .bind(assignee)
        .bind(&note)
        .execute(&mut scope)
        .await
        {
            Ok(_) => ok(json!({ "assignee_id": assignee, "status": "pending" })),
            Err(e) => {
                tracing::error!("reassign 失败: {}", e);
                fail(500, "转派失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = TransferBody,
    path = "/api/core/flow/tasks/{id}/transfer",
    tag = "Flow-Task",
    params(("id" = String, Path, description = "任务 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn transfer(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<TransferBody>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let target = match parse_id(&body.transfer_to) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let _claims = claims;
    with_scope!(state, txn_arc, |scope| {
        let task = match load_task(&mut scope, tid).await {
            Ok(t) => t,
            Err(e) => return e,
        };
        if task.status == "approved" || task.status == "completed" || task.status == "rejected" {
            return fail(409, "任务已结束，不能转交");
        }
        let note = format!(
            "转交给 {}{}",
            body.transfer_to_name
                .as_deref()
                .unwrap_or(&body.transfer_to),
            body.comment
                .as_deref()
                .map(|c| format!("：{c}"))
                .unwrap_or_default()
        );
        match sqlx::query(
            "UPDATE public.core_workflow_tasks SET assignee_id = $2, status = 'pending', claimed_at = NULL, \
                    comment = COALESCE(comment || ' | ', '') || $3, updated_at = now() WHERE id = $1",
        )
        .bind(tid)
        .bind(target)
        .bind(&note)
        .execute(&mut scope)
        .await
        {
            Ok(_) => ok(json!({ "assignee_id": target, "status": "pending" })),
            Err(e) => {
                tracing::error!("transfer 失败: {}", e);
                fail(500, "转交失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = WithdrawBody,
    path = "/api/core/flow/tasks/{id}/withdraw",
    tag = "Flow-Task",
    params(("id" = String, Path, description = "任务 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn withdraw(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<WithdrawBody>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let me = user_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let task = match load_task(&mut scope, tid).await {
            Ok(t) => t,
            Err(e) => return e,
        };
        if task.status != "pending" && task.status != "claimed" {
            return fail(409, "只有待处理/已领取的任务可以撤回");
        }
        let note = format!(
            "撤回{}",
            body.reason
                .as_deref()
                .map(|r| format!("：{r}"))
                .unwrap_or_default()
        );
        // 现有状态机没有 withdrawn，撤回语义上用 rejected（不再需要本人处理）表达，
        // 备注里保留「撤回」与操作人，便于审计区分。
        let operator_note = match me {
            Some(uid) => format!("{note} by {uid}"),
            None => note,
        };
        match sqlx::query(
            "UPDATE public.core_workflow_tasks SET status = 'rejected', completed_at = now(), \
                    comment = COALESCE(comment || ' | ', '') || $2, updated_at = now() WHERE id = $1",
        )
        .bind(tid)
        .bind(&operator_note)
        .execute(&mut scope)
        .await
        {
            Ok(_) => ok(json!({ "status": "rejected", "withdrawn": true })),
            Err(e) => {
                tracing::error!("withdraw 失败: {}", e);
                fail(500, "撤回失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = ReturnBody,
    path = "/api/core/flow/tasks/{id}/return",
    tag = "Flow-Task",
    params(("id" = String, Path, description = "任务 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn return_task(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<ReturnBody>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok());
    // target_node_id 是节点业务 ID（`core_workflow_tasks.node_id` 为 varchar），不是 uuid；
    // 此前按 Uuid 解析，任何正常节点 ID 都解不出来，退回接口恒返回 409。
    let target = body
        .target_node_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    with_scope!(state, txn_arc, |scope| {
        let task = match load_task(&mut scope, tid).await {
            Ok(t) => t,
            Err(e) => return e,
        };
        if task.status != "pending" && task.status != "claimed" {
            return fail(409, "只有待处理/已领取的任务可以退回");
        }
        // 未显式指定目标节点时，退回「本流程实例里最近一个已完成任务的节点」。
        let node = match target {
            Some(n) => Some(n),
            None => {
                let row = sqlx::query(
                    "SELECT node_id FROM public.core_workflow_tasks \
                     WHERE instance_id = $1 AND id <> $2 AND node_id IS NOT NULL \
                       AND status IN ('approved','completed') \
                     ORDER BY completed_at DESC NULLS LAST LIMIT 1",
                )
                .bind(task.instance_id)
                .bind(tid)
                .fetch_optional(&mut scope)
                .await;
                match row {
                    Ok(Some(r)) => r.try_get::<Option<String>, _>("node_id").ok().flatten(),
                    _ => None,
                }
            }
        };
        let Some(node) = node else {
            return fail(
                409,
                "找不到可退回的上一步节点，请在请求中指定 target_node_id",
            );
        };
        let assignee = match task.assignee_id {
            Some(a) => a,
            None => return fail(409, "任务没有处理人，无法退回"),
        };
        let note = format!(
            "退回{}",
            body.comment
                .as_deref()
                .map(|c| format!("：{c}"))
                .unwrap_or_default()
        );
        if let Err(e) = sqlx::query(
            "UPDATE public.core_workflow_tasks SET status = 'rejected', completed_at = now(), \
                    comment = COALESCE(comment || ' | ', '') || $2, updated_at = now() WHERE id = $1",
        )
        .bind(tid)
        .bind(&note)
        .execute(&mut scope)
        .await
        {
            tracing::error!(error = %e, "退回任务状态更新失败");
            return fail(500, "退回任务状态更新失败");
        }
        match spawn_task(
            &mut scope,
            task.instance_id,
            Some(node.clone()),
            assignee,
            tenant,
            None,
        )
        .await
        {
            Ok(new_id) => ok(json!({ "returned_to_node": node, "created_task_id": new_id })),
            Err(e) => {
                tracing::error!("return_task 创建退回任务失败: {}", e);
                fail(500, "退回失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = JumpBody,
    path = "/api/core/flow/tasks/{id}/jump",
    tag = "Flow-Task",
    params(("id" = String, Path, description = "任务 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn jump(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<JumpBody>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    // 与退回同理：target_node_id 是节点业务 ID（varchar），不是 uuid。
    let node = body.target_node_id.trim().to_string();
    if node.is_empty() {
        return fail(400, "target_node_id 不能为空");
    }
    let tenant = claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok());
    with_scope!(state, txn_arc, |scope| {
        let task = match load_task(&mut scope, tid).await {
            Ok(t) => t,
            Err(e) => return e,
        };
        if task.status != "pending" && task.status != "claimed" {
            return fail(409, "只有待处理/已领取的任务可以跳转");
        }
        let assignee = match task.assignee_id {
            Some(a) => a,
            None => return fail(409, "任务没有处理人，无法跳转"),
        };
        let note = format!(
            "跳转到节点 {node}{}",
            body.comment
                .as_deref()
                .map(|c| format!("：{c}"))
                .unwrap_or_default()
        );
        if let Err(e) = sqlx::query(
            "UPDATE public.core_workflow_tasks SET status = 'completed', completed_at = now(), \
                    comment = COALESCE(comment || ' | ', '') || $2, updated_at = now() WHERE id = $1",
        )
        .bind(tid)
        .bind(&note)
        .execute(&mut scope)
        .await
        {
            tracing::error!(error = %e, "跳转任务状态更新失败");
            return fail(500, "跳转任务状态更新失败");
        }
        match spawn_task(
            &mut scope,
            task.instance_id,
            Some(node.clone()),
            assignee,
            tenant,
            None,
        )
        .await
        {
            Ok(new_id) => ok(json!({ "jumped_to_node": node, "created_task_id": new_id })),
            Err(e) => {
                tracing::error!("jump 创建任务失败: {}", e);
                fail(500, "跳转失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/tasks/{id}/form",
    tag = "Flow-Task",
    params(("id" = String, Path, description = "任务 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn task_form(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    with_scope!(state, txn_arc, |scope| {
        let task = match load_task(&mut scope, tid).await {
            Ok(t) => t,
            Err(e) => return e,
        };
        // 优先取绑定到本任务的行，其次取该流程实例最近的一条表单实例。
        let row = sqlx::query(
            "SELECT fi.id, fi.form_definition_id, fi.form_definition_name, fi.data, fd.fields \
             FROM public.core_form_instances fi \
             LEFT JOIN public.core_form_definitions fd ON fd.id = fi.form_definition_id \
             WHERE fi.deleted_at IS NULL AND fi.workflow_instance_id = $1 \
             ORDER BY (fi.workflow_task_id = $2) DESC, fi.created_at DESC LIMIT 1",
        )
        .bind(task.instance_id)
        .bind(tid)
        .fetch_optional(&mut scope)
        .await;
        match row {
            Ok(Some(r)) => ok(json!({
                "form_instance_id": r.get::<Uuid, _>("id"),
                "form_definition_id": r.get::<Uuid, _>("form_definition_id"),
                "form_definition_name": r.get::<Option<String>, _>("form_definition_name"),
                "data": r.get::<Value, _>("data"),
                "fields": r.get::<Option<Value>, _>("fields"),
            })),
            Ok(None) => fail(404, "该任务没有关联表单"),
            Err(e) => {
                tracing::error!("task_form 失败: {}", e);
                fail(500, "查询任务表单失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = FormBody,
    path = "/api/core/flow/tasks/{id}/form",
    tag = "Flow-Task",
    params(("id" = String, Path, description = "任务 ID")),
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn save_task_form(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<FormBody>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let me = user_of(&claims);
    let data = body.data.clone().unwrap_or_else(|| json!({}));
    with_scope!(state, txn_arc, |scope| {
        let task = match load_task(&mut scope, tid).await {
            Ok(t) => t,
            Err(e) => return e,
        };
        let fi = sqlx::query(
            "SELECT id FROM public.core_form_instances \
             WHERE deleted_at IS NULL AND workflow_instance_id = $1 \
             ORDER BY (workflow_task_id = $2) DESC, created_at DESC LIMIT 1",
        )
        .bind(task.instance_id)
        .bind(tid)
        .fetch_optional(&mut scope)
        .await;
        let Some(fi) = (match fi {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("save_task_form 查询失败: {}", e);
                return fail(500, "查询任务表单失败");
            }
        }) else {
            return fail(404, "该任务没有关联表单");
        };
        let instance_id: Uuid = fi.get("id");
        let res = sqlx::query(
            "UPDATE public.core_form_instances SET data = $2, workflow_task_id = COALESCE(workflow_task_id, $3), updated_at = now() \
             WHERE id = $1",
        )
        .bind(instance_id)
        .bind(&data)
        .bind(tid)
        .execute(&mut scope)
        .await;
        match res {
            Ok(_) => {
                if let Err(e) = sqlx::query(
                    "INSERT INTO public.core_form_instance_history (instance_id, action, snapshot, operator) \
                     VALUES ($1, 'task_save', $2, $3)",
                )
                .bind(instance_id)
                .bind(&data)
                .bind(me)
                .execute(&mut scope)
                .await
                {
                    tracing::error!(error = %e, "任务表单历史写入失败");
                    return fail(500, "任务表单历史写入失败");
                }
                ok(json!({ "form_instance_id": instance_id, "data": data }))
            }
            Err(e) => {
                tracing::error!("save_task_form 失败: {}", e);
                fail(500, "保存任务表单失败")
            }
        }
    })
}
