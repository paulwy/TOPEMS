//! 供应商合同覆盖与采购集中度看板（T159）。
//!
//! T158 从订单侧查「这张单有没有合同」，但采购管理更关心供应商侧：
//! 哪些供应商还在无合同供货、哪些供应商的采购额占比过高（断供风险）。
//!
//! 本模块按供应商汇总：
//! - 生效中合同数、合同金额、订单数、订单金额；
//! - 无合同订单数与金额，合同覆盖率（挂生效合同的订单额 / 订单总额）；
//! - 采购集中度（该供应商订单额 / 全部订单额）；
//! 并按「无合同供货」「合同覆盖不足」「单一供应商集中」打风险档。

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
use crate::shared::cast::{clamp_i32, count_i64};
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const MAX_ROWS: i64 = 500;
const EPSILON: f64 = 0.005;
/// 无合同订单额占比达到这个值判高风险。
const NO_CONTRACT_HIGH: f64 = 0.30;
/// 单一供应商采购占比达到这个值判高风险 / 中风险。
const CONCENTRATION_HIGH: f64 = 0.50;
const CONCENTRATION_MEDIUM: f64 = 0.30;
/// 无合同订单占比达到这个值就提示关注。
const NO_CONTRACT_MEDIUM: f64 = 0.10;
/// 合同覆盖率低于这个值判中风险。
const COVERAGE_MEDIUM: f64 = 0.50;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/supplier-contracts/coverage-board", get(coverage_board))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageVerdict {
    pub risk: String,
    pub reasons: Vec<String>,
}

/// 供应商合同覆盖风险：无合同供货 > 合同覆盖不足 > 集中度过高。
#[must_use]
pub fn assess_coverage(
    order_amount: f64,
    no_contract_amount: f64,
    active_contracts: i64,
    concentration: f64,
    supplier_count: i64,
) -> CoverageVerdict {
    let mut reasons = Vec::new();
    let mut level = 0_u8; // 0 ok / 1 medium / 2 high

    if order_amount > EPSILON {
        let gap_ratio = no_contract_amount / order_amount;
        if active_contracts == 0 {
            if no_contract_amount > EPSILON {
                reasons.push(format!(
                    "无生效合同但已采购 {order_amount:.2} 元，其中无合同 {no_contract_amount:.2} 元"
                ));
            } else {
                reasons.push(format!(
                    "无生效合同但已采购 {order_amount:.2} 元，订单所挂合同不生效或不属于该供应商"
                ));
            }
            level = 2;
        } else if gap_ratio >= NO_CONTRACT_HIGH {
            reasons.push(format!(
                "无合同订单占采购额 {:.0}%（{no_contract_amount:.2} / {order_amount:.2} 元）",
                gap_ratio * 100.0
            ));
            level = 2;
        } else if gap_ratio >= NO_CONTRACT_MEDIUM {
            reasons.push(format!(
                "无合同订单占采购额 {:.0}%（{no_contract_amount:.2} / {order_amount:.2} 元）",
                gap_ratio * 100.0
            ));
            level = level.max(1);
        } else if no_contract_amount > EPSILON {
            let coverage = 1.0 - gap_ratio;
            if coverage < COVERAGE_MEDIUM {
                reasons.push(format!(
                    "合同覆盖率仅 {:.0}%，无合同订单 {no_contract_amount:.2} 元",
                    coverage * 100.0
                ));
                level = level.max(1);
            }
        }
    }

    if supplier_count > 1 {
        if concentration >= CONCENTRATION_HIGH {
            reasons.push(format!(
                "采购集中度 {:.0}%，过度依赖单一供应商",
                concentration * 100.0
            ));
            level = 2;
        } else if concentration >= CONCENTRATION_MEDIUM {
            reasons.push(format!(
                "采购集中度 {:.0}%，需关注替代供应",
                concentration * 100.0
            ));
            level = level.max(1);
        }
    }

    if reasons.is_empty() {
        reasons.push(if order_amount > EPSILON {
            "合同覆盖与集中度正常".to_string()
        } else {
            "暂无采购，仅有合同".to_string()
        });
    }

    CoverageVerdict {
        risk: match level {
            2 => "high",
            1 => "medium",
            _ => "ok",
        }
        .to_string(),
        reasons,
    }
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    /// 最近多少天订单，默认 365。
    pub days: Option<i64>,
    /// 只看 high / medium 的供应商。
    pub risk: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageRow {
    pub supplier_id: Option<String>,
    pub supplier_name: String,
    pub active_contracts: i64,
    pub contract_amount: f64,
    pub order_count: i64,
    pub order_amount: f64,
    pub no_contract_orders: i64,
    pub no_contract_amount: f64,
    pub coverage_rate: f64,
    pub concentration: f64,
    pub risk: String,
    pub reasons: Vec<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageBoard {
    pub rows: Vec<CoverageRow>,
    pub total: i64,
    pub high: i64,
    pub medium: i64,
    pub no_contract_suppliers: i64,
    pub no_contract_amount: f64,
    pub total_order_amount: f64,
    pub top_supplier: Option<String>,
    pub top_share: f64,
    pub window_days: i64,
    /// 生效中但没填供应商、无法纳入覆盖率评估的合同数。
    pub unbound_contracts: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-contract:read"])),
    path = "/supplier-contracts/coverage-board",
    params(
        ("days" = Option<i64>, Query, description = "最近多少天订单，默认 365"),
        ("risk" = Option<bool>, Query, description = "只看有风险的供应商")
    ),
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
pub async fn coverage_board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<CoverageBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-contract:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let days = q.days.unwrap_or(365).clamp(1, 3650);
    let risk_only = q.risk.unwrap_or(false);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let raws = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        WITH ord AS (
            SELECT o.supplier_id::text AS sid,
                   COUNT(*)::int8 AS order_count,
                   COALESCE(SUM(COALESCE(o.total_amount, 0)), 0)::float8 AS order_amount,
                   COUNT(*) FILTER (WHERE o.contract_id IS NULL)::int8 AS no_contract_orders,
                   COALESCE(SUM(COALESCE(o.total_amount, 0))
                       FILTER (WHERE o.contract_id IS NULL), 0)::float8 AS no_contract_amount
            FROM scm.purchase_orders o
            WHERE o.tenant_id = $1::uuid AND o.deleted_at IS NULL
              AND o.status IN ('approved', 'confirmed', 'closed')
              AND o.created_at >= NOW() - ($2::int * INTERVAL '1 day')
            GROUP BY o.supplier_id::text
        ),
        con AS (
            SELECT c.supplier_id AS sid,
                   COUNT(*)::int8 AS active_contracts,
                   COALESCE(SUM(COALESCE(c.total_amount, 0)), 0)::float8 AS contract_amount,
                   MAX(c.supplier_name) AS supplier_name
            FROM scm.purchase_contracts c
            WHERE c.tenant_id = $1::uuid AND c.deleted_at IS NULL
              AND c.status = 'approved'
              AND c.supplier_id IS NOT NULL AND c.supplier_id <> ''
            GROUP BY c.supplier_id
        ),
        keys AS (
            SELECT sid FROM ord
            UNION
            SELECT sid FROM con
        )
        SELECT k.sid,
               COALESCE(NULLIF(s.name, ''), NULLIF(con.supplier_name, ''), '未登记供应商') AS supplier_name,
               COALESCE(con.active_contracts, 0)::int8 AS active_contracts,
               COALESCE(con.contract_amount, 0)::float8 AS contract_amount,
               COALESCE(ord.order_count, 0)::int8 AS order_count,
               COALESCE(ord.order_amount, 0)::float8 AS order_amount,
               COALESCE(ord.no_contract_orders, 0)::int8 AS no_contract_orders,
               COALESCE(ord.no_contract_amount, 0)::float8 AS no_contract_amount
        FROM keys k
        LEFT JOIN con ON con.sid = k.sid
        LEFT JOIN ord ON ord.sid = k.sid
        LEFT JOIN scm.suppliers s
          ON s.id::text = k.sid AND s.tenant_id = $1::uuid AND s.deleted_at IS NULL
        ORDER BY COALESCE(ord.order_amount, 0) DESC, k.sid ASC
        LIMIT $3
        "#
    ))
    .bind(tenant)
    .bind(clamp_i32(days))
    .bind(MAX_ROWS)
    .fetch_all(&mut **txn)
    .await;
    let unbound = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::int8
        FROM scm.purchase_contracts
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND status = 'approved'
          AND (supplier_id IS NULL OR supplier_id = '')
        "#
    ))
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await
    .ok()
    .flatten()
    .unwrap_or(0);

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let raws = match raws {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询供应商合同覆盖失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询供应商合同覆盖失败", e));
        }
    };

    let mut base = Vec::with_capacity(raws.len());
    let mut total_order_amount = 0.0_f64;
    let mut no_contract_suppliers = 0_i64;
    let mut no_contract_amount = 0.0_f64;
    for r in raws {
        let supplier_id: Option<String> = r.try_get("sid").ok();
        let supplier_name: String = r
            .try_get("supplier_name")
            .unwrap_or_else(|_| "未登记供应商".to_string());
        let active_contracts: i64 = r.try_get("active_contracts").unwrap_or(0);
        let contract_amount: f64 = r.try_get("contract_amount").unwrap_or(0.0);
        let order_count: i64 = r.try_get("order_count").unwrap_or(0);
        let order_amount: f64 = r.try_get("order_amount").unwrap_or(0.0);
        let no_contract_orders: i64 = r.try_get("no_contract_orders").unwrap_or(0);
        let nc_amount: f64 = r.try_get("no_contract_amount").unwrap_or(0.0);

        total_order_amount += order_amount;
        if no_contract_orders > 0 {
            no_contract_suppliers += 1;
            no_contract_amount += nc_amount;
        }
        base.push((
            supplier_id,
            supplier_name,
            active_contracts,
            contract_amount,
            order_count,
            order_amount,
            no_contract_orders,
            nc_amount,
        ));
    }

    let supplier_count = count_i64(base.len());
    let top = base.iter().max_by(|a, b| a.5.total_cmp(&b.5)).map(|v| {
        (
            v.1.clone(),
            if total_order_amount > EPSILON {
                v.5 / total_order_amount
            } else {
                0.0
            },
        )
    });

    let mut rows: Vec<CoverageRow> = base
        .into_iter()
        .map(
            |(
                supplier_id,
                supplier_name,
                active_contracts,
                contract_amount,
                order_count,
                order_amount,
                no_contract_orders,
                nc_amount,
            )| {
                let concentration = if total_order_amount > EPSILON {
                    order_amount / total_order_amount
                } else {
                    0.0
                };
                let coverage_rate = if order_amount > EPSILON {
                    ((order_amount - nc_amount) / order_amount * 100.0).clamp(0.0, 100.0)
                } else {
                    100.0
                };
                let verdict = assess_coverage(
                    order_amount,
                    nc_amount,
                    active_contracts,
                    concentration,
                    supplier_count,
                );
                CoverageRow {
                    supplier_id,
                    supplier_name,
                    active_contracts,
                    contract_amount,
                    order_count,
                    order_amount,
                    no_contract_orders,
                    no_contract_amount: nc_amount,
                    coverage_rate,
                    concentration: concentration * 100.0,
                    risk: verdict.risk,
                    hint: verdict.reasons.join("；"),
                    reasons: verdict.reasons,
                }
            },
        )
        .collect();

    rows.sort_by(|a, b| {
        let rank = |r: &str| match r {
            "high" => 2,
            "medium" => 1,
            _ => 0,
        };
        rank(&b.risk)
            .cmp(&rank(&a.risk))
            .then(b.order_amount.total_cmp(&a.order_amount))
    });

    let high = count_i64(rows.iter().filter(|r| r.risk == "high").count());
    let medium = count_i64(rows.iter().filter(|r| r.risk == "medium").count());
    if risk_only {
        rows.retain(|r| r.risk != "ok");
    }
    let total = supplier_count;
    let top_supplier = top.as_ref().map(|t| t.0.clone());
    let top_share = top.as_ref().map_or(0.0, |t| t.1);
    let mut hint = if supplier_count == 0 {
        format!("最近 {days} 天没有采购订单或生效合同")
    } else if high + medium == 0 {
        format!("{supplier_count} 家供应商的合同覆盖与集中度都正常")
    } else {
        format!(
            "{supplier_count} 家供应商中 {high} 家高风险、{medium} 家需关注；无合同采购 {no_contract_suppliers} 家、涉及 {no_contract_amount:.2} 元；最大供应商占比 {:.0}%",
            top_share * 100.0
        )
    };
    if unbound > 0 {
        hint.push_str(&format!(
            "；另有 {unbound} 份生效合同未填供应商，未纳入评估"
        ));
    }

    ApiResponse::success(
        CoverageBoard {
            rows,
            total,
            high,
            medium,
            no_contract_suppliers,
            no_contract_amount,
            total_order_amount,
            top_supplier,
            top_share: top_share * 100.0,
            window_days: days,
            unbound_contracts: unbound,
            hint,
        },
        "供应商合同覆盖查询完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_contract_supplier_is_high() {
        let v = assess_coverage(10_000.0, 10_000.0, 0, 0.1, 5);
        assert_eq!(v.risk, "high");
        assert!(v.reasons[0].contains("无生效合同"));
    }

    #[test]
    fn high_no_contract_ratio_is_high() {
        let v = assess_coverage(10_000.0, 4_000.0, 2, 0.1, 5);
        assert_eq!(v.risk, "high");
        assert!(v.reasons[0].contains("无合同订单占采购额 40%"));
    }

    #[test]
    fn concentrated_supplier_is_high() {
        let v = assess_coverage(10_000.0, 0.0, 2, 0.55, 5);
        assert_eq!(v.risk, "high");
        assert!(v.reasons.iter().any(|r| r.contains("过度依赖")));
    }

    #[test]
    fn partial_no_contract_is_medium() {
        let v = assess_coverage(33_000.0, 5_000.0, 1, 0.08, 5);
        assert_eq!(v.risk, "medium");
        assert!(v.reasons[0].contains("无合同订单占采购额 15%"));
    }

    #[test]
    fn moderate_concentration_is_medium() {
        let v = assess_coverage(10_000.0, 0.0, 2, 0.35, 5);
        assert_eq!(v.risk, "medium");
        assert!(v.reasons.iter().any(|r| r.contains("替代供应")));
    }

    #[test]
    fn healthy_supplier_is_ok() {
        let v = assess_coverage(10_000.0, 0.0, 2, 0.10, 5);
        assert_eq!(v.risk, "ok");
    }
}
