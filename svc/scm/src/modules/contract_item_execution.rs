//! 合同明细执行对账（T163）。
//!
//! T155 的偏差看板只看合同总额执行到几成，回答不了「合同里签的这几项，到底哪项
//! 没下单、哪项超了」。合同明细（`purchase_contract_items`）和订单明细
//! （`purchase_order_items`）各写各的，订单明细又没有 `product_code` 字段，
//! 只能在名称上对——对不上的部分恰恰就是执行黑洞。
//!
//! 本模块把生效合同的明细逐行与挂在该合同下的订单明细做名称匹配
//! （精确或互相包含，忽略空格/规格符号），给出：
//! - 合同数量、已下单数量、执行率；
//! - 未开始 / 部分执行 / 已完成 / 超量执行 四档，逾期未完成判高危；
//! - 另外单独统计「挂在该合同下、却对不上任何合同明细」的订单金额。
//!
//! 名称匹配是权宜口径（订单明细没有物料编码），命中方式会在行上标出来。

use std::collections::HashMap;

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
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

/// 超量执行的容忍上限（合同量 105%）。
const OVER_TOLERANCE: f64 = 1.05;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-contracts/item-execution", get(board))
}

/// 名称归一：去空白与常见规格分隔符，便于「冷轧钢板 SPCC 1.2mm」对上「冷轧钢板」。
#[must_use]
pub fn normalize_name(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_whitespace())
        .filter(|c| {
            !matches!(
                c,
                '×' | 'x' | 'X' | '*' | '/' | '-' | '_' | '（' | '）' | '(' | ')'
            )
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// 两个名称是否能对上：完全一致，或短的一方被长的一方包含（短名至少 2 字）。
#[must_use]
pub fn name_matches(a: &str, b: &str) -> bool {
    let (na, nb) = (normalize_name(a), normalize_name(b));
    if na.is_empty() || nb.is_empty() {
        return false;
    }
    if na == nb {
        return true;
    }
    let (short, long) = if na.len() <= nb.len() {
        (&na, &nb)
    } else {
        (&nb, &na)
    };
    short.chars().count() >= 2 && long.contains(short.as_str())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecStatus {
    NotStarted,
    Partial,
    Done,
    Over,
}

impl ExecStatus {
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::NotStarted => "not_started",
            Self::Partial => "partial",
            Self::Done => "done",
            Self::Over => "over",
        }
    }
}

/// 执行状态判定：0 未开始、≥105% 超量、其余按是否到量分完成/部分。
#[must_use]
pub fn status_of(contract_qty: f64, ordered_qty: f64) -> ExecStatus {
    if ordered_qty <= 0.0001 {
        return ExecStatus::NotStarted;
    }
    if contract_qty > 0.0001 && ordered_qty > contract_qty * OVER_TOLERANCE {
        return ExecStatus::Over;
    }
    if contract_qty > 0.0001 && ordered_qty + 0.0001 >= contract_qty {
        ExecStatus::Done
    } else if contract_qty <= 0.0001 {
        ExecStatus::Over
    } else {
        ExecStatus::Partial
    }
}

/// 风险：未开始且已过交期、超量执行最要紧；未开始/部分执行为关注；完成正常。
#[must_use]
pub fn risk_of(status: ExecStatus, overdue: bool) -> &'static str {
    match status {
        ExecStatus::Over => "high",
        ExecStatus::NotStarted | ExecStatus::Partial if overdue => "high",
        ExecStatus::NotStarted | ExecStatus::Partial => "medium",
        ExecStatus::Done => "ok",
    }
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    /// 只看未完成（未开始 + 部分执行）。
    pub unfinished: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRow {
    pub contract_id: String,
    pub contract_no: String,
    pub line_number: i32,
    pub product_name: String,
    pub product_code: Option<String>,
    pub delivery_date: Option<String>,
    pub contract_qty: f64,
    pub contract_amount: f64,
    pub ordered_qty: f64,
    pub ordered_amount: f64,
    pub execution_rate: f64,
    pub status: String,
    pub risk: String,
    pub matched_orders: i64,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemExecutionBoard {
    pub rows: Vec<ItemRow>,
    pub total_items: i64,
    pub not_started: i64,
    pub partial: i64,
    pub done: i64,
    pub over: i64,
    pub overdue: i64,
    pub contract_amount: f64,
    pub ordered_amount: f64,
    pub execution_rate: f64,
    pub unmatched_order_items: i64,
    pub unmatched_order_amount: f64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-contract:read"])),
    path = "/purchase-contracts/item-execution",
    operation_id = "scm_purchase_contracts_item_execution",
    params(
        ("unfinished" = Option<bool>, Query, description = "只看未完成明细")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-contracts"
)]
pub async fn board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<ItemExecutionBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-contract:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let unfinished_only = q.unfinished.unwrap_or(false);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let item_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT ci.contract_id::text AS contract_id,
               c.contract_no,
               ci.line_number,
               COALESCE(ci.product_name, '') AS product_name,
               ci.product_code,
               ci.delivery_date::text AS delivery_date,
               COALESCE(ci.quantity, 0)::float8 AS contract_qty,
               COALESCE(ci.amount, 0)::float8 AS contract_amount,
               (ci.delivery_date IS NOT NULL AND ci.delivery_date < CURRENT_DATE) AS overdue
        FROM scm.purchase_contract_items ci
        JOIN scm.purchase_contracts c ON c.id = ci.contract_id
        WHERE ci.tenant_id = $1::uuid AND ci.deleted_at IS NULL
          AND c.tenant_id = $1::uuid AND c.deleted_at IS NULL
          AND c.status IN ('approved', 'active')
          AND (c.expiry_date IS NULL OR c.expiry_date >= CURRENT_DATE)
        ORDER BY c.contract_no ASC, ci.line_number ASC
        LIMIT 800
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let order_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(o.contract_id::text, '') AS contract_id,
               o.po_no,
               COALESCE(oi.item_name, '') AS item_name,
               COALESCE(oi.quantity, 0)::float8 AS qty,
               COALESCE(oi.total_price, 0)::float8 AS amount
        FROM scm.purchase_order_items oi
        JOIN scm.purchase_orders o ON o.id = oi.order_id
        JOIN scm.purchase_contracts c ON c.id = o.contract_id
        WHERE oi.tenant_id = $1::uuid AND oi.deleted_at IS NULL
          AND o.tenant_id = $1::uuid AND o.deleted_at IS NULL
          AND o.contract_id IS NOT NULL AND o.status <> 'cancelled'
          AND c.deleted_at IS NULL AND c.status IN ('approved', 'active')
          AND (c.expiry_date IS NULL OR c.expiry_date >= CURRENT_DATE)
        LIMIT 3000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let (item_rows, order_rows) = match (item_rows, order_rows) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => {
            tracing::error!("查询合同明细执行失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询合同明细执行失败", e));
        }
    };

    // 订单明细按合同分组
    struct OrderItem {
        po_no: String,
        name: String,
        qty: f64,
        amount: f64,
        used: bool,
    }
    let mut orders: HashMap<String, Vec<OrderItem>> = HashMap::new();
    for r in order_rows {
        let cid: String = r.try_get("contract_id").unwrap_or_default();
        orders.entry(cid).or_default().push(OrderItem {
            po_no: r.try_get("po_no").unwrap_or_default(),
            name: r.try_get("item_name").unwrap_or_default(),
            qty: r.try_get("qty").unwrap_or(0.0),
            amount: r.try_get("amount").unwrap_or(0.0),
            used: false,
        });
    }

    let mut rows = Vec::with_capacity(item_rows.len());
    let mut not_started = 0_i64;
    let mut partial = 0_i64;
    let mut done = 0_i64;
    let mut over = 0_i64;
    let mut overdue = 0_i64;
    let mut contract_amount = 0.0_f64;
    let mut ordered_amount = 0.0_f64;

    for r in item_rows {
        let contract_id: String = r.try_get("contract_id").unwrap_or_default();
        let product_name: String = r.try_get("product_name").unwrap_or_default();
        let contract_qty: f64 = r.try_get("contract_qty").unwrap_or(0.0);
        let c_amount: f64 = r.try_get("contract_amount").unwrap_or(0.0);
        let is_overdue: bool = r.try_get("overdue").unwrap_or(false);

        let mut ordered_qty = 0.0_f64;
        let mut o_amount = 0.0_f64;
        let mut matched_orders = 0_i64;
        let mut po_names: Vec<String> = Vec::new();
        if let Some(list) = orders.get_mut(&contract_id) {
            for oi in list.iter_mut() {
                if name_matches(&product_name, &oi.name) {
                    ordered_qty += oi.qty;
                    o_amount += oi.amount;
                    matched_orders += 1;
                    oi.used = true;
                    if !po_names.contains(&oi.po_no) {
                        po_names.push(oi.po_no.clone());
                    }
                }
            }
        }

        let status = status_of(contract_qty, ordered_qty);
        let risk = risk_of(status, is_overdue);
        let execution_rate = if contract_qty > 0.0001 {
            (ordered_qty / contract_qty * 100.0).min(999.0)
        } else if ordered_qty > 0.0 {
            100.0
        } else {
            0.0
        };

        if !unfinished_only || status != ExecStatus::Done {
            match status {
                ExecStatus::NotStarted => not_started += 1,
                ExecStatus::Partial => partial += 1,
                ExecStatus::Done => done += 1,
                ExecStatus::Over => over += 1,
            }
            if is_overdue && status != ExecStatus::Done {
                overdue += 1;
            }
            contract_amount += c_amount;
            ordered_amount += o_amount;

            let hint = match status {
                ExecStatus::NotStarted => {
                    if is_overdue {
                        format!("已过交期，仍未下单（合同 {contract_qty:.2}）")
                    } else if matched_orders == 0 {
                        format!(
                            "合同明细未匹配到订单明细（合同 {contract_qty:.2}），确认是否已用其他名称下单"
                        )
                    } else {
                        format!("尚未下单（合同 {contract_qty:.2}）")
                    }
                }
                ExecStatus::Partial => format!(
                    "已下单 {ordered_qty:.2} / 合同 {contract_qty:.2}（{}）{}",
                    po_names.join("、"),
                    if is_overdue { "，已过交期" } else { "" }
                ),
                ExecStatus::Done => format!("已按量下单（{:.2}）", ordered_qty),
                ExecStatus::Over => format!(
                    "超量执行：{ordered_qty:.2} / 合同 {contract_qty:.2}，超 {:.0}%",
                    (ordered_qty / contract_qty.max(0.0001) - 1.0) * 100.0
                ),
            };

            rows.push(ItemRow {
                contract_id,
                contract_no: r.try_get("contract_no").unwrap_or_default(),
                line_number: r.try_get("line_number").unwrap_or(0),
                product_name,
                product_code: r.try_get("product_code").ok(),
                delivery_date: r.try_get("delivery_date").ok(),
                contract_qty,
                contract_amount: c_amount,
                ordered_qty,
                ordered_amount: o_amount,
                execution_rate,
                status: status.key().to_string(),
                risk: risk.to_string(),
                matched_orders,
                hint,
            });
        }
    }

    // 合同下没对上任何明细的订单行
    let mut unmatched_items = 0_i64;
    let mut unmatched_amount = 0.0_f64;
    for list in orders.values() {
        for oi in list.iter().filter(|v| !v.used) {
            unmatched_items += 1;
            unmatched_amount += oi.amount;
        }
    }

    let total_items = count_i64(rows.len());
    let execution_rate = if contract_amount > 0.0 {
        (ordered_amount / contract_amount * 100.0).min(999.0)
    } else {
        0.0
    };
    let hint = if total_items == 0 {
        "没有生效合同明细，或明细都已执行完毕".to_string()
    } else if not_started + partial + over == 0 {
        format!("{total_items} 条合同明细都已按量执行")
    } else {
        format!(
            "{total_items} 条合同明细：未开始 {not_started}、部分执行 {partial}、超量 {over}、逾期未完成 {overdue}；金额执行 {execution_rate:.0}%；另有 {unmatched_items} 条订单明细对不上合同明细（{unmatched_amount:.2} 元）"
        )
    };

    ApiResponse::success(
        ItemExecutionBoard {
            rows,
            total_items,
            not_started,
            partial,
            done,
            over,
            overdue,
            contract_amount,
            ordered_amount,
            execution_rate,
            unmatched_order_items: unmatched_items,
            unmatched_order_amount: unmatched_amount,
            hint,
        },
        "合同明细执行对账完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_strips_spec_separators() {
        assert_eq!(normalize_name("冷轧钢板 SPCC 1.2mm"), "冷轧钢板spcc1.2mm");
    }

    #[test]
    fn containment_matches_short_name() {
        assert!(name_matches("冷轧钢板 SPCC 1.2mm", "冷轧钢板"));
        assert!(name_matches("冷轧钢板", "冷轧钢板 SPCC 1.2mm"));
    }

    #[test]
    fn unrelated_names_do_not_match() {
        assert!(!name_matches("驱动电机组件 750W", "联调伺服"));
    }

    #[test]
    fn status_thresholds() {
        assert_eq!(status_of(100.0, 0.0), ExecStatus::NotStarted);
        assert_eq!(status_of(100.0, 40.0), ExecStatus::Partial);
        assert_eq!(status_of(100.0, 100.0), ExecStatus::Done);
        assert_eq!(status_of(100.0, 106.0), ExecStatus::Over);
    }

    #[test]
    fn overdue_not_started_is_high() {
        assert_eq!(risk_of(ExecStatus::NotStarted, true), "high");
        assert_eq!(risk_of(ExecStatus::NotStarted, false), "medium");
        assert_eq!(risk_of(ExecStatus::Done, true), "ok");
    }
}
