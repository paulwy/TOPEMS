//! 改单额度预检看板（T154）。
//!
//! T154 把「变更后金额超出合同可用额度」拦在了 `apply_change` 里，但拦下来
//! 时用户已经填完明细：只知道被拒，不知道还差多少、哪几单再改就必然被拒。
//!
//! 本模块按变更口径（已用额度不含本单自身）逐单算出「还能加多少钱」：
//! - `GET /purchase-orders/change-quota-board`：列出所有可变更且挂了合同的
//!   订单，给合同剩余额度、本单变更余量、是否紧张 / 已被卡；
//! - `tight` 参数只看余量不足一成的单，改单前先看一眼。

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

use super::contract_orderability::{order_block_reason, status_label};
use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const MAX_ROWS: i64 = 500;
const TIGHT_RATIO: f64 = 0.10;
const TIGHT_MIN_SLACK: f64 = 1000.0;
const AMOUNT_EPSILON: f64 = 0.005;

/// 改单余量口径：合同剩余（不含本单）减本单当前金额。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaVerdict {
    pub slack: Option<f64>,
    pub tight: bool,
    pub hint: String,
}

/// 算一单的改单余量与提示。
///
/// `total_amount` 为 0 视为合同未约定总额，不限额（返回 `slack = None`）。
#[must_use]
pub fn quota_verdict(
    order_no: &str,
    contract_no: &str,
    total_amount: f64,
    remaining_amount: f64,
    order_amount: f64,
) -> QuotaVerdict {
    if total_amount <= 0.0 {
        return QuotaVerdict {
            slack: None,
            tight: false,
            hint: format!("合同 {contract_no} 未约定总额，本单变更不受额度限制"),
        };
    }
    let slack = remaining_amount - order_amount;
    let threshold = (order_amount * TIGHT_RATIO).max(TIGHT_MIN_SLACK);
    if slack < -AMOUNT_EPSILON {
        return QuotaVerdict {
            slack: Some(slack),
            tight: true,
            hint: format!(
                "订单 {order_no} 已超出合同 {contract_no} 剩余额度 {:.2} 元，任何加额变更都会被拦下",
                -slack
            ),
        };
    }
    if slack <= threshold {
        return QuotaVerdict {
            slack: Some(slack),
            tight: true,
            hint: format!(
                "订单 {order_no} 在合同 {contract_no} 下只剩 {slack:.2} 元可加，超出会被拦下"
            ),
        };
    }
    QuotaVerdict {
        slack: Some(slack),
        tight: false,
        hint: format!("订单 {order_no} 还可加额 {slack:.2} 元"),
    }
}

pub fn create_routes() -> Router<ApiState> {
    Router::new().route(
        "/purchase-orders/change-quota-board",
        get(change_quota_board),
    )
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    /// 只看余量紧张（不足一成）的订单。
    pub tight: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeQuotaRow {
    pub order_id: String,
    pub order_no: String,
    pub order_status: String,
    pub order_amount: f64,
    pub contract_id: String,
    pub contract_no: String,
    pub contract_status: String,
    pub supplier_name: Option<String>,
    pub days_left: Option<i64>,
    pub contract_total_amount: f64,
    pub contract_remaining_amount: f64,
    pub slack: Option<f64>,
    pub tight: bool,
    pub blocked_reason: Option<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeQuotaBoard {
    pub rows: Vec<ChangeQuotaRow>,
    pub total: i64,
    pub tight: i64,
    pub blocked: i64,
    pub headroom_amount: f64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase:read"])),
    path = "/purchase-orders/change-quota-board",
    params(("tight" = Option<bool>, Query, description = "只看余量紧张的订单")),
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
pub async fn change_quota_board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<ChangeQuotaBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let tight_only = q.tight.unwrap_or(false);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let raws = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT o.id, o.po_no, o.status, COALESCE(o.total_amount, 0)::float8 AS order_amount,
               c.id AS contract_id, c.contract_no, c.status AS contract_status,
               c.supplier_name, (c.expiry_date - CURRENT_DATE)::int AS days_left,
               COALESCE(c.total_amount, 0)::float8 AS contract_total_amount,
               COALESCE((
                   SELECT SUM(COALESCE(x.total_amount, 0))
                   FROM scm.purchase_orders x
                   WHERE x.contract_id = c.id AND x.tenant_id = c.tenant_id
                     AND x.deleted_at IS NULL AND x.id <> o.id
               ), 0)::float8 AS used_amount
        FROM scm.purchase_orders o
        JOIN scm.purchase_contracts c
          ON c.id = o.contract_id AND c.tenant_id = o.tenant_id AND c.deleted_at IS NULL
        WHERE o.tenant_id = $1::uuid AND o.deleted_at IS NULL
          AND o.status IN ('approved', 'confirmed')
          AND o.contract_id IS NOT NULL
        ORDER BY c.expiry_date ASC NULLS LAST, o.po_no ASC
        LIMIT $2
        "#
    ))
    .bind(tenant)
    .bind(MAX_ROWS)
    .fetch_all(&mut **txn)
    .await;
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let raws = match raws {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询改单额度失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询改单额度失败", e));
        }
    };

    let mut rows = Vec::with_capacity(raws.len());
    for r in raws {
        let order_id: Uuid = r.try_get("id").unwrap_or_default();
        let order_no: String = r.try_get("po_no").unwrap_or_default();
        let order_status: String = r.try_get("status").unwrap_or_default();
        let order_amount: f64 = r.try_get("order_amount").unwrap_or(0.0);
        let contract_id: Uuid = r.try_get("contract_id").unwrap_or_default();
        let contract_no: String = r.try_get("contract_no").unwrap_or_default();
        let contract_status: String = r.try_get("contract_status").unwrap_or_default();
        let supplier_name: Option<String> = r.try_get("supplier_name").ok();
        let days_left: Option<i64> = r
            .try_get::<Option<i32>, _>("days_left")
            .ok()
            .flatten()
            .map(i64::from);
        let contract_total_amount: f64 = r.try_get("contract_total_amount").unwrap_or(0.0);
        let used_amount: f64 = r.try_get("used_amount").unwrap_or(0.0);
        let remaining_amount = (contract_total_amount - used_amount).max(0.0);
        let blocked_reason = order_block_reason(
            &contract_no,
            &contract_status,
            days_left,
            contract_total_amount,
            used_amount,
            order_amount,
        );
        let verdict = quota_verdict(
            &order_no,
            &contract_no,
            contract_total_amount,
            remaining_amount,
            order_amount,
        );
        let hint = if let Some(reason) = blocked_reason.as_deref() {
            format!("合同不可用：{reason}")
        } else {
            verdict.hint.clone()
        };
        rows.push(ChangeQuotaRow {
            order_id: order_id.to_string(),
            order_no,
            order_status,
            order_amount,
            contract_id: contract_id.to_string(),
            contract_no,
            contract_status,
            supplier_name,
            days_left,
            contract_total_amount,
            contract_remaining_amount: remaining_amount,
            slack: verdict.slack,
            tight: verdict.tight || blocked_reason.is_some(),
            blocked_reason,
            hint,
        });
    }

    let total = count_i64(rows.len());
    let tight = count_i64(rows.iter().filter(|r| r.tight).count());
    let blocked = count_i64(rows.iter().filter(|r| r.blocked_reason.is_some()).count());
    let headroom_amount: f64 = rows
        .iter()
        .filter(|r| r.blocked_reason.is_none())
        .filter_map(|r| r.slack)
        .filter(|v| *v > 0.0)
        .sum();
    if tight_only {
        rows.retain(|r| r.tight);
    }
    let hint = if total == 0 {
        "当前没有可变更且挂了合同的采购订单".to_string()
    } else if tight == 0 {
        format!("{total} 张可变更订单的合同额度都还宽裕")
    } else {
        format!("{total} 张可变更订单中 {tight} 张合同额度紧张、{blocked} 张合同不可用")
    };

    ApiResponse::success(
        ChangeQuotaBoard {
            rows,
            total,
            tight,
            blocked,
            headroom_amount,
            hint,
        },
        "改单额度预检完成",
    )
}

/// 合同状态中文口径（转发，便于前端提示复用）。
#[must_use]
pub fn contract_status_label(status: &str) -> &'static str {
    status_label(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlimited_when_total_is_zero() {
        let v = quota_verdict("PO-1", "HT-1", 0.0, 0.0, 5000.0);
        assert!(v.slack.is_none());
        assert!(!v.tight);
        assert!(v.hint.contains("不受额度限制"));
    }

    #[test]
    fn tight_when_slack_below_one_tenth() {
        let v = quota_verdict("PO-1", "HT-1", 100_000.0, 12_000.0, 11_000.0);
        assert_eq!(v.slack, Some(1000.0));
        assert!(v.tight);
        assert!(v.hint.contains("只剩 1000.00 元可加"));
    }

    #[test]
    fn comfortable_when_slack_is_large() {
        let v = quota_verdict("PO-1", "HT-1", 100_000.0, 50_000.0, 10_000.0);
        assert_eq!(v.slack, Some(40_000.0));
        assert!(!v.tight);
        assert!(v.hint.contains("还可加额"));
    }

    #[test]
    fn negative_slack_is_flagged() {
        let v = quota_verdict("PO-1", "HT-1", 100_000.0, 10_000.0, 14_000.0);
        assert_eq!(v.slack, Some(-4000.0));
        assert!(v.tight);
        assert!(v.hint.contains("超出合同"));
    }
}
