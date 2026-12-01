//! 供应商黑名单与恢复（T97）。
//!
//! 冻结是临时的（T90），退出是终局的（T96），中间缺一层"明确禁止合作"的记录：
//! 谁在哪天、因为什么、几级、到什么时候、谁解的黑。以前这个信息散在主数据的
//! status 里，SCM 的下单入口完全不看，拉了黑照样能下单。
//!
//! 这里把它做成台账：
//! - hard：长期禁入，必须人工解除；
//! - soft：到期自动失效，到期前 30 天进"待复核"；
//! - 拉黑前给证据（在途单、未闭环退货、未结扣款、过期资质、冻结状态、近 90 天准时率），
//!   让"为什么拉黑"有据可查，而不是填个理由了事；
//! - 解除时可恢复供应商状态，但只在没有其它生效记录、没有冻结时才恢复。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/suppliers/blacklist-board", get(board))
        .route("/suppliers/{id}/blacklist-precheck", get(precheck))
        .route("/suppliers/{id}/blacklist", post(create_entry))
        .route(
            "/suppliers/{id}/blacklist/{record_id}/release",
            post(release_entry),
        )
}

// ===================== 纯判定 =====================

/// 拉黑级别：hard 长期禁入，soft 到期自动失效。
#[must_use]
pub fn normalize_severity(raw: Option<&str>) -> &'static str {
    match raw.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("hard") => "hard",
        _ => "soft",
    }
}

/// 拉黑原因分类，落到固定的几个桶里，后面才好按类型统计。
#[must_use]
pub fn normalize_category(raw: Option<&str>) -> &'static str {
    match raw.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("quality") => "quality",
        Some("delivery") => "delivery",
        Some("compliance") => "compliance",
        Some("finance") => "finance",
        Some("fraud") => "fraud",
        _ => "other",
    }
}

/// 这条记录今天是否还在拦人。
/// hard 不看到期日；soft 没设到期日按长期算，设了就到日子自动失效。
#[must_use]
pub fn is_blocking(severity: &str, effective_to: Option<NaiveDate>, today: NaiveDate) -> bool {
    match severity {
        "hard" => true,
        _ => match effective_to {
            Some(d) => d >= today,
            None => true,
        },
    }
}

/// 解除后供应商该回到什么状态：还有别的账没清就留在停用，清净了才恢复。
#[must_use]
pub fn release_target_status(other_active: i64, frozen: bool) -> &'static str {
    if other_active > 0 || frozen {
        "inactive"
    } else {
        "active"
    }
}

/// soft 记录临近到期（30 天内）需要复核，hard 不存在这个概念。
#[must_use]
pub fn needs_review(severity: &str, effective_to: Option<NaiveDate>, today: NaiveDate) -> bool {
    if severity == "hard" {
        return false;
    }
    match effective_to {
        Some(d) => {
            let left = (d - today).num_days();
            (0..=30).contains(&left)
        }
        None => false,
    }
}

// ===================== 数据 =====================

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardQuery {
    pub keyword: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlacklistEntry {
    pub id: String,
    pub supplier_id: String,
    pub supplier_no: Option<String>,
    pub supplier_name: Option<String>,
    pub category: String,
    pub severity: String,
    pub reason: Option<String>,
    pub status: String,
    pub effective_from: Option<String>,
    pub effective_to: Option<String>,
    pub days_left: Option<i64>,
    pub needs_review: bool,
    pub blocking: bool,
    pub released_at: Option<String>,
    pub released_by: Option<String>,
    pub release_reason: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlacklistSummary {
    pub active: i64,
    pub hard: i64,
    pub soft: i64,
    pub released: i64,
    pub expiring: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlacklistBoard {
    pub items: Vec<BlacklistEntry>,
    pub summary: BlacklistSummary,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EvidenceItem {
    pub key: String,
    pub label: String,
    pub value: f64,
    pub available: bool,
    pub unit: String,
    pub level: String,
    pub detail: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Precheck {
    pub supplier_id: String,
    pub supplier_no: Option<String>,
    pub supplier_name: Option<String>,
    pub supplier_status: Option<String>,
    pub already_blocked: bool,
    pub active_entry: Option<BlacklistEntry>,
    pub evidence: Vec<EvidenceItem>,
    pub suggested_severity: String,
    pub suggested_category: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRequest {
    pub category: Option<String>,
    pub severity: Option<String>,
    pub reason: Option<String>,
    pub effective_to: Option<String>,
    pub owner: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateResult {
    pub id: String,
    pub supplier_id: String,
    pub severity: String,
    pub effective_to: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseRequest {
    pub reason: Option<String>,
    pub owner: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseResult {
    pub id: String,
    pub supplier_status: String,
    pub remaining_active: i64,
}

// ===================== 查询辅助 =====================

/// 前端供应商来自 MDM，id 与 scm.suppliers 不是同一套：先按 uuid 命中，再按编号兜底。
async fn resolve_supplier(txn: &mut sqlx::PgConnection, raw: &str) -> Result<Uuid, TopemsError> {
    let key = raw.trim();
    if let Ok(uuid) = Uuid::parse_str(key) {
        let found = sqlx::query(only_own_schema_query!(
            "scm",
            "SELECT 1 AS ok FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
        ))
        .bind(uuid)
        .fetch_optional(&mut *txn)
        .await;
        if let Ok(Some(_)) = found {
            return Ok(uuid);
        }
    }
    match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id FROM scm.suppliers WHERE supplier_no = $1 AND deleted_at IS NULL LIMIT 1"
    ))
    .bind(key)
    .fetch_optional(&mut *txn)
    .await
    {
        Ok(Some(r)) => Ok(r.try_get("id").unwrap_or_else(|_| Uuid::nil())),
        Ok(None) => Err(TopemsError::ResourceNotFound("供应商不存在".into())),
        Err(e) => Err(TopemsError::internal("resolve supplier", e)),
    }
}

async fn count_one(txn: &mut sqlx::PgConnection, sql: &'static str, supplier: Uuid) -> (i64, f64) {
    let row = sqlx::query(sql)
        .bind(supplier)
        .fetch_optional(&mut *txn)
        .await;
    match row {
        Ok(Some(r)) => (
            r.try_get::<i64, _>("c").unwrap_or(0),
            r.try_get::<Option<f64>, _>("amount")
                .ok()
                .flatten()
                .unwrap_or(0.0),
        ),
        _ => (0, 0.0),
    }
}

fn parse_date(raw: Option<&str>) -> Option<NaiveDate> {
    raw.map(str::trim)
        .filter(|v| !v.is_empty())
        .and_then(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok())
}

fn row_to_entry(r: &sqlx::postgres::PgRow, today: NaiveDate) -> BlacklistEntry {
    let severity: String = r.try_get("severity").unwrap_or_else(|_| "soft".into());
    let status: String = r.try_get("status").unwrap_or_else(|_| "active".into());
    let effective_to_raw: Option<String> = r.try_get("effective_to").ok().flatten();
    let effective_to = parse_date(effective_to_raw.as_deref());
    let days_left: Option<i64> = r.try_get("days_left").ok().flatten();
    BlacklistEntry {
        id: r.try_get("id").unwrap_or_default(),
        supplier_id: r.try_get("supplier_id").unwrap_or_default(),
        supplier_no: r.try_get("supplier_no").ok(),
        supplier_name: r.try_get("supplier_name").ok(),
        category: r
            .try_get("reason_category")
            .unwrap_or_else(|_| "other".into()),
        needs_review: status == "active" && needs_review(&severity, effective_to, today),
        blocking: status == "active" && is_blocking(&severity, effective_to, today),
        severity,
        reason: r.try_get("reason").ok(),
        status,
        effective_from: r.try_get("effective_from").ok(),
        effective_to: effective_to_raw,
        days_left,
        released_at: r.try_get("released_at").ok(),
        released_by: r.try_get("released_by").ok(),
        release_reason: r.try_get("release_reason").ok(),
        created_at: r.try_get("created_at").ok(),
    }
}

async fn load_entry(
    txn: &mut sqlx::PgConnection,
    supplier: Uuid,
    today: NaiveDate,
) -> Result<Option<BlacklistEntry>, TopemsError> {
    match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, supplier_id::text AS supplier_id, supplier_no, supplier_name,
               reason_category, severity, reason, status,
               to_char(effective_from, 'YYYY-MM-DD') AS effective_from,
               to_char(effective_to, 'YYYY-MM-DD') AS effective_to,
               CASE WHEN effective_to IS NOT NULL THEN (effective_to::date - CURRENT_DATE)
                    ELSE NULL END AS days_left,
               to_char(released_at, 'YYYY-MM-DD HH24:MI') AS released_at,
               released_by, release_reason,
               to_char(created_at, 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.supplier_blacklists
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL AND status = 'active'
        ORDER BY created_at DESC
        LIMIT 1
        "#
    ))
    .bind(supplier)
    .fetch_optional(&mut *txn)
    .await
    {
        Ok(Some(r)) => Ok(Some(row_to_entry(&r, today))),
        Ok(None) => Ok(None),
        Err(e) => Err(TopemsError::internal("load blacklist entry", e)),
    }
}

// ===================== 下单拦截 =====================

/// 下单入口要的极简结果：只要能说清"为什么不给下"。
#[derive(Debug)]
pub struct ActiveBlock {
    pub severity: String,
    pub category: String,
    pub reason: Option<String>,
    pub effective_to: Option<NaiveDate>,
}

/// 查当前生效的黑名单（hard 一律算，soft 到日子就自动失效）。
pub async fn active_block(
    txn: &mut sqlx::PgConnection,
    supplier_id: Uuid,
) -> Result<Option<ActiveBlock>, sqlx::Error> {
    let today = Utc::now().date_naive();
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT severity, reason_category, reason,
               to_char(effective_to, 'YYYY-MM-DD') AS effective_to
        FROM scm.supplier_blacklists
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL AND status = 'active'
        ORDER BY created_at DESC
        LIMIT 1
        "#
    ))
    .bind(supplier_id)
    .fetch_optional(&mut *txn)
    .await?;

    let Some(r) = row else { return Ok(None) };
    let severity: String = r.try_get("severity").unwrap_or_else(|_| "soft".into());
    let to_raw: Option<String> = r.try_get("effective_to").ok().flatten();
    let effective_to = parse_date(to_raw.as_deref());
    if !is_blocking(&severity, effective_to, today) {
        return Ok(None);
    }
    Ok(Some(ActiveBlock {
        severity,
        category: r
            .try_get("reason_category")
            .unwrap_or_else(|_| "other".into()),
        reason: r.try_get("reason").ok(),
        effective_to,
    }))
}

// ===================== 证据 =====================

async fn build_evidence(
    txn: &mut sqlx::PgConnection,
    supplier: Uuid,
) -> Result<Vec<EvidenceItem>, TopemsError> {
    let inflight = count_one(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c, COALESCE(SUM(po.total_amount), 0)::float8 AS amount
        FROM scm.purchase_orders po
        WHERE po.supplier_id = $1::uuid AND po.deleted_at IS NULL
          AND po.status IN ('draft', 'pending', 'approved', 'confirmed')
        "#,
        supplier,
    )
    .await;

    let returns = count_one(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c, 0::float8 AS amount
        FROM scm.incoming_return_orders r
        WHERE r.supplier_id = $1::uuid AND r.deleted_at IS NULL
          AND COALESCE(r.status, '') NOT IN ('completed', 'cancelled', 'closed')
        "#,
        supplier,
    )
    .await;

    let followups = count_one(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c, COALESCE(SUM(f.amount), 0)::float8 AS amount
        FROM scm.incoming_return_followups f
        JOIN scm.incoming_return_orders r ON r.id = f.return_order_id
        WHERE r.supplier_id = $1::uuid AND f.deleted_at IS NULL AND r.deleted_at IS NULL
          AND COALESCE(f.status, '') NOT IN ('done', 'waived', 'closed', 'completed')
        "#,
        supplier,
    )
    .await;

    let expired_certs = count_one(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c, 0::float8 AS amount
        FROM scm.supplier_certificates c
        WHERE c.supplier_id = $1::uuid AND c.deleted_at IS NULL
          AND (c.status = 'expired' OR c.valid_to < CURRENT_DATE)
        "#,
        supplier,
    )
    .await;

    let frozen = count_one(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c, 0::float8 AS amount
        FROM scm.supplier_freeze_records f
        WHERE f.supplier_id = $1::uuid AND f.deleted_at IS NULL AND f.status = 'frozen'
        "#,
        supplier,
    )
    .await;

    // 近 90 天准时率：已到货单里 delivery_date <= expected_date 的占比
    let otd = count_one(
        txn,
        r#"
        SELECT COUNT(*)::bigint AS c,
               COALESCE(100.0 * SUM(CASE WHEN po.delivery_date::date <= po.expected_date::date THEN 1 ELSE 0 END)
                        / NULLIF(COUNT(*), 0), 100)::float8 AS amount
        FROM scm.purchase_orders po
        WHERE po.supplier_id = $1::uuid AND po.deleted_at IS NULL
          AND po.delivery_date IS NOT NULL AND po.expected_date IS NOT NULL
          AND po.delivery_date >= now() - interval '90 days'
        "#,
        supplier,
    )
    .await;

    let mut out = Vec::new();
    out.push(EvidenceItem {
        key: "inflight_orders".into(),
        label: "在途采购订单".into(),
        value: crate::shared::cast::ratio_i64(inflight.0),
        available: true,
        unit: "张".into(),
        level: if inflight.0 > 0 { "warn" } else { "ok" }.into(),
        detail: if inflight.1 > 0.0 {
            Some(format!(
                "涉及金额 ¥{:.2}，拉黑后这些单要单独处置",
                inflight.1
            ))
        } else {
            None
        },
    });
    out.push(EvidenceItem {
        key: "open_returns".into(),
        label: "未闭环退货".into(),
        value: crate::shared::cast::ratio_i64(returns.0),
        available: true,
        unit: "单".into(),
        level: if returns.0 > 0 { "bad" } else { "ok" }.into(),
        detail: if returns.0 > 0 {
            Some("退货没结清就拉黑，后续扣款无人跟".into())
        } else {
            None
        },
    });
    out.push(EvidenceItem {
        key: "open_followups".into(),
        label: "未结扣款/补发".into(),
        value: crate::shared::cast::ratio_i64(followups.0),
        available: true,
        unit: "笔".into(),
        level: if followups.0 > 0 { "bad" } else { "ok" }.into(),
        detail: if followups.1 > 0.0 {
            Some(format!("待处置金额 ¥{:.2}", followups.1))
        } else {
            None
        },
    });
    out.push(EvidenceItem {
        key: "expired_certs".into(),
        label: "已过期资质".into(),
        value: crate::shared::cast::ratio_i64(expired_certs.0),
        available: true,
        unit: "项".into(),
        level: if expired_certs.0 > 0 { "warn" } else { "ok" }.into(),
        detail: if expired_certs.0 > 0 {
            Some("资质过期仍未补，通常伴随合规风险".into())
        } else {
            None
        },
    });
    out.push(EvidenceItem {
        key: "frozen".into(),
        label: "冻结记录".into(),
        value: crate::shared::cast::ratio_i64(frozen.0),
        available: true,
        unit: "条".into(),
        level: if frozen.0 > 0 { "warn" } else { "ok" }.into(),
        detail: if frozen.0 > 0 {
            Some("仍在冻结中，拉黑后应先解除冻结记录".into())
        } else {
            None
        },
    });
    out.push(EvidenceItem {
        key: "otd_90d".into(),
        label: "近 90 天准时率".into(),
        value: (otd.1 * 10.0).round() / 10.0,
        available: otd.0 > 0,
        unit: "%".into(),
        level: if otd.0 > 0 && otd.1 < 80.0 {
            "bad"
        } else {
            "ok"
        }
        .into(),
        detail: if otd.0 > 0 {
            Some(format!("{} 张已到货单的统计结果", otd.0))
        } else {
            Some("近 90 天没有已到货订单".into())
        },
    });

    Ok(out)
}

fn suggest(evidence: &[EvidenceItem]) -> (String, String) {
    let bad = evidence.iter().filter(|e| e.level == "bad").count();
    let warn = evidence.iter().filter(|e| e.level == "warn").count();
    let severity = if bad >= 2 { "hard" } else { "soft" }.to_string();
    let category = if bad >= 2 {
        "quality".to_string()
    } else if warn >= 2 {
        "delivery".to_string()
    } else {
        "other".to_string()
    };
    (severity, category)
}

// ===================== 端点 =====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/blacklist-board",
    responses(
        (status = 200, description = "黑名单台账"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-lifecycle"
)]
pub async fn board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<BlacklistBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 supplier_blacklist 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }

    let keyword = q
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("")
        .to_string();
    let status_filter = q
        .status
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("")
        .to_string();
    let today = Utc::now().date_naive();

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, supplier_id::text AS supplier_id, supplier_no, supplier_name,
               reason_category, severity, reason, status,
               to_char(effective_from, 'YYYY-MM-DD') AS effective_from,
               to_char(effective_to, 'YYYY-MM-DD') AS effective_to,
               CASE WHEN effective_to IS NOT NULL THEN (effective_to::date - CURRENT_DATE)
                    ELSE NULL END AS days_left,
               to_char(released_at, 'YYYY-MM-DD HH24:MI') AS released_at,
               released_by, release_reason,
               to_char(created_at, 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.supplier_blacklists
        WHERE deleted_at IS NULL
          AND ($1 = '' OR COALESCE(supplier_name, '') ILIKE '%' || $1 || '%'
               OR COALESCE(supplier_no, '') ILIKE '%' || $1 || '%')
          AND ($2 = '' OR status = $2)
        ORDER BY (status = 'active') DESC, created_at DESC
        LIMIT 200
        "#
    ))
    .bind(&keyword)
    .bind(&status_filter)
    .fetch_all(&mut *scope)
    .await
    {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("query blacklist", e)),
    };

    let items: Vec<BlacklistEntry> = rows.iter().map(|r| row_to_entry(r, today)).collect();

    let summary = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) FILTER (WHERE status = 'active')::bigint AS active,
               COUNT(*) FILTER (WHERE status = 'active' AND severity = 'hard')::bigint AS hard,
               COUNT(*) FILTER (WHERE status = 'active' AND severity = 'soft')::bigint AS soft,
               COUNT(*) FILTER (WHERE status = 'released')::bigint AS released,
               COUNT(*) FILTER (WHERE status = 'active' AND effective_to IS NOT NULL
                                AND effective_to::date <= CURRENT_DATE + 30)::bigint AS expiring
        FROM scm.supplier_blacklists
        WHERE deleted_at IS NULL
        "#
    ))
    .fetch_one(&mut *scope)
    .await
    {
        Ok(r) => BlacklistSummary {
            active: r.try_get("active").unwrap_or(0),
            hard: r.try_get("hard").unwrap_or(0),
            soft: r.try_get("soft").unwrap_or(0),
            released: r.try_get("released").unwrap_or(0),
            expiring: r.try_get("expiring").unwrap_or(0),
        },
        Err(e) => return ApiResponse::from(TopemsError::internal("query summary", e)),
    };

    ApiResponse::success(BlacklistBoard { items, summary }, "ok")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/{id}/blacklist-precheck",
    params(("id" = String, Path, description = "供应商 id")),
    responses(
        (status = 200, description = "拉黑前置校验"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-lifecycle"
)]
pub async fn precheck(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<Precheck> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 supplier_blacklist 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }
    let supplier = match resolve_supplier(&mut *scope, &id).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };

    let s = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT supplier_no, name, status FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(supplier)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("供应商不存在".into()));
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load supplier", e)),
    };

    let today = Utc::now().date_naive();
    let entry = match load_entry(&mut *scope, supplier, today).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let evidence = match build_evidence(&mut *scope, supplier).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let (severity, category) = suggest(&evidence);

    ApiResponse::success(
        Precheck {
            supplier_id: supplier.to_string(),
            supplier_no: s.try_get("supplier_no").ok(),
            supplier_name: s.try_get("name").ok(),
            supplier_status: s.try_get("status").ok(),
            already_blocked: entry.is_some(),
            active_entry: entry,
            evidence,
            suggested_severity: severity,
            suggested_category: category,
        },
        "ok",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/suppliers/{id}/blacklist",
    params(("id" = String, Path, description = "供应商 id")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "拉黑供应商"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-lifecycle"
)]
pub async fn create_entry(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    body: Option<Json<CreateRequest>>,
) -> ApiResponse<CreateResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 supplier_blacklist 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let supplier = match resolve_supplier(&mut *scope, &id).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let req = body.map(|b| b.0).unwrap_or(CreateRequest {
        category: None,
        severity: None,
        reason: None,
        effective_to: None,
        owner: None,
    });

    let reason = req
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("");
    if reason.len() < 4 {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "请填写拉黑原因（至少 4 个字），后面复盘要靠它".into(),
        ));
    }

    let today = Utc::now().date_naive();
    if let Ok(Some(existing)) = load_entry(&mut *scope, supplier, today).await {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "这家已在黑名单中（{}，{}）：{}",
            if existing.severity == "hard" {
                "硬拉黑"
            } else {
                "软拉黑"
            },
            existing.category,
            existing.reason.unwrap_or_default()
        )));
    }

    let effective_to = parse_date(req.effective_to.as_deref());
    if req
        .effective_to
        .as_deref()
        .is_some_and(|v| !v.trim().is_empty())
        && effective_to.is_none()
    {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "到期日格式应为 YYYY-MM-DD".into(),
        ));
    }

    let severity = normalize_severity(req.severity.as_deref());
    let category = normalize_category(req.category.as_deref());
    if severity == "hard" && effective_to.is_some() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "硬拉黑不设到期日，长期生效直到人工解除".into(),
        ));
    }
    if severity == "soft" && effective_to.is_none() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "软拉黑请设到期日，到期自动失效".into(),
        ));
    }
    if let Some(d) = effective_to {
        if d < today {
            return ApiResponse::from(TopemsError::ValidationFailed("到期日不能早于今天".into()));
        }
    }

    let s = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT supplier_no, name, status FROM scm.suppliers WHERE id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(supplier)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("供应商不存在".into()));
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load supplier", e)),
    };

    let evidence = build_evidence(&mut *scope, supplier)
        .await
        .unwrap_or_else(|_| Vec::new());
    let snapshot = serde_json::json!({
        "evidence": evidence.iter().map(|e| serde_json::json!({
            "key": e.key, "value": e.value, "unit": e.unit, "level": e.level, "available": e.available
        })).collect::<Vec<_>>(),
        "fromStatus": s.try_get::<Option<String>, _>("status").ok().flatten(),
    });

    let id_new = Uuid::new_v4();
    let created_by: Option<Uuid> = claims.sub.parse::<Uuid>().ok();
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_blacklists
            (id, tenant_id, supplier_id, supplier_no, supplier_name, reason_category, severity,
             reason, effective_from, effective_to, status, evidence, created_by, created_at, updated_at)
        VALUES ($1, $2::uuid, $3::uuid, $4, $5, $6, $7, $8, now(), $9::date, 'active', $10, $11, now(), now())
        "#
    ))
    .bind(id_new)
    .bind(tenant)
    .bind(supplier)
    .bind(s.try_get::<Option<String>, _>("supplier_no").ok().flatten())
    .bind(s.try_get::<Option<String>, _>("name").ok().flatten())
    .bind(category)
    .bind(severity)
    .bind(reason)
    .bind(effective_to)
    .bind(snapshot)
    .bind(created_by)
    .execute(&mut *scope)
    .await
    {
        return ApiResponse::from(TopemsError::internal("insert blacklist", e));
    }

    // 供应商落到停用，让列表页一眼能看出来；恢复走解除
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.suppliers SET status = 'inactive', updated_at = now()
         WHERE id = $1::uuid AND COALESCE(status, '') <> 'inactive'"
    ))
    .bind(supplier)
    .execute(&mut *scope)
    .await
    {
        return ApiResponse::from(TopemsError::internal("update supplier status", e));
    }

    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        CreateResult {
            id: id_new.to_string(),
            supplier_id: supplier.to_string(),
            severity: severity.to_string(),
            effective_to: effective_to.map(|d| d.to_string()),
        },
        "已加入黑名单",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier:write"])),
    path = "/suppliers/{id}/blacklist/{record_id}/release",
    params(("id" = String, Path, description = "供应商 id"), ("record_id" = String, Path, description = "黑名单记录 id")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "解除黑名单"),
        (status = 400, description = "参数校验失败"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier-lifecycle"
)]
pub async fn release_entry(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path((id, record_id)): Path<(String, String)>,
    body: Option<Json<ReleaseRequest>>,
) -> ApiResponse<ReleaseResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 supplier_blacklist 作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        return e.0;
    }
    if let Err(e) = require_tenant_bind(&claims) {
        return e.0;
    }
    let supplier = match resolve_supplier(&mut *scope, &id).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(e),
    };
    let record = match Uuid::parse_str(record_id.trim()) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed("拉黑记录 id 不合法".into()));
        }
    };

    let req = body.map(|b| b.0).unwrap_or(ReleaseRequest {
        reason: None,
        owner: None,
    });
    let owner = req
        .owner
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("");
    if owner.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed("请填写解除人".into()));
    }

    let cur = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT status, severity FROM scm.supplier_blacklists
         WHERE id = $1::uuid AND supplier_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(record)
    .bind(supplier)
    .fetch_optional(&mut *scope)
    .await
    {
        Ok(Some(r)) => r,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("拉黑记录不存在".into()));
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load record", e)),
    };
    let status: String = cur.try_get("status").unwrap_or_default();
    if status != "active" {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "这条记录已是 {} 状态，不用重复解除",
            status
        )));
    }

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_blacklists
        SET status = 'released', released_at = now(), released_by = $2,
            release_reason = $3, updated_at = now()
        WHERE id = $1::uuid
        "#
    ))
    .bind(record)
    .bind(owner)
    .bind(
        req.reason
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty()),
    )
    .execute(&mut *scope)
    .await
    {
        return ApiResponse::from(TopemsError::internal("release blacklist", e));
    }

    let remaining = match sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*)::bigint AS c FROM scm.supplier_blacklists
         WHERE supplier_id = $1::uuid AND deleted_at IS NULL AND status = 'active'"
    ))
    .bind(supplier)
    .fetch_one(&mut *scope)
    .await
    {
        Ok(r) => r.try_get::<i64, _>("c").unwrap_or(0),
        Err(e) => return ApiResponse::from(TopemsError::internal("count remaining", e)),
    };

    let frozen = count_one(
        &mut *scope,
        r#"
        SELECT COUNT(*)::bigint AS c, 0::float8 AS amount
        FROM scm.supplier_freeze_records
        WHERE supplier_id = $1::uuid AND deleted_at IS NULL AND status = 'frozen'
        "#,
        supplier,
    )
    .await
    .0;

    let target = release_target_status(remaining, frozen > 0);
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.suppliers SET status = $2, updated_at = now() WHERE id = $1::uuid"
    ))
    .bind(supplier)
    .bind(target)
    .execute(&mut *scope)
    .await
    {
        return ApiResponse::from(TopemsError::internal("restore supplier status", e));
    }

    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        ReleaseResult {
            id: record.to_string(),
            supplier_status: target.to_string(),
            remaining_active: remaining,
        },
        "已解除拉黑",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn severity_and_category_mapping() {
        assert_eq!(normalize_severity(Some("HARD")), "hard");
        assert_eq!(normalize_severity(Some("soft")), "soft");
        assert_eq!(normalize_severity(None), "soft");
        assert_eq!(normalize_category(Some("Quality")), "quality");
        assert_eq!(normalize_category(Some("fraud")), "fraud");
        assert_eq!(normalize_category(Some("whatever")), "other");
    }

    #[test]
    fn blocking_rules() {
        let today = d("2026-12-01");
        assert!(is_blocking("hard", None, today));
        assert!(is_blocking("hard", Some(d("2026-01-01")), today));
        assert!(is_blocking("soft", None, today));
        assert!(is_blocking("soft", Some(d("2026-12-01")), today));
        assert!(!is_blocking("soft", Some(d("2026-11-30")), today));
    }

    #[test]
    fn review_window() {
        let today = d("2026-12-01");
        assert!(!needs_review("hard", Some(d("2026-12-10")), today));
        assert!(needs_review("soft", Some(d("2026-12-20")), today));
        assert!(needs_review("soft", Some(d("2026-12-01")), today));
        assert!(!needs_review("soft", Some(d("2027-03-01")), today));
        assert!(!needs_review("soft", None, today));
    }

    #[test]
    fn release_restore() {
        assert_eq!(release_target_status(0, false), "active");
        assert_eq!(release_target_status(1, false), "inactive");
        assert_eq!(release_target_status(0, true), "inactive");
    }
}
