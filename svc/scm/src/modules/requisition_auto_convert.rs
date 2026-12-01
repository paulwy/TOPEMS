#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::as_conversions
)]
//! 审批后自动转单预检（T66）。
//!
//! 寻源策略的 `autoConvertRequisition` 现在会在审批通过时直接落采购订单。
//! 但这个开关「按下之后会影响谁」在此前无从得知：这里把已审批的申请分三类
//! 摆出来——可直接转单、缺供应商转不了、已转过单——让开关有据可依。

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

use super::sourcing_rules::load_auto_convert_requisition;
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route(
        "/sourcing/requisition-convert/preview",
        get(convert_preview),
    )
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertCandidate {
    pub requisition_id: String,
    pub requisition_no: String,
    pub title: String,
    pub total_amount: Option<f64>,
    /// convertible / missing_supplier / converted
    pub state: String,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConvertPreviewSummary {
    /// 已审批、尚未转单且供应商齐全——开关打开后会被自动转单
    pub convertible: i64,
    /// 已审批但缺供应商，自动转单会跳过
    pub missing_supplier: i64,
    /// 已经转过单
    pub converted: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertPreview {
    pub auto_convert_enabled: bool,
    pub summary: ConvertPreviewSummary,
    pub candidates: Vec<ConvertCandidate>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/sourcing/requisition-convert/preview",
    responses(
        (status = 200, description = "自动转单预检（可转/缺供应商/已转）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn convert_preview(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ConvertPreview> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-requisition:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let enabled = load_auto_convert_requisition(&mut **txn, tenant).await;

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT r.id::text AS id,
               COALESCE(r.requisition_no, r.id::text) AS requisition_no,
               r.title,
               r.total_amount::float8 AS total_amount,
               r.supplier_id IS NOT NULL AS has_supplier,
               EXISTS (
                   SELECT 1 FROM scm.purchase_orders po
                   WHERE po.requisition_id = r.id AND po.deleted_at IS NULL
               ) AS has_order
        FROM scm.purchase_requisitions r
        WHERE r.deleted_at IS NULL
          AND r.status IN ('approved', 'converted')
        ORDER BY r.approved_at DESC NULLS LAST, r.created_at DESC
        LIMIT 200
        "#
    ))
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取待转单申请失败: {}", e);
            return ApiResponse::server_error("读取待转单申请失败");
        }
    };

    let mut out = ConvertPreview {
        auto_convert_enabled: enabled,
        summary: ConvertPreviewSummary::default(),
        candidates: Vec::new(),
    };
    for row in rows {
        let has_supplier: bool = row.try_get("has_supplier").unwrap_or(false);
        let has_order: bool = row.try_get("has_order").unwrap_or(false);
        let (state_key, reason) = if has_order {
            out.summary.converted += 1;
            ("converted", None)
        } else if !has_supplier {
            out.summary.missing_supplier += 1;
            (
                "missing_supplier",
                Some("申请缺少供应商，自动转单会跳过：请先补选供应商".to_string()),
            )
        } else {
            out.summary.convertible += 1;
            ("convertible", None)
        };
        out.candidates.push(ConvertCandidate {
            requisition_id: row.try_get("id").unwrap_or_default(),
            requisition_no: row.try_get("requisition_no").unwrap_or_default(),
            title: row.try_get("title").unwrap_or_default(),
            total_amount: row.try_get("total_amount").ok(),
            state: state_key.to_string(),
            reason,
        });
    }

    ApiResponse::success(out, "自动转单预检")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_counts_are_independent() {
        let mut s = ConvertPreviewSummary::default();
        s.convertible += 2;
        s.missing_supplier += 1;
        s.converted += 3;
        assert_eq!(s.convertible + s.missing_supplier + s.converted, 6);
    }
}
