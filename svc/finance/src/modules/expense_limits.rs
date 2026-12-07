//! 费用限额管理（BUG-033 二期）
//!
//! 端点：
//! - GET    /expense-limits              — 分页列表（employee_id/category/enabled 过滤）
//! - POST   /expense-limits              — 新建
//! - PUT    /expense-limits/{id}         — 更新
//! - DELETE /expense-limits/{id}         — 软删除
//!
//! 限额口径：员工 + 类别 + 周期（首期 monthly），`employee_id` 为空表示租户兜底。
//! 该页只做配置维护；提交时的硬拦截与审批覆盖仍在 `mod.rs` 的报销流程内。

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

#[derive(Debug, Deserialize, utoipa::ToSchema)]
pub struct ExpenseLimitUpsert {
    employee_id: Option<String>,
    category: String,
    #[serde(default = "default_period_type")]
    period_type: String,
    effective_from: String,
    effective_to: Option<String>,
    limit_amount: f64,
    #[serde(default = "default_currency")]
    currency: String,
    #[serde(default = "default_enabled")]
    enabled: bool,
}

fn default_period_type() -> String {
    "monthly".to_string()
}
fn default_currency() -> String {
    "CNY".to_string()
}
fn default_enabled() -> bool {
    true
}

fn tenant_id(claims: &Claims) -> Result<Uuid, (u16, String)> {
    match topems_shared_auth::middleware::tenant::try_tenant_id_from_claims(claims) {
        Ok(t) if !t.is_nil() => Ok(t),
        Ok(_) => Err((400, "缺少租户上下文".to_string())),
        Err((code, msg)) => Err((code, msg)),
    }
}

fn parse_uuid(raw: Option<&str>, field: &str) -> Result<Option<Uuid>, (u16, String)> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let id = Uuid::parse_str(raw).map_err(|_| (422, format!("{} 格式无效", field)))?;
    Ok((!id.is_nil()).then_some(id))
}

fn parse_date(raw: &str, field: &str) -> Result<NaiveDate, (u16, String)> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d")
        .map_err(|_| (422, format!("{} 格式无效，应为 YYYY-MM-DD", field)))
}

fn validate_category(category: &str) -> Result<(), (u16, String)> {
    if matches!(
        category,
        "transport" | "accommodation" | "meal" | "office" | "communication" | "other"
    ) {
        Ok(())
    } else {
        Err((422, "费用类别无效".to_string()))
    }
}

#[derive(Debug)]
struct ParsedLimit {
    employee_id: Option<Uuid>,
    category: String,
    period_type: String,
    effective_from: NaiveDate,
    effective_to: Option<NaiveDate>,
    limit_amount: Decimal,
    currency: String,
    enabled: bool,
}

fn parse_payload(req: &ExpenseLimitUpsert) -> Result<ParsedLimit, (u16, String)> {
    let employee_id = parse_uuid(req.employee_id.as_deref(), "employee_id")?;
    validate_category(&req.category)?;
    if req.period_type != "monthly" {
        return Err((422, "首期仅支持 monthly 限额".to_string()));
    }
    if !req.limit_amount.is_finite() || req.limit_amount < 0.0 {
        return Err((422, "限额金额必须大于或等于 0".to_string()));
    }
    let limit_amount = Decimal::from_f64_retain(req.limit_amount)
        .ok_or_else(|| (422, "限额金额无效".to_string()))?;
    let effective_from = parse_date(&req.effective_from, "effective_from")?;
    let effective_to = req
        .effective_to
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| parse_date(s, "effective_to"))
        .transpose()?;
    if effective_to.is_some_and(|to| to < effective_from) {
        return Err((422, "生效结束日不能早于生效开始日".to_string()));
    }
    let currency = req.currency.trim();
    if currency.is_empty() || currency.len() > 8 {
        return Err((422, "币种无效".to_string()));
    }
    Ok(ParsedLimit {
        employee_id,
        category: req.category.trim().to_string(),
        period_type: req.period_type.trim().to_string(),
        effective_from,
        effective_to,
        limit_amount,
        currency: currency.to_string(),
        enabled: req.enabled,
    })
}

fn row_to_json(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "employee_id": row.try_get::<Option<Uuid>, _>("employee_id").ok().flatten(),
        "category": row.try_get::<String, _>("category").ok(),
        "period_type": row.try_get::<String, _>("period_type").ok(),
        "effective_from": row.try_get::<NaiveDate, _>("effective_from").ok(),
        "effective_to": row.try_get::<Option<NaiveDate>, _>("effective_to").ok().flatten(),
        "limit_amount": row.try_get::<Decimal, _>("limit_amount").ok(),
        "currency": row.try_get::<String, _>("currency").ok(),
        "enabled": row.try_get::<bool, _>("enabled").ok(),
        "created_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("created_at").ok().flatten(),
        "updated_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("updated_at").ok().flatten(),
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:expense_approval:read"])),
    path = "/expense-limits",
    tag = "Expense Approval",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页数量"),
        ("employee_id" = Option<String>, Query, description = "员工 ID"),
        ("category" = Option<String>, Query, description = "费用类别"),
        ("enabled" = Option<String>, Query, description = "true/false/all"),
    ),
    responses(
        (status = 200, description = "获取费用限额列表成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_expense_limits(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let page = params
        .get("page")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .max(1);
    let page_size = params
        .get("page_size")
        .and_then(|v| v.as_u64())
        .unwrap_or(20)
        .min(100);
    let offset = (page - 1) * page_size;
    let employee_id = match parse_uuid(
        params.get("employee_id").and_then(|v| v.as_str()),
        "employee_id",
    ) {
        Ok(v) => v,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let category = params
        .get("category")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all");
    let enabled = match params.get("enabled").and_then(|v| v.as_str()) {
        None | Some("all") | Some("") => None,
        Some("true") => Some(true),
        Some("false") => Some(false),
        Some(_) => return ApiResponse::bad_request("enabled 仅支持 true/false/all"),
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

    let rows = sqlx::query(only_own_schema_query!(
        "finance",
        r#"SELECT id, employee_id, category, period_type, effective_from, effective_to,
                  limit_amount, currency, enabled, created_at, updated_at
           FROM finance.expense_limits
           WHERE deleted_at IS NULL AND tenant_id = $3::uuid
             AND ($1::uuid IS NULL OR employee_id = $1::uuid)
             AND ($2::text IS NULL OR category = $2)
             AND ($4::bool IS NULL OR enabled = $4::bool)
           ORDER BY category, employee_id NULLS FIRST, effective_from DESC
           LIMIT $5 OFFSET $6"#
    ))
    .bind(employee_id)
    .bind(category)
    .bind(tenant_id)
    .bind(enabled)
    .bind(i64::try_from(page_size).unwrap_or(i64::MAX))
    .bind(i64::try_from(offset).unwrap_or(i64::MAX))
    .fetch_all(&mut scope)
    .await;

    let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        r#"SELECT COUNT(*) FROM finance.expense_limits
           WHERE deleted_at IS NULL AND tenant_id = $3::uuid
             AND ($1::uuid IS NULL OR employee_id = $1::uuid)
             AND ($2::text IS NULL OR category = $2)
             AND ($4::bool IS NULL OR enabled = $4::bool)"#
    ))
    .bind(employee_id)
    .bind(category)
    .bind(tenant_id)
    .bind(enabled)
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
    post,
    security(("BearerAuth" = ["finance:expense_approval:create"])),
    path = "/expense-limits",
    tag = "Expense Approval",
    request_body = ExpenseLimitUpsert,
    responses(
        (status = 200, description = "创建费用限额成功", body = ApiResponse<serde_json::Value>),
        (status = 409, description = "同范围限额已存在"),
        (status = 422, description = "参数无效"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn create_expense_limit(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ExpenseLimitUpsert>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let parsed = match parse_payload(&req) {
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
        r#"INSERT INTO finance.expense_limits
               (tenant_id, employee_id, category, period_type, effective_from, effective_to,
                limit_amount, currency, enabled)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
           RETURNING id, employee_id, category, period_type, effective_from, effective_to,
                     limit_amount, currency, enabled, created_at, updated_at"#
    ))
    .bind(tenant_id)
    .bind(parsed.employee_id)
    .bind(&parsed.category)
    .bind(&parsed.period_type)
    .bind(parsed.effective_from)
    .bind(parsed.effective_to)
    .bind(parsed.limit_amount)
    .bind(&parsed.currency)
    .bind(parsed.enabled)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(row) => ApiResponse::success(row_to_json(&row), "创建成功"),
        Err(sqlx::Error::Database(e)) if e.code().as_deref() == Some("23505") => {
            ApiResponse::error(409, "同一员工/类别/周期/生效日已存在限额")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("创建费用限额失败", e)),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:expense_approval:update"])),
    path = "/expense-limits/{id}",
    tag = "Expense Approval",
    params(("id" = String, Path, description = "费用限额 ID")),
    request_body = ExpenseLimitUpsert,
    responses(
        (status = 200, description = "更新费用限额成功", body = ApiResponse<serde_json::Value>),
        (status = 404, description = "限额不存在"),
        (status = 409, description = "同范围限额已存在"),
        (status = 422, description = "参数无效"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn update_expense_limit(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<ExpenseLimitUpsert>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let limit_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("限额 ID 格式无效"),
    };
    let parsed = match parse_payload(&req) {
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
        r#"UPDATE finance.expense_limits
           SET employee_id = $1, category = $2, period_type = $3, effective_from = $4,
               effective_to = $5, limit_amount = $6, currency = $7, enabled = $8,
               updated_at = NOW()
           WHERE id = $9 AND tenant_id = $10 AND deleted_at IS NULL
           RETURNING id, employee_id, category, period_type, effective_from, effective_to,
                     limit_amount, currency, enabled, created_at, updated_at"#
    ))
    .bind(parsed.employee_id)
    .bind(&parsed.category)
    .bind(&parsed.period_type)
    .bind(parsed.effective_from)
    .bind(parsed.effective_to)
    .bind(parsed.limit_amount)
    .bind(&parsed.currency)
    .bind(parsed.enabled)
    .bind(limit_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(row)) => ApiResponse::success(row_to_json(&row), "更新成功"),
        Ok(None) => ApiResponse::error(404, "费用限额不存在或已删除"),
        Err(sqlx::Error::Database(e)) if e.code().as_deref() == Some("23505") => {
            ApiResponse::error(409, "同一员工/类别/周期/生效日已存在限额")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("更新费用限额失败", e)),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["finance:expense_approval:delete"])),
    path = "/expense-limits/{id}",
    tag = "Expense Approval",
    params(("id" = String, Path, description = "费用限额 ID")),
    responses(
        (status = 200, description = "删除费用限额成功", body = ApiResponse<serde_json::Value>),
        (status = 404, description = "限额不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn delete_expense_limit(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id = match tenant_id(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };
    let limit_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("限额 ID 格式无效"),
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
        r#"UPDATE finance.expense_limits
           SET deleted_at = NOW(), updated_at = NOW()
           WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
           RETURNING id"#
    ))
    .bind(limit_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(row)) => {
            let id: Uuid = row.try_get("id").unwrap_or(limit_id);
            ApiResponse::success(serde_json::json!({ "id": id }), "删除成功")
        }
        Ok(None) => ApiResponse::error(404, "费用限额不存在或已删除"),
        Err(e) => ApiResponse::from(TopemsError::internal("删除费用限额失败", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload() -> ExpenseLimitUpsert {
        ExpenseLimitUpsert {
            employee_id: None,
            category: "transport".to_string(),
            period_type: "monthly".to_string(),
            effective_from: "2026-12-01".to_string(),
            effective_to: None,
            limit_amount: 100.0,
            currency: "CNY".to_string(),
            enabled: true,
        }
    }

    #[test]
    fn parses_tenant_fallback_limit() {
        let parsed = parse_payload(&payload()).expect("valid");
        assert!(parsed.employee_id.is_none());
        assert_eq!(parsed.period_type, "monthly");
        assert_eq!(parsed.limit_amount.to_string(), "100");
    }

    #[test]
    fn rejects_unknown_category() {
        let mut req = payload();
        req.category = "taxi".to_string();
        assert_eq!(parse_payload(&req).unwrap_err().0, 422);
    }

    #[test]
    fn rejects_reversed_effective_range() {
        let mut req = payload();
        req.effective_to = Some("2026-11-30".to_string());
        assert_eq!(parse_payload(&req).unwrap_err().0, 422);
    }

    #[test]
    fn rejects_non_monthly_period() {
        let mut req = payload();
        req.period_type = "yearly".to_string();
        assert_eq!(parse_payload(&req).unwrap_err().0, 422);
    }
}
