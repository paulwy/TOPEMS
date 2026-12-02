//! 供应商交期可靠性（T135）
//!
//! T89 做了交期台账、催办、改期，但都停在「这一单」层面：催了三次、改了两次期、
//! 每次都又超，单看某一单看不出来这家到底还能不能指望。采购最常问的是
//! 「这家靠不靠谱」，答案得从历史里算。
//!
//! - `GET /purchase-orders/delivery-reliability` 按供应商算逾期率、催办次数、改期后
//!   又爽约的次数，给出 reliable / watch / risky / broken 定级与建议
//!
//! 口径与 T89 一致：只算「已下达且未收完」的订单；承诺日 = expected_date，空则回退
//! delivery_date / order_date；取代主要开销在跟进记录聚合上，所以按动作分开数。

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
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

/// 逾期天数到这条线就算「已经影响生产」。
const SEVERE_OVERDUE_DAYS: i64 = 14;
/// 逾期率达到这个比例就别再指望了。
const RISKY_RATE: f64 = 0.4;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route(
        "/purchase-orders/delivery-reliability",
        get(reliability_board),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReliabilityLevel {
    /// 交付稳
    Reliable,
    /// 有逾期，值得盯
    Watch,
    /// 逾期成常态
    Risky,
    /// 改了期还爽约，链条已经断了
    Broken,
}

/// 定级：先看「改期后又超」，再看逾期率与最长逾期天数。
#[must_use]
pub fn reliability_level(
    tracked: i64,
    overdue: i64,
    broken_promises: i64,
    max_overdue_days: i64,
) -> ReliabilityLevel {
    if tracked <= 0 {
        return ReliabilityLevel::Reliable;
    }
    if broken_promises > 0 {
        return ReliabilityLevel::Broken;
    }
    let rate = crate::shared::cast::ratio_i64(overdue) / crate::shared::cast::ratio_i64(tracked);
    // 样本太小时逾期率没意义（1 单就 100%），只有 3 单以上才按比例判
    if max_overdue_days >= SEVERE_OVERDUE_DAYS || (tracked >= 3 && rate >= RISKY_RATE) {
        return ReliabilityLevel::Risky;
    }
    if overdue > 0 {
        return ReliabilityLevel::Watch;
    }
    ReliabilityLevel::Reliable
}

#[must_use]
pub fn overdue_rate(overdue: i64, tracked: i64) -> f64 {
    if tracked <= 0 {
        return 0.0;
    }
    (crate::shared::cast::ratio_i64(overdue) / crate::shared::cast::ratio_i64(tracked) * 1000.0)
        .round()
        / 10.0
}

#[must_use]
pub fn reliability_hint(
    level: ReliabilityLevel,
    tracked: i64,
    overdue: i64,
    broken: i64,
    urges: i64,
    max_days: i64,
) -> String {
    match level {
        ReliabilityLevel::Broken => format!(
            "改期后仍然超期 {broken} 次，这家的话别信了，考虑换供或加安全库存（在追踪 {tracked} 单）"
        ),
        ReliabilityLevel::Risky => format!(
            "{tracked} 单里 {overdue} 单逾期、最长 {max_days} 天，逾期已经成常态，下单前先把交期压死"
        ),
        ReliabilityLevel::Watch => format!(
            "{tracked} 单里 {overdue} 单逾期，最长 {max_days} 天，催过 {urges} 次，先盯着"
        ),
        ReliabilityLevel::Reliable => {
            if tracked == 0 {
                "没有在追踪的订单".to_string()
            } else {
                format!("{tracked} 单都没超期，交付正常")
            }
        }
    }
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReliabilityRow {
    pub supplier_id: Option<String>,
    pub supplier_name: String,
    pub tracked_orders: i64,
    pub overdue_orders: i64,
    pub overdue_rate: f64,
    pub max_overdue_days: i64,
    pub avg_overdue_days: f64,
    pub urge_count: i64,
    pub promise_count: i64,
    pub broken_promises: i64,
    pub level: String,
    pub hint: String,
    /// 逾期最严重那张单，方便点进去催
    pub worst_po_no: Option<String>,
    pub worst_overdue_days: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReliabilityBoard {
    pub suppliers: i64,
    pub tracked_orders: i64,
    pub overdue_orders: i64,
    pub broken_suppliers: i64,
    pub risky_suppliers: i64,
    pub rows: Vec<ReliabilityRow>,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
pub struct ReliabilityQuery {
    /// 只看有问题的
    pub only: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/delivery-reliability",
    responses(
        (status = 200, description = "供应商交期可靠度看板", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_delivery_reliability_reliability_board",
    tag = "SCM/purchase"
)]
pub async fn reliability_board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<ReliabilityQuery>,
) -> ApiResponse<ReliabilityBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    // 追踪中的订单 + 未收量，按供应商聚合；逾期天数在 SQL 里先算出来
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        WITH tracked AS (
            SELECT o.id, o.po_no, o.supplier_id,
                   COALESCE(o.expected_date, o.delivery_date, o.order_date) AS promised,
                   COALESCE(l.ordered, 0) AS ordered_qty,
                   COALESCE(r.received, 0) AS received_qty
            FROM scm.purchase_orders o
            LEFT JOIN LATERAL (
                SELECT SUM(i.quantity) AS ordered
                FROM scm.purchase_order_items i
                WHERE i.order_id = o.id AND i.deleted_at IS NULL
            ) l ON TRUE
            LEFT JOIN LATERAL (
                SELECT SUM(m.quantity) AS received
                FROM scm.wms_inventory_movement_snapshots m
                JOIN scm.wms_inbound_order_snapshots s ON s.id = m.reference_id
                WHERE m.movement_type = 'purchase_in'
                  AND m.reference_type = 'inbound_order'
                  AND m.deleted_at IS NULL AND s.deleted_at IS NULL
                  AND s.purchase_order_id = o.id
            ) r ON TRUE
            WHERE o.tenant_id = $1::uuid AND o.deleted_at IS NULL
              AND o.status NOT IN ('draft', 'pending', 'rejected', 'cancelled', 'closed', 'completed')
              AND (COALESCE(l.ordered, 0) - COALESCE(r.received, 0)) > 0.0005
        ), scored AS (
            SELECT t.*,
                   GREATEST((CURRENT_DATE - t.promised::date), 0) AS overdue_days
            FROM tracked t
            WHERE t.promised IS NOT NULL
        )
        SELECT sc.supplier_id,
               COALESCE(s.name, '未登记供应商') AS supplier_name,
               COUNT(*)::bigint AS tracked_orders,
               COUNT(*) FILTER (WHERE sc.overdue_days > 0)::bigint AS overdue_orders,
               COALESCE(MAX(sc.overdue_days), 0)::bigint AS max_overdue_days,
               COALESCE(AVG(NULLIF(sc.overdue_days, 0)), 0)::float8 AS avg_overdue_days,
               COUNT(*) FILTER (WHERE sc.overdue_days > 0
                                AND EXISTS (
                                    SELECT 1 FROM scm.order_delay_followups f
                                    WHERE f.order_id = sc.id AND f.action = 'promise'
                                ))::bigint AS broken_promises,
               COALESCE((
                   SELECT COUNT(*) FROM scm.order_delay_followups f
                   JOIN scm.purchase_orders po2 ON po2.id = f.order_id
                   WHERE f.action = 'urge' AND f.deleted_at IS NULL AND po2.supplier_id = sc.supplier_id
               ), 0)::bigint AS urge_count,
               COALESCE((
                   SELECT COUNT(*) FROM scm.order_delay_followups f
                   JOIN scm.purchase_orders po2 ON po2.id = f.order_id
                   WHERE f.action = 'promise' AND f.deleted_at IS NULL AND po2.supplier_id = sc.supplier_id
               ), 0)::bigint AS promise_count,
               (ARRAY_AGG(sc.po_no ORDER BY sc.overdue_days DESC))[1] AS worst_po_no
        FROM scored sc
        LEFT JOIN scm.suppliers s ON s.id = sc.supplier_id AND s.deleted_at IS NULL
        GROUP BY sc.supplier_id, s.name
        ORDER BY max_overdue_days DESC, overdue_orders DESC
        LIMIT 200
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("交期可靠性查询失败: {}", e);
            return ApiResponse::from(TopemsError::internal("交期可靠性查询失败", e));
        }
    };

    let only_risk = q.only.as_deref() == Some("risk");
    let mut out: Vec<ReliabilityRow> = Vec::new();
    let (mut total_suppliers, mut total_orders, mut total_overdue) = (0_i64, 0_i64, 0_i64);
    let (mut broken_suppliers, mut risky_suppliers) = (0_i64, 0_i64);

    for r in rows {
        let tracked: i64 = r.try_get("tracked_orders").unwrap_or(0);
        let overdue: i64 = r.try_get("overdue_orders").unwrap_or(0);
        let broken: i64 = r.try_get("broken_promises").unwrap_or(0);
        let max_days: i64 = r.try_get("max_overdue_days").unwrap_or(0);
        let urges: i64 = r.try_get("urge_count").unwrap_or(0);
        let level = reliability_level(tracked, overdue, broken, max_days);
        total_suppliers += 1;
        total_orders += tracked;
        total_overdue += overdue;
        match level {
            ReliabilityLevel::Broken => broken_suppliers += 1,
            ReliabilityLevel::Risky => risky_suppliers += 1,
            _ => {}
        }
        if only_risk && matches!(level, ReliabilityLevel::Reliable | ReliabilityLevel::Watch) {
            continue;
        }
        out.push(ReliabilityRow {
            supplier_id: r
                .try_get::<Option<uuid::Uuid>, _>("supplier_id")
                .ok()
                .flatten()
                .map(|v| v.to_string()),
            supplier_name: r.try_get("supplier_name").unwrap_or_default(),
            tracked_orders: tracked,
            overdue_orders: overdue,
            overdue_rate: overdue_rate(overdue, tracked),
            max_overdue_days: max_days,
            avg_overdue_days: (r.try_get::<f64, _>("avg_overdue_days").unwrap_or(0.0) * 10.0)
                .round()
                / 10.0,
            urge_count: urges,
            promise_count: r.try_get("promise_count").unwrap_or(0),
            broken_promises: broken,
            level: match level {
                ReliabilityLevel::Reliable => "reliable",
                ReliabilityLevel::Watch => "watch",
                ReliabilityLevel::Risky => "risky",
                ReliabilityLevel::Broken => "broken",
            }
            .to_string(),
            hint: reliability_hint(level, tracked, overdue, broken, urges, max_days),
            worst_po_no: r.try_get("worst_po_no").ok().flatten(),
            worst_overdue_days: max_days,
        });
    }

    let hint = if total_orders == 0 {
        "没有在追踪的订单，交期无从判断".to_string()
    } else if broken_suppliers > 0 || risky_suppliers > 0 {
        format!(
            "{} 家在跟踪，{total_overdue} 单逾期；{broken_suppliers} 家改期还爽约、{risky_suppliers} 家逾期成常态",
            total_suppliers
        )
    } else if total_overdue > 0 {
        format!(
            "{} 家在跟踪，{total_overdue} 单逾期，暂时都还救得回来",
            total_suppliers
        )
    } else {
        format!("{} 家 {total_orders} 单都没超期", total_suppliers)
    };

    ApiResponse::success(
        ReliabilityBoard {
            suppliers: total_suppliers,
            tracked_orders: total_orders,
            overdue_orders: total_overdue,
            broken_suppliers,
            risky_suppliers,
            rows: out,
            hint,
        },
        "交期可靠性已加载",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_promise_outranks_rate() {
        assert_eq!(reliability_level(3, 1, 1, 2), ReliabilityLevel::Broken);
    }

    #[test]
    fn high_rate_or_long_delay_is_risky() {
        assert_eq!(reliability_level(5, 2, 0, 3), ReliabilityLevel::Risky);
        assert_eq!(reliability_level(10, 1, 0, 20), ReliabilityLevel::Risky);
    }

    #[test]
    fn single_late_order_is_watch() {
        assert_eq!(reliability_level(10, 1, 0, 5), ReliabilityLevel::Watch);
        assert_eq!(reliability_level(10, 0, 0, 0), ReliabilityLevel::Reliable);
    }

    #[test]
    fn tiny_sample_does_not_trigger_risky_by_rate() {
        assert_eq!(reliability_level(1, 1, 0, 4), ReliabilityLevel::Watch);
        assert_eq!(reliability_level(2, 2, 0, 4), ReliabilityLevel::Watch);
        assert_eq!(reliability_level(3, 2, 0, 4), ReliabilityLevel::Risky);
    }

    #[test]
    fn rate_rounds_to_one_decimal() {
        assert_eq!(overdue_rate(1, 3), 33.3);
        assert_eq!(overdue_rate(0, 0), 0.0);
    }

    #[test]
    fn broken_hint_tells_what_to_do() {
        let h = reliability_hint(ReliabilityLevel::Broken, 4, 2, 1, 3, 9);
        assert!(h.contains("换供"), "{h}");
    }
}
