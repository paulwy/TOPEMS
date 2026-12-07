//! 整改责任人对账（T186）。
//!
//! 周报只能看到总量，落到行动上得按人过账：谁名下还压着几张、几张已经过
//! 承诺日、平均几天才闭环、被催过几次。这一步把责任人摊开。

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
    Router::new().route("/purchase-orders/health-owner-ledger", get(ledger))
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnerRow {
    pub owner: String,
    pub open: i64,
    pub overdue: i64,
    pub closed: i64,
    /// 已闭环单的平均耗时（天），无样本为 null。
    pub avg_close_days: Option<f64>,
    /// 当前最早的一张承诺日。
    pub next_due: Option<String>,
    pub reminded: i64,
    /// alert / watch / ok
    pub severity: String,
    pub hint: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OwnerLedger {
    pub rows: Vec<OwnerRow>,
    pub owners: i64,
    pub open: i64,
    pub overdue: i64,
    pub hint: String,
}

#[must_use]
pub fn severity_of(overdue: i64, open: i64) -> &'static str {
    if overdue > 0 {
        "alert"
    } else if open > 0 {
        "watch"
    } else {
        "ok"
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-owner-ledger",
    operation_id = "scm_po_health_owner_ledger",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn ledger(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<OwnerLedger> {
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

    let sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        WITH actions AS (
            SELECT COALESCE(owner_name, '') AS owner_name,
                   COUNT(*) FILTER (WHERE status <> 'closed')::bigint AS open,
                   COUNT(*) FILTER (
                       WHERE status <> 'closed'
                         AND due_date IS NOT NULL
                         AND due_date < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date
                   )::bigint AS overdue,
                   COUNT(*) FILTER (WHERE status = 'closed')::bigint AS closed,
                   (AVG(EXTRACT(EPOCH FROM (updated_at - created_at)) / 86400.0)
                       FILTER (WHERE status = 'closed'
                               AND updated_at - created_at > INTERVAL '60 seconds'))::float8 AS avg_days,
                   to_char(MIN(due_date) FILTER (WHERE status <> 'closed'), 'YYYY-MM-DD') AS next_due
            FROM scm.po_health_actions
            WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND owner_name IS NOT NULL
            GROUP BY owner_name
        ),
        reminders AS (
            SELECT COALESCE(owner_name, '') AS owner_name, COUNT(DISTINCT batch_no)::bigint AS cnt
            FROM scm.po_health_reminders
            WHERE tenant_id = $1::uuid AND owner_name IS NOT NULL
            GROUP BY owner_name
        )
        SELECT a.owner_name,
               a.open, a.overdue, a.closed, a.avg_days, a.next_due,
               COALESCE(r.cnt, 0)::bigint AS reminded
        FROM actions a
        LEFT JOIN reminders r ON r.owner_name = a.owner_name
        ORDER BY a.overdue DESC, a.open DESC, a.owner_name ASC
        "#
    ))
    .bind(tenant);

    let rows = match sql.fetch_all(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("责任人对账汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("责任人对账汇总失败", e));
        }
    };

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let mut out = Vec::with_capacity(rows.len());
    for row in &rows {
        let owner: String = row.try_get("owner_name").unwrap_or_default();
        let open: i64 = row.try_get("open").unwrap_or(0);
        let overdue: i64 = row.try_get("overdue").unwrap_or(0);
        let closed: i64 = row.try_get("closed").unwrap_or(0);
        let avg_days: Option<f64> = row.try_get("avg_days").ok();
        let next_due: Option<String> = row.try_get("next_due").ok();
        let reminded: i64 = row.try_get("reminded").unwrap_or(0);
        let severity = severity_of(overdue, open).to_string();
        let hint = if overdue > 0 {
            format!("{open} 张未闭环，其中 {overdue} 张已过承诺日")
        } else if open > 0 {
            format!("{open} 张未闭环，暂未过承诺日")
        } else {
            format!("已全部闭环（{closed} 张）")
        };
        out.push(OwnerRow {
            owner,
            open,
            overdue,
            closed,
            avg_close_days: avg_days.map(|v| (v * 10.0).round() / 10.0),
            next_due,
            reminded,
            severity,
            hint,
        });
    }

    let owners = i64::try_from(out.len()).unwrap_or(0);
    let open_total: i64 = out.iter().map(|r| r.open).sum();
    let overdue_total: i64 = out.iter().map(|r| r.overdue).sum();
    let behind: Vec<&str> = out
        .iter()
        .filter(|r| r.overdue > 0)
        .map(|r| r.owner.as_str())
        .collect();
    let hint = if out.is_empty() {
        "还没有登记过整改责任人".to_string()
    } else if behind.is_empty() {
        format!("{owners} 位责任人、{open_total} 张未闭环，没有超期")
    } else {
        format!(
            "{owners} 位责任人、{open_total} 张未闭环，其中 {} 位有超期（{overdue_total} 张）",
            behind.len()
        )
    };

    ApiResponse::success(
        OwnerLedger {
            rows: out,
            owners,
            open: open_total,
            overdue: overdue_total,
            hint,
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severity_prefers_overdue() {
        assert_eq!(severity_of(1, 3), "alert");
        assert_eq!(severity_of(0, 3), "watch");
        assert_eq!(severity_of(0, 0), "ok");
    }
}
