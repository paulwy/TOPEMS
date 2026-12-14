// V67.1 P0-9: permission 模块已删除（死代码 + 安全 stub）

use axum::extract::FromRef;
use sqlx::PgPool;
use topems_shared_auth::auth::AuthState;
use topems_shared_auth::middleware::TenantScope;
use topems_shared_core::health::SimpleHealthConfig;
use topems_shared_db::scope::{Db, ScopedTxn};

#[derive(Clone)]
pub struct AppState {
    pub auth_state: AuthState,
    pub pool: PgPool,
    /// 事务级 RLS 作用域入口：请求路径按 Claims 租户/系统通道开事务，
    /// 与 ehs `shared/permission.rs` 的 `open_read_scope` / `open_write_scope` 同构。
    pub db: Db,
    pub health_config: SimpleHealthConfig,
}

/// 按作用域打开只读事务：`Tenant` → 指定租户，`System` → 系统通道。
pub async fn open_read_scope<'a>(
    db: &'a Db,
    scope: &TenantScope,
    txn: &'a mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> Result<ScopedTxn<'a>, sqlx::Error> {
    match scope.tenant_id() {
        Some(_) => db.scope_with(txn).await,
        None => db.scope_with_system(txn).await,
    }
}

/// 把 `<原 SQL>` 包成 `SELECT COALESCE(json_agg(to_json(t)), '[]'::json) AS __bi_rows FROM (<原 SQL>) t`。
///
/// 由 PG 原生 JSON 化（数字/文本/timestamptz/uuid/bool 都正确），避免在 Rust 里逐列 try_get；
/// 占位符与 bind 顺序保持内层 SQL 原样，调用方无需改参数。
pub(crate) fn wrap_rows_as_json(sql: &str) -> String {
    format!(
        "SELECT COALESCE(json_agg(to_json(t)), '[]'::json) AS __bi_rows FROM ({}) t",
        sql
    )
}

/// 从 `wrap_rows_as_json` 的结果行里取出 `__bi_rows` 的 JSON 数组（每行一个对象）。
pub(crate) fn read_json_rows(
    row: &sqlx::postgres::PgRow,
) -> Result<Vec<serde_json::Value>, String> {
    use sqlx::{Column, Row};
    let idx = row
        .columns()
        .iter()
        .position(|c| c.name() == "__bi_rows")
        .ok_or_else(|| "结果列 __bi_rows 缺失".to_string())?;
    let raw = row.try_get_raw(idx).map_err(|e| e.to_string())?;
    let bytes = raw.as_bytes().map_err(|e| e.to_string())?;
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    Ok(value.as_array().cloned().unwrap_or_default())
}

/// 按作用域打开读写事务：`Tenant` → 指定租户，`System` → 系统通道。
pub async fn open_write_scope<'a>(
    db: &'a Db,
    scope: &TenantScope,
    txn: &'a mut sqlx::Transaction<'_, sqlx::Postgres>,
) -> Result<ScopedTxn<'a>, sqlx::Error> {
    match scope.tenant_id() {
        Some(_) => db.scope_with(txn).await,
        None => db.scope_with_system(txn).await,
    }
}

impl FromRef<AppState> for AuthState {
    fn from_ref(state: &AppState) -> Self {
        state.auth_state.clone()
    }
}
