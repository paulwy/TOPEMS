//! 采购订单合同挂接体检（T158）。
//!
//! T153 起「挂了合同就必须可下单」（生效中、未过期、不超额度），但反过来
//! 没人管：已审批订单可以完全不挂合同，也可以挂到供应商不一致、早已过期或
//! 已删除的合同上 —— 这些单在额度看板、执行偏差里都不会出现。
//!
//! 本模块做一次挂接体检：
//! - `GET /purchase-orders/contract-link-audit`：扫已审批/已确认订单，标记
//!   未挂合同、合同不存在、合同非生效中、合同供应商与订单供应商不一致；
//! - 支持 issue 过滤与天数窗口，汇总问题单数与涉及金额。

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
use uuid::Uuid;

use super::ApiState;
use crate::shared::cast::{clamp_i32, count_i64};
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const MAX_ROWS: i64 = 500;

/// 挂接问题类型。
pub const ISSUE_NO_CONTRACT: &str = "no_contract";
pub const ISSUE_CONTRACT_MISSING: &str = "contract_missing";
pub const ISSUE_CONTRACT_INVALID: &str = "contract_invalid";
pub const ISSUE_SUPPLIER_MISMATCH: &str = "supplier_mismatch";

pub fn create_routes() -> Router<ApiState> {
    Router::new().route(
        "/purchase-orders/contract-link-audit",
        get(contract_link_audit),
    )
}

/// 判断一张订单的合同挂接问题，按严重度取第一条。
#[must_use]
pub fn classify_link(
    order_supplier: &str,
    contract_id: Option<&str>,
    contract_found: bool,
    contract_status: Option<&str>,
    contract_expired: bool,
    contract_supplier_id: Option<&str>,
) -> Option<&'static str> {
    if contract_id.is_none() {
        return Some(ISSUE_NO_CONTRACT);
    }
    if !contract_found {
        return Some(ISSUE_CONTRACT_MISSING);
    }
    if contract_status != Some("approved") || contract_expired {
        return Some(ISSUE_CONTRACT_INVALID);
    }
    if let Some(cs) = contract_supplier_id {
        if !cs.trim().is_empty() && !cs.eq_ignore_ascii_case(order_supplier.trim()) {
            return Some(ISSUE_SUPPLIER_MISMATCH);
        }
    }
    None
}

#[derive(Debug, Deserialize)]
pub struct AuditQuery {
    /// 只看某一类问题：no_contract / contract_missing / contract_invalid / supplier_mismatch。
    pub issue: Option<String>,
    /// 最近多少天创建的订单，默认 180。
    pub days: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkAuditRow {
    pub order_id: String,
    pub order_no: String,
    pub order_status: String,
    pub order_amount: f64,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub contract_id: Option<String>,
    pub contract_no: Option<String>,
    pub contract_status: Option<String>,
    pub contract_supplier_name: Option<String>,
    pub created_at: Option<String>,
    pub issue: String,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkAudit {
    pub rows: Vec<LinkAuditRow>,
    pub total: i64,
    pub no_contract: i64,
    pub contract_missing: i64,
    pub contract_invalid: i64,
    pub supplier_mismatch: i64,
    pub affected_amount: f64,
    pub window_days: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase:read"])),
    path = "/purchase-orders/contract-link-audit",
    operation_id = "scm_purchase_orders_contract_link_audit",
    params(
        ("issue" = Option<String>, Query, description = "问题类型过滤"),
        ("days" = Option<i64>, Query, description = "最近多少天，默认 180")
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
pub async fn contract_link_audit(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<AuditQuery>,
) -> ApiResponse<LinkAudit> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let days = q.days.unwrap_or(180).clamp(1, 3650);
    let issue_filter = q
        .issue
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let raws = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT o.id, o.po_no, o.status, COALESCE(o.total_amount, 0)::float8 AS total_amount,
               o.supplier_id::text AS supplier_id,
               sup.name AS supplier_name,
               o.contract_id::text AS contract_id,
               c.contract_no, c.status AS contract_status,
               (c.expiry_date - CURRENT_DATE)::int AS days_left,
               c.supplier_id AS contract_supplier_id,
               c.supplier_name AS contract_supplier_name,
               to_char(o.created_at, 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.purchase_orders o
        LEFT JOIN scm.suppliers sup ON sup.id = o.supplier_id
        LEFT JOIN scm.purchase_contracts c
          ON c.id = o.contract_id AND c.tenant_id = o.tenant_id AND c.deleted_at IS NULL
        WHERE o.tenant_id = $1::uuid AND o.deleted_at IS NULL
          AND o.status IN ('approved', 'confirmed')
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
            tracing::error!("查询合同挂接体检失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询合同挂接体检失败", e));
        }
    };

    let mut rows = Vec::new();
    let mut no_contract = 0_i64;
    let mut contract_missing = 0_i64;
    let mut contract_invalid = 0_i64;
    let mut supplier_mismatch = 0_i64;
    let mut affected_amount = 0.0_f64;

    for r in raws {
        let order_supplier: Option<String> = r.try_get("supplier_id").ok();
        let contract_id: Option<String> = r.try_get("contract_id").ok();
        let contract_no: Option<String> = r.try_get("contract_no").ok();
        let contract_status: Option<String> = r.try_get("contract_status").ok();
        let contract_supplier_name: Option<String> = r.try_get("contract_supplier_name").ok();
        let contract_supplier_id: Option<String> = r.try_get("contract_supplier_id").ok();
        let days_left: Option<i64> = r
            .try_get::<Option<i32>, _>("days_left")
            .ok()
            .flatten()
            .map(i64::from);
        let issue = classify_link(
            order_supplier.as_deref().unwrap_or_default(),
            contract_id.as_deref(),
            contract_no.is_some(),
            contract_status.as_deref(),
            days_left.is_some_and(|d| d < 0),
            contract_supplier_id.as_deref(),
        );
        let Some(issue) = issue else { continue };
        if let Some(want) = issue_filter.as_deref() {
            if issue != want {
                continue;
            }
        }

        let order_id: Uuid = r.try_get("id").unwrap_or_default();
        let order_no: String = r.try_get("po_no").unwrap_or_default();
        let order_status: String = r.try_get("status").unwrap_or_default();
        let order_amount: f64 = r.try_get("total_amount").unwrap_or(0.0);
        let supplier_name: Option<String> = r.try_get("supplier_name").ok();
        let created_at: Option<String> = r.try_get("created_at").ok();

        let hint = match issue {
            ISSUE_NO_CONTRACT => {
                format!("订单 {order_no} 已审批但未挂采购合同，额度与执行统计都不会覆盖它")
            }
            ISSUE_CONTRACT_MISSING => {
                format!("订单 {order_no} 挂的合同不存在或已删除，{order_amount:.2} 元没有合同依据")
            }
            ISSUE_CONTRACT_INVALID => {
                let state = if days_left.is_some_and(|d| d < 0) {
                    "已过期".to_string()
                } else {
                    super::contract_orderability::status_label(
                        contract_status.as_deref().unwrap_or_default(),
                    )
                    .to_string()
                };
                format!(
                    "订单 {order_no} 挂的合同 {} 当前{state}，不属于生效中合同",
                    contract_no.as_deref().unwrap_or("-")
                )
            }
            ISSUE_SUPPLIER_MISMATCH => format!(
                "订单 {order_no} 的供应商与合同 {} 的签约供应商（{}）不一致",
                contract_no.as_deref().unwrap_or("-"),
                contract_supplier_name.as_deref().unwrap_or("-")
            ),
            _ => String::new(),
        };

        match issue {
            ISSUE_NO_CONTRACT => no_contract += 1,
            ISSUE_CONTRACT_MISSING => contract_missing += 1,
            ISSUE_CONTRACT_INVALID => contract_invalid += 1,
            ISSUE_SUPPLIER_MISMATCH => supplier_mismatch += 1,
            _ => {}
        }
        affected_amount += order_amount;

        rows.push(LinkAuditRow {
            order_id: order_id.to_string(),
            order_no,
            order_status,
            order_amount,
            supplier_id: order_supplier,
            supplier_name,
            contract_id,
            contract_no,
            contract_status,
            contract_supplier_name,
            created_at,
            issue: issue.to_string(),
            hint,
        });
    }

    let total = count_i64(rows.len());
    let hint = if total == 0 {
        format!("最近 {days} 天已审批订单的合同挂接都正常")
    } else {
        format!(
            "最近 {days} 天 {total} 张已审批订单挂接异常：未挂合同 {no_contract} 张、合同不存在 {contract_missing} 张、合同非生效中 {contract_invalid} 张、供应商不一致 {supplier_mismatch} 张，涉及金额 {affected_amount:.2} 元"
        )
    };

    ApiResponse::success(
        LinkAudit {
            rows,
            total,
            no_contract,
            contract_missing,
            contract_invalid,
            supplier_mismatch,
            affected_amount,
            window_days: days,
            hint,
        },
        "合同挂接体检完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_contract_is_flagged() {
        assert_eq!(
            classify_link("sup-1", None, false, None, false, None),
            Some(ISSUE_NO_CONTRACT)
        );
    }

    #[test]
    fn removed_contract_is_flagged() {
        assert_eq!(
            classify_link("sup-1", Some("c-1"), false, None, false, None),
            Some(ISSUE_CONTRACT_MISSING)
        );
    }

    #[test]
    fn non_approved_contract_is_invalid() {
        assert_eq!(
            classify_link(
                "sup-1",
                Some("c-1"),
                true,
                Some("draft"),
                false,
                Some("sup-1")
            ),
            Some(ISSUE_CONTRACT_INVALID)
        );
    }

    #[test]
    fn supplier_mismatch_is_flagged_case_insensitively() {
        assert_eq!(
            classify_link(
                "a1510000-0000-4000-8000-000000000001",
                Some("c-1"),
                true,
                Some("approved"),
                false,
                Some("A1510000-0000-4000-8000-000000000002")
            ),
            Some(ISSUE_SUPPLIER_MISMATCH)
        );
    }

    #[test]
    fn healthy_link_returns_none() {
        assert_eq!(
            classify_link(
                "sup-1",
                Some("c-1"),
                true,
                Some("approved"),
                false,
                Some("SUP-1")
            ),
            None
        );
    }
}
