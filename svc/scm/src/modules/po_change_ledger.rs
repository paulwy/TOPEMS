//! 采购订单变更台账（T156）。
//!
//! T70/T154 把改单做成了「改完留痕」：`scm.po_change_logs` 里有第几次变更、
//! 前后总额、前后交期、原因和操作人。但留痕只写不读 —— 想知道这个月改了多少
//! 单、哪张单被反复改、加了多少金额，只能翻库。
//!
//! 本模块把变更日志做成可查台账：
//! - `GET /purchase-orders/change-ledger`：按时间倒序列出变更记录，带金额增减、
//!   交期变化、原因与操作人；支持天数窗口、单号/原因关键字；
//! - 汇总给出变更次数、涉及订单数、加价总额、减价总额、净变化。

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
use uuid::Uuid;

use super::ApiState;
use crate::shared::cast::{clamp_i32, count_i64};
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const MAX_ROWS: i64 = 500;
const EPSILON: f64 = 0.005;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/change-ledger", get(change_ledger))
}

/// 变更方向，用于前端着色。
#[must_use]
pub fn change_direction(delta: f64) -> &'static str {
    if delta > EPSILON {
        "increase"
    } else if delta < -EPSILON {
        "decrease"
    } else {
        "flat"
    }
}

#[derive(Debug, Deserialize)]
pub struct LedgerQuery {
    /// 最近多少天，默认 90。
    pub days: Option<i64>,
    /// 单号 / 变更原因关键字。
    pub keyword: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeLedgerRow {
    pub id: String,
    pub order_id: String,
    pub order_no: String,
    pub change_no: i32,
    pub before_total: f64,
    pub after_total: f64,
    pub delta: f64,
    pub direction: String,
    pub before_expected_date: Option<String>,
    pub after_expected_date: Option<String>,
    pub date_changed: bool,
    pub reason: String,
    pub changed_by: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeLedger {
    pub rows: Vec<ChangeLedgerRow>,
    pub total: i64,
    pub orders: i64,
    pub increase_amount: f64,
    pub decrease_amount: f64,
    pub net_change: f64,
    pub date_changes: i64,
    pub window_days: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase:read"])),
    path = "/purchase-orders/change-ledger",
    params(
        ("days" = Option<i64>, Query, description = "最近多少天，默认 90"),
        ("keyword" = Option<String>, Query, description = "单号 / 原因关键字")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn change_ledger(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<LedgerQuery>,
) -> ApiResponse<ChangeLedger> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let days = q.days.unwrap_or(90).clamp(1, 3650);
    let keyword = q
        .keyword
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let raws = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT l.id, l.po_id, l.po_no, l.change_no,
               COALESCE(l.before_total, 0)::float8 AS before_total,
               COALESCE(l.after_total, 0)::float8 AS after_total,
               to_char(l.before_expected_date, 'YYYY-MM-DD') AS before_expected_date,
               to_char(l.after_expected_date, 'YYYY-MM-DD') AS after_expected_date,
               COALESCE(l.reason, '') AS reason,
               l.changed_by::text AS changed_by,
               to_char(l.created_at, 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.po_change_logs l
        WHERE l.tenant_id = $1::uuid AND l.deleted_at IS NULL
          AND l.created_at >= NOW() - ($2::int * INTERVAL '1 day')
          AND (
                $3::text IS NULL
                OR l.po_no ILIKE '%' || $3::text || '%'
                OR COALESCE(l.reason, '') ILIKE '%' || $3::text || '%'
              )
        ORDER BY l.created_at DESC, l.change_no DESC
        LIMIT $4
        "#
    ))
    .bind(tenant)
    .bind(clamp_i32(days))
    .bind(keyword)
    .bind(MAX_ROWS)
    .fetch_all(&mut **txn)
    .await;
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let raws = match raws {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询订单变更台账失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询订单变更台账失败", e));
        }
    };

    let mut rows = Vec::with_capacity(raws.len());
    for r in raws {
        let id: Uuid = r.try_get("id").unwrap_or_default();
        let order_id: Uuid = r.try_get("po_id").unwrap_or_default();
        let order_no: String = r.try_get("po_no").unwrap_or_default();
        let change_no: i32 = r.try_get("change_no").unwrap_or(0);
        let before_total: f64 = r.try_get("before_total").unwrap_or(0.0);
        let after_total: f64 = r.try_get("after_total").unwrap_or(0.0);
        let before_expected_date: Option<String> = r.try_get("before_expected_date").ok();
        let after_expected_date: Option<String> = r.try_get("after_expected_date").ok();
        let reason: String = r.try_get("reason").unwrap_or_default();
        let changed_by: Option<String> = r.try_get("changed_by").ok();
        let created_at: String = r.try_get("created_at").unwrap_or_default();
        let delta = after_total - before_total;
        let date_changed = before_expected_date != after_expected_date;
        rows.push(ChangeLedgerRow {
            id: id.to_string(),
            order_id: order_id.to_string(),
            order_no,
            change_no,
            before_total,
            after_total,
            delta,
            direction: change_direction(delta).to_string(),
            before_expected_date,
            after_expected_date,
            date_changed,
            reason,
            changed_by,
            created_at,
        });
    }

    let total = count_i64(rows.len());
    let orders = count_i64(
        rows.iter()
            .map(|r| r.order_id.as_str())
            .collect::<std::collections::HashSet<_>>()
            .len(),
    );
    let increase_amount: f64 = rows.iter().filter(|r| r.delta > 0.0).map(|r| r.delta).sum();
    let decrease_amount: f64 = rows
        .iter()
        .filter(|r| r.delta < 0.0)
        .map(|r| -r.delta)
        .sum();
    let date_changes = count_i64(rows.iter().filter(|r| r.date_changed).count());
    let hint = if total == 0 {
        format!("最近 {days} 天没有订单变更记录")
    } else {
        format!(
            "最近 {days} 天发生 {total} 次变更，涉及 {orders} 张订单；加价 {increase_amount:.2} 元、减价 {decrease_amount:.2} 元"
        )
    };

    ApiResponse::success(
        ChangeLedger {
            rows,
            total,
            orders,
            increase_amount,
            decrease_amount,
            net_change: increase_amount - decrease_amount,
            date_changes,
            window_days: days,
            hint,
        },
        "订单变更台账查询完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_follows_delta() {
        assert_eq!(change_direction(120.0), "increase");
        assert_eq!(change_direction(-0.5), "decrease");
        assert_eq!(change_direction(0.001), "flat");
    }
}
