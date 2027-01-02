//! Flow form-definitions：表单定义 CRUD / 激活 / 发布 / 复制 / 版本 / 预览 / 校验 /
//! 导入导出（2026-12-08）
//!
//! 对应前端 `apps/web/src/api/workflow/form.ts` 的 19 个 `flow/form-definitions/*`
//! 调用。表结构见 `database/migrations/20261208140000_flow_form_definitions.sql`。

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
    pub name: Option<String>,
    pub category: Option<String>,
    pub isactive: Option<bool>,
    pub status: Option<String>,
    pub workflow_id: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = FormDefinitionCreateBody)]
pub struct CreateBody {
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub fields: Option<Value>,
    pub layout: Option<Value>,
    pub isactive: Option<bool>,
    pub version: Option<String>,
    pub workflow_id: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = FormDefinitionUpdateBody)]
pub struct UpdateBody {
    pub name: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
    pub fields: Option<Value>,
    pub layout: Option<Value>,
    pub isactive: Option<bool>,
    pub status: Option<String>,
    pub version: Option<String>,
    pub workflow_id: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CopyBody {
    pub name: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = FormDefinitionDataBody)]
pub struct DataBody {
    pub data: Option<Value>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ImportBody {
    pub name: String,
    pub category: Option<String>,
    pub definition: Value,
}

fn form_row(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": row.get::<Uuid, _>("id"),
        "name": row.try_get::<String, _>("name").ok().unwrap_or_default(),
        "description": row.get::<Option<String>, _>("description"),
        "category": row.get::<Option<String>, _>("category"),
        "fields": row.get::<Value, _>("fields"),
        "layout": row.get::<Option<Value>, _>("layout"),
        "isactive": row.get::<bool, _>("isactive"),
        "status": row.get::<String, _>("status"),
        "version": row.get::<String, _>("version"),
        "workflow_id": row.get::<Option<Uuid>, _>("workflow_id"),
        "created_by": row.get::<Option<Uuid>, _>("created_by"),
        "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
        "updated_at": row.get::<chrono::DateTime<chrono::Utc>, _>("updated_at"),
    })
}

/// 版本号自增：1.0.0 → 1.0.1；非三段则以 `.1` 追加。
fn bump_version(current: &str) -> String {
    match current.split('.').collect::<Vec<_>>().as_slice() {
        [major, minor, patch] => {
            let patch = patch.parse::<u32>().unwrap_or(0) + 1;
            format!("{major}.{minor}.{patch}")
        }
        _ => format!("{current}.1"),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-definitions",
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn list_form_definitions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ListQuery>,
) -> Response {
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let page = params.page.unwrap_or(1).max(1);
        let page_size = params.page_size.unwrap_or(20).clamp(1, 200);
        let offset = (page - 1) * page_size;
        let rows = sqlx::query(
            "SELECT id, name, description, category, fields, layout, isactive, status, version, workflow_id, created_by, created_at, updated_at \
             FROM public.core_form_definitions \
             WHERE deleted_at IS NULL \
               AND (tenant_id = $1 OR ($1::uuid IS NULL AND tenant_id IS NULL)) \
               AND ($2::text IS NULL OR name ILIKE '%' || $2 || '%') \
               AND ($3::text IS NULL OR category = $3) \
               AND ($4::boolean IS NULL OR isactive = $4) \
               AND ($5::text IS NULL OR status = $5) \
               AND ($6::uuid IS NULL OR workflow_id = $6) \
             ORDER BY created_at DESC LIMIT $7 OFFSET $8",
        )
        .bind(tenant)
        .bind(params.name.as_deref())
        .bind(params.category.as_deref())
        .bind(params.isactive)
        .bind(params.status.as_deref())
        .bind(params.workflow_id.as_deref().and_then(|s| Uuid::parse_str(s).ok()))
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await;
        let total: i64 = match sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_form_definitions \
             WHERE deleted_at IS NULL \
               AND (tenant_id = $1 OR ($1::uuid IS NULL AND tenant_id IS NULL)) \
               AND ($2::text IS NULL OR name ILIKE '%' || $2 || '%') \
               AND ($3::text IS NULL OR category = $3) \
               AND ($4::boolean IS NULL OR isactive = $4) \
               AND ($5::text IS NULL OR status = $5) \
               AND ($6::uuid IS NULL OR workflow_id = $6)",
        )
        .bind(tenant)
        .bind(params.name.as_deref())
        .bind(params.category.as_deref())
        .bind(params.isactive)
        .bind(params.status.as_deref())
        .bind(
            params
                .workflow_id
                .as_deref()
                .and_then(|s| Uuid::parse_str(s).ok()),
        )
        .fetch_one(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("查询表单定义总数失败: {}", e);
                return fail(500, "查询表单定义总数失败");
            }
        };
        match rows {
            Ok(rows) => ok(json!({
                "items": rows.iter().map(form_row).collect::<Vec<_>>(),
                "total": total,
                "page": page,
                "page_size": page_size,
            })),
            Err(e) => {
                tracing::error!("list_form_definitions 失败: {}", e);
                fail(500, "查询表单定义失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-definitions/categories",
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn form_categories(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> Response {
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let rows = sqlx::query(
            "SELECT DISTINCT COALESCE(category, '') AS category FROM public.core_form_definitions \
             WHERE deleted_at IS NULL AND category IS NOT NULL \
               AND (tenant_id = $1 OR ($1::uuid IS NULL AND tenant_id IS NULL)) \
             ORDER BY category",
        )
        .bind(tenant)
        .fetch_all(&mut scope)
        .await;
        match rows {
            Ok(rows) => {
                let items: Vec<String> = rows
                    .iter()
                    .filter_map(|r| r.try_get::<String, _>("category").ok())
                    .collect();
                ok(Value::Array(items.into_iter().map(Value::String).collect()))
            }
            Err(e) => {
                tracing::error!("form_categories 失败: {}", e);
                fail(500, "查询表单分类失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-definitions/workflow/{workflow_id}",
    params(("workflow_id" = String, Path, description = "工作流 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn forms_by_workflow(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(workflow_id): Path<String>,
) -> Response {
    let wid = match parse_id(&workflow_id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        match sqlx::query(
            "SELECT id, name, description, category, fields, layout, isactive, status, version, workflow_id, created_by, created_at, updated_at \
             FROM public.core_form_definitions \
             WHERE workflow_id = $2 AND deleted_at IS NULL \
               AND (tenant_id = $1 OR ($1::uuid IS NULL AND tenant_id IS NULL)) \
             ORDER BY created_at DESC",
        )
        .bind(tenant)
        .bind(wid)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => ok(json!({ "items": rows.iter().map(form_row).collect::<Vec<_>>(), "total": rows.len() })),
            Err(e) => {
                tracing::error!("forms_by_workflow 失败: {}", e);
                fail(500, "查询工作流表单失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = CreateBody,
    path = "/api/core/flow/form-definitions",
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn create_form_definition(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateBody>,
) -> Response {
    let name = body.name.trim().to_string();
    if name.is_empty() {
        return fail(400, "名称不能为空");
    }
    let tenant = tenant_of(&claims);
    let user_id = Uuid::parse_str(&claims.sub).ok();
    with_scope!(state, txn_arc, |scope| {
        let workflow_id = body
            .workflow_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok());
        match sqlx::query(
            "INSERT INTO public.core_form_definitions \
             (tenant_id, name, description, category, fields, layout, isactive, version, workflow_id, created_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
             RETURNING id, name, description, category, fields, layout, isactive, status, version, workflow_id, created_by, created_at, updated_at",
        )
        .bind(tenant)
        .bind(&name)
        .bind(body.description.as_deref())
        .bind(body.category.as_deref())
        .bind(body.fields.clone().unwrap_or_else(|| json!([])))
        .bind(body.layout.as_ref())
        .bind(body.isactive.unwrap_or(true))
        .bind(body.version.as_deref().unwrap_or("1.0.0"))
        .bind(workflow_id)
        .bind(user_id)
        .fetch_one(&mut scope)
        .await
        {
            Ok(row) => ok(form_row(&row)),
            Err(e) => {
                tracing::error!("create_form_definition 失败: {}", e);
                fail(500, "创建表单定义失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-definitions/{id}",
    params(("id" = String, Path, description = "表单定义 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_form_definition(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let fid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        match sqlx::query(
            "SELECT id, name, description, category, fields, layout, isactive, status, version, workflow_id, created_by, created_at, updated_at \
             FROM public.core_form_definitions WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(fid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(form_row(&row)),
            Ok(None) => fail(404, "表单定义不存在"),
            Err(e) => {
                tracing::error!("get_form_definition 失败: {}", e);
                fail(500, "查询表单定义失败")
            }
        }
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = UpdateBody,
    path = "/api/core/flow/form-definitions/{id}",
    params(("id" = String, Path, description = "表单定义 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn update_form_definition(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<UpdateBody>,
) -> Response {
    let fid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let workflow_id = body
            .workflow_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok());
        match sqlx::query(
            "UPDATE public.core_form_definitions SET \
               name = COALESCE($3, name), description = COALESCE($4, description), \
               category = COALESCE($5, category), fields = COALESCE($6, fields), \
               layout = COALESCE($7, layout), isactive = COALESCE($8, isactive), \
               status = COALESCE($9, status), version = COALESCE($10, version), \
               workflow_id = COALESCE($11, workflow_id), updated_at = now() \
             WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL)) \
             RETURNING id, name, description, category, fields, layout, isactive, status, version, workflow_id, created_by, created_at, updated_at",
        )
        .bind(fid)
        .bind(tenant)
        .bind(body.name.as_deref())
        .bind(body.description.as_deref())
        .bind(body.category.as_deref())
        .bind(body.fields.as_ref())
        .bind(body.layout.as_ref())
        .bind(body.isactive)
        .bind(body.status.as_deref())
        .bind(body.version.as_deref())
        .bind(workflow_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(form_row(&row)),
            Ok(None) => fail(404, "表单定义不存在"),
            Err(e) => {
                tracing::error!("update_form_definition 失败: {}", e);
                fail(500, "更新表单定义失败")
            }
        }
    })
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/form-definitions/{id}",
    params(("id" = String, Path, description = "表单定义 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn delete_form_definition(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let fid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let res = sqlx::query(
            "UPDATE public.core_form_definitions SET deleted_at = now(), updated_at = now() \
             WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(fid)
        .bind(tenant)
        .execute(&mut scope)
        .await;
        match res {
            Ok(r) if r.rows_affected() > 0 => ok(json!({ "deleted": true })),
            Ok(_) => fail(404, "表单定义不存在"),
            Err(e) => {
                tracing::error!("delete_form_definition 失败: {}", e);
                fail(500, "删除表单定义失败")
            }
        }
    })
}

async fn toggle_active(
    state: AppState,
    txn_arc: RlsTxnCell,
    claims: Claims,
    id: String,
    active: bool,
) -> Response {
    let fid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        match sqlx::query(
            "UPDATE public.core_form_definitions SET isactive = $3, updated_at = now() \
             WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL)) \
             RETURNING id, name, description, category, fields, layout, isactive, status, version, workflow_id, created_by, created_at, updated_at",
        )
        .bind(fid)
        .bind(tenant)
        .bind(active)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(form_row(&row)),
            Ok(None) => fail(404, "表单定义不存在"),
            Err(e) => {
                tracing::error!("toggle_active 失败: {}", e);
                fail(500, "更新表单激活状态失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/form-definitions/{id}/activate",
    params(("id" = String, Path, description = "表单定义 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn activate_form(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    toggle_active(state, txn_arc, claims, id, true).await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/form-definitions/{id}/deactivate",
    params(("id" = String, Path, description = "表单定义 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn deactivate_form(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    toggle_active(state, txn_arc, claims, id, false).await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/form-definitions/{id}/publish",
    params(("id" = String, Path, description = "表单定义 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn publish_form(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let fid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    let user_id = Uuid::parse_str(&claims.sub).ok();
    with_scope!(state, txn_arc, |scope| {
        let cur = match sqlx::query(
            "SELECT name, fields, layout, version FROM public.core_form_definitions \
             WHERE id = $1 AND deleted_at IS NULL \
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
                tracing::error!("publish_form 查询失败: {}", e);
                return fail(500, "查询表单定义失败");
            }
        };
        let name: String = cur.get("name");
        let fields: Value = cur.get("fields");
        let layout: Option<Value> = cur.try_get("layout").ok();
        let version: String = cur.get("version");
        // 发布即落一条版本快照，后续回滚有据可依。
        if let Err(e) = sqlx::query(
            "INSERT INTO public.core_form_definition_versions (form_id, version, name, fields, layout, status, isactive, change_note, created_by) \
             VALUES ($1, $2, $3, $4, $5, 'published', TRUE, 'publish', $6)",
        )
        .bind(fid)
        .bind(&version)
        .bind(&name)
        .bind(&fields)
        .bind(layout.as_ref())
        .bind(user_id)
        .execute(&mut scope)
        .await
        {
            tracing::error!("publish_form 版本快照写入失败: {}", e);
            return fail(500, "写入表单版本快照失败");
        }
        match sqlx::query(
            "UPDATE public.core_form_definitions SET status = 'published', isactive = TRUE, updated_at = now() \
             WHERE id = $1 RETURNING id, name, description, category, fields, layout, isactive, status, version, workflow_id, created_by, created_at, updated_at",
        )
        .bind(fid)
        .fetch_one(&mut scope)
        .await
        {
            Ok(row) => ok(form_row(&row)),
            Err(e) => {
                tracing::error!("publish_form 失败: {}", e);
                fail(500, "发布表单定义失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = CopyBody,
    path = "/api/core/flow/form-definitions/{id}/copy",
    params(("id" = String, Path, description = "表单定义 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn copy_form(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<CopyBody>,
) -> Response {
    let fid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    let user_id = Uuid::parse_str(&claims.sub).ok();
    with_scope!(state, txn_arc, |scope| {
        let cur = match sqlx::query(
            "SELECT name, description, category, fields, layout, version, workflow_id FROM public.core_form_definitions \
             WHERE id = $1 AND deleted_at IS NULL \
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
                tracing::error!("copy_form 查询失败: {}", e);
                return fail(500, "查询表单定义失败");
            }
        };
        let base_name: String = cur.get("name");
        let name = body
            .name
            .as_deref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{base_name}（副本）"));
        let description: Option<String> = cur.try_get("description").ok();
        let category: Option<String> = cur.try_get("category").ok();
        let fields: Value = cur.get("fields");
        let layout: Option<Value> = cur.try_get("layout").ok();
        let workflow_id: Option<Uuid> = cur.try_get("workflow_id").ok();
        match sqlx::query(
            "INSERT INTO public.core_form_definitions \
             (tenant_id, name, description, category, fields, layout, isactive, version, workflow_id, created_by) \
             VALUES ($1, $2, $3, $4, $5, $6, FALSE, '1.0.0', $7, $8) \
             RETURNING id, name, description, category, fields, layout, isactive, status, version, workflow_id, created_by, created_at, updated_at",
        )
        .bind(tenant)
        .bind(&name)
        .bind(description.as_deref())
        .bind(category.as_deref())
        .bind(&fields)
        .bind(layout.as_ref())
        .bind(workflow_id)
        .bind(user_id)
        .fetch_one(&mut scope)
        .await
        {
            Ok(row) => ok(form_row(&row)),
            Err(e) => {
                tracing::error!("copy_form 失败: {}", e);
                fail(500, "复制表单定义失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-definitions/{id}/versions",
    params(("id" = String, Path, description = "表单定义 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn list_versions(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let fid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let owned: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_form_definitions WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(fid)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "表单定义归属查询失败，按 0 降级");
            0
        });
        if owned == 0 {
            return fail(404, "表单定义不存在");
        }
        match sqlx::query(
            "SELECT id, form_id, version, COALESCE(name, '') AS name, fields, layout, status, isactive, change_note, created_by, created_at \
             FROM public.core_form_definition_versions WHERE form_id = $1 ORDER BY created_at DESC LIMIT 100",
        )
        .bind(fid)
        .fetch_all(&mut scope)
        .await
        {
            Ok(rows) => {
                let items: Vec<Value> = rows
                    .iter()
                    .map(|row| json!({
                        "id": row.get::<Uuid, _>("id"),
                        "form_id": row.get::<Uuid, _>("form_id"),
                        "version": row.get::<String, _>("version"),
                        "name": row.get::<Option<String>, _>("name"),
                        "fields": row.get::<Value, _>("fields"),
                        "layout": row.get::<Option<Value>, _>("layout"),
                        "status": row.get::<String, _>("status"),
                        "isactive": row.get::<bool, _>("isactive"),
                        "change_note": row.get::<Option<String>, _>("change_note"),
                        "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
                    }))
                    .collect();
                ok(json!({ "items": items, "total": items.len() }))
            }
            Err(e) => {
                tracing::error!("list_versions 失败: {}", e);
                fail(500, "查询表单版本失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-definitions/{id}/versions/{version_id}",
    params(("id" = String, Path, description = "表单定义 ID"), ("version_id" = String, Path, description = "版本 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn get_version(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((id, version_id)): Path<(String, String)>,
) -> Response {
    let fid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let vid = match parse_id(&version_id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let owned: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_form_definitions WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(fid)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "表单定义归属查询失败，按 0 降级");
            0
        });
        if owned == 0 {
            return fail(404, "表单定义不存在");
        }
        match sqlx::query(
            "SELECT id, form_id, version, COALESCE(name, '') AS name, fields, layout, status, isactive, change_note, created_at \
             FROM public.core_form_definition_versions WHERE id = $1 AND form_id = $2",
        )
        .bind(vid)
        .bind(fid)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(json!({
                "id": row.get::<Uuid, _>("id"),
                "form_id": row.get::<Uuid, _>("form_id"),
                "version": row.get::<String, _>("version"),
                "name": row.get::<Option<String>, _>("name"),
                "fields": row.get::<Value, _>("fields"),
                "layout": row.get::<Option<Value>, _>("layout"),
                "status": row.get::<String, _>("status"),
                "isactive": row.get::<bool, _>("isactive"),
                "change_note": row.get::<Option<String>, _>("change_note"),
                "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
            })),
            Ok(None) => fail(404, "版本不存在"),
            Err(e) => {
                tracing::error!("get_version 失败: {}", e);
                fail(500, "查询版本失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/form-definitions/{id}/versions/{version_id}/rollback",
    params(("id" = String, Path, description = "表单定义 ID"), ("version_id" = String, Path, description = "版本 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn rollback_version(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((id, version_id)): Path<(String, String)>,
) -> Response {
    let fid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let vid = match parse_id(&version_id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    let user_id = Uuid::parse_str(&claims.sub).ok();
    with_scope!(state, txn_arc, |scope| {
        let owned: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM public.core_form_definitions WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(fid)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "表单定义归属查询失败，按 0 降级");
            0
        });
        if owned == 0 {
            return fail(404, "表单定义不存在");
        }
        let ver = match sqlx::query(
            "SELECT version, COALESCE(name, '') AS name, fields, layout FROM public.core_form_definition_versions WHERE id = $1 AND form_id = $2",
        )
        .bind(vid)
        .bind(fid)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "版本不存在"),
            Err(e) => {
                tracing::error!("rollback_version 查询失败: {}", e);
                return fail(500, "查询版本失败");
            }
        };
        let src_version: String = ver.get("version");
        let name: Option<String> = ver.try_get("name").ok();
        let fields: Value = ver.get("fields");
        let layout: Option<Value> = ver.try_get("layout").ok();
        // 回滚不覆盖历史：把目标版本内容写成一条新版本，主表更新到该内容。
        let new_version = bump_version(&src_version);
        if let Err(e) = sqlx::query(
            "INSERT INTO public.core_form_definition_versions (form_id, version, name, fields, layout, status, isactive, change_note, created_by) \
             VALUES ($1, $2, $3, $4, $5, 'rollback', FALSE, $6, $7)",
        )
        .bind(fid)
        .bind(&new_version)
        .bind(name.as_deref())
        .bind(&fields)
        .bind(layout.as_ref())
        .bind(format!("rollback to {src_version}"))
        .bind(user_id)
        .execute(&mut scope)
        .await
        {
            tracing::error!("rollback_version 版本记录写入失败: {}", e);
            return fail(500, "写入回滚版本记录失败");
        }
        match sqlx::query(
            "UPDATE public.core_form_definitions SET fields = $2, layout = $3, version = $4, updated_at = now() \
             WHERE id = $1 RETURNING id, name, description, category, fields, layout, isactive, status, version, workflow_id, created_by, created_at, updated_at",
        )
        .bind(fid)
        .bind(&fields)
        .bind(layout.as_ref())
        .bind(&new_version)
        .fetch_one(&mut scope)
        .await
        {
            Ok(row) => ok(form_row(&row)),
            Err(e) => {
                tracing::error!("rollback_version 失败: {}", e);
                fail(500, "回滚版本失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = DataBody,
    path = "/api/core/flow/form-definitions/{id}/preview",
    params(("id" = String, Path, description = "表单定义 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn preview_form(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<DataBody>,
) -> Response {
    let fid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        match sqlx::query(
            "SELECT name, fields, layout, version, status FROM public.core_form_definitions \
             WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(fid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => {
                let name: String = row.get("name");
                let fields: Value = row.get("fields");
                let layout: Option<Value> = row.try_get("layout").ok();
                let version: String = row.get("version");
                let status: String = row.get("status");
                ok(json!({
                    "id": fid,
                    "name": name,
                    "fields": fields,
                    "layout": layout,
                    "version": version,
                    "status": status,
                    "data": body.data.clone().unwrap_or_else(|| json!({})),
                }))
            }
            Ok(None) => fail(404, "表单定义不存在"),
            Err(e) => {
                tracing::error!("preview_form 失败: {}", e);
                fail(500, "预览表单失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = DataBody,
    path = "/api/core/flow/form-definitions/{id}/validate",
    params(("id" = String, Path, description = "表单定义 ID")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn validate_form(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<DataBody>,
) -> Response {
    let fid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        let fields = match sqlx::query_scalar::<_, Value>(
            "SELECT fields FROM public.core_form_definitions \
             WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(fid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(f)) => f,
            Ok(None) => return fail(404, "表单定义不存在"),
            Err(e) => {
                tracing::error!("validate_form 查询失败: {}", e);
                return fail(500, "查询表单定义失败");
            }
        };
        let data = body.data.clone().unwrap_or_else(|| json!({}));
        // 只做前端能感知的必填/长度校验，复杂规则（正则、联动）留给前端字段定义。
        let mut errors: Vec<Value> = Vec::new();
        if let Some(items) = fields.as_array() {
            for f in items {
                let key = f
                    .get("name")
                    .or_else(|| f.get("key"))
                    .and_then(|v| v.as_str());
                let Some(key) = key else { continue };
                let required = f.get("required").and_then(|v| v.as_bool()).unwrap_or(false);
                let value = data.get(key);
                let empty = match value {
                    None | Some(Value::Null) => true,
                    Some(Value::String(s)) => s.trim().is_empty(),
                    Some(Value::Array(a)) => a.is_empty(),
                    _ => false,
                };
                if required && empty {
                    errors.push(json!({ "field": key, "message": "必填项为空" }));
                    continue;
                }
                if let (Some(Value::String(s)), Some(max)) =
                    (value, f.get("maxLength").and_then(|v| v.as_u64()))
                {
                    let chars = u64::try_from(s.chars().count()).unwrap_or(u64::MAX);
                    if chars > max {
                        errors.push(
                            json!({ "field": key, "message": format!("超过最大长度 {max}") }),
                        );
                    }
                }
            }
        }
        ok(json!({ "valid": errors.is_empty(), "errors": errors }))
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["workflow:read"])),
    path = "/api/core/flow/form-definitions/{id}/export",
    params(("id" = String, Path, description = "表单定义 ID"), ("format" = Option<String>, Query, description = "json|xml")),
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn export_form(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let fid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let tenant = tenant_of(&claims);
    with_scope!(state, txn_arc, |scope| {
        match sqlx::query(
            "SELECT name, description, category, fields, layout, version, status FROM public.core_form_definitions \
             WHERE id = $1 AND deleted_at IS NULL \
               AND (tenant_id = $2 OR ($2::uuid IS NULL AND tenant_id IS NULL))",
        )
        .bind(fid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => {
                let definition = json!({
                    "name": row.try_get::<String, _>("name").ok().unwrap_or_default(),
                    "description": row.get::<Option<String>, _>("description"),
                    "category": row.get::<Option<String>, _>("category"),
                    "fields": row.get::<Value, _>("fields"),
                    "layout": row.get::<Option<Value>, _>("layout"),
                    "version": row.get::<String, _>("version"),
                    "status": row.get::<String, _>("status"),
                });
                ok(json!({ "format": "json", "definition": definition }))
            }
            Ok(None) => fail(404, "表单定义不存在"),
            Err(e) => {
                tracing::error!("export_form 失败: {}", e);
                fail(500, "导出表单失败")
            }
        }
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    request_body = ImportBody,
    path = "/api/core/flow/form-definitions/import",
    tag = "flow",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn import_form(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<ImportBody>,
) -> Response {
    let name = body.name.trim().to_string();
    if name.is_empty() {
        return fail(400, "名称不能为空");
    }
    if !body.definition.is_object() {
        return fail(400, "definition 必须是对象");
    }
    let tenant = tenant_of(&claims);
    let user_id = Uuid::parse_str(&claims.sub).ok();
    let fields = body
        .definition
        .get("fields")
        .cloned()
        .unwrap_or_else(|| json!([]));
    let layout = body.definition.get("layout").cloned();
    let version = body
        .definition
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("1.0.0")
        .to_string();
    with_scope!(state, txn_arc, |scope| {
        match sqlx::query(
            "INSERT INTO public.core_form_definitions \
             (tenant_id, name, description, category, fields, layout, isactive, version, created_by) \
             VALUES ($1, $2, $3, $4, $5, $6, FALSE, $7, $8) \
             RETURNING id, name, description, category, fields, layout, isactive, status, version, workflow_id, created_by, created_at, updated_at",
        )
        .bind(tenant)
        .bind(&name)
        .bind(body.definition.get("description").and_then(|v| v.as_str()))
        .bind(body.category.as_deref())
        .bind(&fields)
        .bind(layout.as_ref())
        .bind(&version)
        .bind(user_id)
        .fetch_one(&mut scope)
        .await
        {
            Ok(row) => ok(form_row(&row)),
            Err(e) => {
                tracing::error!("import_form 失败: {}", e);
                fail(500, "导入表单失败")
            }
        }
    })
}
