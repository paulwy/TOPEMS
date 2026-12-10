//! 通知模板「测试 / 版本 / 克隆 / 变量 / 状态」端点（2026-12-08）
//!
//! 对应前端 `apps/web/src/api/notification/template.ts` 缺失的 5 个调用。
//! 模板表本身由 `notification.rs` 维护，本模块只做增量能力。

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
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::scope::Db;
use uuid::Uuid;

fn fail(code: u16, msg: &str) -> Response {
    let status = StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    (
        status,
        Json(json!({ "success": false, "message": msg, "data": null, "code": code })),
    )
        .into_response()
}

fn ok(data: Value) -> Response {
    Json(json!({ "success": true, "message": "", "data": data, "code": 0 })).into_response()
}

fn tenant_uuid(claims: &Claims) -> Result<Uuid, Response> {
    claims
        .tenant_id
        .as_deref()
        .and_then(|t| Uuid::parse_str(t).ok())
        .ok_or_else(|| fail(400, "缺少租户上下文"))
}

fn parse_id(raw: &str) -> Result<Uuid, Response> {
    Uuid::parse_str(raw).map_err(|_| fail(400, "无效的 ID"))
}

macro_rules! scoped {
    ($db:ident, $txn:ident, $claims:ident, |$tid:ident, $scope:ident| $body:block) => {{
        let $tid = match tenant_uuid(&$claims) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let mut guard = $txn.lock().await;
        let Some(txn) = guard.as_mut() else {
            return fail(500, "数据库事务不可用");
        };
        let mut $scope = match $db.scope_with(txn).await {
            Ok(s) => s,
            Err(_) => return fail(500, "数据库事务不可用"),
        };
        $body
    }};
}

const STATUSES: [&str; 4] = ["active", "inactive", "draft", "deprecated"];

#[derive(Debug, Deserialize)]
pub struct TestBody {
    pub test_data: Option<Value>,
    pub recipient_ids: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct CloneBody {
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct StatusBody {
    pub status: String,
}

#[derive(Debug, Deserialize)]
pub struct VersionsQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

/// 从 `{{ name }}` 占位符中提取变量名（不使用正则，避免对大模板回溯）。
fn extract_variables(texts: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for text in texts {
        let mut rest = *text;
        while let Some(start) = rest.find("{{") {
            let after = &rest[start + 2..];
            let Some(end) = after.find("}}") else {
                break;
            };
            let raw = after[..end].trim().trim_start_matches('$');
            let name = raw
                .trim_matches(|c: char| !c.is_alphanumeric() && c != '_' && c != '.')
                .to_string();
            if !name.is_empty() && !out.contains(&name) {
                out.push(name);
            }
            rest = &after[end + 2..];
        }
    }
    out
}

fn render(template: &str, data: &Value) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else {
            out.push_str(&rest[start..]);
            return out;
        };
        let key = after[..end].trim().trim_start_matches('$').trim();
        let value = data.get(key).map(|v| {
            if let Some(s) = v.as_str() {
                s.to_string()
            } else {
                v.to_string()
            }
        });
        out.push_str(value.as_deref().unwrap_or(""));
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/notification-templates/{id}/test",
    params(("id" = String, Path, description = "模板 ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn test_template(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<TestBody>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let row = match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT title_template, content_template FROM public.core_notification_templates WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(tid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "模板不存在"),
            Err(e) => {
                tracing::error!("test_template 查询失败: {}", e);
                return fail(500, "查询模板失败");
            }
        };
        let title_tpl: String = row.get("title_template");
        let content_tpl: String = row.get("content_template");
        let data = body.test_data.clone().unwrap_or_else(|| json!({}));
        let required = extract_variables(&[&title_tpl, &content_tpl]);
        let missing: Vec<String> = required
            .iter()
            .filter(|k| data.get(k.as_str()).is_none())
            .cloned()
            .collect();
        let rendered_title = render(&title_tpl, &data);
        let rendered_content = render(&content_tpl, &data);
        ok(json!({
            "success": missing.is_empty(),
            "rendered_title": rendered_title,
            "rendered_content": rendered_content,
            "variables": required,
            "missing_variables": missing,
            "recipient_count": body.recipient_ids.as_deref().map(|v| v.len()).unwrap_or(0),
        }))
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/notification-templates/{id}/versions",
    params(("id" = String, Path, description = "模板 ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn template_versions(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Query(params): Query<VersionsQuery>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let owned = sqlx::query(only_own_schema_query!(
            "public",
            "SELECT name, title_template, content_template, status FROM public.core_notification_templates WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(tid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;
        let current = match owned {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "模板不存在"),
            Err(e) => {
                tracing::error!("template_versions 查询失败: {}", e);
                return fail(500, "查询模板失败");
            }
        };
        let page = params.page.unwrap_or(1).max(1);
        let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
        let offset = (page - 1) * page_size;
        let rows = sqlx::query(only_own_schema_query!(
            "public",
            "SELECT id, template_id, version, name, title_template, content_template, status, change_note, created_at FROM public.core_notification_template_versions WHERE template_id = $1 ORDER BY version DESC LIMIT $2 OFFSET $3"
        ))
        .bind(tid)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await;
        let total: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "public",
            "SELECT COUNT(*) FROM public.core_notification_template_versions WHERE template_id = $1"
        ))
        .bind(tid)
        .fetch_one(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "模板版本总数统计失败，按 0 降级");
            0
        });
        match rows {
            Ok(rows) if !rows.is_empty() => {
                let items: Vec<Value> = rows
                    .iter()
                    .map(|row| {
                        json!({
                            "id": row.get::<Uuid, _>("id"),
                            "template_id": row.get::<Uuid, _>("template_id"),
                            "version": row.get::<i32, _>("version"),
                            "name": row.get::<Option<String>, _>("name"),
                            "title_template": row.get::<Option<String>, _>("title_template"),
                            "content_template": row.get::<Option<String>, _>("content_template"),
                            "status": row.get::<String, _>("status"),
                            "change_note": row.get::<Option<String>, _>("change_note"),
                            "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
                        })
                    })
                    .collect();
                ok(
                    json!({ "versions": items, "total": total, "page": page, "page_size": page_size }),
                )
            }
            Ok(_) => {
                // 老模板还没有版本记录，把当前内容呈现为 v1，前端无需空态分支。
                let current_name: Option<String> = current.try_get("name").ok();
                let current_status: String = current
                    .try_get("status")
                    .unwrap_or_else(|_| "active".to_string());
                let current_title: Option<String> = current.try_get("title_template").ok();
                let current_content: Option<String> = current.try_get("content_template").ok();
                let item = json!({
                    "id": tid,
                    "template_id": tid,
                    "version": 1,
                    "name": current_name,
                    "title_template": current_title,
                    "content_template": current_content,
                    "status": current_status,
                    "change_note": Value::Null,
                    "created_at": Value::Null,
                });
                ok(
                    json!({ "versions": vec![item], "total": 1, "page": page, "page_size": page_size }),
                )
            }
            Err(rows_err) => {
                tracing::error!("template_versions 列表失败: {}", rows_err);
                fail(500, "查询模板版本失败")
            }
        }
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["communication:read"])),
    path = "/api/communication/notification/notification-templates/{id}/variables",
    params(("id" = String, Path, description = "模板 ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn template_variables(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let row = match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT title_template, content_template, variables FROM public.core_notification_templates WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(tid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "模板不存在"),
            Err(e) => {
                tracing::error!("template_variables 查询失败: {}", e);
                return fail(500, "查询模板失败");
            }
        };
        let title_tpl: String = row.get("title_template");
        let content_tpl: String = row.get("content_template");
        let stored: Vec<String> = row.get("variables");
        let mut names = extract_variables(&[&title_tpl, &content_tpl]);
        for v in stored {
            if !names.contains(&v) {
                names.push(v);
            }
        }
        let items: Vec<Value> = names
            .iter()
            .map(|n| {
                json!({
                    "name": n,
                    "type": "string",
                    "required": true,
                    "description": Value::Null,
                })
            })
            .collect();
        ok(json!({ "variables": items }))
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/notification-templates/{id}/clone",
    params(("id" = String, Path, description = "模板 ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn clone_template(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<CloneBody>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        let row = match sqlx::query(only_own_schema_query!(
            "public",
            "SELECT name, title_template, content_template, COALESCE(notification_type, '') AS notification_type, description, priority, data FROM public.core_notification_templates WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(tid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(r)) => r,
            Ok(None) => return fail(404, "模板不存在"),
            Err(e) => {
                tracing::error!("clone_template 查询失败: {}", e);
                return fail(500, "查询模板失败");
            }
        };
        let base_name: String = row.get("name");
        let name = body
            .name
            .as_deref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{base_name}（副本）"));
        let title_template: String = row.get("title_template");
        let content_template: String = row.get("content_template");
        let notification_type: String = row.try_get("notification_type").unwrap_or_default();
        let description: Option<String> = row.get("description");
        let priority: Option<i32> = row.try_get("priority").ok();
        let data: Option<Value> = row.try_get("data").ok();
        let variables = extract_variables(&[&title_template, &content_template]);
        let user_id = Uuid::parse_str(&claims.sub).ok();
        match sqlx::query(only_own_schema_query!(
            "public",
            "INSERT INTO public.core_notification_templates (id, name, title_template, content_template, notification_type, description, created_by, tenant_id, created_at, updated_at, priority, data, status, variables) VALUES (gen_random_uuid(), $1, $2, $3, $4, $5, $6, $7, now(), now(), $8, $9, 'draft', $10) RETURNING id, name, title_template, content_template, COALESCE(notification_type, '') AS notification_type, description, priority, data, status, variables, created_at, updated_at"
        ))
        .bind(&name)
        .bind(&title_template)
        .bind(&content_template)
        .bind(&notification_type)
        .bind(description.as_deref())
        .bind(user_id)
        .bind(tenant_id)
        .bind(priority)
        .bind(data.as_ref())
        .bind(&variables)
        .fetch_one(&mut scope)
        .await
        {
            Ok(row) => ok(json!({
                "id": row.get::<Uuid, _>("id"),
                "name": row.get::<String, _>("name"),
                "title_template": row.get::<String, _>("title_template"),
                "content_template": row.get::<String, _>("content_template"),
                "notification_type": row.get::<String, _>("notification_type"),
                "status": row.get::<String, _>("status"),
                "variables": row.get::<Vec<String>, _>("variables"),
                "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at"),
            })),
            Err(e) => {
                tracing::error!("clone_template 失败: {}", e);
                fail(500, "克隆模板失败")
            }
        }
    })
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["communication:write"])),
    path = "/api/communication/notification/notification-templates/{id}/status",
    params(("id" = String, Path, description = "模板 ID")),
    tag = "notification",
    responses((status = 200, description = "OK", body = serde_json::Value))
)]
pub async fn set_template_status(
    State(db): State<Db>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<StatusBody>,
) -> Response {
    let tid = match parse_id(&id) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if !STATUSES.contains(&body.status.as_str()) {
        return fail(400, "不支持的状态取值");
    }
    scoped!(db, txn_arc, claims, |tenant_id, scope| {
        match sqlx::query(only_own_schema_query!(
            "public",
            "UPDATE public.core_notification_templates SET status = $3, updated_at = now() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL RETURNING id, name, status, updated_at"
        ))
        .bind(tid)
        .bind(tenant_id)
        .bind(&body.status)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => ok(json!({
                "id": row.get::<Uuid, _>("id"),
                "name": row.get::<String, _>("name"),
                "status": row.get::<String, _>("status"),
                "updated_at": row.get::<chrono::DateTime<chrono::Utc>, _>("updated_at"),
            })),
            Ok(None) => fail(404, "模板不存在"),
            Err(e) => {
                tracing::error!("set_template_status 失败: {}", e);
                fail(500, "更新模板状态失败")
            }
        }
    })
}
