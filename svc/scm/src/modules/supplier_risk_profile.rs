//! 供应商风险画像（T168）。
//!
//! T159 看覆盖与集中度、T162 看主数据缺口、T164 看订单价与合同价、T166 把订单六项信号合成一行——
//! 全部是**订单视角**：一张单哪里有问题。评审 / 年度复盘要的是反过来的问题：
//! 「这家供应商到底靠不靠谱、我们的钱有多少压在他身上、哪几类问题反复出现在他身上」。
//!
//! 本模块按供应商把在途与历史订单聚合起来，一屏给出：
//! - 采购规模：订单数、订单金额、生效合同数、合同金额；
//! - 风险命中：未挂合同订单数/金额、合同失效订单数、高于合同价行数与多付金额、
//!   无请购来源订单数、主数据未登记；
//! - 风险分与档位（高危 / 关注 / 正常），并给一句话结论用于供应商评审。
//!
//! 口径：
//! - 订单侧排除 draft / pending / rejected / cancelled，保留 closed（历史成交也算他的账）；
//! - 合同侧只算 approved / active 且未过期；
//! - 主数据以 `scm.suppliers` 为准，查不到即「未登记」（含已删除）；
//! - 价格判定沿用 T164 的名称归一化匹配与 ±2% 容忍带。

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

use super::contract_item_execution::name_matches;
use super::po_contract_price::{classify, PriceStatus};
use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

/// 风险分拿到这个数算高危。
const HIGH_SCORE: i64 = 4;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/suppliers/risk-profile", get(board))
}

#[must_use]
pub fn risk_of(score: i64) -> &'static str {
    if score >= HIGH_SCORE {
        "high"
    } else if score > 0 {
        "medium"
    } else {
        "ok"
    }
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    /// 只看有风险的供应商。
    pub risk: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierRiskRow {
    pub supplier_id: String,
    pub supplier_name: String,
    pub registered: bool,
    pub order_count: i64,
    pub order_amount: f64,
    pub contract_count: i64,
    pub contract_amount: f64,
    pub no_contract_count: i64,
    pub no_contract_amount: f64,
    pub contract_invalid_count: i64,
    pub price_above_lines: i64,
    pub overpaid_amount: f64,
    pub no_requisition_count: i64,
    pub score: i64,
    pub risk: String,
    pub flags: Vec<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierRiskBoard {
    pub rows: Vec<SupplierRiskRow>,
    pub total_suppliers: i64,
    pub high: i64,
    pub medium: i64,
    pub ok: i64,
    pub no_contract_amount: f64,
    pub overpaid_amount: f64,
    pub unregistered: i64,
    pub hint: String,
}

#[derive(Default)]
struct Agg {
    name: String,
    registered: bool,
    order_count: i64,
    order_amount: f64,
    no_contract_count: i64,
    no_contract_amount: f64,
    contract_invalid_count: i64,
    no_requisition_count: i64,
    price_above_lines: i64,
    overpaid_amount: f64,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/risk-profile",
    params(("risk" = Option<bool>, Query, description = "只看有风险的供应商")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    security(("BearerAuth" = ["scm:supplier:read"])),
    tag = "SCM/suppliers"
)]
pub(crate) async fn board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<SupplierRiskBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:supplier:read") {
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

    let order_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT o.id::text AS order_id,
               COALESCE(NULLIF(o.supplier_id::text, ''), '') AS supplier_id,
               s.name AS supplier_name,
               COALESCE(o.total_amount, 0)::float8 AS total_amount,
               COALESCE(o.contract_id::text, '') AS contract_id,
               c.status AS contract_status,
               (c.expiry_date IS NOT NULL AND c.expiry_date < CURRENT_DATE) AS contract_expired,
               COALESCE(o.requisition_id::text, '') AS requisition_id
        FROM scm.purchase_orders o
        LEFT JOIN scm.suppliers s ON s.id = o.supplier_id AND s.deleted_at IS NULL
        LEFT JOIN scm.purchase_contracts c ON c.id = o.contract_id AND c.deleted_at IS NULL
        WHERE o.tenant_id = $1::uuid AND o.deleted_at IS NULL
          AND o.status NOT IN ('draft', 'pending', 'rejected', 'cancelled')
        LIMIT 5000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let contract_stat_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(NULLIF(supplier_id, ''), '') AS supplier_id,
               COUNT(*) AS cnt,
               COALESCE(SUM(COALESCE(total_amount, 0)), 0)::float8 AS amount
        FROM scm.purchase_contracts
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND status IN ('approved', 'active')
          AND (expiry_date IS NULL OR expiry_date >= CURRENT_DATE)
        GROUP BY 1
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let price_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(NULLIF(o.supplier_id::text, ''), '') AS supplier_id,
               COALESCE(oi.item_name, '') AS item_name,
               COALESCE(oi.unit_price, 0)::float8 AS unit_price,
               COALESCE(oi.quantity, 0)::float8 AS quantity
        FROM scm.purchase_order_items oi
        JOIN scm.purchase_orders o ON o.id = oi.order_id
        WHERE oi.tenant_id = $1::uuid AND oi.deleted_at IS NULL
          AND o.tenant_id = $1::uuid AND o.deleted_at IS NULL
          AND o.status NOT IN ('draft', 'pending', 'rejected', 'cancelled')
        LIMIT 8000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let contract_item_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(ci.product_name, '') AS product_name,
               COALESCE(ci.unit_price, 0)::float8 AS unit_price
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

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let (order_rows, contract_stat_rows, price_rows, contract_item_rows) = match (
        order_rows,
        contract_stat_rows,
        price_rows,
        contract_item_rows,
    ) {
        (Ok(a), Ok(b), Ok(c), Ok(d)) => (a, b, c, d),
        (a, b, c, d) => {
            let e = a
                .err()
                .or(b.err())
                .or(c.err())
                .or(d.err())
                .unwrap_or_else(|| {
                    sqlx::Error::Protocol("supplier risk profile query failed".to_string())
                });
            tracing::error!("查询供应商风险画像失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询供应商风险画像失败", e));
        }
    };

    let mut aggs: HashMap<String, Agg> = HashMap::new();
    for r in &order_rows {
        let supplier_id: String = r.try_get("supplier_id").unwrap_or_default();
        let key = if supplier_id.is_empty() {
            "unknown".to_string()
        } else {
            supplier_id.clone()
        };
        let name: Option<String> = r.try_get("supplier_name").ok();
        let amount: f64 = r.try_get("total_amount").unwrap_or(0.0);
        let contract_id: String = r.try_get("contract_id").unwrap_or_default();
        let contract_status: String = r.try_get("contract_status").unwrap_or_default();
        let contract_expired: bool = r.try_get("contract_expired").unwrap_or(false);
        let requisition_id: String = r.try_get("requisition_id").unwrap_or_default();

        let entry = aggs.entry(key).or_default();
        if entry.name.is_empty() {
            entry.name = name.clone().unwrap_or_default();
        }
        entry.registered = name.is_some();
        entry.order_count += 1;
        entry.order_amount += amount;
        if contract_id.is_empty() {
            entry.no_contract_count += 1;
            entry.no_contract_amount += amount;
        } else if contract_expired || !matches!(contract_status.as_str(), "approved" | "active") {
            entry.contract_invalid_count += 1;
        }
        if requisition_id.is_empty() {
            entry.no_requisition_count += 1;
        }
    }

    let mut contract_stat: HashMap<String, (i64, f64)> = HashMap::new();
    for r in contract_stat_rows {
        let sid: String = r.try_get("supplier_id").unwrap_or_default();
        let key = if sid.is_empty() {
            "unknown".to_string()
        } else {
            sid
        };
        let cnt: i64 = r.try_get("cnt").unwrap_or(0);
        // total_amount 可空，SUM 结果为 NULL 时按 0 计；显式 Option 解码，避免 NULL 直接 500
        let amount_opt: Option<f64> = r.try_get("amount").ok();
        let amount = amount_opt.unwrap_or(0.0);
        contract_stat.insert(key, (cnt, amount));
    }

    let contract_items: Vec<(String, f64)> = contract_item_rows
        .iter()
        .filter_map(|r| {
            let name: String = r.try_get("product_name").ok()?;
            let price: f64 = r.try_get("unit_price").unwrap_or(0.0);
            Some((name, price))
        })
        .collect();

    for r in &price_rows {
        let supplier_id: String = r.try_get("supplier_id").unwrap_or_default();
        let key = if supplier_id.is_empty() {
            "unknown".to_string()
        } else {
            supplier_id
        };
        let Some(entry) = aggs.get_mut(&key) else {
            continue;
        };
        let item_name: String = r.try_get("item_name").unwrap_or_default();
        let unit_price: f64 = r.try_get("unit_price").unwrap_or(0.0);
        let quantity: f64 = r.try_get("quantity").unwrap_or(0.0);
        let mut best: Option<f64> = None;
        for (cname, cprice) in &contract_items {
            if *cprice <= 0.0 || !name_matches(&item_name, cname) {
                continue;
            }
            if best.map(|b| *cprice > b).unwrap_or(true) {
                best = Some(*cprice);
            }
        }
        let Some(ref_price) = best else { continue };
        if !matches!(
            classify(unit_price, Some(ref_price)),
            PriceStatus::High | PriceStatus::Over
        ) {
            continue;
        }
        entry.price_above_lines += 1;
        entry.overpaid_amount += (unit_price - ref_price).max(0.0) * quantity;
    }

    let mut rows: Vec<SupplierRiskRow> = Vec::with_capacity(aggs.len());
    let mut high = 0_i64;
    let mut medium = 0_i64;
    let mut ok = 0_i64;
    let mut no_contract_amount = 0.0_f64;
    let mut overpaid_amount = 0.0_f64;
    let mut unregistered = 0_i64;

    for (supplier_id, agg) in aggs {
        let (contract_count, contract_amount) =
            contract_stat.get(&supplier_id).copied().unwrap_or((0, 0.0));

        let mut flags: Vec<String> = Vec::new();
        let mut score = 0_i64;
        if !agg.registered {
            flags.push("supplier_missing".to_string());
            score += 1;
            unregistered += 1;
        }
        if agg.no_contract_count > 0 {
            flags.push("no_contract".to_string());
            score += 2;
        }
        if agg.contract_invalid_count > 0 {
            flags.push("contract_invalid".to_string());
            score += 2;
        }
        if agg.price_above_lines > 0 {
            flags.push("price_above_contract".to_string());
            score += 2;
        }
        if agg.no_requisition_count > 0 {
            flags.push("no_requisition".to_string());
            score += 1;
        }

        let risk = risk_of(score);
        match risk {
            "high" => high += 1,
            "medium" => medium += 1,
            _ => ok += 1,
        }
        no_contract_amount += agg.no_contract_amount;
        overpaid_amount += agg.overpaid_amount;

        let name = if agg.name.is_empty() {
            if supplier_id == "unknown" {
                "未填写供应商".to_string()
            } else {
                let tail: String = supplier_id.chars().take(8).collect();
                format!("主档缺失 · {tail}")
            }
        } else {
            agg.name.clone()
        };

        let hint = if flags.is_empty() {
            format!(
                "{} 单 / {:.2}，合同 {} 份，未见异常",
                agg.order_count, agg.order_amount, contract_count
            )
        } else {
            format!(
                "{} 单 / {:.2}：未挂合同 {} 单、合同失效 {} 单、高于合同价 {} 行（多付 {:.2}）、无请购 {} 单{}",
                agg.order_count,
                agg.order_amount,
                agg.no_contract_count,
                agg.contract_invalid_count,
                agg.price_above_lines,
                agg.overpaid_amount,
                agg.no_requisition_count,
                if agg.registered { "" } else { "、主数据未登记" }
            )
        };

        rows.push(SupplierRiskRow {
            supplier_id,
            supplier_name: name,
            registered: agg.registered,
            order_count: agg.order_count,
            order_amount: agg.order_amount,
            contract_count,
            contract_amount,
            no_contract_count: agg.no_contract_count,
            no_contract_amount: agg.no_contract_amount,
            contract_invalid_count: agg.contract_invalid_count,
            price_above_lines: agg.price_above_lines,
            overpaid_amount: agg.overpaid_amount,
            no_requisition_count: agg.no_requisition_count,
            score,
            risk: risk.to_string(),
            flags,
            hint,
        });
    }

    rows.sort_by(|a, b| {
        b.score.cmp(&a.score).then(
            b.order_amount
                .partial_cmp(&a.order_amount)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });

    if risk_only {
        rows.retain(|r| r.score > 0);
    }

    let hint = format!(
        "{} 家供应商：高危 {}、关注 {}、正常 {}；无合同采购 {:.2}，高于合同价多付 {:.2}，主数据未登记 {}",
        rows.len(),
        high,
        medium,
        ok,
        no_contract_amount,
        overpaid_amount,
        unregistered
    );

    ApiResponse::success(
        SupplierRiskBoard {
            total_suppliers: count_i64(rows.len()),
            high,
            medium,
            ok,
            no_contract_amount,
            overpaid_amount,
            unregistered,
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
    fn score_bands() {
        assert_eq!(risk_of(0), "ok");
        assert_eq!(risk_of(3), "medium");
        assert_eq!(risk_of(4), "high");
    }
}
