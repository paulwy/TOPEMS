#![allow(dead_code)]

use axum::{
    extract::{Extension, Json, Path, Query, State},
    response::{IntoResponse, Response},
    Router,
};
use chrono::Utc;
use rust_decimal::{prelude::ToPrimitive, Decimal};
use serde::Deserialize;
use sqlx::Row;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::scope::Db;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::modules::financial_report_status::{can_regenerate, normalize_financial_report};
use crate::modules::report_center::csv_attachment_response;
use crate::services::FinanceService;
use crate::shared::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::get_tenant_id_from_claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::{response::ApiResponse, TopemsError};

/// 期间解析：兼容 `YYYYMM` 与旧格式 `YYYY-MM`
fn parse_period(s: &str) -> Option<(i32, i32)> {
    let bytes = s.as_bytes();
    let (year_part, month_part) = if bytes.len() == 6 {
        (s.get(0..4)?, s.get(4..6)?)
    } else if bytes.len() == 7 && bytes[4] == b'-' {
        (s.get(0..4)?, s.get(5..7)?)
    } else {
        return None;
    };
    if !year_part.bytes().all(|b| b.is_ascii_digit())
        || !month_part.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let y: i32 = year_part.parse().ok()?;
    let m: i32 = month_part.parse().ok()?;
    if y < 1900 || !(1..=12).contains(&m) {
        return None;
    }
    Some((y, m))
}

fn next_period((y, m): (i32, i32)) -> (i32, i32) {
    if m == 12 {
        (y + 1, 1)
    } else {
        (y, m + 1)
    }
}

/// 期间输出统一 `YYYYMM`（与账簿 period 存储一致）
fn period_string((y, m): (i32, i32)) -> String {
    format!("{:04}{:02}", y, m)
}

/// 报表期间入口校验：兼容 `YYYYMM` 与 `YYYY-MM`，内部一律归一为 `YYYYMM`
/// （与 account-balance 口径一致）。无法解析时直接 400，不允许把非法参数
/// 当成“该期间无业务”静默返回 200 空表。
fn normalize_report_period(raw: &str) -> Result<String, ApiResponse<serde_json::Value>> {
    parse_period(raw)
        .map(period_string)
        .ok_or_else(|| ApiResponse::error(400, "period 格式无效，应为 YYYYMM（兼容 YYYY-MM）"))
}

/// 分析报表的期间入参统一入口：未传取当月，传了就必须可解析（400），
/// 输出一律 `YYYYMM`。
///
/// V321 的 10 个分析 handler 此前各写一套缺省逻辑：`get_business_overview`
/// 取当月但只在内存里剥掉横线，`get_financial_overview` 直接用 `%Y-%m`
/// 去匹配 `varchar(6)` 的 `period` 列（不传期间必然 0 行），其余 handler
/// 缺省成空串后靠 `($1 = '' OR period = $1)` 变成全期间扫描或恒空结果。
fn resolve_report_period(raw: Option<&str>) -> Result<String, ApiResponse<serde_json::Value>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(Utc::now().format("%Y%m").to_string()),
        Some(p) => normalize_report_period(p),
    }
}

/// `org_id` 在报表域承接法人主体（`financial_reports.org_id` 列即 company 维度，
/// 见 `upsert_report` 与 P3 迁移 20261109110200）。非法 UUID 直接 400，
/// 不允许“传了当没传”。
fn resolve_report_company(
    raw: Option<&str>,
) -> Result<Option<Uuid>, ApiResponse<serde_json::Value>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(v) => Uuid::parse_str(v)
            .map(Some)
            .map_err(|_| ApiResponse::error(400, "org_id 不是合法 UUID")),
    }
}

/// 报表金额是记账本位币，`currency_code` 无法参与过滤 —— 显式拒收而不是静默忽略
/// （与 `validate_report_filters` 对单份合并报表的处理同一口径）。
fn reject_currency_filter(raw: Option<&str>) -> Result<(), ApiResponse<serde_json::Value>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(()),
        Some(c) => Err(ApiResponse::error(
            400,
            &format!("报表对比不按币种过滤（金额为记账本位币），currency_code={c} 无法生效"),
        )),
    }
}

/// 归一两个期间并校验先后次序（`from <= to`），返回 `(from, to)`（均 `YYYYMM`）。
fn resolve_period_range(
    from: &str,
    to: &str,
) -> Result<(String, String), ApiResponse<serde_json::Value>> {
    let f = parse_period(from)
        .ok_or_else(|| ApiResponse::error(400, "起始期间格式无效，应为 YYYYMM（兼容 YYYY-MM）"))?;
    let t = parse_period(to)
        .ok_or_else(|| ApiResponse::error(400, "结束期间格式无效，应为 YYYYMM（兼容 YYYY-MM）"))?;
    if f > t {
        return Err(ApiResponse::error(
            400,
            &format!(
                "起始期间 {} 晚于结束期间 {}，无法形成区间",
                period_string(f),
                period_string(t)
            ),
        ));
    }
    Ok((period_string(f), period_string(t)))
}

/// `account_codes=1001,1002` → `["1001","1002"]`；空串/未传 → `None`（不过滤）。
fn split_account_codes(raw: Option<&str>) -> Option<Vec<String>> {
    let list: Vec<String> = raw
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if list.is_empty() {
        None
    } else {
        Some(list)
    }
}

/// 归一后的期间是否真的发生过总账业务：用于响应体区分
/// “该期间确实无业务”（200 + has_data=false）与“期间参数无法解析”（400）。
async fn period_has_business(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    tenant_id: Uuid,
    company_id: Uuid,
    period: &str,
) -> Result<bool, sqlx::Error> {
    let mut scope = db.scope_with(txn).await?;
    let count: i64 = sqlx::query_scalar(only_own_schema_query!(
        "finance",
        "SELECT COUNT(*) FROM finance.core_finance_ledger
         WHERE tenant_id = $1 AND company_id = $2 AND period = $3"
    ))
    .bind(tenant_id)
    .bind(company_id)
    .bind(period)
    .fetch_one(&mut scope)
    .await?;
    scope.commit().await?;
    Ok(count > 0)
}

/// 在报表载荷上显式标注期间与数据状态，避免“空表”与“无业务”不可区分。
fn annotate_period_business(
    mut data: serde_json::Value,
    period: &str,
    has_business: bool,
) -> serde_json::Value {
    if let Some(obj) = data.as_object_mut() {
        obj.insert("period".into(), serde_json::json!(period));
        obj.insert("has_data".into(), serde_json::json!(has_business));
        if !has_business {
            obj.insert("data_status".into(), serde_json::json!("no_business"));
        }
    }
    data
}

/// 期间借贷/净额汇总，全程 Decimal（NUMERIC(18,4)），不经 f64，避免尾差。
///
/// 作用域复用请求事务（[`Db::scope_with`]），租户维度由 mid-ware 写入的
/// 请求上下文统一收口；`tenant_id` 仅用于 SQL 租户谓词。
/// 不能再用裸池：裸池无 GUC 在 fail-closed 策略下是静默 0 行。
///
/// 隔离：RLS 只在 `app.tenant_id` 收敛到单租户时兜底，超管通道
/// （`app.rls_system`）会放宽策略 —— 此时若 SQL 不带 `tenant_id` 谓词，
/// 这里会把**全部租户**的账加总。所以 `tenant_id` / `company_id` 必须
/// 落成显式谓词，与同文件 `period_has_business` 的
/// `tenant_id + company_id + period` 口径保持一致。
async fn period_net_total(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    tenant_id: Option<Uuid>,
    company_id: Option<Uuid>,
    account_codes: Option<&Vec<String>>,
    period: &str,
) -> Result<(Decimal, Decimal, Decimal), sqlx::Error> {
    let mut scope = db.scope_with(txn).await?;
    let result: Result<(Option<Decimal>, Option<Decimal>, Option<Decimal>), _> = sqlx::query_as(
        only_own_schema_query!("finance", "SELECT COALESCE(SUM(debit), 0) as td, COALESCE(SUM(credit), 0) as tc, COALESCE(SUM(debit - credit), 0) as net
         FROM finance.core_finance_ledger
         WHERE period = $1
           AND ($2::uuid IS NULL OR tenant_id = $2)
           AND ($3::uuid IS NULL OR company_id = $3)
           AND ($4::text[] IS NULL OR account_code = ANY($4))"),
    )
    .bind(period)
    .bind(tenant_id)
    .bind(company_id)
    .bind(account_codes)
    .fetch_one(&mut scope)
    .await;
    let (td, tc, net) = result?;
    scope.commit().await?;
    Ok((
        td.unwrap_or(Decimal::ZERO),
        tc.unwrap_or(Decimal::ZERO),
        net.unwrap_or(Decimal::ZERO),
    ))
}

/// 同比/环比增长率（%）：金额相减相除在 Decimal 域完成，仅最后一步转 f64 用于展示。
fn decimal_growth_rate(cur: Decimal, prev: Decimal) -> f64 {
    if prev == Decimal::ZERO {
        return 0.0;
    }
    ((cur - prev) / prev.abs() * Decimal::from(100u32))
        .to_f64()
        .unwrap_or(0.0)
}

// ========== Phase 3: 报表项目明细 ==========

#[derive(Debug, Deserialize, IntoParams)]
pub struct ItemDetailsQuery {
    pub report_type: Option<String>,
    pub report_id: Option<String>,
    pub account_code: Option<String>,
    pub period: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/reports/item-details",
    tag = "Report",
    params(ItemDetailsQuery),
    responses(
        (status = 200, description = "获取报表项目明细成功", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数错误"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_report_item_details(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<ItemDetailsQuery>,
) -> ApiResponse<serde_json::Value> {
    let account_code = match params.account_code.as_deref() {
        Some(c) if !c.is_empty() => c,
        _ => return ApiResponse::bad_request("account_code 不能为空"),
    };
    // 账簿 `period` 是 `varchar(6)` 的 `YYYYMM`：`2026-12` 直接比较会恒不命中，
    // 传了就归一，非法就 400（不把非法参数当成“该期间无明细”）。
    let period = match params
        .period
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(raw) => match normalize_report_period(raw) {
            Ok(v) => Some(v),
            Err(resp) => return resp,
        },
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    let rows = sqlx::query(only_own_schema_query!(
        "finance",
        "SELECT account_code, account_name, period, debit, credit, balance
         FROM finance.core_finance_ledger WHERE account_code = $1 AND ($2::text IS NULL OR period = $2)
         ORDER BY voucher_date, id"
    ))
    .bind(account_code)
    .bind(period.as_deref())
    .fetch_all(&mut scope)
    .await;
    if let Err(e) = scope.commit().await {
        tracing::error!("get_report_item_details 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    match rows {
        Ok(rs) => {
            let items: Vec<serde_json::Value> = rs
                .iter()
                .map(|r| {
                    serde_json::json!({
                        "account_code": r.try_get::<String, _>("account_code").ok(),
                        "account_name": r.try_get::<String, _>("account_name").ok(),
                        "period": r.try_get::<String, _>("period").ok(),
                        "debit": r.try_get::<Decimal, _>("debit").ok(),
                        "credit": r.try_get::<Decimal, _>("credit").ok(),
                        "balance": r.try_get::<Decimal, _>("balance").ok(),
                    })
                })
                .collect();
            ApiResponse::success(serde_json::Value::Array(items), "查询成功")
        }
        Err(e) => crate::shared::err_resp(e),
    }
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ItemVouchersQuery {
    pub report_type: Option<String>,
    pub report_id: Option<String>,
    pub account_code: Option<String>,
    pub period: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/reports/item-vouchers",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/reports/item-vouchers"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_report_item_vouchers(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<ItemVouchersQuery>,
) -> ApiResponse<serde_json::Value> {
    let account_code = match params.account_code.as_deref() {
        Some(c) if !c.is_empty() => c,
        _ => return ApiResponse::bad_request("account_code 不能为空"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let period = match params
        .period
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(raw) => match normalize_report_period(raw) {
            Ok(v) => Some(v),
            Err(resp) => return resp,
        },
    };

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };

    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let rows = sqlx::query(only_own_schema_query!(
        "finance",
        "SELECT l.id, l.account_code, l.account_name, l.voucher_id, l.voucher_no, l.voucher_date,
                l.period, l.description, l.debit, l.credit, l.balance
         FROM finance.core_finance_ledger l WHERE l.account_code = $1 AND ($2::text IS NULL OR l.period = $2)
         ORDER BY l.voucher_date DESC, l.id DESC
         LIMIT $3 OFFSET $4"
    ))
    .bind(account_code)
    .bind(period.as_deref())
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    // 分页总数查询失败此前被 `Err(_) => 0` 吞成「共 0 条」，但列表里有数据。
    // 同文件的 `analysis_error_ratchet` 已确立“分析/明细查询不得静默取默认值”的口径。
    let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        "SELECT COUNT(*) FROM finance.core_finance_ledger WHERE account_code = $1 AND ($2::text IS NULL OR period = $2)"
    ))
    .bind(account_code)
    .bind(period.as_deref())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("get_report_item_vouchers 统计总数失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("get_report_item_vouchers 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    match rows {
        Ok(rs) => {
            let items: Vec<serde_json::Value> = rs
                .iter()
                .map(|r| {
                    serde_json::json!({
                        "id": r.try_get::<Uuid, _>("id").ok(),
                        "account_code": r.try_get::<String, _>("account_code").ok(),
                        "account_name": r.try_get::<String, _>("account_name").ok(),
                        "voucher_id": r.try_get::<Uuid, _>("voucher_id").ok(),
                        "voucher_no": r.try_get::<String, _>("voucher_no").ok(),
                        "voucher_date": r.try_get::<chrono::DateTime<Utc>, _>("voucher_date").ok(),
                        "period": r.try_get::<String, _>("period").ok(),
                        "description": r.try_get::<Option<String>, _>("description").ok().flatten(),
                        "debit": r.try_get::<Decimal, _>("debit").ok(),
                        "credit": r.try_get::<Decimal, _>("credit").ok(),
                        "balance": r.try_get::<Decimal, _>("balance").ok(),
                    })
                })
                .collect();
            let total_pages = topems_shared_core::response::total_pages_of(total, page_size);
            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                    "total_pages": total_pages,
                }),
                "查询成功",
            )
        }
        Err(e) => crate::shared::err_resp(e),
    }
}

// ========== Phase 3: 报表对比分析 ==========

#[derive(Debug, Deserialize, IntoParams)]
pub struct ComparisonQuery {
    pub report_type: Option<String>,
    pub org_id: Option<String>,
    pub period_from: Option<String>,
    pub period_to: Option<String>,
    pub currency_code: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/reports/comparison",
    tag = "Report",
    params(ComparisonQuery),
    responses(
        (status = 200, description = "获取报表对比分析成功", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数错误"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_report_comparison(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<ComparisonQuery>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };

    if let Err(resp) = reject_currency_filter(params.currency_code.as_deref()) {
        return resp;
    }
    let company_id = match resolve_report_company(params.org_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let report_type = params.report_type.clone().unwrap_or_default();
    let period_from_raw = match params.period_from.as_deref() {
        Some(p) if !p.is_empty() => p,
        _ => return ApiResponse::bad_request("period_from 不能为空"),
    };
    let period_to_raw = match params.period_to.as_deref() {
        Some(p) if !p.is_empty() => p,
        _ => return ApiResponse::bad_request("period_to 不能为空"),
    };
    // 期间必须归一成 `YYYYMM` 再查：`period` 列是 `varchar(6)`，
    // 传 `2026-12` 直接落进 `WHERE period = $1` 会恒不命中（静默返回 0）。
    let (period_from_owned, period_to_owned) =
        match resolve_period_range(period_from_raw, period_to_raw) {
            Ok(v) => v,
            Err(resp) => return resp,
        };
    let period_from = period_from_owned.as_str();
    let period_to = period_to_owned.as_str();
    let (cur_d, cur_c, cur_net) = match period_net_total(
        &state.db, &mut *txn, tenant_id, company_id, None, period_to,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("报表期间汇总失败（period_to）: {}", e);
            return ApiResponse::server_error("报表期间汇总失败");
        }
    };
    let (prev_d, prev_c, prev_net) = match period_net_total(
        &state.db,
        &mut *txn,
        tenant_id,
        company_id,
        None,
        period_from,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("报表期间汇总失败（period_from）: {}", e);
            return ApiResponse::server_error("报表期间汇总失败");
        }
    };
    let net_change = cur_net - prev_net;
    let growth_rate = decimal_growth_rate(cur_net, prev_net);
    ApiResponse::success(
        serde_json::json!({
            "report_type": report_type,
            "current": {
                "period": period_to,
                "total_debit": cur_d,
                "total_credit": cur_c,
                "net": cur_net,
            },
            "previous": {
                "period": period_from,
                "total_debit": prev_d,
                "total_credit": prev_c,
                "net": prev_net,
            },
            "changes": {
                "net_change": net_change,
                "growth_rate": growth_rate,
            },
        }),
        "查询成功",
    )
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct TrendQuery {
    pub report_type: Option<String>,
    pub org_id: Option<String>,
    pub period_from: Option<String>,
    pub period_to: Option<String>,
    pub account_codes: Option<String>,
    pub currency_code: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/reports/trend",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/reports/trend"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_report_trend(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<TrendQuery>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };

    let start = match params.period_from.as_deref().and_then(parse_period) {
        Some(p) => p,
        None => {
            return ApiResponse::bad_request("period_from 格式无效，应为 YYYYMM（兼容 YYYY-MM）")
        }
    };
    let end = match params.period_to.as_deref().and_then(parse_period) {
        Some(p) => p,
        None => return ApiResponse::bad_request("period_to 格式无效，应为 YYYYMM（兼容 YYYY-MM）"),
    };
    // `start > end` 此前会先 push 一个起始期数据点再 break，返回单点 200；
    // 区间本身就是非法的，必须 400。
    if start > end {
        return ApiResponse::bad_request(&format!(
            "period_from {} 晚于 period_to {}，无法形成趋势区间",
            period_string(start),
            period_string(end)
        ));
    }
    if let Err(resp) = reject_currency_filter(params.currency_code.as_deref()) {
        return resp;
    }
    let company_id = match resolve_report_company(params.org_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let account_codes = split_account_codes(params.account_codes.as_deref());

    let mut points: Vec<serde_json::Value> = Vec::new();
    let mut prev_net: Option<Decimal> = None;
    let mut cur = start;
    loop {
        let p_str = period_string(cur);
        let (_, _, net) = match period_net_total(
            &state.db,
            &mut *txn,
            tenant_id,
            company_id,
            account_codes.as_ref(),
            &p_str,
        )
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("报表趋势期间汇总失败（{}）: {}", p_str, e);
                return ApiResponse::server_error("报表趋势汇总失败");
            }
        };
        let growth_rate = match prev_net {
            Some(pv) => decimal_growth_rate(net, pv),
            None => 0.0,
        };
        points.push(serde_json::json!({
            "period": p_str,
            "value": net,
            "growth_rate": growth_rate,
        }));
        prev_net = Some(net);
        if cur == end {
            break;
        }
        cur = next_period(cur);
        if cur > end {
            break;
        }
    }

    ApiResponse::success(serde_json::Value::Array(points), "查询成功")
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct YearOverYearQuery {
    pub report_type: Option<String>,
    pub org_id: Option<String>,
    pub current_period: Option<String>,
    pub previous_year_period: Option<String>,
    pub currency_code: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/reports/year-over-year",
    tag = "Report",
    params(YearOverYearQuery),
    responses(
        (status = 200, description = "获取同比分析成功", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数错误"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_report_year_over_year(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<YearOverYearQuery>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };

    if let Err(resp) = reject_currency_filter(params.currency_code.as_deref()) {
        return resp;
    }
    let company_id = match resolve_report_company(params.org_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let report_type = params.report_type.clone().unwrap_or_default();
    let current_period_raw = match params.current_period.as_deref() {
        Some(p) if !p.is_empty() => p,
        _ => return ApiResponse::bad_request("current_period 不能为空"),
    };
    let previous_year_period_raw = match params.previous_year_period.as_deref() {
        Some(p) if !p.is_empty() => p,
        _ => return ApiResponse::bad_request("previous_year_period 不能为空"),
    };
    let current_period_owned = match normalize_report_period(current_period_raw) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let previous_year_period_owned = match normalize_report_period(previous_year_period_raw) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let current_period = current_period_owned.as_str();
    let previous_year_period = previous_year_period_owned.as_str();
    let (cur_d, cur_c, cur_net) = match period_net_total(
        &state.db,
        &mut *txn,
        tenant_id,
        company_id,
        None,
        current_period,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("报表期间汇总失败（current_period）: {}", e);
            return ApiResponse::server_error("报表期间汇总失败");
        }
    };
    let (prev_d, prev_c, prev_net) = match period_net_total(
        &state.db,
        &mut *txn,
        tenant_id,
        company_id,
        None,
        previous_year_period,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("报表期间汇总失败（previous_year_period）: {}", e);
            return ApiResponse::server_error("报表期间汇总失败");
        }
    };
    let net_change = cur_net - prev_net;
    let growth_rate = decimal_growth_rate(cur_net, prev_net);
    ApiResponse::success(
        serde_json::json!({
            "report_type": report_type,
            "current": {
                "period": current_period,
                "total_debit": cur_d,
                "total_credit": cur_c,
                "net": cur_net,
            },
            "previous_year": {
                "period": previous_year_period,
                "total_debit": prev_d,
                "total_credit": prev_c,
                "net": prev_net,
            },
            "changes": {
                "net_change": net_change,
                "growth_rate": growth_rate,
            },
        }),
        "查询成功",
    )
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct PeriodOverPeriodQuery {
    pub report_type: Option<String>,
    pub org_id: Option<String>,
    pub current_period: Option<String>,
    pub previous_period: Option<String>,
    pub currency_code: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/reports/period-over-period",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/reports/period-over-period"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_report_period_over_period(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<PeriodOverPeriodQuery>,
) -> ApiResponse<serde_json::Value> {
    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };

    if let Err(resp) = reject_currency_filter(params.currency_code.as_deref()) {
        return resp;
    }
    let company_id = match resolve_report_company(params.org_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let report_type = params.report_type.clone().unwrap_or_default();
    let current_period_raw = match params.current_period.as_deref() {
        Some(p) if !p.is_empty() => p,
        _ => return ApiResponse::bad_request("current_period 不能为空"),
    };
    let previous_period_raw = match params.previous_period.as_deref() {
        Some(p) if !p.is_empty() => p,
        _ => return ApiResponse::bad_request("previous_period 不能为空"),
    };
    let current_period_owned = match normalize_report_period(current_period_raw) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let previous_period_owned = match normalize_report_period(previous_period_raw) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let current_period = current_period_owned.as_str();
    let previous_period = previous_period_owned.as_str();
    let (cur_d, cur_c, cur_net) = match period_net_total(
        &state.db,
        &mut *txn,
        tenant_id,
        company_id,
        None,
        current_period,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("报表期间汇总失败（current_period）: {}", e);
            return ApiResponse::server_error("报表期间汇总失败");
        }
    };
    let (prev_d, prev_c, prev_net) = match period_net_total(
        &state.db,
        &mut *txn,
        tenant_id,
        company_id,
        None,
        previous_period,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("报表期间汇总失败（previous_period）: {}", e);
            return ApiResponse::server_error("报表期间汇总失败");
        }
    };
    let net_change = cur_net - prev_net;
    let growth_rate = decimal_growth_rate(cur_net, prev_net);
    ApiResponse::success(
        serde_json::json!({
            "report_type": report_type,
            "current": {
                "period": current_period,
                "total_debit": cur_d,
                "total_credit": cur_c,
                "net": cur_net,
            },
            "previous": {
                "period": previous_period,
                "total_debit": prev_d,
                "total_credit": prev_c,
                "net": prev_net,
            },
            "changes": {
                "net_change": net_change,
                "growth_rate": growth_rate,
            },
        }),
        "查询成功",
    )
}

// ========== Phase 4: 多公司合并 ==========

// admin-only: gate 显式标注（Perm-Gate R3）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/consolidated/generate",
    tag = "Report",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "生成合并报表成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
        (status = 501, description = "尚未实现：合并报表生成归属 ERP 合并模块"),
    ),
)]
pub async fn generate_consolidated_report(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let consolidation_id = req
        .get("consolidation_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    // 合并计算（取数 → 抵消 → 汇总）已由 ERP 合并模块真实实现：
    // POST /api/erp/consolidation/reports/generate（含 scope 校验、抵消规则执行、
    // 报表行落 erp.consolidation_reports / consolidation_report_lines）。
    // finance 侧不重复实现一份算法，也不返回虚构金额；调用方应转到 ERP 端点，
    // 生成后用 GET /api/finance/reports/consolidated/{report_id} 读取真数据。
    ApiResponse::not_implemented(&format!(
        "合并报表生成归属 ERP 合并模块，请调用 POST /api/erp/consolidation/reports/generate（scope_id={}）；生成后可用本服务 GET /api/finance/reports/consolidated/{{report_id}} 读取",
        consolidation_id
    ))
}

/// 按 report_id 读取单份合并报表时，查询参数只做一致性校验：
/// 传了 `report_type` / `period` 就必须与报表实际属性一致；`currency_code` 无法校验
/// （表头不存币种，金额为记账本位币）故显式拒收，避免「传了没生效」的静默忽略。
fn validate_report_filters(
    queried_type: Option<&str>,
    queried_period: Option<&str>,
    queried_currency: Option<&str>,
    actual_type: Option<&str>,
    actual_period: Option<&str>,
) -> Result<(), String> {
    fn clean(v: Option<&str>) -> Option<&str> {
        v.map(str::trim).filter(|s| !s.is_empty())
    }
    if let Some(want) = clean(queried_type) {
        if actual_type != Some(want) {
            return Err(format!(
                "report_type={want} 与该报表实际类型 {} 不一致",
                actual_type.unwrap_or("(空)")
            ));
        }
    }
    if let Some(want) = clean(queried_period) {
        if actual_period != Some(want) {
            return Err(format!(
                "period={want} 与该报表实际期间 {} 不一致",
                actual_period.unwrap_or("(空)")
            ));
        }
    }
    if clean(queried_currency).is_some() {
        return Err("单份合并报表不按币种过滤：报表金额为记账本位币，currency_code 仅适用于需要换算的列表/汇总场景".to_string());
    }
    Ok(())
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ConsolidatedReportQuery {
    pub report_type: Option<String>,
    pub period: Option<String>,
    pub currency_code: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/reports/consolidated/{consolidation_id}",
    tag = "Auto-Backfill",
    params(
        ("consolidation_id" = String, Path, description = "consolidation_id"),
    ),
    responses((status = 200, description = "get /api/finance/reports/consolidated/{consolidation_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_consolidated_report(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Path(consolidation_id): Path<String>,
    Query(params): Query<ConsolidatedReportQuery>,
) -> ApiResponse<serde_json::Value> {
    // 真读 erp.consolidation_reports / consolidation_report_lines（只读跨 schema，
    // 行级可见性由 ERP 侧 RLS 策略按 app.tenant_id + 公司读权限裁剪，超管走 rls_system）。
    let Ok(report_id) = Uuid::parse_str(&consolidation_id) else {
        return ApiResponse::bad_request("report_id 不是合法 UUID");
    };
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let header = sqlx::query(only_own_schema_query!(
        "finance",
        "SELECT id, report_no, report_type, scope_id, scope_name, period, year, month, quarter,
                period_version, status, approval_status, total_assets, total_liabilities,
                total_equity, total_revenue, total_profit, net_profit, parent_net_profit,
                minority_interest, company_count, eliminated_company_count,
                generated_at, approved_at, published_at, created_at, updated_at
         FROM erp.consolidation_reports
         WHERE id = $1 AND deleted_at IS NULL",
        "erp"
    ))
    .bind(report_id)
    .fetch_optional(&mut scope)
    .await;

    let header = match header {
        Ok(Some(r)) => r,
        Ok(None) => {
            if let Err(e) = scope.commit().await {
                tracing::error!(error = %e, "读合并报表头为空时提交事务失败");
                return crate::shared::err_resp(e);
            }
            return ApiResponse::not_found("合并报表不存在");
        }
        Err(e) => {
            tracing::error!("读合并报表头失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };

    // 查询参数在「按 report_id 读取单份报表」语义下不是过滤条件，而是**一致性校验**：
    // 传了就必须和报表实际属性一致，否则报 400 —— 避免调用方以为拿到的是另一类报表。
    // currency_code 无法校验（表头不存币种，金额为记账本位币），显式拒收而不是静默忽略。
    let header_report_type = header
        .try_get::<Option<String>, _>("report_type")
        .ok()
        .flatten();
    let header_period = header.try_get::<Option<String>, _>("period").ok().flatten();
    let header_scope_id = header.try_get::<Option<Uuid>, _>("scope_id").ok().flatten();
    if let Err(msg) = validate_report_filters(
        params.report_type.as_deref(),
        params.period.as_deref(),
        params.currency_code.as_deref(),
        header_report_type.as_deref(),
        header_period.as_deref(),
    ) {
        if let Err(e) = scope.commit().await {
            tracing::error!(error = %e, "查询参数一致性校验失败后提交事务失败");
            return crate::shared::err_resp(e);
        }
        return ApiResponse::bad_request(&msg);
    }

    // 合并范围内公司（真实数据，按报表的 scope_id 取），此前硬编码返回空数组。
    let entities = match header_scope_id {
        Some(scope_id) => {
            let rows = sqlx::query(only_own_schema_query!(
                "finance",
                "SELECT id, company_id, company_code, company_name, ownership_percentage,
                        consolidation_percentage, control_type, is_parent, minority_interest
                 FROM erp.consolidation_scope_companies
                 WHERE scope_id = $1 AND deleted_at IS NULL
                 ORDER BY is_parent DESC, company_code NULLS LAST, created_at",
                "erp"
            ))
            .bind(scope_id)
            .fetch_all(&mut scope)
            .await;
            match rows {
                Ok(rs) => rs
                    .iter()
                    .map(|r| {
                        serde_json::json!({
                            "id": r.try_get::<Uuid, _>("id").ok(),
                            "company_id": r.try_get::<Option<Uuid>, _>("company_id").ok().flatten(),
                            "code": r.try_get::<Option<String>, _>("company_code").ok().flatten(),
                            "name": r.try_get::<Option<String>, _>("company_name").ok().flatten(),
                            "ownership_percentage": r.try_get::<Option<Decimal>, _>("ownership_percentage").ok().flatten(),
                            "consolidation_percentage": r.try_get::<Option<Decimal>, _>("consolidation_percentage").ok().flatten(),
                            "control_type": r.try_get::<Option<String>, _>("control_type").ok().flatten(),
                            "is_parent": r.try_get::<Option<bool>, _>("is_parent").ok().flatten(),
                            "minority_interest": r.try_get::<Option<Decimal>, _>("minority_interest").ok().flatten(),
                        })
                    })
                    .collect::<Vec<serde_json::Value>>(),
                Err(e) => {
                    tracing::error!("读合并范围内公司失败: {}", e);
                    return crate::shared::err_resp(e);
                }
            }
        }
        None => Vec::new(),
    };

    let lines = sqlx::query(only_own_schema_query!(
        "finance",
        "SELECT id, line_no, item_code, item_name, item_level, current_period, prior_period,
                company_breakdown, elimination_breakdown, formula, notes
         FROM erp.consolidation_report_lines
         WHERE report_id = $1 AND deleted_at IS NULL
         ORDER BY line_no",
        "erp"
    ))
    .bind(report_id)
    .fetch_all(&mut scope)
    .await;
    if let Err(e) = scope.commit().await {
        // 只读事务：数据已在手，提交失败仅显形记录，不改变本次读取结果
        tracing::error!(error = %e, "读合并报表明细后提交只读事务失败");
    }

    let lines = match lines {
        Ok(rs) => rs,
        Err(e) => {
            tracing::error!("读合并报表明细失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };

    let line_json: Vec<serde_json::Value> = lines
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.try_get::<Uuid, _>("id").ok(),
                "line_no": r.try_get::<Option<i32>, _>("line_no").ok().flatten(),
                "item_code": r.try_get::<Option<String>, _>("item_code").ok().flatten(),
                "item_name": r.try_get::<Option<String>, _>("item_name").ok().flatten(),
                "item_level": r.try_get::<Option<i32>, _>("item_level").ok().flatten(),
                "current_period": r.try_get::<Option<Decimal>, _>("current_period").ok().flatten(),
                "prior_period": r.try_get::<Option<Decimal>, _>("prior_period").ok().flatten(),
                "company_breakdown": r.try_get::<Option<serde_json::Value>, _>("company_breakdown").ok().flatten(),
                "elimination_breakdown": r.try_get::<Option<serde_json::Value>, _>("elimination_breakdown").ok().flatten(),
                "formula": r.try_get::<Option<String>, _>("formula").ok().flatten(),
                "notes": r.try_get::<Option<String>, _>("notes").ok().flatten(),
            })
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "consolidation_id": consolidation_id,
            "report": {
                "id": header.try_get::<Uuid, _>("id").ok(),
                "report_no": header.try_get::<Option<String>, _>("report_no").ok().flatten(),
                "report_type": header.try_get::<Option<String>, _>("report_type").ok().flatten(),
                "scope_id": header.try_get::<Option<Uuid>, _>("scope_id").ok().flatten(),
                "scope_name": header.try_get::<Option<String>, _>("scope_name").ok().flatten(),
                "period": header.try_get::<Option<String>, _>("period").ok().flatten(),
                "year": header.try_get::<Option<i32>, _>("year").ok().flatten(),
                "month": header.try_get::<Option<i32>, _>("month").ok().flatten(),
                "quarter": header.try_get::<Option<i32>, _>("quarter").ok().flatten(),
                "period_version": header.try_get::<Option<i32>, _>("period_version").ok().flatten(),
                "status": header.try_get::<Option<String>, _>("status").ok().flatten(),
                "approval_status": header.try_get::<Option<String>, _>("approval_status").ok().flatten(),
                "total_assets": header.try_get::<Option<Decimal>, _>("total_assets").ok().flatten(),
                "total_liabilities": header.try_get::<Option<Decimal>, _>("total_liabilities").ok().flatten(),
                "total_equity": header.try_get::<Option<Decimal>, _>("total_equity").ok().flatten(),
                "total_revenue": header.try_get::<Option<Decimal>, _>("total_revenue").ok().flatten(),
                "total_profit": header.try_get::<Option<Decimal>, _>("total_profit").ok().flatten(),
                "net_profit": header.try_get::<Option<Decimal>, _>("net_profit").ok().flatten(),
                "parent_net_profit": header.try_get::<Option<Decimal>, _>("parent_net_profit").ok().flatten(),
                "minority_interest": header.try_get::<Option<Decimal>, _>("minority_interest").ok().flatten(),
                "company_count": header.try_get::<Option<i32>, _>("company_count").ok().flatten(),
                "eliminated_company_count": header.try_get::<Option<i32>, _>("eliminated_company_count").ok().flatten(),
                "generated_at": header.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("generated_at").ok().flatten(),
                "approved_at": header.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("approved_at").ok().flatten(),
                "published_at": header.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("published_at").ok().flatten(),
                "created_at": header.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at").ok().flatten(),
                "updated_at": header.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("updated_at").ok().flatten(),
            },
            "entities": entities,
            // 抵消明细目前没有独立表（抵消金额以各行的 elimination_breakdown 承载），
            // 因此这里保持空数组而不是拼造条目。
            "eliminations": [],
            "lines": line_json,
        }),
        "查询成功",
    )
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct EntityListQuery {
    pub parent_id: Option<String>,
    pub include_disabled: Option<bool>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/reports/consolidated/entities",
    tag = "Report",
    params(EntityListQuery),
    responses(
        (status = 200, description = "获取合并实体列表成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_consolidation_entities(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<EntityListQuery>,
) -> ApiResponse<serde_json::Value> {
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    // parent_id 语义：合并范围内公司挂在 scope 下，按传入值过滤 scope_id；
    // include_disabled=false（默认）只看未软删的公司。
    let scope_filter = params
        .parent_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| Uuid::parse_str(s).map_err(|_| ()))
        .transpose();
    let scope_filter = match scope_filter {
        Ok(v) => v,
        Err(()) => return ApiResponse::bad_request("parent_id 不是合法 UUID"),
    };
    let include_disabled = params.include_disabled.unwrap_or(false);

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let total_row = sqlx::query(only_own_schema_query!(
        "finance",
        "SELECT COUNT(*) AS total FROM erp.consolidation_scope_companies
         WHERE ($1::uuid IS NULL OR scope_id = $1) AND ($2::boolean OR deleted_at IS NULL)",
        "erp"
    ))
    .bind(scope_filter)
    .bind(include_disabled)
    .fetch_one(&mut scope)
    .await;
    let total: i64 = match total_row {
        Ok(r) => r.try_get::<i64, _>("total").unwrap_or(0),
        Err(e) => {
            tracing::error!("统计合并实体失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };

    let rows = sqlx::query(only_own_schema_query!(
        "finance",
        "SELECT id, scope_id, company_id, company_code, company_name,
                ownership_percentage, consolidation_percentage, control_type, is_parent,
                effective_date, expiry_date, minority_interest, deleted_at, created_at
         FROM erp.consolidation_scope_companies
         WHERE ($1::uuid IS NULL OR scope_id = $1) AND ($2::boolean OR deleted_at IS NULL)
         ORDER BY is_parent DESC, company_code NULLS LAST, created_at
         LIMIT $3 OFFSET $4",
        "erp"
    ))
    .bind(scope_filter)
    .bind(include_disabled)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;
    if let Err(e) = scope.commit().await {
        // 只读事务：数据已在手，提交失败仅显形记录，不改变本次读取结果
        tracing::error!(error = %e, "读合并范围公司后提交只读事务失败");
    }

    match rows {
        Ok(rs) => {
            let items: Vec<serde_json::Value> = rs
                .iter()
                .map(|r| {
                    serde_json::json!({
                        "id": r.try_get::<Uuid, _>("id").ok(),
                        "scope_id": r.try_get::<Option<Uuid>, _>("scope_id").ok().flatten(),
                        "company_id": r.try_get::<Option<Uuid>, _>("company_id").ok().flatten(),
                        "code": r.try_get::<Option<String>, _>("company_code").ok().flatten(),
                        "name": r.try_get::<Option<String>, _>("company_name").ok().flatten(),
                        "ownership_percentage": r.try_get::<Option<Decimal>, _>("ownership_percentage").ok().flatten(),
                        "consolidation_percentage": r.try_get::<Option<Decimal>, _>("consolidation_percentage").ok().flatten(),
                        "control_type": r.try_get::<Option<String>, _>("control_type").ok().flatten(),
                        "is_parent": r.try_get::<Option<bool>, _>("is_parent").ok().flatten(),
                        "effective_date": r.try_get::<Option<chrono::NaiveDate>, _>("effective_date").ok().flatten(),
                        "expiry_date": r.try_get::<Option<chrono::NaiveDate>, _>("expiry_date").ok().flatten(),
                        "minority_interest": r.try_get::<Option<Decimal>, _>("minority_interest").ok().flatten(),
                        "enabled": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("deleted_at").ok().flatten().is_none(),
                        "created_at": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at").ok().flatten(),
                    })
                })
                .collect();
            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                    "total_pages": topems_shared_core::response::total_pages_of(total, page_size),
                }),
                "查询成功",
            )
        }
        Err(e) => crate::shared::err_resp(e),
    }
}

// admin-only: gate 显式标注（Perm-Gate R3）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/consolidated/entities",
    tag = "Report",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "创建合并实体成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
        (status = 501, description = "尚未实现：合并实体维护归属 ERP 合并模块"),
    ),
)]
pub async fn create_consolidation_entity(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Json(_req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    // 合并范围的增删改由 ERP 合并模块实现并落 erp.consolidation_scope_companies，
    // finance 视图只读；写入口统一指路，不再回显入参冒充成功。
    ApiResponse::not_implemented(
        "合并实体维护归属 ERP 合并模块：请调用 POST /api/erp/consolidation/scopes/{scope_id}/companies",
    )
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:report:update"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/api/finance/reports/consolidated/entities/{entity_id}",
    tag = "Auto-Backfill",
    params(
        ("entity_id" = String, Path, description = "entity_id"),
    ),
    responses((status = 200, description = "put /api/finance/reports/consolidated/entities/{entity_id}"), (status = 500, description = "服务内部错误"), (status = 501, description = "尚未实现：合并实体维护归属 ERP 合并模块")),
)]
pub async fn update_consolidation_entity(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(entity_id): Path<String>,
    Json(_req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(&format!(
        "合并实体维护归属 ERP 合并模块：请调用 PUT /api/erp/consolidation/scopes/companies/{entity_id}"
    ))
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["finance:report:delete"])),
    path = "/api/finance/reports/consolidated/entities/{entity_id}",
    tag = "Auto-Backfill",
    params(
        ("entity_id" = String, Path, description = "entity_id"),
    ),
    responses((status = 200, description = "delete /api/finance/reports/consolidated/entities/{entity_id}"), (status = 500, description = "服务内部错误"), (status = 501, description = "尚未实现：合并实体维护归属 ERP 合并模块")),
)]
pub async fn delete_consolidation_entity(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(entity_id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(&format!(
        "合并实体维护归属 ERP 合并模块：请调用 DELETE /api/erp/consolidation/scopes/companies/{entity_id}"
    ))
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ElimListQuery {
    pub consolidation_id: Option<String>,
    pub period: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/reports/consolidated/elims",
    tag = "Report",
    params(ElimListQuery),
    responses(
        (status = 200, description = "获取内部交易抵消分录列表成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_intercompany_elims(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<ElimListQuery>,
) -> ApiResponse<serde_json::Value> {
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    // consolidation_id 对应抵消规则所属合并范围 scope_id
    let scope_filter = params
        .consolidation_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| Uuid::parse_str(s).map_err(|_| ()))
        .transpose();
    let scope_filter = match scope_filter {
        Ok(v) => v,
        Err(()) => return ApiResponse::bad_request("consolidation_id 不是合法 UUID"),
    };
    // 抵消规则（erp.elimination_rules）是跨期间生效的配置，本身没有期间列。
    // 此前 period 参数不参与任何过滤，却在每条 item 上原样回显，
    // 调用方会以为已按期间裁剪 —— 显式拒收，不静默忽略。
    if let Some(p) = params
        .period
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return ApiResponse::bad_request(&format!(
            "抵消规则是跨期间生效的配置，不按期间过滤；period={p} 无法生效"
        ));
    }

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let total_row = sqlx::query(only_own_schema_query!(
        "finance",
        "SELECT COUNT(*) AS total FROM erp.elimination_rules
         WHERE ($1::uuid IS NULL OR scope_id = $1) AND deleted_at IS NULL",
        "erp"
    ))
    .bind(scope_filter)
    .fetch_one(&mut scope)
    .await;
    let total: i64 = match total_row {
        Ok(r) => r.try_get::<i64, _>("total").unwrap_or(0),
        Err(e) => {
            tracing::error!("统计抵消规则失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };

    let rows = sqlx::query(only_own_schema_query!(
        "finance",
        "SELECT id, code, name, type, direction, priority, status, scope_id,
                company_pairs, debit_account_codes, credit_account_codes,
                auto_elimination, description, created_at, updated_at
         FROM erp.elimination_rules
         WHERE ($1::uuid IS NULL OR scope_id = $1) AND deleted_at IS NULL
         ORDER BY priority NULLS LAST, created_at
         LIMIT $2 OFFSET $3",
        "erp"
    ))
    .bind(scope_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;
    if let Err(e) = scope.commit().await {
        // 只读事务：数据已在手，提交失败仅显形记录，不改变本次读取结果
        tracing::error!(error = %e, "读抵销规则后提交只读事务失败");
    }

    match rows {
        Ok(rs) => {
            let items: Vec<serde_json::Value> = rs
                .iter()
                .map(|r| {
                    serde_json::json!({
                        "id": r.try_get::<Uuid, _>("id").ok(),
                        "code": r.try_get::<Option<String>, _>("code").ok().flatten(),
                        "name": r.try_get::<Option<String>, _>("name").ok().flatten(),
                        "type": r.try_get::<Option<String>, _>("type").ok().flatten(),
                        "direction": r.try_get::<Option<String>, _>("direction").ok().flatten(),
                        "priority": r.try_get::<Option<i32>, _>("priority").ok().flatten(),
                        "status": r.try_get::<Option<String>, _>("status").ok().flatten(),
                        "scope_id": r.try_get::<Option<Uuid>, _>("scope_id").ok().flatten(),
                        "company_pairs": r.try_get::<Option<serde_json::Value>, _>("company_pairs").ok().flatten(),
                        "debit_account_codes": r.try_get::<Option<serde_json::Value>, _>("debit_account_codes").ok().flatten(),
                        "credit_account_codes": r.try_get::<Option<serde_json::Value>, _>("credit_account_codes").ok().flatten(),
                        "auto_elimination": r.try_get::<Option<bool>, _>("auto_elimination").ok().flatten(),
                        "description": r.try_get::<Option<String>, _>("description").ok().flatten(),
                        "created_at": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at").ok().flatten(),
                        "updated_at": r.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("updated_at").ok().flatten(),
                    })
                })
                .collect();
            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                    "total_pages": topems_shared_core::response::total_pages_of(total, page_size),
                }),
                "查询成功",
            )
        }
        Err(e) => crate::shared::err_resp(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/api/finance/reports/consolidated/elims",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/reports/consolidated/elims"), (status = 500, description = "服务内部错误"), (status = 501, description = "尚未实现：抵消规则维护归属 ERP 合并模块")),
)]
pub async fn add_intercompany_elimination(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Json(_req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    ApiResponse::not_implemented(
        "抵消规则维护归属 ERP 合并模块：请调用 POST /api/erp/consolidation/elimination-rules",
    )
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct ConsolidatedExportQuery {
    pub report_type: Option<String>,
    pub period: Option<String>,
    pub currency_code: Option<String>,
    pub format: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/reports/consolidated/{consolidation_id}/export",
    tag = "Financial-Reports",
    operation_id = "export_consolidated_report",
    responses((status = 200, description = "OK"), (status = 501, description = "尚未实现：合并报表导出无真实文件生成与存储")),
)]
pub async fn export_consolidated_report(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Path(consolidation_id): Path<String>,
    Query(_params): Query<ConsolidatedExportQuery>,
) -> ApiResponse<serde_json::Value> {
    // 无真实文件生成与存储，不再拼假下载地址；数据可经 GET /api/finance/reports/consolidated/{id} 取全量后由调用方导出
    ApiResponse::not_implemented(&format!(
        "合并报表导出尚未实现文件生成与存储：请先 GET /api/finance/reports/consolidated/{} 获取全量数据后自行导出",
        consolidation_id
    ))
}

// ========== Phase 4: 批量导出 ==========

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:report:create"])),
    request_body(content = Object, description = "任意 JSON 请求体"),
    path = "/api/finance/reports/export/batch",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/finance/reports/export/batch"), (status = 500, description = "服务内部错误"), (status = 501, description = "尚未实现：批量导出无真实文件生成与存储")),
)]
pub async fn batch_export_reports(
    State(_state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Json(_req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    // 原实现按 org × period 生成一批 status="completed" 的任务和 /exports/... 假地址，
    // 既没有文件也没有存储。与 report_center::export_report_handler 同口径下线。
    ApiResponse::not_implemented(
        "批量导出尚未实现真实文件生成与存储，已下线伪造任务列表（不再返回不存在的导出地址与 completed 状态）。",
    )
}

// ========== Phase 4: 报表订阅 ==========

/// 订阅报表类型白名单（服务侧校验，不落 CHECK 约束以免状态基准漂移）
const SUBSCRIPTION_REPORT_TYPES: [&str; 3] = ["balance_sheet", "income_statement", "cash_flow"];
/// 订阅频率白名单
const SUBSCRIPTION_FREQUENCIES: [&str; 5] = ["daily", "weekly", "monthly", "quarterly", "yearly"];
/// 订阅导出格式白名单
const SUBSCRIPTION_FORMATS: [&str; 3] = ["pdf", "xlsx", "csv"];

fn subscription_column_json(row: &sqlx::postgres::PgRow) -> Result<serde_json::Value, sqlx::Error> {
    Ok(serde_json::json!({
        "id": row.try_get::<Uuid, _>("id")?,
        "name": row.try_get::<String, _>("name")?,
        "report_type": row.try_get::<String, _>("report_type")?,
        "org_ids": row.try_get::<serde_json::Value, _>("org_ids")?,
        "periods": row.try_get::<serde_json::Value, _>("periods")?,
        "frequency": row.try_get::<String, _>("frequency")?,
        "format": row.try_get::<String, _>("format")?,
        "recipients": row.try_get::<serde_json::Value, _>("recipients")?,
        "isactive": row.try_get::<bool, _>("enabled")?,
        "last_run_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("last_run_at")?,
        "next_run_at": row.try_get::<Option<chrono::DateTime<Utc>>, _>("next_run_at")?,
        "created_at": row.try_get::<chrono::DateTime<Utc>, _>("created_at")?,
        "updated_at": row.try_get::<chrono::DateTime<Utc>, _>("updated_at")?,
    }))
}

/// 数组字段：缺省/显式 null 视为空数组，其它类型一律报错（不再静默洗成空）。
fn subscription_array_field(
    req: &serde_json::Value,
    key: &str,
) -> Result<serde_json::Value, String> {
    match req.get(key) {
        None | Some(serde_json::Value::Null) => Ok(serde_json::json!([])),
        Some(serde_json::Value::Array(items)) => Ok(serde_json::Value::Array(items.clone())),
        Some(_) => Err(format!("{key} 必须是 JSON 数组")),
    }
}

fn validate_subscription_fields(
    report_type: &str,
    frequency: &str,
    format: &str,
) -> Result<(), String> {
    if !SUBSCRIPTION_REPORT_TYPES.contains(&report_type) {
        return Err(format!(
            "不支持的 report_type: {report_type}（仅支持 {}）",
            SUBSCRIPTION_REPORT_TYPES.join("/")
        ));
    }
    if !SUBSCRIPTION_FREQUENCIES.contains(&frequency) {
        return Err(format!(
            "不支持的 frequency: {frequency}（仅支持 {}）",
            SUBSCRIPTION_FREQUENCIES.join("/")
        ));
    }
    if !SUBSCRIPTION_FORMATS.contains(&format) {
        return Err(format!(
            "不支持的 format: {format}（仅支持 {}）",
            SUBSCRIPTION_FORMATS.join("/")
        ));
    }
    Ok(())
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct SubscriptionListQuery {
    pub report_type: Option<String>,
    pub isactive: Option<bool>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/reports/subscriptions",
    tag = "Report",
    params(SubscriptionListQuery),
    responses(
        (status = 200, description = "获取报表订阅列表成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_report_subscriptions(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<SubscriptionListQuery>,
) -> ApiResponse<serde_json::Value> {
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1).saturating_mul(page_size);

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let total: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        "SELECT COUNT(*) FROM finance.finance_report_subscriptions
          WHERE deleted_at IS NULL
            AND ($1::text IS NULL OR report_type = $1)
            AND ($2::bool IS NULL OR enabled = $2)"
    ))
    .bind(params.report_type.as_deref())
    .bind(params.isactive)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "报表订阅总数查询失败");
            return crate::shared::err_resp(e);
        }
    };

    let rows = match sqlx::query(only_own_schema_query!(
        "finance",
        "SELECT id, name, report_type, org_ids, periods, frequency, format, recipients,
                enabled, last_run_at, next_run_at, created_at, updated_at
           FROM finance.finance_report_subscriptions
          WHERE deleted_at IS NULL
            AND ($1::text IS NULL OR report_type = $1)
            AND ($2::bool IS NULL OR enabled = $2)
          ORDER BY created_at DESC, id
          LIMIT $3 OFFSET $4"
    ))
    .bind(params.report_type.as_deref())
    .bind(params.isactive)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!(error = %e, "报表订阅列表查询失败");
            return crate::shared::err_resp(e);
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "报表订阅列表读作用域提交失败");
        return ApiResponse::server_error(&format!("报表订阅列表读作用域提交失败: {e}"));
    }

    let mut items: Vec<serde_json::Value> = Vec::with_capacity(rows.len());
    for row in &rows {
        match subscription_column_json(row) {
            Ok(v) => items.push(v),
            Err(e) => {
                tracing::error!(error = %e, "报表订阅行解码失败");
                return ApiResponse::server_error(&format!("报表订阅行解码失败: {e}"));
            }
        }
    }

    ApiResponse::success(
        serde_json::json!({
            "items": items,
            "total": total,
            "page": page,
            "page_size": page_size,
            "total_pages": topems_shared_core::response::total_pages_of(total, page_size),
        }),
        "查询成功",
    )
}

// admin-only: gate 显式标注（Perm-Gate R3）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/subscriptions",
    tag = "Report",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "创建报表订阅成功", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn create_report_subscription(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let name = req
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        return ApiResponse::bad_request("name 不能为空");
    }
    let report_type = req
        .get("report_type")
        .and_then(|v| v.as_str())
        .unwrap_or("balance_sheet")
        .to_string();
    let frequency = req
        .get("frequency")
        .and_then(|v| v.as_str())
        .unwrap_or("monthly")
        .to_string();
    let format = req
        .get("format")
        .and_then(|v| v.as_str())
        .unwrap_or("pdf")
        .to_string();
    if let Err(msg) = validate_subscription_fields(&report_type, &frequency, &format) {
        return ApiResponse::bad_request(&msg);
    }
    let org_ids = match subscription_array_field(&req, "org_ids") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let periods = match subscription_array_field(&req, "periods") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let recipients = match subscription_array_field(&req, "recipients") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let enabled = req
        .get("isactive")
        .or_else(|| req.get("enabled"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let tenant_id = match topems_shared_auth::middleware::tenant::try_tenant_id_from_claims(&claims)
    {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let inserted = match sqlx::query(only_own_schema_query!(
        "finance",
        "INSERT INTO finance.finance_report_subscriptions
             (tenant_id, name, report_type, org_ids, periods, frequency, format, recipients, enabled)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         RETURNING id, name, report_type, org_ids, periods, frequency, format, recipients,
                   enabled, last_run_at, next_run_at, created_at, updated_at"
    ))
    .bind(tenant_id)
    .bind(&name)
    .bind(&report_type)
    .bind(&org_ids)
    .bind(&periods)
    .bind(&frequency)
    .bind(&format)
    .bind(&recipients)
    .bind(enabled)
    .fetch_one(&mut scope)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!(error = %e, "报表订阅写入失败");
            return crate::shared::err_resp(e);
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "报表订阅写入事务提交失败");
        return ApiResponse::server_error(&format!("报表订阅写入事务提交失败: {e}"));
    }

    match subscription_column_json(&inserted) {
        Ok(v) => ApiResponse::success(v, "创建成功"),
        Err(e) => ApiResponse::server_error(&format!("报表订阅回读解码失败: {e}")),
    }
}

// admin-only: gate 显式标注（Perm-Gate R3）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/subscriptions/{subscription_id}",
    tag = "Report",
    params(
        ("subscription_id" = String, Path, description = "subscription_id"),
    ),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "更新报表订阅成功", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数不合法"),
        (status = 404, description = "订阅不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn update_report_subscription(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(subscription_id): Path<String>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    let subscription_id = match Uuid::parse_str(&subscription_id) {
        Ok(id) => id,
        Err(_) => return ApiResponse::bad_request("subscription_id 必须是 UUID"),
    };
    let report_type = req.get("report_type").and_then(|v| v.as_str());
    let frequency = req.get("frequency").and_then(|v| v.as_str());
    let format = req.get("format").and_then(|v| v.as_str());
    // 只校验真正传了的字段：未传即不更新（COALESCE 保留原值）
    if let Some(rt) = report_type {
        if !SUBSCRIPTION_REPORT_TYPES.contains(&rt) {
            return ApiResponse::bad_request(&format!(
                "不支持的 report_type: {rt}（仅支持 {}）",
                SUBSCRIPTION_REPORT_TYPES.join("/")
            ));
        }
    }
    if let Some(freq) = frequency {
        if !SUBSCRIPTION_FREQUENCIES.contains(&freq) {
            return ApiResponse::bad_request(&format!(
                "不支持的 frequency: {freq}（仅支持 {}）",
                SUBSCRIPTION_FREQUENCIES.join("/")
            ));
        }
    }
    if let Some(fmt) = format {
        if !SUBSCRIPTION_FORMATS.contains(&fmt) {
            return ApiResponse::bad_request(&format!(
                "不支持的 format: {fmt}（仅支持 {}）",
                SUBSCRIPTION_FORMATS.join("/")
            ));
        }
    }
    let name = match req.get("name").and_then(|v| v.as_str()) {
        Some(n) if n.trim().is_empty() => return ApiResponse::bad_request("name 不能为空"),
        other => other.map(|n| n.trim().to_string()),
    };
    let org_ids = match req.get("org_ids") {
        Some(_) => match subscription_array_field(&req, "org_ids") {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    let periods = match req.get("periods") {
        Some(_) => match subscription_array_field(&req, "periods") {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    let recipients = match req.get("recipients") {
        Some(_) => match subscription_array_field(&req, "recipients") {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    let enabled = req
        .get("isactive")
        .or_else(|| req.get("enabled"))
        .and_then(|v| v.as_bool());

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let updated = match sqlx::query(only_own_schema_query!(
        "finance",
        "UPDATE finance.finance_report_subscriptions
            SET name = COALESCE($2, name),
                report_type = COALESCE($3, report_type),
                org_ids = COALESCE($4, org_ids),
                periods = COALESCE($5, periods),
                frequency = COALESCE($6, frequency),
                format = COALESCE($7, format),
                recipients = COALESCE($8, recipients),
                enabled = COALESCE($9, enabled),
                updated_at = now()
          WHERE id = $1 AND deleted_at IS NULL
          RETURNING id, name, report_type, org_ids, periods, frequency, format, recipients,
                    enabled, last_run_at, next_run_at, created_at, updated_at"
    ))
    .bind(subscription_id)
    .bind(&name)
    .bind(report_type)
    .bind(&org_ids)
    .bind(&periods)
    .bind(frequency)
    .bind(format)
    .bind(&recipients)
    .bind(enabled)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!(error = %e, "报表订阅更新失败");
            return crate::shared::err_resp(e);
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "报表订阅更新事务提交失败");
        return ApiResponse::server_error(&format!("报表订阅更新事务提交失败: {e}"));
    }

    match updated {
        None => ApiResponse::not_found("报表订阅不存在或不属于当前租户"),
        Some(row) => match subscription_column_json(&row) {
            Ok(v) => ApiResponse::success(v, "更新成功"),
            Err(e) => ApiResponse::server_error(&format!("报表订阅回读解码失败: {e}")),
        },
    }
}

// admin-only: gate 显式标注（Perm-Gate R3）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/subscriptions/{subscription_id}",
    tag = "Report",
    params(
        ("subscription_id" = String, Path, description = "subscription_id"),
    ),
    responses(
        (status = 200, description = "删除报表订阅成功", body = ApiResponse<serde_json::Value>),
        (status = 404, description = "订阅不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn delete_report_subscription(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(subscription_id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    let subscription_id = match Uuid::parse_str(&subscription_id) {
        Ok(id) => id,
        Err(_) => return ApiResponse::bad_request("subscription_id 必须是 UUID"),
    };

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let deleted_id: Option<Uuid> = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        "UPDATE finance.finance_report_subscriptions
            SET deleted_at = now(), updated_at = now()
          WHERE id = $1 AND deleted_at IS NULL
          RETURNING id"
    ))
    .bind(subscription_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "报表订阅删除失败");
            return crate::shared::err_resp(e);
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "报表订阅删除事务提交失败");
        return ApiResponse::server_error(&format!("报表订阅删除事务提交失败: {e}"));
    }

    match deleted_id {
        Some(id) => {
            ApiResponse::success(serde_json::json!({ "id": id, "deleted": true }), "删除成功")
        }
        None => ApiResponse::not_found("报表订阅不存在或不属于当前租户"),
    }
}

// admin-only: gate 显式标注（Perm-Gate R3）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/subscriptions/{subscription_id}/send-now",
    tag = "Report",
    params(
        ("subscription_id" = String, Path, description = "subscription_id"),
    ),
    responses(
        (status = 404, description = "订阅不存在"),
        (status = 501, description = "投递通道未接入"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn send_report_now(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(subscription_id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    let subscription_id = match Uuid::parse_str(&subscription_id) {
        Ok(id) => id,
        Err(_) => return ApiResponse::bad_request("subscription_id 必须是 UUID"),
    };

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let exists: Option<Uuid> = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        "SELECT id FROM finance.finance_report_subscriptions
          WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(subscription_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "立即发送前订阅存在性查询失败");
            return crate::shared::err_resp(e);
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "立即发送前订阅查询作用域提交失败");
        return ApiResponse::server_error(&format!("报表订阅查询作用域提交失败: {e}"));
    }

    if exists.is_none() {
        return ApiResponse::not_found("报表订阅不存在或不属于当前租户");
    }

    // 原先直接回 status="sent"，但系统没有邮件/文件投递通道，也不写任何执行记录。
    ApiResponse::not_implemented(
        "报表订阅投递通道尚未接入（SMTP/报表文件生成未接通），本次未发送任何邮件，也未记录执行历史。",
    )
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct SubscriptionHistoryQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/reports/subscriptions/{subscription_id}/history",
    tag = "Report",
    params(
        ("subscription_id" = String, Path, description = "subscription_id"),
        SubscriptionHistoryQuery,
    ),
    responses(
        (status = 200, description = "订阅执行历史（执行记录表未接通时为空集）", body = ApiResponse<serde_json::Value>),
        (status = 404, description = "订阅不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_subscription_history(
    State(state): State<AppState>,
    Extension(_claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(subscription_id): Path<String>,
    Query(params): Query<SubscriptionHistoryQuery>,
) -> ApiResponse<serde_json::Value> {
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let subscription_id = match Uuid::parse_str(&subscription_id) {
        Ok(id) => id,
        Err(_) => return ApiResponse::bad_request("subscription_id 必须是 UUID"),
    };

    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };

    let exists: Option<Uuid> = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        "SELECT id FROM finance.finance_report_subscriptions
          WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(subscription_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "订阅历史前订阅存在性查询失败");
            return crate::shared::err_resp(e);
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!(error = %e, "订阅历史查询作用域提交失败");
        return ApiResponse::server_error(&format!("报表订阅查询作用域提交失败: {e}"));
    }

    if exists.is_none() {
        return ApiResponse::not_found("报表订阅不存在或不属于当前租户");
    }

    // 执行记录表（analytics.report_execution_records）尚未与报表中心打通：
    // 此前这里无条件伪造两条 status="success" 的发送记录，现改为空集 + 显式说明。
    ApiResponse::success(
        serde_json::json!({
            "items": [],
            "total": 0,
            "page": page,
            "page_size": page_size,
            "total_pages": topems_shared_core::response::total_pages_of(0, page_size),
            "note": "订阅执行历史尚未接入：执行记录表（analytics.report_execution_records）未与报表中心打通，投递通道接通前不会产生任何执行记录",
        }),
        "查询成功",
    )
}

// ========== Phase 1: 报表生成 + 历史查询 ==========

#[derive(Debug, Deserialize, ToSchema)]
pub struct GenerateReportRequest {
    pub org_id: Option<String>,
    /// P3：法人主体，必传（单公司租户也不省略）。
    pub company_id: Option<String>,
    pub period: String,
    pub compare_period: Option<String>,
    pub currency_code: Option<String>,
    pub include_disabled_accounts: Option<bool>,
    pub include_detail: Option<bool>,
    pub method: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct GetReportQuery {
    pub org_id: Option<String>,
    /// P3：法人主体，必传（单公司租户也不省略）。
    pub company_id: Option<String>,
    pub period: String,
    pub currency_code: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct HistoryReportQuery {
    pub org_id: Option<String>,
    /// P3：法人主体，必传（单公司租户也不省略）。
    pub company_id: Option<String>,
    pub start_period: String,
    pub end_period: String,
    pub currency_code: Option<String>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

async fn upsert_report(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    tenant_id: Uuid,
    company_id: Uuid,
    report_type: &str,
    period: &str,
    currency_code: &str,
    data: serde_json::Value,
    generated_by: &str,
) -> Result<Option<serde_json::Value>, sqlx::Error> {
    let mut scope = db.scope_with(txn).await?;
    // 已提交/已审批/已锁定的报表不允许重算覆盖；只有草稿/被驳回可重新生成。
    let current_status: Option<String> = sqlx::query_scalar(only_own_schema_query!(
        "finance",
        r#"SELECT status FROM finance.financial_reports
           WHERE report_type = $1 AND org_id = $2 AND period = $3 AND currency_code = $4"#
    ))
    .bind(report_type)
    .bind(company_id)
    .bind(period)
    .bind(currency_code)
    .fetch_optional(&mut scope)
    .await?;
    if let Some(raw) = current_status {
        match normalize_financial_report(&raw) {
            Some(status) if can_regenerate(status) => {}
            _ => return Ok(None),
        }
    }

    // org_id 承接公司维度（历史唯一键 (report_type, org_id, period, currency_code) 不重建），
    // 与 P3 迁移 20261109110200 的回填口径一致。
    let row = sqlx::query(
        only_own_schema_query!("finance", r#"
        INSERT INTO finance.financial_reports (report_type, org_id, tenant_id, company_id, period, currency_code, status, data, generated_by, generated_at)
        VALUES ($1, $3, $2, $3, $4, $5, 'draft', $6, $7, NOW())
        ON CONFLICT (report_type, org_id, period, currency_code)
        DO UPDATE SET data = EXCLUDED.data, company_id = EXCLUDED.company_id, generated_by = EXCLUDED.generated_by, generated_at = NOW(), updated_at = NOW(),
                      status = 'draft', approval_comment = NULL, approved_by = NULL, approved_at = NULL, rejection_reason = NULL
        WHERE finance.financial_reports.status IN ('draft', 'rejected')
        RETURNING id, report_type, org_id, company_id, period, currency_code, status, data, generated_at
        "#),
    )
    .bind(report_type)
    .bind(tenant_id)
    .bind(company_id)
    .bind(period)
    .bind(currency_code)
    .bind(data)
    .bind(generated_by)
    .fetch_optional(&mut scope)
    .await?;
    scope.commit().await?;

    let Some(row) = row else {
        return Ok(None);
    };
    Ok(Some(serde_json::json!({
        "id": row.get::<Uuid, _>("id"),
        "report_type": row.get::<String, _>("report_type"),
        "org_id": row.get::<Option<Uuid>, _>("org_id"),
        "company_id": row.get::<Uuid, _>("company_id"),
        "period": row.get::<String, _>("period"),
        "currency_code": row.get::<Option<String>, _>("currency_code"),
        "status": row.get::<String, _>("status"),
        "approval_status": row.get::<String, _>("status"),
        "data": row.get::<serde_json::Value, _>("data"),
        "generated_at": row.get::<Option<chrono::DateTime<chrono::Utc>>, _>("generated_at"),
    })))
}

async fn financial_report_exists(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    report_id: Uuid,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(only_own_schema_query!(
        "finance",
        "SELECT EXISTS(SELECT 1 FROM finance.financial_reports WHERE id = $1)"
    ))
    .bind(report_id)
    .fetch_one(&mut *scope)
    .await
}

async fn fetch_report(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    _tenant_id: Option<Uuid>,
    company_id: Uuid,
    report_type: &str,
    period: &str,
    currency_code: &str,
) -> Result<Option<serde_json::Value>, sqlx::Error> {
    let mut scope = db.scope_with(txn).await?;
    let row = sqlx::query(
        only_own_schema_query!("finance", r#"SELECT id, report_type, org_id, company_id, period, currency_code, status, data, generated_at, approved_at
           FROM finance.financial_reports WHERE ($4::uuid IS NULL OR company_id = $4)
             AND report_type = $1 AND period = $2 AND currency_code = $3"#),
    )
    .bind(report_type)
    .bind(period)
    .bind(currency_code)
    .bind(company_id)
    .fetch_optional(&mut scope)
    .await?;
    scope.commit().await?;

    Ok(row.map(|r| {
        serde_json::json!({
            "id": r.get::<Uuid, _>("id"),
            "report_type": r.get::<String, _>("report_type"),
            "org_id": r.get::<Option<Uuid>, _>("org_id"),
            "company_id": r.get::<Uuid, _>("company_id"),
            "period": r.get::<String, _>("period"),
            "currency_code": r.get::<Option<String>, _>("currency_code"),
            "status": r.get::<String, _>("status"),
            "approval_status": r.get::<String, _>("status"),
            "data": r.get::<serde_json::Value, _>("data"),
            "generated_at": r.get::<Option<chrono::DateTime<chrono::Utc>>, _>("generated_at"),
            "approved_at": r.get::<Option<chrono::DateTime<chrono::Utc>>, _>("approved_at"),
        })
    }))
}

/// 报表导出的唯一实现：与 `GET /reports/{balance-sheet|income-statement}` 同源——
/// 先取已生成的法定报表存档（`finance.financial_reports`），没有存档才用
/// `get_statutory_reports` 实时聚合，保证导出的数字与页面看到的完全一致。
///
/// 字段兼容：行项在 `StatutoryBalanceSheet` 里是 `line_code/line_name`，
/// 历史存档与前端 `BalanceItem` 用的是 `code/name`（早期是 `account_code/account_name`），
/// 这里按优先级依次读取，避免按某一种 shape 写死导致半边空列。
pub async fn build_statutory_report_csv(
    db: &Db,
    service: &FinanceService,
    tenant_id: Uuid,
    company_id: Uuid,
    report_type: &str,
    period: &str,
    currency: &str,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
) -> Result<(String, Vec<u8>), TopemsError> {
    let archived = fetch_report(
        db,
        txn,
        Some(tenant_id),
        company_id,
        report_type,
        period,
        currency,
    )
    .await
    .map_err(|e| TopemsError::internal("读取报表存档失败", e))?;

    let report = match archived {
        Some(r) => r.get("data").cloned().unwrap_or(serde_json::json!({})),
        None => {
            let (sheet, statement) = service
                .get_statutory_reports(tenant_id, company_id, period, txn)
                .await?;
            match report_type {
                "balance_sheet" => serde_json::to_value(&sheet),
                _ => serde_json::to_value(&statement),
            }
            .map_err(|e| TopemsError::internal("报表序列化失败", e))?
        }
    };

    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record(["section", "code", "name", "amount"])
        .map_err(|e| TopemsError::internal("CSV 写入失败", e))?;

    let (sections, totals): (&[&str], &[&str]) = match report_type {
        "balance_sheet" => (
            &["assets", "liabilities", "equity"],
            &["total_assets", "total_liabilities", "total_equity"],
        ),
        _ => (
            &["revenues", "expenses"],
            &["total_revenue", "total_expense", "net_income"],
        ),
    };

    for section in sections {
        let Some(rows) = report.get(*section).and_then(|v| v.as_array()) else {
            continue;
        };
        for row in rows {
            let code = row
                .get("line_code")
                .or_else(|| row.get("account_code"))
                .or_else(|| row.get("code"))
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let name = row
                .get("line_name")
                .or_else(|| row.get("account_name"))
                .or_else(|| row.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let amount = row.get("amount").map(value_to_plain).unwrap_or_default();
            wtr.write_record([*section, &code, &name, &amount])
                .map_err(|e| TopemsError::internal("CSV 写入失败", e))?;
        }
    }

    for total in totals {
        let amount = report.get(*total).map(value_to_plain).unwrap_or_default();
        wtr.write_record(["total", *total, "", &amount])
            .map_err(|e| TopemsError::internal("CSV 写入失败", e))?;
    }

    wtr.flush()
        .map_err(|e| TopemsError::internal("CSV 落盘失败", e))?;
    let bytes = wtr
        .into_inner()
        .map_err(|e| TopemsError::internal("CSV 关闭失败", e.into_error()))?;

    let period_digits: String = period.chars().filter(|c| c.is_ascii_digit()).collect();
    let file_name = format!("finance_{report_type}_{period_digits}.csv");
    Ok((file_name, bytes))
}

/// 金额在 jsonb 里可能是字符串（`money_str`）或数字，两种都按原值输出。
fn value_to_plain(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

async fn fetch_history(
    db: &Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    _tenant_id: Option<Uuid>,
    company_id: Uuid,
    report_type: &str,
    start_period: &str,
    end_period: &str,
    currency_code: Option<&str>,
    page: i64,
    page_size: i64,
) -> Result<(Vec<serde_json::Value>, i64), sqlx::Error> {
    let offset = (page - 1) * page_size;
    let mut scope = db.scope_with(txn).await?;
    let rows = sqlx::query(
        only_own_schema_query!("finance", r#"SELECT id, report_type, org_id, company_id, period, currency_code, status, data, generated_at, approved_at
           FROM finance.financial_reports WHERE ($7::uuid IS NULL OR company_id = $7)
             AND report_type = $1 AND period >= $2 AND period <= $3
             AND ($4::text IS NULL OR currency_code = $4)
           ORDER BY period DESC
           LIMIT $5 OFFSET $6"#),
    )
    .bind(report_type)
    .bind(start_period)
    .bind(end_period)
    .bind(currency_code)
    .bind(page_size)
    .bind(offset)
    .bind(company_id)
    .fetch_all(&mut scope)
    .await?;

    let total: i64 = sqlx::query_scalar(only_own_schema_query!(
        "finance",
        r#"SELECT COUNT(*) FROM finance.financial_reports WHERE ($5::uuid IS NULL OR company_id = $5)
             AND report_type = $1 AND period >= $2 AND period <= $3
             AND ($4::text IS NULL OR currency_code = $4)"#
    ))
    .bind(report_type)
    .bind(start_period)
    .bind(end_period)
    .bind(currency_code)
    .bind(company_id)
    .fetch_one(&mut scope)
    .await?;
    scope.commit().await?;

    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.get::<Uuid, _>("id"),
                "report_type": r.get::<String, _>("report_type"),
                "org_id": r.get::<Option<Uuid>, _>("org_id"),
                "period": r.get::<String, _>("period"),
                "currency_code": r.get::<Option<String>, _>("currency_code"),
                "status": r.get::<String, _>("status"),
                "approval_status": r.get::<String, _>("status"),
                "data": r.get::<serde_json::Value, _>("data"),
                "generated_at": r.get::<Option<chrono::DateTime<chrono::Utc>>, _>("generated_at"),
                "approved_at": r.get::<Option<chrono::DateTime<chrono::Utc>>, _>("approved_at"),
            })
        })
        .collect();

    Ok((items, total))
}

/// P3：报表主体必须显式传入，单公司租户也不做省略推断。
fn required_company_id(raw: Option<&str>) -> Result<Uuid, ApiResponse<serde_json::Value>> {
    raw.and_then(|s| Uuid::parse_str(s).ok())
        .ok_or_else(|| ApiResponse::error(400, "company_id 必传（单公司租户也不省略）"))
}

// admin-only: gate 显式标注（Perm-Gate R3）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/balance-sheet/generate",
    tag = "Report",
    request_body = GenerateReportRequest,
    responses(
        (status = 200, description = "生成资产负债表成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn generate_balance_sheet(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Json(req): Json<GenerateReportRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let tenant_id = get_tenant_id_from_claims(&claims);
    let currency = req.currency_code.as_deref().unwrap_or("CNY");
    let company_id = match required_company_id(req.company_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    // 入参 `YYYY-MM` / `YYYYMM` 一律归一为 `YYYYMM`；无法解析直接 400。
    let period = match normalize_report_period(&req.period) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
    match service
        .get_statutory_reports(tenant_id, company_id, &period, txn)
        .await
    {
        Ok((sheet, _)) if sheet.balanced => {
            let has_business =
                match period_has_business(&state.db, &mut *txn, tenant_id, company_id, &period)
                    .await
                {
                    Ok(v) => v,
                    Err(e) => return ApiResponse::from(TopemsError::internal("生成失败", e)),
                };
            let data = annotate_period_business(
                serde_json::to_value(&sheet).unwrap_or(serde_json::json!({})),
                &period,
                has_business,
            );
            match upsert_report(
                &state.db,
                &mut *txn,
                tenant_id,
                company_id,
                "balance_sheet",
                &period,
                currency,
                data,
                &claims.username,
            )
            .await
            {
                Ok(Some(report)) => ApiResponse::success(
                    report,
                    if has_business {
                        "生成资产负债表成功"
                    } else {
                        "生成资产负债表成功（该期间无业务数据）"
                    },
                ),
                Ok(None) => ApiResponse::error(409, "报表已提交、已审批或已锁定，不能重新生成"),
                Err(e) => ApiResponse::from(TopemsError::internal("持久化失败", e)),
            }
        }
        Ok((sheet, _)) => {
            // 勾稽不通过：409 + 差异明细，不落库、不出表。
            let mut resp =
                ApiResponse::<serde_json::Value>::error(409, "资产负债表勾稽未通过，已拒绝出表");
            resp.data = Some(serde_json::json!({
                "company_id": sheet.company_id,
                "period": sheet.period,
                "checks": sheet.checks,
                "unposted": sheet.unposted,
            }));
            resp
        }
        Err(e) => ApiResponse::from(TopemsError::internal("生成失败", e)),
    }
}

/// 金额取值兼容：Decimal 经 serde 默认可能序列化为 JSON number，
/// 也可能以字符串落库/持久化报表 jsonb；两者都要能解析，
/// 否则 total 恒为 0、占比静默输出 0.0（P3 修复）。
fn amount_as_f64(v: &serde_json::Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
}

fn enrich_balance_percentage(mut data: serde_json::Value) -> serde_json::Value {
    for key in ["assets", "liabilities", "equity"] {
        if let Some(arr) = data.get_mut(key).and_then(|v| v.as_array_mut()) {
            let total: f64 = arr
                .iter()
                .filter_map(|r| r.get("amount").and_then(amount_as_f64))
                .sum();
            for row in arr.iter_mut() {
                if let Some(obj) = row.as_object_mut() {
                    if let Some(code) = obj.remove("account_code") {
                        obj.insert("code".into(), code);
                    }
                    if let Some(name) = obj.remove("account_name") {
                        obj.insert("name".into(), name);
                    }
                    let amt = obj.get("amount").and_then(amount_as_f64).unwrap_or(0.0);
                    let pct = if total > 0.0 {
                        (amt / total * 100.0 * 100.0).round() / 100.0
                    } else {
                        0.0
                    };
                    obj.insert("percentage".into(), serde_json::json!(pct));
                }
            }
        }
    }
    data
}

#[utoipa::path(
    get,
    path = "/api/finance/reports/balance-sheet",
    tag = "Filled",
    responses((status = 200, description = "ok")),
    security(("BearerAuth" = ["finance:report:read"])),
)]
pub async fn get_balance_sheet(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Query(params): Query<GetReportQuery>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let tenant_id = get_tenant_id_from_claims(&claims);
    let tenant_id_opt: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(tenant_id)
    };
    let currency = params.currency_code.as_deref().unwrap_or("CNY");
    let company_id = match required_company_id(params.company_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match fetch_report(
        &state.db,
        &mut *txn,
        tenant_id_opt,
        company_id,
        "balance_sheet",
        &params.period,
        currency,
    )
    .await
    {
        Ok(Some(report)) => ApiResponse::success(
            enrich_balance_percentage(report.get("data").cloned().unwrap_or(report)),
            "查询成功",
        ),
        Ok(None) => {
            let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
            match service
                .get_balance_sheet(tenant_id, &params.period, txn)
                .await
            {
                Ok(sheet) => {
                    let data = serde_json::to_value(&sheet).unwrap_or(serde_json::json!({}));
                    ApiResponse::success(enrich_balance_percentage(data), "查询成功(实时)")
                }
                Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
            }
        }
        Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/reports/balance-sheet/history",
    tag = "Report",
    params(HistoryReportQuery),
    responses(
        (status = 200, description = "获取资产负债表历史成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_balance_sheet_history(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<HistoryReportQuery>,
) -> ApiResponse<serde_json::Value> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };

    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let company_id = match required_company_id(params.company_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match fetch_history(
        &state.db,
        &mut *txn,
        tenant_id,
        company_id,
        "balance_sheet",
        &params.start_period,
        &params.end_period,
        params.currency_code.as_deref(),
        page,
        page_size,
    )
    .await
    {
        Ok((items, total)) => ApiResponse::success(
            serde_json::json!({"items": items, "total": total, "page": page, "page_size": page_size}),
            "查询成功",
        ),
        Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/income-statement/generate",
    tag = "Report",
    request_body = GenerateReportRequest,
    responses(
        (status = 200, description = "生成成功", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数错误"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn generate_income_statement(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Json(req): Json<GenerateReportRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let tenant_id = get_tenant_id_from_claims(&claims);
    let currency = req.currency_code.as_deref().unwrap_or("CNY");
    let company_id = match required_company_id(req.company_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    // 入参 `YYYY-MM` / `YYYYMM` 一律归一为 `YYYYMM`；无法解析直接 400。
    let period = match normalize_report_period(&req.period) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
    match service
        .get_statutory_reports(tenant_id, company_id, &period, txn)
        .await
    {
        Ok((_, stmt)) if stmt.balanced => {
            let has_business =
                match period_has_business(&state.db, &mut *txn, tenant_id, company_id, &period)
                    .await
                {
                    Ok(v) => v,
                    Err(e) => return ApiResponse::from(TopemsError::internal("生成失败", e)),
                };
            let data = annotate_period_business(
                serde_json::to_value(&stmt).unwrap_or(serde_json::json!({})),
                &period,
                has_business,
            );
            match upsert_report(
                &state.db,
                &mut *txn,
                tenant_id,
                company_id,
                "income_statement",
                &period,
                currency,
                data,
                &claims.username,
            )
            .await
            {
                Ok(Some(report)) => ApiResponse::success(
                    report,
                    if has_business {
                        "生成利润表成功"
                    } else {
                        "生成利润表成功（该期间无业务数据）"
                    },
                ),
                Ok(None) => ApiResponse::error(409, "报表已提交、已审批或已锁定，不能重新生成"),
                Err(e) => ApiResponse::from(TopemsError::internal("持久化失败", e)),
            }
        }
        Ok((_, stmt)) => {
            // 勾稽不通过：409 + 差异明细，不落库、不出表。
            let mut resp =
                ApiResponse::<serde_json::Value>::error(409, "利润表勾稽未通过，已拒绝出表");
            resp.data = Some(serde_json::json!({
                "company_id": stmt.company_id,
                "period": stmt.period,
                "checks": stmt.checks,
                "unposted": stmt.unposted,
            }));
            resp
        }
        Err(e) => ApiResponse::from(TopemsError::internal("生成失败", e)),
    }
}

#[utoipa::path(
    get,
    path = "/api/finance/reports/income-statement",
    tag = "Filled",
    responses((status = 200, description = "ok")),
    security(("BearerAuth" = ["finance:report:read"])),
)]
pub async fn get_income_statement(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Query(params): Query<GetReportQuery>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let tenant_id = get_tenant_id_from_claims(&claims);
    let tenant_id_opt: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(tenant_id)
    };
    let currency = params.currency_code.as_deref().unwrap_or("CNY");
    let company_id = match required_company_id(params.company_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match fetch_report(
        &state.db,
        &mut *txn,
        tenant_id_opt,
        company_id,
        "income_statement",
        &params.period,
        currency,
    )
    .await
    {
        Ok(Some(report)) => {
            ApiResponse::success(report.get("data").cloned().unwrap_or(report), "查询成功")
        }
        Ok(None) => {
            let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
            match service
                .get_income_statement(tenant_id, &params.period, txn)
                .await
            {
                Ok(stmt) => {
                    let data = serde_json::to_value(&stmt).unwrap_or(serde_json::json!({}));
                    ApiResponse::success(data, "查询成功(实时)")
                }
                Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
            }
        }
        Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/reports/income-statement/history",
    tag = "Report",
    params(HistoryReportQuery),
    responses(
        (status = 200, description = "获取利润表历史成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_income_statement_history(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<HistoryReportQuery>,
) -> ApiResponse<serde_json::Value> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };

    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let company_id = match required_company_id(params.company_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match fetch_history(
        &state.db,
        &mut *txn,
        tenant_id,
        company_id,
        "income_statement",
        &params.start_period,
        &params.end_period,
        params.currency_code.as_deref(),
        page,
        page_size,
    )
    .await
    {
        Ok((items, total)) => ApiResponse::success(
            serde_json::json!({"items": items, "total": total, "page": page, "page_size": page_size}),
            "查询成功",
        ),
        Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/cash-flow/generate",
    tag = "Report",
    request_body = GenerateReportRequest,
    responses(
        (status = 200, description = "生成成功", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数错误"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn generate_cash_flow(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Json(req): Json<GenerateReportRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let tenant_id = get_tenant_id_from_claims(&claims);
    let currency = req.currency_code.as_deref().unwrap_or("CNY");
    let company_id = match required_company_id(req.company_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
    match service
        .get_cash_flow_statement(tenant_id, &req.period, txn)
        .await
    {
        Ok(stmt) => {
            let data = serde_json::to_value(&stmt).unwrap_or(serde_json::json!({}));
            match upsert_report(
                &state.db,
                &mut *txn,
                tenant_id,
                company_id,
                "cash_flow",
                &req.period,
                currency,
                data,
                &claims.username,
            )
            .await
            {
                Ok(Some(report)) => ApiResponse::success(report, "生成现金流量表成功"),
                Ok(None) => ApiResponse::error(409, "报表已提交、已审批或已锁定，不能重新生成"),
                Err(e) => ApiResponse::from(TopemsError::internal("持久化失败", e)),
            }
        }
        Err(e) => ApiResponse::from(TopemsError::internal("生成失败", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:read"])),
    path = "/reports/cash-flow",
    tag = "Report",
    params(GetReportQuery),
    responses(
        (status = 200, description = "获取现金流量表成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_cash_flow(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,

    Query(params): Query<GetReportQuery>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return crate::shared::err_resp(TopemsError::DatabaseTransaction(
            "请求事务缺失".to_string(),
        ));
    };

    let tenant_id = get_tenant_id_from_claims(&claims);
    let tenant_id_opt: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(tenant_id)
    };
    let currency = params.currency_code.as_deref().unwrap_or("CNY");
    let company_id = match required_company_id(params.company_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match fetch_report(
        &state.db,
        &mut *txn,
        tenant_id_opt,
        company_id,
        "cash_flow",
        &params.period,
        currency,
    )
    .await
    {
        Ok(Some(report)) => {
            ApiResponse::success(report.get("data").cloned().unwrap_or(report), "查询成功")
        }
        Ok(None) => {
            let service = FinanceService::new(state.db.clone(), state.workflow_client.clone());
            match service
                .get_cash_flow_statement(tenant_id, &params.period, txn)
                .await
            {
                Ok(stmt) => {
                    let data = serde_json::to_value(&stmt).unwrap_or(serde_json::json!({}));
                    ApiResponse::success(data, "查询成功(实时)")
                }
                Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
            }
        }
        Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/reports/cash-flow/history",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/reports/cash-flow/history"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_cash_flow_history(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<HistoryReportQuery>,
) -> ApiResponse<serde_json::Value> {
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("数据库事务上下文缺失");
    };

    let tenant_id: Option<Uuid> = if claims.is_superuser {
        None
    } else {
        Some(get_tenant_id_from_claims(&claims))
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let company_id = match required_company_id(params.company_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp,
    };
    match fetch_history(
        &state.db,
        &mut *txn,
        tenant_id,
        company_id,
        "cash_flow",
        &params.start_period,
        &params.end_period,
        params.currency_code.as_deref(),
        page,
        page_size,
    )
    .await
    {
        Ok((items, total)) => ApiResponse::success(
            serde_json::json!({"items": items, "total": total, "page": page, "page_size": page_size}),
            "查询成功",
        ),
        Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
    }
}

// ========== Phase 2: 报表审批 ==========

#[derive(Debug, Deserialize, ToSchema)]
pub struct ApprovalRequest {
    pub report_type: String,
    pub report_id: String,
    pub comment: Option<String>,
    pub reason: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/submit-approval",
    tag = "Report",
    request_body = ApprovalRequest,
    responses(
        (status = 200, description = "提交报表审批成功", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数错误"),
        (status = 404, description = "报表不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn submit_report_for_approval(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let report_id: Uuid = match req.report_id.parse() {
        Ok(id) => id,
        Err(_) => return ApiResponse::bad_request("无效的报表ID"),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    match sqlx::query(only_own_schema_query!("finance", "UPDATE finance.financial_reports SET status = 'pending', updated_at = NOW() WHERE id = $1 AND status IN ('draft', 'rejected')"))
        .bind(report_id)
        .execute(&mut scope)
        .await
    {
        Ok(result) => {
            if result.rows_affected() == 0 {
                let exists = match financial_report_exists(&mut scope, report_id).await {
                    Ok(v) => v,
                    Err(e) => return crate::shared::err_resp(e),
                };
                return if exists {
                    ApiResponse::conflict("报表当前状态不允许提交审批")
                } else {
                    ApiResponse::not_found("报表不存在")
                };
            }
            if let Err(e) = scope.commit().await {
                return ApiResponse::from(TopemsError::internal("提交失败", e));
            }
            ApiResponse::success(serde_json::json!({"report_id": req.report_id, "status": "pending"}), "提交审批成功")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("提交失败", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/approve",
    tag = "Report",
    request_body = ApprovalRequest,
    responses(
        (status = 200, description = "操作成功", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数错误"),
        (status = 404, description = "报表不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn approve_report(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let report_id: Uuid = match req.report_id.parse() {
        Ok(id) => id,
        Err(_) => return ApiResponse::bad_request("无效的报表ID"),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    match sqlx::query(only_own_schema_query!("finance", "UPDATE finance.financial_reports SET status = 'approved', approval_comment = $2, approved_by = $3, approved_at = NOW(), updated_at = NOW() WHERE id = $1 AND status = 'pending'"))
        .bind(report_id)
        .bind(req.comment)
        .bind(&claims.username)
        .execute(&mut scope)
        .await
    {
        Ok(result) => {
            if result.rows_affected() == 0 {
                let exists = match financial_report_exists(&mut scope, report_id).await {
                    Ok(v) => v,
                    Err(e) => return crate::shared::err_resp(e),
                };
                return if exists {
                    ApiResponse::conflict("报表当前状态不允许审批")
                } else {
                    ApiResponse::not_found("报表不存在")
                };
            }
            if let Err(e) = scope.commit().await {
                return ApiResponse::from(TopemsError::internal("审批失败", e));
            }
            ApiResponse::success(serde_json::json!({"report_id": req.report_id, "status": "approved"}), "审批成功")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("审批失败", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/reject",
    tag = "Report",
    request_body = ApprovalRequest,
    responses(
        (status = 200, description = "操作成功", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数错误"),
        (status = 404, description = "报表不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn reject_report(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let report_id: Uuid = match req.report_id.parse() {
        Ok(id) => id,
        Err(_) => return ApiResponse::bad_request("无效的报表ID"),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    match sqlx::query(only_own_schema_query!("finance", "UPDATE finance.financial_reports SET status = 'rejected', rejection_reason = $2, updated_at = NOW() WHERE id = $1 AND status = 'pending'"))
        .bind(report_id)
        .bind(req.reason)
        .execute(&mut scope)
        .await
    {
        Ok(result) => {
            if result.rows_affected() == 0 {
                let exists = match financial_report_exists(&mut scope, report_id).await {
                    Ok(v) => v,
                    Err(e) => return crate::shared::err_resp(e),
                };
                return if exists {
                    ApiResponse::conflict("报表当前状态不允许驳回")
                } else {
                    ApiResponse::not_found("报表不存在")
                };
            }
            if let Err(e) = scope.commit().await {
                return ApiResponse::from(TopemsError::internal("驳回失败", e));
            }
            ApiResponse::success(serde_json::json!({"report_id": req.report_id, "status": "rejected"}), "驳回成功")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("驳回失败", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/lock",
    tag = "Report",
    request_body = ApprovalRequest,
    responses(
        (status = 200, description = "锁定报表成功", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数错误"),
        (status = 404, description = "报表不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn lock_report(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let report_id: Uuid = match req.report_id.parse() {
        Ok(id) => id,
        Err(_) => return ApiResponse::bad_request("无效的报表ID"),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    match sqlx::query(only_own_schema_query!("finance", "UPDATE finance.financial_reports SET status = 'locked', updated_at = NOW() WHERE id = $1 AND status = 'approved'"))
        .bind(report_id)
        .execute(&mut scope)
        .await
    {
        Ok(result) => {
            if result.rows_affected() == 0 {
                let exists = match financial_report_exists(&mut scope, report_id).await {
                    Ok(v) => v,
                    Err(e) => return crate::shared::err_resp(e),
                };
                return if exists {
                    ApiResponse::conflict("只有已批准的报表可以锁定")
                } else {
                    ApiResponse::not_found("报表不存在")
                };
            }
            if let Err(e) = scope.commit().await {
                return ApiResponse::from(TopemsError::internal("锁定失败", e));
            }
            ApiResponse::success(serde_json::json!({"report_id": req.report_id, "status": "locked"}), "锁定成功")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("锁定失败", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["finance:admin"])),
    path = "/reports/unlock",
    tag = "Report",
    request_body = ApprovalRequest,
    responses(
        (status = 200, description = "操作成功", body = ApiResponse<serde_json::Value>),
        (status = 400, description = "参数错误"),
        (status = 404, description = "报表不存在"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn unlock_report(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(_claims): Extension<Claims>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let report_id: Uuid = match req.report_id.parse() {
        Ok(id) => id,
        Err(_) => return ApiResponse::bad_request("无效的报表ID"),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    match sqlx::query(only_own_schema_query!("finance", "UPDATE finance.financial_reports SET status = 'approved', updated_at = NOW() WHERE id = $1 AND status = 'locked'"))
        .bind(report_id)
        .execute(&mut scope)
        .await
    {
        Ok(result) => {
            if result.rows_affected() == 0 {
                let exists = match financial_report_exists(&mut scope, report_id).await {
                    Ok(v) => v,
                    Err(e) => return crate::shared::err_resp(e),
                };
                return if exists {
                    ApiResponse::conflict("只有已锁定的报表可以解锁")
                } else {
                    ApiResponse::not_found("报表不存在")
                };
            }
            if let Err(e) = scope.commit().await {
                return ApiResponse::from(TopemsError::internal("解锁失败", e));
            }
            ApiResponse::success(serde_json::json!({"report_id": req.report_id, "status": "approved"}), "解锁成功")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("解锁失败", e)),
    }
}

// ========== Phase 4: 单报表导出 ==========

#[derive(Debug, Deserialize, IntoParams)]
pub struct ExportQuery {
    pub report_type: Option<String>,
    /// 与 /reports/{balance-sheet,income-statement} 同口径：报表必须按公司出，
    /// 单公司租户也不省略。
    pub company_id: Option<String>,
    pub org_id: Option<String>,
    pub period: Option<String>,
    pub currency_code: Option<String>,
    pub format: Option<String>,
    pub include_notes: Option<bool>,
    pub include_comparison: Option<bool>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/reports/export",
    tag = "Financial-Reports",
    operation_id = "export_report",
    params(
        ("report_type" = String, Query, description = "balance_sheet / income_statement"),
        ("company_id" = String, Query, description = "公司 ID（必传）"),
        ("period" = String, Query, description = "期间（YYYY-MM 或 YYYYMM）"),
        ("currency_code" = Option<String>, Query, description = "币种，默认 CNY"),
        ("format" = Option<String>, Query, description = "导出格式，当前仅 csv"),
        ("org_id" = Option<String>, Query, description = "组织 ID（导出不按组织裁剪）"),
        ("include_notes" = Option<bool>, Query, description = "预留参数，暂不参与生成"),
        ("include_comparison" = Option<bool>, Query, description = "预留参数，暂不参与生成"),
    ),
    responses(
        (status = 200, description = "报表 CSV 文件流（text/csv 附件）"),
        (status = 400, description = "参数非法"),
        (status = 500, description = "服务内部错误"),
    ),
)]
pub async fn export_report(
    State(state): State<AppState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Query(params): Query<ExportQuery>,
) -> Response {
    // 与 POST /api/finance/reports/export 共用同一份真实 CSV 生成器：
    // 数据来自身份表/利润表的真实账务查询，不再拼 /exports/... 这类不存在的下载地址。
    let report_type = params.report_type.unwrap_or_default();
    let period = params.period.unwrap_or_default();
    let format = params.format.unwrap_or_else(|| "csv".to_string());
    if format != "csv" {
        return ApiResponse::<serde_json::Value>::error(
            400,
            "当前仅支持 format=csv；xlsx/pdf 生成库未接入",
        )
        .into_response();
    }
    if !matches!(report_type.as_str(), "balance_sheet" | "income_statement") {
        return ApiResponse::<serde_json::Value>::error(
            400,
            &format!(
                "report_type 缺失或不受支持（{report_type}）：仅 balance_sheet / income_statement 有真实数据源"
            ),
        )
        .into_response();
    }
    if period.is_empty() {
        return ApiResponse::<serde_json::Value>::error(400, "period 必填（YYYY-MM）")
            .into_response();
    }
    let company_id = match required_company_id(params.company_id.as_deref()) {
        Ok(v) => v,
        Err(resp) => return resp.into_response(),
    };
    let currency = params.currency_code.as_deref().unwrap_or("CNY");
    let period = match normalize_report_period(&period) {
        Ok(v) => v,
        Err(resp) => return resp.into_response(),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::<serde_json::Value>::error(500, "请求事务缺失").into_response();
    };
    let tenant_id = match topems_shared_auth::middleware::tenant::try_tenant_id_from_claims(&claims)
    {
        Ok(t) => t,
        Err((code, msg)) => {
            return ApiResponse::<serde_json::Value>::error(code, &msg).into_response()
        }
    };
    let service =
        crate::services::FinanceService::new(state.db.clone(), state.workflow_client.clone());

    let (file_name, bytes) = match build_statutory_report_csv(
        &state.db,
        &service,
        tenant_id,
        company_id,
        &report_type,
        &period,
        currency,
        txn,
    )
    .await
    {
        Ok(v) => v,
        Err(e) => return crate::shared::err_resp::<serde_json::Value, _>(e).into_response(),
    };

    csv_attachment_response(&file_name, bytes)
}

// ============================================================================// V321: 10 个分析报表 handler
// 查询 Finance 自有表（vouchers / core_finance_accounts / budgets 等），返回聚合数据
// ============================================================================

/// 业务概览报表：收入、支出、利润、凭证数等核心指标
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/reports/business-overview",
    params(("period" = String, Query, description = "会计期间 YYYY-MM")),
    responses((status = 200, description = "业务概览")),
    tag = "Report"
)]
pub async fn get_business_overview(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> ApiResponse<serde_json::Value> {
    // 凭证/账簿 period 是 `varchar(6)` 的 `YYYYMM`。此前这里靠“剥掉所有非数字字符”
    // 兜住 `YYYY-MM`，但 `2026-1` 会变成 5 位 `20261`、`abc` 会变成空串，都是静默 0 行。
    // 统一走 `resolve_report_period`：未传取当月，传了必须可解析（400），输出 `YYYYMM`。
    let period = match resolve_report_period(params.get("period").map(String::as_str)) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    let voucher_count: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        "SELECT COUNT(*) FROM finance.core_finance_vouchers WHERE period = $1 AND status = 'posted' AND deleted_at IS NULL"
    ))
    .bind(&period)
    .fetch_one(&mut scope)
    .await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };

    // 按科目类型聚合已过账凭证的借/贷方金额，由此派生四张统计卡
    // income → 收入；expense+cost → 费用；asset → 资产；liability → 负债
    let type_rows: Vec<(String, Decimal, Decimal)> = match sqlx::query_as(only_own_schema_query!(
        "finance",
        r#"SELECT a.account_type::text,
                  COALESCE(SUM(l.debit), 0),
                  COALESCE(SUM(l.credit), 0)
           FROM finance.core_finance_voucher_lines l
           JOIN finance.core_finance_vouchers v ON v.id = l.voucher_id
           JOIN finance.core_finance_accounts a ON a.id = l.account_id
           WHERE v.period = $1 AND v.status = 'posted' AND v.deleted_at IS NULL
             AND l.deleted_at IS NULL AND a.deleted_at IS NULL
           GROUP BY a.account_type"#
    ))
    .bind(&period)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("get_business_overview 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    let mut total_revenue = Decimal::ZERO;
    let mut total_expenses = Decimal::ZERO;
    let mut total_assets = Decimal::ZERO;
    let mut total_liabilities = Decimal::ZERO;
    let mut total_debit = Decimal::ZERO;
    let mut total_credit = Decimal::ZERO;

    for (acct_type, debit, credit) in type_rows {
        total_debit += debit;
        total_credit += credit;
        match acct_type.as_str() {
            "income" => total_revenue += credit,
            "expense" | "cost" => total_expenses += debit,
            "asset" => total_assets += debit - credit,
            "liability" => total_liabilities += credit - debit,
            _ => {}
        }
    }
    let net_profit = total_revenue - total_expenses;

    ApiResponse::success(
        serde_json::json!({
            "period": period,
            "voucher_count": voucher_count,
            "total_debit": total_debit,
            "total_credit": total_credit,
            "total_assets": total_assets,
            "total_liabilities": total_liabilities,
            "total_revenue": total_revenue,
            "net_profit": net_profit,
        }),
        "查询成功",
    )
}

/// 项目汇总报表：按项目维度汇总凭证金额
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/reports/project-summary",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/reports/project-summary"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_project_summary(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> ApiResponse<serde_json::Value> {
    // 缺省取当月、非法 400：此前缺省成空串，`WHERE v.period = ''` 恒不命中，
    // 接口对“没传期间”返回 200 + 空列表，与报表口径不符。
    let period = match resolve_report_period(params.get("period").map(String::as_str)) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    // 口径：财务报表只认已过账凭证（与 `get_business_overview` 一致），
    // 并按 `vi.deleted_at` 排除已软删的凭证行。项目名称在 finance schema
    // 没有对应列，此处如实不返回，不再用 `NULL::text` 占位后丢弃。
    let rows: Vec<(Option<Uuid>, Decimal, Decimal)> = match sqlx::query_as(only_own_schema_query!(
        "finance",
        r#"SELECT vi.project_id,
                  COALESCE(SUM(vi.debit), 0) as total_debit,
                  COALESCE(SUM(vi.credit), 0) as total_credit
           FROM finance.core_finance_voucher_lines vi
           JOIN finance.core_finance_vouchers v ON v.id = vi.voucher_id
           WHERE v.period = $1 AND v.status = 'posted' AND v.deleted_at IS NULL
             AND vi.deleted_at IS NULL AND vi.project_id IS NOT NULL
           GROUP BY vi.project_id
           ORDER BY total_debit DESC"#
    ))
    .bind(&period)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("get_project_summary 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    let projects: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(id, debit, credit)| {
            serde_json::json!({
                "project_id": id,
                "total_debit": debit,
                "total_credit": credit,
                "net": debit - credit,
            })
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "period": period,
            "projects": projects,
            "total": projects.len(),
        }),
        "查询成功",
    )
}

/// 月度趋势报表：最近 12 个月的凭证金额趋势
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:financial_reports:read"])),
    path = "/api/finance/reports/monthly-trend",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "FinancialReports"
)]
pub async fn get_monthly_trend(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    // `period` 是 6 位 `YYYYMM`，与 7 位 `YYYY-MM` 走字典序比较会错位：
    // `'202511' >= '2025-12'` 成立（第 5 位 `'1'` > `'-'`），于是“最近 12 个月”
    // 实际纳入了约 24 个月。阈值必须与列同格式，且只统计已过账凭证。
    let rows: Vec<(String, Decimal, i64)> = match sqlx::query_as(only_own_schema_query!(
        "finance",
        r#"SELECT period,
                  COALESCE(SUM(total_debit), 0) as total_amount,
                  COUNT(*) as voucher_count
           FROM finance.core_finance_vouchers
           WHERE deleted_at IS NULL AND status = 'posted'
             AND period >= to_char(NOW() - INTERVAL '12 months', 'YYYYMM')
           GROUP BY period
           ORDER BY period ASC"#
    ))
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("get_monthly_trend 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    let trend: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(period, amount, count)| {
            serde_json::json!({
                "period": period,
                "total_amount": amount,
                "voucher_count": count,
            })
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "trend": trend,
            "months": trend.len(),
        }),
        "查询成功",
    )
}

/// 部门汇总报表：按部门维度汇总凭证金额
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:financial_reports:read"])),
    path = "/api/finance/reports/department-summary",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "FinancialReports"
)]
pub async fn get_department_summary(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> ApiResponse<serde_json::Value> {
    let period = match resolve_report_period(params.get("period").map(String::as_str)) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    let rows: Vec<(Option<Uuid>, Decimal, Decimal)> = match sqlx::query_as(only_own_schema_query!(
        "finance",
        r#"SELECT vi.department_id,
                  COALESCE(SUM(vi.debit), 0) as total_debit,
                  COALESCE(SUM(vi.credit), 0) as total_credit
           FROM finance.core_finance_voucher_lines vi
           JOIN finance.core_finance_vouchers v ON v.id = vi.voucher_id
           WHERE v.period = $1 AND v.status = 'posted' AND v.deleted_at IS NULL
             AND vi.deleted_at IS NULL AND vi.department_id IS NOT NULL
           GROUP BY vi.department_id
           ORDER BY total_debit DESC"#
    ))
    .bind(&period)
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("get_department_summary 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    let departments: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(id, debit, credit)| {
            serde_json::json!({
                "department_id": id,
                "total_debit": debit,
                "total_credit": credit,
                "net": debit - credit,
            })
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "period": period,
            "departments": departments,
            "total": departments.len(),
        }),
        "查询成功",
    )
}

/// 账龄桶标签，索引与 SQL 里的 `aging_bucket` 一一对应（0 = 未到期）。
const AGING_BUCKET_LABELS: [&str; 6] = [
    "未到期",
    "逾期1-30天",
    "逾期31-60天",
    "逾期61-90天",
    "逾期91-180天",
    "逾期180天以上",
];

/// 把 `(bucket_index, amount)` 展开成固定 6 桶（缺桶补 0），保证前端列稳定。
fn aging_buckets(rows: &[(i32, Decimal)]) -> Vec<serde_json::Value> {
    AGING_BUCKET_LABELS
        .iter()
        .enumerate()
        .map(|(idx, label)| {
            let key = i32::try_from(idx).unwrap_or(i32::MAX);
            let amount = rows
                .iter()
                .find(|(bucket, _)| *bucket == key)
                .map_or(Decimal::ZERO, |(_, amount)| *amount);
            serde_json::json!({ "bucket": label, "amount": amount })
        })
        .collect()
}

/// 账龄分析报表：应收/应付账款账龄分布
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/reports/aging-analysis",
    responses((status = 200, description = "Get aging analysis")),
    tag = "Finance"
)]
#[allow(clippy::as_conversions, clippy::cast_sign_loss)]
pub async fn get_aging_analysis(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(_params): Query<std::collections::HashMap<String, String>>,
) -> ApiResponse<serde_json::Value> {
    // 账龄只能来自应收/应付单据的到期日与未结清余额。
    // 此前这里用「全部非草稿凭证的 voucher_date 距今天数」分桶再 `SUM(total_debit)`：
    // 一张本期凭证会被算进 180 天以上的桶，与应收/应付账龄毫无关系；
    // 且 `period` 参数取了就丢（`_period`），传了也不生效。
    // 台账是 `finance.erp_receivables` / `finance.erp_payables`：
    // `database/migrations/20261208060000_finance_erp_ar_ap_page_align.sql` 明写「真正的状态机、
    // 收款核销、账龄、销售发票自动建单全部落在 erp_ 台账表」，并把旧表单据 INSERT...SELECT 迁入台账；
    // `finance.receivables` / `finance.payables` 此后只是
    // `20261007140000_align_stub_tables_handler_contract.sql` 补齐的 stub 表，新单据不再写进来。
    // 因此账龄取台账的 due_date + 未结清余额（`amount - received_amount` / `amount - paid_amount`），
    // 状态用台账自己的 `settlement_status`（`unpaid` / `partial` 才算未结清；台账里不存在旧表的 'posted'）。
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    let receivable: Vec<(i32, Decimal)> = match sqlx::query_as(only_own_schema_query!(
        "finance",
        r#"SELECT
              CASE
                WHEN r.due_date IS NULL THEN 0
                WHEN (NOW()::date - r.due_date::date) <= 0 THEN 0
                WHEN (NOW()::date - r.due_date::date) <= 30 THEN 1
                WHEN (NOW()::date - r.due_date::date) <= 60 THEN 2
                WHEN (NOW()::date - r.due_date::date) <= 90 THEN 3
                WHEN (NOW()::date - r.due_date::date) <= 180 THEN 4
                ELSE 5
              END::int AS aging_bucket,
              COALESCE(SUM(GREATEST(r.amount - COALESCE(r.received_amount, 0), 0)), 0) AS amount
           FROM finance.erp_receivables r
           WHERE r.deleted_at IS NULL
             AND r.settlement_status IN ('unpaid', 'partial')
           GROUP BY aging_bucket
           ORDER BY aging_bucket ASC"#
    ))
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 应收账龄查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };
    let payable: Vec<(i32, Decimal)> = match sqlx::query_as(only_own_schema_query!(
        "finance",
        r#"SELECT
              CASE
                WHEN p.due_date IS NULL THEN 0
                WHEN (NOW()::date - p.due_date::date) <= 0 THEN 0
                WHEN (NOW()::date - p.due_date::date) <= 30 THEN 1
                WHEN (NOW()::date - p.due_date::date) <= 60 THEN 2
                WHEN (NOW()::date - p.due_date::date) <= 90 THEN 3
                WHEN (NOW()::date - p.due_date::date) <= 180 THEN 4
                ELSE 5
              END::int AS aging_bucket,
              COALESCE(SUM(GREATEST(p.amount - COALESCE(p.paid_amount, 0), 0)), 0) AS amount
           FROM finance.erp_payables p
           WHERE p.deleted_at IS NULL
             AND p.settlement_status IN ('unpaid', 'partial')
           GROUP BY aging_bucket
           ORDER BY aging_bucket ASC"#
    ))
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 应付账龄查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("get_aging_analysis 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    let total_receivable: Decimal = receivable.iter().map(|r| r.1).sum();
    let total_payable: Decimal = payable.iter().map(|r| r.1).sum();
    let receivable_aging = aging_buckets(&receivable);
    let payable_aging = aging_buckets(&payable);

    ApiResponse::success(
        serde_json::json!({
            "as_of": Utc::now().format("%Y-%m-%d").to_string(),
            "receivable": {
                "buckets": receivable_aging.clone(),
                "total": total_receivable,
            },
            "payable": {
                "buckets": payable_aging,
                "total": total_payable,
            },
            // 兼容既有字段名：旧前端只读 `aging`，口径固定为应收账龄。
            "aging": receivable_aging,
            "total_buckets": AGING_BUCKET_LABELS.len(),
        }),
        "查询成功",
    )
}

/// 凭证统计报表：按状态/类型统计凭证数量和金额
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/reports/voucher-statistics",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/reports/voucher-statistics"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_voucher_statistics(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> ApiResponse<serde_json::Value> {
    // 未传期间 = 全部期间（本报表的既有语义），传了就必须可解析并归一为 `YYYYMM`。
    let period = match params.get("period").map(String::as_str) {
        None => None,
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => match normalize_report_period(raw) {
            Ok(v) => Some(v),
            Err(resp) => return resp,
        },
    };

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    let rows: Vec<(String, i64, Decimal)> = match sqlx::query_as(only_own_schema_query!(
        "finance",
        r#"SELECT status::text AS status,
                  COUNT(*) as count,
                  COALESCE(SUM(total_debit), 0) as total_amount
           FROM finance.core_finance_vouchers
           WHERE ($1::text IS NULL OR period = $1) AND deleted_at IS NULL
           GROUP BY status
           ORDER BY count DESC"#
    ))
    .bind(period.as_deref())
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("get_voucher_statistics 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    // 合计在 Decimal/i64 域直接累加，不再把已构造的 JSON 反解成 i64 求和。
    let mut total_vouchers: i64 = 0;
    let mut total_amount = Decimal::ZERO;
    let stats: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(status, count, amount)| {
            total_vouchers += count;
            total_amount += amount;
            serde_json::json!({
                "status": status,
                "count": count,
                "total_amount": amount,
            })
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "period": period,
            "statistics": stats,
            "total_vouchers": total_vouchers,
            "total_amount": total_amount,
        }),
        "查询成功",
    )
}

/// 现金流分析报表：按现金类科目汇总现金流
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/reports/cash-flow-analysis",
    responses((status = 200, description = "Get cash flow analysis")),
    tag = "Finance"
)]
pub async fn get_cash_flow_analysis(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> ApiResponse<serde_json::Value> {
    // 未传期间 = 全部期间；传了必须可解析并归一为 `YYYYMM`。
    let period = match params.get("period").map(String::as_str) {
        None => None,
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => match normalize_report_period(raw) {
            Ok(v) => Some(v),
            Err(resp) => return resp,
        },
    };

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    // 金额聚合在 Decimal 域完成：DB 侧 SUM(numeric) 直接解码为 Decimal，
    // 不经过 f64（避免 0.1+0.2 类尾差）；总额在 JSON 序列化前由 Decimal 求和。
    // 口径：只统计已过账凭证，并排除已软删的凭证行/科目。
    let rows: Vec<(String, Decimal, Decimal)> = match sqlx::query_as(only_own_schema_query!(
        "finance",
        r#"SELECT vi.account_code,
                  COALESCE(SUM(vi.debit), 0) as inflow,
                  COALESCE(SUM(vi.credit), 0) as outflow
           FROM finance.core_finance_voucher_lines vi
           JOIN finance.core_finance_vouchers v ON v.id = vi.voucher_id
           JOIN finance.core_finance_accounts s ON s.code = vi.account_code
           WHERE ($1::text IS NULL OR v.period = $1) AND v.deleted_at IS NULL
             AND v.status = 'posted' AND vi.deleted_at IS NULL AND s.deleted_at IS NULL
             AND s.is_cash_flow = true
           GROUP BY vi.account_code
           ORDER BY inflow DESC"#
    ))
    .bind(period.as_deref())
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("get_cash_flow_analysis 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    let total_inflow: Decimal = rows.iter().map(|r| r.1).sum();
    let total_outflow: Decimal = rows.iter().map(|r| r.2).sum();

    let cash_flows: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(code, inflow, outflow)| {
            serde_json::json!({
                "account_code": code,
                "inflow": inflow,
                "outflow": outflow,
                "net": inflow - outflow,
            })
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "period": period,
            "cash_flows": cash_flows,
            "total_inflow": total_inflow,
            "total_outflow": total_outflow,
        }),
        "查询成功",
    )
}

/// 费用分析报表：按费用类科目汇总费用
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/api/finance/reports/expense-analysis",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/finance/reports/expense-analysis"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_expense_analysis(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> ApiResponse<serde_json::Value> {
    // 未传期间 = 全部期间；传了必须可解析并归一为 `YYYYMM`。
    let period = match params.get("period").map(String::as_str) {
        None => None,
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => match normalize_report_period(raw) {
            Ok(v) => Some(v),
            Err(resp) => return resp,
        },
    };

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    // 口径必须是 `account_type` 枚举（expense/cost），不能按 `category` 文本模糊匹配：
    // `finance.core_finance_accounts.category` 是自由文本列，种子数据与正常建档
    // （`create_sub_accounts`）都不写它，恒为 NULL —— 用 `category ILIKE '%费用%'`
    // 过滤会让这张报表恒返回空列表 + 总额 0，却回 200 成功。
    let rows: Vec<(String, Option<String>, Decimal)> = match sqlx::query_as(only_own_schema_query!(
        "finance",
        r#"SELECT vi.account_code, vi.account_name,
                  COALESCE(SUM(vi.debit), 0) as expense_amount
           FROM finance.core_finance_voucher_lines vi
           JOIN finance.core_finance_vouchers v ON v.id = vi.voucher_id
           JOIN finance.core_finance_accounts s ON s.code = vi.account_code
           WHERE ($1::text IS NULL OR v.period = $1) AND v.deleted_at IS NULL
             AND v.status = 'posted' AND vi.deleted_at IS NULL AND s.deleted_at IS NULL
             AND s.account_type IN ('expense', 'cost')
           GROUP BY vi.account_code, vi.account_name
           ORDER BY expense_amount DESC"#
    ))
    .bind(period.as_deref())
    .fetch_all(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("get_expense_analysis 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    // 金额聚合在 Decimal 域完成：总额在 JSON 序列化前由 Decimal 求和，不经 f64。
    let total_expense: Decimal = rows.iter().map(|r| r.2).sum();

    let expenses: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|(code, name, amount)| {
            serde_json::json!({
                "account_code": code,
                "account_name": name,
                "expense_amount": amount,
            })
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "period": period,
            "expenses": expenses,
            "total_expense": total_expense,
        }),
        "查询成功",
    )
}

/// 利润分析报表：收入、成本、费用、利润
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:report:read"])),
    path = "/reports/profit-analysis",
    responses((status = 200, description = "Get profit analysis")),
    tag = "Finance"
)]
pub async fn get_profit_analysis(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> ApiResponse<serde_json::Value> {
    // 未传期间 = 全部期间；传了必须可解析并归一为 `YYYYMM`。
    let period = match params.get("period").map(String::as_str) {
        None => None,
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => match normalize_report_period(raw) {
            Ok(v) => Some(v),
            Err(resp) => return resp,
        },
    };

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    // 收入/成本/费用三口径全部改用 `account_type` 枚举：
    // `core_finance_accounts.category` 是自由文本列，全仓没有任何写入路径
    // （种子与 `create_sub_accounts` 都不写），按它过滤恒为空 —— 此前这张
    // 利润分析表在真实数据下必然返回「收入 0 / 成本 0 / 费用 0 / 毛利 0」。
    let total_revenue: Decimal = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        r#"SELECT COALESCE(SUM(vi.credit), 0)
           FROM finance.core_finance_voucher_lines vi
           JOIN finance.core_finance_vouchers v ON v.id = vi.voucher_id
           JOIN finance.core_finance_accounts s ON s.code = vi.account_code
           WHERE ($1::text IS NULL OR v.period = $1) AND v.deleted_at IS NULL
             AND v.status = 'posted' AND vi.deleted_at IS NULL AND s.deleted_at IS NULL
             AND s.account_type = 'income'
              "#
    ))
    .bind(period.as_deref())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };

    let total_cost: Decimal = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        r#"SELECT COALESCE(SUM(vi.debit), 0)
           FROM finance.core_finance_voucher_lines vi
           JOIN finance.core_finance_vouchers v ON v.id = vi.voucher_id
           JOIN finance.core_finance_accounts s ON s.code = vi.account_code
           WHERE ($1::text IS NULL OR v.period = $1) AND v.deleted_at IS NULL
             AND v.status = 'posted' AND vi.deleted_at IS NULL AND s.deleted_at IS NULL
             AND s.account_type = 'cost'
              "#
    ))
    .bind(period.as_deref())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };

    let total_expense: Decimal = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        r#"SELECT COALESCE(SUM(vi.debit), 0)
           FROM finance.core_finance_voucher_lines vi
           JOIN finance.core_finance_vouchers v ON v.id = vi.voucher_id
           JOIN finance.core_finance_accounts s ON s.code = vi.account_code
           WHERE ($1::text IS NULL OR v.period = $1) AND v.deleted_at IS NULL
             AND v.status = 'posted' AND vi.deleted_at IS NULL AND s.deleted_at IS NULL
             AND s.account_type = 'expense'
              "#
    ))
    .bind(period.as_deref())
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("get_profit_analysis 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    // 金额加减在 Decimal 域完成；margin 为比率，最后一步才转 f64 用于展示。
    let gross_profit = total_revenue - total_cost;
    let net_profit = gross_profit - total_expense;
    let gross_margin: f64 = if total_revenue > Decimal::ZERO {
        (gross_profit / total_revenue).to_f64().unwrap_or(0.0)
    } else {
        0.0
    };
    let net_margin: f64 = if total_revenue > Decimal::ZERO {
        (net_profit / total_revenue).to_f64().unwrap_or(0.0)
    } else {
        0.0
    };

    ApiResponse::success(
        serde_json::json!({
            "period": period,
            "total_revenue": total_revenue,
            "total_cost": total_cost,
            "gross_profit": gross_profit,
            "total_expense": total_expense,
            "net_profit": net_profit,
            "gross_margin": gross_margin,
            "net_margin": net_margin,
        }),
        "查询成功",
    )
}

/// 财务概览报表：核心财务指标一览
#[utoipa::path(
    get,
    security(("BearerAuth" = ["finance:financial_reports:read"])),
    path = "/api/finance/reports/financial-overview",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "FinancialReports"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn get_financial_overview(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> ApiResponse<serde_json::Value> {
    // 此前默认值取 `%Y-%m`（7 位）去匹配 `varchar(6)` 的 `period` 列，
    // 不传 period 时四条统计必然全 0。统一走 `resolve_report_period`（输出 `YYYYMM`）。
    let period = match resolve_report_period(params.get("period").map(String::as_str)) {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => {
            return crate::shared::err_resp(TopemsError::DatabaseTransaction("请求事务缺失".into()))
        }
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return crate::shared::err_resp(e),
    };
    let voucher_count: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        "SELECT COUNT(*) FROM finance.core_finance_vouchers WHERE period = $1 AND deleted_at IS NULL"
    ))
    .bind(&period)
    .fetch_one(&mut scope)
    .await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };

    let posted_count: i64 = match sqlx::query_scalar(
        only_own_schema_query!("finance", "SELECT COUNT(*) FROM finance.core_finance_vouchers WHERE period = $1 AND status = 'posted' AND deleted_at IS NULL"),
    )
    .bind(&period)
    .fetch_one(&mut scope)
    .await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };

    let total_amount: Decimal = match sqlx::query_scalar(
        only_own_schema_query!("finance", "SELECT COALESCE(SUM(total_debit), 0) FROM finance.core_finance_vouchers WHERE period = $1 AND status = 'posted' AND deleted_at IS NULL"),
    )
    .bind(&period)
    .fetch_one(&mut scope)
    .await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };

    let subject_count: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "finance",
        "SELECT COUNT(*) FROM finance.core_finance_accounts WHERE status = 'active' AND deleted_at IS NULL"
    ))
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("[finance] 报表分析查询失败: {}", e);
            return crate::shared::err_resp(e);
        }
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("get_financial_overview 提交事务失败: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }

    ApiResponse::success(
        serde_json::json!({
            "period": period,
            "voucher_count": voucher_count,
            "posted_count": posted_count,
            "pending_count": voucher_count - posted_count,
            "total_amount": total_amount,
            "active_subjects": subject_count,
            "posting_rate": if voucher_count > 0 { posted_count as f64 / voucher_count as f64 } else { 0.0 },
        }),
        "查询成功",
    )
}

pub fn create_routes() -> Router<AppState> {
    // B363：报表读/写分流。此前整个报表 Router 只挂 `finance:report:read`，
    // 生成/提交审批/审批/锁定/导出/合并/订阅这些写端点在独立部署（不经网关
    // `require_finance_write`）时对只读角色敞开。这里把同一门槛下沉到服务内：
    // 读 = `finance:report:read`，写 = `finance:admin`（码不变，不新增字典条目）。
    let read_routes = Router::new()
        .route(
            "/reports/balance-sheet",
            axum::routing::get(get_balance_sheet),
        )
        .route(
            "/reports/balance-sheet/history",
            axum::routing::get(get_balance_sheet_history),
        )
        .route(
            "/reports/income-statement",
            axum::routing::get(get_income_statement),
        )
        .route(
            "/reports/income-statement/history",
            axum::routing::get(get_income_statement_history),
        )
        .route("/reports/cash-flow", axum::routing::get(get_cash_flow))
        .route(
            "/reports/cash-flow/history",
            axum::routing::get(get_cash_flow_history),
        )
        .route(
            "/reports/item-details",
            axum::routing::get(get_report_item_details),
        )
        .route(
            "/reports/item-vouchers",
            axum::routing::get(get_report_item_vouchers),
        )
        .route(
            "/reports/comparison",
            axum::routing::get(get_report_comparison),
        )
        .route("/reports/trend", axum::routing::get(get_report_trend))
        .route(
            "/reports/year-over-year",
            axum::routing::get(get_report_year_over_year),
        )
        .route(
            "/reports/period-over-period",
            axum::routing::get(get_report_period_over_period),
        )
        .route(
            "/reports/consolidated/{consolidation_id}",
            axum::routing::get(get_consolidated_report),
        )
        .route(
            "/reports/consolidated/entities",
            axum::routing::get(get_consolidation_entities),
        )
        .route(
            "/reports/consolidated/elims",
            axum::routing::get(get_intercompany_elims),
        )
        .route(
            "/reports/consolidated/{consolidation_id}/export",
            axum::routing::get(export_consolidated_report),
        )
        .route("/reports/export", axum::routing::get(export_report))
        .route(
            "/reports/subscriptions",
            axum::routing::get(get_report_subscriptions),
        )
        .route(
            "/reports/subscriptions/{subscription_id}/history",
            axum::routing::get(get_subscription_history),
        )
        .route(
            "/reports/business-overview",
            axum::routing::get(get_business_overview),
        )
        .route(
            "/reports/project-summary",
            axum::routing::get(get_project_summary),
        )
        .route(
            "/reports/monthly-trend",
            axum::routing::get(get_monthly_trend),
        )
        .route(
            "/reports/department-summary",
            axum::routing::get(get_department_summary),
        )
        .route(
            "/reports/aging-analysis",
            axum::routing::get(get_aging_analysis),
        )
        .route(
            "/reports/voucher-statistics",
            axum::routing::get(get_voucher_statistics),
        )
        .route(
            "/reports/cash-flow-analysis",
            axum::routing::get(get_cash_flow_analysis),
        )
        .route(
            "/reports/expense-analysis",
            axum::routing::get(get_expense_analysis),
        )
        .route(
            "/reports/profit-analysis",
            axum::routing::get(get_profit_analysis),
        )
        .route(
            "/reports/financial-overview",
            axum::routing::get(get_financial_overview),
        )
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_permission("finance:report:read"),
        ));

    let write_routes = Router::new()
        .route(
            "/reports/balance-sheet/generate",
            axum::routing::post(generate_balance_sheet),
        )
        .route(
            "/reports/income-statement/generate",
            axum::routing::post(generate_income_statement),
        )
        .route(
            "/reports/cash-flow/generate",
            axum::routing::post(generate_cash_flow),
        )
        .route(
            "/reports/submit-approval",
            axum::routing::post(submit_report_for_approval),
        )
        .route("/reports/approve", axum::routing::post(approve_report))
        .route("/reports/reject", axum::routing::post(reject_report))
        .route("/reports/lock", axum::routing::post(lock_report))
        .route("/reports/unlock", axum::routing::post(unlock_report))
        .route(
            "/reports/consolidated/generate",
            axum::routing::post(generate_consolidated_report),
        )
        .route(
            "/reports/consolidated/entities",
            axum::routing::post(create_consolidation_entity),
        )
        .route(
            "/reports/consolidated/entities/{entity_id}",
            axum::routing::put(update_consolidation_entity),
        )
        .route(
            "/reports/consolidated/entities/{entity_id}",
            axum::routing::delete(delete_consolidation_entity),
        )
        .route(
            "/reports/consolidated/elims",
            axum::routing::post(add_intercompany_elimination),
        )
        .route(
            "/reports/export/batch",
            axum::routing::post(batch_export_reports),
        )
        .route(
            "/reports/subscriptions",
            axum::routing::post(create_report_subscription),
        )
        .route(
            "/reports/subscriptions/{subscription_id}",
            axum::routing::put(update_report_subscription),
        )
        .route(
            "/reports/subscriptions/{subscription_id}",
            axum::routing::delete(delete_report_subscription),
        )
        .route(
            "/reports/subscriptions/{subscription_id}/send-now",
            axum::routing::post(send_report_now),
        )
        .layer(axum::middleware::from_fn(
            topems_shared_auth::middleware::require_module_write("finance"),
        ));

    read_routes.merge(write_routes)
}

#[cfg(test)]
mod tests {
    // ===== B363：报表路由读/写分流的结构棘轮 =====

    /// 解析 create_routes 里两个子 Router 各自挂的路由。
    fn report_route_blocks(src: &str) -> (Vec<(String, String)>, Vec<(String, String)>) {
        let start = src
            .find("pub fn create_routes() -> Router<AppState> {")
            .expect("create_routes 不存在");
        let seg = &src[start..];
        let read_start = seg
            .find("let read_routes = Router::new()")
            .expect("read 块缺失");
        let read_end = seg
            .find("require_permission(\"finance:report:read\")")
            .expect("read 层缺失");
        let write_start = seg
            .find("let write_routes = Router::new()")
            .expect("write 块缺失");
        let write_end = seg
            .find("require_module_write(\"finance\")")
            .expect("write 层缺失");
        let routes = |block: &str| -> Vec<(String, String)> {
            let mut out = Vec::new();
            let mut rest = block;
            while let Some(i) = rest.find(".route(") {
                rest = &rest[i + 7..];
                let end = rest.find(')').unwrap_or(rest.len());
                let chunk = &rest[..end];
                if let (Some(m_start), Some(m_end)) = (chunk.find('"'), chunk.rfind('"')) {
                    let path = chunk[m_start + 1..m_end].to_string();
                    let tail = &chunk[m_end..];
                    if let Some(v) = tail.find("routing::") {
                        let verb: String = tail[v + "routing::".len()..]
                            .chars()
                            .take_while(|c| c.is_ascii_alphabetic())
                            .collect();
                        out.push((path, verb.to_uppercase()));
                    }
                }
            }
            out
        };
        (
            routes(&seg[read_start..read_end]),
            routes(&seg[write_start..write_end]),
        )
    }

    #[test]
    fn report_write_routes_are_all_behind_admin_gate() {
        let (read, write) = report_route_blocks(include_str!("financial_reports.rs"));
        assert!(
            !read.is_empty() && !write.is_empty(),
            "两个子 Router 都不应为空"
        );
        let leaked: Vec<_> = read
            .iter()
            .filter(|(_, verb)| verb != "GET")
            .map(|(p, v)| format!("{v} {p}"))
            .collect();
        assert!(
            leaked.is_empty(),
            "写路由误挂到只读 Router（只读码可写）: {leaked:?}"
        );
        // 每条路由必须恰好出现在一个子 Router 里（漏挂 = 404，重复 = panic）
        let mut all: Vec<String> = read
            .iter()
            .chain(write.iter())
            .map(|(p, v)| format!("{v} {p}"))
            .collect();
        let total = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), total, "同一 method+path 被挂了两次: {all:?}");
    }

    use super::*;

    #[test]
    fn test_decimal_growth_rate_zero_prev_no_div_by_zero() {
        // 基期为 0 时不触发除零，返回 0
        assert_eq!(
            decimal_growth_rate(Decimal::new(10000, 2), Decimal::ZERO),
            0.0
        );
    }

    #[test]
    fn test_decimal_growth_rate_positive() {
        // 100.00 -> 125.00 = +25%，Decimal 域运算无浮点尾差
        let rate = decimal_growth_rate(Decimal::new(12500, 2), Decimal::new(10000, 2));
        assert!((rate - 25.0).abs() < 1e-6, "rate={rate}");
    }

    #[test]
    fn test_decimal_growth_rate_negative() {
        // 100.00 -> 80.00 = -20%
        let rate = decimal_growth_rate(Decimal::new(8000, 2), Decimal::new(10000, 2));
        assert!((rate - (-20.0)).abs() < 1e-6, "rate={rate}");
    }

    #[test]
    fn test_item_details_query_deserialize() {
        let json = r#"{"report_type": "balance_sheet", "report_id": "r1", "account_code": "1001", "period": "2024-01"}"#;
        let query: ItemDetailsQuery = serde_json::from_str(json).unwrap();
        assert_eq!(query.report_type.as_deref(), Some("balance_sheet"));
        assert_eq!(query.report_id.as_deref(), Some("r1"));
        assert_eq!(query.account_code.as_deref(), Some("1001"));
        assert_eq!(query.period.as_deref(), Some("2024-01"));
    }

    #[test]
    fn test_item_details_query_default() {
        let json = r#"{}"#;
        let query: ItemDetailsQuery = serde_json::from_str(json).unwrap();
        assert!(query.report_type.is_none());
        assert!(query.report_id.is_none());
        assert!(query.account_code.is_none());
        assert!(query.period.is_none());
    }

    #[test]
    fn test_item_vouchers_query_deserialize() {
        let json = r#"{"account_code": "1001", "period": "2024-01", "page": 1, "page_size": 20}"#;
        let query: ItemVouchersQuery = serde_json::from_str(json).unwrap();
        assert_eq!(query.account_code.as_deref(), Some("1001"));
        assert_eq!(query.period.as_deref(), Some("2024-01"));
        assert_eq!(query.page, Some(1));
        assert_eq!(query.page_size, Some(20));
    }

    #[test]
    fn test_comparison_query_deserialize() {
        let json = r#"{"report_type": "income", "org_id": "org1", "period_from": "2024-01", "period_to": "2024-02", "currency_code": "CNY"}"#;
        let query: ComparisonQuery = serde_json::from_str(json).unwrap();
        assert_eq!(query.report_type.as_deref(), Some("income"));
        assert_eq!(query.org_id.as_deref(), Some("org1"));
        assert_eq!(query.period_from.as_deref(), Some("2024-01"));
        assert_eq!(query.period_to.as_deref(), Some("2024-02"));
        assert_eq!(query.currency_code.as_deref(), Some("CNY"));
    }

    #[test]
    fn test_trend_query_deserialize() {
        let json = r#"{"report_type": "balance", "period_from": "2024-01", "period_to": "2024-12", "account_codes": "1001,1002"}"#;
        let query: TrendQuery = serde_json::from_str(json).unwrap();
        assert_eq!(query.report_type.as_deref(), Some("balance"));
        assert_eq!(query.period_from.as_deref(), Some("2024-01"));
        assert_eq!(query.period_to.as_deref(), Some("2024-12"));
        assert_eq!(query.account_codes.as_deref(), Some("1001,1002"));
    }

    #[test]
    fn test_generate_report_request_deserialize() {
        let json = r#"{
            "org_id": "org1",
            "period": "2024-01",
            "compare_period": "2023-01",
            "currency_code": "CNY",
            "include_disabled_accounts": false,
            "include_detail": true,
            "method": "accrual"
        }"#;
        let request: GenerateReportRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.org_id.as_deref(), Some("org1"));
        assert_eq!(request.period, "2024-01");
        assert_eq!(request.compare_period.as_deref(), Some("2023-01"));
        assert_eq!(request.currency_code.as_deref(), Some("CNY"));
        assert_eq!(request.include_disabled_accounts, Some(false));
        assert_eq!(request.include_detail, Some(true));
        assert_eq!(request.method.as_deref(), Some("accrual"));
    }

    #[test]
    fn test_generate_report_request_minimal() {
        let json = r#"{"period": "2024-01"}"#;
        let request: GenerateReportRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.period, "2024-01");
        assert!(request.org_id.is_none());
        assert!(request.compare_period.is_none());
        assert!(request.currency_code.is_none());
        assert!(request.include_disabled_accounts.is_none());
        assert!(request.include_detail.is_none());
        assert!(request.method.is_none());
    }

    #[test]
    fn test_get_report_query_deserialize() {
        let json = r#"{"org_id": "org1", "period": "2024-01", "currency_code": "CNY"}"#;
        let query: GetReportQuery = serde_json::from_str(json).unwrap();
        assert_eq!(query.org_id.as_deref(), Some("org1"));
        assert_eq!(query.period, "2024-01");
        assert_eq!(query.currency_code.as_deref(), Some("CNY"));
    }

    #[test]
    fn test_history_report_query_deserialize() {
        let json = r#"{"org_id": "org1", "start_period": "2024-01", "end_period": "2024-12", "currency_code": "CNY", "page": 1, "page_size": 20}"#;
        let query: HistoryReportQuery = serde_json::from_str(json).unwrap();
        assert_eq!(query.org_id.as_deref(), Some("org1"));
        assert_eq!(query.start_period, "2024-01");
        assert_eq!(query.end_period, "2024-12");
        assert_eq!(query.currency_code.as_deref(), Some("CNY"));
        assert_eq!(query.page, Some(1));
        assert_eq!(query.page_size, Some(20));
    }

    #[test]
    fn test_period_normalization_dash_and_compact_return_same_data() {
        // 锁住：`2026-10` 与 `202610` 归一后完全一致。生成报表的查询、落库键
        // 与响应载荷都只使用归一值，因此两个入参必然返回同一份数据。
        let dash = normalize_report_period("2026-10").expect("YYYY-MM 应可解析");
        let compact = normalize_report_period("202610").expect("YYYYMM 应可解析");
        assert_eq!(dash, "202610");
        assert_eq!(dash, compact);

        let payload = serde_json::json!({"total_assets": "0", "balanced": true});
        assert_eq!(
            annotate_period_business(payload.clone(), &dash, false),
            annotate_period_business(payload, &compact, false)
        );
    }

    #[test]
    fn test_period_normalization_rejects_unparseable_with_400() {
        // 锁住：非法期间必须 4xx，不得静默返回 200 空表。
        for raw in [
            "2026-13", "202613", "2026/10", "2026-1", "26-10", "", "2026100", "2026-1a",
        ] {
            let resp = match normalize_report_period(raw) {
                Ok(v) => panic!("input={raw:?} 应被拒绝，实际归一为 {v}"),
                Err(e) => e,
            };
            assert_eq!(resp.code, 400, "input={raw:?}");
            assert!(!resp.success, "input={raw:?}");
        }
    }

    #[test]
    fn test_resolve_report_period_defaults_to_current_month_compact() {
        // 不传期间 → 当月，且必须是 6 位 YYYYMM（`period` 列是 varchar(6)）
        let p = resolve_report_period(None).expect("缺省必须成功");
        assert_eq!(p.len(), 6, "period={p}");
        assert!(p.chars().all(|c| c.is_ascii_digit()), "period={p}");
        assert_eq!(p, Utc::now().format("%Y%m").to_string());
        // 空白串等价于未传
        assert_eq!(resolve_report_period(Some("   ")).unwrap(), p);
    }

    #[test]
    fn test_resolve_report_period_normalizes_and_rejects() {
        assert_eq!(resolve_report_period(Some("2026-12")).unwrap(), "202612");
        assert_eq!(resolve_report_period(Some("202612")).unwrap(), "202612");
        // `2026-1` 以前会被剥成 5 位 `20261` 而恒不命中，现在必须 400
        for raw in ["2026-1", "abc", "202613", "2026/12"] {
            let resp = match resolve_report_period(Some(raw)) {
                Ok(v) => panic!("input={raw:?} 应被拒绝，实际归一为 {v}"),
                Err(e) => e,
            };
            assert_eq!(resp.code, 400, "input={raw:?}");
        }
    }

    #[test]
    fn test_resolve_period_range_rejects_reversed() {
        assert_eq!(
            resolve_period_range("2025-12", "202601").unwrap(),
            ("202512".to_string(), "202601".to_string())
        );
        // 单点区间合法（from == to）
        assert!(resolve_period_range("202612", "2026-12").is_ok());
        let resp = match resolve_period_range("202612", "202511") {
            Ok(v) => panic!("起始晚于结束必须报错，实际 {v:?}"),
            Err(e) => e,
        };
        assert_eq!(resp.code, 400);
    }

    #[test]
    fn test_resolve_report_company_parses_uuid_only() {
        assert!(resolve_report_company(None).unwrap().is_none());
        assert!(resolve_report_company(Some("  ")).unwrap().is_none());
        // 夹具用普通 UUID：棘轮按文件全文否决全零伪造哨兵，测试里也不许出现
        let id = "5f0b4a3e-1c2d-4e5f-8a9b-0c1d2e3f4a5b";
        assert_eq!(
            resolve_report_company(Some(id))
                .unwrap()
                .unwrap()
                .to_string(),
            id
        );
        // 传了非 UUID 的 org_id 必须 400，不能当作“没传”
        let resp = match resolve_report_company(Some("org1")) {
            Ok(_) => panic!("非 UUID 的 org_id 必须 400"),
            Err(e) => e,
        };
        assert_eq!(resp.code, 400);
    }

    #[test]
    fn test_reject_currency_filter_refuses_explicit_currency() {
        assert!(reject_currency_filter(None).is_ok());
        assert!(reject_currency_filter(Some(" ")).is_ok());
        let resp = match reject_currency_filter(Some("USD")) {
            Ok(()) => panic!("显式币种必须拒收"),
            Err(e) => e,
        };
        assert_eq!(resp.code, 400);
    }

    #[test]
    fn test_split_account_codes() {
        assert!(split_account_codes(None).is_none());
        assert!(split_account_codes(Some(" , ")).is_none());
        assert_eq!(
            split_account_codes(Some("1001, 1002,,")),
            Some(vec!["1001".to_string(), "1002".to_string()])
        );
    }

    #[test]
    fn test_aging_buckets_are_fixed_six_and_zero_filled() {
        let rows = vec![(1i32, Decimal::new(2500, 2))];
        let buckets = aging_buckets(&rows);
        assert_eq!(buckets.len(), AGING_BUCKET_LABELS.len());
        assert_eq!(buckets[1]["bucket"], serde_json::json!("逾期1-30天"));
        // 缺桶补 0，前端列稳定
        assert_eq!(buckets[0]["amount"], buckets[3]["amount"]);
        assert_eq!(buckets[0]["amount"], buckets[5]["amount"]);
        // 命中的桶金额必须保留
        assert_ne!(buckets[1]["amount"], buckets[0]["amount"]);
    }
}

#[cfg(test)]
mod analysis_error_ratchet {
    /// V321 的 10 个分析报表 handler 曾把每条聚合查询的失败都 `.unwrap_or_default()` / `.unwrap_or(0)` 掉，
    /// 于是数据库出错时前端看到的是一张「全是 0」的报表而不是错误。此棘轮防止回退。
    #[test]
    fn analysis_handlers_do_not_swallow_query_errors() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/modules/financial_reports.rs");
        let src = std::fs::read_to_string(&path).expect("读取 financial_reports.rs 失败");
        let start = src
            .find("V321: 10 个分析报表 handler")
            .expect("V321 段注释缺失，棘轮定位失效");
        let body = &src[start..];
        let bytes = body.as_bytes();
        for (idx, _) in body.match_indices(".unwrap_or") {
            // 源文件含中文，必须按字节切片再 lossy 转换，避免落在 UTF-8 字符中间
            let window = String::from_utf8_lossy(&bytes[idx.saturating_sub(60)..idx]);
            assert!(
                !window.contains(".await"),
                "分析报表 handler 里又出现「查询失败即取默认值」：\n{}",
                String::from_utf8_lossy(
                    &bytes[idx.saturating_sub(120)..(idx + 40).min(bytes.len())]
                )
            );
        }
    }
}

#[cfg(test)]
mod report_filter_validation_tests {
    use super::validate_report_filters;

    #[test]
    fn absent_filters_pass() {
        assert!(
            validate_report_filters(None, None, None, Some("balance_sheet"), Some("2026-11"))
                .is_ok()
        );
        assert!(validate_report_filters(Some("  "), Some(""), None, None, None).is_ok());
    }

    #[test]
    fn matching_type_and_period_pass() {
        assert!(validate_report_filters(
            Some("balance_sheet"),
            Some("2026-11"),
            None,
            Some("balance_sheet"),
            Some("2026-11")
        )
        .is_ok());
    }

    #[test]
    fn mismatched_type_is_rejected_with_both_values() {
        let err = match validate_report_filters(
            Some("income_statement"),
            None,
            None,
            Some("balance_sheet"),
            Some("2026-11"),
        ) {
            Ok(()) => panic!("类型不一致必须报错"),
            Err(e) => e,
        };
        assert!(err.contains("income_statement"), "{err}");
        assert!(err.contains("balance_sheet"), "{err}");
    }

    #[test]
    fn mismatched_period_is_rejected() {
        let err = match validate_report_filters(
            None,
            Some("2026-10"),
            None,
            Some("balance_sheet"),
            Some("2026-11"),
        ) {
            Ok(()) => panic!("期间不一致必须报错"),
            Err(e) => e,
        };
        assert!(err.contains("2026-10"), "{err}");
        assert!(err.contains("2026-11"), "{err}");
    }

    #[test]
    fn currency_filter_is_refused_even_when_others_match() {
        assert!(validate_report_filters(
            Some("balance_sheet"),
            Some("2026-11"),
            Some("CNY"),
            Some("balance_sheet"),
            Some("2026-11")
        )
        .is_err());
    }

    #[test]
    fn missing_actual_values_are_reported_as_empty() {
        let err = match validate_report_filters(Some("balance_sheet"), None, None, None, None) {
            Ok(()) => panic!("缺实际值且传了过滤条件必须报错"),
            Err(e) => e,
        };
        assert!(err.contains("(空)"), "{err}");
    }
}
