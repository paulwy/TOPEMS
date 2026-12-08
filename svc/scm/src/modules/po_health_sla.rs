//! 整改处置的 SLA 看板（T181）。
//!
//! T171–T180 把「逾期 → 催办 → 升级 → 兜底 → 供应商视角」这条链路补完了，
//! 但所有指标都在数「发生了多少次」，没人回答「处理得够不够快」：
//! 登记之后多久才有人动、闭环平均要几天、超期未闭环的单压在谁手上。
//!
//! 本模块按责任人聚合 `scm.po_health_actions`，给出三个口径：
//!
//! - 响应：登记到首次处置更新（`updated_at - created_at`），≤ 24 小时算达标；
//! - 闭环：登记到闭环，≤ 3 天算达标；
//! - 超期未闭环：承诺日已过、状态还不是 closed，按未闭环单数算超期率。
//!
//! 只统计有处置登记的单——没登记过的单不在这张表里，避免把「没人管」混进
//! 「管得慢」。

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
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

/// 登记后这么多小时内完成首次处置更新算响应达标。
pub const RESPOND_SLA_HOURS: f64 = 24.0;
/// 登记后这么多天内闭环算闭环达标。
pub const CLOSE_SLA_DAYS: f64 = 3.0;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/health-actions/sla", get(sla))
}

#[must_use]
pub fn respond_ok(hours: Option<f64>) -> bool {
    hours.is_some_and(|h| h <= RESPOND_SLA_HOURS)
}

#[must_use]
pub fn close_ok(days: Option<f64>) -> bool {
    days.is_some_and(|d| d <= CLOSE_SLA_DAYS)
}

/// 超期率：未闭环单里承诺日已过的占比，0~1。
#[must_use]
pub fn overdue_rate(overdue_open: i64, open: i64) -> f64 {
    if open <= 0 {
        0.0
    } else {
        f64::from(i32::try_from(overdue_open).unwrap_or(0))
            / f64::from(i32::try_from(open).unwrap_or(0))
    }
}

/// 一个人/一家供应商是否「掉队」：响应或闭环有一项没达标，或超期率过半。
#[must_use]
pub fn is_behind(respond: bool, close: bool, rate: f64) -> bool {
    !respond || !close || rate > 0.5
}

#[must_use]
pub fn status_label(respond: bool, close: bool) -> &'static str {
    match (respond, close) {
        (true, true) => "达标",
        (false, false) => "双项超期",
        (false, true) => "响应超期",
        (true, false) => "闭环超期",
    }
}

#[derive(Debug, Deserialize)]
pub struct SlaQuery {
    /// 只看掉队的人
    pub behind_only: Option<bool>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SlaOwnerRow {
    /// 责任人姓名；没有责任人时为 None。
    pub owner: Option<String>,
    /// 聚合键：有责任人时为姓名，没有则为 unassigned。
    pub owner_key: String,
    pub orders: i64,
    pub open: i64,
    pub closed: i64,
    pub overdue_open: i64,
    pub overdue_rate: f64,
    pub avg_respond_hours: Option<f64>,
    pub avg_close_days: Option<f64>,
    pub respond_ok: bool,
    pub close_ok: bool,
    pub status: String,
    pub status_label: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SlaBoard {
    pub rows: Vec<SlaOwnerRow>,
    pub owners: i64,
    pub orders: i64,
    pub open: i64,
    pub overdue_open: i64,
    pub avg_respond_hours: Option<f64>,
    pub avg_close_days: Option<f64>,
    pub behind: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-actions/sla",
    operation_id = "scm_po_health_sla",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
// 理由（clippy::cast_*，2026-12-05）：本函数只把计数器/金额转 f64 算比率与百分比，值域远小于 2^53，精度损失与符号翻转不可能发生；crate 级 deny 下按「函数级 allow + 理由」口径放行。
#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub(crate) async fn sla(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<SlaQuery>,
) -> ApiResponse<SlaBoard> {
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

    let query = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT NULLIF(NULLIF(owner_name, ''), 'unassigned') AS owner,
               COALESCE(NULLIF(NULLIF(owner_name, ''), 'unassigned'), 'unassigned') AS owner_key,
               COUNT(*)::bigint AS orders,
               COUNT(*) FILTER (WHERE status <> 'closed')::bigint AS open,
               COUNT(*) FILTER (WHERE status = 'closed')::bigint AS closed,
               COUNT(*) FILTER (
                   WHERE status <> 'closed'
                     AND due_date IS NOT NULL
                     AND due_date < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date
               )::bigint AS overdue_open,
               (AVG(EXTRACT(EPOCH FROM (updated_at - created_at)) / 3600.0)
                   FILTER (WHERE updated_at - created_at > INTERVAL '60 seconds'))::float8 AS avg_respond_hours,
               (AVG(EXTRACT(EPOCH FROM (updated_at - created_at)) / 86400.0)
                   FILTER (WHERE status = 'closed'))::float8 AS avg_close_days
        FROM scm.po_health_actions
        GROUP BY 1, 2
        ORDER BY orders DESC, overdue_open DESC, owner_key
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let fetched = match query {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("整改 SLA 汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改 SLA 汇总失败", e));
        }
    };

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let mut rows: Vec<SlaOwnerRow> = fetched
        .iter()
        .map(|r| {
            let orders: i64 = r.try_get("orders").unwrap_or(0);
            let open: i64 = r.try_get("open").unwrap_or(0);
            let closed: i64 = r.try_get("closed").unwrap_or(0);
            let overdue_open: i64 = r.try_get("overdue_open").unwrap_or(0);
            let avg_respond_hours: Option<f64> = r.try_get("avg_respond_hours").ok();
            let avg_close_days: Option<f64> = r.try_get("avg_close_days").ok();
            let respond = respond_ok(avg_respond_hours);
            let close = close_ok(avg_close_days);
            let rate = overdue_rate(overdue_open, open);
            let status = if is_behind(respond, close, rate) {
                "behind"
            } else {
                "ok"
            };
            SlaOwnerRow {
                owner: r.try_get::<Option<String>, _>("owner").unwrap_or(None),
                owner_key: r
                    .try_get("owner_key")
                    .unwrap_or_else(|_| "unassigned".to_string()),
                orders,
                open,
                closed,
                overdue_open,
                overdue_rate: rate,
                avg_respond_hours,
                avg_close_days,
                respond_ok: respond,
                close_ok: close,
                status: status.to_string(),
                status_label: status_label(respond, close).to_string(),
            }
        })
        .collect();

    let all = rows.clone();
    if q.behind_only.unwrap_or(false) {
        rows.retain(|r| r.status == "behind");
    }

    let owners = count_i64(all.len());
    let orders: i64 = all.iter().map(|r| r.orders).sum();
    let open: i64 = all.iter().map(|r| r.open).sum();
    let overdue_open: i64 = all.iter().map(|r| r.overdue_open).sum();
    let respond_avgs: Vec<f64> = all.iter().filter_map(|r| r.avg_respond_hours).collect();
    let close_avgs: Vec<f64> = all.iter().filter_map(|r| r.avg_close_days).collect();
    let avg_respond_hours = if respond_avgs.is_empty() {
        None
    } else {
        Some(respond_avgs.iter().sum::<f64>() / count_i64(respond_avgs.len()) as f64)
    };
    let avg_close_days = if close_avgs.is_empty() {
        None
    } else {
        Some(close_avgs.iter().sum::<f64>() / count_i64(close_avgs.len()) as f64)
    };
    let behind = all.iter().filter(|r| r.status == "behind").count();

    let hint = if all.is_empty() {
        "还没有处置登记，先在整改跟踪里登记处置再看 SLA".to_string()
    } else {
        let mut s = format!(
            "{owners} 位责任人共 {orders} 张单，其中 {open} 张未闭环、{overdue_open} 张已超承诺日"
        );
        if behind > 0 {
            s.push_str(&format!("；{behind} 位响应或闭环不达标"));
        } else {
            s.push_str("；全部达标");
        }
        s
    };

    ApiResponse::success(
        SlaBoard {
            rows,
            owners,
            orders,
            open,
            overdue_open,
            avg_respond_hours,
            avg_close_days,
            behind: count_i64(behind),
            hint,
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sla_boundaries() {
        assert!(respond_ok(Some(24.0)));
        assert!(!respond_ok(Some(24.5)));
        assert!(!respond_ok(None));
        assert!(close_ok(Some(3.0)));
        assert!(!close_ok(Some(3.2)));
        assert!(!close_ok(None));
    }

    #[test]
    fn overdue_rate_guard() {
        assert!((overdue_rate(2, 4) - 0.5).abs() < f64::EPSILON);
        assert!((overdue_rate(0, 0) - 0.0).abs() < f64::EPSILON);
        assert!(is_behind(true, true, 0.6));
        assert!(!is_behind(true, true, 0.5));
        assert_eq!(status_label(false, true), "响应超期");
        assert_eq!(status_label(true, false), "闭环超期");
        assert_eq!(status_label(false, false), "双项超期");
        assert_eq!(status_label(true, true), "达标");
    }
}
