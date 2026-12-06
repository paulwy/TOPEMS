//! 整改健康度总览（T183）。
//!
//! T171–T182 把整改链路拆成了一串功能：登记处置、催办、闭环复核、逾期分级、
//! 升级、兜底、供应商汇总、SLA、催办回执。每个都能单独打开，但主管想知道
//! 「现在到底有多糟」时，得一个个点开数——这一步就是把这些数收成一张卡。
//!
//! 口径：
//! - 处置：未闭环张数、其中承诺日已过的张数；
//! - 升级：总次数、待确认、系统兜底自动升级；
//! - 催办：批次数、待回执、超 24 小时未回执；
//! - SLA：有超承诺日未闭环单的责任人数；
//! - 得分：100 分起扣（超期处置 -6/张、待确认升级 -3/次、自动升级 -2/次、
//!   超时未回执 -8/批、待回执 -2/批、掉队责任人 -5/人），下限 0；
//!   分档：≥85 健康、≥60 亚健康、其余预警。

use axum::{
    extract::{Extension, State},
    routing::get,
    Router,
};
use serde::Serialize;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/health-overview", get(overview))
}

/// 各项扣分权重。
pub const PENALTY_OVERDUE_ACTION: i32 = 6;
pub const PENALTY_PENDING_NOTICE: i32 = 3;
pub const PENALTY_AUTO_NOTICE: i32 = 2;
pub const PENALTY_OVERDUE_RECEIPT: i32 = 8;
pub const PENALTY_PENDING_RECEIPT: i32 = 2;
pub const PENALTY_BEHIND_OWNER: i32 = 5;
/// T203：升级已发出但仍无人确认（链路停在主管那一层）。
pub const PENALTY_PENDING_LEAD: i32 = 5;
/// T206：低分供应商落下的整改仍未闭环（每张扣 4 分，最多计 5 张）。
pub const PENALTY_SUPPLIER_ACTION: i32 = 4;
pub const SUPPLIER_ACTION_COUNTED_MAX: i64 = 5;
/// T216：供应商定级已到期仍未复评（每张扣 6 分，最多计 3 张）。
pub const PENALTY_REVIEW_EXPIRED: i32 = 6;
pub const REVIEW_EXPIRED_COUNTED_MAX: i64 = 3;

/// 健康分：扣分项都是「待处理」，处理完自然回血，不做滚动历史。
#[must_use]
pub fn score_of(
    overdue_actions: i64,
    pending_notices: i64,
    auto_notices: i64,
    overdue_receipts: i64,
    pending_receipts: i64,
    behind_owners: i64,
    pending_escalations: i64,
    open_supplier_actions: i64,
    expired_supplier_reviews: i64,
) -> i32 {
    let deduct = overdue_actions * i64::from(PENALTY_OVERDUE_ACTION)
        + pending_notices * i64::from(PENALTY_PENDING_NOTICE)
        + auto_notices * i64::from(PENALTY_AUTO_NOTICE)
        + overdue_receipts * i64::from(PENALTY_OVERDUE_RECEIPT)
        + pending_receipts * i64::from(PENALTY_PENDING_RECEIPT)
        + behind_owners * i64::from(PENALTY_BEHIND_OWNER)
        + pending_escalations * i64::from(PENALTY_PENDING_LEAD)
        + open_supplier_actions.min(SUPPLIER_ACTION_COUNTED_MAX)
            * i64::from(PENALTY_SUPPLIER_ACTION)
        + expired_supplier_reviews.min(REVIEW_EXPIRED_COUNTED_MAX)
            * i64::from(PENALTY_REVIEW_EXPIRED);
    let raw = 100_i64 - deduct;
    i32::try_from(raw.clamp(0, 100)).unwrap_or(0)
}

#[must_use]
pub fn grade_of(score: i32) -> &'static str {
    if score >= 85 {
        "healthy"
    } else if score >= 60 {
        "watch"
    } else {
        "alert"
    }
}

#[must_use]
pub fn grade_label(grade: &str) -> &'static str {
    match grade {
        "healthy" => "健康",
        "watch" => "亚健康",
        _ => "预警",
    }
}

/// 三条链路的原始计数，供健康度与趋势快照共用。
#[derive(Debug, Clone, Default)]
pub struct HealthCounts {
    pub actions_total: i64,
    pub actions_open: i64,
    pub actions_overdue: i64,
    pub behind_owners: i64,
    pub notices_total: i64,
    pub notices_pending: i64,
    pub notices_auto: i64,
    pub receipt_batches: i64,
    pub receipts_pending: i64,
    pub receipts_overdue: i64,
    /// 回执超时升级（T201）：台账总数与待确认数。
    pub receipt_escalations_total: i64,
    pub receipt_escalations_pending: i64,
    /// 低分供应商一键落下的整改（T206）：仍未闭环的张数。
    pub supplier_actions_open: i64,
    pub supplier_actions_total: i64,
    /// 供应商定级已到期仍未复评（T216）。
    pub supplier_reviews_expired: i64,
    /// 供应商定级 14 天内到期（T216）。
    pub supplier_reviews_expiring: i64,
    /// T225：已到期中最久的逾期天数与供应商名。
    pub supplier_reviews_expired_max_days: Option<i64>,
    pub supplier_reviews_expired_worst: Option<String>,
    /// T225：14 天内最近到期还剩的天数与供应商名。
    pub supplier_reviews_expiring_min_days: Option<i64>,
    pub supplier_reviews_expiring_worst: Option<String>,
}

impl HealthCounts {
    #[must_use]
    pub fn score(&self) -> i32 {
        score_of(
            self.actions_overdue,
            self.notices_pending,
            self.notices_auto,
            self.receipts_overdue,
            self.receipts_pending,
            self.behind_owners,
            self.receipt_escalations_pending,
            self.supplier_actions_open,
            self.supplier_reviews_expired,
        )
    }
}

/// 在已有 RLS 事务里汇总处置/升级/催办三张表。
pub async fn counts_of(
    conn: &mut sqlx::PgConnection,
    tenant: uuid::Uuid,
) -> Result<HealthCounts, sqlx::Error> {
    let actions = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS total,
               COUNT(*) FILTER (WHERE status <> 'closed')::bigint AS open,
               COUNT(*) FILTER (
                   WHERE status <> 'closed'
                     AND due_date IS NOT NULL
                     AND due_date < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date
               )::bigint AS overdue,
               COUNT(DISTINCT owner_name) FILTER (
                   WHERE status <> 'closed'
                     AND due_date IS NOT NULL
                     AND due_date < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date
               )::bigint AS behind_owners,
               COUNT(*) FILTER (
                   WHERE flags = 'supplier_scorecard' AND status <> 'closed'
               )::bigint AS supplier_open,
               COUNT(*) FILTER (WHERE flags = 'supplier_scorecard')::bigint AS supplier_total
        FROM scm.po_health_actions
        "#
    ))
    .bind(tenant)
    .fetch_one(&mut *conn)
    .await?;

    let notices = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS total,
               COUNT(*) FILTER (WHERE status = 'sent')::bigint AS pending,
               COUNT(*) FILTER (WHERE auto)::bigint AS auto
        FROM scm.po_health_escalation_notices
        "#
    ))
    .bind(tenant)
    .fetch_one(&mut *conn)
    .await?;

    let receipts = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        WITH reminder_batches AS (
            SELECT batch_no, MIN(created_at) AS sent_at
            FROM scm.po_health_reminders
            WHERE tenant_id = $1::uuid
            GROUP BY batch_no
        )
        SELECT COUNT(*)::bigint AS total,
               COUNT(*) FILTER (WHERE r.acked_at IS NULL)::bigint AS pending,
               COUNT(*) FILTER (
                   WHERE r.acked_at IS NULL
                     AND b.sent_at < CURRENT_TIMESTAMP - INTERVAL '24 hours'
               )::bigint AS overdue
        FROM reminder_batches b
        LEFT JOIN scm.po_health_reminder_receipts r
               ON r.tenant_id = $1::uuid AND r.batch_no = b.batch_no
        "#
    ))
    .bind(tenant)
    .fetch_one(&mut *conn)
    .await?;

    let reviews = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        WITH latest AS (
            SELECT DISTINCT ON (supplier_name) supplier_name, valid_until
            FROM scm.po_health_supplier_reviews
            WHERE tenant_id = $1::uuid
            ORDER BY supplier_name, created_at DESC
        ),
        dated AS (
            SELECT supplier_name, valid_until,
                   (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date AS today
            FROM latest
        ),
        expired AS (
            SELECT supplier_name, today - valid_until AS days
            FROM dated
            WHERE valid_until IS NOT NULL AND valid_until < today
        ),
        expiring AS (
            SELECT supplier_name, valid_until - today AS days
            FROM dated
            WHERE valid_until IS NOT NULL
              AND valid_until >= today
              AND valid_until <= today + 14
        )
        SELECT (SELECT COUNT(*)::bigint FROM expired) AS expired,
               (SELECT COUNT(*)::bigint FROM expiring) AS expiring,
               (SELECT MAX(days)::bigint FROM expired) AS expired_max_days,
               (SELECT supplier_name FROM expired ORDER BY days DESC LIMIT 1) AS expired_worst,
               (SELECT MIN(days)::bigint FROM expiring) AS expiring_min_days,
               (SELECT supplier_name FROM expiring ORDER BY days ASC LIMIT 1) AS expiring_worst
        "#
    ))
    .bind(tenant)
    .fetch_one(&mut *conn)
    .await?;

    let receipt_escalations = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::bigint AS total,
               COUNT(*) FILTER (WHERE status = 'sent')::bigint AS pending
        FROM scm.po_health_receipt_escalations
        WHERE tenant_id = $1::uuid
        "#
    ))
    .bind(tenant)
    .fetch_one(&mut *conn)
    .await?;

    Ok(HealthCounts {
        actions_total: actions.try_get("total").unwrap_or(0),
        actions_open: actions.try_get("open").unwrap_or(0),
        actions_overdue: actions.try_get("overdue").unwrap_or(0),
        behind_owners: actions.try_get("behind_owners").unwrap_or(0),
        supplier_actions_open: actions.try_get("supplier_open").unwrap_or(0),
        supplier_actions_total: actions.try_get("supplier_total").unwrap_or(0),
        supplier_reviews_expired: reviews.try_get("expired").unwrap_or(0),
        supplier_reviews_expiring: reviews.try_get("expiring").unwrap_or(0),
        supplier_reviews_expired_max_days: reviews.try_get("expired_max_days").ok().flatten(),
        supplier_reviews_expired_worst: reviews.try_get("expired_worst").ok().flatten(),
        supplier_reviews_expiring_min_days: reviews.try_get("expiring_min_days").ok().flatten(),
        supplier_reviews_expiring_worst: reviews.try_get("expiring_worst").ok().flatten(),
        notices_total: notices.try_get("total").unwrap_or(0),
        notices_pending: notices.try_get("pending").unwrap_or(0),
        notices_auto: notices.try_get("auto").unwrap_or(0),
        receipt_batches: receipts.try_get("total").unwrap_or(0),
        receipts_pending: receipts.try_get("pending").unwrap_or(0),
        receipts_overdue: receipts.try_get("overdue").unwrap_or(0),
        receipt_escalations_total: receipt_escalations.try_get("total").unwrap_or(0),
        receipt_escalations_pending: receipt_escalations.try_get("pending").unwrap_or(0),
    })
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OverviewItem {
    pub key: String,
    pub label: String,
    pub count: i64,
    /// alert / watch / ok
    pub severity: String,
    pub hint: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HealthOverview {
    pub score: i32,
    pub grade: String,
    pub grade_label: String,
    pub actions_total: i64,
    pub actions_open: i64,
    pub actions_overdue: i64,
    pub notices_total: i64,
    pub notices_pending: i64,
    pub notices_auto: i64,
    pub receipt_batches: i64,
    pub receipts_pending: i64,
    pub receipts_overdue: i64,
    pub receipt_escalations_total: i64,
    pub receipt_escalations_pending: i64,
    pub supplier_actions_open: i64,
    pub supplier_actions_total: i64,
    pub supplier_reviews_expired: i64,
    pub supplier_reviews_expiring: i64,
    pub behind_owners: i64,
    pub items: Vec<OverviewItem>,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-overview",
    operation_id = "scm_po_health_overview",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn overview(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<HealthOverview> {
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

    let counts = match counts_of(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("整改健康度汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改健康度汇总失败", e));
        }
    };

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let HealthCounts {
        actions_total,
        actions_open,
        actions_overdue,
        behind_owners,
        notices_total,
        notices_pending,
        notices_auto,
        receipt_batches,
        receipts_pending,
        receipts_overdue,
        receipt_escalations_total,
        receipt_escalations_pending,
        supplier_actions_open,
        supplier_actions_total,
        supplier_reviews_expired,
        supplier_reviews_expiring,
        supplier_reviews_expired_max_days,
        supplier_reviews_expired_worst,
        supplier_reviews_expiring_min_days,
        supplier_reviews_expiring_worst,
    } = counts;

    let score = score_of(
        actions_overdue,
        notices_pending,
        notices_auto,
        receipts_overdue,
        receipts_pending,
        behind_owners,
        receipt_escalations_pending,
        supplier_actions_open,
        supplier_reviews_expired,
    );
    let grade = grade_of(score);

    let items = vec![
        OverviewItem {
            key: "actions_overdue".to_string(),
            label: "超期未闭环".to_string(),
            count: actions_overdue,
            severity: if actions_overdue > 0 { "alert" } else { "ok" }.to_string(),
            hint: format!("{actions_open} 张未闭环里有 {actions_overdue} 张已过承诺日"),
        },
        OverviewItem {
            key: "notices_pending".to_string(),
            label: "升级待确认".to_string(),
            count: notices_pending,
            severity: if notices_pending > 0 { "watch" } else { "ok" }.to_string(),
            hint: format!("累计 {notices_total} 次升级，还有 {notices_pending} 次没人认"),
        },
        OverviewItem {
            key: "notices_auto".to_string(),
            label: "系统兜底升级".to_string(),
            count: notices_auto,
            severity: if notices_auto > 0 { "watch" } else { "ok" }.to_string(),
            hint: "升级 48 小时无人确认，已自动上报采购负责人".to_string(),
        },
        OverviewItem {
            key: "receipts_overdue".to_string(),
            label: "催办超时未回执".to_string(),
            count: receipts_overdue,
            severity: if receipts_overdue > 0 { "alert" } else { "ok" }.to_string(),
            hint: format!("{receipt_batches} 批催办里 {receipts_pending} 批没回执，{receipts_overdue} 批已超 24 小时"),
        },
        OverviewItem {
            key: "receipt_escalations".to_string(),
            label: "回执升级待确认".to_string(),
            count: receipt_escalations_pending,
            severity: if receipt_escalations_pending > 0 { "alert" } else { "ok" }.to_string(),
            hint: format!("回执超时升级累计 {receipt_escalations_total} 条，{receipt_escalations_pending} 条等主管确认"),
        },
        OverviewItem {
            key: "supplier_actions_open".to_string(),
            label: "低分供应商整改未闭环".to_string(),
            count: supplier_actions_open,
            severity: if supplier_actions_open > 0 { "alert" } else { "ok" }.to_string(),
            hint: format!("低分供应商共落下 {supplier_actions_total} 条整改，{supplier_actions_open} 条还没闭环"),
        },
        OverviewItem {
            key: "supplier_reviews_expired".to_string(),
            label: "供应商定级已到期待复评".to_string(),
            count: supplier_reviews_expired,
            severity: if supplier_reviews_expired > 0 { "alert" } else { "ok" }.to_string(),
            hint: match (supplier_reviews_expired_worst.as_deref(), supplier_reviews_expired_max_days) {
                (Some(w), Some(d)) => format!(
                    "{supplier_reviews_expired} 家定级已过有效期（最久：{w} 逾期 {d} 天），降级/备选结论仍按下单与换供规则生效，请去考核榜复评改定级"
                ),
                _ => format!(
                    "{supplier_reviews_expired} 家定级已过有效期，降级/备选结论仍按下单与换供规则生效，请去考核榜复评改定级"
                ),
            },
        },
        OverviewItem {
            key: "supplier_reviews_expiring".to_string(),
            label: "供应商定级 14 天内到期".to_string(),
            count: supplier_reviews_expiring,
            severity: if supplier_reviews_expiring > 0 { "watch" } else { "ok" }.to_string(),
            hint: match (supplier_reviews_expiring_worst.as_deref(), supplier_reviews_expiring_min_days) {
                (Some(w), Some(d)) => format!(
                    "{supplier_reviews_expiring} 家定级 14 天内到期（最近：{w} 还剩 {d} 天），已生成即将到期待办"
                ),
                _ => format!("{supplier_reviews_expiring} 家定级 14 天内到期，已生成即将到期待办"),
            },
        },
        OverviewItem {
            key: "behind_owners".to_string(),
            label: "掉队责任人".to_string(),
            count: behind_owners,
            severity: if behind_owners > 0 { "watch" } else { "ok" }.to_string(),
            hint: "手上有超承诺日未闭环单的责任人".to_string(),
        },
    ];

    let hint = if actions_total == 0
        && notices_total == 0
        && receipt_batches == 0
        && receipt_escalations_total == 0
        && supplier_actions_total == 0
        && supplier_reviews_expired == 0
    {
        "整改链路还没有数据，先在体检里登记处置".to_string()
    } else if grade == "healthy" {
        format!("{score} 分：整改链路干净，超期项都已处理")
    } else {
        format!(
            "{score} 分（{}）：{actions_overdue} 张超期未闭环、{notices_pending} 次升级待确认、{receipts_overdue} 批催办超时未回执、{receipt_escalations_pending} 条回执升级待确认、{supplier_actions_open} 条供应商整改未闭环",
            grade_label(grade)
        )
    };

    ApiResponse::success(
        HealthOverview {
            score,
            grade: grade.to_string(),
            grade_label: grade_label(grade).to_string(),
            actions_total,
            actions_open,
            actions_overdue,
            notices_total,
            notices_pending,
            notices_auto,
            receipt_batches,
            receipts_pending,
            receipts_overdue,
            receipt_escalations_total,
            receipt_escalations_pending,
            supplier_actions_open,
            supplier_actions_total,
            supplier_reviews_expired,
            supplier_reviews_expiring,
            behind_owners,
            items,
            hint,
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_and_grade_boundaries() {
        assert_eq!(score_of(0, 0, 0, 0, 0, 0, 0, 0, 0), 100);
        assert_eq!(score_of(1, 0, 0, 0, 0, 0, 0, 0, 0), 94);
        assert_eq!(score_of(20, 0, 0, 0, 0, 0, 0, 0, 0), 0);
        assert_eq!(score_of(0, 0, 0, 0, 0, 0, 2, 0, 0), 90);
        // T206：低分供应商整改未闭环，每张扣 4，最多计 5 张（20 分封顶）
        assert_eq!(score_of(0, 0, 0, 0, 0, 0, 0, 1, 0), 96);
        assert_eq!(score_of(0, 0, 0, 0, 0, 0, 0, 9, 0), 80);
        // T216：定级已到期未复评，每张扣 6，最多计 3 张（18 分封顶）
        assert_eq!(score_of(0, 0, 0, 0, 0, 0, 0, 0, 1), 94);
        assert_eq!(score_of(0, 0, 0, 0, 0, 0, 0, 0, 5), 82);
        assert_eq!(grade_of(100), "healthy");
        assert_eq!(grade_of(85), "healthy");
        assert_eq!(grade_of(84), "watch");
        assert_eq!(grade_of(60), "watch");
        assert_eq!(grade_of(59), "alert");
        assert_eq!(grade_label("alert"), "预警");
    }
}
