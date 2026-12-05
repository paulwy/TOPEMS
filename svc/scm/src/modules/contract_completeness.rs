//! 合同要件完整性体检（T160）。
//!
//! 合同台账能建、能审批，但「批完的合同到底能不能拿去对账/验收」没人查：
//! 缺供应商绑定、缺付款条件、缺交付条款、没传合同附件、没记签署人，
//! 单看列表一切正常，真出事时才发现合同不可执行。
//!
//! 本模块对生效中/待生效的已审批合同做一次要件体检，按缺失项打风险档，
//! 输出缺失清单与金额敞口，供采购逐份补齐。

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
use crate::shared::cast::{count_i64, ratio_usize};
use crate::shared::permission::{check_scm_code, require_tenant_bind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MissingItem {
    Supplier,
    Payment,
    Delivery,
    File,
    Signer,
}

impl MissingItem {
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Supplier => "supplier",
            Self::Payment => "payment",
            Self::Delivery => "delivery",
            Self::File => "file",
            Self::Signer => "signer",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Supplier => "未绑定供应商",
            Self::Payment => "缺付款条件",
            Self::Delivery => "缺交付条款",
            Self::File => "缺合同附件",
            Self::Signer => "缺签署人",
        }
    }
}

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-contracts/completeness-audit", get(audit))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletenessVerdict {
    pub risk: String,
    pub completeness: f64,
    pub missing: Vec<String>,
    pub reasons: Vec<String>,
}

/// 按缺失要件判风险：缺供应商或 ≥3 项缺失为高危，1–2 项为需关注。
#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
#[must_use]
pub fn assess(missing: &[MissingItem]) -> CompletenessVerdict {
    let total = 5.0_f64;
    let completeness = ((total - ratio_usize(missing.len())) / total * 100.0).clamp(0.0, 100.0);
    let has_supplier_gap = missing.contains(&MissingItem::Supplier);
    let risk = if has_supplier_gap || missing.len() >= 3 {
        "high"
    } else if missing.is_empty() {
        "ok"
    } else {
        "medium"
    };
    let reasons: Vec<String> = missing.iter().map(|m| m.label().to_string()).collect();
    CompletenessVerdict {
        risk: risk.to_string(),
        completeness,
        missing: missing.iter().map(|m| m.key().to_string()).collect(),
        reasons,
    }
}

#[derive(Debug, Deserialize)]
pub struct AuditQuery {
    /// 只看某个缺失项：supplier / payment / delivery / file / signer。
    pub item: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletenessRow {
    pub contract_id: String,
    pub contract_no: String,
    pub title: String,
    pub supplier_name: Option<String>,
    pub status: String,
    pub total_amount: f64,
    pub effective_date: Option<String>,
    pub expiry_date: Option<String>,
    pub missing: Vec<String>,
    pub missing_labels: Vec<String>,
    pub completeness: f64,
    pub risk: String,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompletenessAudit {
    pub rows: Vec<CompletenessRow>,
    pub total: i64,
    pub incomplete: i64,
    pub high: i64,
    pub medium: i64,
    pub missing_supplier: i64,
    pub missing_payment: i64,
    pub missing_delivery: i64,
    pub missing_file: i64,
    pub missing_signer: i64,
    pub amount_at_risk: f64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-contract:read"])),
    path = "/purchase-contracts/completeness-audit",
    operation_id = "scm_purchase_contracts_completeness_audit",
    params(
        ("item" = Option<String>, Query, description = "只看某个缺失项：supplier/payment/delivery/file/signer")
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
pub async fn audit(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<AuditQuery>,
) -> ApiResponse<CompletenessAudit> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-contract:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let item_filter = q.item.as_deref().map(str::trim).filter(|v| !v.is_empty());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let raws = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS contract_id,
               contract_no,
               COALESCE(title, '') AS title,
               supplier_name,
               status,
               COALESCE(scm.purchase_contracts.total_amount, 0)::float8 AS total_amount,
               effective_date::text AS effective_date,
               expiry_date::text AS expiry_date,
               (supplier_id IS NULL OR supplier_id = '') AS no_supplier,
               (payment_terms IS NULL OR BTRIM(payment_terms) = '') AS no_payment,
               (delivery_terms IS NULL OR BTRIM(delivery_terms) = '') AS no_delivery,
               (contract_file IS NULL OR BTRIM(contract_file) = '') AS no_file,
               (signed_by IS NULL OR BTRIM(signed_by) = '') AS no_signer
        FROM scm.purchase_contracts
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND status IN ('approved', 'active')
          AND (expiry_date IS NULL OR expiry_date >= CURRENT_DATE)
        ORDER BY total_amount DESC, contract_no ASC
        LIMIT 500
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let raws = match raws {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询合同要件失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询合同要件失败", e));
        }
    };

    let mut rows = Vec::with_capacity(raws.len());
    let mut high = 0_i64;
    let mut medium = 0_i64;
    let mut missing_supplier = 0_i64;
    let mut missing_payment = 0_i64;
    let mut missing_delivery = 0_i64;
    let mut missing_file = 0_i64;
    let mut missing_signer = 0_i64;
    let mut amount_at_risk = 0.0_f64;

    for r in raws {
        let mut missing = Vec::new();
        if r.try_get::<bool, _>("no_supplier").unwrap_or(false) {
            missing.push(MissingItem::Supplier);
            missing_supplier += 1;
        }
        if r.try_get::<bool, _>("no_payment").unwrap_or(false) {
            missing.push(MissingItem::Payment);
            missing_payment += 1;
        }
        if r.try_get::<bool, _>("no_delivery").unwrap_or(false) {
            missing.push(MissingItem::Delivery);
            missing_delivery += 1;
        }
        if r.try_get::<bool, _>("no_file").unwrap_or(false) {
            missing.push(MissingItem::File);
            missing_file += 1;
        }
        if r.try_get::<bool, _>("no_signer").unwrap_or(false) {
            missing.push(MissingItem::Signer);
            missing_signer += 1;
        }

        if let Some(filter) = item_filter {
            if !missing.iter().any(|m| m.key() == filter) {
                continue;
            }
        }

        let verdict = assess(&missing);
        let total_amount: f64 = r.try_get("total_amount").unwrap_or(0.0);
        match verdict.risk.as_str() {
            "high" => high += 1,
            "medium" => medium += 1,
            _ => {}
        }
        if verdict.risk != "ok" {
            amount_at_risk += total_amount;
        }

        rows.push(CompletenessRow {
            contract_id: r.try_get("contract_id").unwrap_or_default(),
            contract_no: r.try_get("contract_no").unwrap_or_default(),
            title: r.try_get("title").unwrap_or_default(),
            supplier_name: r.try_get("supplier_name").ok(),
            status: r.try_get("status").unwrap_or_default(),
            total_amount,
            effective_date: r.try_get("effective_date").ok(),
            expiry_date: r.try_get("expiry_date").ok(),
            hint: if verdict.reasons.is_empty() {
                "要件齐全".to_string()
            } else {
                verdict.reasons.join("；")
            },
            missing: verdict.missing,
            missing_labels: verdict.reasons,
            completeness: verdict.completeness,
            risk: verdict.risk,
        });
    }

    let total = count_i64(rows.len());
    let incomplete = high + medium;
    let hint = if total == 0 {
        "没有生效中或待生效的已审批合同".to_string()
    } else if incomplete == 0 {
        format!("{total} 份生效合同的要件都齐全")
    } else {
        format!(
            "{total} 份生效合同中 {high} 份高危、{medium} 份待补；缺供应商 {missing_supplier} 份、缺付款条件 {missing_payment} 份、缺交付条款 {missing_delivery} 份、缺附件 {missing_file} 份、缺签署人 {missing_signer} 份，涉及合同额 {amount_at_risk:.2} 元"
        )
    };

    ApiResponse::success(
        CompletenessAudit {
            rows,
            total,
            incomplete,
            high,
            medium,
            missing_supplier,
            missing_payment,
            missing_delivery,
            missing_file,
            missing_signer,
            amount_at_risk,
            hint,
        },
        "合同要件体检完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_contract_is_ok() {
        let v = assess(&[]);
        assert_eq!(v.risk, "ok");
        assert_eq!(v.completeness, 100.0);
    }

    #[test]
    fn single_gap_is_medium() {
        let v = assess(&[MissingItem::File]);
        assert_eq!(v.risk, "medium");
        assert_eq!(v.completeness, 80.0);
        assert_eq!(v.missing, vec!["file".to_string()]);
    }

    #[test]
    fn missing_supplier_is_high() {
        let v = assess(&[MissingItem::Supplier]);
        assert_eq!(v.risk, "high");
        assert_eq!(v.reasons, vec!["未绑定供应商".to_string()]);
    }

    #[test]
    fn three_gaps_are_high() {
        let v = assess(&[
            MissingItem::Payment,
            MissingItem::Delivery,
            MissingItem::Signer,
        ]);
        assert_eq!(v.risk, "high");
        assert_eq!(v.completeness, 40.0);
    }
}
