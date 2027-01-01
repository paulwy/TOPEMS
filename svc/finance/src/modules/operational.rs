//! V35.0 Phase 3: 运营财务模块（费用/预算/应收/应付）
//!
//! 从 ERP 迁移到 Finance 服务，共享同一数据库。
//! 使用 serde_json::Value 避免重复定义模型，直接查询现有表。

use std::str::FromStr;
use topems_shared_boundary::only_own_schema_query;

use axum::{
    extract::{Extension, Json, Path, Query, State},
    Router,
};
use chrono::{Datelike, TimeZone, Utc};
use rust_decimal::Decimal;
use serde_json::{json, Value};
use sqlx::Row;
use uuid::Uuid;

/// 从 JSON 请求体解析金额为 Decimal：优先字符串精确解析，回退数值 f64 保留；缺省 ZERO。
/// 落库保持 numeric 精度，避免 f64 尾差。
/// 兼容三种日期口径：RFC3339 / `YYYY-MM-DD HH:MM:SS` / `YYYY-MM-DD`（前端 date 字段只发日期）
fn parse_flexible_date(raw: &str) -> Option<chrono::DateTime<Utc>> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S") {
        return Some(Utc.from_utc_datetime(&naive));
    }
    if let Ok(date) = chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
        return Some(Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0)?));
    }
    None
}

/// 业务“哪一天”日期归一为 `chrono::NaiveDate`：兼容 RFC3339 / `YYYY-MM-DD HH:MM:SS` / `YYYY-MM-DD`。
/// 类 1 M2 起 invoice_date / due_date 落 `date` 列，历史前端仍可能发 `...T00:00:00Z`，
/// 这里保留三种口径的兼容解析，避免日期被静默丢弃成 NULL。
fn parse_business_date(raw: &str) -> Option<chrono::NaiveDate> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw) {
        return Some(dt.date_naive());
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S") {
        return Some(naive.date());
    }
    chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d").ok()
}

/// 可选金额：字段缺失或显式 `null` → `Ok(None)`，语义是「保留库内现值」；
/// 字段存在但无法解析为 Decimal → `Err`，由调用方回 400。
///
/// 旧实现（`amount_decimal`）对所有解析失败一律回退 `ZERO`，于是三个 PUT 端点
/// （expenses / receivables / payables）在请求体不带 `amount` 时会把既有金额写成 0 ——
/// 前端 `updateSalesInvoice(id, data: Partial<...>)` 明确允许部分字段提交，这条路径可达。
fn optional_amount(req: &Value, key: &str) -> Result<Option<Decimal>, String> {
    match req.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_str()
            .and_then(|s| Decimal::from_str(s.trim()).ok())
            .or_else(|| v.as_f64().and_then(Decimal::from_f64_retain))
            .map(Some)
            .ok_or_else(|| format!("{key} 必须是数字")),
    }
}

/// 创建路径的本金金额：必须存在且为正数（0 元单据在账龄、核销、预算占用里都无意义）。
fn required_positive_amount(req: &Value, key: &str) -> Result<Decimal, String> {
    match optional_amount(req, key)? {
        None => Err(format!("{key} 不能为空")),
        Some(v) if v <= Decimal::ZERO => Err(format!("{key} 必须大于 0")),
        Some(v) => Ok(v),
    }
}

/// 已收 / 已付金额：允许 0（尚未收款），不允许负数。
fn optional_non_negative_amount(req: &Value, key: &str) -> Result<Option<Decimal>, String> {
    match optional_amount(req, key)? {
        Some(v) if v < Decimal::ZERO => Err(format!("{key} 不能为负数")),
        other => Ok(other),
    }
}

/// 票据张数：限定 0..=10000。旧实现 `as i32` 直接截断，超大值会静默变成负数或回绕。
fn optional_receipt_count(req: &Value) -> Result<Option<i32>, String> {
    match req.get("receipt_count") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .filter(|n| (0..=10_000).contains(n))
            .and_then(|n| i32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| "receipt_count 必须是 0..=10000 的整数".to_string()),
    }
}

/// 整数字段（数值与字符串双兼容）：`fiscal_year` 前端既发 `2026` 也发 `"2026"`，
/// 旧实现只认字符串，数字入参会被静默丢弃并保留库内旧年度。
fn json_i32(req: &Value, key: &str) -> Option<i32> {
    req.get(key).and_then(|v| {
        v.as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i32>().ok()))
    })
}

/// 读路径租户：与费用区 B351 口径一致 —— 必须携带可解析且非 nil 的 `claims.tenant_id`。
/// 原来预算 / 应收 / 应付六个读端点把 `claims` 弃用为 `_claims`、只靠 RLS，
/// 一旦 RLS 系统通道或策略被放宽（超管、服务身份、迁移脚本）就跨租户可见。
fn resolve_read_tenant(claims: &Claims) -> Result<Uuid, (u16, String)> {
    match topems_shared_auth::middleware::tenant::try_tenant_id_from_claims(claims) {
        Ok(t) if !t.is_nil() => Ok(t),
        Ok(_) => Err((400, "缺少租户上下文".to_string())),
        Err(e) => Err(e),
    }
}

/// `erp_receivables` / `erp_payables` 的 `settlement_status` 合法取值。
/// 账龄（`aging.rs`、`receivable.rs`、`payable.rs`）按 `IN ('unpaid','partial')` 统计、
/// 核销写入 `written_off`、结清为 `paid`；写入侧此前完全不校验，
/// 任意字符串都会落库并让该单据从账龄报表里凭空消失。
const SETTLEMENT_STATUSES: [&str; 4] = ["unpaid", "partial", "paid", "written_off"];

fn validate_settlement_status(raw: &str) -> Result<String, String> {
    let value = raw.trim().to_ascii_lowercase();
    if SETTLEMENT_STATUSES.contains(&value.as_str()) {
        Ok(value)
    } else {
        Err(format!(
            "settlement_status 仅支持 {}",
            SETTLEMENT_STATUSES.join("/")
        ))
    }
}

use crate::modules::budget_status::BudgetStatus;
use crate::modules::expense_status::{normalize_expense, ExpenseStatus};
use crate::services::finance::erp_ar_ap_status::ErpLedgerStatus;

/// 应收应付页列表的台账状态筛选：active/inactive/archived；空值或 all 视为不过滤。
fn parse_ledger_filter(raw: Option<&str>) -> Result<Option<String>, ()> {
    match raw.map(str::trim) {
        None | Some("") | Some("all") => Ok(None),
        Some(value) => ErpLedgerStatus::from_db_str(value)
            .map(|status| Some(status.as_str().to_string()))
            .ok_or(()),
    }
}
use crate::shared::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::response::{PaginatedResponse, PaginationParams};

// ==================== 费用报销（Expenses）====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:expense:read"])),
    path = "/expenses",
    tag = "Expense",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页数量"),
        ("search" = Option<String>, Query, description = "搜索关键词"),
        ("status" = Option<String>, Query, description = "状态"),
    ),
    responses(
        (status = 200, description = "获取费用列表成功", body = ApiResponse<PaginatedResponse<Value>>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_expenses(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<PaginationParams>,
) -> ApiResponse<PaginatedResponse<Value>> {
    // B351：显式租户谓词。此前只靠 RLS，缺上下文时静默查空或跨租户可见。
    let tenant_id = match topems_shared_auth::middleware::tenant::try_tenant_id_from_claims(&claims)
    {
        Ok(t) if !t.is_nil() => t,
        Ok(_) => return ApiResponse::bad_request("缺少租户上下文"),
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter = match params
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(raw) => match normalize_expense(raw) {
            Some(status) => Some(status),
            None => {
                return ApiResponse::bad_request(
                    "status 仅支持 draft/submitted/approved/rejected/paid",
                )
            }
        },
    };
    let status_value = status_filter.map(|s| s.as_str());
    let status_aliases = status_filter.map(|s| s.legacy_aliases()).unwrap_or(&[]);

    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let rows = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT id, expense_number, applicant_name, department_id, expense_type, amount,
                  description, expense_date, receipt_count, status, approver_id, approved_at,
                  reimbursed_at, currency, sub_category, project_id, employee_id, payment_method, voucher_id,
                  created_at, updated_at
           FROM finance.expenses
           WHERE deleted_at IS NULL AND tenant_id = $6::uuid
             AND ($1::text IS NULL OR expense_number ILIKE $1 OR applicant_name ILIKE $1)
             AND ($2::text IS NULL OR status = $2 OR status = ANY($5::text[]))
           ORDER BY created_at DESC LIMIT $3 OFFSET $4"#
    ))
    .bind(&search_pattern)
    .bind(status_value)
    .bind(page_size)
    .bind(offset)
    .bind(status_aliases.to_vec())
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let items: Vec<Value> = rows.iter().map(row_to_expense_json).collect();
            let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
                "finance",
                r#"SELECT COUNT(*) FROM finance.expenses
                   WHERE deleted_at IS NULL AND tenant_id = $4::uuid
                     AND ($1::text IS NULL OR expense_number ILIKE $1 OR applicant_name ILIKE $1)
                     AND ($2::text IS NULL OR status = $2 OR status = ANY($3::text[]))"#
            ))
            .bind(&search_pattern)
            .bind(status_value)
            .bind(status_aliases.to_vec())
            .bind(tenant_id)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("费用报销列表总数统计失败: {}", e);
                    return ApiResponse::server_error("获取费用报销列表失败");
                }
            };
            ApiResponse::success(
                PaginatedResponse::new(items, total, page, page_size),
                "获取费用报销列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取费用报销列表失败: {}", e);
            ApiResponse::server_error("获取费用报销列表失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:expense:create"])),
    path = "/expenses",
    tag = "Expense",
    request_body = Value,
    responses(
        (status = 200, description = "创建费用报销成功", body = ApiResponse<Value>),
        (status = 400, description = "参数错误"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn create_expense(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Json(req): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = match resolve_create_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let id = Uuid::new_v4();
    let now = Utc::now();
    let expense_number = req
        .get("expense_number")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if expense_number.is_empty() {
        return ApiResponse::bad_request("报销编号不能为空");
    }

    // applicant_name 为 DB NOT NULL 列，缺失时须在入口返回 400，
    // 否则 NULL 绑定触发约束违反、只能回落到 500（真实错误被 tracing 吞掉）
    let applicant_name = req
        .get("applicant_name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(applicant_name) = applicant_name else {
        return ApiResponse::bad_request("申请人不能为空");
    };

    let status = match req.get("status").and_then(|v| v.as_str()) {
        None => ExpenseStatus::Draft,
        Some(raw) => match normalize_expense(raw) {
            Some(status @ (ExpenseStatus::Draft | ExpenseStatus::Submitted)) => status,
            Some(_) => return ApiResponse::bad_request("新建费用报销仅支持 draft/submitted"),
            None => {
                return ApiResponse::bad_request(
                    "status 仅支持 draft/submitted/approved/rejected/paid",
                )
            }
        },
    };

    // 金额必填且为正：旧实现缺省落 0，会生成一张 0 元报销单（账龄、审批流都无从判断）
    let amount = match required_positive_amount(&req, "amount") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let receipt_count = match optional_receipt_count(&req) {
        Ok(v) => v.unwrap_or(0),
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"INSERT INTO finance.expenses (id, expense_number, applicant_name, department_id, expense_type,
                                  amount, description, expense_date, receipt_count, status,
                                  created_at, updated_at, tenant_id)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
           RETURNING id, expense_number, applicant_name, department_id, expense_type, amount,
                     description, expense_date, receipt_count, status, approver_id, approved_at,
                     reimbursed_at, created_at, updated_at"#
    ))
    .bind(id)
    .bind(expense_number)
    .bind(applicant_name)
    .bind(
        req.get("department_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok()),
    )
    .bind(req.get("expense_type").and_then(|v| v.as_str()))
    .bind(amount)
    .bind(req.get("description").and_then(|v| v.as_str()))
    .bind(
        req.get("expense_date")
            .and_then(|v| v.as_str())
            .and_then(parse_flexible_date),
    )
    .bind(receipt_count)
    .bind(status.as_str())
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let row = match result {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("创建费用报销失败: {}", e);
            return ApiResponse::server_error("费用报销创建失败");
        }
    };
    ApiResponse::success(row_to_expense_json(&row), "费用报销创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:expense:read"])),
    path = "/expenses/{id}",
    tag = "Expense",
    params(("id" = Uuid, Path, description = "费用ID")),
    responses(
        (status = 200, description = "获取费用成功", body = ApiResponse<Value>),
        (status = 404, description = "费用不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_expense(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Value> {
    // B351：单条读同样必须带租户，跨租户 ID 一律 404。
    let tenant_id = match topems_shared_auth::middleware::tenant::try_tenant_id_from_claims(&claims)
    {
        Ok(t) if !t.is_nil() => t,
        Ok(_) => return ApiResponse::bad_request("缺少租户上下文"),
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT id, expense_number, applicant_name, department_id, expense_type, amount,
                  description, expense_date, receipt_count, status, approver_id, approved_at,
                  reimbursed_at, created_at, updated_at
           FROM finance.expenses WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"#
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("获取费用报销失败: {}", e);
            return ApiResponse::server_error("获取费用报销失败");
        }
    };
    match result {
        Some(row) => ApiResponse::success(row_to_expense_json(&row), "获取费用报销成功"),
        None => ApiResponse::not_found("费用报销不存在"),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:expense:update"])),
    path = "/expenses/{id}",
    tag = "Expense",
    params(("id" = Uuid, Path, description = "费用ID")),
    request_body = Value,
    responses(
        (status = 200, description = "费用报销更新成功", body = ApiResponse<Value>),
        (status = 409, description = "费用报销状态已变化"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn update_expense(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = match resolve_write_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let now = Utc::now();
    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let status = match req.get("status").and_then(|v| v.as_str()) {
        None => None,
        Some(raw) => match normalize_expense(raw) {
            Some(status) => Some(status),
            None => {
                return ApiResponse::bad_request(
                    "status 仅支持 draft/submitted/approved/rejected/paid",
                )
            }
        },
    };
    // 部分更新语义：字段缺席回 None，SQL 侧 COALESCE 保留现值。
    // 旧实现 amount_decimal 缺席回 ZERO，且 COALESCE($5, amount) 的 $5 恒非 NULL，
    // 于是「只改状态」的请求会顺手把金额清成 0。
    let amount = match optional_amount(&req, "amount") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let receipt_count = match optional_receipt_count(&req) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

    let current_status = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT status FROM finance.expenses
           WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"#
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    let current_status = match current_status {
        Ok(Some(row)) => row
            .try_get::<Option<String>, _>("status")
            .ok()
            .flatten()
            .filter(|s| !s.trim().is_empty()),
        Ok(None) => return ApiResponse::not_found("费用报销不存在"),
        Err(e) => {
            tracing::error!("读取费用报销状态失败: {}", e);
            return ApiResponse::server_error("读取费用报销状态失败");
        }
    };
    let Some(current_status) = current_status
        .as_deref()
        .and_then(ExpenseStatus::from_db_str)
    else {
        return ApiResponse::conflict("费用报销状态不在规范集合内");
    };
    // B351：终态记录只允许纯状态流转。旧逻辑只在「同态/无目标态」时拦字段，
    // approved + status=paid 可以顺手改金额、供应商、日期。
    let editing_fields = [
        "applicant_name",
        "department_id",
        "expense_type",
        "amount",
        "description",
        "expense_date",
        "receipt_count",
        "approver_id",
        "approved_at",
        "reimbursed_at",
    ]
    .iter()
    .any(|k| req.get(*k).is_some_and(|v| !v.is_null()));
    if let Some(target) = status {
        if let Err(msg) = current_status.can_transition_to(target) {
            return ApiResponse::bad_request(&msg);
        }
        if target == current_status && !current_status.is_editable() {
            return ApiResponse::conflict("费用报销已审批或已支付，不可再编辑");
        }
    } else if !current_status.is_editable() {
        return ApiResponse::conflict("费用报销已审批或已支付，不可再编辑");
    }
    if !current_status.is_editable() && editing_fields {
        return ApiResponse::conflict("费用报销已进入终态，只允许状态流转，不可修改字段");
    }

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"UPDATE finance.expenses SET
              applicant_name = COALESCE($2, applicant_name),
              department_id = COALESCE($3, department_id),
              expense_type = COALESCE($4, expense_type),
              amount = COALESCE($5, amount),
              description = COALESCE($6, description),
              expense_date = COALESCE($7, expense_date),
              receipt_count = COALESCE($8, receipt_count),
              status = COALESCE($9, status),
              approver_id = COALESCE($10, approver_id),
              approved_at = CASE
                  WHEN $9 = 'approved' THEN COALESCE($11, approved_at, $13)
                  WHEN $9 IN ('draft', 'submitted', 'rejected') THEN NULL
                  ELSE approved_at
              END,
              reimbursed_at = CASE
                  WHEN $9 = 'paid' THEN COALESCE($12, reimbursed_at, $13)
                  WHEN $9 IN ('draft', 'submitted', 'approved', 'rejected') THEN NULL
                  ELSE reimbursed_at
              END,
              updated_at = $13
           WHERE id = $1 AND tenant_id = $15::uuid AND deleted_at IS NULL AND status = $14
           RETURNING id, expense_number, applicant_name, department_id, expense_type, amount,
                     description, expense_date, receipt_count, status, approver_id, approved_at,
                     reimbursed_at, created_at, updated_at"#
    ))
    .bind(id)
    .bind(req.get("applicant_name").and_then(|v| v.as_str()))
    .bind(
        req.get("department_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok()),
    )
    .bind(req.get("expense_type").and_then(|v| v.as_str()))
    .bind(amount)
    .bind(req.get("description").and_then(|v| v.as_str()))
    .bind(
        req.get("expense_date")
            .and_then(|v| v.as_str())
            .and_then(parse_flexible_date),
    )
    .bind(receipt_count)
    .bind(status.map(|s| s.as_str()))
    .bind(
        req.get("approver_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok()),
    )
    .bind(
        req.get("approved_at")
            .and_then(|v| v.as_str())
            .and_then(parse_flexible_date),
    )
    .bind(
        req.get("reimbursed_at")
            .and_then(|v| v.as_str())
            .and_then(parse_flexible_date),
    )
    .bind(now)
    .bind(current_status.as_str())
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(row)) => ApiResponse::success(row_to_expense_json(&row), "费用报销更新成功"),
        Ok(None) => ApiResponse::conflict("费用报销状态已变化，请刷新后重试"),
        Err(e) => {
            tracing::error!("更新费用报销失败: {}", e);
            ApiResponse::server_error("更新费用报销失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:expense:update"])),
    path = "/expenses/{id}/pay",
    tag = "Expense",
    params(("id" = Uuid, Path, description = "费用ID")),
    responses(
        (status = 200, description = "支付成功", body = ApiResponse<Value>),
        (status = 409, description = "当前状态不允许支付"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
/// B351：`approved → paid` 专用动作。此前只能通过通用 PUT 携带 `status=paid` 完成，
/// 而该入口同时接受金额、申请人等字段，已审批记录可借道改写。专用动作只改状态与支付时间。
pub async fn pay_expense(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Value> {
    let tenant_id = match topems_shared_auth::middleware::tenant::try_tenant_id_from_claims(&claims)
    {
        Ok(t) if !t.is_nil() => t,
        Ok(_) => return ApiResponse::bad_request("缺少租户上下文"),
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let now = Utc::now();
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"UPDATE finance.expenses SET
              status = $2,
              reimbursed_at = COALESCE(reimbursed_at, $3),
              updated_at = $3
           WHERE id = $1 AND tenant_id = $4::uuid AND deleted_at IS NULL AND status = $5
           RETURNING id, expense_number, applicant_name, department_id, expense_type, amount,
                     description, expense_date, receipt_count, status, approver_id, approved_at,
                     reimbursed_at, created_at, updated_at"#
    ))
    .bind(id)
    .bind(ExpenseStatus::Paid.as_str())
    .bind(now)
    .bind(tenant_id)
    .bind(ExpenseStatus::Approved.as_str())
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(row)) => ApiResponse::success(row_to_expense_json(&row), "费用报销支付成功"),
        Ok(None) => ApiResponse::conflict("费用报销不存在、已删除或当前状态不允许支付"),
        Err(e) => {
            tracing::error!("支付费用报销失败: {}", e);
            ApiResponse::server_error("支付费用报销失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["finance:expense:delete"])),
    path = "/expenses/{id}",
    tag = "Expense",
    params(("id" = Uuid, Path, description = "费用ID")),
    responses(
        (status = 200, description = "删除费用成功", body = ApiResponse<String>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn delete_expense(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    let tenant_id = match resolve_write_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let current = sqlx::query_scalar::<_, Option<String>>(only_own_schema_query!(
        "finance",
        "SELECT status FROM finance.expenses \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    let current = match current {
        Ok(Some(v)) => v.unwrap_or_else(|| ExpenseStatus::DEFAULT.as_str().to_string()),
        Ok(None) => return ApiResponse::not_found("费用报销不存在"),
        Err(e) => {
            tracing::error!("读取费用报销状态失败: {}", e);
            return ApiResponse::server_error("读取费用报销状态失败");
        }
    };
    let Some(current_status) = ExpenseStatus::from_db_str(&current) else {
        return ApiResponse::conflict("费用报销状态不在规范集合内");
    };
    if !current_status.is_deletable() {
        return ApiResponse::conflict("费用报销已审批或已支付，不可删除");
    }

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        "UPDATE finance.expenses SET deleted_at = NOW() \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL AND status = ANY($3)"
    ))
    .bind(id)
    .bind(tenant_id)
    .bind(ExpenseStatus::DELETABLE.as_slice())
    .execute(&mut scope)
    .await;
    let r = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("删除费用报销失败: {}", e);
            return ApiResponse::server_error("删除费用报销失败");
        }
    };
    if r.rows_affected() > 0 {
        ApiResponse::success(String::new(), "费用报销删除成功")
    } else {
        ApiResponse::conflict("费用报销状态已变化或已删除，请刷新后重试")
    }
}

// ==================== 预算（Budgets）====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:budget:read"])),
    path = "/budgets",
    tag = "Budget",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页数量"),
        ("search" = Option<String>, Query, description = "搜索关键词"),
        ("status" = Option<String>, Query, description = "状态"),
    ),
    responses(
        (status = 200, description = "获取预算列表成功", body = ApiResponse<PaginatedResponse<Value>>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_budgets(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<PaginationParams>,
) -> ApiResponse<PaginatedResponse<Value>> {
    // B351 口径补齐：此前该端点把 claims 弃用为 _claims，SELECT 只有 deleted_at IS NULL，
    // 完全依赖 RLS；同一文件的费用区已改为显式租户谓词，这里跟上。
    let tenant_id = match resolve_read_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    // utoipa 早已声明 search / status 两个查询参数，但 handler 从不读取，
    // 前端传了等于没传。search 落在本表唯一的文本列 budget_type 上。
    let search_pattern = params
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s));
    let status_filter = match params
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(raw) => match BudgetStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str().to_string()),
            None => {
                return ApiResponse::bad_request(&format!(
                    "status 仅支持 {}",
                    BudgetStatus::DB_VALUES.join("/")
                ))
            }
        },
    };

    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let rows = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT id, tenant_id, department_id, budget_type, fiscal_year::text AS fiscal_year,
                  total_budget, used_amount, remaining_amount, usage_rate, status,
                  created_at, updated_at, deleted_at
           FROM finance.budgets
           WHERE deleted_at IS NULL AND tenant_id = $5::uuid
             AND ($1::text IS NULL OR budget_type ILIKE $1)
             AND ($2::text IS NULL OR status = $2)
           ORDER BY created_at DESC LIMIT $3 OFFSET $4"#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let items: Vec<Value> = rows.iter().map(row_to_budget_json).collect();
            let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
                "finance",
                r#"SELECT COUNT(*) FROM finance.budgets
                   WHERE deleted_at IS NULL AND tenant_id = $3::uuid
                     AND ($1::text IS NULL OR budget_type ILIKE $1)
                     AND ($2::text IS NULL OR status = $2)"#
            ))
            .bind(&search_pattern)
            .bind(&status_filter)
            .bind(tenant_id)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("预算列表总数统计失败: {}", e);
                    return ApiResponse::server_error("获取预算列表失败");
                }
            };
            ApiResponse::success(
                PaginatedResponse::new(items, total, page, page_size),
                "获取预算列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取预算列表失败: {}", e);
            ApiResponse::server_error("获取预算列表失败")
        }
    }
}

/// 解析创建行的 tenant_id：
/// - 服务身份（service token，无租户维度）→ `None` 落公共行，与 `tenant_middleware`
///   给 service claims 固定 nil 上下文一致；
/// - 其余身份（含超管）→ 必须携带可解析的 `claims.tenant_id`，缺失／非法直接 400。
///
/// 本函数此前是一份独立实现：超管无租户时静默落 `NULL` 公共行，而同一文件的
/// `create_payable` 用的是 `topems_shared_auth::middleware::resolve_create_tenant`，
/// 于是「超管不带租户头建应收 200、建应付 400」，两套口径并存。现统一委托共享实现，
/// 且四个 create 端点（expense/budget/receivable/payable）一律只经本函数，写侧不再有旁路。
fn resolve_create_tenant(claims: &Claims) -> Result<Option<Uuid>, (u16, String)> {
    // 写侧与读侧必须对称：六个读端点已按 `tenant_id = $n::uuid` 等值过滤，
    // 而 `tenant_id = NULL` 在 SQL 里恒为 UNKNOWN。若写侧仍允许落公共行，
    // 服务身份建出来的预算/应收/应付此后在任何读端点（含自身的 update/delete）
    // 都命中不了 —— 「能写不能读」的自吞。因此服务身份（共享实现对 service
    // token 返回 `Ok(None)`）在这里直接 400，与 `resolve_read_tenant` 对称。
    //
    // 存量 `tenant_id IS NULL` 行不回填，单列 follow-up（需先盘数据量再定归属）。
    match topems_shared_auth::middleware::resolve_create_tenant(claims) {
        Ok(Some(t)) if !t.is_nil() => Ok(Some(t)),
        Ok(_) => Err((
            400,
            "缺少租户上下文：拒绝写入 tenant_id IS NULL 的公共行（读端按租户等值过滤，写入后不可见）"
                .to_string(),
        )),
        Err(e) => Err(e),
    }
}

/// 解析写路径（update/delete）必须绑定的 tenant_id。
/// 写路径一律要求携带可解析的 claims.tenant_id；缺失/非法直接 400，
/// 超管也不例外——禁止在无租户上下文时按 id 跨租户改删。
fn resolve_write_tenant(claims: &Claims) -> Result<Uuid, (u16, String)> {
    claims
        .tenant_id
        .as_deref()
        .ok_or_else(|| (400, "缺少租户ID".to_string()))
        .and_then(|raw| Uuid::parse_str(raw).map_err(|_| (400, "无效的租户ID".to_string())))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:budget:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/api/finance/budgets",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/budgets"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_budget(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Json(req): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = match resolve_create_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    // 连接级租户上下文：复用请求级 RLS 事务，裸池写入在严格 RLS 策略下会被拒绝。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let id = Uuid::new_v4();
    let now = Utc::now();
    // 年度缺省取当前年：旧实现 unwrap_or(0)，缺失即落 fiscal_year=0 的幽灵预算，
    // 在按年度汇总的报表里永远对不上账。
    let fiscal_year: i32 = match json_i32(&req, "fiscal_year") {
        Some(y) if (2000..=2100).contains(&y) => y,
        Some(_) => return ApiResponse::bad_request("fiscal_year 必须在 2000..=2100 之间"),
        None => Utc::now().year(),
    };
    // 金额必填且为正：优先 total_budget，前端旧字段 total_amount 作为回退；非法入参一律 400
    let total_budget: Decimal = match optional_amount(&req, "total_budget") {
        Ok(Some(v)) => v,
        Ok(None) => match optional_amount(&req, "total_amount") {
            Ok(Some(v)) => v,
            Ok(None) => return ApiResponse::bad_request("total_budget 不能为空"),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if total_budget <= Decimal::ZERO {
        return ApiResponse::bad_request("total_budget 必须大于 0");
    }
    let used_amount = rust_decimal::Decimal::ZERO;
    let remaining_amount = total_budget - used_amount;
    let usage_rate = if total_budget.is_zero() {
        rust_decimal::Decimal::ZERO
    } else {
        (used_amount / total_budget) * rust_decimal::Decimal::from(100)
    };
    let create_status = match req.get("status").and_then(|v| v.as_str()) {
        None => BudgetStatus::DEFAULT,
        Some(raw) => match BudgetStatus::from_db_str(raw) {
            Some(status) => status,
            None => return ApiResponse::bad_request("无效的预算状态"),
        },
    };
    // 新建预算 used_amount 恒为 0、remaining_amount = total_budget，额度尚未耗尽；
    // exhausted 与 ck_budgets_exhausted_requires_depleted_budget 联动冲突，入口直接拒绝。
    if create_status == BudgetStatus::Exhausted {
        return ApiResponse::bad_request("新建预算不能直接置为 exhausted（额度尚未耗尽）");
    }

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"INSERT INTO finance.budgets (id, tenant_id, department_id, budget_type, fiscal_year,
                                total_budget, used_amount, remaining_amount, usage_rate, status,
                                created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $12, $10, $11)
           RETURNING id, tenant_id, department_id, budget_type, fiscal_year::text AS fiscal_year,
                     total_budget, used_amount, remaining_amount, usage_rate, status,
                     created_at, updated_at, deleted_at"#
    ))
    .bind(id)
    .bind(tenant_id)
    .bind(
        req.get("department_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok()),
    )
    // budget_type 列 NOT NULL 无默认值；请求缺省时给合理默认 'department'，避免 23502
    .bind(
        req.get("budget_type")
            .and_then(|v| v.as_str())
            .unwrap_or("department"),
    )
    .bind(fiscal_year)
    .bind(total_budget)
    .bind(used_amount)
    .bind(remaining_amount)
    .bind(usage_rate)
    .bind(now)
    .bind(now)
    .bind(create_status.as_db_str())
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(row) => ApiResponse::success(row_to_budget_json(&row), "预算创建成功"),
        Err(e) => {
            tracing::error!("创建预算失败: {}", e);
            ApiResponse::server_error("预算创建失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:budget:read"])),
    path = "/budgets/{id}",
    tag = "Budget",
    params(("id" = Uuid, Path, description = "预算ID")),
    responses(
        (status = 200, description = "获取预算成功", body = ApiResponse<Value>),
        (status = 404, description = "预算不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_budget(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Value> {
    // B351：单条读同样必须带租户，跨租户 ID 一律 404。
    let tenant_id = match resolve_read_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT id, tenant_id, department_id, budget_type, fiscal_year::text AS fiscal_year,
                  total_budget, used_amount, remaining_amount, usage_rate, status,
                  created_at, updated_at, deleted_at
           FROM finance.budgets
           WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"#
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("获取预算失败: {}", e);
            return ApiResponse::server_error("获取预算失败");
        }
    };
    match result {
        Some(row) => ApiResponse::success(row_to_budget_json(&row), "获取预算成功"),
        None => ApiResponse::not_found("预算不存在"),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:budget:write"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/api/finance/budgets/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /api/finance/budgets/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_budget(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = match resolve_write_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let now = Utc::now();
    // 部分更新：字段缺席 → None，SQL 侧 COALESCE 保留现值。
    // 旧实现只认字符串金额（前端发数值即被丢弃）、且 department_id / budget_type /
    // fiscal_year 直接赋值（不带就写成 NULL），与 total_budget 的「保留现值」策略自相矛盾。
    let requested_total_budget = match optional_amount(&req, "total_budget") {
        Ok(Some(v)) => Some(v),
        Ok(None) => match optional_amount(&req, "total_amount") {
            Ok(v) => v,
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let requested_used_amount = match optional_non_negative_amount(&req, "used_amount") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if requested_total_budget.is_some_and(|v| v <= Decimal::ZERO) {
        return ApiResponse::bad_request("total_budget 必须大于 0");
    }
    let requested_fiscal_year = match req.get("fiscal_year") {
        None | Some(Value::Null) => None,
        Some(_) => match json_i32(&req, "fiscal_year") {
            Some(y) if (2000..=2100).contains(&y) => Some(y),
            _ => return ApiResponse::bad_request("fiscal_year 必须在 2000..=2100 之间"),
        },
    };

    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let (current_status_raw, current_used_amount, current_total_budget) =
        match sqlx::query_as::<_, (String, Decimal, Decimal)>(only_own_schema_query!(
            "finance",
            "SELECT status, used_amount, total_budget FROM finance.budgets WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
        ))
        .bind(id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(Some(row)) => row,
            Ok(None) => return ApiResponse::not_found("预算不存在"),
            Err(e) => {
                tracing::error!("查询预算状态失败: {}", e);
                return ApiResponse::server_error("更新预算失败");
            }
        };
    let current_status = match BudgetStatus::from_db_str(&current_status_raw) {
        Some(status) => status,
        None => return ApiResponse::bad_request("数据库中存在未知预算状态"),
    };
    let status = match req.get("status").and_then(|v| v.as_str()) {
        None => current_status,
        Some(raw) => match BudgetStatus::from_db_str(raw) {
            Some(status) => status,
            None => return ApiResponse::bad_request("无效的预算状态"),
        },
    };

    // 未显式传金额时保留库内现值，避免只改状态把预算额度清零。
    let total_budget = requested_total_budget.unwrap_or(current_total_budget);
    let used_amount = requested_used_amount.unwrap_or(current_used_amount);
    let remaining_amount = total_budget - used_amount;
    let usage_rate = if total_budget.is_zero() {
        rust_decimal::Decimal::ZERO
    } else {
        (used_amount / total_budget) * rust_decimal::Decimal::from(100)
    };

    // 统一状态守卫：占用增量仅 active 允许；archived 只能恢复 active；exhausted 需 remaining <= 0。
    if let Err(violation) = BudgetStatus::check_update(
        current_status,
        status,
        used_amount > current_used_amount,
        remaining_amount,
    ) {
        return ApiResponse::error(violation.http_status(), &violation.message(current_status));
    }

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"UPDATE finance.budgets SET
              department_id = COALESCE($2::uuid, department_id),
              budget_type = COALESCE($3, budget_type),
              fiscal_year = COALESCE($4::int, fiscal_year),
              total_budget = $5, used_amount = $6, remaining_amount = $7, usage_rate = $8,
              status = $9, updated_at = $10
           WHERE id = $1 AND tenant_id = $12::uuid AND deleted_at IS NULL AND status = $11
           RETURNING id, tenant_id, department_id, budget_type, fiscal_year::text AS fiscal_year,
                     total_budget, used_amount, remaining_amount, usage_rate, status,
                     created_at, updated_at, deleted_at"#
    ))
    .bind(id)
    .bind(
        req.get("department_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok()),
    )
    .bind(req.get("budget_type").and_then(|v| v.as_str()))
    .bind(requested_fiscal_year)
    .bind(total_budget)
    .bind(used_amount)
    .bind(remaining_amount)
    .bind(usage_rate)
    .bind(status.as_db_str())
    .bind(now)
    .bind(&current_status_raw)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let row = match result {
        Ok(row) => row,
        Err(sqlx::Error::RowNotFound) => return ApiResponse::conflict("预算状态已变化，请重试"),
        Err(e) => return crate::shared::err_resp(e),
    };
    ApiResponse::success(row_to_budget_json(&row), "预算更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["finance:budget:write"])),
    path = "/budgets/{id}",
    tag = "Budget",
    params(("id" = Uuid, Path, description = "预算ID")),
    responses(
        (status = 200, description = "删除预算成功", body = ApiResponse<String>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn delete_budget(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    let tenant_id = match resolve_write_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let now = Utc::now();
    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let current_status = match sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "finance",
        "SELECT status FROM finance.budgets WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(status)) => status,
        Ok(None) => return ApiResponse::not_found("预算不存在"),
        Err(e) => {
            tracing::error!("读取预算状态失败: {}", e);
            return ApiResponse::server_error("读取预算状态失败");
        }
    };
    if !BudgetStatus::DELETABLE.contains(&current_status.as_str()) {
        return ApiResponse::conflict("预算仍处于 active/frozen，需先停用或归档再删除");
    }

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        "UPDATE finance.budgets SET deleted_at = $2, updated_at = $2
         WHERE id = $1 AND tenant_id = $4::uuid AND deleted_at IS NULL AND status = $3"
    ))
    .bind(id)
    .bind(now)
    .bind(&current_status)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    let r = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("删除预算失败: {}", e);
            return ApiResponse::server_error("预算删除失败");
        }
    };
    if r.rows_affected() > 0 {
        ApiResponse::success("".to_string(), "预算删除成功")
    } else {
        // 前面刚校验过存在且状态可删，走到这里只可能是并发改状态/并发删除
        ApiResponse::conflict("预算状态已变化或已删除，请刷新后重试")
    }
}

// ==================== 应收（Receivables）====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/receivables",
    tag = "Receivable",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页数量"),
        ("search" = Option<String>, Query, description = "搜索关键词"),
        ("status" = Option<String>, Query, description = "状态"),
    ),
    responses(
        (status = 200, description = "获取应收账款列表成功", body = ApiResponse<PaginatedResponse<Value>>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_receivables(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<PaginationParams>,
) -> ApiResponse<PaginatedResponse<Value>> {
    // B351：显式租户谓词（原来只有 deleted_at 过滤，完全依赖 RLS）。
    let tenant_id = match resolve_read_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter = match parse_ledger_filter(params.status.as_deref()) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::bad_request("非法的应收状态筛选值（active/inactive/archived）")
        }
    };

    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let rows = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT id, receivable_no, invoice_no, customer_name, project_id, contract_id, project_name,
                  amount, invoice_date, due_date, status, received_amount, settlement_status, currency,
                  payment_schedule, created_at, updated_at
           FROM finance.erp_receivables
           WHERE deleted_at IS NULL AND tenant_id = $5::uuid
             AND ($1::text IS NULL OR invoice_no ILIKE $1 OR customer_name ILIKE $1)
             AND ($2::text IS NULL OR status = $2)
           ORDER BY created_at DESC LIMIT $3 OFFSET $4"#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let items: Vec<Value> = rows.iter().map(row_to_receivable_json).collect();
            let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
                "finance",
                r#"SELECT COUNT(*) FROM finance.erp_receivables
                   WHERE deleted_at IS NULL AND tenant_id = $3::uuid
                     AND ($1::text IS NULL OR invoice_no ILIKE $1 OR customer_name ILIKE $1)
                     AND ($2::text IS NULL OR status = $2)"#
            ))
            .bind(&search_pattern)
            .bind(&status_filter)
            .bind(tenant_id)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("应收列表总数统计失败: {}", e);
                    return ApiResponse::server_error("获取应收列表失败");
                }
            };
            ApiResponse::success(
                PaginatedResponse::new(items, total, page, page_size),
                "获取应收列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取应收列表失败: {}", e);
            ApiResponse::server_error("获取应收列表失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:receivable:create"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/api/finance/receivables",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/receivables"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_receivable(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Json(req): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = match resolve_create_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let id = Uuid::new_v4();
    let now = Utc::now();
    let invoice_no = req
        .get("invoice_no")
        .or_else(|| req.get("invoice_number"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if invoice_no.is_empty() {
        return ApiResponse::bad_request("发票编号不能为空");
    }

    let status = match req.get("status").and_then(|v| v.as_str()) {
        None => ErpLedgerStatus::Active,
        Some(raw) => match ErpLedgerStatus::from_db_str(raw) {
            Some(status) => status,
            None => return ApiResponse::bad_request("status 仅支持 active/inactive/archived"),
        },
    };
    let amount = match required_positive_amount(&req, "amount") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    // 应收台账编号：AR + YYYYMM + 4 位月内序列（与 receivable.rs 自动建单同口径）
    let month_tag = now.format("%Y%m").to_string();
    let seq: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        "SELECT COALESCE(MAX(NULLIF(SUBSTRING(receivable_no FROM 9), '')::bigint), 0)
           FROM finance.erp_receivables
          WHERE tenant_id = $1 AND receivable_no LIKE $2"
    ))
    .bind(tenant_id)
    .bind(format!("AR{}%", month_tag))
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "应收台账编号序列查询失败，拒绝生成可能重复的编号");
            return ApiResponse::server_error("查询应收编号序列失败");
        }
    };
    let receivable_no = format!("AR{}{:04}", month_tag, seq + 1);

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"INSERT INTO finance.erp_receivables (id, tenant_id, receivable_no, customer_id, customer_name,
                                    invoice_no, invoice_date, due_date, amount, currency,
                                    received_amount, status, settlement_status, project_id,
                                    contract_id, project_name, payment_schedule, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'CNY', 0, $10, 'unpaid', $11, $12, $13, $14, $15, $15)
           RETURNING id, receivable_no, invoice_no, customer_name, project_id, contract_id, project_name,
                     amount, invoice_date, due_date, status, received_amount, settlement_status, currency,
                     payment_schedule, created_at, updated_at"#
    ))
    .bind(id)
    .bind(tenant_id)
    .bind(&receivable_no)
    .bind(
        req.get("customer_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok()),
    )
    .bind(req.get("customer_name").and_then(|v| v.as_str()))
    .bind(invoice_no)
    .bind(
        req.get("invoice_date")
            .and_then(|v| v.as_str())
            .and_then(parse_business_date),
    )
    .bind(
        req.get("due_date")
            .and_then(|v| v.as_str())
            .and_then(parse_business_date),
    )
    .bind(amount)
    .bind(status.as_str())
    .bind(
        req.get("project_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok()),
    )
    .bind(
        req.get("contract_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok()),
    )
    .bind(req.get("project_name").and_then(|v| v.as_str()))
    .bind(req.get("payment_schedule").and_then(|v| v.as_str()))
    .bind(now)
    .fetch_one(&mut scope)
    .await;

    let row = match result {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("创建应收失败: {}", e);
            return ApiResponse::server_error("创建应收失败");
        }
    };
    ApiResponse::success(row_to_receivable_json(&row), "应收创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/receivables/{id}",
    tag = "Receivable",
    params(("id" = Uuid, Path, description = "应收账款ID")),
    responses(
        (status = 200, description = "获取应收账款成功", body = ApiResponse<Value>),
        (status = 404, description = "应收账款不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_receivable(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Value> {
    // B351：单条读带租户，跨租户 ID 一律 404。
    let tenant_id = match resolve_read_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT id, receivable_no, invoice_no, customer_name, project_id, contract_id, project_name,
                  amount, invoice_date, due_date, status, received_amount, settlement_status, currency,
                  payment_schedule, created_at, updated_at
           FROM finance.erp_receivables
           WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"#
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("获取应收失败: {}", e);
            return ApiResponse::server_error("获取应收失败");
        }
    };
    match result {
        Some(row) => ApiResponse::success(row_to_receivable_json(&row), "获取应收成功"),
        None => ApiResponse::not_found("应收不存在"),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:receivable:update"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/api/finance/receivables/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /api/finance/receivables/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_receivable(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = match resolve_write_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let now = Utc::now();
    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let current_row = match sqlx::query(only_own_schema_query!(
        "finance",
        "SELECT status::text AS status FROM finance.erp_receivables
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::not_found("应收不存在或已删除"),
        Err(e) => return crate::shared::err_resp(e),
    };
    let current_raw: String = current_row
        .try_get::<Option<String>, _>("status")
        .ok()
        .flatten()
        .unwrap_or_else(|| ErpLedgerStatus::DEFAULT.as_str().to_string());
    let Some(current_status) = ErpLedgerStatus::from_db_str(&current_raw) else {
        return ApiResponse::conflict("应收当前状态不在规范集合内，需人工处理");
    };

    let status = match req.get("status").and_then(|v| v.as_str()) {
        None => None,
        Some(raw) => match ErpLedgerStatus::from_db_str(raw) {
            Some(status) => Some(status),
            None => return ApiResponse::bad_request("status 仅支持 active/inactive/archived"),
        },
    };
    if let Some(target) = status {
        if !current_status.can_transition_to(target) {
            return ApiResponse::conflict(&format!(
                "应收状态不允许从 {} 流转到 {}",
                current_status.as_str(),
                target.as_str()
            ));
        }
    }
    // 部分更新：缺席字段回 None，SQL 侧 COALESCE 保留现值。
    // 旧实现 amount 直接 $4 赋值、amount_decimal 缺席回 ZERO，
    // 前端只提交部分字段（Partial<SalesInvoice>）时金额被清成 0。
    let amount = match optional_amount(&req, "amount") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let received_amount = match optional_non_negative_amount(&req, "received_amount") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let settlement_status = match req.get("settlement_status").and_then(|v| v.as_str()) {
        None => None,
        Some(raw) => match validate_settlement_status(raw) {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
    };

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"UPDATE finance.erp_receivables SET
              customer_name = COALESCE($2, customer_name),
              project_name = COALESCE($3, project_name),
              amount = COALESCE($4::numeric, amount),
              invoice_date = COALESCE($5::date, invoice_date),
              due_date = COALESCE($6::date, due_date),
              status = COALESCE($7, status),
              received_amount = COALESCE($8::numeric, received_amount),
              settlement_status = COALESCE($9, settlement_status),
              payment_schedule = COALESCE($10, payment_schedule),
              updated_at = $11
           WHERE id = $1 AND tenant_id = $12
             AND status = $13
             AND deleted_at IS NULL
           RETURNING id, receivable_no, invoice_no, customer_name, project_id, contract_id, project_name,
                     amount, invoice_date, due_date, status, received_amount, settlement_status, currency,
                     payment_schedule, created_at, updated_at"#
    ))
    .bind(id)
    .bind(req.get("customer_name").and_then(|v| v.as_str()))
    .bind(req.get("project_name").and_then(|v| v.as_str()))
    .bind(amount)
    .bind(
        req.get("invoice_date")
            .and_then(|v| v.as_str())
            .and_then(parse_business_date),
    )
    .bind(
        req.get("due_date")
            .and_then(|v| v.as_str())
            .and_then(parse_business_date),
    )
    .bind(status.map(ErpLedgerStatus::as_str))
    .bind(received_amount)
    .bind(settlement_status)
    .bind(req.get("payment_schedule").and_then(|v| v.as_str()))
    .bind(now)
    .bind(tenant_id)
    .bind(&current_raw)
    .fetch_optional(&mut scope)
    .await;

    let row = match result {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::conflict("应收状态已被并发修改，更新失败"),
        Err(e) => return crate::shared::err_resp(e),
    };
    ApiResponse::success(row_to_receivable_json(&row), "应收更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["finance:delete"])),
    path = "/receivables/{id}",
    tag = "Receivable",
    params(("id" = Uuid, Path, description = "应收账款ID")),
    responses(
        (status = 200, description = "删除应收账款成功", body = ApiResponse<String>),
        (status = 404, description = "应收账款不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn delete_receivable(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    let tenant_id = match resolve_write_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let current_row = match sqlx::query(only_own_schema_query!(
        "finance",
        "SELECT status::text AS status FROM finance.erp_receivables
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::not_found("应收不存在或已删除"),
        Err(e) => return crate::shared::err_resp(e),
    };
    let current_raw: String = current_row
        .try_get::<Option<String>, _>("status")
        .ok()
        .flatten()
        .unwrap_or_else(|| ErpLedgerStatus::DEFAULT.as_str().to_string());
    let Some(current_status) = ErpLedgerStatus::from_db_str(&current_raw) else {
        return ApiResponse::conflict("应收当前状态不在规范集合内，需人工处理");
    };
    if !current_status.can_delete() {
        return ApiResponse::conflict("仅 inactive/archived 应收可删除；active 台账请先停用");
    }

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        "UPDATE finance.erp_receivables SET deleted_at = NOW()
         WHERE id = $1 AND tenant_id = $2
           AND status = $3
           AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_id)
    .bind(&current_raw)
    .execute(&mut scope)
    .await;
    let r = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("删除应收失败: {}", e);
            return ApiResponse::server_error("删除应收失败");
        }
    };
    if r.rows_affected() > 0 {
        ApiResponse::success("".to_string(), "应收删除成功")
    } else {
        ApiResponse::not_found("应收不存在")
    }
}

// ==================== 应付（Payables）====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/payables",
    tag = "Payable",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页数量"),
        ("search" = Option<String>, Query, description = "搜索关键词"),
        ("status" = Option<String>, Query, description = "状态"),
    ),
    responses(
        (status = 200, description = "获取应付账款列表成功", body = ApiResponse<PaginatedResponse<Value>>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_payables(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<PaginationParams>,
) -> ApiResponse<PaginatedResponse<Value>> {
    // B351：显式租户谓词（原来只有 deleted_at 过滤，完全依赖 RLS）。
    let tenant_id = match resolve_read_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter = match parse_ledger_filter(params.status.as_deref()) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::bad_request("非法的应付状态筛选值（active/inactive/archived）")
        }
    };

    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let rows = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT id, payable_no, invoice_no, supplier_id, supplier_name, project_id, contract_id,
                  project_name, category, amount, invoice_date, due_date, status, paid_amount,
                  settlement_status, currency, payment_schedule, created_at, updated_at
           FROM finance.erp_payables
           WHERE deleted_at IS NULL AND tenant_id = $5::uuid
             AND ($1::text IS NULL OR invoice_no ILIKE $1 OR supplier_name ILIKE $1)
             AND ($2::text IS NULL OR status = $2)
           ORDER BY created_at DESC LIMIT $3 OFFSET $4"#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let items: Vec<Value> = rows.iter().map(row_to_payable_json).collect();
            let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
                "finance",
                r#"SELECT COUNT(*) FROM finance.erp_payables
                   WHERE deleted_at IS NULL AND tenant_id = $3::uuid
                     AND ($1::text IS NULL OR invoice_no ILIKE $1 OR supplier_name ILIKE $1)
                     AND ($2::text IS NULL OR status = $2)"#
            ))
            .bind(&search_pattern)
            .bind(&status_filter)
            .bind(tenant_id)
            .fetch_one(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("应付列表总数统计失败: {}", e);
                    return ApiResponse::server_error("获取应付列表失败");
                }
            };
            ApiResponse::success(
                PaginatedResponse::new(items, total, page, page_size),
                "获取应付列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取应付列表失败: {}", e);
            ApiResponse::server_error("获取应付列表失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:receivable_payable:create"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/api/finance/payables",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/payables"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_payable(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Json(req): Json<Value>,
) -> ApiResponse<Value> {
    // 与 create_budget / create_receivable 同口径：一律走本文件的 resolve_create_tenant，
    // 服务身份（共享实现返回 Ok(None)）直接 400，不再落 tenant_id IS NULL 的公共行——
    // list_payables / get_payable 已按 tenant_id 等值过滤，落 NULL 就等于写进去谁也读不出来。
    let tenant_opt: Option<Uuid> = match resolve_create_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let id = Uuid::new_v4();
    let now = Utc::now();
    let invoice_no = req
        .get("invoice_no")
        .or_else(|| req.get("invoice_number"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if invoice_no.is_empty() {
        return ApiResponse::bad_request("发票编号不能为空");
    }

    let status = match req.get("status").and_then(|v| v.as_str()) {
        None => ErpLedgerStatus::Active,
        Some(raw) => match ErpLedgerStatus::from_db_str(raw) {
            Some(status) => status,
            None => return ApiResponse::bad_request("status 仅支持 active/inactive/archived"),
        },
    };
    let amount = match required_positive_amount(&req, "amount") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    // 应付台账编号：AP + YYYYMM + 4 位月内序列（与 payable.rs 自动建单同口径）
    let month_tag = now.format("%Y%m").to_string();
    let seq: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        "SELECT COALESCE(MAX(NULLIF(SUBSTRING(payable_no FROM 9), '')::bigint), 0)
           FROM finance.erp_payables
          WHERE tenant_id = $1 AND payable_no LIKE $2"
    ))
    .bind(tenant_opt)
    .bind(format!("AP{}%", month_tag))
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "应付台账编号序列查询失败，拒绝生成可能重复的编号");
            return ApiResponse::server_error("查询应付编号序列失败");
        }
    };
    let payable_no = format!("AP{}{:04}", month_tag, seq + 1);

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"INSERT INTO finance.erp_payables (id, tenant_id, payable_no, supplier_id, supplier_name,
                                 invoice_no, invoice_date, due_date, amount, currency,
                                 paid_amount, status, settlement_status, project_id, contract_id,
                                 project_name, payment_schedule, category, created_at, updated_at)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'CNY', 0, $10, 'unpaid', $11, $12, $13, $14, $15, $16, $16)
           RETURNING id, payable_no, invoice_no, supplier_id, supplier_name, project_id, contract_id,
                     project_name, category, amount, invoice_date, due_date, status, paid_amount,
                     settlement_status, currency, payment_schedule, created_at, updated_at"#
    ))
    .bind(id)
    .bind(tenant_opt)
    .bind(&payable_no)
    .bind(
        req.get("supplier_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok()),
    )
    .bind(req.get("supplier_name").and_then(|v| v.as_str()))
    .bind(invoice_no)
    .bind(
        req.get("invoice_date")
            .and_then(|v| v.as_str())
            .and_then(parse_business_date),
    )
    .bind(
        req.get("due_date")
            .and_then(|v| v.as_str())
            .and_then(parse_business_date),
    )
    .bind(amount)
    .bind(status.as_str())
    .bind(
        req.get("project_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok()),
    )
    .bind(
        req.get("contract_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok()),
    )
    .bind(req.get("project_name").and_then(|v| v.as_str()))
    .bind(req.get("payment_schedule").and_then(|v| v.as_str()))
    .bind(req.get("category").and_then(|v| v.as_str()))
    .bind(now)
    .fetch_one(&mut scope)
    .await;

    let row = match result {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("创建应付失败: {}", e);
            return ApiResponse::server_error("创建应付失败");
        }
    };
    ApiResponse::success(row_to_payable_json(&row), "应付创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/payables/{id}",
    tag = "Payable",
    params(("id" = Uuid, Path, description = "应付账款ID")),
    responses(
        (status = 200, description = "获取应付账款成功", body = ApiResponse<Value>),
        (status = 404, description = "应付账款不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_payable(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Value> {
    // B351：单条读带租户，跨租户 ID 一律 404。
    let tenant_id = match resolve_read_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT id, payable_no, invoice_no, supplier_id, supplier_name, project_id, contract_id,
                  project_name, category, amount, invoice_date, due_date, status, paid_amount,
                  settlement_status, currency, payment_schedule, created_at, updated_at
           FROM finance.erp_payables
           WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"#
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("获取应付失败: {}", e);
            return ApiResponse::server_error("获取应付失败");
        }
    };
    match result {
        Some(row) => ApiResponse::success(row_to_payable_json(&row), "获取应付成功"),
        None => ApiResponse::not_found("应付不存在"),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:receivable_payable:update"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/api/finance/payables/{id}",
    tag = "Auto-Backfill",
    params(
        ("id" = String, Path, description = "id"),
    ),
    responses((status = 200, description = "put /api/finance/payables/{id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_payable(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<Value>,
) -> ApiResponse<Value> {
    let tenant_id = match resolve_write_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let now = Utc::now();
    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let current_row = match sqlx::query(only_own_schema_query!(
        "finance",
        "SELECT status::text AS status FROM finance.erp_payables
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::not_found("应付不存在或已删除"),
        Err(e) => return crate::shared::err_resp(e),
    };
    let current_raw: String = current_row
        .try_get::<Option<String>, _>("status")
        .ok()
        .flatten()
        .unwrap_or_else(|| ErpLedgerStatus::DEFAULT.as_str().to_string());
    let Some(current_status) = ErpLedgerStatus::from_db_str(&current_raw) else {
        return ApiResponse::conflict("应付当前状态不在规范集合内，需人工处理");
    };

    let status = match req.get("status").and_then(|v| v.as_str()) {
        None => None,
        Some(raw) => match ErpLedgerStatus::from_db_str(raw) {
            Some(status) => Some(status),
            None => return ApiResponse::bad_request("status 仅支持 active/inactive/archived"),
        },
    };
    if let Some(target) = status {
        if !current_status.can_transition_to(target) {
            return ApiResponse::conflict(&format!(
                "应付状态不允许从 {} 流转到 {}",
                current_status.as_str(),
                target.as_str()
            ));
        }
    }
    // 部分更新：缺席字段回 None，SQL 侧 COALESCE 保留现值（旧实现 amount 直接赋值，同应收）。
    let amount = match optional_amount(&req, "amount") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let paid_amount = match optional_non_negative_amount(&req, "paid_amount") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let settlement_status = match req.get("settlement_status").and_then(|v| v.as_str()) {
        None => None,
        Some(raw) => match validate_settlement_status(raw) {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
    };

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"UPDATE finance.erp_payables SET
              supplier_name = COALESCE($2, supplier_name),
              category = COALESCE($3, category),
              amount = COALESCE($4::numeric, amount),
              invoice_date = COALESCE($5::date, invoice_date),
              due_date = COALESCE($6::date, due_date),
              status = COALESCE($7, status),
              paid_amount = COALESCE($8::numeric, paid_amount),
              settlement_status = COALESCE($9, settlement_status),
              payment_schedule = COALESCE($10, payment_schedule),
              updated_at = $11
           WHERE id = $1 AND tenant_id = $12
             AND status = $13
             AND deleted_at IS NULL
           RETURNING id, payable_no, invoice_no, supplier_id, supplier_name, project_id, contract_id,
                     project_name, category, amount, invoice_date, due_date, status, paid_amount,
                     settlement_status, currency, payment_schedule, created_at, updated_at"#
    ))
    .bind(id)
    .bind(req.get("supplier_name").and_then(|v| v.as_str()))
    .bind(req.get("category").and_then(|v| v.as_str()))
    .bind(amount)
    .bind(
        req.get("invoice_date")
            .and_then(|v| v.as_str())
            .and_then(parse_business_date),
    )
    .bind(
        req.get("due_date")
            .and_then(|v| v.as_str())
            .and_then(parse_business_date),
    )
    .bind(status.map(ErpLedgerStatus::as_str))
    .bind(paid_amount)
    .bind(settlement_status)
    .bind(req.get("payment_schedule").and_then(|v| v.as_str()))
    .bind(now)
    .bind(tenant_id)
    .bind(&current_raw)
    .fetch_optional(&mut scope)
    .await;

    let row = match result {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::conflict("应付状态已被并发修改，更新失败"),
        Err(e) => return crate::shared::err_resp(e),
    };
    ApiResponse::success(row_to_payable_json(&row), "应付更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["finance:delete"])),
    path = "/payables/{id}",
    tag = "Payable",
    params(("id" = Uuid, Path, description = "应付账款ID")),
    responses(
        (status = 200, description = "删除应付账款成功", body = ApiResponse<String>),
        (status = 404, description = "应付账款不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn delete_payable(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    let tenant_id = match resolve_write_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    // 复用请求级 RLS 事务：提交由 tenant_middleware 统一收尾，不再单独 commit。
    let db = state.db.clone();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let current_row = match sqlx::query(only_own_schema_query!(
        "finance",
        "SELECT status::text AS status FROM finance.erp_payables
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::not_found("应付不存在或已删除"),
        Err(e) => return crate::shared::err_resp(e),
    };
    let current_raw: String = current_row
        .try_get::<Option<String>, _>("status")
        .ok()
        .flatten()
        .unwrap_or_else(|| ErpLedgerStatus::DEFAULT.as_str().to_string());
    let Some(current_status) = ErpLedgerStatus::from_db_str(&current_raw) else {
        return ApiResponse::conflict("应付当前状态不在规范集合内，需人工处理");
    };
    if !current_status.can_delete() {
        return ApiResponse::conflict("仅 inactive/archived 应付可删除；active 台账请先停用");
    }

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        "UPDATE finance.erp_payables SET deleted_at = NOW()
         WHERE id = $1 AND tenant_id = $2
           AND status = $3
           AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_id)
    .bind(&current_raw)
    .execute(&mut scope)
    .await;
    let r = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("删除应付失败: {}", e);
            return ApiResponse::server_error("删除应付失败");
        }
    };
    if r.rows_affected() > 0 {
        ApiResponse::success("".to_string(), "应付删除成功")
    } else {
        ApiResponse::not_found("应付不存在")
    }
}

// ==================== 行转 JSON 辅助函数 ====================

fn row_to_expense_json(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "expense_number": row.try_get::<Option<String>, _>("expense_number").ok().flatten(),
        "expense_no": row.try_get::<Option<String>, _>("expense_number").ok().flatten(), // 双兼容：前端 expense_no ← 后端 expense_number
        "applicant_name": row.try_get::<Option<String>, _>("applicant_name").ok().flatten(),
        "title": row.try_get::<Option<String>, _>("applicant_name").ok().flatten(), // 双兼容：前端 title ← 后端 applicant_name
        "department_id": row.try_get::<Option<Uuid>, _>("department_id").ok().flatten(),
        "expense_type": row.try_get::<Option<String>, _>("expense_type").ok().flatten(),
        "category": row.try_get::<Option<String>, _>("expense_type").ok().flatten(), // 双兼容：前端 category ← 后端 expense_type
        "amount": row.try_get::<Option<Decimal>, _>("amount").ok().flatten(),
        "description": row.try_get::<Option<String>, _>("description").ok().flatten(),
        "expense_date": row.try_get::<Option<chrono::DateTime<Utc>>, _>("expense_date").ok().flatten(),
        "receipt_count": row.try_get::<Option<i32>, _>("receipt_count").ok().flatten(),
        // status 列可空（batch2 建表默认 'pending'，后续生命周期迁移未补 NOT NULL）：
        // 直接 try_get::<String> 会让 NULL 行返回 null，与 delete_expense 里的 DEFAULT 兜底口径不一。
        "status": row
            .try_get::<Option<String>, _>("status")
            .ok()
            .flatten()
            .unwrap_or_else(|| ExpenseStatus::DEFAULT.as_str().to_string()),
        "approver_id": row.try_get::<Option<Uuid>, _>("approver_id").ok().flatten(),
        "approved_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("approved_at").ok().flatten(),
        "reimbursed_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("reimbursed_at").ok().flatten(),
        "created_at": row.try_get::<chrono::DateTime<Utc>, _>("created_at").ok(),
        "updated_at": row.try_get::<chrono::DateTime<Utc>, _>("updated_at").ok(),
        // 以下字段已建列（migration 20261018000004），真值读取
        "currency": row.try_get::<Option<String>, _>("currency").ok().flatten(),
        "sub_category": row.try_get::<Option<String>, _>("sub_category").ok().flatten(),
        "project_id": row.try_get::<Option<Uuid>, _>("project_id").ok().flatten(),
        "employee_id": row.try_get::<Option<Uuid>, _>("employee_id").ok().flatten(),
        "payment_method": row.try_get::<Option<String>, _>("payment_method").ok().flatten(),
        "voucher_id": row.try_get::<Option<Uuid>, _>("voucher_id").ok().flatten(),
    })
}

fn row_to_budget_json(row: &sqlx::postgres::PgRow) -> Value {
    json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "tenant_id": row.try_get::<Option<Uuid>, _>("tenant_id").ok().flatten(),
        "department_id": row.try_get::<Option<Uuid>, _>("department_id").ok().flatten(),
        "budget_type": row.try_get::<Option<String>, _>("budget_type").ok().flatten(),
        "fiscal_year": row.try_get::<String, _>("fiscal_year").ok(),
        "total_budget": row.try_get::<rust_decimal::Decimal, _>("total_budget").ok(),
        "total_amount": row.try_get::<rust_decimal::Decimal, _>("total_budget").ok(), // 双兼容：前端 total_amount ← 后端 total_budget
        "used_amount": row.try_get::<rust_decimal::Decimal, _>("used_amount").ok(),
        "remaining_amount": row.try_get::<rust_decimal::Decimal, _>("remaining_amount").ok(),
        "usage_rate": row.try_get::<rust_decimal::Decimal, _>("usage_rate").ok(),
        "status": row.try_get::<String, _>("status").ok(),
        "created_at": row.try_get::<chrono::DateTime<Utc>, _>("created_at").ok(),
        "updated_at": row.try_get::<chrono::DateTime<Utc>, _>("updated_at").ok(),
        "deleted_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("deleted_at").ok().flatten(),
        // 以下字段 DB 无对应列，返回 null 保持前端契约兼容
        "code": null,
        "name": null,
        "period": null,
        "start_date": null,
        "end_date": null,
        "project_id": null,
        "items": null,
    })
}

fn row_to_receivable_json(row: &sqlx::postgres::PgRow) -> Value {
    // 台账表（finance.erp_receivables）口径：币种/核销态为真实列，balance 由金额差派生。
    // invoice_no 同时以 invoice_number 暴露，兼容旧前端字段名（页面已切 invoice_no）。
    let amount: Decimal = row.try_get("amount").unwrap_or_default();
    let received: Decimal = row.try_get("received_amount").unwrap_or_default();
    let invoice_no: Option<String> = row.try_get("invoice_no").ok().flatten();
    json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "receivable_no": row.try_get::<Option<String>, _>("receivable_no").ok().flatten(),
        "invoice_no": invoice_no,
        "invoice_number": invoice_no,
        "customer_id": row.try_get::<Option<Uuid>, _>("customer_id").ok().flatten(),
        "customer_name": row.try_get::<Option<String>, _>("customer_name").ok().flatten(),
        "project_id": row.try_get::<Option<Uuid>, _>("project_id").ok().flatten(),
        "contract_id": row.try_get::<Option<Uuid>, _>("contract_id").ok().flatten(),
        "project_name": row.try_get::<Option<String>, _>("project_name").ok().flatten(),
        "amount": amount,
        "invoice_date": row.try_get::<Option<chrono::NaiveDate>, _>("invoice_date").ok().flatten(),
        "due_date": row.try_get::<Option<chrono::NaiveDate>, _>("due_date").ok().flatten(),
        "status": row.try_get::<Option<String>, _>("status").ok().flatten(),
        "received_amount": received,
        "balance": (amount - received).max(Decimal::ZERO),
        "settlement_status": row.try_get::<Option<String>, _>("settlement_status").ok().flatten(),
        "currency": row.try_get::<Option<String>, _>("currency").ok().flatten(),
        "payment_schedule": row.try_get::<Option<String>, _>("payment_schedule").ok().flatten(),
        "created_at": row.try_get::<chrono::DateTime<Utc>, _>("created_at").ok(),
        "updated_at": row.try_get::<chrono::DateTime<Utc>, _>("updated_at").ok(),
    })
}

fn row_to_payable_json(row: &sqlx::postgres::PgRow) -> Value {
    // 同上：台账表口径，balance / settlement_status / currency 均为真实列或金额差。
    let amount: Decimal = row.try_get("amount").unwrap_or_default();
    let paid: Decimal = row.try_get("paid_amount").unwrap_or_default();
    let invoice_no: Option<String> = row.try_get("invoice_no").ok().flatten();
    json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "payable_no": row.try_get::<Option<String>, _>("payable_no").ok().flatten(),
        "invoice_no": invoice_no,
        "invoice_number": invoice_no,
        "supplier_id": row.try_get::<Option<Uuid>, _>("supplier_id").ok().flatten(),
        "supplier_name": row.try_get::<Option<String>, _>("supplier_name").ok().flatten(),
        "project_id": row.try_get::<Option<Uuid>, _>("project_id").ok().flatten(),
        "contract_id": row.try_get::<Option<Uuid>, _>("contract_id").ok().flatten(),
        "project_name": row.try_get::<Option<String>, _>("project_name").ok().flatten(),
        "category": row.try_get::<Option<String>, _>("category").ok().flatten(),
        "amount": amount,
        "invoice_date": row.try_get::<Option<chrono::NaiveDate>, _>("invoice_date").ok().flatten(),
        "due_date": row.try_get::<Option<chrono::NaiveDate>, _>("due_date").ok().flatten(),
        "status": row.try_get::<Option<String>, _>("status").ok().flatten(),
        "paid_amount": paid,
        "balance": (amount - paid).max(Decimal::ZERO),
        "settlement_status": row.try_get::<Option<String>, _>("settlement_status").ok().flatten(),
        "currency": row.try_get::<Option<String>, _>("currency").ok().flatten(),
        "payment_schedule": row.try_get::<Option<String>, _>("payment_schedule").ok().flatten(),
        "created_at": row.try_get::<chrono::DateTime<Utc>, _>("created_at").ok(),
        "updated_at": row.try_get::<chrono::DateTime<Utc>, _>("updated_at").ok(),
    })
}

// ==================== 路由 ====================

/// V40 批 40 修复：operational 模块四组资源（expenses/budgets/receivables/payables）
/// 原先仅在 `#[utoipa::path]` 文档注解里声明 `security`，路由层未挂任何权限中间件，
/// 任意持有效 JWT 的同租户用户均可调用。照 `settlement_center/routes.rs` 惯例，
/// 按资源 × 动作拆分子 Router 并挂 `require_permission` 精确串匹配。
pub fn create_routes() -> Router<AppState> {
    use axum::routing::{delete, get, post, put};
    use topems_shared_auth::middleware::require_permission;

    // ===== Expenses（费用报销）=====
    let expenses_read = Router::new()
        .route("/expenses", get(list_expenses))
        .route("/expenses/{id}", get(get_expense))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:expense:read",
        )));
    let expenses_create = Router::new()
        .route("/expenses", post(create_expense))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:expense:create",
        )));
    let expenses_update = Router::new()
        .route("/expenses/{id}", put(update_expense))
        .route("/expenses/{id}/pay", post(pay_expense))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:expense:update",
        )));
    let expenses_delete = Router::new()
        .route("/expenses/{id}", delete(delete_expense))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:expense:delete",
        )));

    // ===== Budgets（预算）：写动作统一用 finance:budget:write（细码 create/update/delete 不存在）=====
    let budgets_read = Router::new()
        .route("/budgets", get(list_budgets))
        .route("/budgets/{id}", get(get_budget))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:budget:read",
        )));
    let budgets_write = Router::new()
        .route("/budgets", post(create_budget))
        .route("/budgets/{id}", put(update_budget).delete(delete_budget))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:budget:write",
        )));

    // ===== Receivables（应收）=====
    let receivables_read = Router::new()
        .route("/receivables", get(list_receivables))
        .route("/receivables/{id}", get(get_receivable))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:receivable:read",
        )));
    let receivables_create = Router::new()
        .route("/receivables", post(create_receivable))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:receivable:create",
        )));
    let receivables_update = Router::new()
        .route("/receivables/{id}", put(update_receivable))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:receivable:update",
        )));
    let receivables_delete = Router::new()
        .route("/receivables/{id}", delete(delete_receivable))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:receivable:delete",
        )));

    // ===== Payables（应付）：复用 finance:receivable_payable:* 码族 =====
    let payables_read = Router::new()
        .route("/payables", get(list_payables))
        .route("/payables/{id}", get(get_payable))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:receivable_payable:read",
        )));
    let payables_create = Router::new()
        .route("/payables", post(create_payable))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:receivable_payable:create",
        )));
    let payables_update = Router::new()
        .route("/payables/{id}", put(update_payable))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:receivable_payable:update",
        )));
    let payables_delete = Router::new()
        .route("/payables/{id}", delete(delete_payable))
        .layer(axum::middleware::from_fn(require_permission(
            "finance:receivable_payable:delete",
        )));

    Router::new()
        .merge(expenses_read)
        .merge(expenses_create)
        .merge(expenses_update)
        .merge(expenses_delete)
        .merge(budgets_read)
        .merge(budgets_write)
        .merge(receivables_read)
        .merge(receivables_create)
        .merge(receivables_update)
        .merge(receivables_delete)
        .merge(payables_read)
        .merge(payables_create)
        .merge(payables_update)
        .merge(payables_delete)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claims(is_superuser: bool, tenant_id: Option<&str>) -> Claims {
        Claims {
            sub: "00000000-0000-0000-0000-0000000000aa".to_string(),
            username: "u".to_string(),
            role: "user".to_string(),
            roles: vec![],
            permissions: vec![],
            is_superuser,
            exp: 0,
            iat: 0,
            email: None,
            department: None,
            tenant_id: tenant_id.map(str::to_string),
            department_id: None,
            position_id: None,
            position_code: None,
            must_change_password: false,
        }
    }

    #[test]
    fn superuser_create_uses_own_tenant() {
        // 超管自建数据必须落在自身租户，否则 tenant_id=NULL 会被按租户过滤的列表吞掉（自吞）
        let tid = "00000000-0000-0000-0000-000000000001";
        let got = resolve_create_tenant(&claims(true, Some(tid)));
        assert_eq!(got, Ok(Some(Uuid::parse_str(tid).unwrap())));
    }

    #[test]
    fn superuser_without_tenant_is_rejected() {
        // 统一委托 middleware 版后，超管无租户头不再静默落 NULL 公共行，而是 400。
        // 旧口径下「超管建应收落 NULL、建应付 400」，同一模块两套语义。
        assert_eq!(
            resolve_create_tenant(&claims(true, None)),
            Err((400, "缺少租户上下文".to_string()))
        );
    }

    #[test]
    fn normal_user_requires_tenant() {
        assert_eq!(
            resolve_create_tenant(&claims(false, None)),
            Err((400, "缺少租户上下文".to_string()))
        );
    }

    #[test]
    fn invalid_tenant_is_rejected() {
        assert_eq!(
            resolve_create_tenant(&claims(false, Some("not-a-uuid"))),
            Err((400, "无效的租户ID".to_string()))
        );
    }

    #[test]
    fn write_path_rejects_superuser_without_tenant() {
        // 写路径不允许超管在无租户上下文时按 id 跨租户改删
        assert_eq!(
            resolve_write_tenant(&claims(true, None)),
            Err((400, "缺少租户ID".to_string()))
        );
    }

    #[test]
    fn business_date_accepts_rfc3339_naive_and_date_only() {
        // 历史前端发 RFC3339（FinanceReceivablePayablePage 曾包 T00:00:00Z），M2 起也接受纯日期
        assert_eq!(
            parse_business_date("2026-12-06T00:00:00.000Z"),
            chrono::NaiveDate::from_ymd_opt(2026, 12, 6)
        );
        assert_eq!(
            parse_business_date("2026-12-06T00:00:00+08:00"),
            chrono::NaiveDate::from_ymd_opt(2026, 12, 6)
        );
        assert_eq!(
            parse_business_date("2026-12-06 00:00:00"),
            chrono::NaiveDate::from_ymd_opt(2026, 12, 6)
        );
        assert_eq!(
            parse_business_date("2026-12-06"),
            chrono::NaiveDate::from_ymd_opt(2026, 12, 6)
        );
        assert_eq!(parse_business_date("  "), None);
        assert_eq!(parse_business_date("not-a-date"), None);
    }

    #[test]
    fn write_path_requires_valid_uuid_tenant() {
        let tid = "00000000-0000-0000-0000-000000000001";
        assert_eq!(
            resolve_write_tenant(&claims(false, Some(tid))),
            Ok(Uuid::parse_str(tid).unwrap())
        );
        assert_eq!(
            resolve_write_tenant(&claims(false, Some("not-a-uuid"))),
            Err((400, "无效的租户ID".to_string()))
        );
    }

    #[test]
    fn absent_amount_means_keep_current_value() {
        // 三个 PUT 端点此前用 amount_decimal（缺席回 ZERO）覆盖金额：只改状态即清零。
        let req = json!({ "status": "approved" });
        assert_eq!(optional_amount(&req, "amount"), Ok(None));
        assert_eq!(
            optional_non_negative_amount(&req, "received_amount"),
            Ok(None)
        );
    }

    #[test]
    fn amount_accepts_string_and_number_and_rejects_garbage() {
        assert_eq!(
            optional_amount(&json!({ "amount": "1234.56" }), "amount"),
            Ok(Some(Decimal::from_str("1234.56").unwrap()))
        );
        assert_eq!(
            optional_amount(&json!({ "amount": 88 }), "amount"),
            Ok(Some(Decimal::from(88)))
        );
        assert_eq!(
            optional_amount(&json!({ "amount": "abc" }), "amount"),
            Err("amount 必须是数字".to_string())
        );
    }

    #[test]
    fn create_amount_must_be_positive() {
        assert_eq!(
            required_positive_amount(&json!({}), "amount"),
            Err("amount 不能为空".to_string())
        );
        assert_eq!(
            required_positive_amount(&json!({ "amount": 0 }), "amount"),
            Err("amount 必须大于 0".to_string())
        );
        assert_eq!(
            required_positive_amount(&json!({ "amount": "-1" }), "amount"),
            Err("amount 必须大于 0".to_string())
        );
    }

    #[test]
    fn receipt_count_is_bounded_instead_of_truncated() {
        // 旧实现 `as i32` 截断，超大值会回绕成负数
        assert_eq!(
            optional_receipt_count(&json!({ "receipt_count": 3 })),
            Ok(Some(3))
        );
        assert_eq!(
            optional_receipt_count(&json!({ "receipt_count": 0 })),
            Ok(Some(0))
        );
        assert!(optional_receipt_count(&json!({ "receipt_count": 4_000_000_000i64 })).is_err());
        assert!(optional_receipt_count(&json!({ "receipt_count": -1 })).is_err());
        assert_eq!(optional_receipt_count(&json!({})), Ok(None));
    }

    #[test]
    fn settlement_status_whitelist_matches_aging_queries() {
        // aging.rs / receivable.rs / payable.rs 按 IN ('unpaid','partial') 统计，核销写 written_off
        assert_eq!(
            validate_settlement_status("unpaid"),
            Ok("unpaid".to_string())
        );
        assert_eq!(validate_settlement_status(" Paid "), Ok("paid".to_string()));
        assert_eq!(
            validate_settlement_status("written_off"),
            Ok("written_off".to_string())
        );
        assert!(validate_settlement_status("付清了").is_err());
    }

    #[test]
    fn fiscal_year_accepts_number_and_string() {
        // update 侧旧实现只认字符串，前端发 2026 会被静默丢弃
        assert_eq!(
            json_i32(&json!({ "fiscal_year": 2026 }), "fiscal_year"),
            Some(2026)
        );
        assert_eq!(
            json_i32(&json!({ "fiscal_year": "2027" }), "fiscal_year"),
            Some(2027)
        );
        assert_eq!(
            json_i32(&json!({ "fiscal_year": "abc" }), "fiscal_year"),
            None
        );
        assert_eq!(json_i32(&json!({}), "fiscal_year"), None);
    }
}
