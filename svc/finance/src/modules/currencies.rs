//! P1-10 财务主数据：币种主表 CRUD（finance.core_finance_currencies）
//!
//! 端点（挂载于 /api/finance 前缀）：
//! - GET  /currencies            分页列表（search / is_active 筛选）
//! - POST /currencies            新增币种
//! - PUT  /currencies/{id}       更新（name/symbol/exchange_rate/is_active）
//! - DELETE /currencies/{id}     删除币种
//!
//! 【RLS 事实（20261118110000_platform_corpus_rls_strict.sql）】本表是平台语料，策略为两条叠加：
//!   - `rls_tenant_isolation` FOR ALL，USING/WITH CHECK = `tenant_id = GUC(app.tenant_id)`
//!     （或 `app.rls_system='on'`）；
//!   - `rls_platform_read` FOR SELECT，USING = `tenant_id = 全零哨兵 AND 租户 GUC 非空`。
//! 读路径「平台行 OR 本租户行」由这两条 OR 合并实现；**写路径**要求 `tenant_id = 本租户`，
//! 而本模块 create 固定写全零哨兵租户（`PLATFORM_TENANT_ID`）——在普通租户上下文里
//! `scope_with` 的 WITH CHECK 会直接拒绝 INSERT，UPDATE/DELETE 平台行则因 USING 不匹配
//! 命中 0 行。即：写半边在租户通道下必然失败，且只表现为「创建失败」/「币种不存在」。
//! 因此写路径必须走 `scope_with_system`（nil 租户 + `app.rls_system='on'`），读路径保持
//! `scope_with`（沿用平台读分支，未设/空串租户 GUC 一律 0 行）。

use axum::{
    extract::{Path, Query, State},
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::{get_tenant_id_from_claims, Claims};
use topems_shared_db::scope::PLATFORM_TENANT_ID;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::shared::AppState;

#[derive(Debug, Serialize, sqlx::FromRow, ToSchema)]
pub struct Currency {
    pub id: Uuid,
    pub tenant_id: Option<Uuid>,
    pub code: String,
    pub name: String,
    pub symbol: Option<String>,
    pub exchange_rate: f64,
    pub is_active: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateCurrencyRequest {
    pub code: String,
    pub name: String,
    pub symbol: Option<String>,
    #[serde(default = "default_rate")]
    pub exchange_rate: f64,
    #[serde(default = "default_true")]
    pub is_active: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateCurrencyRequest {
    pub name: Option<String>,
    pub symbol: Option<String>,
    pub exchange_rate: Option<f64>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct CurrencyQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaginatedCurrencies {
    pub items: Vec<Currency>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Serialize)]
pub struct ApiResponse<T: Serialize> {
    pub success: bool,
    pub code: u16,
    pub data: Option<T>,
    pub message: String,
}
impl<T: Serialize> axum::response::IntoResponse for ApiResponse<T> {
    fn into_response(self) -> axum::response::Response {
        let status = axum::http::StatusCode::from_u16(self.code)
            .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
        (status, axum::Json(self)).into_response()
    }
}

impl<T: Serialize> ApiResponse<T> {
    pub fn success(data: T) -> Self {
        Self {
            success: true,
            code: 200,
            data: Some(data),
            message: "操作成功".to_string(),
        }
    }

    /// 兼容入口：等价于 `bad_request`。
    pub fn error(message: &str) -> Self {
        Self::bad_request(message)
    }

    pub fn error_with_code(code: u16, message: &str) -> Self {
        Self {
            success: false,
            code,
            data: None,
            message: message.to_string(),
        }
    }

    pub fn bad_request(message: &str) -> Self {
        Self::error_with_code(400, message)
    }

    pub fn not_found(message: &str) -> Self {
        Self::error_with_code(404, message)
    }

    pub fn conflict(message: &str) -> Self {
        Self::error_with_code(409, message)
    }

    pub fn server_error(message: &str) -> Self {
        Self::error_with_code(500, message)
    }
}

fn default_rate() -> f64 {
    1.0
}
fn default_true() -> bool {
    true
}

const TABLE: &str = "finance.core_finance_currencies";

/// 列清单：`exchange_rate` 是 numeric(18,8)、时间列是 `timestamp`（无时区），
/// 统一 cast 成 `float8` / `timestamptz` 才能与 `Currency` 的 `f64` / `DateTime<Utc>` 对上。
const COLUMNS: &str = "id, tenant_id, code, name, symbol, \
     exchange_rate::float8 AS exchange_rate, is_active, \
     created_at::timestamptz AS created_at, updated_at::timestamptz AS updated_at";

// ============================================================================
// 入参边界（对齐列宽：code varchar(10)、name varchar(100)、symbol varchar(10)）
// ============================================================================

const MAX_CODE_CHARS: usize = 10;
const MAX_NAME_CHARS: usize = 100;
const MAX_SYMBOL_CHARS: usize = 10;
const MAX_SEARCH_CHARS: usize = 64;
const MAX_PAGE: i64 = 100_000;

fn has_control_chars(s: &str) -> bool {
    s.chars().any(char::is_control)
}

fn validate_len(label: &str, value: &str, max: usize) -> Result<(), String> {
    if value.chars().count() > max {
        return Err(format!("{label}不能超过 {max} 个字符"));
    }
    Ok(())
}

fn validate_code(code: &str) -> Result<(), String> {
    if code.is_empty() {
        return Err("币种代码不能为空".to_string());
    }
    validate_len("币种代码", code, MAX_CODE_CHARS)?;
    // ISO 4217 是三位字母；这里放宽到字母数字，但不允许空格/符号/中文，
    // 否则会写出 `US D` 这类既过不了唯一约束又无法与外部系统对齐的代码。
    if !code.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("币种代码只允许字母与数字".to_string());
    }
    Ok(())
}

fn validate_name(name: &str) -> Result<(), String> {
    // 纯空白（含全角空格、制表符、换行）等价于空名：只判 is_empty() 会让 name="  "
    // 落到库里成为一个「看不见但占唯一键」的币种，Rust Tests 的
    // assert!(validate_name("  ").is_err()) 早已按 trim 语义断言。
    if name.trim().is_empty() {
        return Err("币种名称不能为空".to_string());
    }
    if has_control_chars(name) {
        return Err("币种名称不能包含控制字符".to_string());
    }
    validate_len("币种名称", name, MAX_NAME_CHARS)
}

fn validate_symbol(symbol: &str) -> Result<(), String> {
    if has_control_chars(symbol) {
        return Err("币种符号不能包含控制字符".to_string());
    }
    validate_len("币种符号", symbol, MAX_SYMBOL_CHARS)
}

/// 汇率必须是有限正数。
/// 原来完全不校验：`0` 会让下游「按汇率折算」直接除零，负数会翻转借贷方向，
/// `Infinity` 落 numeric(18,8) 会被拒并只报「创建失败」。
fn validate_exchange_rate(rate: f64) -> Result<(), String> {
    if !rate.is_finite() || rate <= 0.0 {
        return Err("汇率必须是大于 0 的有限数值".to_string());
    }
    Ok(())
}

/// LIKE/ILIKE 模式转义，配合 `ESCAPE '\'`（`%` / `_` 未转义等于把搜索变成通配扫描）。
fn escape_like(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// 写路径数据库错误 → HTTP 语义。
/// 原来唯一冲突靠 `e.to_string().contains("uk_core_finance_currencies_tenant_code")` 判断，
/// 错误文案随驱动/语言环境变化，一旦不匹配就退化成 400「创建失败」；其余错误也一律 400。
fn classify_write_error(e: &sqlx::Error) -> u16 {
    match e.as_database_error() {
        Some(db) if db.is_unique_violation() => 409,
        // 23503 = foreign_key_violation（币种仍被凭证/汇率表引用）
        Some(db) if db.code().as_deref() == Some("23503") => 409,
        // 23514 = check_violation
        Some(db) if db.code().as_deref() == Some("23514") => 400,
        _ => 500,
    }
}

/// 币种列表（分页 + 搜索 + 启用状态筛选）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:currency:read"])),
    path = "/api/finance/currencies",
    params(CurrencyQuery),
    responses((status = 200, description = "查询成功", body = PaginatedCurrencies)),
    tag = "FinanceMaster"
)]
pub async fn list_currencies(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(query): Query<CurrencyQuery>,
) -> ApiResponse<PaginatedCurrencies> {
    // page 无上限时 `(page - 1) * page_size` 会在 i64 上溢出（debug 直接 panic），
    // 且超大 OFFSET 是一次免费全表扫。
    let page = query.page.unwrap_or(1).clamp(1, MAX_PAGE);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1).saturating_mul(page_size);

    // 固定占位符：search 共用 $1，is_active 走 $2::bool（NULL 即不过滤）
    let search = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let truncated: String = s.chars().take(MAX_SEARCH_CHARS).collect();
            format!("%{}%", escape_like(&truncated))
        });
    let is_active = query.is_active;

    let count_sql = "SELECT COUNT(*) FROM finance.core_finance_currencies WHERE ($1::text IS NULL OR code ILIKE $1 ESCAPE '\\' OR name ILIKE $1 ESCAPE '\\') AND ($2::bool IS NULL OR is_active = $2)";

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            tracing::error!("创建币种查询作用域失败: 请求事务缺失");
            return ApiResponse::server_error("查询失败");
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建币种查询作用域失败: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };
    let total: i64 = match sqlx::query_scalar::<_, i64>(count_sql)
        .bind(search.as_deref())
        .bind(is_active)
        .fetch_one(&mut scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询币种总数失败: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };

    let data_sql = "SELECT id, tenant_id, code, name, symbol, exchange_rate::float8 AS exchange_rate, is_active, created_at::timestamptz AS created_at, updated_at::timestamptz AS updated_at FROM finance.core_finance_currencies WHERE ($1::text IS NULL OR code ILIKE $1 ESCAPE '\\' OR name ILIKE $1 ESCAPE '\\') AND ($2::bool IS NULL OR is_active = $2) ORDER BY code ASC LIMIT $3 OFFSET $4";

    let items = match sqlx::query_as::<_, Currency>(data_sql)
        .bind(search.as_deref())
        .bind(is_active)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
    {
        Ok(items) => items,
        Err(e) => {
            tracing::error!("查询币种列表失败: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };
    ApiResponse::success(PaginatedCurrencies {
        items,
        total,
        page,
        page_size,
    })
}

/// 新增币种
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:currency:write"])),
    request_body = CreateCurrencyRequest,
    path = "/api/finance/currencies",
    responses(
        (status = 200, description = "创建成功", body = Currency),
        (status = 409, description = "币种代码已存在"),
    ),
    tag = "FinanceMaster"
)]
pub async fn create_currency(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateCurrencyRequest>,
) -> ApiResponse<Currency> {
    let code = req.code.trim().to_uppercase();
    if let Err(msg) = validate_code(&code) {
        return ApiResponse::bad_request(&msg);
    }
    let name = req.name.trim().to_string();
    if let Err(msg) = validate_name(&name) {
        return ApiResponse::bad_request(&msg);
    }
    let symbol = req
        .symbol
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Some(s) = symbol.as_deref() {
        if let Err(msg) = validate_symbol(s) {
            return ApiResponse::bad_request(&msg);
        }
    }
    if let Err(msg) = validate_exchange_rate(req.exchange_rate) {
        return ApiResponse::bad_request(&msg);
    }

    // 平台币种语料归属全零哨兵租户（不再写 SQL NULL）：读取由 rls_platform_read
    // 放行「平台行 OR 本租户行」，未设/空串 GUC 一律不可见。
    //
    // 写路径必须走系统通道：`rls_tenant_isolation` 的 WITH CHECK 要求 `tenant_id = 本租户`，
    // 写全零哨兵行在租户通道下会被直接拒绝（见文件头 RLS 事实）。
    // $4 显式 `::float8::numeric`：参数按 f64（float8）下发，而列是 numeric(18,8)，
    // 不 cast 会撞「column is of type numeric but expression is of type double precision」。
    let sql = format!(
        "INSERT INTO {TABLE} (tenant_id, code, name, symbol, exchange_rate, is_active) \
         VALUES ($6, $1, $2, $3, $4::float8::numeric, $5) RETURNING {COLUMNS}"
    );
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            tracing::error!("创建币种写入作用域失败: 请求事务缺失");
            return ApiResponse::server_error("创建失败");
        }
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建币种写入作用域失败: {}", e);
            return ApiResponse::server_error("创建失败");
        }
    };
    let result = sqlx::query_as::<_, Currency>(sqlx::AssertSqlSafe(sql))
        .bind(&code)
        .bind(&name)
        .bind(&symbol)
        .bind(req.exchange_rate)
        .bind(req.is_active)
        .bind(PLATFORM_TENANT_ID)
        .fetch_one(&mut scope)
        .await;
    match result {
        Ok(c) => ApiResponse::success(c),
        Err(e) => {
            tracing::error!(error = %e, code = %code, "创建币种失败");
            match classify_write_error(&e) {
                409 => ApiResponse::conflict(&format!("币种代码 {} 已存在", code)),
                400 => ApiResponse::bad_request("币种数据不符合约束（code/name/symbol/汇率）"),
                _ => ApiResponse::server_error("创建失败"),
            }
        }
    }
}

/// 更新币种
#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:currency:write"])),
    request_body = UpdateCurrencyRequest,
    path = "/api/finance/currencies/{id}",
    params(("id" = Uuid, Path, description = "币种 ID")),
    responses(
        (status = 200, description = "更新成功", body = Currency),
        (status = 404, description = "币种不存在"),
    ),
    tag = "FinanceMaster"
)]
pub async fn update_currency(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateCurrencyRequest>,
) -> ApiResponse<Currency> {
    if req.name.is_none()
        && req.symbol.is_none()
        && req.exchange_rate.is_none()
        && req.is_active.is_none()
    {
        return ApiResponse::bad_request("没有需要更新的字段");
    }
    // name 是必填列：传空串等于把币种名改成空（原实现 COALESCE 只看 null，空串照样写入）
    let name = match req.name.as_deref().map(str::trim) {
        Some("") => return ApiResponse::bad_request("币种名称不能为空"),
        Some(v) => {
            if let Err(msg) = validate_name(v) {
                return ApiResponse::bad_request(&msg);
            }
            Some(v.to_string())
        }
        None => None,
    };
    if let Some(rate) = req.exchange_rate {
        if let Err(msg) = validate_exchange_rate(rate) {
            return ApiResponse::bad_request(&msg);
        }
    }
    // symbol 传空串 = 清空（NULLIF），传 null = 不修改（原实现 COALESCE 让 symbol 永远清不掉）
    let symbol_param = req.symbol.as_deref().map(str::trim).map(str::to_string);
    if let Some(s) = symbol_param.as_deref().filter(|s| !s.is_empty()) {
        if let Err(msg) = validate_symbol(s) {
            return ApiResponse::bad_request(&msg);
        }
    }
    let tenant_id = get_tenant_id_from_claims(&claims);

    let sql = format!(
        "UPDATE {TABLE} SET \
         name = COALESCE($2, name), \
         symbol = CASE WHEN $3::text IS NULL THEN symbol ELSE NULLIF($3::text, '') END, \
         exchange_rate = COALESCE($4::float8::numeric, exchange_rate), \
         is_active = COALESCE($5, is_active), \
         updated_at = CURRENT_TIMESTAMP \
         WHERE id = $1 \
           AND (tenant_id = $6::uuid OR ($7::uuid IS NOT NULL AND tenant_id = $7::uuid)) \
         RETURNING {COLUMNS}"
    );
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            tracing::error!("创建币种写入作用域失败: 请求事务缺失");
            return ApiResponse::server_error("更新失败");
        }
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建币种写入作用域失败: {}", e);
            return ApiResponse::server_error("更新失败");
        }
    };
    let result = sqlx::query_as::<_, Currency>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&name)
        .bind(&symbol_param)
        .bind(req.exchange_rate)
        .bind(req.is_active)
        .bind(PLATFORM_TENANT_ID)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;
    match result {
        Ok(Some(c)) => ApiResponse::success(c),
        Ok(None) => ApiResponse::not_found("币种不存在"),
        Err(e) => {
            tracing::error!(error = %e, currency_id = %id, "更新币种失败");
            match classify_write_error(&e) {
                400 => ApiResponse::bad_request("币种数据不符合约束（name/symbol/汇率）"),
                _ => ApiResponse::server_error("更新失败"),
            }
        }
    }
}

/// 删除币种
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["finance:currency:delete"])),
    path = "/api/finance/currencies/{id}",
    params(("id" = Uuid, Path, description = "币种 ID")),
    responses(
        (status = 200, description = "删除成功"),
        (status = 404, description = "币种不存在"),
        (status = 409, description = "币种仍被引用"),
    ),
    tag = "FinanceMaster"
)]
pub async fn delete_currency(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<()> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let sql = format!(
        "DELETE FROM {TABLE} WHERE id = $1 \
           AND (tenant_id = $2::uuid OR ($3::uuid IS NOT NULL AND tenant_id = $3::uuid))"
    );
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            tracing::error!("创建币种写入作用域失败: 请求事务缺失");
            return ApiResponse::server_error("删除失败");
        }
    };
    let mut scope = match state.db.scope_with_system(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建币种写入作用域失败: {}", e);
            return ApiResponse::server_error("删除失败");
        }
    };
    let result = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(PLATFORM_TENANT_ID)
        .bind(tenant_id)
        .execute(&mut scope)
        .await;
    match result {
        Ok(r) if r.rows_affected() > 0 => ApiResponse::success(()),
        // 原来这里返回 400「币种不存在」，与 update 的 404 不一致
        Ok(_) => ApiResponse::not_found("币种不存在"),
        Err(e) => {
            tracing::error!(error = %e, currency_id = %id, "删除币种失败");
            match classify_write_error(&e) {
                // 物理删除；被凭证/汇率等表外键引用时给明确原因，而不是「删除失败」400
                409 => ApiResponse::conflict("币种已被业务单据引用，无法删除，请改为停用"),
                _ => ApiResponse::server_error("删除失败"),
            }
        }
    }
}

pub fn create_routes() -> axum::Router<AppState> {
    use axum::routing::{get, put};
    axum::Router::new()
        .route("/currencies", get(list_currencies).post(create_currency))
        .route(
            "/currencies/{id}",
            put(update_currency).delete(delete_currency),
        )
        // 批 40：币种路由挂 finance:currency:read 细码（纵深防御；
        // 写端点在网关层 require_finance_write 已要求 finance:admin）
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:currency:read"),
        ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn test_error_response_carries_code_field() {
        let json = serde_json::to_value(ApiResponse::<()>::error("币种代码不能为空"))
            .expect("response should serialize");
        assert_eq!(json.get("success"), Some(&serde_json::json!(false)));
        assert_eq!(json.get("code"), Some(&serde_json::json!(400)));
        assert_eq!(
            json.get("message"),
            Some(&serde_json::json!("币种代码不能为空"))
        );
    }

    #[test]
    fn test_conflict_and_not_found_codes() {
        let conflict = serde_json::to_value(ApiResponse::<()>::error_with_code(409, "已存在"))
            .expect("response should serialize");
        assert_eq!(conflict.get("success"), Some(&serde_json::json!(false)));
        assert_eq!(conflict.get("code"), Some(&serde_json::json!(409)));

        let not_found = serde_json::to_value(ApiResponse::<()>::error_with_code(404, "不存在"))
            .expect("response should serialize");
        assert_eq!(not_found.get("success"), Some(&serde_json::json!(false)));
        assert_eq!(not_found.get("code"), Some(&serde_json::json!(404)));
    }

    #[test]
    fn test_helper_codes() {
        assert_eq!(ApiResponse::<()>::bad_request("x").code, 400);
        assert_eq!(ApiResponse::<()>::not_found("x").code, 404);
        assert_eq!(ApiResponse::<()>::conflict("x").code, 409);
        assert_eq!(ApiResponse::<()>::server_error("x").code, 500);
        // error 与 bad_request 等价（保留兼容入口）
        assert_eq!(ApiResponse::<()>::error("x").code, 400);
    }

    #[test]
    fn test_validate_code() {
        assert!(validate_code("CNY").is_ok());
        assert!(validate_code("USDT").is_ok());
        assert!(validate_code("").is_err());
        assert!(validate_code("US D").is_err());
        assert!(validate_code("人民币").is_err());
        assert!(validate_code(&"A".repeat(MAX_CODE_CHARS + 1)).is_err());
    }

    #[test]
    fn test_validate_name_and_symbol() {
        assert!(validate_name("人民币").is_ok());
        assert!(validate_name("  ").is_err());
        assert!(validate_name("人\n民币").is_err());
        assert!(validate_name(&"名".repeat(MAX_NAME_CHARS + 1)).is_err());

        assert!(validate_symbol("¥").is_ok());
        assert!(validate_symbol("HK$").is_ok());
        assert!(validate_symbol("a\tb").is_err());
        assert!(validate_symbol(&"$".repeat(MAX_SYMBOL_CHARS + 1)).is_err());
    }

    #[test]
    fn test_validate_exchange_rate() {
        assert!(validate_exchange_rate(1.0).is_ok());
        assert!(validate_exchange_rate(0.047).is_ok());
        assert!(validate_exchange_rate(0.0).is_err());
        assert!(validate_exchange_rate(-1.0).is_err());
        assert!(validate_exchange_rate(f64::INFINITY).is_err());
        assert!(validate_exchange_rate(f64::NAN).is_err());
    }

    #[test]
    fn test_escape_like_neutralizes_wildcards() {
        assert_eq!(escape_like("CNY"), "CNY");
        assert_eq!(escape_like("C%Y"), "C\\%Y");
        assert_eq!(escape_like("C_Y"), "C\\_Y");
        assert_eq!(escape_like("C\\Y"), "C\\\\Y");
    }
}
