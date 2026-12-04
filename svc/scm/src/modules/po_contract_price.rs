//! 订单价 vs 合同价逐行体检（T164）。
//!
//! T145 的 `po_price_board` 拿订单价去比「历史成交均价」，回答的是「这次是不是比上次贵」；
//! T153 的下单硬校验管的是额度、有效期这类整单口径，看不到单行贵没贵。
//! 真正有约束力的是**合同承诺价**：合同签了 45 元/件，订单却按 432 元下，
//! 这就是既超价又超合同，谁都没拦、也没人看见。
//!
//! 本模块逐行把订单明细的单价对上生效合同里的同名明细，给出：
//! - 参考合同价（同供应商优先，多条取交期最晚的一版）；
//! - 偏离度、这次多付了多少钱（数量 × 正价差）；
//! - 分档：严重超合同价 / 高于合同价 / 持平 / 低于合同价 / 无合同价参考；
//! 汇总口径给出超价条数、超付金额与最大涨幅，供采购与财务在付款前先看一眼。
//!
//! 口径说明：
//! - 订单侧只看已承诺的订单（排除 draft / pending / rejected / cancelled）；
//! - 合同侧只看 approved / active 且未过期的合同；
//! - `purchase_order_items` 没有 `product_code`，物料只能按名称归一化匹配
//!   （复用 `contract_item_execution` 的归一与包含规则），这是权宜口径；
//! - 合同明细没填价（<=0）不算参考价，归到「无合同价参考」，不判超价。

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

use super::contract_item_execution::name_matches;
use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

/// 容忍带：±2% 以内算持平（四舍五入与尾差不算问题）。
const TOLERANCE_PCT: f64 = 2.0;
/// 超过合同价 30% 视为严重超价。
const HIGH_PCT: f64 = 30.0;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/contract-price-check", get(board))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PriceStatus {
    /// 与合同价持平
    Ok,
    /// 高于合同价，但仍在容忍带外、严重线内
    Over,
    /// 远高于合同价
    High,
    /// 低于合同价
    Under,
    /// 生效合同里找不到同名明细，或合同明细没填价
    NoReference,
}

impl PriceStatus {
    fn risk(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Over | Self::NoReference => "medium",
            Self::Ok | Self::Under => "ok",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Ok => "与合同价持平",
            Self::Over => "高于合同价",
            Self::High => "严重超合同价",
            Self::Under => "低于合同价",
            Self::NoReference => "无合同价参考",
        }
    }
}

/// 偏离度（%）：参考价为 0 或缺失时返回 None。
#[must_use]
pub fn deviation_pct(unit_price: f64, ref_price: f64) -> Option<f64> {
    if ref_price <= 0.0 {
        return None;
    }
    Some((unit_price - ref_price) / ref_price * 100.0)
}

#[must_use]
pub fn classify(unit_price: f64, ref_price: Option<f64>) -> PriceStatus {
    let Some(reference) = ref_price.filter(|r| *r > 0.0) else {
        return PriceStatus::NoReference;
    };
    let Some(pct) = deviation_pct(unit_price, reference) else {
        return PriceStatus::NoReference;
    };
    if pct > HIGH_PCT {
        PriceStatus::High
    } else if pct > TOLERANCE_PCT {
        PriceStatus::Over
    } else if pct < -TOLERANCE_PCT {
        PriceStatus::Under
    } else {
        PriceStatus::Ok
    }
}

/// 这次多付的钱：只有高于合同价的部分才算，负数不冲抵其它行。
#[must_use]
pub fn overpaid(unit_price: f64, ref_price: Option<f64>, qty: f64) -> f64 {
    let Some(reference) = ref_price.filter(|r| *r > 0.0) else {
        return 0.0;
    };
    let diff = unit_price - reference;
    if diff <= 0.0 || qty <= 0.0 {
        return 0.0;
    }
    diff * qty
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    /// 只看高于合同价的明细。
    pub over: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceRow {
    pub order_id: String,
    pub po_no: String,
    pub status: String,
    pub line_no: i64,
    pub item_name: String,
    pub supplier_name: Option<String>,
    pub quantity: f64,
    pub unit_price: f64,
    pub line_amount: f64,
    pub ref_price: Option<f64>,
    pub ref_contract_no: Option<String>,
    pub same_supplier: bool,
    pub deviation_pct: Option<f64>,
    pub overpaid: f64,
    pub price_status: String,
    pub price_label: String,
    pub risk: String,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceComplianceBoard {
    pub rows: Vec<PriceRow>,
    pub total_lines: i64,
    pub high: i64,
    pub over: i64,
    pub under: i64,
    pub ok: i64,
    pub no_reference: i64,
    pub overpaid_amount: f64,
    pub ordered_amount: f64,
    pub max_deviation_pct: f64,
    pub hint: String,
}

struct ContractRef {
    contract_no: String,
    supplier_id: String,
    product_name: String,
    unit_price: f64,
    rank_date: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/contract-price-check",
    operation_id = "scm_purchase_orders_contract_price_check",
    params(("over" = Option<bool>, Query, description = "只看高于合同价的明细")),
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
) -> ApiResponse<PriceComplianceBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let over_only = q.over.unwrap_or(false);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let contract_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT c.contract_no,
               COALESCE(c.supplier_id, '') AS supplier_id,
               COALESCE(ci.product_name, '') AS product_name,
               COALESCE(ci.unit_price, 0)::float8 AS unit_price,
               COALESCE(ci.delivery_date::text, to_char(c.sign_date, 'YYYY-MM-DD'), '') AS rank_date
        FROM scm.purchase_contract_items ci
        JOIN scm.purchase_contracts c ON c.id = ci.contract_id
        WHERE ci.tenant_id = $1::uuid AND ci.deleted_at IS NULL
          AND c.tenant_id = $1::uuid AND c.deleted_at IS NULL
          AND c.status IN ('approved', 'active')
          AND (c.expiry_date IS NULL OR c.expiry_date >= CURRENT_DATE)
        LIMIT 4000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let order_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT o.id::text AS order_id,
               o.po_no,
               o.status,
               COALESCE(o.supplier_id::text, '') AS supplier_id,
               s.name AS supplier_name,
               COALESCE(oi.line_no, 0) AS line_no,
               COALESCE(oi.item_name, '') AS item_name,
               COALESCE(oi.quantity, 0)::float8 AS quantity,
               COALESCE(oi.unit_price, 0)::float8 AS unit_price,
               COALESCE(oi.total_price, 0)::float8 AS line_amount
        FROM scm.purchase_order_items oi
        JOIN scm.purchase_orders o ON o.id = oi.order_id
        LEFT JOIN scm.suppliers s ON s.id = o.supplier_id AND s.deleted_at IS NULL
        WHERE oi.tenant_id = $1::uuid AND oi.deleted_at IS NULL
          AND o.tenant_id = $1::uuid AND o.deleted_at IS NULL
          AND o.status NOT IN ('draft', 'pending', 'rejected', 'cancelled')
        ORDER BY o.po_no ASC, oi.line_no ASC
        LIMIT 4000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let (contract_rows, order_rows) = match (contract_rows, order_rows) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => {
            tracing::error!("查询订单合同价体检失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询订单合同价体检失败", e));
        }
    };

    let mut refs: Vec<ContractRef> = Vec::with_capacity(contract_rows.len());
    for r in contract_rows {
        refs.push(ContractRef {
            contract_no: r.try_get("contract_no").unwrap_or_default(),
            supplier_id: r.try_get("supplier_id").unwrap_or_default(),
            product_name: r.try_get("product_name").unwrap_or_default(),
            unit_price: r.try_get("unit_price").unwrap_or(0.0),
            rank_date: r.try_get("rank_date").unwrap_or_default(),
        });
    }

    // 名称 → 合同明细下标，避免逐行全表扫
    let mut by_name: Vec<usize> = (0..refs.len()).collect();
    by_name.sort_by(|a, b| refs[*a].product_name.cmp(&refs[*b].product_name));

    let mut rows = Vec::with_capacity(order_rows.len());
    let mut high = 0_i64;
    let mut over = 0_i64;
    let mut under = 0_i64;
    let mut ok = 0_i64;
    let mut no_reference = 0_i64;
    let mut overpaid_amount = 0.0_f64;
    let mut ordered_amount = 0.0_f64;
    let mut max_pct = 0.0_f64;

    for r in order_rows {
        let item_name: String = r.try_get("item_name").unwrap_or_default();
        let supplier_id: String = r.try_get("supplier_id").unwrap_or_default();
        let unit_price: f64 = r.try_get("unit_price").unwrap_or(0.0);
        let quantity: f64 = r.try_get("quantity").unwrap_or(0.0);
        let line_amount: f64 = r.try_get("line_amount").unwrap_or(0.0);

        // 候选：同名的合同明细；同供应商优先，同名多条取交期最晚的一版
        let mut best: Option<&ContractRef> = None;
        let mut best_rank: (i32, String) = (-1, String::new());
        for idx in &by_name {
            let c = &refs[*idx];
            if c.unit_price <= 0.0 || !name_matches(&item_name, &c.product_name) {
                continue;
            }
            let same = !supplier_id.is_empty() && c.supplier_id == supplier_id;
            let rank = (i32::from(same), c.rank_date.clone());
            if rank > best_rank {
                best_rank = rank;
                best = Some(c);
            }
        }

        let ref_price = best.map(|c| c.unit_price);
        let status = classify(unit_price, ref_price);
        let pct = ref_price.and_then(|p| deviation_pct(unit_price, p));
        let paid = overpaid(unit_price, ref_price, quantity);
        let same_supplier = best_rank.0 > 0;

        match status {
            PriceStatus::High => high += 1,
            PriceStatus::Over => over += 1,
            PriceStatus::Under => under += 1,
            PriceStatus::Ok => ok += 1,
            PriceStatus::NoReference => no_reference += 1,
        }
        overpaid_amount += paid;
        ordered_amount += line_amount;
        if let Some(p) = pct {
            if p > max_pct {
                max_pct = p;
            }
        }

        let mut hint = match status {
            PriceStatus::High => format!(
                "高出合同价 {:.1}%，本行多付 {:.2}",
                pct.unwrap_or(0.0),
                paid
            ),
            PriceStatus::Over => {
                format!("高于合同价 {:.1}%，确认是否有调价依据", pct.unwrap_or(0.0))
            }
            PriceStatus::Under => format!("低于合同价 {:.1}%", pct.unwrap_or(0.0).abs()),
            PriceStatus::Ok => "与合同价一致".to_string(),
            PriceStatus::NoReference => {
                if best.is_some() {
                    "合同明细未填单价，无法比对".to_string()
                } else {
                    "生效合同里没有同名明细".to_string()
                }
            }
        };
        if best.is_some() && !same_supplier {
            hint.push_str("（参考价为同类合同价，非同供应商）");
        }

        rows.push(PriceRow {
            order_id: r.try_get("order_id").unwrap_or_default(),
            po_no: r.try_get("po_no").unwrap_or_default(),
            status: r.try_get("status").unwrap_or_default(),
            line_no: r.try_get("line_no").unwrap_or(0),
            item_name,
            supplier_name: r.try_get("supplier_name").ok(),
            quantity,
            unit_price,
            line_amount,
            ref_price,
            ref_contract_no: best.map(|c| c.contract_no.clone()),
            same_supplier,
            deviation_pct: pct,
            overpaid: paid,
            price_status: match status {
                PriceStatus::Ok => "ok",
                PriceStatus::Over => "over",
                PriceStatus::High => "high",
                PriceStatus::Under => "under",
                PriceStatus::NoReference => "noReference",
            }
            .to_string(),
            price_label: status.label().to_string(),
            risk: status.risk().to_string(),
            hint,
        });
    }

    if over_only {
        rows.retain(|r| r.price_status == "over" || r.price_status == "high");
    }

    let hint = format!(
        "{} 条订单明细：严重超合同价 {}、高于合同价 {}、低于合同价 {}、持平 {}、无合同价参考 {}；超付 {:.2} 元，最大涨幅 {:.1}%",
        rows.len(),
        high,
        over,
        under,
        ok,
        no_reference,
        overpaid_amount,
        max_pct
    );

    ApiResponse::success(
        PriceComplianceBoard {
            total_lines: count_i64(rows.len()),
            high,
            over,
            under,
            ok,
            no_reference,
            overpaid_amount,
            ordered_amount,
            max_deviation_pct: max_pct,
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
    fn tolerance_band_counts_as_ok() {
        assert_eq!(classify(101.9, Some(100.0)), PriceStatus::Ok);
        assert_eq!(classify(98.2, Some(100.0)), PriceStatus::Ok);
        assert_eq!(classify(100.0, Some(100.0)), PriceStatus::Ok);
    }

    #[test]
    fn over_and_high_are_split_by_30_pct() {
        assert_eq!(classify(110.0, Some(100.0)), PriceStatus::Over);
        assert_eq!(classify(130.0, Some(100.0)), PriceStatus::Over);
        assert_eq!(classify(130.1, Some(100.0)), PriceStatus::High);
        assert_eq!(classify(432.0, Some(45.0)), PriceStatus::High);
    }

    #[test]
    fn under_price_never_shows_as_risk() {
        let s = classify(80.0, Some(100.0));
        assert_eq!(s, PriceStatus::Under);
        assert_eq!(s.risk(), "ok");
    }

    #[test]
    fn missing_or_zero_reference_is_no_reference() {
        assert_eq!(classify(500.0, None), PriceStatus::NoReference);
        assert_eq!(classify(500.0, Some(0.0)), PriceStatus::NoReference);
        assert_eq!(classify(500.0, Some(-1.0)), PriceStatus::NoReference);
    }

    #[test]
    fn overpaid_only_counts_positive_gap() {
        assert!((overpaid(432.0, Some(45.0), 20.0) - 7740.0).abs() < 1e-6);
        assert_eq!(overpaid(40.0, Some(45.0), 20.0), 0.0);
        assert_eq!(overpaid(432.0, None, 20.0), 0.0);
    }
}
