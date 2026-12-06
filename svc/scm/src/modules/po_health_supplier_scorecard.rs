//! 供应商响应时效考核（T204）。
//!
//! 回执台账只能看到单条回执是否超时，看不出「哪家供应商整体拖」。
//! 这里按供应商聚合回执响应数据，给出均响应时长、超时率、升级命中率与考核分，
//! 让采购能把考核口径直接摆到供应商面前。

use axum::{
    extract::{Extension, State},
    routing::get,
    Router,
};
use serde::Serialize;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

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

pub fn create_routes() -> Router<ApiState> {
    Router::new().route(
        "/purchase-orders/health-supplier-receipts/supplier-scorecard",
        get(scorecard),
    )
}

/// 考核分：均响应时长 + 超时率 + 升级命中率三项扣分，扣完不回血。
#[must_use]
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

#[derive(Debug, Serialize, sqlx::FromRow)]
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

fn build_hint(totals: i64, below: i64, worst: Option<&SupplierScore>) -> String {
    if totals == 0 {
        return "还没有回执数据，先发几条供应商回执再考核。".to_string();
    }
    if let Some(w) = worst {
        if w.score < WATCH_SCORE {
            if w.responded == 0 {
                return format!(
                    "{below}/{totals} 家供应商低于考核线，最差是{}（{} 分，{} 条待回）。",
                    w.supplier_name, w.score, w.pending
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
        )
        SELECT r.supplier_name, r.requests, r.responded, r.pending, r.overdue,
               COALESCE(e.escalated, 0)::bigint AS escalated, r.avg_hours
        FROM r LEFT JOIN e ON e.supplier_name = r.supplier_name
        ORDER BY r.avg_hours DESC, r.requests DESC
        "#,
    )
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let rows = match rows {
        Ok(v) => v,
        Err(e) => {
            return ApiResponse::from(topems_shared_core::TopemsError::internal(
                "读取供应商考核数据失败",
                e,
            ));
        }
    };

    let mut suppliers = Vec::with_capacity(rows.len());
    for row in rows {
        let requests: i64 = row.get("requests");
        let responded: i64 = row.get("responded");
        let pending: i64 = row.get("pending");
        let overdue: i64 = row.get("overdue");
        let escalated: i64 = row.get("escalated");
        let avg_hours: f64 = row.get("avg_hours");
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
        });
    }

    let total_suppliers = i64::try_from(suppliers.len()).unwrap_or(0);
    let below_threshold = suppliers.iter().filter(|s| s.score < WATCH_SCORE).count() as i64;
    let avg_respond_hours = if suppliers.is_empty() {
        0.0
    } else {
        let sum: f64 = suppliers.iter().map(|s| s.avg_respond_hours).sum();
        (sum / suppliers.len() as f64 * 10.0).round() / 10.0
    };
    let worst = suppliers.iter().min_by_key(|s| s.score);
    let hint = build_hint(total_suppliers, below_threshold, worst);

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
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
    }
}
