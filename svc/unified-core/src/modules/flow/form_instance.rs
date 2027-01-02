//! Flow form-instances：表单实例 CRUD / 数据读写 / 草稿 / 提交 / 历史 / 我的表单
//! （2026-12-08）
//!
//! 对应前端 `apps/web/src/api/workflow/form.ts` 的 form-instances 相关调用。
//! 表结构见 `database/migrations/20261208150000_flow_form_instances.sql`。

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

fn tenant_of(claims: &Claims) -> Option<Uuid> {
    claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
}

fn user_of(claims: &Claims) -> Option<Uuid> {
    Uuid::parse_str(&claims.sub).ok()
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

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub form_definition_id: Option<String>,
    pub workflow_instance_id: Option<String>,
    pub mine: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct ExportInstanceQuery {
    pub format: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = FormInstanceCreateBody)]
pub struct CreateBody {
    pub form_definition_id: String,
    pub workflow_instance_id: Option<String>,
    pub workflow_task_id: Option<String>,
    pub data: Option<Value>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = FormInstanceUpdateBody)]
pub struct UpdateBody {
    pub data: Option<Value>,
    pub status: Option<String>,
    pub workflow_task_id: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = FormInstanceDataBody)]
pub struct DataBody {
    pub data: Option<Value>,
}

fn instance_row(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": row.get::<Uuid, _>("id"),
        "form_definition_id": row.get::<Uuid, _>("form_definition_id"),
        "form_definition_name": row.get::<Option<String>, _>("form_definition_name"),
        "workflow_instance_id": row.get::<Option<Uuid>, _>("workflow_instance_id"),
        "workflow_task_id": row.get::<Option<Uuid>, _>("workflow_task_id"),
        "status": row.get::<String, _>("status"),
        "data": row.get::<Value, _>("data"),
        "submitted_by": row.get::<Option<Uuid>, _>("submitted_by"),
        "submitted_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("submitted_at"),
        "created_by": row.get::<Option<Uuid>, _>("created_by"),
        "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
        "updated_at": row.get::<chrono::DateTime<chrono::Utc>, _>("updated_at"),
    })
}

async fn write_history(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    instance_id: Uuid,
    action: &str,
    status_before: Option<&str>,
    status_after: Option<&str>,
    snapshot: &Value,
    operator: Option<Uuid>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO public.core_form_instance_history (instance_id, action, status_before, status_after, snapshot, operator) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(instance_id)
    .bind(action)
    .bind(status_before)
    .bind(status_after)
    .bind(snapshot)
    .bind(operator)
    .execute(&mut *scope)
    .await
    .map(|_| ())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-instances",
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn list_instances(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ListQuery>,
) -> Response {
    let tenant = tenant_of(&claims);
    let me = user_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let page = params.page.unwrap_or(1).max(1);
        let page_size = params.page_size.unwrap_or(20).clamp(1, 200);
        let offset = (page - 1) * page_size;
        let mine = params.mine.unwrap_or(false);
        let rows = sqlx::query(
            "SELECT id, form_definition_id, form_definition_name, workflow_instance_id, workflow_task_id, \
                    status, data, submitted_by, submitted_at, created_by, created_at, updated_at \
             FROM public.core_form_instances WHERE deleted_at IS NULL \
               AND (tenant_id = $1 OR ($1::uuid IS NULL AND tenant_id IS NULL)) \
               AND ($2::text IS NULL OR status = $2) \
               AND ($3::uuid IS NULL OR form_definition_id = $3) \
               AND ($4::uuid IS NULL OR workflow_instance_id = $4) \
               AND (NOT $5::boolean OR created_by = $6) \
             ORDER BY created_at DESC LIMIT $7 OFFSET $8",
        )
        .bind(tenant)
        .bind(params.status.as_deref())
        .bind(params.form_definition_id.as_deref().and_then(|s| Uuid::parse_str(s).ok()))
        .bind(params.workflow_instance_id.as_deref().and_then(|s| Uuid::parse_str(s).ok()))
        .bind(mine)
        .bind(me)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await;
        let total: i64 = match sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_form_instances WHERE deleted_at IS NULL \
               AND (tenant_id = $1 OR ($1::uuid IS NULL AND tenant_id IS NULL)) \
               AND ($2::text IS NULL OR status = $2) \
               AND ($3::uuid IS NULL OR form_definition_id = $3) \
               AND ($4::uuid IS NULL OR workflow_instance_id = $4) \
               AND (NOT $5::boolean OR created_by = $6)",
        )
        .bind(tenant)
        .bind(params.status.as_deref())
        .bind(
            params
                .form_definition_id
                .as_deref()
                .and_then(|s| Uuid::parse_str(s).ok()),
        )
        .bind(
            params
                .workflow_instance_id
                .as_deref()
                .and_then(|s| Uuid::parse_str(s).ok()),
        )
        .bind(mine)
        .bind(me)
        .fetch_one(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询表单实例总数失败: {}", e);
                return fail(500, "查询表单实例总数失败");
            }
        };
        match rows {
            Ok(rows) => ok(json!({
                "items": rows.iter().map(instance_row).collect::<Vec<_>>(),
                "total": total,
                "page": page,
                "page_size": page_size,
            })),
            Err(e) => {
                tracing::error!("list_instances 失败: {}", e);
                fail(500, "查询表单实例失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = CreateBody,
    path = "/api/core/flow/form-instances",
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn create_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateBody>,
) -> Response {
    let fid = match parse_id(&body.form_definition_id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    let me = user_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let def = match sqlx::query(
            "SELECT name FROM public.core_form_definitions WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(fid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "表单定义不存在"),
            Err(e) => {
                tracing::error!("create_instance 查询定义失败: {}", e);
                return fail(500, "查询表单定义失败");
            }
        };
        let def_name: String = def.get("name");
        let wf_id = body
            .workflow_instance_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok());
        let task_id = body
            .workflow_task_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok());
        let data = body.data.clone().unwrap_or_else(|| json!({}));
        let status = body.status.as_deref().unwrap_or("draft");
        match sqlx::query(
            "INSERT INTO public.core_form_instances \
             (tenant_id, form_definition_id, form_definition_name, workflow_instance_id, workflow_task_id, status, data, created_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
             RETURNING id, form_definition_id, form_definition_name, workflow_instance_id, workflow_task_id, \
                       status, data, submitted_by, submitted_at, created_by, created_at, updated_at",
        )
        .bind(tenant)
        .bind(fid)
        .bind(&def_name)
        .bind(wf_id)
        .bind(task_id)
        .bind(status)
        .bind(&data)
        .bind(me)
        .fetch_one(&mut scope)
        .await
        {
            Ok(row) => ok(instance_row(&row)),
            Err(e) => {
                tracing::error!("create_instance 失败: {}", e);
                fail(500, "创建表单实例失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-instances/{id}",
    params(("id" = String, Path, description = "表单实例 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        match sqlx::query(
            "SELECT id, form_definition_id, form_definition_name, workflow_instance_id, workflow_task_id, \
                    status, data, submitted_by, submitted_at, created_by, created_at, updated_at \
             FROM public.core_form_instances WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(iid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(instance_row(&row)),
            Ok(None) => fail(404, "表单实例不存在"),
            Err(e) => {
                tracing::error!("get_instance 失败: {}", e);
                fail(500, "查询表单实例失败")
            }
        }
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = UpdateBody,
    path = "/api/core/flow/form-instances/{id}",
    params(("id" = String, Path, description = "表单实例 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn update_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<UpdateBody>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    let me = user_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let prev = match sqlx::query(
            "SELECT status, data FROM public.core_form_instances WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(iid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "表单实例不存在"),
            Err(e) => {
                tracing::error!("update_instance 查询失败: {}", e);
                return fail(500, "查询表单实例失败");
            }
        };
        let status_before: String = prev.get("status");
        let task_id = body
            .workflow_task_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok());
        let row = match sqlx::query(
            "UPDATE public.core_form_instances SET data = COALESCE($3, data), status = COALESCE($4, status), \
                    workflow_task_id = COALESCE($5, workflow_task_id), updated_at = now() \
             WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL)) \
             RETURNING id, form_definition_id, form_definition_name, workflow_instance_id, workflow_task_id, \
                       status, data, submitted_by, submitted_at, created_by, created_at, updated_at",
        )
        .bind(iid)
        .bind(tenant)
        .bind(body.data.as_ref())
        .bind(body.status.as_deref())
        .bind(task_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "表单实例不存在"),
            Err(e) => {
                tracing::error!("update_instance 失败: {}", e);
                return fail(500, "更新表单实例失败");
            }
        };
        let status_after: String = row.get("status");
        let snapshot: Value = row.get("data");
        if body.data.is_some() || status_before != status_after {
            if let Err(e) = write_history(
                &mut scope,
                iid,
                "update",
                Some(&status_before),
                Some(&status_after),
                &snapshot,
                me,
            )
            .await
            {
                tracing::error!("update_instance 历史写入失败: {}", e);
                return fail(500, "写入表单实例历史失败");
            }
        }
        ok(instance_row(&row))
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/form-instances/{id}",
    params(("id" = String, Path, description = "表单实例 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn delete_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let res = sqlx::query(
            "UPDATE public.core_form_instances SET deleted_at = now(), updated_at = now() \
             WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(iid)
        .bind(tenant)
        .execute(&mut scope)
        .await;
        match res {
            Ok(r) if r.rows_affected() > 0 => ok(json!({ "deleted": true })),
            Ok(_) => fail(404, "表单实例不存在"),
            Err(e) => {
                tracing::error!("delete_instance 失败: {}", e);
                fail(500, "删除表单实例失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-instances/form-definition/{form_definition_id}",
    params(("form_definition_id" = String, Path, description = "表单定义 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn instances_by_definition(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(form_definition_id): Path<String>,
    Query(params): Query<ListQuery>,
) -> Response {
    let fid = match parse_id(&form_definition_id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let page = params.page.unwrap_or(1).max(1);
        let page_size = params.page_size.unwrap_or(20).clamp(1, 200);
        let offset = (page - 1) * page_size;
        let rows = sqlx::query(
            "SELECT id, form_definition_id, form_definition_name, workflow_instance_id, workflow_task_id, \
                    status, data, submitted_by, submitted_at, created_by, created_at, updated_at \
             FROM public.core_form_instances WHERE form_definition_id = $2 AND deleted_at IS NULL \
               AND (tenant_id = $1 OR ($1::uuid IS NULL AND tenant_id IS NULL)) \
               AND ($3::text IS NULL OR status = $3) \
             ORDER BY created_at DESC LIMIT $4 OFFSET $5",
        )
        .bind(tenant)
        .bind(fid)
        .bind(params.status.as_deref())
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await;
        match rows {
            Ok(rows) => ok(json!({
                "items": rows.iter().map(instance_row).collect::<Vec<_>>(),
                "total": rows.len(),
                "page": page,
                "page_size": page_size,
            })),
            Err(e) => {
                tracing::error!("instances_by_definition 失败: {}", e);
                fail(500, "查询表单实例失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-instances/workflow-instance/{workflow_instance_id}",
    params(("workflow_instance_id" = String, Path, description = "流程实例 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn instances_by_workflow(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(workflow_instance_id): Path<String>,
) -> Response {
    let wid = match parse_id(&workflow_instance_id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        match sqlx::query(
            "SELECT id, form_definition_id, form_definition_name, workflow_instance_id, workflow_task_id, \
                    status, data, submitted_by, submitted_at, created_by, created_at, updated_at \
             FROM public.core_form_instances WHERE workflow_instance_id = $2 AND deleted_at IS NULL \
               AND (tenant_id = $1 OR ($1::uuid IS NULL AND tenant_id IS NULL)) \
             ORDER BY created_at DESC",
        )
        .bind(tenant)
        .bind(wid)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => ok(json!({ "items": rows.iter().map(instance_row).collect::<Vec<_>>(), "total": rows.len() })),
            Err(e) => {
                tracing::error!("instances_by_workflow 失败: {}", e);
                fail(500, "查询流程表单失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-instances/my",
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn my_instances(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ListQuery>,
) -> Response {
    let tenant = tenant_of(&claims);
    let me = user_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let page = params.page.unwrap_or(1).max(1);
        let page_size = params.page_size.unwrap_or(20).clamp(1, 200);
        let offset = (page - 1) * page_size;
        match sqlx::query(
            "SELECT id, form_definition_id, form_definition_name, workflow_instance_id, workflow_task_id, \
                    status, data, submitted_by, submitted_at, created_by, created_at, updated_at \
             FROM public.core_form_instances WHERE created_by = $2 AND deleted_at IS NULL \
               AND (tenant_id = $1 OR ($1::uuid IS NULL AND tenant_id IS NULL)) \
             ORDER BY created_at DESC LIMIT $3 OFFSET $4",
        )
        .bind(tenant)
        .bind(me)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => ok(json!({ "items": rows.iter().map(instance_row).collect::<Vec<_>>(), "total": rows.len(), "page": page, "page_size": page_size })),
            Err(e) => {
                tracing::error!("my_instances 失败: {}", e);
                fail(500, "查询我的表单失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-instances/my/drafts",
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn my_drafts(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ListQuery>,
) -> Response {
    let tenant = tenant_of(&claims);
    let me = user_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let page = params.page.unwrap_or(1).max(1);
        let page_size = params.page_size.unwrap_or(20).clamp(1, 200);
        let offset = (page - 1) * page_size;
        match sqlx::query(
            "SELECT id, form_definition_id, form_definition_name, workflow_instance_id, workflow_task_id, \
                    status, data, submitted_by, submitted_at, created_by, created_at, updated_at \
             FROM public.core_form_instances WHERE created_by = $2 AND status = 'draft' AND deleted_at IS NULL \
               AND (tenant_id = $1 OR ($1::uuid IS NULL AND tenant_id IS NULL)) \
             ORDER BY updated_at DESC LIMIT $3 OFFSET $4",
        )
        .bind(tenant)
        .bind(me)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => ok(json!({ "items": rows.iter().map(instance_row).collect::<Vec<_>>(), "total": rows.len(), "page": page, "page_size": page_size })),
            Err(e) => {
                tracing::error!("my_drafts 失败: {}", e);
                fail(500, "查询我的草稿失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-instances/{id}/data",
    params(("id" = String, Path, description = "表单实例 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_instance_data(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        match sqlx::query_scalar::<_, Value>(
            "SELECT data FROM public.core_form_instances WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(iid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(data)) => ok(json!({ "data": data })),
            Ok(None) => fail(404, "表单实例不存在"),
            Err(e) => {
                tracing::error!("get_instance_data 失败: {}", e);
                fail(500, "查询表单数据失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:instance:read"])),
    path = "/api/core/flow/form-instances/{id}/export",
    params(
        ("id" = String, Path, description = "表单实例 ID"),
        ("format" = Option<String>, Query, description = "导出格式：json（默认）/pdf")
    ),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn export_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Query(query): Query<ExportInstanceQuery>,
) -> Response {
    match query.format.as_deref().unwrap_or("json") {
        "json" | "JSON" => {}
        "pdf" | "PDF" => return fail(501, "表单实例 PDF 导出尚未实现"),
        _ => return fail(400, "不支持的导出格式"),
    }

    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        match sqlx::query(
            "SELECT id, form_definition_id, form_definition_name, workflow_instance_id, workflow_task_id, \
                    status, data, submitted_by, submitted_at, created_by, created_at, updated_at \
             FROM public.core_form_instances WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(iid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(json!({
                "format": "json",
                "instance": instance_row(&row),
            })),
            Ok(None) => fail(404, "表单实例不存在"),
            Err(e) => {
                tracing::error!("export_instance 失败: {}", e);
                fail(500, "导出表单实例失败")
            }
        }
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = DataBody,
    path = "/api/core/flow/form-instances/{id}/data",
    params(("id" = String, Path, description = "表单实例 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn put_instance_data(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<DataBody>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    let me = user_of(&claims);
    let data = body.data.clone().unwrap_or_else(|| json!({}));
    with_scope!(state, txn_arc, |scope| {
        let res = sqlx::query(
            "UPDATE public.core_form_instances SET data = $3, updated_at = now() \
             WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(iid)
        .bind(tenant)
        .bind(&data)
        .execute(&mut scope)
        .await;
        match res {
            Ok(r) if r.rows_affected() > 0 => {
                if let Err(e) =
                    write_history(&mut scope, iid, "save_data", None, None, &data, me).await
                {
                    tracing::error!("put_instance_data 历史写入失败: {}", e);
                    return fail(500, "写入表单实例历史失败");
                }
                ok(json!({ "data": data }))
            }
            Ok(_) => fail(404, "表单实例不存在"),
            Err(e) => {
                tracing::error!("put_instance_data 失败: {}", e);
                fail(500, "保存表单数据失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = DataBody,
    path = "/api/core/flow/form-instances/{id}/draft",
    params(("id" = String, Path, description = "表单实例 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn save_draft(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<DataBody>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    let me = user_of(&claims);
    let data = body.data.clone().unwrap_or_else(|| json!({}));
    with_scope!(state, txn_arc, |scope| {
        let prev = match sqlx::query(
            "SELECT status FROM public.core_form_instances WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(iid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "表单实例不存在"),
            Err(e) => {
                tracing::error!("save_draft 查询失败: {}", e);
                return fail(500, "查询表单实例失败");
            }
        };
        let status_before: String = prev.get("status");
        if status_before == "submitted" || status_before == "completed" {
            return fail(409, "已提交的表单不能改回草稿");
        }
        match sqlx::query(
            "UPDATE public.core_form_instances SET data = $3, status = 'draft', updated_at = now() \
             WHERE id = $1 RETURNING id, form_definition_id, form_definition_name, workflow_instance_id, workflow_task_id, \
                       status, data, submitted_by, submitted_at, created_by, created_at, updated_at",
        )
        .bind(iid)
        .bind(tenant)
        .bind(&data)
        .fetch_one(&mut scope)
        .await
        {
            Ok(row) => {
                if let Err(e) = write_history(&mut scope, iid, "save_draft", Some(&status_before), Some("draft"), &data, me).await
                {
                    tracing::error!("save_draft 历史写入失败: {}", e);
                    return fail(500, "写入表单实例历史失败");
                }
                ok(instance_row(&row))
            }
            Err(e) => {
                tracing::error!("save_draft 失败: {}", e);
                fail(500, "保存草稿失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-instances/{id}/history",
    params(("id" = String, Path, description = "表单实例 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn instance_history(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let owned: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_form_instances WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(iid)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "表单实例归属查询失败，按 0 降级");
            0
        });
        if owned == 0 {
            return fail(404, "表单实例不存在");
        }
        match sqlx::query(
            "SELECT id, action, status_before, status_after, snapshot, operator, created_at \
             FROM public.core_form_instance_history WHERE instance_id = $1 ORDER BY created_at DESC LIMIT 100",
        )
        .bind(iid)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => {
                let items: Vec<Value> = rows
                    .iter()
                    .map(|row| json!({
                        "id": row.get::<Uuid, _>("id"),
                        "action": row.get::<String, _>("action"),
                        "status_before": row.get::<Option<String>, _>("status_before"),
                        "status_after": row.get::<Option<String>, _>("status_after"),
                        "snapshot": row.get::<Option<Value>, _>("snapshot"),
                        "operator": row.get::<Option<Uuid>, _>("operator"),
                        "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
                    }))
                    .collect();
                ok(json!({ "items": items, "total": items.len() }))
            }
            Err(e) => {
                tracing::error!("instance_history 失败: {}", e);
                fail(500, "查询表单历史失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = DataBody,
    path = "/api/core/flow/form-instances/{id}/submit",
    params(("id" = String, Path, description = "表单实例 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn submit_instance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<DataBody>,
) -> Response {
    let iid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    let me = user_of(&claims);
    let data = body.data.clone();
    with_scope!(state, txn_arc, |scope| {
        let prev = match sqlx::query(
            "SELECT status, data FROM public.core_form_instances WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(iid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "表单实例不存在"),
            Err(e) => {
                tracing::error!("submit_instance 查询失败: {}", e);
                return fail(500, "查询表单实例失败");
            }
        };
        let status_before: String = prev.get("status");
        if status_before == "submitted" || status_before == "completed" {
            return fail(409, "该表单已提交");
        }
        let payload = data.clone().unwrap_or_else(|| prev.get("data"));
        match sqlx::query(
            "UPDATE public.core_form_instances SET data = $3, status = 'submitted', submitted_by = $4, submitted_at = now(), updated_at = now() \
             WHERE id = $1 RETURNING id, form_definition_id, form_definition_name, workflow_instance_id, workflow_task_id, \
                       status, data, submitted_by, submitted_at, created_by, created_at, updated_at",
        )
        .bind(iid)
        .bind(tenant)
        .bind(&payload)
        .bind(me)
        .fetch_one(&mut scope)
        .await
        {
            Ok(row) => {
                if let Err(e) = write_history(&mut scope, iid, "submit", Some(&status_before), Some("submitted"), &payload, me).await
                {
                    tracing::error!("submit_instance 历史写入失败: {}", e);
                    return fail(500, "写入表单实例历史失败");
                }
                ok(instance_row(&row))
            }
            Err(e) => {
                tracing::error!("submit_instance 失败: {}", e);
                fail(500, "提交表单失败")
            }
        }
    })
}
