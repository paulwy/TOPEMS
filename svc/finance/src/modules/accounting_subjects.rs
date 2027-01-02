//! V321: accounting_subjects 会计科目 CRUD 模块
//!
//! 从 ERP plugin_erp schema 物理迁移到 Finance plugin_finance schema。
//! 提供完整的 CRUD 操作：list/get/create/update/delete。
//!
//! 【状态校正 2027-01-02】此前文件头写着「2026-10-21 线C1 路由已下线，mod.rs 已移除
//! pub mod / merge / openapi 注册，本模块不再挂载」，与仓库事实相反：
//! `modules/mod.rs` 仍有 `pub mod accounting_subjects;` 与
//! `.merge(accounting_subjects::create_routes())`，`openapi.rs` 也仍注册本模块的 5 个端点
//! ——端点在线，仍对外提供服务。科目体系是否收敛到 `finance.core_finance_accounts`
//! 属产品口径变更，未在本模块落地，因此这里不再宣称已下线；真要下线须同时改
//! `modules/mod.rs` 与 `openapi.rs`，另起变更。前端无页面调用本模块端点。

use axum::{
    extract::{Extension, Path, Query, State},
    Json,
};
use serde::{Deserialize, Serialize};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::{get_tenant_id_from_claims, Claims};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::shared::AppState;

// ============================================================================
// 数据模型
// ============================================================================

#[derive(Debug, Serialize, Deserialize, ToSchema, Clone, sqlx::FromRow)]
pub struct AccountingSubject {
    pub id: Uuid,
    pub organization_id: Uuid,
    pub code: String,
    pub name: String,
    pub category: Option<String>,
    pub level: i32,
    pub parent_code: Option<String>,
    pub description: Option<String>,
    pub is_cash_flow: bool,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    pub deleted_at: Option<chrono::DateTime<chrono::Utc>>,
    pub tenant_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateAccountingSubjectRequest {
    pub code: String,
    pub name: String,
    pub category: Option<String>,
    pub level: Option<i32>,
    pub parent_code: Option<String>,
    pub description: Option<String>,
    pub is_cash_flow: Option<bool>,
    pub status: Option<String>,
    // 租户不在此处接收：由认证 claims 派生。此前这里有一个 `tenant_id` 字段，
    // 但写库时被静默丢弃（只有 claims 生效），请求方传了会以为已经生效，属于误导性契约。
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateAccountingSubjectRequest {
    pub name: Option<String>,
    pub category: Option<String>,
    pub level: Option<i32>,
    pub parent_code: Option<String>,
    pub description: Option<String>,
    pub is_cash_flow: Option<bool>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct AccountingSubjectQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub category: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PaginatedAccountingSubjects {
    pub items: Vec<AccountingSubject>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

// ============================================================================
// 通用响应包装
// ============================================================================

#[derive(Debug, Serialize, ToSchema)]
pub struct ApiResponse<T: Serialize> {
    pub success: bool,
    /// 业务码：与 lib/shared-core 的 ApiResponse 对齐。
    /// 之前这个本地结构没有 code 字段，Registry 的状态码归一层
    /// （只认 success=false 且 code ∈ 4xx/5xx）识别不到失败，
    /// 于是「会计科目不存在」一直是 HTTP 200。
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
    fn with_code(success: bool, code: u16, data: Option<T>, message: &str) -> Self {
        Self {
            success,
            code,
            data,
            message: message.to_string(),
        }
    }

    pub fn success(data: T) -> Self {
        Self::with_code(true, 200, Some(data), "操作成功")
    }

    pub fn bad_request(message: &str) -> Self {
        Self::with_code(false, 400, None, message)
    }

    pub fn not_found(message: &str) -> Self {
        Self::with_code(false, 404, None, message)
    }

    pub fn conflict(message: &str) -> Self {
        Self::with_code(false, 409, None, message)
    }

    pub fn server_error(message: &str) -> Self {
        Self::with_code(false, 500, None, message)
    }
}

// ============================================================================
// CRUD Handlers
// ============================================================================

const TABLE: &str = "finance.accounting_subjects";

/// 列清单，与 `AccountingSubject` 字段一一对应。
/// 原来用 `SELECT *`：本表历史上被多次 ALTER 补列（20260918000051 建表、
/// 20261017000002 补 9 列），一旦线上表多出模型未声明的列，`FromRow` 会失败，
/// 或响应体悄悄带出未声明字段。显式列把读写两侧口径钉死。
const COLUMNS: &str = "id, organization_id, code, name, category, level, parent_code, \
     description, is_cash_flow, status, created_at, updated_at, deleted_at, tenant_id";

/// 入参边界，对齐列宽：code varchar(64)、name varchar(128)、category varchar(100)、
/// parent_code varchar(50)、status varchar(20)。超界不让 DB 去截断/报 500，直接 400。
const MAX_CODE_CHARS: usize = 64;
const MAX_NAME_CHARS: usize = 128;
const MAX_CATEGORY_CHARS: usize = 100;
const MAX_PARENT_CODE_CHARS: usize = 50;
const MAX_DESCRIPTION_CHARS: usize = 2000;
const MAX_STATUS_CHARS: usize = 20;
/// 搜索词上限：避免超长模式串把 ILIKE 变成高代价查询。
const MAX_SEARCH_CHARS: usize = 128;
/// 科目层级：一级科目为 1。会计准则下明细一般 4~5 级，这里放到 12 级留余量。
const MIN_LEVEL: i32 = 1;
const MAX_LEVEL: i32 = 12;
/// 分页上限：`(page - 1) * page_size` 在 i64 上会溢出（debug 直接 panic），
/// 且超大 OFFSET 是免费的全表扫，这里封顶。
const MAX_PAGE: i64 = 100_000;

// ============================================================================
// 入参校验与归一
// ============================================================================

fn has_control_chars(s: &str) -> bool {
    s.chars().any(char::is_control)
}

fn validate_len(label: &str, value: &str, max: usize) -> Result<(), String> {
    if value.chars().count() > max {
        return Err(format!("{label}不能超过 {max} 个字符"));
    }
    Ok(())
}

fn validate_optional_len(label: &str, value: Option<&str>, max: usize) -> Result<(), String> {
    match value {
        Some(v) if has_control_chars(v) => Err(format!("{label}不能包含控制字符")),
        Some(v) => validate_len(label, v, max),
        None => Ok(()),
    }
}

fn validate_code(code: &str) -> Result<(), String> {
    if code.is_empty() {
        return Err("科目代码不能为空".to_string());
    }
    if has_control_chars(code) {
        return Err("科目代码不能包含控制字符".to_string());
    }
    validate_len("科目代码", code, MAX_CODE_CHARS)
}

fn validate_name(name: &str) -> Result<(), String> {
    // 空白串同样算空：调用方可能是老数据回放或内部任务，不能只在 handler 里靠 trim 兜。
    if name.trim().is_empty() {
        return Err("科目名称不能为空".to_string());
    }
    if has_control_chars(name) {
        return Err("科目名称不能包含控制字符".to_string());
    }
    validate_len("科目名称", name, MAX_NAME_CHARS)
}

fn validate_level(level: i32) -> Result<(), String> {
    if !(MIN_LEVEL..=MAX_LEVEL).contains(&level) {
        return Err(format!("科目层级须在 {MIN_LEVEL}~{MAX_LEVEL} 之间"));
    }
    Ok(())
}

/// status 只校形态：非空、不超列宽、小写字母/下划线，不在这里枚举词表。
/// 真实 DB 词表是 **2 值** `active`/`disabled`：21 值版本出自
/// `database/migrations/20261202000007_status_check_batch1.sql`，随后被
/// `20261212055622_finance_accounting_subjects_status_check.sql` DROP 并重建为
/// `CHECK (status IN ('active','disabled'))`（账本 `database/migration_manifest.yaml`
/// 记 convalidated=t）。形态合法但词表外的值（如 `rolled_back`）由 DB 23514 拒，
/// 本函数放行是设计——写路径由 `classify_write_error` 映射成 400。
fn validate_status(status: &str) -> Result<(), String> {
    if status.is_empty() {
        return Err("状态不能为空".to_string());
    }
    validate_len("状态", status, MAX_STATUS_CHARS)?;
    if !status.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
        return Err("状态只允许小写字母与下划线".to_string());
    }
    Ok(())
}

/// 可选文本归一：`None` = 不修改；`Some("  ")` = 清空（写 NULL）；`Some(v)` = 写 v。
/// 原实现用 `req.category.or(existing.category)`：`Some("")` 会被当成值写进库，
/// 而想清空又只能传 `null`（= 不修改），于是 category / parent_code / description
/// 一旦有值就永远清不掉。
fn normalize_optional_text(v: Option<String>) -> Option<Option<String>> {
    match v {
        None => None,
        Some(s) => {
            let t = s.trim();
            if t.is_empty() {
                Some(None)
            } else {
                Some(Some(t.to_string()))
            }
        }
    }
}

/// 必填字段的部分更新：`None` = 不修改；`Some("")` = 非法（不能把 name/status 清空）。
fn normalize_required_text(v: Option<String>, field: &str) -> Result<Option<String>, String> {
    match v {
        None => Ok(None),
        Some(s) => {
            let t = s.trim();
            if t.is_empty() {
                Err(format!("{field}不能为空"))
            } else {
                Ok(Some(t.to_string()))
            }
        }
    }
}

/// LIKE/ILIKE 模式转义，配合 `ESCAPE '\'`。
/// 原来直接把用户输入拼成 `%{s}%`：搜 `%` 等于全表扫描，搜 `_` 变成任意单字符通配，
/// 还能用 `%a%b%c%` 构造高代价模式。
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

/// 写路径数据库错误 → HTTP 语义。原来所有写错误一律 400「创建失败/更新失败」，
/// 连真正的 500 也报成 400，前端无从区分「参数不对」和「服务出错」。
fn classify_write_error(e: &sqlx::Error) -> u16 {
    match e.as_database_error() {
        Some(db) if db.is_unique_violation() => 409,
        // 23514 = check_violation（status / level 等被 DB 约束拒绝）
        Some(db) if db.code().as_deref() == Some("23514") => 400,
        // 22001 = string_data_right_truncation：列宽比本文件的常量窄时，别让 PG 抛 500
        Some(db) if db.code().as_deref() == Some("22001") => 400,
        _ => 500,
    }
}

/// 列表查询（支持分页、搜索、筛选）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:accounting_subject:read"])),
    path = "/api/finance/accounting-subjects",
    params(AccountingSubjectQuery),
    responses(
        (status = 200, description = "查询成功", body = PaginatedAccountingSubjects),
    ),
    tag = "Accounting"
)]
pub async fn list_accounting_subjects(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<AccountingSubjectQuery>,
) -> ApiResponse<PaginatedAccountingSubjects> {
    let page = query.page.unwrap_or(1).clamp(1, MAX_PAGE);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1).saturating_mul(page_size);

    // 固定占位符：search $1，category $2，status $3，tenant $4（data 另加 limit $5 / offset $6）
    let search = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let truncated: String = s.chars().take(MAX_SEARCH_CHARS).collect();
            format!("%{}%", escape_like(&truncated))
        });
    let category = query
        .category
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let status = query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    // 租户谓词：claims 无租户（系统调用/无租户 token）时不限制，保持既有行为；
    // tenant_id IS NULL 的行是 V321 从 plugin_erp 平移时留下的共享行，不能让它们消失。
    let tenant_id = get_tenant_id_from_claims(&claims);

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            tracing::error!("创建会计科目查询作用域失败: 请求事务缺失");
            return ApiResponse::server_error("查询失败");
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建会计科目查询作用域失败: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };

    // 总数查询
    let count_sql = "SELECT COUNT(*) FROM finance.accounting_subjects WHERE deleted_at IS NULL AND ($1::text IS NULL OR code ILIKE $1 ESCAPE '\\' OR name ILIKE $1 ESCAPE '\\') AND ($2::text IS NULL OR category = $2) AND ($3::text IS NULL OR status = $3) AND ($4::uuid IS NULL OR tenant_id IS NULL OR tenant_id = $4)";
    let total: i64 = match sqlx::query_scalar::<_, i64>(count_sql)
        .bind(search.as_deref())
        .bind(category)
        .bind(status)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询会计科目总数失败: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };

    // 分页查询
    let data_sql = "SELECT id, organization_id, code, name, category, level, parent_code, description, is_cash_flow, status, created_at, updated_at, deleted_at, tenant_id FROM finance.accounting_subjects WHERE deleted_at IS NULL AND ($1::text IS NULL OR code ILIKE $1 ESCAPE '\\' OR name ILIKE $1 ESCAPE '\\') AND ($2::text IS NULL OR category = $2) AND ($3::text IS NULL OR status = $3) AND ($4::uuid IS NULL OR tenant_id IS NULL OR tenant_id = $4) ORDER BY code ASC LIMIT $5 OFFSET $6";

    let items = match sqlx::query_as::<_, AccountingSubject>(data_sql)
        .bind(search.as_deref())
        .bind(category)
        .bind(status)
        .bind(tenant_id)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await
    {
        Ok(items) => items,
        Err(e) => {
            tracing::error!("查询会计科目列表失败: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };
    ApiResponse::success(PaginatedAccountingSubjects {
        items,
        total,
        page,
        page_size,
    })
}

/// 根据 ID 获取单个会计科目
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:accounting_subject:read"])),
    path = "/api/finance/accounting-subjects/{id}",
    params(("id" = Uuid, Path, description = "会计科目 ID")),
    responses(
        (status = 200, description = "查询成功", body = AccountingSubject),
        (status = 404, description = "未找到"),
    ),
    tag = "Accounting"
)]
pub async fn get_accounting_subject(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<AccountingSubject> {
    let sql = format!(
        "SELECT {COLUMNS} FROM {TABLE} WHERE id = $1 AND deleted_at IS NULL \
         AND ($2::uuid IS NULL OR tenant_id IS NULL OR tenant_id = $2)"
    );
    let tenant_id = get_tenant_id_from_claims(&claims);

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            tracing::error!("创建会计科目查询作用域失败: 请求事务缺失");
            return ApiResponse::server_error("查询失败");
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建会计科目查询作用域失败: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };
    let result = sqlx::query_as::<_, AccountingSubject>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;
    match result {
        Ok(Some(subject)) => ApiResponse::success(subject),
        Ok(None) => ApiResponse::not_found("会计科目不存在"),
        Err(e) => {
            tracing::error!("查询会计科目失败: {}", e);
            ApiResponse::server_error("查询失败")
        }
    }
}

/// 创建会计科目
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:accounting_subject:create"])),
    path = "/api/finance/accounting-subjects",
    request_body = CreateAccountingSubjectRequest,
    responses(
        (status = 200, description = "创建成功", body = AccountingSubject),
        (status = 409, description = "科目代码已存在"),
    ),
    tag = "Accounting"
)]
pub async fn create_accounting_subject(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateAccountingSubjectRequest>,
) -> ApiResponse<AccountingSubject> {
    // 租户由认证 claims 派生（对齐仓内其他写路径），不再信任请求体 tenant_id，防越权跨租户写入。
    let tenant_id = get_tenant_id_from_claims(&claims);

    let code = req.code.trim().to_string();
    let name = req.name.trim().to_string();
    if let Err(msg) = validate_code(&code).and_then(|_| validate_name(&name)) {
        return ApiResponse::bad_request(&msg);
    }

    let category = req
        .category
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let parent_code = req
        .parent_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let description = req
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if let Err(msg) = validate_optional_len("科目分类", category.as_deref(), MAX_CATEGORY_CHARS)
        .and_then(|_| {
            validate_optional_len(
                "上级科目代码",
                parent_code.as_deref(),
                MAX_PARENT_CODE_CHARS,
            )
        })
        .and_then(|_| {
            validate_optional_len("科目说明", description.as_deref(), MAX_DESCRIPTION_CHARS)
        })
    {
        return ApiResponse::bad_request(&msg);
    }

    let level = req.level.unwrap_or(1);
    if let Err(msg) = validate_level(level) {
        return ApiResponse::bad_request(&msg);
    }
    let status = req
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("active")
        .to_string();
    if let Err(msg) = validate_status(&status) {
        return ApiResponse::bad_request(&msg);
    }
    let is_cash_flow = req.is_cash_flow.unwrap_or(false);
    // organization_id 目前无来源：Claims 里只有 tenant_id / department_id / position_id，
    // 没有 organization_id；列本身也是 `NOT NULL DEFAULT gen_random_uuid()`（20261017000002）。
    // 这里显式沿用同一语义，等组织维度接上后改从 claims 取。
    let org_id = Uuid::new_v4();

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            tracing::error!("创建会计科目写入作用域失败: 请求事务缺失");
            return ApiResponse::server_error("创建失败");
        }
    };

    // 同租户内 code 重复预检：表上只有 `idx_accounting_subjects_code` 普通索引，
    // 没有 (tenant_id, code) 唯一约束，不预检就会写出重复科目——
    // 报表按 code JOIN 时同一科目会被成倍放大（financial_reports 正是按 code 关联）。
    let dup_sql = "SELECT 1 FROM finance.accounting_subjects WHERE code = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR tenant_id IS NULL OR tenant_id = $2) LIMIT 1";
    let dup = {
        let mut read_scope = match state.db.scope_with(&mut *txn).await {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("创建会计科目查询作用域失败: {}", e);
                return ApiResponse::server_error("创建失败");
            }
        };
        sqlx::query_scalar::<_, i32>(dup_sql)
            .bind(&code)
            .bind(tenant_id)
            .fetch_optional(&mut read_scope)
            .await
    };
    match dup {
        Ok(Some(_)) => return ApiResponse::conflict("科目代码已存在"),
        Ok(None) => {}
        Err(e) => {
            tracing::error!(error = %e, code = %code, "会计科目重复校验失败");
            return ApiResponse::server_error("创建失败");
        }
    }

    let sql = format!(
        r#"INSERT INTO {TABLE} (organization_id, code, name, category, level, parent_code, description, is_cash_flow, status, tenant_id)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
           RETURNING {COLUMNS}"#
    );

    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建会计科目写入作用域失败: {}", e);
            return ApiResponse::server_error("创建失败");
        }
    };
    let result = sqlx::query_as::<_, AccountingSubject>(sqlx::AssertSqlSafe(sql))
        .bind(org_id)
        .bind(&code)
        .bind(&name)
        .bind(&category)
        .bind(level)
        .bind(&parent_code)
        .bind(&description)
        .bind(is_cash_flow)
        .bind(&status)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await;
    match result {
        Ok(subject) => ApiResponse::success(subject),
        Err(e) => {
            tracing::error!(error = %e, code = %code, "创建会计科目失败");
            match classify_write_error(&e) {
                409 => ApiResponse::conflict("科目代码已存在"),
                400 => ApiResponse::bad_request("科目数据不符合约束（level/status 取值）"),
                _ => ApiResponse::server_error("创建失败"),
            }
        }
    }
}

/// 更新会计科目
#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:accounting_subject:update"])),
    path = "/api/finance/accounting-subjects/{id}",
    params(("id" = Uuid, Path, description = "会计科目 ID")),
    request_body = UpdateAccountingSubjectRequest,
    responses(
        (status = 200, description = "更新成功", body = AccountingSubject),
        (status = 404, description = "未找到"),
    ),
    tag = "Accounting"
)]
pub async fn update_accounting_subject(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateAccountingSubjectRequest>,
) -> ApiResponse<AccountingSubject> {
    let tenant_id = get_tenant_id_from_claims(&claims);

    // 先查询现有记录（带租户谓词：否则可以用任意租户的 id 改到别人的科目）
    let existing_sql = format!(
        "SELECT {COLUMNS} FROM {TABLE} WHERE id = $1 AND deleted_at IS NULL \
         AND ($2::uuid IS NULL OR tenant_id IS NULL OR tenant_id = $2)"
    );
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            tracing::error!("创建会计科目查询作用域失败: 请求事务缺失");
            return ApiResponse::server_error("查询失败");
        }
    };
    let mut read_scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建会计科目查询作用域失败: {}", e);
            return ApiResponse::server_error("查询失败");
        }
    };
    let existing: Option<AccountingSubject> =
        match sqlx::query_as::<_, AccountingSubject>(sqlx::AssertSqlSafe(existing_sql))
            .bind(id)
            .bind(tenant_id)
            .fetch_optional(&mut read_scope)
            .await
        {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("查询会计科目失败: {}", e);
                return ApiResponse::server_error("查询失败");
            }
        };
    drop(read_scope);

    let Some(existing) = existing else {
        return ApiResponse::not_found("会计科目不存在");
    };

    // 必填字段：不能清空
    let name = match normalize_required_text(req.name, "科目名称") {
        Ok(Some(v)) => {
            if let Err(msg) = validate_name(&v) {
                return ApiResponse::bad_request(&msg);
            }
            v
        }
        Ok(None) => existing.name,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let status = match normalize_required_text(req.status, "状态") {
        Ok(Some(v)) => {
            if let Err(msg) = validate_status(&v) {
                return ApiResponse::bad_request(&msg);
            }
            v
        }
        Ok(None) => existing.status,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

    // 可选字段：`null`/缺省 = 不修改；空串 = 清空
    let category = match normalize_optional_text(req.category) {
        Some(v) => v,
        None => existing.category,
    };
    let parent_code = match normalize_optional_text(req.parent_code) {
        Some(v) => v,
        None => existing.parent_code,
    };
    let description = match normalize_optional_text(req.description) {
        Some(v) => v,
        None => existing.description,
    };
    if let Err(msg) = validate_optional_len("科目分类", category.as_deref(), MAX_CATEGORY_CHARS)
        .and_then(|_| {
            validate_optional_len(
                "上级科目代码",
                parent_code.as_deref(),
                MAX_PARENT_CODE_CHARS,
            )
        })
        .and_then(|_| {
            validate_optional_len("科目说明", description.as_deref(), MAX_DESCRIPTION_CHARS)
        })
    {
        return ApiResponse::bad_request(&msg);
    }

    let level = req.level.unwrap_or(existing.level);
    if let Err(msg) = validate_level(level) {
        return ApiResponse::bad_request(&msg);
    }
    let is_cash_flow = req.is_cash_flow.unwrap_or(existing.is_cash_flow);

    let sql = format!(
        r#"UPDATE {TABLE} SET name = $1, category = $2, level = $3, parent_code = $4,
           description = $5, is_cash_flow = $6, status = $7, updated_at = NOW()
           WHERE id = $8 AND deleted_at IS NULL
             AND ($9::uuid IS NULL OR tenant_id IS NULL OR tenant_id = $9)
           RETURNING {COLUMNS}"#
    );

    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建会计科目写入作用域失败: {}", e);
            return ApiResponse::server_error("更新失败");
        }
    };
    let result = sqlx::query_as::<_, AccountingSubject>(sqlx::AssertSqlSafe(sql))
        .bind(&name)
        .bind(&category)
        .bind(level)
        .bind(&parent_code)
        .bind(&description)
        .bind(is_cash_flow)
        .bind(&status)
        .bind(id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await;
    match result {
        Ok(subject) => ApiResponse::success(subject),
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("会计科目不存在"),
        Err(e) => {
            tracing::error!(error = %e, subject_id = %id, "更新会计科目失败");
            match classify_write_error(&e) {
                409 => ApiResponse::conflict("科目代码已存在"),
                400 => ApiResponse::bad_request("科目数据不符合约束（level/status 取值）"),
                _ => ApiResponse::server_error("更新失败"),
            }
        }
    }
}

/// 删除会计科目（软删除）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["finance:accounting_subject:delete"])),
    path = "/api/finance/accounting-subjects/{id}",
    params(("id" = Uuid, Path, description = "会计科目 ID")),
    responses(
        (status = 200, description = "删除成功"),
        (status = 404, description = "未找到"),
    ),
    tag = "Accounting"
)]
pub async fn delete_accounting_subject(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = get_tenant_id_from_claims(&claims);
    let sql = format!(
        "UPDATE {TABLE} SET deleted_at = NOW(), updated_at = NOW() \
         WHERE id = $1 AND deleted_at IS NULL \
           AND ($2::uuid IS NULL OR tenant_id IS NULL OR tenant_id = $2)"
    );

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            tracing::error!("创建会计科目写入作用域失败: 请求事务缺失");
            return ApiResponse::server_error("删除失败");
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("创建会计科目写入作用域失败: {}", e);
            return ApiResponse::server_error("删除失败");
        }
    };
    let result = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(tenant_id)
        .execute(&mut scope)
        .await;
    match result {
        Ok(result) => {
            if result.rows_affected() > 0 {
                ApiResponse::success(serde_json::json!({"id": id.to_string()}))
            } else {
                ApiResponse::not_found("会计科目不存在")
            }
        }
        Err(e) => {
            tracing::error!(error = %e, subject_id = %id, "删除会计科目失败");
            ApiResponse::server_error("删除失败")
        }
    }
}

// ============================================================================
// 路由注册
// ============================================================================

pub fn create_routes() -> axum::Router<AppState> {
    use axum::routing::get;
    axum::Router::new()
        .route(
            "/accounting-subjects",
            get(list_accounting_subjects).post(create_accounting_subject),
        )
        .route(
            "/accounting-subjects/{id}",
            get(get_accounting_subject)
                .put(update_accounting_subject)
                .delete(delete_accounting_subject),
        )
        // 批 40：科目路由挂 finance:accounting_subject:read 细码（纵深防御；
        // 写端点在网关层 require_finance_write 已要求 finance:admin）。
        // 说明：该 layer 对所有方法生效，因此写请求同样需要持有 read 码——
        // 这是既有授权口径（20261202000004 补 read 码时就按「已持有 update 的角色」
        // 一并授予），本次不改动鉴权行为。
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:accounting_subject:read"),
        ))
}

// ============================================================================
// 工具函数：根据 code 查询科目名称（供 ERP opening_balance 等跨服务调用）
// ============================================================================

/// 按 code 取科目名称。
///
/// 注意：这是跨服务工具函数，**不带租户谓词**——调用方（ERP 期初余额）手里只有 code，
/// 且历史上科目是全局共享数据。多租户各自建同名 code 时这里会命中任意一条，
/// 真要接多租户必须由调用方连同 tenant 一起传进来（当前仓内无调用方）。
pub async fn get_subject_name_by_code<'e, E>(executor: E, code: &str) -> Option<String>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    let sql = format!("SELECT name FROM {TABLE} WHERE code = $1 AND deleted_at IS NULL LIMIT 1");

    match sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(code)
        .fetch_optional(executor)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(error = %e, code = %code, "查询会计科目名称失败，按无名称返回");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_accounting_subject_serialization() {
        let subject = AccountingSubject {
            id: Uuid::new_v4(),
            organization_id: Uuid::new_v4(),
            code: "1001".to_string(),
            name: "库存现金".to_string(),
            category: Some("asset".to_string()),
            level: 1,
            parent_code: None,
            description: Some("现金科目".to_string()),
            is_cash_flow: true,
            status: "active".to_string(),
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
            deleted_at: None,
            tenant_id: None,
        };
        let json = serde_json::to_value(&subject).unwrap();
        assert_eq!(json["code"], "1001");
        assert_eq!(json["name"], "库存现金");
        assert_eq!(json["category"], "asset");
        assert_eq!(json["level"], 1);
        assert_eq!(json["is_cash_flow"], true);
        assert_eq!(json["status"], "active");
    }

    #[test]
    fn test_create_accounting_subject_request_deserialize() {
        let json = r#"{
            "code": "1002",
            "name": "银行存款",
            "category": "asset",
            "level": 1,
            "description": "银行存款科目",
            "is_cash_flow": true,
            "status": "active"
        }"#;
        let request: CreateAccountingSubjectRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.code, "1002");
        assert_eq!(request.name, "银行存款");
        assert_eq!(request.category.as_deref(), Some("asset"));
        assert_eq!(request.level, Some(1));
        assert_eq!(request.is_cash_flow, Some(true));
        assert_eq!(request.status.as_deref(), Some("active"));
    }

    #[test]
    fn test_create_accounting_subject_request_minimal() {
        let json = r#"{"code": "1003", "name": "其他货币资金"}"#;
        let request: CreateAccountingSubjectRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.code, "1003");
        assert_eq!(request.name, "其他货币资金");
        assert!(request.category.is_none());
        assert!(request.level.is_none());
        assert!(request.is_cash_flow.is_none());
        assert!(request.status.is_none());
    }

    /// 请求体里的 tenant_id 已移除：传了也不会被解析进来，避免「传了却不生效」的误导。
    #[test]
    fn test_create_request_ignores_tenant_id_in_body() {
        let json = r#"{"code": "1004", "name": "临时科目", "tenant_id": "00000000-0000-0000-0000-0000000000ff"}"#;
        let request: CreateAccountingSubjectRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.code, "1004");
    }

    #[test]
    fn test_update_accounting_subject_request_deserialize() {
        let json = r#"{"name": "更新名称", "status": "inactive"}"#;
        let request: UpdateAccountingSubjectRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.name.as_deref(), Some("更新名称"));
        assert_eq!(request.status.as_deref(), Some("inactive"));
        assert!(request.category.is_none());
    }

    #[test]
    fn test_accounting_subject_query_deserialize() {
        let json = r#"{"page": 1, "page_size": 20, "search": "现金", "category": "asset", "status": "active"}"#;
        let query: AccountingSubjectQuery = serde_json::from_str(json).unwrap();
        assert_eq!(query.page, Some(1));
        assert_eq!(query.page_size, Some(20));
        assert_eq!(query.search.as_deref(), Some("现金"));
        assert_eq!(query.category.as_deref(), Some("asset"));
        assert_eq!(query.status.as_deref(), Some("active"));
    }

    #[test]
    fn test_paginated_accounting_subjects_serialization() {
        let paginated = PaginatedAccountingSubjects {
            items: vec![],
            total: 0,
            page: 1,
            page_size: 20,
        };
        let json = serde_json::to_value(&paginated).unwrap();
        assert_eq!(json["total"], 0);
        assert_eq!(json["page"], 1);
        assert_eq!(json["page_size"], 20);
        assert!(json["items"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_escape_like_neutralizes_wildcards() {
        assert_eq!(escape_like("1001"), "1001");
        assert_eq!(escape_like("100%"), "100\\%");
        assert_eq!(escape_like("a_b"), "a\\_b");
        assert_eq!(escape_like("c\\d"), "c\\\\d");
        // 通配符全开的老写法：`%a%b%` 会被转义成字面量，不再放大成全表扫描模式
        assert_eq!(escape_like("%a%b%"), "\\%a\\%b\\%");
    }

    #[test]
    fn test_normalize_optional_text_distinguishes_clear_from_keep() {
        // 缺省 / null = 不修改
        assert_eq!(normalize_optional_text(None), None);
        // 空串 / 纯空白 = 清空
        assert_eq!(normalize_optional_text(Some(String::new())), Some(None));
        assert_eq!(normalize_optional_text(Some("   ".to_string())), Some(None));
        // 有值 = 写值（并 trim）
        assert_eq!(
            normalize_optional_text(Some("  asset  ".to_string())),
            Some(Some("asset".to_string()))
        );
    }

    #[test]
    fn test_normalize_required_text_rejects_blank() {
        assert_eq!(normalize_required_text(None, "科目名称"), Ok(None));
        assert!(normalize_required_text(Some("  ".to_string()), "科目名称").is_err());
        assert_eq!(
            normalize_required_text(Some(" 现金 ".to_string()), "科目名称"),
            Ok(Some("现金".to_string()))
        );
    }

    #[test]
    fn test_validate_code_and_name() {
        assert!(validate_code("1001").is_ok());
        assert!(validate_code("1001.01").is_ok());
        assert!(validate_code("").is_err());
        assert!(validate_code("a\nb").is_err());
        assert!(validate_code(&"9".repeat(MAX_CODE_CHARS + 1)).is_err());

        assert!(validate_name("库存现金").is_ok());
        assert!(validate_name("  ").is_err());
        assert!(validate_name(&"名".repeat(MAX_NAME_CHARS + 1)).is_err());
    }

    #[test]
    fn test_validate_level_bounds() {
        assert!(validate_level(1).is_ok());
        assert!(validate_level(12).is_ok());
        assert!(validate_level(0).is_err());
        assert!(validate_level(-1).is_err());
        assert!(validate_level(13).is_err());
    }

    #[test]
    fn test_validate_status_shape() {
        // DB 真实词表只有 active/disabled 两值，其余形态合法的值由 DB 23514 拒
        assert!(validate_status("active").is_ok());
        assert!(validate_status("disabled").is_ok());
        assert!(validate_status("rolled_back").is_ok()); // 仅形态：词表判定留给 DB
        assert!(validate_status("").is_err());
        // 大写/带空格交给 DB CHECK 之前先拒掉
        assert!(validate_status("Active").is_err());
        assert!(validate_status("in active").is_err());
        assert!(validate_status(&"a".repeat(MAX_STATUS_CHARS + 1)).is_err());
    }

    #[test]
    fn test_validate_optional_len() {
        assert!(validate_optional_len("科目分类", None, 4).is_ok());
        assert!(validate_optional_len("科目分类", Some("asset"), 4).is_err());
        assert!(validate_optional_len("科目分类", Some("a\tb"), 10).is_err());
    }

    #[test]
    fn test_columns_match_model_field_count() {
        // COLUMNS 与 AccountingSubject 字段一一对应：14 个字段 / 14 个列名
        let cols: Vec<&str> = COLUMNS.split(',').map(str::trim).collect();
        assert_eq!(
            cols.len(),
            14,
            "COLUMNS 数量应与 AccountingSubject 字段一致"
        );
        for expect in [
            "id",
            "organization_id",
            "code",
            "name",
            "category",
            "level",
            "parent_code",
            "description",
            "is_cash_flow",
            "status",
            "created_at",
            "updated_at",
            "deleted_at",
            "tenant_id",
        ] {
            assert!(cols.contains(&expect), "COLUMNS 缺少 {expect}");
        }
    }
}
