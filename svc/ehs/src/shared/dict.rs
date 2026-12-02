//! 按租户维护的「选项字典」通用 CRUD。
//!
//! 目前服务三类字典（表结构一致，均为 `code/name/description/sort_order/status`）：
//! - 环境监测类型 `ehs.qa_ehs_env_monitor_types`
//! - 环保法规分类 `ehs.qa_ehs_env_regulation_categories`
//! - 应急预案分类 `ehs.qa_ehs_plan_categories`
//!
//! 设计约定：
//! - 读走 [`dual_scope`]（超管系统通道 / 普通用户租户通道），写一律 `scope_for_tenant`；
//! - 一律软删（`deleted_at`），重复删返回 404；
//! - 表名只接受代码内常量，不做字符串拼接外部输入。

use chrono::{DateTime, Utc};
use serde::Deserialize;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::permission::{dual_scope, open_read_scope};
use super::AppState;

/// 一张字典表的元信息。
#[derive(Clone, Copy)]
pub struct DictSpec {
    /// 已限定的表名（含 schema），仅代码内常量。
    pub table: &'static str,
    /// 中文业务名，用于响应文案。
    pub label: &'static str,
    /// 名称唯一索引名（把唯一冲突翻译成 400）。
    pub name_index: &'static str,
    /// 编码唯一索引名。
    pub code_index: &'static str,
}

pub const MONITOR_TYPES: DictSpec = DictSpec {
    table: "ehs.qa_ehs_env_monitor_types",
    label: "监测类型",
    name_index: "uk_qa_ehs_env_monitor_types_name",
    code_index: "uk_qa_ehs_env_monitor_types_code",
};

pub const REGULATION_CATEGORIES: DictSpec = DictSpec {
    table: "ehs.qa_ehs_env_regulation_categories",
    label: "法规分类",
    name_index: "uk_qa_ehs_env_regulation_categories_name",
    code_index: "uk_qa_ehs_env_regulation_categories_code",
};

pub const PLAN_CATEGORIES: DictSpec = DictSpec {
    table: "ehs.qa_ehs_plan_categories",
    label: "预案分类",
    name_index: "uk_qa_ehs_plan_categories_name",
    code_index: "uk_qa_ehs_plan_categories_code",
};

const STATUSES: [&str; 2] = ["active", "inactive"];
const MAX_NAME: usize = 64;
const MAX_CODE: usize = 32;

/// 新建字典项。
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct CreateDictItemRequest {
    pub code: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub status: Option<String>,
}

/// 更新字典项（未传字段保持不变）。
#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct UpdateDictItemRequest {
    pub code: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub sort_order: Option<i32>,
    pub status: Option<String>,
}

fn trim_opt(v: Option<&String>) -> Option<String> {
    v.map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn row_to_value(r: &sqlx::postgres::PgRow) -> serde_json::Value {
    serde_json::json!({
        "id": r.try_get::<String, _>("id").unwrap_or_default(),
        "code": r.try_get::<String, _>("code").unwrap_or_default(),
        "name": r.try_get::<String, _>("name").unwrap_or_default(),
        "description": r.try_get::<Option<String>, _>("description").ok().flatten(),
        "sort_order": r.try_get::<i32, _>("sort_order").unwrap_or(0),
        "status": r.try_get::<String, _>("status").unwrap_or_else(|_| "active".to_string()),
        "created_at": r.try_get::<Option<DateTime<Utc>>, _>("created_at").ok().flatten(),
        "updated_at": r.try_get::<Option<DateTime<Utc>>, _>("updated_at").ok().flatten(),
    })
}

fn normalize_status(raw: Option<&String>) -> Result<Option<String>, &'static str> {
    match raw.map(|s| s.trim().to_lowercase()) {
        None => Ok(None),
        Some(v) if STATUSES.contains(&v.as_str()) => Ok(Some(v)),
        Some(_) => Err("状态不合法（active/inactive）"),
    }
}

/// 列表：按排序号、名称升序，仅返回启用与停用的未删项。
pub async fn list(
    state: &AppState,
    claims: &Claims,
    spec: DictSpec,
    source: &'static str,
) -> ApiResponse<Vec<serde_json::Value>> {
    let tenant_scope = match dual_scope(claims, source, spec.table) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open {} scope: {}", spec.table, e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = match tenant_scope.tenant_id() {
        Some(_) => format!(
            "SELECT id::text AS id, code, name, description, sort_order, status, created_at, updated_at \
             FROM {} WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
             ORDER BY sort_order, name",
            spec.table
        ),
        None => format!(
            "SELECT id::text AS id, code, name, description, sort_order, status, created_at, updated_at \
             FROM {} WHERE deleted_at IS NULL ORDER BY sort_order, name",
            spec.table
        ),
    };
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    match query.fetch_all(&mut scope).await {
        Ok(rows) => {
            let list: Vec<serde_json::Value> = rows.iter().map(row_to_value).collect();
            ApiResponse::success(list, &format!("获取{}列表成功", spec.label))
        }
        Err(e) => {
            tracing::error!("Failed to list {}: {}", spec.table, e);
            ApiResponse::server_error(&format!("{}列表获取失败", spec.label))
        }
    }
}

/// 新建字典项。
pub async fn create(
    state: &AppState,
    claims: &Claims,
    spec: DictSpec,
    req: CreateDictItemRequest,
) -> ApiResponse<serde_json::Value> {
    let tenant = match crate::shared::permission::require_tenant(claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return ApiResponse::bad_request(&format!("{}名称不能为空", spec.label));
    }
    if name.chars().count() > MAX_NAME {
        return ApiResponse::bad_request(&format!(
            "{}名称不能超过 {} 个字符",
            spec.label, MAX_NAME
        ));
    }
    // 编码缺省用名称，保证下拉 value 可读。
    let code = trim_opt(req.code.as_ref()).unwrap_or_else(|| name.clone());
    if code.chars().count() > MAX_CODE {
        return ApiResponse::bad_request(&format!("编码不能超过 {} 个字符", MAX_CODE));
    }
    let status = match normalize_status(req.status.as_ref()) {
        Ok(Some(v)) => v,
        Ok(None) => "active".to_string(),
        Err(msg) => return ApiResponse::bad_request(msg),
    };

    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open {} write scope: {}", spec.table, e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = format!(
        "INSERT INTO {} (code, name, description, sort_order, status, tenant_id) \
         VALUES ($1, $2, $3, COALESCE($4, 0), $5, $6) \
         RETURNING id::text AS id, code, name, description, sort_order, status, created_at, updated_at",
        spec.table
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&code)
        .bind(&name)
        .bind(&req.description)
        .bind(req.sort_order)
        .bind(&status)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            let msg = e.to_string();
            if msg.contains(spec.name_index) {
                return ApiResponse::bad_request(&format!("{}「{}」已存在", spec.label, name));
            }
            if msg.contains(spec.code_index) {
                return ApiResponse::bad_request("该编码已被占用，请换一个");
            }
            tracing::error!("Failed to create {}: {}", spec.table, e);
            return ApiResponse::server_error(&format!("{}创建失败", spec.label));
        }
    };
    let payload = row_to_value(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit {} create: {}", spec.table, e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(payload, &format!("{}创建成功", spec.label))
}

/// 更新字典项（部分更新）。
pub async fn update(
    state: &AppState,
    claims: &Claims,
    spec: DictSpec,
    id: &str,
    req: UpdateDictItemRequest,
) -> ApiResponse<serde_json::Value> {
    let tenant = match crate::shared::permission::require_tenant(claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("ID 不合法"),
    };
    let name = match req.name.as_deref().map(str::trim) {
        None => None,
        Some("") => return ApiResponse::bad_request(&format!("{}名称不能为空", spec.label)),
        Some(v) => {
            if v.chars().count() > MAX_NAME {
                return ApiResponse::bad_request(&format!(
                    "{}名称不能超过 {} 个字符",
                    spec.label, MAX_NAME
                ));
            }
            Some(v.to_string())
        }
    };
    if let Some(code) = trim_opt(req.code.as_ref()) {
        if code.chars().count() > MAX_CODE {
            return ApiResponse::bad_request(&format!("编码不能超过 {} 个字符", MAX_CODE));
        }
    }
    let code = trim_opt(req.code.as_ref());
    let status = match normalize_status(req.status.as_ref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(msg),
    };

    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open {} write scope: {}", spec.table, e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = format!(
        "UPDATE {} SET code = COALESCE($2, code), name = COALESCE($3, name), \
         description = COALESCE($4, description), sort_order = COALESCE($5, sort_order), \
         status = COALESCE($6, status), updated_at = now() \
         WHERE id = $1::uuid AND tenant_id = $7 AND deleted_at IS NULL \
         RETURNING id::text AS id, code, name, description, sort_order, status, created_at, updated_at",
        spec.table
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&code)
        .bind(&name)
        .bind(&req.description)
        .bind(req.sort_order)
        .bind(&status)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found(&format!("{}不存在", spec.label)),
        Err(e) => {
            let msg = e.to_string();
            if msg.contains(spec.name_index) {
                return ApiResponse::bad_request("该名称已存在");
            }
            if msg.contains(spec.code_index) {
                return ApiResponse::bad_request("该编码已被占用，请换一个");
            }
            tracing::error!("Failed to update {}: {}", spec.table, e);
            return ApiResponse::server_error(&format!("{}更新失败", spec.label));
        }
    };
    let payload = row_to_value(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit {} update: {}", spec.table, e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(payload, &format!("{}更新成功", spec.label))
}

/// 软删字典项。
pub async fn delete(
    state: &AppState,
    claims: &Claims,
    spec: DictSpec,
    id: &str,
) -> ApiResponse<()> {
    let tenant = match crate::shared::permission::require_tenant(claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("ID 不合法"),
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open {} write scope: {}", spec.table, e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = format!(
        "UPDATE {} SET deleted_at = now(), updated_at = now() \
         WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
        spec.table
    );
    match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(tenant)
        .execute(&mut scope)
        .await
    {
        Ok(r) if r.rows_affected() == 0 => {
            return ApiResponse::not_found(&format!("{}不存在", spec.label))
        }
        Ok(_) => {}
        Err(e) => {
            tracing::error!("Failed to delete {}: {}", spec.table, e);
            return ApiResponse::server_error(&format!("{}删除失败", spec.label));
        }
    }
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit {} delete: {}", spec.table, e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success((), &format!("{}删除成功", spec.label))
}
