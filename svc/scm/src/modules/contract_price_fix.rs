//! 按合同价一键回填超价明细（T167）。
//!
//! T164 只解决「看见」：哪一行比合同价贵、贵多少。看到了还得有人回去逐行改价、
//! 重算行金额和订单总额、再补一条变更记录——实际现场就是没人做，单子照原价批下去。
//!
//! 本模块把最后一步接上：服务端自己按合同承诺价算出目标价，逐行调用 T145 的改价链路
//! （改单价 → 重算行金额 → 重算订单总额 → 写 `po_change_logs`），前端只需要确认。
//!
//! 安全边界：
//! - 只动 draft / pending / approved 的订单明细（执行中的单一律不动，与 T145 一致）；
//! - 只动「订单价高于合同价且超出 ±2% 容忍带」的行，低于合同价的不动（不替业务涨价）；
//! - 目标价一律取合同明细单价（同供应商优先，同名多条取交期最晚一版），不接受前端传价；
//! - `dryRun` 只试算不落库，前端先看金额变化再确认。

use axum::{
    extract::{Extension, State},
    routing::post,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::contract_item_execution::{name_matches, normalize_name};
use super::po_contract_price::{classify, PriceStatus};
use super::po_price_board::{revise_item_price, status_allows_revise, ReviseOutcome};
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const FIX_LIMIT: usize = 200;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/contract-price-fix", post(fix))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FixRequest {
    /// 限定订单；为空表示全部可改订单。
    #[serde(default)]
    pub order_ids: Option<Vec<String>>,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FixSummary {
    pub requested: i64,
    pub fixed: i64,
    pub skipped: i64,
    pub dry_run: bool,
    pub before_amount: f64,
    pub after_amount: f64,
    pub saved: f64,
    pub results: Vec<ReviseOutcome>,
    pub hint: String,
}

struct Candidate {
    item_id: String,
    order_id: String,
    ref_price: f64,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/contract-price-fix",
    operation_id = "scm_purchase_orders_contract_price_fix",
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "按合同价回填结果（dryRun 时仅试算）"),
        (status = 400, description = "入参不合法"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn fix(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<FixRequest>,
) -> ApiResponse<FixSummary> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let scope: Option<Vec<String>> = req.order_ids.clone().filter(|v| !v.is_empty());
    let reason = req
        .reason
        .clone()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "按合同价回填".to_string());
    let changed_by = Uuid::parse_str(&claims.sub).ok();

    // 1) 读合同价索引（同供应商优先、同名取交期最晚）
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let contract_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(c.supplier_id, '') AS supplier_id,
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

    let order_items = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT oi.id::text AS item_id,
               oi.order_id::text AS order_id,
               COALESCE(o.supplier_id::text, '') AS supplier_id,
               COALESCE(oi.item_name, '') AS item_name,
               COALESCE(oi.unit_price, 0)::float8 AS unit_price,
               o.status
        FROM scm.purchase_order_items oi
        JOIN scm.purchase_orders o ON o.id = oi.order_id
        WHERE oi.tenant_id = $1::uuid AND oi.deleted_at IS NULL
          AND o.tenant_id = $1::uuid AND o.deleted_at IS NULL
          AND o.status IN ('draft', 'pending', 'approved')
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

    let (contract_rows, order_items) = match (contract_rows, order_items) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => {
            tracing::error!("查询合同价回填数据失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询合同价回填数据失败", e));
        }
    };

    // 名称（归一）→ [(supplier_id, price, rank_date)]
    let mut index: HashMap<String, Vec<(String, f64, String)>> = HashMap::new();
    for r in contract_rows {
        let name: String = r.try_get("product_name").unwrap_or_default();
        let key = normalize_name(&name);
        let price: f64 = r.try_get("unit_price").unwrap_or(0.0);
        if key.is_empty() || price <= 0.0 {
            continue;
        }
        index.entry(key).or_default().push((
            r.try_get("supplier_id").unwrap_or_default(),
            price,
            r.try_get("rank_date").unwrap_or_default(),
        ));
    }

    let mut candidates: Vec<Candidate> = Vec::new();
    let mut scanned = 0_i64;
    for r in order_items {
        let order_id: String = r.try_get("order_id").unwrap_or_default();
        if let Some(list) = &scope {
            if !list.iter().any(|id| id == &order_id) {
                continue;
            }
        }
        scanned += 1;
        let status: String = r.try_get("status").unwrap_or_default();
        if !status_allows_revise(&status) {
            continue;
        }
        let item_name: String = r.try_get("item_name").unwrap_or_default();
        // 合同明细名可能是「冷轧钢板 SPCC 1.2mm」，订单写「冷轧钢板」，
        // 沿用 T163/T164 的包含匹配口径找回同一物料
        let pool: Vec<&(String, f64, String)> = index
            .iter()
            .filter(|(k, _)| name_matches(&item_name, k))
            .flat_map(|(_, v)| v.iter())
            .collect();
        if pool.is_empty() {
            continue;
        }
        let supplier_id: String = r.try_get("supplier_id").unwrap_or_default();
        let unit_price: f64 = r.try_get("unit_price").unwrap_or(0.0);
        // 同供应商优先，其次按交期最晚
        let mut best: Option<&(String, f64, String)> = None;
        for c in &pool {
            let better = match best {
                None => true,
                Some(b) => {
                    let same_new = !supplier_id.is_empty() && c.0 == supplier_id;
                    let same_old = !supplier_id.is_empty() && b.0 == supplier_id;
                    if same_new != same_old {
                        same_new
                    } else {
                        c.2 >= b.2
                    }
                }
            };
            if better {
                best = Some(*c);
            }
        }
        let Some(best) = best else { continue };
        if !matches!(
            classify(unit_price, Some(best.1)),
            PriceStatus::High | PriceStatus::Over
        ) {
            continue;
        }
        candidates.push(Candidate {
            item_id: r.try_get("item_id").unwrap_or_default(),
            order_id,
            ref_price: best.1,
        });
    }

    if candidates.is_empty() {
        return ApiResponse::success(
            FixSummary {
                requested: 0,
                fixed: 0,
                skipped: 0,
                dry_run: req.dry_run,
                before_amount: 0.0,
                after_amount: 0.0,
                saved: 0.0,
                results: Vec::new(),
                hint: format!("扫描 {scanned} 行，没有高于合同价且可改价的明细"),
            },
            "ok",
        );
    }
    if candidates.len() > FIX_LIMIT {
        candidates.truncate(FIX_LIMIT);
    }

    let mut results = Vec::with_capacity(candidates.len());
    let mut before_amount = 0.0;
    let mut after_amount = 0.0;
    for c in &candidates {
        let out = revise_item_price(
            &state,
            tenant,
            &c.item_id,
            c.ref_price,
            req.dry_run,
            &reason,
            changed_by,
        )
        .await;
        if out.ok {
            before_amount += out.before_total;
            after_amount += out.after_total;
        }
        results.push(out);
    }

    let fixed = i64::try_from(results.iter().filter(|r| r.ok).count()).unwrap_or(i64::MAX);
    let skipped = i64::try_from(results.len()).unwrap_or(i64::MAX) - fixed;
    let hint = if req.dry_run {
        format!(
            "试算 {fixed} 行按合同价回填：行金额 {before_amount:.2} → {after_amount:.2}，未落库"
        )
    } else {
        format!(
            "已按合同价回填 {fixed} 行：行金额 {before_amount:.2} → {after_amount:.2}，已记变更"
        )
    };

    ApiResponse::success(
        FixSummary {
            requested: i64::try_from(candidates.len()).unwrap_or(i64::MAX),
            fixed,
            skipped,
            dry_run: req.dry_run,
            before_amount,
            after_amount,
            saved: before_amount - after_amount,
            results,
            hint,
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_above_contract_lines_are_fixed() {
        assert!(matches!(
            classify(110.0, Some(100.0)),
            PriceStatus::High | PriceStatus::Over
        ));
        assert!(!matches!(
            classify(99.0, Some(100.0)),
            PriceStatus::High | PriceStatus::Over
        ));
        assert!(!matches!(
            classify(100.5, Some(100.0)),
            PriceStatus::High | PriceStatus::Over
        ));
    }

    #[test]
    fn execution_status_is_excluded() {
        assert!(status_allows_revise("approved"));
        assert!(status_allows_revise("draft"));
        assert!(!status_allows_revise("confirmed"));
        assert!(!status_allows_revise("closed"));
    }
}
