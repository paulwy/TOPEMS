//! Setting submodule - 流程设置键值（真读写 `flow.core_flow_settings`）
//!
//! 2026-11-30 接真：原实现无论传什么都是 `*_success` 信封，配置改完不落库。
//! 现按租户持久化；键为字符串、值为任意 jsonb。

use axum::{
    extract::{Path, State},
    Extension, Json,
};
use serde_json::{json, Value};
use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use crate::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::middleware::tenant_scope::TenantScope;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::scope::ScopedTxn;

const TABLE: &str = "flow.core_flow_settings";
const COLS: &str =
    "id, setting_key, setting_value, description, updated_by, created_at, updated_at";
const READ_PREDICATE: &str = "(COALESCE(current_setting('app.rls_system', true), 'off') = 'on' OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)";

const SOURCE: &str = "unified-core.flow.setting";

fn scope_of(claims: &Claims) -> Result<TenantScope, ApiResponse<Value>> {
    TenantScope::from_claims(claims, SOURCE, TABLE)
        .map_err(|(code, message)| ApiResponse::error(code, &message))
}

async fn begin<'a>(
    db: &topems_shared_db::scope::Db,
    txn: &'a mut Transaction<'_, Postgres>,
) -> sqlx::Result<ScopedTxn<'a>> {
    db.scope_with(txn).await
}

fn write_tenant(scope: &TenantScope) -> Result<Uuid, ApiResponse<Value>> {
    scope
        .tenant_id()
        .ok_or_else(|| ApiResponse::bad_request("缺少租户上下文，无法写入"))
}

fn row_to_json(r: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": r.try_get::<Uuid, _>("id").ok(),
        "key": r.try_get::<String, _>("setting_key").ok(),
        "value": r.try_get::<Option<Value>, _>("setting_value").ok().flatten(),
        "description": r.try_get::<Option<String>, _>("description").ok().flatten(),
        "updated_by": r.try_get::<Option<String>, _>("updated_by").ok().flatten(),
        "created_at": r.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok(),
        "updated_at": r.try_get::<chrono::DateTime<chrono::Utc>, _>("updated_at").ok(),
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified_core:read"])),
    path = "/api/core/flow/settings",
    tag = "Flow-Monitor",
    responses(
        (status = 200, description = "查询成功", body = serde_json::Value),
    ),
)]
pub async fn list_settings(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<Value> {
    let _scope = match scope_of(&claims) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut guard = txn_arc.lock().await;
    let Some(db_txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scoped = match begin(&state.db, db_txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow setting list: begin txn failed: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };
    let sql = format!("SELECT {COLS} FROM {TABLE} WHERE {READ_PREDICATE} ORDER BY setting_key");
    match sqlx::query(sqlx::AssertSqlSafe(sql))
        .fetch_all(&mut scoped)
        .await
    {
        Ok(rows) => {
            let items: Vec<Value> = rows.iter().map(row_to_json).collect();
            ApiResponse::success(json!({ "items": items, "total": items.len() }), "查询成功")
        }
        Err(e) => {
            tracing::error!("flow setting list failed: {}", e);
            ApiResponse::server_error("查询失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified-core:flow:setting:read"])),
    path = "/api/core/flow/settings/{id}",
    tag = "Flow-Monitor",
    params(
        ("id" = String, Path, description = "设置ID"),
    ),
    responses(
        (status = 200, description = "查询成功", body = serde_json::Value),
    ),
)]
pub async fn get_setting(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let _scope = match scope_of(&claims) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let Ok(setting_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("设置 ID 不合法");
    };
    let mut guard = txn_arc.lock().await;
    let Some(db_txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scoped = match begin(&state.db, db_txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow setting get: begin txn failed: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };
    let sql = format!("SELECT {COLS} FROM {TABLE} WHERE id = $1 AND {READ_PREDICATE}");
    match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(setting_id)
        .fetch_optional(&mut scoped)
        .await
    {
        Ok(Some(row)) => ApiResponse::success(row_to_json(&row), "查询成功"),
        Ok(None) => ApiResponse::not_found("设置不存在"),
        Err(e) => {
            tracing::error!("flow setting get failed: {}", e);
            ApiResponse::server_error("查询失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["unified_core:read"])),
    path = "/api/core/flow/settings/key/{key}",
    tag = "Flow-Monitor",
    params(
        ("key" = String, Path, description = "设置键名"),
    ),
    responses(
        (status = 200, description = "查询成功", body = serde_json::Value),
    ),
)]
pub async fn get_setting_by_key(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(key): Path<String>,
) -> ApiResponse<Value> {
    let _scope = match scope_of(&claims) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    if key.trim().is_empty() {
        return ApiResponse::bad_request("设置键名不能为空");
    }
    let mut guard = txn_arc.lock().await;
    let Some(db_txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scoped = match begin(&state.db, db_txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow setting get_by_key: begin txn failed: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };
    let sql = format!("SELECT {COLS} FROM {TABLE} WHERE setting_key = $1 AND {READ_PREDICATE}");
    match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&key)
        .fetch_optional(&mut scoped)
        .await
    {
        Ok(Some(row)) => ApiResponse::success(row_to_json(&row), "查询成功"),
        Ok(None) => ApiResponse::not_found("设置不存在"),
        Err(e) => {
            tracing::error!("flow setting get_by_key failed: {}", e);
            ApiResponse::server_error("查询失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["unified-core:flow:setting:read"])),
    path = "/api/core/flow/settings/{id}",
    tag = "Flow-Monitor",
    params(
        ("id" = String, Path, description = "设置ID"),
    ),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "更新成功", body = serde_json::Value),
    ),
)]
pub async fn update_setting(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(payload): Json<Value>,
) -> ApiResponse<Value> {
    let _scope = match scope_of(&claims) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let Ok(setting_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("设置 ID 不合法");
    };
    let mut guard = txn_arc.lock().await;
    let Some(db_txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scoped = match begin(&state.db, db_txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow setting update: begin txn failed: {}", e);
            return ApiResponse::server_error("更新失败");
        }
    };
    let value = payload.get("value").cloned();
    let description = payload
        .get("description")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let sql = format!(
        "UPDATE {TABLE} SET setting_value = COALESCE($2, setting_value), \
            description = COALESCE($3, description), updated_by = $4, updated_at = now() \
         WHERE id = $1 AND {READ_PREDICATE} RETURNING {COLS}"
    );
    match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(setting_id)
        .bind(&value)
        .bind(&description)
        .bind(&claims.username)
        .fetch_optional(&mut scoped)
        .await
    {
        Ok(Some(row)) => ApiResponse::success(row_to_json(&row), "更新成功"),
        Ok(None) => ApiResponse::not_found("设置不存在"),
        Err(e) => {
            tracing::error!("flow setting update failed: {}", e);
            ApiResponse::server_error("更新失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:setting:read"])),
    path = "/api/core/flow/settings/{id}/reset",
    tag = "Flow-Monitor",
    params(
        ("id" = String, Path, description = "设置ID"),
    ),
    responses(
        (status = 200, description = "重置成功", body = serde_json::Value),
    ),
)]
pub async fn reset_setting(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<Value> {
    let _scope = match scope_of(&claims) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let Ok(setting_id) = Uuid::parse_str(&id) else {
        return ApiResponse::bad_request("设置 ID 不合法");
    };
    let mut guard = txn_arc.lock().await;
    let Some(db_txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scoped = match begin(&state.db, db_txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow setting reset: begin txn failed: {}", e);
            return ApiResponse::server_error("重置失败");
        }
    };
    let sql = format!(
        "UPDATE {TABLE} SET setting_value = NULL, updated_by = $2, updated_at = now() \
         WHERE id = $1 AND {READ_PREDICATE} RETURNING {COLS}"
    );
    match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(setting_id)
        .bind(&claims.username)
        .fetch_optional(&mut scoped)
        .await
    {
        Ok(Some(row)) => ApiResponse::success(row_to_json(&row), "已重置为默认值"),
        Ok(None) => ApiResponse::not_found("设置不存在"),
        Err(e) => {
            tracing::error!("flow setting reset failed: {}", e);
            ApiResponse::server_error("重置失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["unified-core:flow:setting:admin"])),
    path = "/api/core/flow/settings/batch",
    tag = "Flow-Monitor",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "批量更新成功", body = serde_json::Value),
    ),
)]
pub async fn batch_update_settings(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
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
    // 入参两种形态都接受：{"settings": {key: value}} 或 {"items": [{key, value}]}
    let entries: Vec<(String, Value)> = if let Some(Value::Object(map)) = payload.get("settings") {
        map.iter()
            .map(|(k, v)| (k.trim().to_string(), v.clone()))
            .filter(|(k, _)| !k.is_empty())
            .collect()
    } else if let Some(Value::Array(items)) = payload.get("items") {
        items
            .iter()
            .filter_map(|it| {
                let key = it.get("key").and_then(|v| v.as_str())?.trim().to_string();
                if key.is_empty() {
                    return None;
                }
                Some((key, it.get("value").cloned().unwrap_or(Value::Null)))
            })
            .collect()
    } else {
        Vec::new()
    };
    if entries.is_empty() {
        return ApiResponse::bad_request("settings 不能为空");
    }

    let mut guard = txn_arc.lock().await;
    let Some(db_txn) = guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scoped = match begin(&state.db, db_txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("flow setting batch: begin txn failed: {}", e);
            return ApiResponse::server_error("批量更新失败");
        }
    };
    let mut saved: Vec<Value> = Vec::new();
    for (key, value) in &entries {
        let sql = format!(
            "INSERT INTO {TABLE} (tenant_id, setting_key, setting_value, updated_by) \
             VALUES ($1, $2, $3, $4) \
             ON CONFLICT (tenant_id, setting_key) \
             DO UPDATE SET setting_value = EXCLUDED.setting_value, updated_by = EXCLUDED.updated_by, updated_at = now() \
             RETURNING {COLS}"
        );
        match sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(tenant)
            .bind(key)
            .bind(value)
            .bind(&claims.username)
            .fetch_one(&mut scoped)
            .await
        {
            Ok(row) => saved.push(row_to_json(&row)),
            Err(e) => {
                tracing::error!("flow setting batch item {} failed: {}", key, e);
                return ApiResponse::server_error("批量更新失败");
            }
        }
    }
    ApiResponse::success(
        json!({ "items": saved, "total": saved.len() }),
        "批量更新成功",
    )
}
