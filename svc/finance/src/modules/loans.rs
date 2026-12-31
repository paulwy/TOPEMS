//! 员工借款模块（BUG-032 一期）
//!
//! 端点：
//! - GET    /loans                       — 分页列表
//! - POST   /loans                       — 新建草稿
//! - GET    /loans/{id}                  — 详情（含还款记录）
//! - PUT    /loans/{id}                  — 编辑草稿
//! - DELETE /loans/{id}                  — 软删除草稿
//! - POST   /loans/{id}/submit           — 提交
//! - POST   /loans/{id}/approve          — 审批通过
//! - POST   /loans/{id}/reject           — 驳回（必须带原因）
//! - POST   /loans/{id}/cancel           — 撤回
//! - POST   /loans/{id}/disburse         — 放款登记
//! - POST   /loans/{id}/repayments       — 登记还款
//!
//! 口径：借款余额 = amount - repaid_amount；还款在事务内锁定主单并校验余额。

use axum::{
    extract::{Extension, Path, Query, State},
    Json,
};
use chrono::{NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::Claims;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use crate::shared::AppState;

const STATUSES: &[&str] = &[
    "draft",
    "pending",
    "approved",
    "disbursed",
    "repaying",
    "closed",
    "rejected",
    "cancelled",
];

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct LoanUpsert {
    employee_id: String,
    employee_name: Option<String>,
    department: Option<String>,
    amount: f64,
    purpose: Option<String>,
    expected_repayment_date: Option<String>,
    note: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct LoanRejectRequest {
    reason: String,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct LoanDisburseRequest {
    disburse_date: Option<String>,
    voucher_no: Option<String>,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct LoanRepaymentRequest {
    repayment_date: Option<String>,
    amount: f64,
    method: Option<String>,
    voucher_no: Option<String>,
    note: Option<String>,
}

fn tenant_id(claims: &Claims) -> Result<Uuid, (u16, String)> {
    match topems_shared_auth::middleware::tenant::try_tenant_id_from_claims(claims) {
        Ok(t) if !t.is_nil() => Ok(t),
        Ok(_) => Err((400, "缺少租户上下文".to_string())),
        Err((code, msg)) => Err((code, msg)),
    }
}

fn parse_uuid(raw: &str, field: &str) -> Result<Uuid, (u16, String)> {
    let id = Uuid::parse_str(raw.trim()).map_err(|_| (422, format!("{} 格式无效", field)))?;
    if id.is_nil() {
        return Err((422, format!("{} 不能为空", field)));
    }
    Ok(id)
}

fn parse_optional_date(raw: Option<&str>, field: &str) -> Result<Option<NaiveDate>, (u16, String)> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| (422, format!("{} 格式无效，应为 YYYY-MM-DD", field)))
}

fn parse_money(raw: f64, field: &str) -> Result<Decimal, (u16, String)> {
    if !raw.is_finite() || raw <= 0.0 {
        return Err((422, format!("{} 必须大于 0", field)));
    }
    let value = Decimal::from_f64_retain(raw).ok_or_else(|| (422, format!("{} 无效", field)))?;
    let rounded = value.round_dp(2);
    if rounded <= Decimal::ZERO {
        return Err((422, format!("{} 必须大于 0", field)));
    }
    Ok(rounded)
}

fn trim_optional(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// 把 `keyword` 转成 ILIKE 模式：字面量匹配，不让用户输入的通配符生效。
///
/// `%`、`_` 是 LIKE 通配符，`\` 是 PostgreSQL LIKE 的默认转义符——三者都剥掉，
/// 否则 `keyword=a\b` 会被解析成 `%a\b%`，`\b` 当字面 `b`，搜什么都搜不到。
fn like_pattern(keyword: &str) -> String {
    format!("%{}%", keyword.replace(['%', '_', '\\'], ""))
}

/// 还款日期口径：不得晚于今天（不允许预登记未来还款），不得早于放款日期。
fn validate_repayment_date(
    repayment_date: NaiveDate,
    disburse_date: Option<NaiveDate>,
    today: NaiveDate,
) -> Result<(), (u16, String)> {
    if repayment_date > today {
        return Err((422, "还款日期不能晚于今天".to_string()));
    }
    if let Some(disburse) = disburse_date {
        if repayment_date < disburse {
            return Err((422, "还款日期不能早于放款日期".to_string()));
        }
    }
    Ok(())
}

/// 放款日期口径：不得晚于今天，不得早于审批通过日期（`approved_at` 落在该日或之前）。
fn validate_disburse_date(
    disburse_date: NaiveDate,
    approved_at: Option<chrono::DateTime<Utc>>,
    today: NaiveDate,
) -> Result<(), (u16, String)> {
    if disburse_date > today {
        return Err((422, "放款日期不能晚于今天".to_string()));
    }
    if let Some(approved_at) = approved_at {
        if disburse_date < approved_at.date_naive() {
            return Err((422, "放款日期不能早于审批通过日期".to_string()));
        }
    }
    Ok(())
}

#[derive(Debug)]
struct ParsedLoan {
    employee_id: Uuid,
    employee_name: Option<String>,
    department: Option<String>,
    amount: Decimal,
    purpose: Option<String>,
    expected_repayment_date: Option<NaiveDate>,
    note: Option<String>,
}

fn parse_loan(req: &LoanUpsert) -> Result<ParsedLoan, (u16, String)> {
    Ok(ParsedLoan {
        employee_id: parse_uuid(&req.employee_id, "employee_id")?,
        employee_name: trim_optional(req.employee_name.clone()),
        department: trim_optional(req.department.clone()),
        amount: parse_money(req.amount, "amount")?,
        purpose: trim_optional(req.purpose.clone()),
        expected_repayment_date: parse_optional_date(
            req.expected_repayment_date.as_deref(),
            "expected_repayment_date",
        )?,
        note: trim_optional(req.note.clone()),
    })
}

fn validate_status(raw: Option<&str>) -> Result<Option<String>, (u16, String)> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty() && *s != "all") else {
        return Ok(None);
    };
    if !STATUSES.contains(&raw) {
        return Err((422, format!("status 无效：{}", raw)));
    }
    Ok(Some(raw.to_string()))
}

fn validate_method(raw: Option<&str>) -> Result<String, (u16, String)> {
    let method = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("bank");
    if matches!(method, "cash" | "bank" | "payroll" | "other") {
        Ok(method.to_string())
    } else {
        Err((422, "还款方式无效".to_string()))
    }
}

fn tenant_id_of(claims: &Claims) -> Result<Uuid, (u16, String)> {
    tenant_id(claims)
}

fn row_to_json(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    let amount = row.try_get::<Decimal, _>("amount").ok();
    let repaid = row.try_get::<Decimal, _>("repaid_amount").ok();
    serde_json::json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "loan_no": row.try_get::<String, _>("loan_no").ok(),
        "employee_id": row.try_get::<Uuid, _>("employee_id").ok(),
        "employee_name": row.try_get::<Option<String>, _>("employee_name").ok().flatten(),
        "department": row.try_get::<Option<String>, _>("department").ok().flatten(),
        "amount": amount,
        "repaid_amount": repaid,
        "outstanding_amount": match (amount, repaid) { (Some(a), Some(r)) => Some(a - r), _ => None },
        "purpose": row.try_get::<Option<String>, _>("purpose").ok().flatten(),
        "expected_repayment_date": row.try_get::<Option<NaiveDate>, _>("expected_repayment_date").ok().flatten(),
        "status": row.try_get::<String, _>("status").ok(),
        "applied_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("applied_at").ok().flatten(),
        "approved_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("approved_at").ok().flatten(),
        "approved_by": row.try_get::<Option<String>, _>("approved_by").ok().flatten(),
        "disbursed_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("disbursed_at").ok().flatten(),
        "disbursed_by": row.try_get::<Option<String>, _>("disbursed_by").ok().flatten(),
        "disburse_date": row.try_get::<Option<NaiveDate>, _>("disburse_date").ok().flatten(),
        "closed_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("closed_at").ok().flatten(),
        "reject_reason": row.try_get::<Option<String>, _>("reject_reason").ok().flatten(),
        "voucher_no": row.try_get::<Option<String>, _>("voucher_no").ok().flatten(),
        "note": row.try_get::<Option<String>, _>("note").ok().flatten(),
        "created_by": row.try_get::<Option<String>, _>("created_by").ok().flatten(),
        "created_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("created_at").ok().flatten(),
        "updated_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("updated_at").ok().flatten(),
    })
}

fn repayment_to_json(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "loan_id": row.try_get::<Uuid, _>("loan_id").ok(),
        "repayment_date": row.try_get::<NaiveDate, _>("repayment_date").ok(),
        "amount": row.try_get::<Decimal, _>("amount").ok(),
        "method": row.try_get::<String, _>("method").ok(),
        "voucher_no": row.try_get::<Option<String>, _>("voucher_no").ok().flatten(),
        "note": row.try_get::<Option<String>, _>("note").ok().flatten(),
        "created_by": row.try_get::<Option<String>, _>("created_by").ok().flatten(),
        "created_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("created_at").ok().flatten(),
    })
}

fn new_loan_no() -> String {
    let suffix = &Uuid::new_v4().simple().to_string()[..8];
    format!("LN-{}-{}", Utc::now().format("%Y%m"), suffix.to_uppercase())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:loan:read"])),
    path = "/loans",
    tag = "Loan",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页数量"),
        ("employee_id" = Option<String>, Query, description = "员工 ID"),
        ("status" = Option<String>, Query, description = "借款状态"),
        ("keyword" = Option<String>, Query, description = "单号/员工/用途"),
    ),
    responses(
        (status = 200, description = "借款列表", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_loans(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id_of(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let page = params
        .get("page")
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        })
        .unwrap_or(1)
        .max(1);
    let page_size = params
        .get("page_size")
        .or_else(|| params.get("pageSize"))
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        })
        .unwrap_or(20)
        .clamp(1, 100);
    let offset = (page - 1) * page_size;
    let employee_id = match params.get("employee_id").and_then(|v| v.as_str()) {
        Some(raw) if !raw.trim().is_empty() => match parse_uuid(raw, "employee_id") {
            Ok(id) => Some(id),
            Err((code, msg)) => return ApiResponse::error(code, &msg),
        },
        _ => None,
    };
    let status = match validate_status(params.get("status").and_then(|v| v.as_str())) {
        Ok(s) => s,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let keyword = params
        .get("keyword")
        .or_else(|| params.get("search"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(like_pattern);

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction(
                "请求事务缺失".to_string(),
            ))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let rows = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT id, loan_no, employee_id, employee_name, department, amount, repaid_amount,
                  purpose, expected_repayment_date, status, applied_at, approved_at, approved_by,
                  disbursed_at, disbursed_by, disburse_date, closed_at, reject_reason, voucher_no,
                  note, created_by, created_at, updated_at
           FROM finance.loan_requests
           WHERE deleted_at IS NULL AND tenant_id = $3::uuid
             AND ($1::uuid IS NULL OR employee_id = $1::uuid)
             AND ($2::text IS NULL OR status = $2)
             AND ($4::text IS NULL OR loan_no ILIKE $4 OR employee_name ILIKE $4 OR purpose ILIKE $4)
           ORDER BY created_at DESC
           LIMIT $5 OFFSET $6"#
    ))
    .bind(employee_id)
    .bind(&status)
    .bind(tenant_id)
    .bind(&keyword)
    .bind(i64::try_from(page_size).unwrap_or(i64::MAX))
    .bind(i64::try_from(offset).unwrap_or(i64::MAX))
    .fetch_all(&mut scope)
    .await;

    let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        r#"SELECT COUNT(*) FROM finance.loan_requests
           WHERE deleted_at IS NULL AND tenant_id = $3::uuid
             AND ($1::uuid IS NULL OR employee_id = $1::uuid)
             AND ($2::text IS NULL OR status = $2)
             AND ($4::text IS NULL OR loan_no ILIKE $4 OR employee_name ILIKE $4 OR purpose ILIKE $4)"#
    ))
    .bind(employee_id)
    .bind(&status)
    .bind(tenant_id)
    .bind(&keyword)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => return crate::shared::err_resp(TopemsError::DatabaseQuery(e.to_string())),
    };

    match rows {
        Ok(rows) => ApiResponse::success(
            serde_json::json!({
                "items": rows.iter().map(row_to_json).collect::<Vec<_>>(),
                "total": total,
                "page": page,
                "page_size": page_size,
            }),
            "查询成功",
        ),
        Err(e) => crate::shared::err_resp(TopemsError::DatabaseQuery(e.to_string())),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:loan:read"])),
    path = "/loans/{id}",
    tag = "Loan",
    params(("id" = String, Path, description = "借款 ID")),
    responses(
        (status = 200, description = "借款详情", body = ApiResponse<serde_json::Value>),
        (status = 404, description = "借款不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_loan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id_of(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let loan_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("借款 ID 格式无效"),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction(
                "请求事务缺失".to_string(),
            ))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let row = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT id, loan_no, employee_id, employee_name, department, amount, repaid_amount,
                  purpose, expected_repayment_date, status, applied_at, approved_at, approved_by,
                  disbursed_at, disbursed_by, disburse_date, closed_at, reject_reason, voucher_no,
                  note, created_by, created_at, updated_at
           FROM finance.loan_requests
           WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
    ))
    .bind(loan_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let row = match row {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::error(404, "借款不存在或已删除"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询借款失败", e)),
    };

    let repayments = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT id, loan_id, repayment_date, amount, method, voucher_no, note, created_by, created_at
           FROM finance.loan_repayments
           WHERE loan_id = $1 AND tenant_id = $2 AND deleted_at IS NULL
           ORDER BY repayment_date, created_at"#
    ))
    .bind(loan_id)
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    match repayments {
        Ok(rows) => {
            let mut json = row_to_json(&row);
            json["repayments"] =
                serde_json::Value::Array(rows.iter().map(repayment_to_json).collect());
            ApiResponse::success(json, "查询成功")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("查询还款记录失败", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:loan:create"])),
    path = "/loans",
    tag = "Loan",
    request_body = LoanUpsert,
    responses(
        (status = 200, description = "创建借款成功", body = ApiResponse<serde_json::Value>),
        (status = 422, description = "参数无效"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn create_loan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<LoanUpsert>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id_of(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let parsed = match parse_loan(&req) {
        Ok(p) => p,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction(
                "请求事务缺失".to_string(),
            ))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let loan_no = new_loan_no();
    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"INSERT INTO finance.loan_requests
               (tenant_id, loan_no, employee_id, employee_name, department, amount, purpose,
                expected_repayment_date, note, created_by)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
           RETURNING id, loan_no, employee_id, employee_name, department, amount, repaid_amount,
                     purpose, expected_repayment_date, status, applied_at, approved_at, approved_by,
                     disbursed_at, disbursed_by, disburse_date, closed_at, reject_reason, voucher_no,
                     note, created_by, created_at, updated_at"#
    ))
    .bind(tenant_id)
    .bind(&loan_no)
    .bind(parsed.employee_id)
    .bind(&parsed.employee_name)
    .bind(&parsed.department)
    .bind(parsed.amount)
    .bind(&parsed.purpose)
    .bind(parsed.expected_repayment_date)
    .bind(&parsed.note)
    .bind(&claims.username)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(row) => ApiResponse::success(row_to_json(&row), "创建成功"),
        Err(sqlx::Error::Database(e)) if e.code().as_deref() == Some("23505") => {
            ApiResponse::error(409, "借款单号冲突，请重试")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("创建借款失败", e)),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:loan:update"])),
    path = "/loans/{id}",
    tag = "Loan",
    params(("id" = String, Path, description = "借款 ID")),
    request_body = LoanUpsert,
    responses(
        (status = 200, description = "更新借款成功", body = ApiResponse<serde_json::Value>),
        (status = 409, description = "非草稿不可编辑"),
        (status = 422, description = "参数无效"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn update_loan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<LoanUpsert>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id_of(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let loan_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("借款 ID 格式无效"),
    };
    let parsed = match parse_loan(&req) {
        Ok(p) => p,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction(
                "请求事务缺失".to_string(),
            ))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"UPDATE finance.loan_requests
           SET employee_id = $1, employee_name = $2, department = $3, amount = $4,
               purpose = $5, expected_repayment_date = $6, note = $7, updated_at = NOW()
           WHERE id = $8 AND tenant_id = $9 AND deleted_at IS NULL AND status = 'draft'
           RETURNING id, loan_no, employee_id, employee_name, department, amount, repaid_amount,
                     purpose, expected_repayment_date, status, applied_at, approved_at, approved_by,
                     disbursed_at, disbursed_by, disburse_date, closed_at, reject_reason, voucher_no,
                     note, created_by, created_at, updated_at"#
    ))
    .bind(parsed.employee_id)
    .bind(&parsed.employee_name)
    .bind(&parsed.department)
    .bind(parsed.amount)
    .bind(&parsed.purpose)
    .bind(parsed.expected_repayment_date)
    .bind(&parsed.note)
    .bind(loan_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(row)) => ApiResponse::success(row_to_json(&row), "更新成功"),
        Ok(None) => ApiResponse::error(409, "仅草稿状态的借款可编辑"),
        Err(e) => ApiResponse::from(TopemsError::internal("更新借款失败", e)),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["finance:loan:delete"])),
    path = "/loans/{id}",
    tag = "Loan",
    params(("id" = String, Path, description = "借款 ID")),
    responses(
        (status = 200, description = "删除借款成功", body = ApiResponse<serde_json::Value>),
        (status = 409, description = "非草稿不可删除"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn delete_loan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id_of(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let loan_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("借款 ID 格式无效"),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction(
                "请求事务缺失".to_string(),
            ))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"UPDATE finance.loan_requests SET deleted_at = NOW(), updated_at = NOW()
           WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL AND status = 'draft'
           RETURNING id"#
    ))
    .bind(loan_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(row)) => {
            let id: Uuid = row.try_get("id").unwrap_or(loan_id);
            ApiResponse::success(serde_json::json!({ "id": id }), "删除成功")
        }
        Ok(None) => ApiResponse::error(409, "仅草稿状态的借款可删除"),
        Err(e) => ApiResponse::from(TopemsError::internal("删除借款失败", e)),
    }
}

async fn transition(
    state: &AppState,
    txn_arc: &RlsTxnCell,
    tenant_id: Uuid,
    loan_id: Uuid,
    expected: &str,
    next: &str,
    actor: Option<&str>,
    reason: Option<&str>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction(
                "请求事务缺失".to_string(),
            ))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"UPDATE finance.loan_requests
           SET status = $1::text,
               applied_at = CASE WHEN $1::text = 'pending' THEN NOW() ELSE applied_at END,
               approved_at = CASE WHEN $1::text = 'approved' THEN NOW() ELSE approved_at END,
               approved_by = CASE WHEN $1::text = 'approved' THEN $2::text ELSE approved_by END,
               reject_reason = CASE WHEN $1::text = 'rejected' THEN $3::text ELSE reject_reason END,
               updated_at = NOW()
           WHERE id = $4 AND tenant_id = $5 AND deleted_at IS NULL AND status = $6::text
           RETURNING id, loan_no, employee_id, employee_name, department, amount, repaid_amount,
                     purpose, expected_repayment_date, status, applied_at, approved_at, approved_by,
                     disbursed_at, disbursed_by, disburse_date, closed_at, reject_reason, voucher_no,
                     note, created_by, created_at, updated_at"#
    ))
    .bind(next)
    .bind(actor)
    .bind(reason)
    .bind(loan_id)
    .bind(tenant_id)
    .bind(expected)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(row)) => ApiResponse::success(row_to_json(&row), "操作成功"),
        Ok(None) => ApiResponse::error(409, "当前状态不允许此操作"),
        Err(e) => ApiResponse::from(TopemsError::internal("更新借款状态失败", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:loan:update"])),
    path = "/loans/{id}/submit",
    tag = "Loan",
    params(("id" = String, Path, description = "借款 ID")),
    responses(
        (status = 200, description = "提交成功", body = ApiResponse<serde_json::Value>),
        (status = 409, description = "仅草稿可提交"),
    ),
)]
pub async fn submit_loan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id_of(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let loan_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("借款 ID 格式无效"),
    };
    transition(
        &state, &txn_arc, tenant_id, loan_id, "draft", "pending", None, None,
    )
    .await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:loan:approve"])),
    path = "/loans/{id}/approve",
    tag = "Loan",
    params(("id" = String, Path, description = "借款 ID")),
    responses(
        (status = 200, description = "审批通过", body = ApiResponse<serde_json::Value>),
        (status = 409, description = "仅待审批可操作"),
    ),
)]
pub async fn approve_loan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id_of(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let loan_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("借款 ID 格式无效"),
    };
    transition(
        &state,
        &txn_arc,
        tenant_id,
        loan_id,
        "pending",
        "approved",
        Some(&claims.username),
        None,
    )
    .await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:loan:approve"])),
    path = "/loans/{id}/reject",
    tag = "Loan",
    params(("id" = String, Path, description = "借款 ID")),
    request_body = LoanRejectRequest,
    responses(
        (status = 200, description = "驳回成功", body = ApiResponse<serde_json::Value>),
        (status = 409, description = "仅待审批可驳回"),
        (status = 422, description = "驳回原因必填"),
    ),
)]
pub async fn reject_loan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<LoanRejectRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id_of(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let loan_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("借款 ID 格式无效"),
    };
    let reason = req.reason.trim();
    if reason.is_empty() {
        return ApiResponse::error(422, "驳回原因必填");
    }
    transition(
        &state,
        &txn_arc,
        tenant_id,
        loan_id,
        "pending",
        "rejected",
        Some(&claims.username),
        Some(reason),
    )
    .await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:loan:update"])),
    path = "/loans/{id}/cancel",
    tag = "Loan",
    params(("id" = String, Path, description = "借款 ID")),
    responses(
        (status = 200, description = "撤回成功", body = ApiResponse<serde_json::Value>),
        (status = 409, description = "仅草稿/待审批可撤回"),
    ),
)]
pub async fn cancel_loan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id_of(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let loan_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("借款 ID 格式无效"),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction(
                "请求事务缺失".to_string(),
            ))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"UPDATE finance.loan_requests SET status = 'cancelled', updated_at = NOW()
           WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL AND status IN ('draft','pending')
           RETURNING id, loan_no, employee_id, employee_name, department, amount, repaid_amount,
                     purpose, expected_repayment_date, status, applied_at, approved_at, approved_by,
                     disbursed_at, disbursed_by, disburse_date, closed_at, reject_reason, voucher_no,
                     note, created_by, created_at, updated_at"#
    ))
    .bind(loan_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    match result {
        Ok(Some(row)) => ApiResponse::success(row_to_json(&row), "撤回成功"),
        Ok(None) => ApiResponse::error(409, "当前状态不允许撤回"),
        Err(e) => ApiResponse::from(TopemsError::internal("撤回借款失败", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:loan:disburse"])),
    path = "/loans/{id}/disburse",
    tag = "Loan",
    params(("id" = String, Path, description = "借款 ID")),
    request_body = LoanDisburseRequest,
    responses(
        (status = 200, description = "放款成功", body = ApiResponse<serde_json::Value>),
        (status = 409, description = "仅已审批可放款"),
        (status = 422, description = "参数无效"),
    ),
)]
pub async fn disburse_loan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<LoanDisburseRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id_of(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let loan_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("借款 ID 格式无效"),
    };
    let disburse_date = match parse_optional_date(req.disburse_date.as_deref(), "disburse_date") {
        Ok(v) => v.unwrap_or_else(|| Utc::now().date_naive()),
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let voucher_no = trim_optional(req.voucher_no.clone());
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction(
                "请求事务缺失".to_string(),
            ))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    // 放款日期不得晚于今天、不得早于审批通过日期：否则放款流水日期早于审批时间，
    // 借款台账与凭证的时序会倒挂。
    let approved_at: Option<chrono::DateTime<Utc>> =
        match sqlx::query_scalar(only_own_schema_query!(
            "finance",
            "SELECT approved_at FROM finance.loan_requests
             WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL AND status = 'approved'"
        ))
        .bind(loan_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(v) => v.flatten(),
            Err(e) => return crate::shared::err_resp(TopemsError::DatabaseQuery(e.to_string())),
        };
    if let Err((code, msg)) =
        validate_disburse_date(disburse_date, approved_at, Utc::now().date_naive())
    {
        return ApiResponse::error(code, &msg);
    }
    let result = sqlx::query(only_own_schema_query!(
        "finance",
        r#"UPDATE finance.loan_requests
           SET status = 'disbursed', disbursed_at = NOW(), disbursed_by = $1,
               disburse_date = $2, voucher_no = $3, updated_at = NOW()
           WHERE id = $4 AND tenant_id = $5 AND deleted_at IS NULL AND status = 'approved'
           RETURNING id, loan_no, employee_id, employee_name, department, amount, repaid_amount,
                     purpose, expected_repayment_date, status, applied_at, approved_at, approved_by,
                     disbursed_at, disbursed_by, disburse_date, closed_at, reject_reason, voucher_no,
                     note, created_by, created_at, updated_at"#
    ))
    .bind(&claims.username)
    .bind(disburse_date)
    .bind(voucher_no)
    .bind(loan_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    match result {
        Ok(Some(row)) => ApiResponse::success(row_to_json(&row), "放款成功"),
        Ok(None) => ApiResponse::error(409, "仅已审批状态的借款可放款"),
        Err(e) => ApiResponse::from(TopemsError::internal("放款登记失败", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:loan:repay"])),
    path = "/loans/{id}/repayments",
    tag = "Loan",
    params(("id" = String, Path, description = "借款 ID")),
    request_body = LoanRepaymentRequest,
    responses(
        (status = 200, description = "还款登记成功", body = ApiResponse<serde_json::Value>),
        (status = 409, description = "状态不允许还款"),
        (status = 422, description = "金额或参数无效"),
    ),
)]
pub async fn repay_loan(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<LoanRepaymentRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id_of(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let loan_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("借款 ID 格式无效"),
    };
    let amount = match parse_money(req.amount, "amount") {
        Ok(v) => v,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let repayment_date = match parse_optional_date(req.repayment_date.as_deref(), "repayment_date")
    {
        Ok(v) => v.unwrap_or_else(|| Utc::now().date_naive()),
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let method = match validate_method(req.method.as_deref()) {
        Ok(v) => v,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let voucher_no = trim_optional(req.voucher_no.clone());
    let note = trim_optional(req.note.clone());

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction(
                "请求事务缺失".to_string(),
            ))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let loan = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT id, amount, repaid_amount, status, disburse_date FROM finance.loan_requests
           WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
           FOR UPDATE"#
    ))
    .bind(loan_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let loan = match loan {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::error(404, "借款不存在或已删除"),
        Err(e) => return ApiResponse::from(TopemsError::internal("锁定借款失败", e)),
    };
    let status: String = match loan.try_get("status") {
        Ok(v) => v,
        Err(e) => return crate::shared::err_resp(TopemsError::DatabaseQuery(e.to_string())),
    };
    if status != "disbursed" && status != "repaying" {
        return ApiResponse::error(409, "仅已放款/还款中的借款可登记还款");
    }
    let total: Decimal = match loan.try_get("amount") {
        Ok(v) => v,
        Err(e) => return crate::shared::err_resp(TopemsError::DatabaseQuery(e.to_string())),
    };
    let repaid: Decimal = match loan.try_get("repaid_amount") {
        Ok(v) => v,
        Err(e) => return crate::shared::err_resp(TopemsError::DatabaseQuery(e.to_string())),
    };
    let outstanding = total - repaid;
    if amount > outstanding {
        return ApiResponse::error(422, "还款金额不能超过未还余额");
    }
    // 放款日期之前不可能发生还款；未来日期属预登记，会让余额与实际到账错位。
    let disburse_date: Option<NaiveDate> = match loan.try_get("disburse_date") {
        Ok(v) => v,
        Err(e) => return crate::shared::err_resp(TopemsError::DatabaseQuery(e.to_string())),
    };
    if let Err((code, msg)) =
        validate_repayment_date(repayment_date, disburse_date, Utc::now().date_naive())
    {
        return ApiResponse::error(code, &msg);
    }
    let new_repaid = repaid + amount;
    let new_status = if new_repaid == total {
        "closed"
    } else {
        "repaying"
    };

    let inserted = sqlx::query(only_own_schema_query!(
        "finance",
        r#"INSERT INTO finance.loan_repayments
               (tenant_id, loan_id, repayment_date, amount, method, voucher_no, note, created_by)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
           RETURNING id, loan_id, repayment_date, amount, method, voucher_no, note, created_by, created_at"#
    ))
    .bind(tenant_id)
    .bind(loan_id)
    .bind(repayment_date)
    .bind(amount)
    .bind(&method)
    .bind(&voucher_no)
    .bind(&note)
    .bind(&claims.username)
    .fetch_one(&mut scope)
    .await;

    let repayment = match inserted {
        Ok(row) => row,
        Err(e) => return ApiResponse::from(TopemsError::internal("登记还款失败", e)),
    };

    let updated = sqlx::query(only_own_schema_query!(
        "finance",
        r#"UPDATE finance.loan_requests
           SET repaid_amount = $1,
               status = $2::text,
               closed_at = CASE WHEN $2::text = 'closed' THEN NOW() ELSE closed_at END,
               updated_at = NOW()
           WHERE id = $3 AND tenant_id = $4 AND deleted_at IS NULL
           RETURNING id, loan_no, employee_id, employee_name, department, amount, repaid_amount,
                     purpose, expected_repayment_date, status, applied_at, approved_at, approved_by,
                     disbursed_at, disbursed_by, disburse_date, closed_at, reject_reason, voucher_no,
                     note, created_by, created_at, updated_at"#
    ))
    .bind(new_repaid)
    .bind(new_status)
    .bind(loan_id)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    match updated {
        Ok(row) => {
            let mut json = row_to_json(&row);
            json["repayment"] = repayment_to_json(&repayment);
            ApiResponse::success(json, "还款登记成功")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("回写借款余额失败", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload() -> LoanUpsert {
        LoanUpsert {
            employee_id: "0bf7cb12-4d2c-5edc-9bfe-9f97c7b9905b".to_string(),
            employee_name: Some("测试员工".to_string()),
            department: Some("生产部".to_string()),
            amount: 1000.0,
            purpose: Some("差旅备用".to_string()),
            expected_repayment_date: Some("2027-01-31".to_string()),
            note: None,
        }
    }

    #[test]
    fn parses_valid_loan() {
        let parsed = parse_loan(&payload()).expect("valid");
        assert_eq!(parsed.amount.to_string(), "1000");
        assert_eq!(
            parsed.expected_repayment_date.unwrap().to_string(),
            "2027-01-31"
        );
    }

    #[test]
    fn rejects_zero_or_negative_amount() {
        let mut req = payload();
        req.amount = 0.0;
        assert_eq!(parse_loan(&req).unwrap_err().0, 422);
        req.amount = -1.0;
        assert_eq!(parse_loan(&req).unwrap_err().0, 422);
    }

    #[test]
    fn rejects_bad_employee_uuid() {
        let mut req = payload();
        req.employee_id = "not-a-uuid".to_string();
        assert_eq!(parse_loan(&req).unwrap_err().0, 422);
    }

    #[test]
    fn rejects_bad_expected_date() {
        let mut req = payload();
        req.expected_repayment_date = Some("2026-13-01".to_string());
        assert_eq!(parse_loan(&req).unwrap_err().0, 422);
    }

    #[test]
    fn validates_repayment_method() {
        assert_eq!(validate_method(Some("cash")).unwrap(), "cash");
        assert_eq!(validate_method(None).unwrap(), "bank");
        assert_eq!(validate_method(Some("bitcoin")).unwrap_err().0, 422);
    }

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").expect("date")
    }

    #[test]
    fn strips_like_wildcards_including_escape_char() {
        // `\` 是 LIKE 的默认转义符，留下它会把后续字符吃掉。
        assert_eq!(like_pattern(r"a\b"), "%ab%");
        assert_eq!(like_pattern("50%_off"), "%50off%");
        assert_eq!(like_pattern("BK-2026-01"), "%BK-2026-01%");
    }

    #[test]
    fn repayment_date_rejects_future_and_pre_disburse() {
        let today = d("2026-12-30");
        assert!(validate_repayment_date(d("2026-12-30"), Some(d("2026-12-01")), today).is_ok());
        // 未来日期
        assert_eq!(
            validate_repayment_date(d("2026-12-31"), Some(d("2026-12-01")), today)
                .unwrap_err()
                .0,
            422
        );
        // 早于放款日
        assert_eq!(
            validate_repayment_date(d("2026-11-30"), Some(d("2026-12-01")), today)
                .unwrap_err()
                .1,
            "还款日期不能早于放款日期"
        );
        // 放款日当天可还
        assert!(validate_repayment_date(d("2026-12-01"), Some(d("2026-12-01")), today).is_ok());
        // 无放款日（历史数据）不拦
        assert!(validate_repayment_date(d("2026-01-01"), None, today).is_ok());
    }

    #[test]
    fn disburse_date_rejects_future_and_pre_approval() {
        let today = d("2026-12-30");
        let approved = chrono::DateTime::parse_from_rfc3339("2026-12-10T03:00:00Z")
            .expect("ts")
            .with_timezone(&Utc);
        assert!(validate_disburse_date(d("2026-12-10"), Some(approved), today).is_ok());
        assert_eq!(
            validate_disburse_date(d("2026-12-31"), Some(approved), today)
                .unwrap_err()
                .0,
            422
        );
        assert_eq!(
            validate_disburse_date(d("2026-12-09"), Some(approved), today)
                .unwrap_err()
                .1,
            "放款日期不能早于审批通过日期"
        );
        // 审批时间落在放款日当天（UTC 03:00）→ 允许
        assert!(validate_disburse_date(d("2026-12-10"), Some(approved), today).is_ok());
        // 无审批时间不拦
        assert!(validate_disburse_date(d("2026-01-01"), None, today).is_ok());
    }
}
