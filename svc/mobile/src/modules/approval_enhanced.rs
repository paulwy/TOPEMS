//! 移动端审批增强：审批模板 / 审批委托（真实持久化）
//!
//! 前端契约：`apps/web/src/api/mobile/approvalEnhanced.ts`
//! - 模板：GET/POST `/approvals/templates`、GET/PUT/DELETE `/approvals/templates/{id}`
//! - 委托：GET/POST `/approvals/delegations`、PUT/DELETE `/approvals/delegations/{id}`
//!
//! 说明（如实）：模板的 `{id}/apply`、批量审批 `batch/approve|reject`、`{id}/escalate`、
//! `{id}/cc`、`{id}/approvers`、`stats`、`my-approvals`、`my-requests` 需要工作流引擎侧
//! 单据模型支撑，尚无真表，本轮不登记 spec，保持缺口而不是用 200 空壳糊过去。

#![allow(dead_code)]

use axum::{
    extract::{Extension, Json, Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use sqlx::Row;
use utoipa::ToSchema;
use uuid::Uuid;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::scope::Db;

use super::user::tenant_from_claims;

const TRIGGER_TYPES: [&str; 3] = ["manual", "event", "schedule"];
const DELEGATION_SCOPES: [&str; 2] = ["all", "specific_types"];

fn bad_request(msg: &str) -> (StatusCode, ApiResponse<serde_json::Value>) {
    (
        StatusCode::BAD_REQUEST,
        ApiResponse::<serde_json::Value>::bad_request(msg),
    )
}

fn not_found(msg: &str) -> (StatusCode, ApiResponse<serde_json::Value>) {
    (
        StatusCode::NOT_FOUND,
        ApiResponse::<serde_json::Value>::not_found(msg),
    )
}

fn server_error(msg: &str) -> (StatusCode, ApiResponse<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        ApiResponse::<serde_json::Value>::server_error(msg),
    )
}

fn conflict(msg: &str) -> (StatusCode, ApiResponse<serde_json::Value>) {
    (
        StatusCode::CONFLICT,
        ApiResponse::<serde_json::Value>::conflict(msg),
    )
}

/// 兼容 `2026-11-29`、`2026-11-29 10:00:00`、RFC3339 三种前端写法。
fn parse_ts(raw: &str) -> Result<DateTime<Utc>, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("日期为空".to_string());
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Ok(dt.with_timezone(&Utc));
    }
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y-%m-%dT%H:%M:%S", "%Y-%m-%d"] {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(s, fmt) {
            return Ok(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc));
        }
        if fmt == "%Y-%m-%d" {
            if let Ok(d) = chrono::NaiveDate::parse_from_str(s, fmt) {
                return Ok(DateTime::<Utc>::from_naive_utc_and_offset(
                    d.and_hms_opt(0, 0, 0).unwrap_or_default(),
                    Utc,
                ));
            }
        }
    }
    Err(format!("日期格式无法识别：{s}"))
}

fn ts_to_string(dt: Option<DateTime<Utc>>) -> Option<String> {
    dt.map(|d| d.to_rfc3339())
}

// ============================== 审批模板 ==============================

#[derive(Debug, Deserialize, ToSchema)]
pub struct TemplateListQuery {
    pub category: Option<String>,
    pub is_active: Option<bool>,
    pub keyword: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateTemplateRequest {
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub trigger_type: Option<String>,
    #[schema(value_type = Vec<Object>)]
    pub form_fields: Option<Vec<serde_json::Value>>,
    #[schema(value_type = Vec<Object>)]
    pub approval_chain: Option<Vec<serde_json::Value>>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateTemplateRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
    pub trigger_type: Option<String>,
    #[schema(value_type = Vec<Object>)]
    pub form_fields: Option<Vec<serde_json::Value>>,
    #[schema(value_type = Vec<Object>)]
    pub approval_chain: Option<Vec<serde_json::Value>>,
    pub is_active: Option<bool>,
}

fn template_from_row(row: &sqlx::postgres::PgRow) -> sqlx::Result<serde_json::Value> {
    let id: Uuid = row.try_get("id")?;
    let name: String = row.try_get("name")?;
    let description: Option<String> = row.try_get("description")?;
    let category: Option<String> = row.try_get("category")?;
    let trigger_type: String = row.try_get("trigger_type")?;
    let form_fields: serde_json::Value = row.try_get("form_fields")?;
    let approval_chain: serde_json::Value = row.try_get("approval_chain")?;
    let is_active: bool = row.try_get("is_active")?;
    let usage_count: i32 = row.try_get("usage_count")?;
    let created_at: DateTime<Utc> = row.try_get("created_at")?;
    let updated_at: DateTime<Utc> = row.try_get("updated_at")?;
    Ok(serde_json::json!({
        "id": id,
        "name": name,
        "description": description,
        "category": category,
        "trigger_type": trigger_type,
        "form_fields": form_fields,
        "approval_chain": approval_chain,
        "is_active": is_active,
        "usage_count": usage_count,
        "created_at": created_at.to_rfc3339(),
        "updated_at": updated_at.to_rfc3339(),
    }))
}

fn validate_trigger_type(raw: Option<&str>) -> Result<String, String> {
    let v = raw.unwrap_or("manual").trim().to_string();
    if v.is_empty() {
        return Ok("manual".to_string());
    }
    if TRIGGER_TYPES.contains(&v.as_str()) {
        Ok(v)
    } else {
        Err(format!(
            "trigger_type 只能是 {} 之一",
            TRIGGER_TYPES.join(" / ")
        ))
    }
}

/// 表单字段校验：必须是对象数组，每项含非空 key，type 在允许集合内。
fn validate_form_fields(fields: &[serde_json::Value]) -> Result<(), String> {
    const TYPES: [&str; 6] = ["text", "number", "date", "select", "textarea", "file"];
    for (i, f) in fields.iter().enumerate() {
        let obj = f
            .as_object()
            .ok_or_else(|| format!("form_fields[{i}] 必须是对象"))?;
        let key = obj.get("key").and_then(|v| v.as_str()).unwrap_or("").trim();
        if key.is_empty() {
            return Err(format!("form_fields[{i}].key 不能为空"));
        }
        let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if !TYPES.contains(&ty) {
            return Err(format!(
                "form_fields[{i}].type 只能是 {} 之一",
                TYPES.join(" / ")
            ));
        }
        if ty == "select" {
            let ok = obj
                .get("options")
                .and_then(|v| v.as_array())
                .map(|a| !a.is_empty())
                .unwrap_or(false);
            if !ok {
                return Err(format!("form_fields[{i}] 为 select 时必须给出非空 options"));
            }
        }
    }
    Ok(())
}

/// 审批链校验：order 从 1 连续递增，type 合法，按 order 排序后返回。
fn validate_approval_chain(chain: &[serde_json::Value]) -> Result<Vec<serde_json::Value>, String> {
    const TYPES: [&str; 3] = ["user", "role", "department"];
    let mut nodes = Vec::with_capacity(chain.len());
    for (i, n) in chain.iter().enumerate() {
        let obj = n
            .as_object()
            .ok_or_else(|| format!("approval_chain[{i}] 必须是对象"))?;
        let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if !TYPES.contains(&ty) {
            return Err(format!(
                "approval_chain[{i}].type 只能是 {} 之一",
                TYPES.join(" / ")
            ));
        }
        let order = obj.get("order").and_then(|v| v.as_i64()).unwrap_or(0);
        if order <= 0 {
            return Err(format!("approval_chain[{i}].order 必须是正整数"));
        }
        let mut clone = obj.clone();
        clone.insert("order".to_string(), serde_json::json!(order));
        nodes.push((order, serde_json::Value::Object(clone)));
    }
    nodes.sort_by_key(|(o, _)| *o);
    for (idx, (order, _)) in nodes.iter().enumerate() {
        let expected = i64::try_from(idx).unwrap_or(i64::MAX).saturating_add(1);
        if *order != expected {
            return Err("approval_chain.order 必须从 1 开始连续递增".to_string());
        }
    }
    Ok(nodes.into_iter().map(|(_, v)| v).collect())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:approvals:read"])),
    path = "/approvals/templates",
    params(
        ("category" = Option<String>, Query, description = "分类过滤"),
        ("is_active" = Option<bool>, Query, description = "是否启用"),
        ("keyword" = Option<String>, Query, description = "名称/描述关键字")
    ),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn list_approval_templates(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Query(q): Query<TemplateListQuery>,
) -> impl IntoResponse {
    let Some(tenant_id) = tenant_from_claims(&claims) else {
        return bad_request("缺少租户上下文");
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建审批模板查询作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let keyword_like = q
        .keyword
        .as_deref()
        .map(|k| format!("%{}%", k.trim()))
        .filter(|k| k != "%%");
    let category = q.category.clone().filter(|c| !c.trim().is_empty());

    let rows = sqlx::query(
        "SELECT id, name, description, category, trigger_type, form_fields, approval_chain, \
                is_active, usage_count, created_at, updated_at \
         FROM mobile.approval_templates \
         WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
           AND ($2::text IS NULL OR category = $2) \
           AND ($3::bool IS NULL OR is_active = $3) \
           AND ($4::text IS NULL OR name ILIKE $4 OR COALESCE(description, '') ILIKE $4) \
         ORDER BY is_active DESC, updated_at DESC",
    )
    .bind(tenant_id)
    .bind(&category)
    .bind(q.is_active)
    .bind(&keyword_like)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let mut items = Vec::with_capacity(rows.len());
            for row in &rows {
                match template_from_row(row) {
                    Ok(v) => items.push(v),
                    Err(e) => {
                        tracing::error!("解析审批模板失败: {}", e);
                        return server_error("审批模板解析失败");
                    }
                }
            }
            if let Err(e) = scope.commit().await {
                tracing::warn!(error = %e, "审批读事务提交失败");
            }
            (
                StatusCode::OK,
                ApiResponse::success(serde_json::json!(items), "获取审批模板成功"),
            )
        }
        Err(e) => {
            tracing::error!("查询审批模板失败: {}", e);
            server_error("查询审批模板失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:approvals:write"])),
    path = "/approvals/templates",
    request_body = CreateTemplateRequest,
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn create_approval_template(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Json(req): Json<CreateTemplateRequest>,
) -> impl IntoResponse {
    let Some(tenant_id) = tenant_from_claims(&claims) else {
        return bad_request("缺少租户上下文");
    };
    let Ok(created_by) = claims.user_id() else {
        return (
            StatusCode::UNAUTHORIZED,
            ApiResponse::<serde_json::Value>::unauthorized("未授权"),
        );
    };

    let name = req.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 200 {
        return bad_request("模板名称不能为空且不超过 200 字");
    }
    let trigger_type = match validate_trigger_type(req.trigger_type.as_deref()) {
        Ok(v) => v,
        Err(e) => return bad_request(&e),
    };
    let form_fields = req.form_fields.unwrap_or_default();
    if let Err(e) = validate_form_fields(&form_fields) {
        return bad_request(&e);
    }
    let chain = match validate_approval_chain(&req.approval_chain.unwrap_or_default()) {
        Ok(v) => v,
        Err(e) => return bad_request(&e),
    };
    if chain.is_empty() {
        return bad_request("审批链不能为空");
    }
    let category = req
        .category
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty());
    let description = req
        .description
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty());
    let is_active = req.is_active.unwrap_or(true);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建审批模板作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let dup: Result<Option<Uuid>, sqlx::Error> = sqlx::query_scalar(
        "SELECT id FROM mobile.approval_templates \
         WHERE tenant_id = $1::uuid AND name = $2 AND deleted_at IS NULL",
    )
    .bind(tenant_id)
    .bind(&name)
    .fetch_optional(&mut scope)
    .await;
    match dup {
        Ok(Some(_)) => return conflict("同租户下已存在同名审批模板"),
        Ok(None) => {}
        Err(e) => {
            tracing::error!("检查审批模板重名失败: {}", e);
            return server_error("保存审批模板失败");
        }
    }

    let row = sqlx::query(
        "INSERT INTO mobile.approval_templates \
            (tenant_id, name, description, category, trigger_type, form_fields, approval_chain, is_active, created_by) \
         VALUES ($1::uuid, $2, $3, $4, $5, $6::jsonb, $7::jsonb, $8, $9) \
         RETURNING id, name, description, category, trigger_type, form_fields, approval_chain, \
                   is_active, usage_count, created_at, updated_at",
    )
    .bind(tenant_id)
    .bind(&name)
    .bind(&description)
    .bind(&category)
    .bind(&trigger_type)
    .bind(serde_json::Value::Array(form_fields))
    .bind(serde_json::Value::Array(chain))
    .bind(is_active)
    .bind(created_by)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(row) => match template_from_row(&row) {
            Ok(v) => {
                if let Err(e) = scope.commit().await {
                    tracing::error!(error = %e, "审批事务提交失败");
                    return server_error("事务提交失败");
                }
                (StatusCode::OK, ApiResponse::success(v, "创建审批模板成功"))
            }
            Err(e) => {
                tracing::error!("解析新建审批模板失败: {}", e);
                server_error("审批模板解析失败")
            }
        },
        Err(e) => {
            tracing::error!("插入审批模板失败: {}", e);
            server_error("保存审批模板失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:approvals:read"])),
    path = "/approvals/templates/{id}",
    params(("id" = Uuid, Path, description = "模板ID")),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn get_approval_template(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let Some(tenant_id) = tenant_from_claims(&claims) else {
        return bad_request("缺少租户上下文");
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建审批模板查询作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let row = sqlx::query(
        "SELECT id, name, description, category, trigger_type, form_fields, approval_chain, \
                is_active, usage_count, created_at, updated_at \
         FROM mobile.approval_templates \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(row)) => match template_from_row(&row) {
            Ok(v) => {
                if let Err(e) = scope.commit().await {
                    tracing::warn!(error = %e, "审批读事务提交失败");
                }
                (StatusCode::OK, ApiResponse::success(v, "获取审批模板成功"))
            }
            Err(e) => {
                tracing::error!("解析审批模板失败: {}", e);
                server_error("审批模板解析失败")
            }
        },
        Ok(None) => not_found("审批模板不存在"),
        Err(e) => {
            tracing::error!("查询审批模板失败: {}", e);
            server_error("查询审批模板失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mobile:approvals:write"])),
    path = "/approvals/templates/{id}",
    request_body = UpdateTemplateRequest,
    params(("id" = Uuid, Path, description = "模板ID")),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn update_approval_template(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateTemplateRequest>,
) -> impl IntoResponse {
    let Some(tenant_id) = tenant_from_claims(&claims) else {
        return bad_request("缺少租户上下文");
    };

    let name = match req.name {
        Some(n) => {
            let n = n.trim().to_string();
            if n.is_empty() || n.chars().count() > 200 {
                return bad_request("模板名称不能为空且不超过 200 字");
            }
            Some(n)
        }
        None => None,
    };
    let trigger_type = match req.trigger_type.as_deref() {
        Some(v) => match validate_trigger_type(Some(v)) {
            Ok(v) => Some(v),
            Err(e) => return bad_request(&e),
        },
        None => None,
    };
    let form_fields_json = match req.form_fields {
        Some(fields) => {
            if let Err(e) = validate_form_fields(&fields) {
                return bad_request(&e);
            }
            Some(serde_json::Value::Array(fields))
        }
        None => None,
    };
    let chain_json = match req.approval_chain {
        Some(chain) => match validate_approval_chain(&chain) {
            Ok(v) if v.is_empty() => return bad_request("审批链不能为空"),
            Ok(v) => Some(serde_json::Value::Array(v)),
            Err(e) => return bad_request(&e),
        },
        None => None,
    };
    let description = req.description.map(|d| d.trim().to_string());
    let category = req
        .category
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建审批模板更新作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    if let Some(ref n) = name {
        let dup: Result<Option<Uuid>, sqlx::Error> = sqlx::query_scalar(
            "SELECT id FROM mobile.approval_templates \
             WHERE tenant_id = $1::uuid AND name = $2 AND id <> $3 AND deleted_at IS NULL",
        )
        .bind(tenant_id)
        .bind(n)
        .bind(id)
        .fetch_optional(&mut scope)
        .await;
        match dup {
            Ok(Some(_)) => return conflict("同租户下已存在同名审批模板"),
            Ok(None) => {}
            Err(e) => {
                tracing::error!("检查审批模板重名失败: {}", e);
                return server_error("更新审批模板失败");
            }
        }
    }

    let row = sqlx::query(
        "UPDATE mobile.approval_templates SET \
            name = COALESCE($3, name), \
            description = COALESCE($4, description), \
            category = COALESCE($5, category), \
            trigger_type = COALESCE($6, trigger_type), \
            form_fields = COALESCE($7::jsonb, form_fields), \
            approval_chain = COALESCE($8::jsonb, approval_chain), \
            is_active = COALESCE($9, is_active), \
            updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL \
         RETURNING id, name, description, category, trigger_type, form_fields, approval_chain, \
                   is_active, usage_count, created_at, updated_at",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(&name)
    .bind(&description)
    .bind(&category)
    .bind(&trigger_type)
    .bind(&form_fields_json)
    .bind(&chain_json)
    .bind(req.is_active)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(row)) => match template_from_row(&row) {
            Ok(v) => {
                if let Err(e) = scope.commit().await {
                    tracing::error!(error = %e, "审批事务提交失败");
                    return server_error("事务提交失败");
                }
                (StatusCode::OK, ApiResponse::success(v, "更新审批模板成功"))
            }
            Err(e) => {
                tracing::error!("解析更新后的审批模板失败: {}", e);
                server_error("审批模板解析失败")
            }
        },
        Ok(None) => not_found("审批模板不存在"),
        Err(e) => {
            tracing::error!("更新审批模板失败: {}", e);
            server_error("更新审批模板失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mobile:approvals:write"])),
    path = "/approvals/templates/{id}",
    params(("id" = Uuid, Path, description = "模板ID")),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn delete_approval_template(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let Some(tenant_id) = tenant_from_claims(&claims) else {
        return bad_request("缺少租户上下文");
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建审批模板删除作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let affected = sqlx::query(
        "UPDATE mobile.approval_templates SET deleted_at = NOW(), updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    match affected {
        Ok(r) if r.rows_affected() > 0 => {
            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "审批事务提交失败");
                return server_error("事务提交失败");
            }
            (
                StatusCode::OK,
                ApiResponse::success(
                    serde_json::json!({ "id": id, "deleted": true }),
                    "删除审批模板成功",
                ),
            )
        }
        Ok(_) => not_found("审批模板不存在"),
        Err(e) => {
            tracing::error!("删除审批模板失败: {}", e);
            server_error("删除审批模板失败")
        }
    }
}

// ============================== 审批委托 ==============================

#[derive(Debug, Deserialize, ToSchema)]
pub struct DelegationListQuery {
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateDelegationRequest {
    pub delegate_id: Uuid,
    pub reason: Option<String>,
    pub scope: Option<String>,
    #[schema(value_type = Vec<String>)]
    pub approval_types: Option<Vec<String>>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateDelegationRequest {
    pub reason: Option<String>,
    pub scope: Option<String>,
    #[schema(value_type = Vec<String>)]
    pub approval_types: Option<Vec<String>>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    /// 只允许置为 revoked（撤回委托）；恢复请新建一条。
    pub status: Option<String>,
}

fn delegation_from_row(row: &sqlx::postgres::PgRow) -> sqlx::Result<serde_json::Value> {
    let id: Uuid = row.try_get("id")?;
    let delegator_id: Uuid = row.try_get("delegator_id")?;
    let delegator_name: Option<String> = row.try_get("delegator_name")?;
    let delegate_id: Uuid = row.try_get("delegate_id")?;
    let delegate_name: Option<String> = row.try_get("delegate_name")?;
    let reason: Option<String> = row.try_get("reason")?;
    let scope: String = row.try_get("scope")?;
    let approval_types: serde_json::Value = row.try_get("approval_types")?;
    let start_date: DateTime<Utc> = row.try_get("start_date")?;
    let end_date: Option<DateTime<Utc>> = row.try_get("end_date")?;
    let status: String = row.try_get("status")?;
    let created_at: DateTime<Utc> = row.try_get("created_at")?;
    let now = Utc::now();
    let effective =
        status == "active" && start_date <= now && end_date.map(|e| e >= now).unwrap_or(true);

    Ok(serde_json::json!({
        "id": id,
        "delegator_id": delegator_id,
        "delegator_name": delegator_name,
        "delegate_id": delegate_id,
        "delegate_name": delegate_name,
        "reason": reason,
        "status": status,
        "is_effective": effective,
        "scope": scope,
        "approval_types": approval_types,
        "start_date": start_date.to_rfc3339(),
        "end_date": ts_to_string(end_date),
        "created_at": created_at.to_rfc3339(),
    }))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:approvals:read"])),
    path = "/approvals/delegations",
    params(("status" = Option<String>, Query, description = "active / expired / revoked")),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn list_approval_delegations(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Query(q): Query<DelegationListQuery>,
) -> impl IntoResponse {
    let Some(tenant_id) = tenant_from_claims(&claims) else {
        return bad_request("缺少租户上下文");
    };
    let Ok(me) = claims.user_id() else {
        return (
            StatusCode::UNAUTHORIZED,
            ApiResponse::<serde_json::Value>::unauthorized("未授权"),
        );
    };
    if let Some(s) = q.status.as_deref() {
        let s = s.trim();
        if !s.is_empty() && !["active", "expired", "revoked"].contains(&s) {
            return bad_request("status 只能是 active / expired / revoked");
        }
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建委托查询作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    // 真实状态推进：过期未撤回的委托落成 expired，避免列表长期显示 active
    if let Err(e) = sqlx::query(
        "UPDATE mobile.approval_delegations SET status = 'expired', updated_at = NOW() \
         WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND status = 'active' \
           AND end_date IS NOT NULL AND end_date < NOW()",
    )
    .bind(tenant_id)
    .execute(&mut scope)
    .await
    {
        tracing::warn!(error = %e, "委托过期状态推进失败");
    }

    let status_filter = q
        .status
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let rows = sqlx::query(
        "SELECT id, delegator_id, delegator_name, delegate_id, delegate_name, reason, scope, \
                approval_types, start_date, end_date, status, created_at \
         FROM mobile.approval_delegations \
         WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
           AND (delegator_id = $2 OR delegate_id = $2) \
           AND ($3::text IS NULL OR status = $3) \
         ORDER BY created_at DESC",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(&status_filter)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let mut items = Vec::with_capacity(rows.len());
            for row in &rows {
                match delegation_from_row(row) {
                    Ok(mut v) => {
                        let delegator_id: Uuid = row.try_get("delegator_id").unwrap_or(me);
                        if let Some(obj) = v.as_object_mut() {
                            obj.insert(
                                "direction".to_string(),
                                serde_json::json!(if delegator_id == me {
                                    "given"
                                } else {
                                    "received"
                                }),
                            );
                        }
                        items.push(v);
                    }
                    Err(e) => {
                        tracing::error!("解析审批委托失败: {}", e);
                        return server_error("审批委托解析失败");
                    }
                }
            }
            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "审批事务提交失败");
                return server_error("事务提交失败");
            }
            (
                StatusCode::OK,
                ApiResponse::success(serde_json::json!(items), "获取审批委托成功"),
            )
        }
        Err(e) => {
            tracing::error!("查询审批委托失败: {}", e);
            server_error("查询审批委托失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:approvals:write"])),
    path = "/approvals/delegations",
    request_body = CreateDelegationRequest,
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn create_approval_delegation(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Json(req): Json<CreateDelegationRequest>,
) -> impl IntoResponse {
    let Some(tenant_id) = tenant_from_claims(&claims) else {
        return bad_request("缺少租户上下文");
    };
    let Ok(me) = claims.user_id() else {
        return (
            StatusCode::UNAUTHORIZED,
            ApiResponse::<serde_json::Value>::unauthorized("未授权"),
        );
    };
    if req.delegate_id == me {
        return bad_request("不能把审批权委托给自己");
    }

    let scope_val = req
        .scope
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("all")
        .to_string();
    if !DELEGATION_SCOPES.contains(&scope_val.as_str()) {
        return bad_request("scope 只能是 all 或 specific_types");
    }
    let approval_types: Vec<String> = req
        .approval_types
        .unwrap_or_default()
        .into_iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    if scope_val == "specific_types" && approval_types.is_empty() {
        return bad_request("scope=specific_types 时必须指定 approval_types");
    }
    if scope_val == "all" && !approval_types.is_empty() {
        return bad_request("scope=all 时不应同时指定 approval_types");
    }

    let start_date = match req.start_date.as_deref() {
        Some(s) if !s.trim().is_empty() => match parse_ts(s) {
            Ok(v) => v,
            Err(e) => return bad_request(&e),
        },
        _ => Utc::now(),
    };
    let end_date = match req.end_date.as_deref() {
        Some(s) if !s.trim().is_empty() => match parse_ts(s) {
            Ok(v) => Some(v),
            Err(e) => return bad_request(&e),
        },
        _ => None,
    };
    if let Some(end) = end_date {
        if end <= start_date {
            return bad_request("结束时间必须晚于开始时间");
        }
    }
    let reason = req
        .reason
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建委托作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    // 受托人必须真实存在且未停用
    let delegate_row: Result<Option<(String, Option<String>)>, sqlx::Error> = sqlx::query_as(
        "SELECT username, full_name FROM iam.users WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(req.delegate_id)
    .fetch_optional(&mut scope)
    .await;
    let delegate_name = match delegate_row {
        Ok(Some((username, full_name))) => full_name.unwrap_or(username),
        Ok(None) => return bad_request("受托人不存在或已停用"),
        Err(e) => {
            tracing::error!("查询受托人失败: {}", e);
            return server_error("查询受托人失败");
        }
    };

    let delegator_name: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT username, full_name FROM iam.users WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(me)
    .fetch_optional(&mut scope)
    .await
    .ok()
    .flatten();
    let delegator_name = delegator_name.map(|(u, f)| f.unwrap_or(u));

    // 真实业务规则：同一受托人有效期重叠的委托不允许重复创建
    let overlap: Result<Option<Uuid>, sqlx::Error> = sqlx::query_scalar(
        "SELECT id FROM mobile.approval_delegations \
         WHERE tenant_id = $1::uuid AND delegator_id = $2 AND delegate_id = $3 \
           AND deleted_at IS NULL AND status <> 'revoked' \
           AND (end_date IS NULL OR end_date >= $4) \
           AND ($5::timestamptz IS NULL OR start_date <= $5) \
         LIMIT 1",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(req.delegate_id)
    .bind(start_date)
    .bind(end_date)
    .fetch_optional(&mut scope)
    .await;
    match overlap {
        Ok(Some(_)) => return conflict("已存在与同一受托人有效期重叠的委托"),
        Ok(None) => {}
        Err(e) => {
            tracing::error!("检查委托重叠失败: {}", e);
            return server_error("创建审批委托失败");
        }
    }

    let row = sqlx::query(
        "INSERT INTO mobile.approval_delegations \
            (tenant_id, delegator_id, delegator_name, delegate_id, delegate_name, reason, scope, approval_types, start_date, end_date, status) \
         VALUES ($1::uuid, $2, $3, $4, $5, $6, $7, $8::jsonb, $9, $10, 'active') \
         RETURNING id, delegator_id, delegator_name, delegate_id, delegate_name, reason, scope, \
                   approval_types, start_date, end_date, status, created_at",
    )
    .bind(tenant_id)
    .bind(me)
    .bind(&delegator_name)
    .bind(req.delegate_id)
    .bind(&delegate_name)
    .bind(&reason)
    .bind(&scope_val)
    .bind(serde_json::json!(approval_types))
    .bind(start_date)
    .bind(end_date)
    .fetch_one(&mut scope)
    .await;

    match row {
        Ok(row) => match delegation_from_row(&row) {
            Ok(v) => {
                if let Err(e) = scope.commit().await {
                    tracing::error!(error = %e, "审批事务提交失败");
                    return server_error("事务提交失败");
                }
                (StatusCode::OK, ApiResponse::success(v, "创建审批委托成功"))
            }
            Err(e) => {
                tracing::error!("解析新建委托失败: {}", e);
                server_error("审批委托解析失败")
            }
        },
        Err(e) => {
            tracing::error!("插入审批委托失败: {}", e);
            server_error("创建审批委托失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mobile:approvals:write"])),
    path = "/approvals/delegations/{id}",
    request_body = UpdateDelegationRequest,
    params(("id" = Uuid, Path, description = "委托ID")),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn update_approval_delegation(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateDelegationRequest>,
) -> impl IntoResponse {
    let Some(tenant_id) = tenant_from_claims(&claims) else {
        return bad_request("缺少租户上下文");
    };
    let Ok(me) = claims.user_id() else {
        return (
            StatusCode::UNAUTHORIZED,
            ApiResponse::<serde_json::Value>::unauthorized("未授权"),
        );
    };

    let scope_val = match req
        .scope
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        Some(s) => {
            if !DELEGATION_SCOPES.contains(&s) {
                return bad_request("scope 只能是 all 或 specific_types");
            }
            Some(s.to_string())
        }
        None => None,
    };
    let approval_types = req.approval_types.map(|list| {
        list.into_iter()
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect::<Vec<String>>()
    });
    let start_date = match req.start_date.as_deref() {
        Some(s) if !s.trim().is_empty() => match parse_ts(s) {
            Ok(v) => Some(v),
            Err(e) => return bad_request(&e),
        },
        _ => None,
    };
    let end_date = match req.end_date.as_deref() {
        Some(s) if !s.trim().is_empty() => match parse_ts(s) {
            Ok(v) => Some(Some(v)),
            Err(e) => return bad_request(&e),
        },
        _ => None,
    };
    let status = match req
        .status
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        Some("revoked") => Some("revoked".to_string()),
        Some(other) => return bad_request(&format!("status 只能置为 revoked，收到 {other}")),
        None => None,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建委托更新作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    // 只有委托人本人可以修改/撤回
    let owner: Result<Option<Uuid>, sqlx::Error> = sqlx::query_scalar(
        "SELECT delegator_id FROM mobile.approval_delegations \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    match owner {
        Ok(Some(d)) if d == me => {}
        Ok(Some(_)) => return bad_request("只有委托人本人可以修改该委托"),
        Ok(None) => return not_found("审批委托不存在"),
        Err(e) => {
            tracing::error!("查询委托归属失败: {}", e);
            return server_error("更新审批委托失败");
        }
    }

    let reason = req.reason.map(|r| r.trim().to_string());

    let row = sqlx::query(
        "UPDATE mobile.approval_delegations SET \
            reason = COALESCE($3, reason), \
            scope = COALESCE($4, scope), \
            approval_types = COALESCE($5::jsonb, approval_types), \
            start_date = COALESCE($6, start_date), \
            end_date = COALESCE($7, end_date), \
            status = COALESCE($8, status), \
            revoked_at = CASE WHEN $8 = 'revoked' THEN COALESCE(revoked_at, NOW()) ELSE revoked_at END, \
            updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL \
           AND ($7::timestamptz IS NULL OR end_date IS NULL OR $7 > start_date) \
         RETURNING id, delegator_id, delegator_name, delegate_id, delegate_name, reason, scope, \
                   approval_types, start_date, end_date, status, created_at",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(&reason)
    .bind(&scope_val)
    .bind(approval_types.map(|t| serde_json::json!(t)))
    .bind(start_date)
    .bind(end_date.flatten())
    .bind(&status)
    .fetch_optional(&mut scope)
    .await;

    match row {
        Ok(Some(row)) => match delegation_from_row(&row) {
            Ok(v) => {
                if let Err(e) = scope.commit().await {
                    tracing::error!(error = %e, "审批事务提交失败");
                    return server_error("事务提交失败");
                }
                (StatusCode::OK, ApiResponse::success(v, "更新审批委托成功"))
            }
            Err(e) => {
                tracing::error!("解析更新后的委托失败: {}", e);
                server_error("审批委托解析失败")
            }
        },
        Ok(None) => bad_request("结束时间必须晚于开始时间"),
        Err(e) => {
            tracing::error!("更新审批委托失败: {}", e);
            server_error("更新审批委托失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mobile:approvals:write"])),
    path = "/approvals/delegations/{id}",
    params(("id" = Uuid, Path, description = "委托ID")),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "approvals"
)]
pub async fn delete_approval_delegation(
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Path(id): Path<Uuid>,
) -> impl IntoResponse {
    let Some(tenant_id) = tenant_from_claims(&claims) else {
        return bad_request("缺少租户上下文");
    };
    let Ok(me) = claims.user_id() else {
        return (
            StatusCode::UNAUTHORIZED,
            ApiResponse::<serde_json::Value>::unauthorized("未授权"),
        );
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return server_error("数据库作用域创建失败");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建委托删除作用域失败: {}", e);
            return server_error("数据库作用域创建失败");
        }
    };

    let affected = sqlx::query(
        "UPDATE mobile.approval_delegations \
         SET deleted_at = NOW(), status = 'revoked', revoked_at = COALESCE(revoked_at, NOW()), updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $2::uuid AND delegator_id = $3 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .bind(me)
    .execute(&mut scope)
    .await;

    match affected {
        Ok(r) if r.rows_affected() > 0 => {
            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "审批事务提交失败");
                return server_error("事务提交失败");
            }
            (
                StatusCode::OK,
                ApiResponse::success(
                    serde_json::json!({ "id": id, "deleted": true }),
                    "删除审批委托成功",
                ),
            )
        }
        Ok(_) => not_found("审批委托不存在或无权删除"),
        Err(e) => {
            tracing::error!("删除审批委托失败: {}", e);
            server_error("删除审批委托失败")
        }
    }
}
