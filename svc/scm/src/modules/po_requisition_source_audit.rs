//! 采购订单请购来源体检（T161）。
//!
//! T158 查「订单有没有合同」，但比合同更靠前的一环是「这单该不该下」：
//! 有没有对应的请购单。绕过请购直接下单，预算、需求合理性、审批链都无从追溯，
//! 事后只能靠翻聊天记录。列表页又看不出来哪些单是「凭空」出现的。
//!
//! 本模块对窗口内的有效订单做来源体检：
//! - 有请购来源：正常；
//! - 无请购但有合同：多为框架合同下的补单，列为需关注；
//! - 无请购也无合同：既无需求来源也无价格约束，列为高危。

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
use crate::shared::cast::{clamp_i32, ratio_i64};
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const MAX_ROWS: i64 = 300;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/requisition-source-audit", get(audit))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceGap {
    NoRequisitionWithContract,
    NoRequisitionNoContract,
}

impl SourceGap {
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::NoRequisitionWithContract => "no_requisition",
            Self::NoRequisitionNoContract => "no_requisition_no_contract",
        }
    }

    #[must_use]
    pub fn risk(self) -> &'static str {
        match self {
            Self::NoRequisitionWithContract => "medium",
            Self::NoRequisitionNoContract => "high",
        }
    }
}

/// 没有请购来源时，是否还有合同兜底。
#[must_use]
pub fn classify(has_contract: bool) -> SourceGap {
    if has_contract {
        SourceGap::NoRequisitionWithContract
    } else {
        SourceGap::NoRequisitionNoContract
    }
}

#[derive(Debug, Deserialize)]
pub struct AuditQuery {
    pub days: Option<i64>,
    /// 只看无请购且无合同的高危单。
    pub severe: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceRow {
    pub order_id: String,
    pub order_no: String,
    pub status: String,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub total_amount: f64,
    pub created_at: Option<String>,
    pub contract_no: Option<String>,
    pub gap: String,
    pub risk: String,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceAudit {
    pub rows: Vec<SourceRow>,
    pub total_orders: i64,
    pub with_requisition: i64,
    pub without_requisition: i64,
    pub severe: i64,
    pub source_rate: f64,
    pub gap_amount: f64,
    pub severe_amount: f64,
    pub window_days: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase_order:read"])),
    path = "/purchase-orders/requisition-source-audit",
    operation_id = "scm_purchase_orders_requisition_source_audit",
    params(
        ("days" = Option<i64>, Query, description = "最近多少天订单，默认 180"),
        ("severe" = Option<bool>, Query, description = "只看无请购且无合同")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn audit(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<AuditQuery>,
) -> ApiResponse<SourceAudit> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase_order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let days = q.days.unwrap_or(180).clamp(1, 3650);
    let severe_only = q.severe.unwrap_or(false);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let raws = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT o.id::text AS order_id,
               o.po_no,
               o.status,
               o.supplier_id::text AS supplier_id,
               COALESCE(NULLIF(s.name, ''), NULLIF(c.supplier_name, '')) AS supplier_name,
               COALESCE(o.total_amount, 0)::float8 AS total_amount,
               to_char(o.created_at, 'YYYY-MM-DD') AS created_at,
               c.contract_no,
               o.requisition_id IS NOT NULL AS has_requisition
        FROM scm.purchase_orders o
        LEFT JOIN scm.purchase_contracts c
          ON c.id = o.contract_id AND c.deleted_at IS NULL
        LEFT JOIN scm.suppliers s
          ON s.id = o.supplier_id AND s.deleted_at IS NULL
        WHERE o.tenant_id = $1::uuid AND o.deleted_at IS NULL
          AND o.status IN ('approved', 'confirmed', 'closed')
          AND o.created_at >= NOW() - ($2::int * INTERVAL '1 day')
        ORDER BY o.created_at DESC
        LIMIT $3
        "#
    ))
    .bind(tenant)
    .bind(clamp_i32(days))
    .bind(MAX_ROWS)
    .fetch_all(&mut **txn)
    .await;
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let raws = match raws {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询请购来源失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询请购来源失败", e));
        }
    };

    let mut total_orders = 0_i64;
    let mut with_requisition = 0_i64;
    let mut without_requisition = 0_i64;
    let mut severe = 0_i64;
    let mut gap_amount = 0.0_f64;
    let mut severe_amount = 0.0_f64;
    let mut rows = Vec::new();

    for r in raws {
        total_orders += 1;
        let has_requisition: bool = r.try_get("has_requisition").unwrap_or(false);
        if has_requisition {
            with_requisition += 1;
            continue;
        }
        without_requisition += 1;

        let contract_no: Option<String> = r.try_get("contract_no").ok();
        let gap = classify(contract_no.is_some());
        let amount: f64 = r.try_get("total_amount").unwrap_or(0.0);
        gap_amount += amount;
        if gap == SourceGap::NoRequisitionNoContract {
            severe += 1;
            severe_amount += amount;
        }
        if severe_only && gap != SourceGap::NoRequisitionNoContract {
            continue;
        }

        rows.push(SourceRow {
            order_id: r.try_get("order_id").unwrap_or_default(),
            order_no: r.try_get("po_no").unwrap_or_default(),
            status: r.try_get("status").unwrap_or_default(),
            supplier_id: r.try_get("supplier_id").ok(),
            supplier_name: r.try_get("supplier_name").ok(),
            total_amount: amount,
            created_at: r.try_get("created_at").ok(),
            contract_no,
            gap: gap.key().to_string(),
            risk: gap.risk().to_string(),
            hint: match gap {
                SourceGap::NoRequisitionWithContract => {
                    "无请购单，但有合同约束，属框架合同补单，建议补录请购来源".to_string()
                }
                SourceGap::NoRequisitionNoContract => {
                    "无请购单也无合同，需求与价格均无来源，需说明紧急采购理由".to_string()
                }
            },
        });
    }

    let source_rate = if total_orders > 0 {
        ratio_i64(with_requisition) / ratio_i64(total_orders) * 100.0
    } else {
        100.0
    };
    let hint = if total_orders == 0 {
        format!("最近 {days} 天没有有效采购订单")
    } else if without_requisition == 0 {
        format!("{total_orders} 张订单都有请购来源")
    } else {
        format!(
            "{total_orders} 张订单中 {without_requisition} 张无请购来源（占 {:.0}%），涉及 {gap_amount:.2} 元；其中无请购且无合同 {severe} 张、{severe_amount:.2} 元",
            100.0 - source_rate
        )
    };

    ApiResponse::success(
        SourceAudit {
            rows,
            total_orders,
            with_requisition,
            without_requisition,
            severe,
            source_rate,
            gap_amount,
            severe_amount,
            window_days: days,
            hint,
        },
        "请购来源体检完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_backed_gap_is_medium() {
        let gap = classify(true);
        assert_eq!(gap.key(), "no_requisition");
        assert_eq!(gap.risk(), "medium");
    }

    #[test]
    fn bare_gap_is_high() {
        let gap = classify(false);
        assert_eq!(gap.key(), "no_requisition_no_contract");
        assert_eq!(gap.risk(), "high");
    }
}
