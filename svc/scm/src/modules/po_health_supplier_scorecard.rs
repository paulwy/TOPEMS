//! 供应商响应时效考核（T204）+ 低分一键整改（T205）。
//!
//! 回执台账只能看到单条回执是否超时，看不出「哪家供应商整体拖」。
//! 这里按供应商聚合回执响应数据，给出均响应时长、超时率、升级命中率与考核分，
//! 并可把低于考核线的供应商一键落到整改动作里。

use axum::{
    extract::{Extension, Json, Query, State},
    routing::{get, post},
    Router,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

/// 考核基准响应时长（小时），低于它不扣分。
pub const BASE_RESPOND_HOURS: i32 = 24;
/// 超时率每 10% 扣的分。
pub const PENALTY_OVERDUE_RATE: i32 = 3;
/// 升级命中率每 10% 扣的分。
pub const PENALTY_ESCALATION_RATE: i32 = 2;
/// 均响应时长每超基准 6 小时扣 1 分，最多扣 40。
pub const PENALTY_HOURS_CAP: i32 = 40;
/// 低于该分数进入「需整改」。
pub const WATCH_SCORE: i32 = 70;
/// 一键整改的到期天数。
pub const ACTION_DUE_DAYS: i64 = 7;
/// 复评待办的到期天数（T208）。
pub const RELAPSE_DUE_DAYS: i64 = 7;

/// 复评定级状态（T209）。
pub const REVIEW_STATUS_NONE: &str = "none";
pub const REVIEW_STATUS_REVIEWING: &str = "reviewing";
pub const REVIEW_STATUS_DECIDED: &str = "decided";

/// 定级有效期天数（T211）：降级观察最需要定期复核，备选给较长窗口，维持居中。
#[must_use]
pub fn review_valid_days(verdict: &str) -> i32 {
    match verdict {
        "downgrade" => 30,
        "backup" => 180,
        _ => 90,
    }
}

#[must_use]
pub fn verdict_label(verdict: &str) -> String {
    match verdict {
        "keep" => "维持合作",
        "downgrade" => "降级观察",
        "backup" => "引入备选",
        other => other,
    }
    .to_string()
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-orders/health-supplier-receipts/supplier-scorecard",
            get(scorecard),
        )
        .route(
            "/purchase-orders/health-supplier-receipts/supplier-scorecard/to-actions",
            post(to_actions),
        )
        .route(
            "/purchase-orders/health-supplier-receipts/supplier-scorecard/relapses/to-followups",
            post(relapse_followups),
        )
        .route(
            "/purchase-orders/health-supplier-receipts/supplier-scorecard/reviews",
            post(review).get(review_history),
        )
}

/// 考核分：均响应时长 + 超时率 + 升级命中率三项扣分，扣完不回血。
#[must_use]
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub fn score_of(avg_hours: f64, overdue_rate: f64, escalation_rate: f64) -> i32 {
    let hours_penalty = if avg_hours.is_finite() && avg_hours > f64::from(BASE_RESPOND_HOURS) {
        (((avg_hours - f64::from(BASE_RESPOND_HOURS)) / 6.0) as i32).min(PENALTY_HOURS_CAP)
    } else {
        0
    };
    let rate_penalty = if overdue_rate.is_finite() && overdue_rate > 0.0 {
        ((overdue_rate * 100.0 / 10.0) as i32) * PENALTY_OVERDUE_RATE
    } else {
        0
    } + if escalation_rate.is_finite() && escalation_rate > 0.0 {
        ((escalation_rate * 100.0 / 10.0) as i32) * PENALTY_ESCALATION_RATE
    } else {
        0
    };
    (100 - hours_penalty - rate_penalty).clamp(0, 100)
}

#[must_use]
pub fn grade_of(score: i32) -> &'static str {
    if score >= 85 {
        "healthy"
    } else if score >= WATCH_SCORE {
        "watch"
    } else {
        "alert"
    }
}

#[derive(Debug, Serialize, sqlx::FromRow, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SupplierScore {
    pub supplier_name: String,
    pub requests: i64,
    pub responded: i64,
    pub pending: i64,
    pub overdue: i64,
    pub escalated: i64,
    pub avg_respond_hours: f64,
    pub overdue_rate: f64,
    pub escalation_rate: f64,
    pub score: i32,
    pub grade: String,
    /// 该供应商已被落下的整改动作（T206）：总数 / 未闭环 / 已闭环。
    pub actions_total: i64,
    pub actions_open: i64,
    pub actions_closed: i64,
    /// T209：复评定级状态与最近一次结论。
    pub review_status: String,
    pub review_verdict: Option<String>,
    pub review_verdict_label: Option<String>,
    pub reviewed_on: Option<NaiveDate>,
    /// T211：有效期截至与剩余天数（到期后负数为已过期）。
    pub review_valid_until: Option<String>,
    pub review_days_left: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scorecard {
    pub suppliers: Vec<SupplierScore>,
    pub total_suppliers: i64,
    pub avg_respond_hours: f64,
    pub below_threshold: i64,
    pub hint: String,
    pub basis: String,
}

/// 按供应商 id 取最近一次复评结论（T210，下单校验用）。
pub(crate) async fn latest_verdict_for_supplier(
    conn: &mut sqlx::PgConnection,
    tenant: Uuid,
    supplier_id: Uuid,
) -> Result<Option<String>, sqlx::Error> {
    let row = sqlx::query(
        r#"
        SELECT r.verdict
        FROM scm.po_health_supplier_reviews r
        JOIN scm.suppliers s ON s.name = r.supplier_name AND s.deleted_at IS NULL
        WHERE r.tenant_id = $1::uuid AND s.id = $2::uuid
        ORDER BY r.created_at DESC
        LIMIT 1
        "#,
    )
    .bind(tenant)
    .bind(supplier_id)
    .fetch_optional(&mut *conn)
    .await?;
    Ok(row.and_then(|r| r.try_get::<String, _>("verdict").ok()))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPayload {
    pub supplier_name: String,
    pub verdict: String,
    pub note: Option<String>,
    /// T211：可覆盖默认有效期（天）。
    pub valid_days: Option<i32>,
}

/// 到期定级巡检（T211）：到期未处理的定级标记 expired_at，并生成复评待办。
/// 由考核榜读取时懒执行，保证“打开页面就看到该复评的人”。
pub(crate) async fn expire_reviews(
    conn: &mut sqlx::PgConnection,
    tenant: Uuid,
) -> Result<i64, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        UPDATE scm.po_health_supplier_reviews
        SET expired_at = now()
        WHERE tenant_id = $1::uuid
          AND expired_at IS NULL
          AND valid_until IS NOT NULL
          AND valid_until < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date
        RETURNING supplier_name, verdict, score, valid_until::text AS valid_until
        "#,
    )
    .bind(tenant)
    .fetch_all(&mut *conn)
    .await?;

    let existing = sqlx::query(
        r#"
        SELECT title FROM scm.po_health_followups
        WHERE tenant_id = $1::uuid AND status = 'open'
        "#,
    )
    .bind(tenant)
    .fetch_all(&mut *conn)
    .await?;
    let titles: std::collections::BTreeSet<String> = existing
        .iter()
        .filter_map(|r| r.try_get::<String, _>("title").ok())
        .collect();

    let mut created = 0_i64;
    for row in &rows {
        let name: String = row.try_get("supplier_name").unwrap_or_default();
        let verdict: String = row.try_get("verdict").unwrap_or_default();
        let score: i32 = row.try_get("score").unwrap_or(0);
        let until: Option<String> = row.try_get("valid_until").ok();
        let title = format!("供应商定级到期复评：{name}");
        if titles.contains(&title) {
            continue;
        }
        let note = format!(
            "[定级到期] {name} 的「{}」定级已于 {} 到期（当时 {} 分），请复评并重新定级。",
            verdict_label(&verdict),
            until.unwrap_or_default(),
            score
        );
        sqlx::query(
            r#"
            INSERT INTO scm.po_health_followups
                (tenant_id, title, owner_name, po_no, due_date, note, status, created_by)
            VALUES ($1::uuid, $2, '采购负责人', NULL,
                    (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date + $3::int,
                    $4, 'open', NULL)
            "#,
        )
        .bind(tenant)
        .bind(&title)
        .bind(RELAPSE_DUE_DAYS)
        .bind(&note)
        .execute(&mut *conn)
        .await?;
        created += 1;
    }
    Ok(created)
}

/// T212：到期前预警窗口（天）。
pub const REVIEW_WARN_DAYS: i32 = 14;

/// T212：到期前预警。对 14 天内到期且尚未预警的定级，落 warned_at 并生成
/// 「供应商定级即将到期：{名称}」待办（3 天内到期），避免到期当天才被动整改。
pub(crate) async fn warn_upcoming_reviews(
    conn: &mut sqlx::PgConnection,
    tenant: Uuid,
) -> Result<i64, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        UPDATE scm.po_health_supplier_reviews
        SET warned_at = now()
        WHERE tenant_id = $1::uuid
          AND warned_at IS NULL
          AND expired_at IS NULL
          AND valid_until IS NOT NULL
          AND valid_until >= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date
          AND valid_until <= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date + $2::int
        RETURNING supplier_name, verdict, score, valid_until::text AS valid_until,
                  (valid_until - (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date) AS days_left
        "#,
    )
    .bind(tenant)
    .bind(REVIEW_WARN_DAYS)
    .fetch_all(&mut *conn)
    .await?;

    let existing = sqlx::query(
        r#"
        SELECT title FROM scm.po_health_followups
        WHERE tenant_id = $1::uuid AND status = 'open'
        "#,
    )
    .bind(tenant)
    .fetch_all(&mut *conn)
    .await?;
    let titles: std::collections::BTreeSet<String> = existing
        .iter()
        .filter_map(|r| r.try_get::<String, _>("title").ok())
        .collect();

    let mut created = 0_i64;
    for row in &rows {
        let name: String = row.try_get("supplier_name").unwrap_or_default();
        let verdict: String = row.try_get("verdict").unwrap_or_default();
        let score: i32 = row.try_get("score").unwrap_or(0);
        let until: Option<String> = row.try_get("valid_until").ok();
        let days_left: i32 = row.try_get("days_left").unwrap_or(0);
        let title = format!("供应商定级即将到期：{name}");
        if titles.contains(&title) {
            continue;
        }
        let note = format!(
            "[定级预警] {name} 的「{}」定级还有 {} 天到期（{}，当时 {} 分），请提前复评并重新定级。",
            verdict_label(&verdict),
            days_left,
            until.unwrap_or_default(),
            score
        );
        sqlx::query(
            r#"
            INSERT INTO scm.po_health_followups
                (tenant_id, title, owner_name, po_no, due_date, note, status, created_by)
            VALUES ($1::uuid, $2, '采购负责人', NULL,
                    (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date + 3,
                    $3, 'open', NULL)
            "#,
        )
        .bind(tenant)
        .bind(&title)
        .bind(&note)
        .execute(&mut *conn)
        .await?;
        created += 1;
    }
    Ok(created)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewResult {
    pub supplier_name: String,
    pub verdict: String,
    pub verdict_label: String,
    /// T213：本次定级自动销号的复评待办数。
    pub closed_followups: i64,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelapseFollowupResult {
    pub created: i64,
    pub skipped: i64,
    pub suppliers: i64,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToActionResult {
    pub created: i64,
    pub skipped: i64,
    pub suppliers: i64,
    pub message: String,
}

fn build_hint(totals: i64, below: i64, worst: Option<&SupplierScore>) -> String {
    if totals == 0 {
        return "还没有回执数据，先发几条供应商回执再考核。".to_string();
    }
    if let Some(w) = worst {
        if w.score < WATCH_SCORE {
            if w.responded == 0 {
                if w.actions_open > 0 {
                    return format!(
                        "{below}/{totals} 家供应商低于考核线，最差是{}（{} 分，{} 条待回，{} 条整改未闭环）。",
                        w.supplier_name, w.score, w.pending, w.actions_open
                    );
                }
                return format!(
                    "{below}/{totals} 家供应商低于考核线，最差是{}（{} 分，{} 条待回）。",
                    w.supplier_name, w.score, w.pending
                );
            }
            if w.actions_open > 0 {
                return format!(
                    "{below}/{totals} 家供应商低于考核线，最差是{}（{} 分，均 {:.1} 小时，还有 {} 条整改未闭环）。",
                    w.supplier_name, w.score, w.avg_respond_hours, w.actions_open
                );
            }
            return format!(
                "{below}/{totals} 家供应商低于考核线，最差是{}（{} 分，均 {:.1} 小时）。",
                w.supplier_name, w.score, w.avg_respond_hours
            );
        }
    }
    format!("{totals} 家供应商响应都在考核线以上，保持当前节奏。")
}

#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub(crate) async fn load_scores(
    conn: &mut sqlx::PgConnection,
    tenant: Uuid,
) -> Result<Vec<SupplierScore>, sqlx::Error> {
    let rows = sqlx::query(
        r#"
        WITH r AS (
            SELECT COALESCE(supplier_name, '(未命名供应商)') AS supplier_name,
                   COUNT(*)::bigint AS requests,
                   COUNT(*) FILTER (WHERE responded_at IS NOT NULL)::bigint AS responded,
                   COUNT(*) FILTER (WHERE responded_at IS NULL)::bigint AS pending,
                   COUNT(*) FILTER (
                       WHERE responded_at IS NULL
                         AND sent_day <= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date - 3
                   )::bigint AS overdue,
                   COALESCE(AVG(EXTRACT(EPOCH FROM (responded_at - sent_at)) / 3600.0), 0)::float8 AS avg_hours
            FROM scm.po_health_supplier_receipts
            WHERE tenant_id = $1::uuid
            GROUP BY 1
        ),
        e AS (
            SELECT COALESCE(supplier_name, '(未命名供应商)') AS supplier_name,
                   COUNT(DISTINCT receipt_id)::bigint AS escalated
            FROM scm.po_health_receipt_escalations
            WHERE tenant_id = $1::uuid
            GROUP BY 1
        ),
        a AS (
            SELECT COALESCE(supplier_name, '(未命名供应商)') AS supplier_name,
                   COUNT(*)::bigint AS total,
                   COUNT(*) FILTER (WHERE status <> 'closed')::bigint AS open,
                   COUNT(*) FILTER (WHERE status = 'closed')::bigint AS closed
            FROM scm.po_health_actions
            WHERE tenant_id = $1::uuid AND flags = 'supplier_scorecard' AND deleted_at IS NULL
            GROUP BY 1
        ),
        rv AS (
            SELECT DISTINCT ON (supplier_name)
                   supplier_name, verdict,
                   (created_at AT TIME ZONE 'Asia/Shanghai')::date AS reviewed_on,
                   valid_until,
                   (valid_until - (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date) AS days_left
            FROM scm.po_health_supplier_reviews
            WHERE tenant_id = $1::uuid
            ORDER BY supplier_name, created_at DESC
        )
        SELECT r.supplier_name, r.requests, r.responded, r.pending, r.overdue,
               COALESCE(e.escalated, 0)::bigint AS escalated, r.avg_hours,
               COALESCE(a.total, 0)::bigint AS actions_total,
               COALESCE(a.open, 0)::bigint AS actions_open,
               COALESCE(a.closed, 0)::bigint AS actions_closed,
               rv.verdict AS review_verdict,
               rv.reviewed_on AS reviewed_on,
               rv.valid_until::text AS review_valid_until,
               rv.days_left::bigint AS review_days_left
        FROM r
        LEFT JOIN e ON e.supplier_name = r.supplier_name
        LEFT JOIN a ON a.supplier_name = r.supplier_name
        LEFT JOIN rv ON rv.supplier_name = r.supplier_name
        ORDER BY r.avg_hours DESC, r.requests DESC
        "#,
    )
    .bind(tenant)
    .fetch_all(&mut *conn)
    .await?;

    let mut suppliers = Vec::with_capacity(rows.len());
    for row in rows {
        let requests: i64 = row.get("requests");
        let responded: i64 = row.get("responded");
        let pending: i64 = row.get("pending");
        let overdue: i64 = row.get("overdue");
        let escalated: i64 = row.get("escalated");
        let avg_hours: f64 = row.get("avg_hours");
        let actions_total: i64 = row.get("actions_total");
        let review_verdict: Option<String> = row.get("review_verdict");
        let reviewed_on: Option<NaiveDate> = row.get("reviewed_on");
        let review_valid_until: Option<String> = row.get("review_valid_until");
        let review_days_left: Option<i64> = row.get("review_days_left");
        let actions_open: i64 = row.get("actions_open");
        let actions_closed: i64 = row.get("actions_closed");
        let overdue_rate = if requests > 0 {
            overdue as f64 / requests as f64
        } else {
            0.0
        };
        let escalation_rate = if requests > 0 {
            escalated as f64 / requests as f64
        } else {
            0.0
        };
        let score = score_of(avg_hours, overdue_rate, escalation_rate);
        suppliers.push(SupplierScore {
            supplier_name: row.get("supplier_name"),
            requests,
            responded,
            pending,
            overdue,
            escalated,
            avg_respond_hours: (avg_hours * 10.0).round() / 10.0,
            overdue_rate: (overdue_rate * 1000.0).round() / 10.0,
            escalation_rate: (escalation_rate * 1000.0).round() / 10.0,
            score,
            grade: grade_of(score).to_string(),
            actions_total,
            actions_open,
            actions_closed,
            review_status: if review_verdict.is_some() && review_days_left.is_some_and(|d| d >= 0) {
                REVIEW_STATUS_DECIDED.to_string()
            } else if score < WATCH_SCORE && actions_closed > 0 {
                REVIEW_STATUS_REVIEWING.to_string()
            } else {
                REVIEW_STATUS_NONE.to_string()
            },
            review_verdict_label: review_verdict.as_deref().map(verdict_label),
            review_verdict,
            reviewed_on,
            review_valid_until,
            review_days_left,
        });
    }
    Ok(suppliers)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-supplier-receipts/supplier-scorecard",
    operation_id = "scm_po_health_supplier_scorecard",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub(crate) async fn scorecard(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Scorecard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    if let Err(e) = expire_reviews(&mut **txn, tenant).await {
        tracing::error!("定级到期巡检失败: {}", e);
    }
    if let Err(e) = warn_upcoming_reviews(&mut **txn, tenant).await {
        tracing::error!("定级到期预警失败: {}", e);
    }

    let suppliers = match load_scores(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            return ApiResponse::from(topems_shared_core::TopemsError::internal(
                "读取供应商考核数据失败",
                e,
            ));
        }
    };

    let total_suppliers = i64::try_from(suppliers.len()).unwrap_or(0);
    let below_threshold =
        i64::try_from(suppliers.iter().filter(|s| s.score < WATCH_SCORE).count()).unwrap_or(0);
    let avg_respond_hours = if suppliers.is_empty() {
        0.0
    } else {
        let sum: f64 = suppliers.iter().map(|s| s.avg_respond_hours).sum();
        (sum / suppliers.len() as f64 * 10.0).round() / 10.0
    };
    let worst = suppliers.iter().min_by_key(|s| s.score);
    let hint = build_hint(total_suppliers, below_threshold, worst);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::warn!("供应商评分看板读事务提交失败: {}", e);
        }
    }
    ApiResponse::success(
        Scorecard {
            suppliers,
            total_suppliers,
            avg_respond_hours,
            below_threshold,
            hint,
            basis: format!(
                "基准 {BASE_RESPOND_HOURS} 小时；超时率每 10% 扣 {PENALTY_OVERDUE_RATE} 分；升级命中率每 10% 扣 {PENALTY_ESCALATION_RATE} 分；低于 {WATCH_SCORE} 分需整改。"
            ),
        },
        "ok",
    )
}

/// 低分供应商一键落整改（T205）：对低于考核线的供应商，按「仍有超时未回」的 PO
/// 各开一条整改动作，已存在未闭环动作的 PO 跳过，保证可重复点。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/health-supplier-receipts/supplier-scorecard/to-actions",
    operation_id = "scm_po_health_supplier_scorecard_to_actions",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn to_actions(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ToActionResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let operator = Uuid::parse_str(&claims.sub).ok();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let scores = match load_scores(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            return ApiResponse::from(topems_shared_core::TopemsError::internal(
                "读取供应商考核数据失败",
                e,
            ));
        }
    };
    let low: Vec<SupplierScore> = scores
        .into_iter()
        .filter(|s| s.score < WATCH_SCORE)
        .collect();
    let low_count = i64::try_from(low.len()).unwrap_or(0);

    let mut created = 0_i64;
    let mut skipped = 0_i64;
    for s in &low {
        let pos = sqlx::query(
            r#"
            SELECT DISTINCT po_no
            FROM scm.po_health_supplier_receipts
            WHERE tenant_id = $1::uuid AND COALESCE(supplier_name, '(未命名供应商)') = $2
              AND responded_at IS NULL
              AND sent_day <= (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date - 3
            "#,
        )
        .bind(tenant)
        .bind(&s.supplier_name)
        .fetch_all(&mut **txn)
        .await;
        let pos = match pos {
            Ok(v) => v,
            Err(e) => {
                return ApiResponse::from(topems_shared_core::TopemsError::internal(
                    "读取超时 PO 失败",
                    e,
                ));
            }
        };
        for row in pos {
            let po_no: String = row.get("po_no");
            let exists = sqlx::query_scalar::<_, bool>(
                r#"
                SELECT EXISTS (
                    SELECT 1 FROM scm.po_health_actions
                    WHERE tenant_id = $1::uuid AND po_no = $2 AND deleted_at IS NULL
                      AND status <> 'closed'
                )
                "#,
            )
            .bind(tenant)
            .bind(&po_no)
            .fetch_one(&mut **txn)
            .await;
            match exists {
                Ok(true) => {
                    skipped += 1;
                    continue;
                }
                Ok(false) => {}
                Err(e) => {
                    return ApiResponse::from(topems_shared_core::TopemsError::internal(
                        "检查既有整改动作失败",
                        e,
                    ));
                }
            }
            let note = format!(
                "[供应商考核] {} 考核 {} 分：均响应 {:.1} 小时、超时率 {:.1}%、升级命中 {:.1}%。请补交回执并约定响应时限。",
                s.supplier_name, s.score, s.avg_respond_hours, s.overdue_rate, s.escalation_rate
            );
            let ins = sqlx::query(
                r#"
                INSERT INTO scm.po_health_actions
                    (tenant_id, po_no, supplier_name, risk_score, flags, status,
                     owner_name, due_date, note, created_by, updated_by)
                VALUES ($1::uuid, $2, $3, $4, 'supplier_scorecard', 'open',
                        NULL, (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date + $5::int,
                        $6, $7, $7)
                "#,
            )
            .bind(tenant)
            .bind(&po_no)
            .bind(&s.supplier_name)
            .bind(100 - s.score)
            .bind(ACTION_DUE_DAYS)
            .bind(&note)
            .bind(operator)
            .execute(&mut **txn)
            .await;
            match ins {
                Ok(_) => created += 1,
                Err(e) => {
                    return ApiResponse::from(topems_shared_core::TopemsError::internal(
                        "写入整改动作失败",
                        e,
                    ));
                }
            }
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("供应商动作待办生成事务提交失败: {}", e);
            return ApiResponse::from(topems_shared_core::TopemsError::internal(
                "供应商动作待办生成事务提交失败",
                e,
            ));
        }
    }
    let message = if low_count == 0 {
        "没有低于考核线的供应商，无需生成整改。".to_string()
    } else if created == 0 {
        format!("{low_count} 家低分供应商的 PO 都已有未闭环整改动作，跳过 {skipped} 条。")
    } else {
        format!(
            "已为 {low_count} 家低分供应商生成 {created} 条整改动作（跳过已有未闭环 {skipped} 条），到期日 {ACTION_DUE_DAYS} 天后。"
        )
    };
    ApiResponse::success(
        ToActionResult {
            created,
            skipped,
            suppliers: low_count,
            message,
        },
        "ok",
    )
}

/// 供应商复发一键复评（T208）：对「已经整改销号、现在又低于考核线」的供应商，
/// 各生成一条复评待办（指派采购负责人、限期 7 天），同名未完成待办不重复生成。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/health-supplier-receipts/supplier-scorecard/relapses/to-followups",
    operation_id = "scm_po_health_supplier_scorecard_relapse_followups",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn relapse_followups(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<RelapseFollowupResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let operator = Uuid::parse_str(&claims.sub).ok();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let scores = match load_scores(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            return ApiResponse::from(topems_shared_core::TopemsError::internal(
                "读取供应商考核数据失败",
                e,
            ));
        }
    };
    let relapses: Vec<SupplierScore> = scores
        .into_iter()
        .filter(|s| s.score < WATCH_SCORE && s.actions_closed > 0)
        .collect();
    let supplier_count = i64::try_from(relapses.len()).unwrap_or(0);

    let existing = sqlx::query(
        r#"
        SELECT title FROM scm.po_health_followups
        WHERE tenant_id = $1::uuid AND status = 'open'
        "#,
    )
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    let existing_titles: std::collections::BTreeSet<String> = match existing {
        Ok(rows) => rows
            .iter()
            .filter_map(|r| r.try_get::<String, _>("title").ok())
            .collect(),
        Err(e) => {
            return ApiResponse::from(topems_shared_core::TopemsError::internal(
                "读取现有待办失败",
                e,
            ));
        }
    };

    let mut created = 0_i64;
    let mut skipped = 0_i64;
    for s in &relapses {
        let title = format!("供应商复评：{}（{} 分）", s.supplier_name, s.score);
        if existing_titles.contains(&title) {
            skipped += 1;
            continue;
        }
        let note = format!(
            "[供应商复发] {} 已因低分整改销号 {} 条，现又跌回 {} 分：均响应 {:.1} 小时、超时率 {:.1}%、升级命中 {:.1}%。请复评并约定新的响应时限，必要时调整配额或引入备选供应商。",
            s.supplier_name, s.actions_closed, s.score, s.avg_respond_hours, s.overdue_rate, s.escalation_rate
        );
        let ins = sqlx::query(
            r#"
            INSERT INTO scm.po_health_followups
                (tenant_id, title, owner_name, po_no, due_date, note, status, created_by)
            VALUES ($1::uuid, $2, '采购负责人', NULL,
                    (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date + $3::int,
                    $4, 'open', $5::uuid)
            "#,
        )
        .bind(tenant)
        .bind(&title)
        .bind(RELAPSE_DUE_DAYS)
        .bind(&note)
        .bind(operator)
        .execute(&mut **txn)
        .await;
        match ins {
            Ok(_) => created += 1,
            Err(e) => {
                return ApiResponse::from(topems_shared_core::TopemsError::internal(
                    "写入复评待办失败",
                    e,
                ));
            }
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("复评待办生成事务提交失败: {}", e);
            return ApiResponse::from(topems_shared_core::TopemsError::internal(
                "复评待办生成事务提交失败",
                e,
            ));
        }
    }
    let message = if supplier_count == 0 {
        "没有销号后再次低于考核线的供应商，无需复评。".to_string()
    } else if created == 0 {
        format!("{supplier_count} 家复发供应商都已有未完成复评待办，跳过 {skipped} 条。")
    } else {
        format!(
            "已为 {supplier_count} 家复发供应商生成 {created} 条复评待办（指派采购负责人，{RELAPSE_DUE_DAYS} 天内完成），跳过 {skipped} 条。"
        )
    };
    ApiResponse::success(
        RelapseFollowupResult {
            created,
            skipped,
            suppliers: supplier_count,
            message,
        },
        "ok",
    )
}

/// 复评定级（T209）：登记一家供应商的复评结论，考核榜随即显示「已定级」。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = ReviewPayload,
    path = "/purchase-orders/health-supplier-receipts/supplier-scorecard/reviews",
    operation_id = "scm_po_health_supplier_scorecard_review",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn review(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<ReviewPayload>,
) -> ApiResponse<ReviewResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let name = payload.supplier_name.trim();
    if name.is_empty() {
        return ApiResponse::bad_request("供应商名称不能为空");
    }
    if !matches!(payload.verdict.as_str(), "keep" | "downgrade" | "backup") {
        return ApiResponse::bad_request("定级只能是 keep / downgrade / backup");
    }
    let days = payload
        .valid_days
        .filter(|d| (1..=365).contains(d))
        .unwrap_or_else(|| review_valid_days(&payload.verdict));
    let operator = Uuid::parse_str(&claims.sub).ok();
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let scores = match load_scores(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            return ApiResponse::from(topems_shared_core::TopemsError::internal(
                "读取供应商考核数据失败",
                e,
            ));
        }
    };
    let Some(score) = scores
        .iter()
        .find(|s| s.supplier_name == name)
        .map(|s| s.score)
    else {
        return ApiResponse::bad_request("该供应商不在考核榜里，先核对名称");
    };

    let ins = sqlx::query(
        r#"
        INSERT INTO scm.po_health_supplier_reviews
            (tenant_id, supplier_name, score, verdict, note, created_by, valid_days, valid_until)
        VALUES ($1::uuid, $2, $3, $4, $5, $6::uuid, $7,
                (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date + $7::int)
        "#,
    )
    .bind(tenant)
    .bind(name)
    .bind(score)
    .bind(&payload.verdict)
    .bind(&payload.note)
    .bind(operator)
    .bind(days)
    .execute(&mut **txn)
    .await;
    if let Err(e) = ins {
        return ApiResponse::from(topems_shared_core::TopemsError::internal(
            "写入复评结论失败",
            e,
        ));
    }

    // T213：定级即销号——把该供应商还挂着的「定级到期复评 / 定级即将到期」待办一并闭环，
    // 避免采购负责人重新定级后还要手工去待办里点完成。
    let closed = sqlx::query(
        r#"
        UPDATE scm.po_health_followups
        SET status = 'done',
            done_at = now(),
            done_by = $2::uuid,
            done_name = $3,
            done_note = $4
        WHERE tenant_id = $1::uuid
          AND status = 'open'
          AND title IN ($5, $6)
        "#,
    )
    .bind(tenant)
    .bind(operator)
    .bind(&claims.username)
    .bind(format!(
        "已复评定级：{}，有效期 {} 天",
        verdict_label(&payload.verdict),
        days
    ))
    .bind(format!("供应商定级到期复评：{name}"))
    .bind(format!("供应商定级即将到期：{name}"))
    .execute(&mut **txn)
    .await;
    let closed_n = match closed {
        Ok(r) => r.rows_affected().cast_signed(),
        Err(e) => {
            tracing::error!("定级后销号待办失败: {}", e);
            0
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("供应商定级事务提交失败: {}", e);
            return ApiResponse::from(topems_shared_core::TopemsError::internal(
                "供应商定级事务提交失败",
                e,
            ));
        }
    }
    let label = verdict_label(&payload.verdict);
    let mut message = format!("{name} 已定级为「{label}」（定级分 {score}，有效期 {days} 天）。");
    if closed_n > 0 {
        message.push_str(&format!("已同步关闭 {closed_n} 条定级待办。"));
    }
    ApiResponse::success(
        ReviewResult {
            supplier_name: name.to_string(),
            verdict: payload.verdict.clone(),
            verdict_label: label.clone(),
            closed_followups: closed_n,
            message,
        },
        "ok",
    )
}

#[derive(Debug, Deserialize)]
pub struct ReviewHistoryQuery {
    /// 只看某家供应商；不传则按时间倒序给全租户的定级记录。
    pub supplier: Option<String>,
    /// 返回条数，默认 10，范围 1..=50。
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewHistoryRow {
    pub supplier_name: String,
    pub score: i32,
    pub verdict: String,
    pub verdict_label: String,
    pub note: Option<String>,
    pub valid_days: i32,
    pub valid_until: Option<String>,
    /// valid / expiring / expired：有效、14 天内到期、已到期回收。
    pub state: String,
    pub days_left: Option<i32>,
    pub created_at: String,
}

/// 定级历史（T214）：把每次复评定级的结论、有效期与回收状态摊开，
/// 让「为什么这家现在不能下单」有据可查。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-supplier-receipts/supplier-scorecard/reviews",
    operation_id = "scm_po_health_supplier_scorecard_review_history",
    params(
        ("supplier" = Option<String>, Query, description = "供应商名称，留空查全部"),
        ("limit" = Option<i64>, Query, description = "条数，默认 10，1~50")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn review_history(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<ReviewHistoryQuery>,
) -> ApiResponse<Vec<ReviewHistoryRow>> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let limit = q.limit.unwrap_or(10).clamp(1, 50);
    let supplier = q
        .supplier
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let rows = sqlx::query(
        r#"
        SELECT supplier_name, score, verdict, note, valid_days,
               valid_until::text AS valid_until,
               (valid_until - (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date) AS days_left,
               expired_at IS NOT NULL AS expired,
               created_at::text AS created_at
        FROM scm.po_health_supplier_reviews
        WHERE tenant_id = $1::uuid
          AND ($2::text IS NULL OR supplier_name = $2::text)
        ORDER BY created_at DESC
        LIMIT $3
        "#,
    )
    .bind(tenant)
    .bind(supplier)
    .bind(limit)
    .fetch_all(&mut **txn)
    .await;

    let state = match rows {
        Ok(v) => v,
        Err(e) => {
            return ApiResponse::from(topems_shared_core::TopemsError::internal(
                "读取定级历史失败",
                e,
            ));
        }
    };
    let items: Vec<ReviewHistoryRow> = state
        .iter()
        .map(|r| {
            let verdict: String = r.try_get("verdict").unwrap_or_default();
            let expired: bool = r.try_get("expired").unwrap_or(false);
            let days_left: Option<i32> = r.try_get("days_left").ok();
            let st = if expired || days_left.is_some_and(|d| d < 0) {
                "expired"
            } else if days_left.is_some_and(|d| d <= REVIEW_WARN_DAYS) {
                "expiring"
            } else {
                "valid"
            };
            ReviewHistoryRow {
                supplier_name: r.try_get("supplier_name").unwrap_or_default(),
                score: r.try_get("score").unwrap_or(0),
                verdict_label: verdict_label(&verdict),
                verdict,
                note: r.try_get("note").ok(),
                valid_days: r.try_get("valid_days").unwrap_or(0),
                valid_until: r.try_get("valid_until").ok(),
                state: st.to_string(),
                days_left,
                created_at: r.try_get("created_at").unwrap_or_default(),
            }
        })
        .collect();

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::warn!("供应商复评历史读事务提交失败: {}", e);
        }
    }
    ApiResponse::success(items, "ok")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_boundaries() {
        assert_eq!(score_of(12.0, 0.0, 0.0), 100);
        assert_eq!(score_of(30.0, 0.0, 0.0), 99);
        assert_eq!(score_of(24.0, 0.5, 0.3), 79);
        assert_eq!(score_of(200.0, 1.0, 1.0), 21);
        assert_eq!(score_of(400.0, 1.0, 1.0), 10);
        assert_eq!(grade_of(100), "healthy");
        assert_eq!(grade_of(85), "healthy");
        assert_eq!(grade_of(70), "watch");
        assert_eq!(grade_of(69), "alert");
        assert_eq!(verdict_label("keep"), "维持合作");
        assert_eq!(verdict_label("downgrade"), "降级观察");
        assert_eq!(verdict_label("backup"), "引入备选");
        assert_eq!(review_valid_days("downgrade"), 30);
        assert_eq!(review_valid_days("backup"), 180);
        assert_eq!(review_valid_days("keep"), 90);
    }
}
