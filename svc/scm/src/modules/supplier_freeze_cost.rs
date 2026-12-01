//! 冻结代价账（T115）。
//!
//! 冻结台账回答的是「谁被冻了、冻了多久」，但从没回答过「冻这一下，我们付出了多少」。
//! 代价其实散在三张表里，各自都对，合起来没人看：
//!
//! - 冻结期间被拦下的下单：`supplier_block_events`（想下单却下不了，需求被挡住）；
//! - 已经转出去的订单：`supplier_switch_executions`（把单搬到别家，多一次交接成本）；
//! - 还压在它身上的在途单：`purchase_orders`（万一停产，这批货直接暴露）。
//!
//! 这里把三者按供应商横向摊开，给一行一个「总敞口」和一句人话结论，
//! 让「继续冻着」还是「赶紧解冻/换供」这件事有数可依——而不是只看冻结天数。
//!
//! 口径：
//! - 只算当前仍处在 `frozen` 状态的冻结记录（每家取最新一条），已解冻的历史不计；
//! - 敞口 = 被拦金额 + 已转走金额 + 在途金额，三项都是钱，可以相加；
//! - 被拦与转走统计不受「近 30 天」限制，是整段冻结期内的累计。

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

use super::switch_supplier::money_cn;
use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/suppliers/freeze-cost", get(freeze_cost))
}

// ===================== 纯判定 =====================

/// 敞口分级：5 万以上必须有人拍板，1 万以上得盯着，其余记着就行。
#[must_use]
pub fn cost_level(exposure: f64) -> &'static str {
    if exposure >= 50_000.0 {
        "high"
    } else if exposure >= 10_000.0 {
        "watch"
    } else {
        "low"
    }
}

/// 冻结代价的四个口径相加：被拦 + 已转走 + 在途。
#[must_use]
pub fn exposure(blocked: f64, switched: f64, inflight: f64) -> f64 {
    let sum = blocked + switched + inflight;
    // 金额都是两位小数，避免浮点尾数把 50000.000000001 判成 high
    (sum * 100.0).round() / 100.0
}

/// 这一行该干什么：解冻、换供，还是先冻着。
///
/// 判断顺序就是动手的紧迫度：敞口大的先把在途转走；需求被反复挡住却一次没转出去，
/// 说明换供这件事一直没做；挡了生意但手上没货，解冻就能解决；什么代价都没有只是在白冻。
#[must_use]
pub fn recommend(
    cost_level: &str,
    blocked_events: i64,
    switched_orders: i64,
    inflight_orders: i64,
) -> &'static str {
    if cost_level == "high" && inflight_orders > 0 {
        return "switch";
    }
    if blocked_events >= 3 && switched_orders == 0 {
        return "switch";
    }
    if blocked_events > 0 && inflight_orders == 0 {
        return "release";
    }
    if blocked_events > 1 {
        return "switch";
    }
    if inflight_orders == 0 && switched_orders == 0 {
        return "release";
    }
    "hold"
}

/// 一行一句人话：这几天冻着，钱到底卡在哪。
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn cost_hint(
    frozen_days: i64,
    blocked_events: i64,
    blocked: f64,
    switched_orders: i64,
    switched: f64,
    inflight_orders: i64,
    inflight: f64,
) -> String {
    let days = frozen_days.max(0);
    let has_blocked = blocked_events > 0;
    let has_switched = switched_orders > 0;
    let has_inflight = inflight_orders > 0;

    let head = format!("冻结 {days} 天");
    let blocked_part = format!(
        "挡下 {blocked_events} 次下单（¥{}）",
        money_cn(blocked.max(0.0))
    );
    let switched_part = format!(
        "把 {switched_orders} 单（¥{}）转了出去",
        money_cn(switched.max(0.0))
    );
    let inflight_part = format!(
        "还有 {inflight_orders} 单（¥{}）在途",
        money_cn(inflight.max(0.0))
    );

    match (has_blocked, has_switched, has_inflight) {
        (true, true, true) => {
            format!("{head}{blocked_part}，{switched_part}，{inflight_part}")
        }
        (true, true, false) => format!("{head}{blocked_part}，{switched_part}"),
        (true, false, true) => format!("{head}{blocked_part}，{inflight_part}"),
        (false, true, true) => format!("{head}{switched_part}，{inflight_part}"),
        (true, false, false) => {
            format!("{head}{blocked_part}：需求还在原来的路上等着，没人接手")
        }
        (false, true, false) => {
            format!("{head}{switched_part}，之后没人再找它下单")
        }
        (false, false, true) => {
            format!("{head}没挡住下单也没转单，{inflight_part}：先把它收干净再谈解冻")
        }
        (false, false, false) => {
            format!("{head}既没挡住下单也没转单：代价只是等待，随时可以谈解冻")
        }
    }
}

// ===================== 输出结构 =====================

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CostSummary {
    /// 仍冻结中的家数
    pub suppliers: i64,
    pub blocked_events: i64,
    pub blocked_amount: f64,
    pub switched_orders: i64,
    pub switched_amount: f64,
    pub inflight_orders: i64,
    pub inflight_amount: f64,
    /// 全部冻结供应商的敞口合计
    pub total_exposure: f64,
    /// 敞口最高的一家及其金额，便于抬头一眼看到
    pub worst_supplier: Option<String>,
    pub worst_exposure: f64,
    /// 分级家数
    pub high_count: i64,
    pub watch_count: i64,
    pub low_count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CostRow {
    pub supplier_id: String,
    pub supplier_name: String,
    pub level: String,
    pub frozen_days: i64,
    pub blocked_events: i64,
    pub blocked_amount: f64,
    pub switched_orders: i64,
    pub switched_amount: f64,
    pub switched_to: Option<String>,
    pub inflight_orders: i64,
    pub inflight_amount: f64,
    pub exposure: f64,
    pub cost_level: String,
    pub hint: String,
    /// release / switch / hold
    pub action: String,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CostBoard {
    pub summary: CostSummary,
    pub items: Vec<CostRow>,
}

// ===================== handler =====================

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/suppliers/freeze-cost",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/scm/suppliers/freeze-cost"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn freeze_cost(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<CostBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT DISTINCT ON (r.supplier_id)
               r.supplier_id::text AS supplier_id,
               COALESCE(r.supplier_name, s.name, r.supplier_id::text) AS supplier_name,
               COALESCE(r.level, 'suspended') AS level,
               (CURRENT_DATE - r.created_at::date)::bigint AS frozen_days,
               (SELECT COUNT(*)::bigint FROM scm.supplier_block_events be
                WHERE be.supplier_id = r.supplier_id AND be.deleted_at IS NULL) AS blocked_events,
               (SELECT COALESCE(SUM(be.total_amount), 0) FROM scm.supplier_block_events be
                WHERE be.supplier_id = r.supplier_id AND be.deleted_at IS NULL)::float8 AS blocked_amount,
               (SELECT COALESCE(SUM(e.transferred_orders), 0)::bigint
                FROM scm.supplier_switch_executions e
                WHERE e.supplier_id = r.supplier_id AND e.deleted_at IS NULL
                  AND e.status = 'done') AS switched_orders,
               (SELECT COALESCE(SUM(e.transferred_amount), 0)
                FROM scm.supplier_switch_executions e
                WHERE e.supplier_id = r.supplier_id AND e.deleted_at IS NULL
                  AND e.status = 'done')::float8 AS switched_amount,
               (SELECT e.target_supplier_name FROM scm.supplier_switch_executions e
                WHERE e.supplier_id = r.supplier_id AND e.deleted_at IS NULL
                  AND e.status = 'done'
                ORDER BY e.created_at DESC LIMIT 1) AS switched_to,
               (SELECT COUNT(*)::bigint FROM scm.purchase_orders po
                WHERE po.supplier_id = r.supplier_id AND po.deleted_at IS NULL
                  AND po.status = ANY($2::text[])) AS inflight_orders,
               (SELECT COALESCE(SUM(po.total_amount), 0) FROM scm.purchase_orders po
                WHERE po.supplier_id = r.supplier_id AND po.deleted_at IS NULL
                  AND po.status = ANY($2::text[]))::float8 AS inflight_amount
        FROM scm.supplier_freeze_records r
        LEFT JOIN scm.suppliers s ON s.id = r.supplier_id
        WHERE r.tenant_id = $1::uuid AND r.deleted_at IS NULL AND r.status = 'frozen'
        ORDER BY r.supplier_id, r.created_at DESC
        "#
    ))
    .bind(tenant)
    .bind(super::supplier_freeze::INFLIGHT_STATUSES.to_vec())
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取冻结代价失败: {}", e);
            return ApiResponse::server_error("读取冻结代价失败");
        }
    };

    let mut board = CostBoard::default();
    for row in rows {
        let supplier_id: String = row.try_get("supplier_id").unwrap_or_default();
        let supplier_name: String = row.try_get("supplier_name").unwrap_or_default();
        let level = super::supplier_freeze::normalize_level(
            row.try_get::<String, _>("level").ok().as_deref(),
        )
        .to_string();
        let frozen_days: i64 = row.try_get("frozen_days").unwrap_or(0);
        let blocked_events: i64 = row.try_get("blocked_events").unwrap_or(0);
        let blocked_amount: f64 = row.try_get("blocked_amount").unwrap_or(0.0);
        let switched_orders: i64 = row.try_get("switched_orders").unwrap_or(0);
        let switched_amount: f64 = row.try_get("switched_amount").unwrap_or(0.0);
        let switched_to: Option<String> = row.try_get("switched_to").ok().flatten();
        let inflight_orders: i64 = row.try_get("inflight_orders").unwrap_or(0);
        let inflight_amount: f64 = row.try_get("inflight_amount").unwrap_or(0.0);
        let total = exposure(blocked_amount, switched_amount, inflight_amount);
        let level_tag = cost_level(total).to_string();

        board.summary.suppliers += 1;
        board.summary.blocked_events += blocked_events;
        board.summary.blocked_amount += blocked_amount;
        board.summary.switched_orders += switched_orders;
        board.summary.switched_amount += switched_amount;
        board.summary.inflight_orders += inflight_orders;
        board.summary.inflight_amount += inflight_amount;
        board.summary.total_exposure += total;
        match level_tag.as_str() {
            "high" => board.summary.high_count += 1,
            "watch" => board.summary.watch_count += 1,
            _ => board.summary.low_count += 1,
        }
        if total > board.summary.worst_exposure {
            board.summary.worst_exposure = total;
            board.summary.worst_supplier = Some(supplier_name.clone());
        }

        let action = recommend(&level_tag, blocked_events, switched_orders, inflight_orders);
        board.items.push(CostRow {
            supplier_id,
            supplier_name,
            level,
            frozen_days,
            blocked_events,
            blocked_amount,
            switched_orders,
            switched_amount,
            switched_to,
            inflight_orders,
            inflight_amount,
            exposure: total,
            cost_level: level_tag,
            action: action.to_string(),
            hint: cost_hint(
                frozen_days,
                blocked_events,
                blocked_amount,
                switched_orders,
                switched_amount,
                inflight_orders,
                inflight_amount,
            ),
        });
    }

    board.summary.total_exposure = exposure(
        board.summary.blocked_amount,
        board.summary.switched_amount,
        board.summary.inflight_amount,
    );
    board.items.sort_by(|a, b| {
        b.exposure
            .partial_cmp(&a.exposure)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    ApiResponse::success(board, "ok")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_reads_by_money() {
        assert_eq!(cost_level(0.0), "low");
        assert_eq!(cost_level(9_999.99), "low");
        assert_eq!(cost_level(10_000.0), "watch");
        assert_eq!(cost_level(49_999.99), "watch");
        assert_eq!(cost_level(50_000.0), "high");
    }

    #[test]
    fn exposure_sums_three_buckets_and_trims_float_noise() {
        assert_eq!(exposure(1.1, 2.2, 3.3), 6.6);
        assert_eq!(exposure(0.0, 0.0, 0.0), 0.0);
        assert_eq!(exposure(29_080.0, 4_281.6, 44_000.0), 77_361.6);
    }

    #[test]
    fn empty_freeze_is_cheap() {
        let h = cost_hint(3, 0, 0.0, 0, 0.0, 0, 0.0);
        assert!(h.contains("冻结 3 天"), "{h}");
        assert!(h.contains("代价只是等待"), "{h}");
    }

    #[test]
    fn blocked_only_means_demand_still_waiting() {
        let h = cost_hint(47, 4, 29_080.0, 0, 0.0, 0, 0.0);
        assert!(h.contains("挡下 4 次下单（¥29,080.00）"), "{h}");
        assert!(h.contains("没人接手"), "{h}");
    }

    #[test]
    fn all_three_buckets_show_up_in_order() {
        let h = cost_hint(0, 5, 29_080.0, 2, 4_281.6, 1, 44_000.0);
        let blocked_at = h.find("挡下 5 次").expect("blocked");
        let switched_at = h.find("转了出去").expect("switched");
        let inflight_at = h.find("在途").expect("inflight");
        assert!(blocked_at < switched_at && switched_at < inflight_at, "{h}");
        assert!(h.contains("¥4,281.60"), "{h}");
        assert!(h.contains("¥44,000.00"), "{h}");
    }

    #[test]
    fn inflight_only_tells_to_clean_up_first() {
        let h = cost_hint(9, 0, 0.0, 0, 0.0, 1, 1_000.0);
        assert!(h.contains("没挡住下单也没转单"), "{h}");
        assert!(h.contains("收干净再谈解冻"), "{h}");
    }

    #[test]
    fn big_exposure_with_inflight_goes_switch() {
        assert_eq!(recommend("high", 4, 2, 1), "switch");
        assert_eq!(recommend("high", 0, 0, 1), "switch");
    }

    #[test]
    fn repeated_blocks_without_switch_go_switch() {
        assert_eq!(recommend("watch", 3, 0, 2), "switch");
        assert_eq!(recommend("watch", 5, 0, 0), "switch");
        assert_eq!(recommend("low", 2, 0, 1), "switch");
        assert_eq!(recommend("low", 1, 0, 1), "hold");
    }

    #[test]
    fn blocked_without_inflight_can_release() {
        assert_eq!(recommend("low", 1, 0, 0), "release");
    }

    #[test]
    fn no_cost_at_all_is_pure_waiting() {
        assert_eq!(recommend("low", 0, 0, 0), "release");
        assert_eq!(recommend("low", 0, 4, 0), "hold");
        assert_eq!(recommend("low", 0, 0, 3), "hold");
    }

    #[test]
    fn negative_days_are_clamped() {
        let h = cost_hint(-2, 0, 0.0, 0, 0.0, 0, 0.0);
        assert!(h.starts_with("冻结 0 天"), "{h}");
    }
}
