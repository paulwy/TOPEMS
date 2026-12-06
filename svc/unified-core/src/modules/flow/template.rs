//! Template submodule - 流程模板管理（真读写 `flow.core_workflow_templates`）
//!
//! 2026-11-30 接真：此前整组端点是 stub，无论传什么都返回
//! `{"success":true,"message":"create_template success","data":null}`，
//! 写请求不落库、读请求永远空。现按租户 RLS 真正持久化。
//!
//! 隔离方式与 `modules::doc` 一致：`TenantScope::from_claims` 决定租户 / 系统通道，
//! 事务内 `set_config('app.tenant_id' …)` + 显式租户谓词双保险（RLS 兜底）。

use axum::{
    extract::{Path, Query, State},
    Extension, Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::{PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

use crate::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant_scope::TenantScope;
use topems_shared_auth::permission::{
    check_module_permission, ModuleCode, ModulePermission, PermissionAction,
};
use topems_shared_core::response::ApiResponse;

const TABLE: &str = "flow.core_workflow_templates";

const COLS: &str = "id, code, name, description, category, definition, version, is_active, created_by, created_at, updated_at";

/// 读路径谓词：系统通道放行，否则严格按当前租户（GUC 缺失时 fail-closed）。
const READ_PREDICATE: &str = "deleted_at IS NULL AND (COALESCE(current_setting('app.rls_system', true), 'off') = 'on' OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)";

const SOURCE: &str = "unified-core.flow.template";

fn scope_of(claims: &Claims) -> Result<TenantScope, ApiResponse<Value>> {
    TenantScope::from_claims(claims, SOURCE, TABLE)
        .map_err(|(code, message)| ApiResponse::error(code, &message))
}

async fn begin(
    pool: &PgPool,
    scope: &TenantScope,
) -> Result<Transaction<'static, Postgres>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let rls_tenant = scope
        .tenant_id()
        .map(|t| t.to_string())
        .unwrap_or_else(|| Uuid::nil().to_string());
    sqlx::query(
        "SELECT set_config('app.tenant_id', $1, true), set_config('app.rls_system', $2, true)",
    )
    .bind(rls_tenant)
    .bind(if scope.is_system() { "on" } else { "off" })
    .execute(&mut *tx)
    .await?;
    Ok(tx)
}

fn write_tenant(scope: &TenantScope) -> Result<Uuid, ApiResponse<Value>> {
    scope
        .tenant_id()
        .ok_or_else(|| ApiResponse::bad_request("缺少租户上下文，无法写入"))
}

fn row_to_json(r: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": r.try_get::<Uuid, _>("id").ok(),
        "code": r.try_get::<String, _>("code").ok(),
        "name": r.try_get::<String, _>("name").ok(),
        "description": r.try_get::<Option<String>, _>("description").ok().flatten(),
        "category": r.try_get::<Option<String>, _>("category").ok().flatten(),
        "definition": r.try_get::<Value, _>("definition").ok(),
        "version": r.try_get::<i32, _>("version").ok(),
        "is_active": r.try_get::<bool, _>("is_active").ok(),
        "created_by": r.try_get::<Option<String>, _>("created_by").ok().flatten(),
        "created_at": r.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok(),
        "updated_at": r.try_get::<chrono::DateTime<chrono::Utc>, _>("updated_at").ok(),
    })
}

fn str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[derive(Debug, Deserialize)]
pub struct TemplateQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub category: Option<String>,
    pub is_active: Option<bool>,
    pub search: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:template:read"])),
    path = "/api/core/flow/templates",
    tag = "Flow-Template",
    responses(
        (status = 200, description = "查询成功", body = serde_json::Value),
    ),
)]
pub async fn list_templates(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Query(q): Query<TemplateQuery>,
) -> ApiResponse<Value> {
    let scope = match scope_of(&claims) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut tx = match begin(&state.pool, &scope).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow template list: begin txn failed: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).clamp(1, 200);
    let offset = (page - 1) * page_size;

    let mut conds = vec![READ_PREDICATE.to_string()];
    let mut binds: Vec<String> = Vec::new();
    if let Some(c) = q.category.as_ref().filter(|s| !s.trim().is_empty()) {
        binds.push(c.clone());
        conds.push(format!("category = ${}", binds.len()));
    }
    if let Some(active) = q.is_active {
        binds.push(active.to_string());
        conds.push(format!("is_active = ${}::boolean", binds.len()));
    }
    if let Some(s) = q.search.as_ref().filter(|s| !s.trim().is_empty()) {
        binds.push(format!("%{}%", s.trim()));
        conds.push(format!(
            "(name ILIKE ${n} OR code ILIKE ${n} OR COALESCE(description,'') ILIKE ${n})",
            n = binds.len()
        ));
    }
    let where_sql = conds.join(" AND ");

    let count_sql = format!("SELECT COUNT(*) FROM {TABLE} WHERE {where_sql}");
    let mut count_q = sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_sql));
    for b in &binds {
        count_q = count_q.bind(b);
    }
    let total: i64 = match count_q.fetch_one(&mut *tx).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("flow template list count failed: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };

    let list_sql = format!(
        "SELECT {COLS} FROM {TABLE} WHERE {where_sql} ORDER BY created_at DESC LIMIT ${} OFFSET ${}",
        binds.len() + 1,
        binds.len() + 2
    );
    let mut list_q = sqlx::query(sqlx::AssertSqlSafe(list_sql));
    for b in &binds {
        list_q = list_q.bind(b);
    }
    let rows = match list_q
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut *tx)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("flow template list failed: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };
    let _ = tx.commit().await;
    let items: Vec<Value> = rows.iter().map(row_to_json).collect();
    ApiResponse::success(
        json!({ "items": items, "total": total, "page": page, "page_size": page_size }),
        "查询成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/templates",
    tag = "Flow-Template",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "创建成功", body = serde_json::Value),
    ),
)]
pub async fn create_template(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<Value>,
) -> ApiResponse<Value> {
    if let Err(e) = check_module_permission::<Value>(
        &state.pool,
        &claims,
        &ModulePermission::new(ModuleCode::Workflow, PermissionAction::Write),
    )
    .await
    {
        return e.0;
    }
    let scope = match scope_of(&claims) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let tenant = match write_tenant(&scope) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    // 名称必填：空体 {} 不再落一条无标题模板。
    let Some(name) = str_field(&payload, "name") else {
        return ApiResponse::bad_request("模板名称（name）不能为空");
    };
    let code = str_field(&payload, "code").unwrap_or_else(|| {
        format!(
            "tpl-{}",
            Uuid::new_v4()
                .to_string()
                .split('-')
                .next()
                .unwrap_or("0000")
        )
    });
    let description = str_field(&payload, "description");
    let category = str_field(&payload, "category");
    let definition = payload
        .get("definition")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let is_active = payload
        .get("is_active")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);

    let mut tx = match begin(&state.pool, &scope).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow template create: begin txn failed: {}", e);
            return ApiResponse::server_error("创建失败");
        }
    };
    let exists: Option<Uuid> = match sqlx::query_scalar(
        "SELECT id FROM flow.core_workflow_templates WHERE tenant_id = $1 AND code = $2 AND deleted_at IS NULL",
    )
    .bind(tenant)
    .bind(&code)
    .fetch_optional(&mut *tx)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("flow template create: code check failed: {}", e);
            return ApiResponse::server_error("创建失败");
        }
    };
    if exists.is_some() {
        return ApiResponse::error(409, &format!("模板编码 {code} 已存在"));
    }

    let sql = format!(
        "INSERT INTO flow.core_workflow_templates (tenant_id, code, name, description, category, definition, is_active, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING {COLS}"
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(tenant)
        .bind(&code)
        .bind(&name)
        .bind(&description)
        .bind(&category)
        .bind(&definition)
        .bind(is_active)
        .bind(&claims.username)
        .fetch_one(&mut *tx)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("flow template create failed: {}", e);
            return ApiResponse::server_error("创建失败");
        }
    };
    if let Err(e) = tx.commit().await {
        tracing::error!("flow template create: commit failed: {}", e);
        return ApiResponse::server_error("创建失败");
    }
    ApiResponse::success(row_to_json(&row), "创建模板成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:template:read"])),
    path = "/api/core/flow/templates/{id}",
    tag = "Flow-Template",
    params(
        ("id" = String, Path, description = "模板ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = serde_json::Value),
    ),
)]
pub async fn get_template(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let scope = match scope_of(&claims) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let Ok(template_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("模板 ID 不合法");
    };
    let mut tx = match begin(&state.pool, &scope).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow template get: begin txn failed: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };
    let sql = format!("SELECT {COLS} FROM {TABLE} WHERE id = $1 AND {READ_PREDICATE}");
    match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(template_id)
        .fetch_optional(&mut *tx)
        .await
    {
        Ok(Some(row)) => {
            let _ = tx.commit().await;
            ApiResponse::success(row_to_json(&row), "查询成功")
        }
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => {
            tracing::error!("flow template get failed: {}", e);
            ApiResponse::server_error("查询失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["workflow:write"])),
    path = "/api/core/flow/templates/{id}",
    tag = "Flow-Template",
    params(
        ("id" = String, Path, description = "模板ID"),
    ),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "更新成功", body = serde_json::Value),
    ),
)]
pub async fn update_template(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<Value>,
) -> ApiResponse<Value> {
    if let Err(e) = check_module_permission::<Value>(
        &state.pool,
        &claims,
        &ModulePermission::new(ModuleCode::Workflow, PermissionAction::Write),
    )
    .await
    {
        return e.0;
    }
    let scope = match scope_of(&claims) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let Ok(template_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("模板 ID 不合法");
    };
    let mut tx = match begin(&state.pool, &scope).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow template update: begin txn failed: {}", e);
            return ApiResponse::server_error("更新失败");
        }
    };
    let name = str_field(&payload, "name");
    let description = str_field(&payload, "description");
    let category = str_field(&payload, "category");
    let definition = payload.get("definition").cloned();
    let is_active = payload.get("is_active").and_then(|v| v.as_bool());

    let sql = format!(
        "UPDATE flow.core_workflow_templates SET \
            name = COALESCE($2, name), \
            description = COALESCE($3, description), \
            category = COALESCE($4, category), \
            definition = COALESCE($5, definition), \
            is_active = COALESCE($6, is_active), \
            version = version + 1, \
            updated_at = now() \
         WHERE id = $1 AND {READ_PREDICATE} RETURNING {COLS}"
    );
    match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(template_id)
        .bind(&name)
        .bind(&description)
        .bind(&category)
        .bind(&definition)
        .bind(is_active)
        .fetch_optional(&mut *tx)
        .await
    {
        Ok(Some(row)) => {
            if let Err(e) = tx.commit().await {
                tracing::error!("flow template update: commit failed: {}", e);
                return ApiResponse::server_error("更新失败");
            }
            ApiResponse::success(row_to_json(&row), "更新成功")
        }
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => {
            tracing::error!("flow template update failed: {}", e);
            ApiResponse::server_error("更新失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["unified-core:flow:template:admin"])),
    path = "/api/core/flow/templates/{id}",
    tag = "Flow-Template",
    params(
        ("id" = String, Path, description = "模板ID"),
    ),
    responses(
        (status = 200, description = "删除成功", body = serde_json::Value),
    ),
)]
pub async fn delete_template(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let scope = match scope_of(&claims) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let Ok(template_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("模板 ID 不合法");
    };
    let mut tx = match begin(&state.pool, &scope).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow template delete: begin txn failed: {}", e);
            return ApiResponse::server_error("删除失败");
        }
    };
    let sql = format!(
        "UPDATE {TABLE} SET deleted_at = now(), updated_at = now() WHERE id = $1 AND {READ_PREDICATE} RETURNING id"
    );
    match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(template_id)
        .fetch_optional(&mut *tx)
        .await
    {
        Ok(Some(_)) => {
            if let Err(e) = tx.commit().await {
                tracing::error!("flow template delete: commit failed: {}", e);
                return ApiResponse::server_error("删除失败");
            }
            ApiResponse::success(json!({ "id": template_id, "deleted": true }), "删除成功")
        }
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => {
            tracing::error!("flow template delete failed: {}", e);
            ApiResponse::server_error("删除失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:template:admin"])),
    path = "/api/core/flow/templates/{id}/copy",
    tag = "Flow-Template",
    params(
        ("id" = String, Path, description = "模板ID"),
    ),
    responses(
        (status = 200, description = "复制成功", body = serde_json::Value),
    ),
)]
pub async fn copy_template(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let scope = match scope_of(&claims) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let tenant = match write_tenant(&scope) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let Ok(template_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("模板 ID 不合法");
    };
    let mut tx = match begin(&state.pool, &scope).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow template copy: begin txn failed: {}", e);
            return ApiResponse::server_error("复制失败");
        }
    };
    let sql = format!("SELECT {COLS} FROM {TABLE} WHERE id = $1 AND {READ_PREDICATE}");
    let src = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(template_id)
        .fetch_optional(&mut *tx)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("模板不存在"),
        Err(e) => {
            tracing::error!("flow template copy: read source failed: {}", e);
            return ApiResponse::server_error("复制失败");
        }
    };

    let src_code: String = src.get("code");
    let src_name: String = src.get("name");
    let description: Option<String> = src.get("description");
    let category: Option<String> = src.get("category");
    let definition: Value = src.get("definition");
    let new_code = format!(
        "{}-copy-{}",
        src_code,
        Uuid::new_v4()
            .to_string()
            .split('-')
            .next()
            .unwrap_or("0000")
    );

    let insert_sql = format!(
        "INSERT INTO flow.core_workflow_templates (tenant_id, code, name, description, category, definition, is_active, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, true, $7) RETURNING {COLS}"
    );
    match sqlx::query(sqlx::AssertSqlSafe(insert_sql))
        .bind(tenant)
        .bind(&new_code)
        .bind(format!("{src_name}（副本）"))
        .bind(&description)
        .bind(&category)
        .bind(&definition)
        .bind(&claims.username)
        .fetch_one(&mut *tx)
        .await
    {
        Ok(row) => {
            if let Err(e) = tx.commit().await {
                tracing::error!("flow template copy: commit failed: {}", e);
                return ApiResponse::server_error("复制失败");
            }
            ApiResponse::success(row_to_json(&row), "复制成功")
        }
        Err(e) => {
            tracing::error!("flow template copy failed: {}", e);
            ApiResponse::server_error("复制失败")
        }
    }
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:template:admin"])),
    path = "/api/core/flow/templates/import",
    tag = "Flow-Template",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "导入成功", body = serde_json::Value),
    ),
)]
pub async fn import_template(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<Value>,
) -> ApiResponse<Value> {
    let scope = match scope_of(&claims) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let tenant = match write_tenant(&scope) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    // 接受 {"templates": [...]}、单个对象或直接数组。
    let items: Vec<Value> = match payload.get("templates") {
        Some(Value::Array(arr)) => arr.clone(),
        Some(obj @ Value::Object(_)) => vec![obj.clone()],
        _ => match payload {
            Value::Array(arr) => arr,
            Value::Object(_) => vec![payload.clone()],
            _ => Vec::new(),
        },
    };
    if items.is_empty() {
        return ApiResponse::bad_request("templates 不能为空");
    }

    let mut tx = match begin(&state.pool, &scope).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow template import: begin txn failed: {}", e);
            return ApiResponse::server_error("导入失败");
        }
    };
    let mut created = 0i64;
    let mut updated = 0i64;
    let mut skipped: Vec<Value> = Vec::new();

    for (idx, item) in items.iter().enumerate() {
        let Some(name) = str_field(item, "name") else {
            skipped.push(json!({ "index": idx, "reason": "name 不能为空" }));
            continue;
        };
        let code = str_field(item, "code").unwrap_or_else(|| {
            format!(
                "tpl-{}",
                Uuid::new_v4()
                    .to_string()
                    .split('-')
                    .next()
                    .unwrap_or("0000")
            )
        });
        let description = str_field(item, "description");
        let category = str_field(item, "category");
        let definition = item.get("definition").cloned().unwrap_or_else(|| json!({}));

        let upsert = format!(
            "INSERT INTO flow.core_workflow_templates (tenant_id, code, name, description, category, definition, is_active, created_by) \
             VALUES ($1, $2, $3, $4, $5, $6, true, $7) \
             ON CONFLICT (tenant_id, code) WHERE deleted_at IS NULL \
             DO UPDATE SET name = EXCLUDED.name, description = EXCLUDED.description, \
                           category = EXCLUDED.category, definition = EXCLUDED.definition, \
                           version = flow.core_workflow_templates.version + 1, updated_at = now() \
             RETURNING (xmax = 0) AS inserted"
        );
        match sqlx::query(sqlx::AssertSqlSafe(upsert))
            .bind(tenant)
            .bind(&code)
            .bind(&name)
            .bind(&description)
            .bind(&category)
            .bind(&definition)
            .bind(&claims.username)
            .fetch_one(&mut *tx)
            .await
        {
            Ok(row) => {
                let inserted: bool = row.try_get::<bool, _>("inserted").unwrap_or(false);
                if inserted {
                    created += 1;
                } else {
                    updated += 1;
                }
            }
            Err(e) => {
                tracing::error!("flow template import item {} failed: {}", idx, e);
                skipped.push(json!({ "index": idx, "code": code, "reason": e.to_string() }));
            }
        }
    }
    if let Err(e) = tx.commit().await {
        tracing::error!("flow template import: commit failed: {}", e);
        return ApiResponse::server_error("导入失败");
    }
    ApiResponse::success(
        json!({ "created": created, "updated": updated, "skipped": skipped }),
        "导入完成",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:template:read"])),
    path = "/api/core/flow/templates/{id}/export",
    tag = "Flow-Template",
    params(
        ("id" = String, Path, description = "模板ID"),
    ),
    responses(
        (status = 200, description = "导出成功", body = serde_json::Value),
    ),
)]
pub async fn export_template(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let scope = match scope_of(&claims) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let Ok(template_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("模板 ID 不合法");
    };
    let mut tx = match begin(&state.pool, &scope).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow template export: begin txn failed: {}", e);
            return ApiResponse::server_error("导出失败");
        }
    };
    let sql = format!("SELECT {COLS} FROM {TABLE} WHERE id = $1 AND {READ_PREDICATE}");
    match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(template_id)
        .fetch_optional(&mut *tx)
        .await
    {
        Ok(Some(row)) => {
            let _ = tx.commit().await;
            let v = row_to_json(&row);
            ApiResponse::success(
                json!({ "format": "topems.flow.template.v1", "template": v }),
                "导出成功",
            )
        }
        Ok(None) => ApiResponse::not_found("模板不存在"),
        Err(e) => {
            tracing::error!("flow template export failed: {}", e);
            ApiResponse::server_error("导出失败")
        }
    }
}
