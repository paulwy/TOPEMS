//! 同料多供应商价差体检（T165）。
//!
//! T145 拿订单价比「历史成交均价」，回答的是「这次比上次贵」；T164 比的是「合同承诺价」；
//! T88 盯的是同一物料随时间的悄悄上涨。三个都在**时间轴**上看价，没人看**横轴**：
//! 同一个物料，A 家 1000、B 家 3000，同时都在下单，台账里两行并排放着却谁也不报警。
//!
//! 本模块把一个物料在窗口内各供应商的成交价横着排开，给出：
//! - 供应商数、最低价/最高价、价差幅度；
//! - 最优供应商（最低价那家）与最贵那家；
//! - 按最低价重算能省多少（各家成交量 × 各自价差，只累加正数）；
//! 分档：价差 >= 30% 高危、10%–30% 关注、< 10% 正常；
//! 只有一家供应商的物料不判价差（单源无从对比），单列「单源」。
//!
//! 口径：
//! - 只用已承诺订单（排除 draft / pending / rejected / cancelled）；
//! - 同一物料按 `item_name` 归一化后**完全相等**分组（不做包含匹配，避免把
//!   「联调件」和「联调伺服」误并成一组）；
//! - 每家供应商取窗口内**最近一笔**成交单价作为当前价，避免历史低价把价差做大。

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

/// 价差高危线（%）。
const HIGH_SPREAD_PCT: f64 = 30.0;
/// 价差关注线（%）。
const WATCH_SPREAD_PCT: f64 = 10.0;
/// 默认回看窗口（天）。
const DEFAULT_DAYS: i32 = 365;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/material-price-spread", get(board))
}

#[must_use]
pub fn spread_pct(min_price: f64, max_price: f64) -> f64 {
    if min_price <= 0.0 {
        return 0.0;
    }
    (max_price - min_price) / min_price * 100.0
}

/// 分档：单供应商不判，其余按价差幅度。
#[must_use]
pub fn risk_of(supplier_count: usize, spread: f64) -> &'static str {
    if supplier_count < 2 {
        return "single";
    }
    if spread >= HIGH_SPREAD_PCT {
        "high"
    } else if spread >= WATCH_SPREAD_PCT {
        "medium"
    } else {
        "ok"
    }
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    /// 回看天数，默认 365。
    pub days: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierPrice {
    pub supplier_name: String,
    pub unit_price: f64,
    pub quantity: f64,
    pub last_order_date: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpreadRow {
    pub item_name: String,
    pub supplier_count: i64,
    pub min_price: f64,
    pub max_price: f64,
    pub spread_pct: f64,
    pub total_quantity: f64,
    pub total_amount: f64,
    pub potential_saving: f64,
    pub best_supplier: String,
    pub worst_supplier: String,
    pub risk: String,
    pub hint: String,
    pub suppliers: Vec<SupplierPrice>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpreadBoard {
    pub rows: Vec<SpreadRow>,
    pub total_items: i64,
    pub high: i64,
    pub medium: i64,
    pub ok: i64,
    pub single: i64,
    pub potential_saving: f64,
    pub comparable_amount: f64,
    pub max_spread_pct: f64,
    pub days: i32,
    pub hint: String,
}

struct Deal {
    supplier_id: String,
    supplier_name: String,
    unit_price: f64,
    quantity: f64,
    order_date: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/material-price-spread",
    operation_id = "scm_purchase_orders_material_price_spread",
    params(("days" = Option<i32>, Query, description = "回看天数，默认 365")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<SpreadBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let days = q.days.unwrap_or(DEFAULT_DAYS).clamp(1, 3650);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let deals = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(NULLIF(o.supplier_id::text, ''), '') AS supplier_id,
               COALESCE(s.name, '') AS supplier_name,
               COALESCE(oi.item_name, '') AS item_name,
               COALESCE(oi.unit_price, 0)::float8 AS unit_price,
               COALESCE(oi.quantity, 0)::float8 AS quantity,
               COALESCE(to_char(o.order_date, 'YYYY-MM-DD'), '') AS order_date
        FROM scm.purchase_order_items oi
        JOIN scm.purchase_orders o ON o.id = oi.order_id
        LEFT JOIN scm.suppliers s ON s.id = o.supplier_id AND s.deleted_at IS NULL
        WHERE oi.tenant_id = $1::uuid AND oi.deleted_at IS NULL
          AND o.tenant_id = $1::uuid AND o.deleted_at IS NULL
          AND o.status NOT IN ('draft', 'pending', 'rejected', 'cancelled')
          AND o.order_date >= CURRENT_DATE - ($2::int || ' days')::interval
        ORDER BY oi.item_name ASC, o.order_date ASC, o.created_at ASC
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

    let deals = match deals {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询同料价差失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询同料价差失败", e));
        }
    };

    // 物料（归一化名）→ 供应商 → 最近一笔
    let mut groups: HashMap<String, (String, HashMap<String, Deal>)> = HashMap::new();
    for r in deals {
        let item_name: String = r.try_get("item_name").unwrap_or_default();
        let key = normalize_name(&item_name);
        if key.is_empty() {
            continue;
        }
        let unit_price: f64 = r.try_get("unit_price").unwrap_or(0.0);
        if unit_price <= 0.0 {
            continue;
        }
        let supplier_id: String = r.try_get("supplier_id").unwrap_or_default();
        let entry = groups
            .entry(key)
            .or_insert_with(|| (item_name.clone(), HashMap::new()));
        let supplier_key = if supplier_id.is_empty() {
            "unknown".to_string()
        } else {
            supplier_id
        };
        // 已按 (下单日, 建单时间) 升序，后写覆盖前写即「最近一笔」
        entry.1.insert(
            supplier_key,
            Deal {
                supplier_id: r.try_get("supplier_id").unwrap_or_default(),
                supplier_name: r.try_get("supplier_name").unwrap_or_default(),
                unit_price,
                quantity: r.try_get("quantity").unwrap_or(0.0),
                order_date: r.try_get("order_date").unwrap_or_default(),
            },
        );
    }

    let mut rows: Vec<SpreadRow> = Vec::with_capacity(groups.len());
    let mut high = 0_i64;
    let mut medium = 0_i64;
    let mut ok = 0_i64;
    let mut single = 0_i64;
    let mut potential_saving = 0.0_f64;
    let mut comparable_amount = 0.0_f64;
    let mut max_spread = 0.0_f64;

    for (_, (item_name, by_supplier)) in groups {
        let mut listed: Vec<&Deal> = by_supplier.values().collect();
        listed.sort_by(|a, b| {
            a.unit_price
                .partial_cmp(&b.unit_price)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let count = listed.len();
        let min_price = listed.first().map(|d| d.unit_price).unwrap_or(0.0);
        let max_price = listed.last().map(|d| d.unit_price).unwrap_or(0.0);
        let spread = spread_pct(min_price, max_price);
        let risk = risk_of(count, spread);

        let total_quantity: f64 = listed.iter().map(|d| d.quantity).sum();
        let total_amount: f64 = listed.iter().map(|d| d.unit_price * d.quantity).sum();
        let saving: f64 = listed
            .iter()
            .map(|d| ((d.unit_price - min_price) * d.quantity).max(0.0))
            .sum();

        match risk {
            "high" => high += 1,
            "medium" => medium += 1,
            "single" => single += 1,
            _ => ok += 1,
        }
        if count >= 2 {
            potential_saving += saving;
            comparable_amount += total_amount;
            if spread > max_spread {
                max_spread = spread;
            }
        }

        let best = listed.first();
        let worst = listed.last();
        let hint = if count < 2 {
            format!("仅 {} 家供应商，单源无从比价", count)
        } else if risk == "high" || risk == "medium" {
            format!(
                "{} 家供应商价差 {:.1}%，最贵 {}（{:.2}），最低 {}（{:.2}），按最低价可省 {:.2}",
                count,
                spread,
                worst
                    .map(|d| if d.supplier_name.is_empty() {
                        "未登记供应商"
                    } else {
                        d.supplier_name.as_str()
                    })
                    .unwrap_or("-"),
                max_price,
                best.map(|d| if d.supplier_name.is_empty() {
                    "未登记供应商"
                } else {
                    d.supplier_name.as_str()
                })
                .unwrap_or("-"),
                min_price,
                saving
            )
        } else {
            format!("{} 家供应商价差 {:.1}%，价差在合理区间", count, spread)
        };

        rows.push(SpreadRow {
            item_name,
            supplier_count: count_i64(count),
            min_price,
            max_price,
            spread_pct: spread,
            total_quantity,
            total_amount,
            potential_saving: saving,
            best_supplier: best.map(|d| d.supplier_name.clone()).unwrap_or_default(),
            worst_supplier: worst.map(|d| d.supplier_name.clone()).unwrap_or_default(),
            risk: risk.to_string(),
            hint,
            suppliers: listed
                .iter()
                .map(|d| SupplierPrice {
                    supplier_name: if d.supplier_name.is_empty() {
                        "未登记".to_string()
                    } else {
                        d.supplier_name.clone()
                    },
                    unit_price: d.unit_price,
                    quantity: d.quantity,
                    last_order_date: if d.order_date.is_empty() {
                        None
                    } else {
                        Some(d.order_date.clone())
                    },
                })
                .collect(),
        });
    }

    // 高危在前，其次关注；同档按可省金额降序
    rows.sort_by(|a, b| {
        let rank = |r: &str| match r {
            "high" => 0,
            "medium" => 1,
            "ok" => 2,
            _ => 3,
        };
        rank(&a.risk).cmp(&rank(&b.risk)).then(
            b.potential_saving
                .partial_cmp(&a.potential_saving)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });

    let hint = format!(
        "{} 个物料：价差高危 {}、关注 {}、正常 {}、单源 {}；按最低价可省 {:.2} 元，最大价差 {:.1}%",
        rows.len(),
        high,
        medium,
        ok,
        single,
        potential_saving,
        max_spread
    );

    ApiResponse::success(
        SpreadBoard {
            total_items: count_i64(rows.len()),
            high,
            medium,
            ok,
            single,
            potential_saving,
            comparable_amount,
            max_spread_pct: max_spread,
            days,
            hint,
            rows,
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_uses_min_price_as_base() {
        assert!((spread_pct(1000.0, 3000.0) - 200.0).abs() < 1e-6);
        assert!((spread_pct(100.0, 100.0)).abs() < 1e-6);
        assert_eq!(spread_pct(0.0, 100.0), 0.0);
    }

    #[test]
    fn thresholds_split_high_and_watch() {
        assert_eq!(risk_of(3, 35.0), "high");
        assert_eq!(risk_of(3, 30.0), "high");
        assert_eq!(risk_of(3, 12.0), "medium");
        assert_eq!(risk_of(3, 5.0), "ok");
    }

    #[test]
    fn single_supplier_never_flagged() {
        assert_eq!(risk_of(1, 0.0), "single");
        assert_eq!(risk_of(1, 500.0), "single");
    }
}
