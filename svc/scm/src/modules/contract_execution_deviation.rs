//! 采购合同执行偏差看板（T155）。
//!
//! T151/T153 能看见合同「剩多少额度」，但看不见「执行得跟不跟得上时间」：
//! 合同到期前 20 天只下了 30%，或者订单批了两个月一张入库单都没收，
//! 这些在续签看板和额度看板里都不显眼。
//!
//! 本模块把「时间进度」和「金额执行进度」摆到一起：
//! - `GET /purchase-contracts/execution-deviation-board`：逐份合同给执行率、
//!   时间进度、偏差（执行率 - 时间进度）、未入库订单数、停滞订单数，并按
//!   偏差大小 / 到期临近程度分 high / medium / ok 三档；
//! - `risk=true` 只看有偏差的合同。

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
use crate::shared::cast::{clamp_i32, count_i64, ratio_i64};
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const MAX_ROWS: i64 = 500;
const EPSILON: f64 = 0.01;
/// 时间进度领先执行进度多少个百分点算「明显落后」。
const DEVIATION_WARN: f64 = 15.0;
const DEVIATION_HIGH: f64 = 30.0;
/// 订单审批后超过这么多天还没有任何入库单，视为停滞。
const STALL_DAYS: i64 = 30;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route(
        "/purchase-contracts/execution-deviation-board",
        get(execution_deviation_board),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RiskLevel {
    High,
    Medium,
    Ok,
}

impl RiskLevel {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            RiskLevel::High => "high",
            RiskLevel::Medium => "medium",
            RiskLevel::Ok => "ok",
        }
    }
}

/// 按时间进度与执行进度的差距给合同定风险档。
///
/// `time_progress` / `execution_rate` 都是百分数（0–100）。
#[must_use]
pub fn assess_risk(
    days_left: Option<i64>,
    execution_rate: f64,
    time_progress: Option<f64>,
    unreceived_orders: i64,
    stalled_orders: i64,
) -> (RiskLevel, Vec<String>) {
    let mut reasons = Vec::new();
    let mut level = RiskLevel::Ok;
    let bump = |cur: &mut RiskLevel, want: RiskLevel| {
        let rank = |r: RiskLevel| match r {
            RiskLevel::Ok => 0,
            RiskLevel::Medium => 1,
            RiskLevel::High => 2,
        };
        if rank(want) > rank(*cur) {
            *cur = want;
        }
    };

    if let Some(days) = days_left {
        if days < 0 && execution_rate < 100.0 - EPSILON {
            reasons.push(format!(
                "合同已过期 {} 天，金额执行率仅 {execution_rate:.0}%",
                -days
            ));
            bump(&mut level, RiskLevel::High);
        } else if days <= 30 && execution_rate < 50.0 {
            reasons.push(format!(
                "距到期仅 {days} 天，金额执行率 {execution_rate:.0}% 不足一半"
            ));
            bump(&mut level, RiskLevel::High);
        }
    }

    if let Some(time) = time_progress {
        let deviation = time - execution_rate;
        if deviation >= DEVIATION_HIGH {
            reasons.push(format!(
                "时间已过 {time:.0}%，执行只到 {execution_rate:.0}%，落后 {deviation:.0} 个百分点"
            ));
            bump(&mut level, RiskLevel::High);
        } else if deviation >= DEVIATION_WARN {
            reasons.push(format!("时间进度领先执行进度 {deviation:.0} 个百分点"));
            bump(&mut level, RiskLevel::Medium);
        }
    }

    if stalled_orders > 0 {
        reasons.push(format!(
            "{stalled_orders} 张订单审批超过 {STALL_DAYS} 天仍无入库单"
        ));
        bump(&mut level, RiskLevel::Medium);
    } else if unreceived_orders > 0 {
        reasons.push(format!("{unreceived_orders} 张已审批订单尚未入库"));
        bump(&mut level, RiskLevel::Medium);
    }

    (level, reasons)
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    /// 只看有偏差（high / medium）的合同。
    pub risk: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviationRow {
    pub contract_id: String,
    pub contract_no: String,
    pub title: String,
    pub supplier_name: Option<String>,
    pub status: String,
    pub expiry_date: Option<String>,
    pub days_left: Option<i64>,
    pub total_amount: f64,
    pub ordered_amount: f64,
    pub execution_rate: f64,
    pub time_progress: Option<f64>,
    pub deviation: Option<f64>,
    pub order_count: i64,
    pub unreceived_orders: i64,
    pub stalled_orders: i64,
    pub risk: String,
    pub reasons: Vec<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviationBoard {
    pub rows: Vec<DeviationRow>,
    pub total: i64,
    pub high: i64,
    pub medium: i64,
    pub ok: i64,
    pub stalled_orders: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-contract:read"])),
    path = "/purchase-contracts/execution-deviation-board",
    params(("risk" = Option<bool>, Query, description = "只看有偏差的合同")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-contracts"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn execution_deviation_board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<DeviationBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-contract:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let risk_only = q.risk.unwrap_or(false);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let raws = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT c.id, c.contract_no, c.title, c.supplier_name, c.status,
               to_char(c.expiry_date, 'YYYY-MM-DD') AS expiry_date,
               (c.expiry_date - CURRENT_DATE)::int AS days_left,
               COALESCE(c.total_amount, 0)::float8 AS total_amount,
               COALESCE((
                   SELECT SUM(COALESCE(o.total_amount, 0))
                   FROM scm.purchase_orders o
                   WHERE o.contract_id = c.id AND o.tenant_id = c.tenant_id
                     AND o.deleted_at IS NULL
               ), 0)::float8 AS ordered_amount,
               (c.expiry_date - COALESCE(c.effective_date, c.sign_date))::int AS span_days,
               (CURRENT_DATE - COALESCE(c.effective_date, c.sign_date))::int AS elapsed_days,
               (
                   SELECT COUNT(*)::int8 FROM scm.purchase_orders o
                   WHERE o.contract_id = c.id AND o.tenant_id = c.tenant_id
                     AND o.deleted_at IS NULL
                     AND o.status IN ('approved', 'confirmed')
               ) AS order_count,
               (
                   SELECT COUNT(*)::int8 FROM scm.purchase_orders o
                   WHERE o.contract_id = c.id AND o.tenant_id = c.tenant_id
                     AND o.deleted_at IS NULL
                     AND o.status IN ('approved', 'confirmed')
                     AND NOT EXISTS (
                         SELECT 1 FROM scm.wms_inbound_order_snapshots s
                         WHERE s.purchase_order_id = o.id
                           AND s.tenant_id = o.tenant_id
                           AND s.deleted_at IS NULL
                     )
               ) AS unreceived_orders,
               (
                   SELECT COUNT(*)::int8 FROM scm.purchase_orders o
                   WHERE o.contract_id = c.id AND o.tenant_id = c.tenant_id
                     AND o.deleted_at IS NULL
                     AND o.status IN ('approved', 'confirmed')
                     AND o.created_at < NOW() - ($2::int * INTERVAL '1 day')
                     AND NOT EXISTS (
                         SELECT 1 FROM scm.wms_inbound_order_snapshots s
                         WHERE s.purchase_order_id = o.id
                           AND s.tenant_id = o.tenant_id
                           AND s.deleted_at IS NULL
                     )
               ) AS stalled_orders
        FROM scm.purchase_contracts c
        WHERE c.tenant_id = $1::uuid AND c.deleted_at IS NULL
          AND c.status IN ('approved', 'expired', 'terminated')
        ORDER BY c.expiry_date ASC NULLS LAST, c.contract_no ASC
        LIMIT $3
        "#
    ))
    .bind(tenant)
    .bind(clamp_i32(STALL_DAYS))
    .bind(MAX_ROWS)
    .fetch_all(&mut **txn)
    .await;
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let raws = match raws {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询合同执行偏差失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询合同执行偏差失败", e));
        }
    };

    let mut rows = Vec::with_capacity(raws.len());
    for r in raws {
        let contract_id: Uuid = r.try_get("id").unwrap_or_default();
        let contract_no: String = r.try_get("contract_no").unwrap_or_default();
        let title: String = r.try_get("title").unwrap_or_default();
        let supplier_name: Option<String> = r.try_get("supplier_name").ok();
        let status: String = r.try_get("status").unwrap_or_default();
        let expiry_date: Option<String> = r.try_get("expiry_date").ok();
        let days_left: Option<i64> = r
            .try_get::<Option<i32>, _>("days_left")
            .ok()
            .flatten()
            .map(i64::from);
        let total_amount: f64 = r.try_get("total_amount").unwrap_or(0.0);
        let ordered_amount: f64 = r.try_get("ordered_amount").unwrap_or(0.0);
        let span_days: Option<i64> = r
            .try_get::<Option<i32>, _>("span_days")
            .ok()
            .flatten()
            .map(i64::from);
        let elapsed_days: Option<i64> = r
            .try_get::<Option<i32>, _>("elapsed_days")
            .ok()
            .flatten()
            .map(i64::from);
        let order_count: i64 = r.try_get("order_count").unwrap_or(0);
        let unreceived_orders: i64 = r.try_get("unreceived_orders").unwrap_or(0);
        let stalled_orders: i64 = r.try_get("stalled_orders").unwrap_or(0);

        let execution_rate = if total_amount > 0.0 {
            (ordered_amount / total_amount * 100.0).clamp(0.0, 999.0)
        } else {
            0.0
        };
        let time_progress = match (span_days, elapsed_days) {
            (Some(span), Some(elapsed)) if span > 0 => {
                Some((ratio_i64(elapsed) / ratio_i64(span) * 100.0).clamp(0.0, 100.0))
            }
            _ => None,
        };
        let deviation = time_progress.map(|t| t - execution_rate);
        let (level, mut reasons) = assess_risk(
            days_left,
            execution_rate,
            time_progress,
            unreceived_orders,
            stalled_orders,
        );
        if reasons.is_empty() {
            reasons.push("执行进度与时间进度匹配".to_string());
        }
        let hint = reasons.join("；");
        rows.push(DeviationRow {
            contract_id: contract_id.to_string(),
            contract_no,
            title,
            supplier_name,
            status,
            expiry_date,
            days_left,
            total_amount,
            ordered_amount,
            execution_rate,
            time_progress,
            deviation,
            order_count,
            unreceived_orders,
            stalled_orders,
            risk: level.as_str().to_string(),
            reasons,
            hint,
        });
    }

    let total = count_i64(rows.len());
    let high = count_i64(rows.iter().filter(|r| r.risk == "high").count());
    let medium = count_i64(rows.iter().filter(|r| r.risk == "medium").count());
    let ok = count_i64(rows.iter().filter(|r| r.risk == "ok").count());
    let stalled_orders: i64 = rows.iter().map(|r| r.stalled_orders).sum();
    if risk_only {
        rows.retain(|r| r.risk != "ok");
    }
    let hint = if total == 0 {
        "当前没有生效中 / 已过期 / 已终止的采购合同".to_string()
    } else if high + medium == 0 {
        format!("{total} 份合同的执行进度都跟得上时间进度")
    } else {
        format!("{total} 份合同中 {high} 份严重落后、{medium} 份有偏差、{stalled_orders} 张订单长期未入库")
    };

    ApiResponse::success(
        DeviationBoard {
            rows,
            total,
            high,
            medium,
            ok,
            stalled_orders,
            hint,
        },
        "合同执行偏差查询完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matching_progress_is_ok() {
        let (level, reasons) = assess_risk(Some(90), 50.0, Some(48.0), 0, 0);
        assert_eq!(level, RiskLevel::Ok);
        assert_eq!(reasons.len(), 0);
    }

    #[test]
    fn unreceived_orders_raise_to_medium() {
        let (level, reasons) = assess_risk(Some(90), 50.0, Some(48.0), 1, 0);
        assert_eq!(level, RiskLevel::Medium);
        assert!(reasons.iter().any(|r| r.contains("尚未入库")));
    }

    #[test]
    fn expired_and_unfinished_is_high() {
        let (level, reasons) = assess_risk(Some(-5), 30.0, Some(100.0), 0, 0);
        assert_eq!(level, RiskLevel::High);
        assert!(reasons.iter().any(|r| r.contains("已过期 5 天")));
    }

    #[test]
    fn behind_time_is_high() {
        let (level, reasons) = assess_risk(Some(120), 40.0, Some(80.0), 0, 0);
        assert_eq!(level, RiskLevel::High);
        assert!(reasons.iter().any(|r| r.contains("落后 40 个百分点")));
    }

    #[test]
    fn stalled_orders_raise_to_medium() {
        let (level, reasons) = assess_risk(Some(200), 60.0, Some(60.0), 2, 2);
        assert_eq!(level, RiskLevel::Medium);
        assert!(reasons.iter().any(|r| r.contains("仍无入库单")));
    }
}
