//! 整改周报（T185）。
//!
//! 前面几批都在解决「看得见」：总览给分数、趋势给方向。到了周会现场，
//! 主管要的是能直接念出来的一段话——本周新挂了多少、闭环多少、升级几次、
//! 催了几批、谁在收尾。这一步把这些按自然周切好。
//!
//! T193 起纪要末尾追加「兑现与复发」两行：只有条数的周报说服力不够，
//! 主管真正要念的是按期率和「哪类问题又犯了」。

use std::collections::HashMap;

use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use super::ApiState;
use crate::modules::po_health_commitment::{late_days, on_time_rate};
use crate::modules::po_health_recurrence::{flag_label, normalize_flags};
use crate::modules::po_health_supplier_scorecard::{load_scores, WATCH_SCORE};
use crate::shared::permission::{check_scm_code, require_tenant_bind};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/health-weekly-report", get(report))
}

#[derive(Debug, Deserialize)]
pub struct ReportQuery {
    pub weeks: Option<i64>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WeekRow {
    pub start: String,
    pub end: String,
    pub new_actions: i64,
    pub closed_actions: i64,
    /// 新增 - 闭环，正数是缺口在扩大。
    pub net: i64,
    pub escalated: i64,
    pub reminded_batches: i64,
    /// 闭环最多的责任人，逗号分隔（最多 3 位）。
    pub top_owners: String,
    /// 当周最后一条健康度快照分数；没有则为 null。
    pub score: Option<i32>,
    pub note: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyReport {
    pub weeks: i64,
    pub rows: Vec<WeekRow>,
    /// 可直接粘进周会纪要的纯文本。
    pub digest: String,
    /// 兑现概况（T193）：按期率只算已闭环且有承诺日的单。
    pub commitment_rate: Option<f64>,
    pub commitment_on_time: i64,
    pub commitment_late: i64,
    pub commitment_open_overdue: i64,
    pub avg_late_days: Option<f64>,
    /// 复发结论（T193）：销号过、现在又在办的命中项。
    pub recurring_count: i64,
    pub recurring_labels: String,
    /// 会议待办执行（T195）：完成率与按期完成率。
    pub followup_open: i64,
    pub followup_overdue: i64,
    pub followup_done: i64,
    pub followup_on_time_rate: Option<f64>,
    /// 供应商回执（T199）：响应率与超时未回条数。
    pub receipt_total: i64,
    pub receipt_pending: i64,
    pub receipt_stale: i64,
    pub receipt_rate: f64,
    pub receipt_avg_hours: Option<f64>,
    /// 回执超时升级（T201）：已升级条数、待确认、升级覆盖率。
    pub receipt_escalated: i64,
    pub receipt_escalation_pending: i64,
    pub receipt_escalation_rate: Option<f64>,
    /// 供应商考核整改（T207）：低分家数、整改总量与本周期进出。
    pub supplier_low_count: i64,
    pub supplier_actions_total: i64,
    pub supplier_actions_new: i64,
    pub supplier_actions_closed: i64,
    pub supplier_actions_overdue: i64,
    pub supplier_relapses: i64,
    /// T210：本周期内的复评定级变化。
    pub supplier_reviews_keep: i64,
    pub supplier_reviews_downgrade: i64,
    pub supplier_reviews_backup: i64,
    /// T211：已到期未复评的定级数。
    pub supplier_reviews_expired: i64,
    /// T222：已到期待复评中最久的逾期天数（无则 null）。
    pub supplier_reviews_expired_max_days: Option<i64>,
    /// T223：逾期最久的那家供应商名（无则 null）。
    pub supplier_reviews_expired_worst: Option<String>,
}

#[must_use]
pub fn net_note(new_actions: i64, closed_actions: i64) -> &'static str {
    let net = new_actions - closed_actions;
    if net > 0 {
        "缺口扩大"
    } else if net < 0 {
        "在收口"
    } else {
        "进出持平"
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-weekly-report",
    operation_id = "scm_po_health_weekly_report",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn report(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<ReportQuery>,
) -> ApiResponse<WeeklyReport> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let weeks = q.weeks.unwrap_or(4).clamp(1, 12);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        WITH weeks AS (
            SELECT date_trunc('week', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date)::date
                   - (i * 7) AS start_date
            FROM generate_series(0, $2::integer - 1) AS i
        ),
        a AS (
            SELECT date_trunc('week', created_at AT TIME ZONE 'Asia/Shanghai')::date AS wk,
                   COUNT(*)::bigint AS cnt
            FROM scm.po_health_actions
            WHERE tenant_id = $1::uuid AND deleted_at IS NULL
            GROUP BY 1
        ),
        c AS (
            SELECT date_trunc('week', updated_at AT TIME ZONE 'Asia/Shanghai')::date AS wk,
                   COUNT(*)::bigint AS cnt
            FROM scm.po_health_actions
            WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND status = 'closed'
            GROUP BY 1
        ),
        e AS (
            SELECT date_trunc('week', created_at AT TIME ZONE 'Asia/Shanghai')::date AS wk,
                   COUNT(*)::bigint AS cnt
            FROM scm.po_health_escalation_notices
            WHERE tenant_id = $1::uuid
            GROUP BY 1
        ),
        r AS (
            SELECT date_trunc('week', created_at AT TIME ZONE 'Asia/Shanghai')::date AS wk,
                   COUNT(DISTINCT batch_no)::bigint AS cnt
            FROM scm.po_health_reminders
            WHERE tenant_id = $1::uuid
            GROUP BY 1
        )
        SELECT to_char(w.start_date, 'MM-DD') AS start,
               to_char(w.start_date + 6, 'MM-DD') AS end,
               to_char(w.start_date, 'YYYY-MM-DD') AS wk_start,
               to_char(w.start_date + 6, 'YYYY-MM-DD') AS wk_end,
               COALESCE(a.cnt, 0)::bigint AS new_actions,
               COALESCE(c.cnt, 0)::bigint AS closed_actions,
               COALESCE(e.cnt, 0)::bigint AS escalated,
               COALESCE(r.cnt, 0)::bigint AS reminded
        FROM weeks w
        LEFT JOIN a ON a.wk = w.start_date
        LEFT JOIN c ON c.wk = w.start_date
        LEFT JOIN e ON e.wk = w.start_date
        LEFT JOIN r ON r.wk = w.start_date
        ORDER BY w.start_date ASC
        "#
    ))
    .bind(tenant)
    .bind(i32::try_from(weeks).unwrap_or(4));

    let rows = match sql.fetch_all(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("整改周报汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改周报汇总失败", e));
        }
    };

    let owner_sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT to_char(date_trunc('week', updated_at AT TIME ZONE 'Asia/Shanghai')::date,
                       'YYYY-MM-DD') AS wk,
               COALESCE(owner_name, '') AS owner_name,
               COUNT(*)::bigint AS cnt
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid
          AND deleted_at IS NULL
          AND status = 'closed'
          AND owner_name IS NOT NULL
          AND updated_at >= date_trunc('week', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date)::date
                           - (($2::integer - 1) * 7)
        GROUP BY 1, 2
        ORDER BY 1 ASC, cnt DESC
        "#
    ))
    .bind(tenant)
    .bind(i32::try_from(weeks).unwrap_or(4));

    let owners = match owner_sql.fetch_all(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("整改周报责任人汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改周报责任人汇总失败", e));
        }
    };

    let score_sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT to_char(snapshot_date, 'YYYY-MM-DD') AS day, score
        FROM scm.po_health_snapshots
        WHERE tenant_id = $1::uuid
          AND snapshot_date >= date_trunc('week', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date)::date
                              - (($2::integer - 1) * 7)
        ORDER BY snapshot_date ASC
        "#
    ))
    .bind(tenant)
    .bind(i32::try_from(weeks).unwrap_or(4));

    let scores = match score_sql.fetch_all(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("整改周报分数汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改周报分数汇总失败", e));
        }
    };

    let summary_res = load_commitment_summary(&mut **txn, tenant).await;
    let followup_res = load_followup_summary(&mut **txn, tenant, today_week_end()).await;
    let receipt_res = load_receipt_summary(&mut **txn, tenant, today_week_end()).await;
    let esc_res = load_escalation_summary(&mut **txn, tenant, today_week_end()).await;
    let supplier_res = load_supplier_summary(&mut **txn, tenant, weeks).await;

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let followup = match followup_res {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("整改周报待办汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改周报待办汇总失败", e));
        }
    };
    let summary = match summary_res {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("整改周报兑现汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改周报兑现汇总失败", e));
        }
    };
    let escalation = match esc_res {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("整改周报回执升级汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改周报回执升级汇总失败", e));
        }
    };
    let supplier = match supplier_res {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("整改周报供应商考核汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改周报供应商考核汇总失败", e));
        }
    };
    let receipt = match receipt_res {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("整改周报回执汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改周报回执汇总失败", e));
        }
    };

    let mut owner_map: HashMap<String, Vec<String>> = HashMap::new();
    for row in &owners {
        let wk: String = row.try_get("wk").unwrap_or_default();
        let name: String = row.try_get("owner_name").unwrap_or_default();
        let cnt: i64 = row.try_get("cnt").unwrap_or(0);
        owner_map
            .entry(wk)
            .or_default()
            .push(format!("{name}({cnt})"));
    }

    let mut rows_out = Vec::with_capacity(rows.len());
    for row in &rows {
        let start: String = row.try_get("start").unwrap_or_default();
        let end: String = row.try_get("end").unwrap_or_default();
        let new_actions: i64 = row.try_get("new_actions").unwrap_or(0);
        let closed_actions: i64 = row.try_get("closed_actions").unwrap_or(0);
        let escalated: i64 = row.try_get("escalated").unwrap_or(0);
        let reminded: i64 = row.try_get("reminded").unwrap_or(0);
        let net = new_actions - closed_actions;
        let wk_start: String = row.try_get("wk_start").unwrap_or_default();
        let wk_end: String = row.try_get("wk_end").unwrap_or_default();
        let top = owner_map
            .get(&wk_start)
            .map(|v| v.iter().take(3).cloned().collect::<Vec<_>>().join("、"))
            .unwrap_or_default();
        let score = scores
            .iter()
            .filter_map(|s| {
                let day: String = s.try_get("day").unwrap_or_default();
                let val: i32 = s.try_get("score").unwrap_or(0);
                if day.as_str() <= wk_end.as_str() {
                    Some(val)
                } else {
                    None
                }
            })
            .last();
        let note = net_note(new_actions, closed_actions).to_string();
        rows_out.push(WeekRow {
            start,
            end,
            new_actions,
            closed_actions,
            net,
            escalated,
            reminded_batches: reminded,
            top_owners: top,
            score,
            note,
        });
    }

    let digest = build_digest(
        &rows_out,
        &summary,
        &followup,
        &receipt,
        &escalation,
        &supplier,
    );
    ApiResponse::success(
        WeeklyReport {
            weeks,
            rows: rows_out,
            digest,
            commitment_rate: summary.rate(),
            commitment_on_time: summary.on_time,
            commitment_late: summary.late,
            commitment_open_overdue: summary.open_overdue,
            avg_late_days: summary.avg_late(),
            recurring_count: summary.recurring_count,
            recurring_labels: summary.recurring_labels.join("、"),
            followup_open: followup.open,
            followup_overdue: followup.overdue,
            followup_done: followup.done,
            followup_on_time_rate: followup.on_time_rate(),
            receipt_total: receipt.total,
            receipt_pending: receipt.pending,
            receipt_stale: receipt.stale,
            receipt_rate: receipt.rate(),
            receipt_avg_hours: receipt.avg_hours(),
            receipt_escalated: escalation.total,
            receipt_escalation_pending: escalation.pending,
            receipt_escalation_rate: escalation.rate(&receipt),
            supplier_low_count: supplier.low_count,
            supplier_actions_total: supplier.total,
            supplier_actions_new: supplier.new_in_window,
            supplier_actions_closed: supplier.closed_in_window,
            supplier_actions_overdue: supplier.open_overdue,
            supplier_relapses: supplier.relapses,
            supplier_reviews_keep: supplier.reviews_keep,
            supplier_reviews_downgrade: supplier.reviews_downgrade,
            supplier_reviews_backup: supplier.reviews_backup,
            supplier_reviews_expired: supplier.reviews_expired,
            supplier_reviews_expired_max_days: supplier.reviews_expired_max_days,
            supplier_reviews_expired_worst: supplier.reviews_expired_worst,
        },
        "ok",
    )
}

/// 周报末尾「兑现与复发」两段的原料。
#[derive(Debug, Default)]
struct CommitSummary {
    promised: i64,
    on_time: i64,
    late: i64,
    open_overdue: i64,
    late_days_sum: i64,
    recurring_count: i64,
    recurring_labels: Vec<String>,
}

impl CommitSummary {
    fn rate(&self) -> Option<f64> {
        on_time_rate(
            u32::try_from(self.on_time).unwrap_or(0),
            u32::try_from(self.late).unwrap_or(0),
        )
    }

    // 理由（clippy::cast_*，2026-12-05）：本函数只把计数器/金额转 f64 算比率与百分比，值域远小于 2^53，精度损失与符号翻转不可能发生；crate 级 deny 下按「函数级 allow + 理由」口径放行。
    #[allow(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )]
    fn avg_late(&self) -> Option<f64> {
        if self.late == 0 {
            return None;
        }
        Some((self.late_days_sum as f64 / self.late as f64 * 10.0).round() / 10.0)
    }
}

/// 现势兑现与复发：口径与 T191/T192 两个看板一致，避免周报和页面打架。
async fn load_commitment_summary(
    txn: &mut sqlx::PgConnection,
    tenant: uuid::Uuid,
) -> Result<CommitSummary, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT status,
               due_date,
               CASE WHEN status = 'closed'
                    THEN (updated_at AT TIME ZONE 'Asia/Shanghai')::date
               END AS closed_on,
               COALESCE(flags, '') AS flags
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut *txn)
    .await?;

    let today = (chrono::Utc::now() + chrono::Duration::hours(8)).date_naive();
    let mut s = CommitSummary::default();
    let mut closed_tokens: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut open_tokens: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();

    for r in &rows {
        let status: String = r.try_get("status").unwrap_or_default();
        let due: Option<chrono::NaiveDate> = r.try_get("due_date").ok().flatten();
        let closed: Option<chrono::NaiveDate> = r.try_get("closed_on").ok().flatten();
        let flags: String = r.try_get("flags").unwrap_or_default();
        let closed_here = status == "closed";

        if due.is_some() {
            s.promised += 1;
        }
        if let Some(d) = due {
            if closed_here {
                match closed {
                    Some(c) if late_days(&d, &c) > 0 => {
                        s.late += 1;
                        s.late_days_sum += late_days(&d, &c);
                    }
                    _ => s.on_time += 1,
                }
            } else if d < today {
                s.open_overdue += 1;
            }
        }

        for f in normalize_flags(&flags) {
            if closed_here {
                closed_tokens.insert(f);
            } else {
                open_tokens.insert(f);
            }
        }
    }

    for f in &closed_tokens {
        if open_tokens.contains(f) {
            s.recurring_count += 1;
            if s.recurring_labels.len() < 5 {
                s.recurring_labels.push(flag_label(f).to_string());
            }
        }
    }
    Ok(s)
}

/// 供应商考核整改（T207）：考核→整改→闭环在周报里的进出一行话。
#[derive(Debug, Default)]
struct SupplierSummary {
    low_count: i64,
    total: i64,
    new_in_window: i64,
    closed_in_window: i64,
    open_overdue: i64,
    relapses: i64,
    reviews_keep: i64,
    reviews_downgrade: i64,
    reviews_backup: i64,
    reviews_expired: i64,
    reviews_expired_max_days: Option<i64>,
    reviews_expired_worst: Option<String>,
}

async fn load_supplier_summary(
    txn: &mut sqlx::PgConnection,
    tenant: uuid::Uuid,
    weeks: i64,
) -> Result<SupplierSummary, sqlx::Error> {
    let scores = load_scores(txn, tenant).await?;
    let low = scores.iter().filter(|s| s.score < WATCH_SCORE);
    let mut s = SupplierSummary {
        low_count: i64::try_from(low.clone().count()).unwrap_or(0),
        total: i64::try_from(scores.iter().map(|x| x.actions_total).sum::<i64>()).unwrap_or(0),
        relapses: i64::try_from(
            scores
                .iter()
                .filter(|x| x.score < WATCH_SCORE && x.actions_closed > 0)
                .count(),
        )
        .unwrap_or(0),
        ..SupplierSummary::default()
    };

    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*) FILTER (
                WHERE created_at >= date_trunc('week', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date)::date
                                  - (($2::integer - 1) * 7)
            ) AS new_n,
            COUNT(*) FILTER (
                WHERE status = 'closed'
                  AND updated_at >= date_trunc('week', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date)::date
                                    - (($2::integer - 1) * 7)
            ) AS closed_n,
            COUNT(*) FILTER (
                WHERE status <> 'closed' AND due_date IS NOT NULL
                  AND due_date < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date
            ) AS overdue_n,
            COUNT(*) AS total_n
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid
          AND flags = 'supplier_scorecard'
          AND deleted_at IS NULL
        "#
    ))
    .bind(tenant)
    .bind(i32::try_from(weeks).unwrap_or(4))
    .fetch_one(&mut *txn)
    .await?;

    s.new_in_window = row.try_get("new_n").unwrap_or(0);
    s.closed_in_window = row.try_get("closed_n").unwrap_or(0);
    s.open_overdue = row.try_get("overdue_n").unwrap_or(0);
    s.total = row.try_get("total_n").unwrap_or(0);

    let review_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*) FILTER (WHERE verdict = 'keep') AS keep_n,
            COUNT(*) FILTER (WHERE verdict = 'downgrade') AS down_n,
            COUNT(*) FILTER (WHERE verdict = 'backup') AS backup_n,
            COUNT(*) FILTER (WHERE expired_at IS NOT NULL) AS expired_n
        FROM scm.po_health_supplier_reviews
        WHERE tenant_id = $1::uuid
          AND created_at >= date_trunc('week', (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date)::date
                            - (($2::integer - 1) * 7)
        "#
    ))
    .bind(tenant)
    .bind(i32::try_from(weeks).unwrap_or(4))
    .fetch_one(&mut *txn)
    .await?;
    s.reviews_keep = review_row.try_get("keep_n").unwrap_or(0);
    s.reviews_downgrade = review_row.try_get("down_n").unwrap_or(0);
    s.reviews_backup = review_row.try_get("backup_n").unwrap_or(0);
    s.reviews_expired = review_row.try_get("expired_n").unwrap_or(0);

    // T222：按供应商只取最新定级，算最久逾期天数，供周报纪要点名排序。
    let overdue_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        WITH latest AS (
            SELECT DISTINCT ON (supplier_name) supplier_name, valid_until
            FROM scm.po_health_supplier_reviews
            WHERE tenant_id = $1::uuid
            ORDER BY supplier_name, created_at DESC
        ), expired AS (
            SELECT supplier_name, valid_until
            FROM latest
            WHERE valid_until IS NOT NULL
              AND valid_until < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date
        )
        SELECT MAX((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date - valid_until)::bigint AS max_days,
               (SELECT supplier_name FROM expired ORDER BY valid_until ASC LIMIT 1) AS worst_name
        FROM expired
        "#
    ))
    .bind(tenant)
    .fetch_one(&mut *txn)
    .await?;
    s.reviews_expired_max_days = overdue_row.try_get("max_days").ok().flatten();
    s.reviews_expired_worst = overdue_row.try_get("worst_name").ok().flatten();
    Ok(s)
}

/// 会议待办执行情况（T195）。
#[derive(Debug, Default)]
struct FollowupSummary {
    open: i64,
    overdue: i64,
    done: i64,
    done_on_time: i64,
    done_late: i64,
}

impl FollowupSummary {
    fn on_time_rate(&self) -> Option<f64> {
        on_time_rate(
            u32::try_from(self.done_on_time).unwrap_or(0),
            u32::try_from(self.done_late).unwrap_or(0),
        )
    }
}

fn today_week_end() -> chrono::NaiveDate {
    (chrono::Utc::now() + chrono::Duration::hours(8)).date_naive()
}

async fn load_followup_summary(
    txn: &mut sqlx::PgConnection,
    tenant: uuid::Uuid,
    today: chrono::NaiveDate,
) -> Result<FollowupSummary, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*) FILTER (WHERE status = 'open') AS open_n,
            COUNT(*) FILTER (WHERE status = 'open' AND due_date < $2::date) AS overdue_n,
            COUNT(*) FILTER (WHERE status = 'done') AS done_n,
            COUNT(*) FILTER (
                WHERE status = 'done' AND done_at IS NOT NULL AND due_date IS NOT NULL
                  AND (done_at AT TIME ZONE 'Asia/Shanghai')::date <= due_date
            ) AS on_time_n,
            COUNT(*) FILTER (
                WHERE status = 'done' AND done_at IS NOT NULL AND due_date IS NOT NULL
                  AND (done_at AT TIME ZONE 'Asia/Shanghai')::date > due_date
            ) AS late_n
        FROM scm.po_health_followups
        WHERE tenant_id = $1::uuid
        "#
    ))
    .bind(tenant)
    .bind(today)
    .fetch_one(&mut *txn)
    .await?;

    Ok(FollowupSummary {
        open: row.try_get("open_n").unwrap_or(0),
        overdue: row.try_get("overdue_n").unwrap_or(0),
        done: row.try_get("done_n").unwrap_or(0),
        done_on_time: row.try_get("on_time_n").unwrap_or(0),
        done_late: row.try_get("late_n").unwrap_or(0),
    })
}

#[derive(Debug, Default)]
struct ReceiptSummary {
    total: i64,
    pending: i64,
    responded: i64,
    stale: i64,
    hours_sum: f64,
    hours_n: i64,
}

impl ReceiptSummary {
    fn rate(&self) -> f64 {
        super::po_health_supplier_receipt::response_rate(
            u32::try_from(self.responded).unwrap_or(0),
            u32::try_from(self.total).unwrap_or(0),
        )
    }

    fn avg_hours(&self) -> Option<f64> {
        if self.hours_n == 0 {
            return None;
        }
        // 小时数按天计，量级远小于 u32::MAX；显式 u32→f64 转换避免 as 强转
        // （crate 级 deny clippy::as_conversions），溢出按 0 兜底不影响展示。
        let n = f64::from(u32::try_from(self.hours_n).unwrap_or(0));
        Some((self.hours_sum / n * 10.0).round() / 10.0)
    }
}

async fn load_receipt_summary(
    txn: &mut sqlx::PgConnection,
    tenant: uuid::Uuid,
    today: chrono::NaiveDate,
) -> Result<ReceiptSummary, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*) AS total_n,
            COUNT(*) FILTER (WHERE status = 'pending') AS pending_n,
            COUNT(*) FILTER (WHERE status = 'responded') AS responded_n,
            COUNT(*) FILTER (
                WHERE status = 'pending' AND sent_day <= $2::date - 3
            ) AS stale_n,
            COALESCE(SUM(
                CASE WHEN responded_at IS NOT NULL AND sent_at IS NOT NULL
                     THEN EXTRACT(EPOCH FROM (responded_at - sent_at)) / 3600.0
                END
            ), 0)::float8 AS hours_sum,
            COUNT(*) FILTER (
                WHERE responded_at IS NOT NULL AND sent_at IS NOT NULL
            ) AS hours_n
        FROM scm.po_health_supplier_receipts
        WHERE tenant_id = $1::uuid
        "#
    ))
    .bind(tenant)
    .bind(today)
    .fetch_one(&mut *txn)
    .await?;

    Ok(ReceiptSummary {
        total: row.try_get("total_n").unwrap_or(0),
        pending: row.try_get("pending_n").unwrap_or(0),
        responded: row.try_get("responded_n").unwrap_or(0),
        stale: row.try_get("stale_n").unwrap_or(0),
        hours_sum: row.try_get("hours_sum").unwrap_or(0.0),
        hours_n: row.try_get("hours_n").unwrap_or(0),
    })
}

/// 回执超时升级（T201）：升级台账与超时回执的覆盖情况。
#[derive(Debug, Default)]
struct EscalationSummary {
    total: i64,
    pending: i64,
    acked: i64,
    /// 当前仍超时未回、且已有升级记录的回执条数（覆盖率的分子）。
    covered: i64,
}

impl EscalationSummary {
    /// 升级覆盖率 = 已升级条数 / 超时未回条数；没有超时回执时为 None。
    // 理由（clippy::cast_*，2026-12-06）：本函数只把计数器转 f64 算覆盖率，值域远小于 2^53，精度损失不可能发生；crate 级 deny 下按「函数级 allow + 理由」口径放行。
    #[allow(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )]
    fn rate(&self, receipt: &ReceiptSummary) -> Option<f64> {
        if receipt.stale == 0 {
            return None;
        }
        // 计数为回执条数，量级远小于 u32::MAX；显式转换避免 as 强转（crate 级 deny）。
        let covered = f64::from(u32::try_from(self.covered).unwrap_or(0));
        let stale = f64::from(u32::try_from(receipt.stale).unwrap_or(1));
        let r = covered / stale * 100.0;
        Some((r * 10.0).round() / 10.0)
    }

    fn note(&self) -> String {
        let mut line = format!("回执升级：已升级 {} 条", self.total);
        if self.total > 0 {
            line.push_str(&format!(
                "（待确认 {} / 已确认 {}）",
                self.pending, self.acked
            ));
        }
        line
    }
}

async fn load_escalation_summary(
    txn: &mut sqlx::PgConnection,
    tenant: uuid::Uuid,
    today: chrono::NaiveDate,
) -> Result<EscalationSummary, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT
            COUNT(*) AS total_n,
            COUNT(*) FILTER (WHERE e.status = 'sent') AS pending_n,
            COUNT(*) FILTER (WHERE e.status = 'acked') AS acked_n,
            COUNT(DISTINCT e.receipt_id) FILTER (
                WHERE r.status = 'pending' AND r.sent_day <= $2::date - 3
            ) AS covered_n
        FROM scm.po_health_receipt_escalations e
        LEFT JOIN scm.po_health_supplier_receipts r
               ON r.tenant_id = e.tenant_id AND r.id = e.receipt_id
        WHERE e.tenant_id = $1::uuid
        "#
    ))
    .bind(tenant)
    .bind(today)
    .fetch_one(&mut *txn)
    .await?;

    Ok(EscalationSummary {
        total: row.try_get("total_n").unwrap_or(0),
        pending: row.try_get("pending_n").unwrap_or(0),
        acked: row.try_get("acked_n").unwrap_or(0),
        covered: row.try_get("covered_n").unwrap_or(0),
    })
}

fn build_digest(
    rows: &[WeekRow],
    s: &CommitSummary,
    f: &FollowupSummary,
    r: &ReceiptSummary,
    e: &EscalationSummary,
    sup: &SupplierSummary,
) -> String {
    if rows.is_empty() {
        return "本周暂无整改数据".to_string();
    }
    let mut lines = String::from("整改周报\n");
    for r in rows {
        lines.push_str(&format!(
            "· {}~{}：新挂 {} 张、闭环 {} 张（{} {}），升级 {} 次，催办 {} 批{}\n",
            r.start,
            r.end,
            r.new_actions,
            r.closed_actions,
            r.net,
            r.note,
            r.escalated,
            r.reminded_batches,
            r.score
                .map_or(String::new(), |s| format!("，周末 {} 分", s))
        ));
    }
    if let Some(last) = rows.last() {
        if !last.top_owners.is_empty() {
            lines.push_str(&format!("本周收尾主力：{}\n", last.top_owners));
        }
    }
    if s.promised == 0 {
        lines.push_str("兑现：暂无登记承诺日的整改动作，先补承诺日期。\n");
    } else {
        let mut line = format!(
            "兑现：承诺 {} 条，按期 {} / 超期 {}",
            s.promised, s.on_time, s.late
        );
        if let Some(r) = s.rate() {
            line.push_str(&format!("，按期率 {r:.1}%"));
        }
        if let Some(d) = s.avg_late() {
            line.push_str(&format!("，平均延误 {d:.1} 天"));
        }
        if s.open_overdue > 0 {
            line.push_str(&format!("；在办已过承诺日 {} 条", s.open_overdue));
        }
        line.push('\n');
        lines.push_str(&line);
    }
    if s.recurring_count > 0 {
        lines.push_str(&format!(
            "复发：{} 类问题销号后又在办——{}；退单不是根治。\n",
            s.recurring_count,
            s.recurring_labels.join("、")
        ));
    } else {
        lines.push_str("复发：未发现同类问题再次出现。\n");
    }
    if f.open + f.done == 0 {
        lines.push_str("待办：暂无会议待办。\n");
    } else {
        let mut line = format!("待办：未完成 {} 条", f.open);
        if f.overdue > 0 {
            line.push_str(&format!("（逾期 {}）", f.overdue));
        }
        line.push_str(&format!("，累计完成 {} 条", f.done));
        if let Some(r) = f.on_time_rate() {
            line.push_str(&format!("，按期完成 {r:.1}%"));
        }
        line.push('\n');
        lines.push_str(&line);
    }
    if r.total == 0 {
        lines.push_str("回执：暂无对供应商发起的回执。\n");
    } else {
        let mut line = format!(
            "回执：发起 {} 条，待响应 {}（超时 {}），响应率 {:.1}%",
            r.total,
            r.pending,
            r.stale,
            r.rate()
        );
        if let Some(h) = r.avg_hours() {
            line.push_str(&format!("，平均首次响应 {h:.1} 小时"));
        }
        line.push('\n');
        lines.push_str(&line);
    }
    if r.stale == 0 {
        lines.push_str("回执升级：暂无超时未回的回执。\n");
    } else {
        let mut line = e.note();
        if let Some(rate) = e.rate(r) {
            line.push_str(&format!("，超时回执升级覆盖率 {rate:.1}%"));
        }
        if e.pending > 0 {
            line.push_str("；待主管确认");
        }
        line.push('\n');
        lines.push_str(&line);
    }
    if sup.low_count == 0 && sup.total == 0 {
        lines.push_str("供应商考核：暂无低分供应商，也没有落过整改。\n");
    } else {
        let mut line = format!(
            "供应商考核：{} 家仍低于考核线，整改累计 {} 条，周期内新落 {} / 闭环 {}",
            sup.low_count, sup.total, sup.new_in_window, sup.closed_in_window
        );
        if sup.open_overdue > 0 {
            line.push_str(&format!("，超期未闭环 {} 条", sup.open_overdue));
        }
        if sup.relapses > 0 {
            line.push_str(&format!("；{} 家销号后再次低于线", sup.relapses));
        }
        line.push('\n');
        lines.push_str(&line);
    }
    if sup.reviews_keep + sup.reviews_downgrade + sup.reviews_backup > 0 {
        let mut line = format!(
            "本期定级：维持 {} / 降级观察 {} / 引入备选 {}",
            sup.reviews_keep, sup.reviews_downgrade, sup.reviews_backup
        );
        if sup.reviews_expired > 0 {
            match sup.reviews_expired_max_days {
                Some(d) if d > 0 => match sup.reviews_expired_worst.as_deref() {
                    Some(w) => line.push_str(&format!(
                        "（{} 家已到期待复评，最久：{} 逾期 {} 天）",
                        sup.reviews_expired, w, d
                    )),
                    None => line.push_str(&format!(
                        "（{} 家已到期待复评，最久已逾期 {} 天）",
                        sup.reviews_expired, d
                    )),
                },
                _ => line.push_str(&format!("（{} 家已到期待复评）", sup.reviews_expired)),
            }
        }
        line.push_str("。\n");
        lines.push_str(&line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn net_note_reads_gap() {
        assert_eq!(net_note(3, 1), "缺口扩大");
        assert_eq!(net_note(1, 3), "在收口");
        assert_eq!(net_note(2, 2), "进出持平");
    }

    #[test]
    fn digest_mentions_each_week() {
        let rows = vec![WeekRow {
            start: "11-24".into(),
            end: "11-30".into(),
            new_actions: 2,
            closed_actions: 5,
            net: -3,
            escalated: 1,
            reminded_batches: 2,
            top_owners: "张伟(4)".into(),
            score: Some(38),
            note: "在收口".into(),
        }];
        let summary = CommitSummary {
            promised: 4,
            on_time: 2,
            late: 1,
            open_overdue: 1,
            late_days_sum: 6,
            recurring_count: 2,
            recurring_labels: vec!["无请购".into(), "无合同".into()],
        };
        let text = build_digest(
            &rows,
            &summary,
            &FollowupSummary {
                open: 2,
                overdue: 1,
                done: 3,
                done_on_time: 2,
                done_late: 1,
            },
            &ReceiptSummary {
                total: 3,
                pending: 1,
                responded: 2,
                stale: 1,
                hours_sum: 4.5,
                hours_n: 2,
            },
            &EscalationSummary {
                total: 1,
                pending: 0,
                acked: 1,
                covered: 1,
            },
            &SupplierSummary {
                low_count: 1,
                total: 2,
                new_in_window: 1,
                closed_in_window: 1,
                open_overdue: 0,
                relapses: 1,
                reviews_keep: 0,
                reviews_downgrade: 1,
                reviews_backup: 0,
                reviews_expired: 1,
                reviews_expired_max_days: Some(3),
                reviews_expired_worst: Some("西门子电机".into()),
            },
        );
        assert!(text.contains("11-24~11-30"));
        assert!(text.contains("周末 38 分"));
        assert!(text.contains("张伟(4)"));
        assert!(text.contains("（1 家已到期待复评，最久：西门子电机 逾期 3 天）"));
        assert!(text.contains("按期率 66.7%，平均延误 6.0 天"));
        assert!(text.contains("在办已过承诺日 1 条"));
        assert!(text.contains("2 类问题销号后又在办——无请购、无合同"));
        assert!(text.contains("待办：未完成 2 条（逾期 1），累计完成 3 条，按期完成 66.7%"));
        assert!(text
            .contains("回执：发起 3 条，待响应 1（超时 1），响应率 66.7%，平均首次响应 2.3 小时"));
        assert!(text
            .contains("回执升级：已升级 1 条（待确认 0 / 已确认 1），超时回执升级覆盖率 100.0%"));
        assert!(text.contains("供应商考核：1 家仍低于考核线，整改累计 2 条，周期内新落 1 / 闭环 1；1 家销号后再次低于线"));
    }

    #[test]
    fn digest_without_promise_says_so() {
        let rows = vec![WeekRow {
            start: "11-24".into(),
            end: "11-30".into(),
            new_actions: 0,
            closed_actions: 0,
            net: 0,
            escalated: 0,
            reminded_batches: 0,
            top_owners: String::new(),
            score: None,
            note: "进出持平".into(),
        }];
        let text = build_digest(
            &rows,
            &CommitSummary::default(),
            &FollowupSummary::default(),
            &ReceiptSummary::default(),
            &EscalationSummary::default(),
            &SupplierSummary::default(),
        );
        assert!(text.contains("暂无登记承诺日"));
        assert!(text.contains("未发现同类问题"));
        assert!(text.contains("待办：暂无会议待办"));
        assert!(text.contains("回执：暂无对供应商发起的回执"));
        assert!(text.contains("回执升级：暂无超时未回的回执"));
    }
}
