use axum::{
    extract::{Extension, State},
    Json,
};
use serde::{Deserialize, Serialize};
use sqlx::types::Uuid;
use sqlx::{Column, Row};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::middleware::TenantScope;
use topems_shared_core::error::TopemsError;
use tracing::info;

use crate::shared::AppState;

use super::chart_service::quote_identifier;
use super::dataset_whitelist::validate_columns;

/// 目前多维分析 handler 仅查询 analytics_data 单表（未来切换数据源时传实际表名）。
const DEFAULT_BI_TABLE: &str = "analytics_data";

/// Validates a list of column names and returns them as quoted identifiers.
fn validate_identifiers(names: &[String]) -> Result<Vec<String>, TopemsError> {
    names.iter().map(|n| quote_identifier(n)).collect()
}

/// Validates that a sort order is either ASC or DESC.
fn validate_sort_order(order: &str) -> Result<String, TopemsError> {
    match order.to_uppercase().as_str() {
        "ASC" | "DESC" => Ok(order.to_uppercase()),
        _ => Err(TopemsError::ValidationFailed(format!(
            "Invalid sort order '{}': must be ASC or DESC",
            order
        ))),
    }
}

/// bi_datasets 白名单是全局元数据（不触达业务行），按仓库口径走裸池校验。
async fn validate_columns_meta(state: &AppState, columns: &[String]) -> Result<(), TopemsError> {
    let AppState { pool, .. } = state;
    validate_columns(pool, DEFAULT_BI_TABLE, columns).await
}

/// 把 `<原 SQL>` 包成 `SELECT COALESCE(json_agg(to_json(t)), '[]'::json) AS __mda_result FROM (<原 SQL>) t`。
/// 与 dataset.rs 的 execute_bi_sql 同一手法：由 PG 原生 JSON 化（数字/文本/bool/null/时间 都正确），
/// 不再手工解码；占位符按内层 SQL 原样嵌入，调用方 bind 顺序保持不变。
fn wrap_as_json_agg(sql: &str) -> String {
    format!(
        "SELECT COALESCE(json_agg(to_json(t)), '[]'::json) AS __mda_result FROM ({}) t",
        sql
    )
}

/// 把 JSON 标量转成展示用字符串（字符串原样、数字/bool 转字面量、null 空串）。
fn json_scalar_to_string(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// 把 JSON 标量转成 f64（数字直接取，字符串尝试解析，其余 None）。
fn json_scalar_to_f64(v: &serde_json::Value) -> Option<f64> {
    match v {
        serde_json::Value::Number(n) => n.as_f64(),
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

/// 从聚合结果行里取出 `__mda_result` 的 JSON 数组（每行一个对象）。
fn read_json_rows(row: &sqlx::postgres::PgRow) -> Result<Vec<serde_json::Value>, String> {
    let idx = row
        .columns()
        .iter()
        .position(|c| c.name() == "__mda_result")
        .ok_or_else(|| "结果列 __mda_result 缺失".to_string())?;
    let raw = row.try_get_raw(idx).map_err(|e| e.to_string())?;
    let bytes = raw.as_bytes().map_err(|e| e.to_string())?;
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    Ok(value.as_array().cloned().unwrap_or_default())
}

#[derive(Debug, Deserialize)]
pub struct CubeQueryRequest {
    pub datasource_id: Uuid,
    pub dimensions: Vec<String>,
    pub measures: Vec<String>,
    pub filters: Option<serde_json::Value>,
    pub slice_filters: Option<serde_json::Value>,
    pub dice_filters: Option<serde_json::Value>,
    pub sort_by: Option<String>,
    pub sort_order: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct PivotQueryRequest {
    pub datasource_id: Uuid,
    pub row_dimensions: Vec<String>,
    pub column_dimensions: Vec<String>,
    pub measures: Vec<String>,
    pub filters: Option<serde_json::Value>,
    pub aggregate_function: Option<String>,
    /// S1.1: 可选 LIMIT（默认 100）。通过参数化 $1 绑定，不再 format! 拼接。
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct RankQueryRequest {
    pub datasource_id: Uuid,
    pub dimension: String,
    pub measure: String,
    pub rank_by: Option<String>,
    pub top_n: Option<i64>,
    pub filters: Option<serde_json::Value>,
}

#[derive(Debug, Serialize)]
pub struct CubeDataResponse {
    pub datasource_id: Uuid,
    pub dimensions: Vec<String>,
    pub measures: Vec<String>,
    pub data: Vec<serde_json::Value>,
    pub total: i64,
    pub query_time_ms: i64,
}

#[derive(Debug, Serialize)]
pub struct PivotDataResponse {
    pub datasource_id: Uuid,
    pub row_dimensions: Vec<String>,
    pub column_dimensions: Vec<String>,
    pub measures: Vec<String>,
    pub rows: Vec<serde_json::Value>,
    pub columns: Vec<String>,
    pub values: Vec<Vec<serde_json::Value>>,
    pub query_time_ms: i64,
}

#[derive(Debug, Serialize)]
pub struct RankDataResponse {
    pub dimension: String,
    pub measure: String,
    pub rank_by: String,
    pub top_n: i64,
    pub data: Vec<RankItem>,
    pub query_time_ms: i64,
}

#[derive(Debug, Serialize)]
pub struct RankItem {
    pub rank: i64,
    pub dimension_value: String,
    pub measure_value: f64,
    pub percentage: Option<f64>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:mda:read"])),
    path = "/multidim/cube",
    tag = "Multidim",
    operation_id = "query_cube",
    responses((status = 200, description = "OK")),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn query_cube(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
    Json(req): Json<CubeQueryRequest>,
) -> Json<serde_json::Value> {
    info!("Querying cube with dimensions: {:?}", req.dimensions);

    let start_time = std::time::Instant::now();

    let tenant_scope = match TenantScope::from_claims(
        &claims,
        "analytics.multidim.query_cube",
        "bi.analytics_data",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return Json(topems_shared_core::response::error_value(400, &message));
        }
    };
    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return Json(topems_shared_core::response::error_value(
            500,
            "数据库事务上下文缺失",
        ));
    };
    let mut db_scope = match crate::shared::open_read_scope(&state.db, &tenant_scope, txn).await {
        Ok(scope) => scope,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to query cube: {}", e),
            ));
        }
    };

    let mut select_cols: Vec<String> = Vec::new();
    select_cols.extend(req.dimensions.iter().cloned());
    select_cols.extend(req.measures.iter().cloned());

    let select_clause = if select_cols.is_empty() {
        "*".to_string()
    } else {
        match validate_identifiers(&select_cols) {
            Ok(quoted) => quoted.join(", "),
            Err(e) => {
                return Json(topems_shared_core::response::error_value(
                    500,
                    &format!("Invalid column name: {}", e),
                ));
            }
        }
    };

    let sort_by_raw = req.sort_by.clone().unwrap_or_else(|| {
        req.dimensions
            .first()
            .cloned()
            .unwrap_or_else(|| "id".to_string())
    });

    // S1.3: 第二层白名单校验 — 所有列（SELECT 列 + ORDER BY 列）必须在 bi_datasets 中已注册且 active
    {
        let mut whitelist_cols: Vec<String> = select_cols.clone();
        whitelist_cols.push(sort_by_raw.clone());
        if let Err(msg) = validate_columns_meta(&state, &whitelist_cols).await {
            return Json(topems_shared_core::response::error_value(
                500,
                &msg.to_string(),
            ));
        }
    }

    let sort_by = match quote_identifier(&sort_by_raw) {
        Ok(q) => q,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Invalid sort column: {}", e),
            ));
        }
    };
    let sort_order = req.sort_order.unwrap_or_else(|| "DESC".to_string());
    let sort_order = match validate_sort_order(&sort_order) {
        Ok(o) => o,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &e.to_string(),
            ));
        }
    };
    let limit = req.limit.unwrap_or(100);
    let offset = req.offset.unwrap_or(0);

    // S1.1: 使用参数化绑定 LIMIT/OFFSET，避免通过 format! 拼接用户可控数值
    let query = wrap_as_json_agg(&format!(
        "SELECT {} FROM bi.analytics_data WHERE ($3::uuid IS NULL OR tenant_id = $3::uuid) ORDER BY {} {} LIMIT $1 OFFSET $2",
        select_clause, sort_by, sort_order
    ));

    let data_result = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(limit)
        .bind(offset)
        .bind(tenant_scope.tenant_id())
        .fetch_one(&mut db_scope)
        .await;

    match data_result {
        Ok(row) => {
            let data = match read_json_rows(&row) {
                Ok(v) => v,
                Err(e) => {
                    return Json(topems_shared_core::response::error_value(
                        500,
                        &format!("读取多维查询结果失败: {}", e),
                    ));
                }
            };

            let total = data.len() as i64;
            let query_time_ms = start_time.elapsed().as_millis() as i64;

            Json(serde_json::json!({
                "success": true,
                "message": "Cube query",
                "data": CubeDataResponse {
                    datasource_id: req.datasource_id,
                    dimensions: req.dimensions,
                    measures: req.measures,
                    data,
                    total,
                    query_time_ms,
                }
            }))
        }
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to query cube: {}", e),
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:mda:read"])),
    path = "/multidim/slice",
    tag = "Multidim",
    operation_id = "slice_cube",
    responses((status = 200, description = "OK")),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn slice_cube(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
    Json(req): Json<CubeQueryRequest>,
) -> Json<serde_json::Value> {
    info!("Slicing cube on dimension");

    let start_time = std::time::Instant::now();

    let tenant_scope = match TenantScope::from_claims(
        &claims,
        "analytics.multidim.slice_cube",
        "bi.analytics_data",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return Json(topems_shared_core::response::error_value(400, &message));
        }
    };
    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return Json(topems_shared_core::response::error_value(
            500,
            "数据库事务上下文缺失",
        ));
    };
    let mut db_scope = match crate::shared::open_read_scope(&state.db, &tenant_scope, txn).await {
        Ok(scope) => scope,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to slice cube: {}", e),
            ));
        }
    };

    let slice_filters = req.slice_filters.unwrap_or(serde_json::json!({}));

    let mut select_cols: Vec<String> = Vec::new();
    select_cols.extend(req.dimensions.iter().cloned());
    select_cols.extend(req.measures.iter().cloned());

    let select_clause = if select_cols.is_empty() {
        "*".to_string()
    } else {
        match validate_identifiers(&select_cols) {
            Ok(quoted) => quoted.join(", "),
            Err(e) => {
                return Json(topems_shared_core::response::error_value(
                    500,
                    &format!("Invalid column name: {}", e),
                ));
            }
        }
    };

    let sort_by_raw = req.sort_by.clone().unwrap_or_else(|| {
        req.dimensions
            .first()
            .cloned()
            .unwrap_or_else(|| "id".to_string())
    });

    // S1.3: 第二层白名单校验 — 所有列（SELECT 列 + ORDER BY 列）必须在 bi_datasets 中已注册且 active
    {
        let mut whitelist_cols: Vec<String> = select_cols.clone();
        whitelist_cols.push(sort_by_raw.clone());
        if let Err(msg) = validate_columns_meta(&state, &whitelist_cols).await {
            return Json(topems_shared_core::response::error_value(
                500,
                &msg.to_string(),
            ));
        }
    }

    let sort_by = match quote_identifier(&sort_by_raw) {
        Ok(q) => q,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Invalid sort column: {}", e),
            ));
        }
    };
    let sort_order = req.sort_order.unwrap_or_else(|| "DESC".to_string());
    let sort_order = match validate_sort_order(&sort_order) {
        Ok(o) => o,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &e.to_string(),
            ));
        }
    };
    let limit = req.limit.unwrap_or(100);
    let offset = req.offset.unwrap_or(0);

    // S1.1: 使用参数化绑定 LIMIT/OFFSET，避免通过 format! 拼接用户可控数值
    let query = wrap_as_json_agg(&format!(
        "SELECT {} FROM bi.analytics_data WHERE ($3::uuid IS NULL OR tenant_id = $3::uuid) ORDER BY {} {} LIMIT $1 OFFSET $2",
        select_clause, sort_by, sort_order
    ));

    let data_result = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(limit)
        .bind(offset)
        .bind(tenant_scope.tenant_id())
        .fetch_one(&mut db_scope)
        .await;

    match data_result {
        Ok(row) => {
            let data = match read_json_rows(&row) {
                Ok(v) => v,
                Err(e) => {
                    return Json(topems_shared_core::response::error_value(
                        500,
                        &format!("读取多维查询结果失败: {}", e),
                    ));
                }
            };

            let total = data.len() as i64;
            let query_time_ms = start_time.elapsed().as_millis() as i64;

            Json(serde_json::json!({
                "success": true,
                "message": "Slice cube",
                "data": {
                    "datasource_id": req.datasource_id,
                    "dimensions": req.dimensions,
                    "measures": req.measures,
                    "slice_filters": slice_filters,
                    "data": data,
                    "total": total,
                    "query_time_ms": query_time_ms,
                }
            }))
        }
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to slice cube: {}", e),
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:mda:read"])),
    path = "/multidim/dice",
    tag = "Multidim",
    operation_id = "dice_cube",
    responses((status = 200, description = "OK")),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn dice_cube(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
    Json(req): Json<CubeQueryRequest>,
) -> Json<serde_json::Value> {
    info!("Dicing cube");

    let start_time = std::time::Instant::now();

    let tenant_scope = match TenantScope::from_claims(
        &claims,
        "analytics.multidim.dice_cube",
        "bi.analytics_data",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return Json(topems_shared_core::response::error_value(400, &message));
        }
    };
    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return Json(topems_shared_core::response::error_value(
            500,
            "数据库事务上下文缺失",
        ));
    };
    let mut db_scope = match crate::shared::open_read_scope(&state.db, &tenant_scope, txn).await {
        Ok(scope) => scope,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to dice cube: {}", e),
            ));
        }
    };

    let dice_filters = req.dice_filters.unwrap_or(serde_json::json!({}));

    let mut select_cols: Vec<String> = Vec::new();
    select_cols.extend(req.dimensions.iter().cloned());
    select_cols.extend(req.measures.iter().cloned());

    let select_clause = if select_cols.is_empty() {
        "*".to_string()
    } else {
        match validate_identifiers(&select_cols) {
            Ok(quoted) => quoted.join(", "),
            Err(e) => {
                return Json(topems_shared_core::response::error_value(
                    500,
                    &format!("Invalid column name: {}", e),
                ));
            }
        }
    };

    let sort_by_raw = req.sort_by.clone().unwrap_or_else(|| {
        req.dimensions
            .first()
            .cloned()
            .unwrap_or_else(|| "id".to_string())
    });

    // S1.3: 第二层白名单校验 — 所有列（SELECT 列 + ORDER BY 列）必须在 bi_datasets 中已注册且 active
    {
        let mut whitelist_cols: Vec<String> = select_cols.clone();
        whitelist_cols.push(sort_by_raw.clone());
        if let Err(msg) = validate_columns_meta(&state, &whitelist_cols).await {
            return Json(topems_shared_core::response::error_value(
                500,
                &msg.to_string(),
            ));
        }
    }

    let sort_by = match quote_identifier(&sort_by_raw) {
        Ok(q) => q,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Invalid sort column: {}", e),
            ));
        }
    };
    let sort_order = req.sort_order.unwrap_or_else(|| "DESC".to_string());
    let sort_order = match validate_sort_order(&sort_order) {
        Ok(o) => o,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &e.to_string(),
            ));
        }
    };
    let limit = req.limit.unwrap_or(100);
    let offset = req.offset.unwrap_or(0);

    // S1.1: 使用参数化绑定 LIMIT/OFFSET，避免通过 format! 拼接用户可控数值
    let query = wrap_as_json_agg(&format!(
        "SELECT {} FROM bi.analytics_data WHERE ($3::uuid IS NULL OR tenant_id = $3::uuid) ORDER BY {} {} LIMIT $1 OFFSET $2",
        select_clause, sort_by, sort_order
    ));

    let data_result = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(limit)
        .bind(offset)
        .bind(tenant_scope.tenant_id())
        .fetch_one(&mut db_scope)
        .await;

    match data_result {
        Ok(row) => {
            let data = match read_json_rows(&row) {
                Ok(v) => v,
                Err(e) => {
                    return Json(topems_shared_core::response::error_value(
                        500,
                        &format!("读取多维查询结果失败: {}", e),
                    ));
                }
            };

            let total = data.len() as i64;
            let query_time_ms = start_time.elapsed().as_millis() as i64;

            Json(serde_json::json!({
                "success": true,
                "message": "Dice cube",
                "data": {
                    "datasource_id": req.datasource_id,
                    "dimensions": req.dimensions,
                    "measures": req.measures,
                    "dice_filters": dice_filters,
                    "data": data,
                    "total": total,
                    "query_time_ms": query_time_ms,
                }
            }))
        }
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to dice cube: {}", e),
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:mda:write"])),
    path = "/multidim/pivot",
    tag = "Multidim",
    operation_id = "pivot_table",
    responses((status = 200, description = "OK")),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub async fn pivot_table(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
    Json(req): Json<PivotQueryRequest>,
) -> Json<serde_json::Value> {
    info!("Generating pivot table");

    let start_time = std::time::Instant::now();

    let tenant_scope = match TenantScope::from_claims(
        &claims,
        "analytics.multidim.pivot_table",
        "bi.analytics_data",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return Json(topems_shared_core::response::error_value(400, &message));
        }
    };
    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return Json(topems_shared_core::response::error_value(
            500,
            "数据库事务上下文缺失",
        ));
    };
    let mut db_scope = match crate::shared::open_read_scope(&state.db, &tenant_scope, txn).await {
        Ok(scope) => scope,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to generate pivot table: {}", e),
            ));
        }
    };

    let mut all_dims: Vec<String> = Vec::new();
    all_dims.extend(req.row_dimensions.iter().cloned());
    all_dims.extend(req.column_dimensions.iter().cloned());
    all_dims.extend(req.measures.iter().cloned());

    let select_clause = if all_dims.is_empty() {
        "*".to_string()
    } else {
        match validate_identifiers(&all_dims) {
            Ok(quoted) => quoted.join(", "),
            Err(e) => {
                return Json(topems_shared_core::response::error_value(
                    500,
                    &format!("Invalid column name: {}", e),
                ));
            }
        }
    };

    // S1.3: 第二层白名单校验
    if !all_dims.is_empty() {
        if let Err(msg) = validate_columns_meta(&state, &all_dims).await {
            return Json(topems_shared_core::response::error_value(
                500,
                &msg.to_string(),
            ));
        }
    }

    let limit = req.limit.unwrap_or(100).clamp(1, 10_000);

    // S1.1: LIMIT 参数化绑定，杜绝 format! 硬编码数字。
    let query = wrap_as_json_agg(&format!(
        "SELECT {} FROM bi.analytics_data WHERE ($2::uuid IS NULL OR tenant_id = $2::uuid) LIMIT $1",
        select_clause
    ));

    let data_result = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(limit)
        .bind(tenant_scope.tenant_id())
        .fetch_one(&mut db_scope)
        .await;

    match data_result {
        Ok(row) => {
            let rows_json = match read_json_rows(&row) {
                Ok(v) => v,
                Err(e) => {
                    return Json(topems_shared_core::response::error_value(
                        500,
                        &format!("读取透视表结果失败: {}", e),
                    ));
                }
            };

            // 列值矩阵按 column_dimensions 从真实行投影；列维度为空时不构造矩阵。
            let values: Vec<Vec<serde_json::Value>> = if req.column_dimensions.is_empty() {
                vec![]
            } else {
                rows_json
                    .iter()
                    .map(|r| {
                        req.column_dimensions
                            .iter()
                            .map(|c| {
                                r.get(c.as_str())
                                    .cloned()
                                    .unwrap_or(serde_json::Value::Null)
                            })
                            .collect()
                    })
                    .collect()
            };

            let query_time_ms = start_time.elapsed().as_millis() as i64;

            // 响应里的 columns 与 column_dimensions 是同一份列维度，先拷一份再 move。
            let columns: Vec<String> = req.column_dimensions.clone();
            Json(serde_json::json!({
                "success": true,
                "message": "Pivot table",
                "data": PivotDataResponse {
                    datasource_id: req.datasource_id,
                    row_dimensions: req.row_dimensions,
                    column_dimensions: req.column_dimensions,
                    measures: req.measures,
                    rows: rows_json,
                    columns,
                    values,
                    query_time_ms,
                }
            }))
        }
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to generate pivot table: {}", e),
        )),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["analytics:write"])),
    path = "/multidim/rank",
    tag = "Multidim",
    operation_id = "rank_data",
    responses((status = 200, description = "OK")),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn rank_data(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_cell): Extension<RlsTxnCell>,
    Json(req): Json<RankQueryRequest>,
) -> Json<serde_json::Value> {
    info!(
        "Ranking data by dimension: {}, measure: {}",
        req.dimension, req.measure
    );

    let start_time = std::time::Instant::now();

    let tenant_scope = match TenantScope::from_claims(
        &claims,
        "analytics.multidim.rank_data",
        "bi.analytics_data",
    ) {
        Ok(scope) => scope,
        Err((_, message)) => {
            return Json(topems_shared_core::response::error_value(400, &message));
        }
    };
    let mut txn_guard = txn_cell.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return Json(topems_shared_core::response::error_value(
            500,
            "数据库事务上下文缺失",
        ));
    };
    let mut db_scope = match crate::shared::open_read_scope(&state.db, &tenant_scope, txn).await {
        Ok(scope) => scope,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Failed to rank data: {}", e),
            ));
        }
    };
    let top_n = req.top_n.unwrap_or(10);
    let rank_by = req.rank_by.clone().unwrap_or_else(|| "desc".to_string());

    let dimension = match quote_identifier(&req.dimension) {
        Ok(q) => q,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Invalid dimension: {}", e),
            ));
        }
    };
    let measure = match quote_identifier(&req.measure) {
        Ok(q) => q,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &format!("Invalid measure: {}", e),
            ));
        }
    };
    let sort_order = match validate_sort_order(&rank_by) {
        Ok(o) => o,
        Err(e) => {
            return Json(topems_shared_core::response::error_value(
                500,
                &e.to_string(),
            ));
        }
    };

    // S1.3: 第二层白名单校验 — dimension + measure 列
    {
        let whitelist_cols = vec![req.dimension.clone(), req.measure.clone()];
        if let Err(msg) = validate_columns_meta(&state, &whitelist_cols).await {
            return Json(topems_shared_core::response::error_value(
                500,
                &msg.to_string(),
            ));
        }
    }

    // S1.1: 使用参数化绑定 LIMIT，避免通过 format! 拼接用户可控数值
    let query = wrap_as_json_agg(&format!(
        "SELECT {}, {} FROM bi.analytics_data WHERE ($2::uuid IS NULL OR tenant_id = $2::uuid) ORDER BY {} {} LIMIT $1",
        dimension, measure, measure, sort_order
    ));

    let data_result = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(top_n)
        .bind(tenant_scope.tenant_id())
        .fetch_one(&mut db_scope)
        .await;

    match data_result {
        Ok(row) => {
            let rows_json = match read_json_rows(&row) {
                Ok(v) => v,
                Err(e) => {
                    return Json(topems_shared_core::response::error_value(
                        500,
                        &format!("读取排名结果失败: {}", e),
                    ));
                }
            };
            let data: Vec<RankItem> = rows_json
                .iter()
                .enumerate()
                .map(|(i, r)| RankItem {
                    rank: (i as i64) + 1,
                    dimension_value: r
                        .get(req.dimension.as_str())
                        .map(json_scalar_to_string)
                        .unwrap_or_default(),
                    measure_value: r
                        .get(req.measure.as_str())
                        .and_then(json_scalar_to_f64)
                        .unwrap_or(0.0),
                    percentage: None,
                })
                .collect();

            let query_time_ms = start_time.elapsed().as_millis() as i64;

            Json(serde_json::json!({
                "success": true,
                "message": "Rank data",
                "data": RankDataResponse {
                    dimension: req.dimension,
                    measure: req.measure,
                    rank_by,
                    top_n,
                    data,
                    query_time_ms,
                }
            }))
        }
        Err(e) => Json(topems_shared_core::response::error_value(
            500,
            &format!("Failed to rank data: {}", e),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- validate_sort_order ----
    #[test]
    fn sort_order_asc() {
        assert_eq!(validate_sort_order("asc").unwrap(), "ASC");
        assert_eq!(validate_sort_order("ASC").unwrap(), "ASC");
    }

    #[test]
    fn sort_order_desc() {
        assert_eq!(validate_sort_order("desc").unwrap(), "DESC");
        assert_eq!(validate_sort_order("Desc").unwrap(), "DESC");
    }

    #[test]
    fn sort_order_invalid() {
        assert!(validate_sort_order("sideways").is_err());
        assert!(validate_sort_order("").is_err());
    }

    // ---- validate_identifiers ----
    #[test]
    fn identifiers_empty() {
        assert_eq!(validate_identifiers(&[]).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn identifiers_valid() {
        // quote_identifier 会给标识符加双引号包裹
        assert_eq!(
            validate_identifiers(&["a".to_string(), "b".to_string()]).unwrap(),
            vec!["\"a\"".to_string(), "\"b\"".to_string()]
        );
    }
}
