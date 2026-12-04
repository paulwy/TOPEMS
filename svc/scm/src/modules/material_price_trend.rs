//! 物料价格走势（T169）。
//!
//! T165 比的是「同一物料不同供应商此刻的价差」，T164 比的是「订单价对不对得上合同价」。
//! 采购谈价时真正要回答的第三个问题是时间维度：**这个料最近是不是在涨、涨了几轮、涨了多少**。
//! 表里只有零散成交价，没人愿意自己去翻历史单。
//!
//! 本模块按物料把历史成交价串成一条序列，给出：
//! - 最近成交价、上一次成交价与涨跌幅；
//! - 连续同向变动次数（连涨 / 连跌）；
//! - 区间最低 / 最高价与振幅；
//! - 成交笔数、累计数量、最近一次供应商与日期。
//!
//! 口径：
//! - 只取已承诺订单（排除 draft / pending / rejected / cancelled），closed 算历史成交；
//! - 物料按名称归一化后**完全相等**分组（与 T165 一致，不做包含匹配，
//!   否则「联调件」「联调伺服」会被并成一条假曲线）；
//! - 价格序列按 (order_date, created_at) 升序，同日多单按创建顺序；
//! - 同一物料同一日期多笔时逐笔保留，不做日均摊平——谈判看的是每一笔成交。

use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use super::contract_item_execution::normalize_name;
use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

/// 少于两笔成交无法判断走势。
const MIN_POINTS: usize = 2;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/price-trend", get(board))
}

/// 单笔成交。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PricePoint {
    pub order_no: String,
    pub order_date: Option<String>,
    pub unit_price: f64,
    pub quantity: f64,
    pub supplier_name: String,
    pub changed_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendRow {
    pub item_name: String,
    pub points: Vec<PricePoint>,
    pub last_price: f64,
    pub prev_price: Option<f64>,
    pub change_pct: Option<f64>,
    pub first_price: f64,
    pub min_price: f64,
    pub max_price: f64,
    pub amplitude_pct: f64,
    pub streak: i64,
    pub trend: String,
    pub order_count: i64,
    pub total_quantity: f64,
    pub last_supplier: String,
    pub last_date: Option<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendBoard {
    pub rows: Vec<TrendRow>,
    pub total_items: i64,
    pub rising: i64,
    pub falling: i64,
    pub flat: i64,
    pub max_change_pct: f64,
    pub days: i64,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
pub struct TrendQuery {
    /// 回溯天数，默认 365。
    pub days: Option<i64>,
    /// 物料名关键字过滤。
    pub item: Option<String>,
}

/// 趋势判定：涨跌幅在 ±2% 内算平。
#[must_use]
pub fn trend_of(change_pct: f64) -> &'static str {
    if change_pct > 2.0 {
        "up"
    } else if change_pct < -2.0 {
        "down"
    } else {
        "flat"
    }
}

/// 从序列尾部往回的连续同向笔数（平盘中断）。
fn streak_of(prices: &[f64]) -> i64 {
    if prices.len() < 2 {
        return 0;
    }
    let mut streak = 0_i64;
    let mut dir = 0_i8;
    for w in prices.windows(2).rev() {
        let (a, b) = (w[0], w[1]);
        if b > a {
            if dir < 0 {
                break;
            }
            dir = 1;
        } else if b < a {
            if dir > 0 {
                break;
            }
            dir = -1;
        } else {
            break;
        }
        streak += 1;
    }
    streak
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/price-trend",
    operation_id = "scm_purchase_orders_price_trend",
    params(
        ("days" = Option<i64>, Query, description = "回溯天数"),
        ("item" = Option<String>, Query, description = "物料名关键字")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<TrendQuery>,
) -> ApiResponse<TrendBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let days = q.days.unwrap_or(365).clamp(7, 1825);
    let keyword = q.item.unwrap_or_default();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT oi.item_name,
               COALESCE(oi.unit_price, 0)::float8 AS unit_price,
               COALESCE(oi.quantity, 0)::float8 AS quantity,
               o.po_no,
               to_char(COALESCE(o.order_date, o.created_at) AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD') AS order_date,
               COALESCE(s.name, '') AS supplier_name
        FROM scm.purchase_order_items oi
        JOIN scm.purchase_orders o ON o.id = oi.order_id
        LEFT JOIN scm.suppliers s ON s.id = o.supplier_id AND s.deleted_at IS NULL
        WHERE oi.tenant_id = $1::uuid AND oi.deleted_at IS NULL
          AND o.tenant_id = $1::uuid AND o.deleted_at IS NULL
          AND o.status NOT IN ('draft', 'pending', 'rejected', 'cancelled')
          AND COALESCE(o.order_date, o.created_at) >= (CURRENT_DATE - ($2 || ' days')::interval)
        ORDER BY COALESCE(o.order_date, o.created_at), o.created_at
        LIMIT 5000
        "#
    ))
    .bind(tenant)
    .bind(days)
    .fetch_all(&mut **txn)
    .await;

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let rows = match rows {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询物料价格走势失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询物料价格走势失败", e));
        }
    };

    // 归一化名称 -> (展示名, 序列)
    let mut groups: HashMap<String, (String, Vec<PricePoint>)> = HashMap::new();
    for r in &rows {
        let raw: String = r.try_get("item_name").unwrap_or_default();
        if raw.trim().is_empty() {
            continue;
        }
        let key = normalize_name(&raw);
        if key.is_empty() {
            continue;
        }
        let point = PricePoint {
            order_no: r.try_get("po_no").unwrap_or_default(),
            order_date: r.try_get("order_date").ok(),
            unit_price: r.try_get("unit_price").unwrap_or(0.0),
            quantity: r.try_get("quantity").unwrap_or(0.0),
            supplier_name: r.try_get("supplier_name").unwrap_or_default(),
            changed_pct: None,
        };
        groups
            .entry(key)
            .or_insert_with(|| (raw.clone(), Vec::new()))
            .1
            .push(point);
    }

    let mut out: Vec<TrendRow> = Vec::new();
    for (_, (name, mut points)) in groups {
        if points.len() < MIN_POINTS {
            continue;
        }
        let prices: Vec<f64> = points.iter().map(|p| p.unit_price).collect();
        let first_price = prices[0];
        let last_price = *prices.last().unwrap_or(&0.0);
        let prev_price = if prices.len() >= 2 {
            Some(prices[prices.len() - 2])
        } else {
            None
        };
        let change_pct = prev_price.and_then(|p| {
            if p > 0.0 {
                Some((last_price - p) / p * 100.0)
            } else {
                None
            }
        });
        let min_price = prices.iter().copied().fold(f64::INFINITY, f64::min);
        let max_price = prices.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let amplitude_pct = if min_price > 0.0 {
            (max_price - min_price) / min_price * 100.0
        } else {
            0.0
        };
        let streak = streak_of(&prices);
        let trend = change_pct
            .map(|c| trend_of(c).to_string())
            .unwrap_or_else(|| "flat".to_string());

        // 逐笔涨跌幅，前端画序列时可直接标色。
        let mut last: Option<f64> = None;
        for p in &mut points {
            if let Some(before) = last {
                p.changed_pct = if before > 0.0 {
                    Some((p.unit_price - before) / before * 100.0)
                } else {
                    None
                };
            }
            last = Some(p.unit_price);
        }

        let total_quantity: f64 = points.iter().map(|p| p.quantity).sum();
        let order_count = count_i64(points.len());
        let last_point = points.last().cloned();
        let last_supplier = last_point
            .as_ref()
            .map(|p| p.supplier_name.clone())
            .unwrap_or_default();
        let last_date = last_point.as_ref().and_then(|p| p.order_date.clone());

        if !keyword.is_empty() && !name.contains(&keyword) {
            continue;
        }

        let hint = match trend.as_str() {
            "up" => format!(
                "较上一笔涨 {:.1}%，{}，区间 {:.2}–{:.2}",
                change_pct.unwrap_or(0.0),
                if streak > 1 {
                    format!("连涨 {streak} 笔")
                } else {
                    "单笔上调".to_string()
                },
                min_price,
                max_price
            ),
            "down" => format!(
                "较上一笔降 {:.1}%，{}，区间 {:.2}–{:.2}",
                change_pct.unwrap_or(0.0).abs(),
                if streak > 1 {
                    format!("连跌 {streak} 笔")
                } else {
                    "单笔下调".to_string()
                },
                min_price,
                max_price
            ),
            _ => format!(
                "近 {} 笔基本走平（振幅 {:.1}%），当前 {:.2}",
                order_count, amplitude_pct, last_price
            ),
        };

        out.push(TrendRow {
            item_name: name,
            points,
            last_price,
            prev_price,
            change_pct,
            first_price,
            min_price,
            max_price,
            amplitude_pct,
            streak,
            trend,
            order_count,
            total_quantity,
            last_supplier,
            last_date,
            hint,
        });
    }

    out.sort_by(|a, b| {
        b.change_pct
            .unwrap_or(0.0)
            .partial_cmp(&a.change_pct.unwrap_or(0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(
                b.amplitude_pct
                    .partial_cmp(&a.amplitude_pct)
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
    });

    let rising = count_i64(out.iter().filter(|r| r.trend == "up").count());
    let falling = count_i64(out.iter().filter(|r| r.trend == "down").count());
    let flat = count_i64(out.iter().filter(|r| r.trend == "flat").count());
    let max_change_pct = out
        .iter()
        .filter_map(|r| r.change_pct)
        .fold(0.0_f64, |m, v| if v.abs() > m.abs() { v } else { m });

    let hint = format!(
        "近 {} 天 {} 个物料可看走势：上涨 {}、下跌 {}、走平 {}；单笔最大变动 {:.1}%",
        days,
        out.len(),
        rising,
        falling,
        flat,
        max_change_pct
    );

    ApiResponse::success(
        TrendBoard {
            total_items: count_i64(out.len()),
            rising,
            falling,
            flat,
            max_change_pct,
            days,
            hint,
            rows: out,
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trend_bands_use_two_percent() {
        assert_eq!(trend_of(2.01), "up");
        assert_eq!(trend_of(2.0), "flat");
        assert_eq!(trend_of(-2.5), "down");
        assert_eq!(trend_of(0.0), "flat");
    }

    #[test]
    fn streak_counts_consecutive_moves() {
        assert_eq!(streak_of(&[10.0, 11.0, 12.0, 13.0]), 3);
        assert_eq!(streak_of(&[13.0, 12.0, 11.0]), 2);
        assert_eq!(streak_of(&[10.0, 11.0, 11.0]), 0);
        assert_eq!(streak_of(&[10.0, 11.0, 10.5]), 1);
        assert_eq!(streak_of(&[10.0]), 0);
    }
}
