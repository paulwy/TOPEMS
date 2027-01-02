//! 采购合同到期续签看板（T151）。
//!
//! 合同页只有「已过期 / 已终止」才能续签：生效中的合同哪怕下个月就到期，
//! 页面既不提示、也不允许提前发起续签，只能等它过期后采购才被动发现，
//! 期间下单可能撞上无合同可挂的断档。
//!
//! 本模块补两件事：
//! - `GET  /purchase-contracts/renewal-board?days=90`：把 approved 且即将到期
//!   （含已过期未处理）的合同按到期日排出来，带剩余天数、合同额、已下单额、
//!   执行率与剩余额度，超期/30 天内单独汇总；
//! - `POST /purchase-contracts/{id}/renew-early`：对生效中的合同提前发起续签：
//!   写新到期日、退回 draft、清空审批结果，并追加审计备注，之后仍要走
//!   submit / approve，期限变更不能绕过审批。
//!
//! 口径：只统计 `deleted_at IS NULL` 且 `status='approved'` 的合同；
//! 已下单额与执行率沿用 `contract_execution` 的口径（挂在该合同下的全部有效订单）。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::contract_execution::{execution_rate, remaining_amount};
use super::requisition_resubmit_approval::append_note;
use super::ApiState;
use crate::shared::cast::{clamp_i32, count_i64};
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const DEFAULT_WINDOW_DAYS: i64 = 90;
const MAX_WINDOW_DAYS: i64 = 365;
const MAX_ROWS: i64 = 500;
const MIN_REASON_LEN: usize = 4;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-contracts/renewal-board", get(renewal_board))
        .route("/purchase-contracts/{id}/renew-early", post(renew_early))
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    pub days: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenewalRow {
    pub contract_id: String,
    pub contract_no: String,
    pub title: String,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub expiry_date: String,
    pub days_left: i64,
    /// overdue / d30 / d60 / d90
    pub bucket: String,
    pub total_amount: f64,
    pub ordered_amount: f64,
    pub remaining_amount: f64,
    pub execution_rate: f64,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenewalBoard {
    pub rows: Vec<RenewalRow>,
    pub total: i64,
    pub overdue: i64,
    pub within30: i64,
    pub amount: f64,
    pub window_days: i64,
    pub hint: String,
}

/// 到期分档：已过期 / 30 天内 / 60 天内 / 窗口内。
#[must_use]
pub fn renewal_bucket(days_left: i64) -> &'static str {
    if days_left < 0 {
        "overdue"
    } else if days_left <= 30 {
        "d30"
    } else if days_left <= 60 {
        "d60"
    } else {
        "d90"
    }
}

/// 单行提示：先把「已经过期」和「快到期但额度没用完」说清楚。
#[must_use]
pub fn renewal_hint(days_left: i64, remaining: f64, execution_rate: f64) -> String {
    let mut parts = Vec::new();
    if days_left < 0 {
        parts.push(format!("已过期 {} 天，仍未续签", -days_left));
    } else if days_left == 0 {
        parts.push("今天到期".to_string());
    } else {
        parts.push(format!("还有 {days_left} 天到期"));
    }
    if remaining > 0.0 && execution_rate < 80.0 {
        parts.push(format!(
            "剩余额度 {remaining:.2} 元（执行率 {execution_rate:.1}%）"
        ));
    }
    parts.join("；")
}

fn normalize_window(days: Option<i64>) -> i64 {
    match days {
        Some(v) if v > 0 => v.min(MAX_WINDOW_DAYS),
        _ => DEFAULT_WINDOW_DAYS,
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-contract:read"])),
    path = "/purchase-contracts/renewal-board",
    params(("days" = Option<i64>, Query, description = "提前多少天纳入看板，默认 90，最大 365")),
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
pub async fn renewal_board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<RenewalBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-contract:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let window_days = normalize_window(q.days);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("复用请求事务失败: {}", e);
            return ApiResponse::server_error("rls transaction unavailable");
        }
    };
    let raws = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT c.id, c.contract_no, c.title, c.supplier_id, c.supplier_name,
               to_char(c.expiry_date, 'YYYY-MM-DD') AS expiry_date,
               (c.expiry_date - CURRENT_DATE)::int AS days_left,
               COALESCE(c.total_amount, 0)::float8 AS total_amount,
               COALESCE((
                   SELECT SUM(COALESCE(o.total_amount, 0))
                   FROM scm.purchase_orders o
                   WHERE o.contract_id = c.id AND o.tenant_id = c.tenant_id
                     AND o.deleted_at IS NULL
               ), 0)::float8 AS ordered_amount
        FROM scm.purchase_contracts c
        WHERE c.tenant_id = $1::uuid AND c.deleted_at IS NULL
          AND c.status = 'approved' AND c.expiry_date IS NOT NULL
          AND c.expiry_date <= CURRENT_DATE + ($2::int)
        ORDER BY c.expiry_date ASC, c.contract_no ASC
        LIMIT $3
        "#
    ))
    .bind(tenant)
    .bind(clamp_i32(window_days))
    .bind(MAX_ROWS)
    .fetch_all(&mut scope)
    .await;
    drop(scope);
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let raws = match raws {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询合同到期看板失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询合同到期看板失败", e));
        }
    };

    let mut rows = Vec::with_capacity(raws.len());
    for r in raws {
        let total_amount: f64 = r.try_get("total_amount").unwrap_or(0.0);
        let ordered_amount: f64 = r.try_get("ordered_amount").unwrap_or(0.0);
        let days_left: i64 = r.try_get::<i32, _>("days_left").map(i64::from).unwrap_or(0);
        let remaining = remaining_amount(total_amount, ordered_amount);
        let rate = execution_rate(total_amount, ordered_amount);
        rows.push(RenewalRow {
            contract_id: r
                .try_get::<Uuid, _>("id")
                .map(|v| v.to_string())
                .unwrap_or_default(),
            contract_no: r.try_get("contract_no").unwrap_or_default(),
            title: r.try_get("title").unwrap_or_default(),
            supplier_id: r
                .try_get::<Option<Uuid>, _>("supplier_id")
                .ok()
                .flatten()
                .map(|v| v.to_string()),
            supplier_name: r.try_get("supplier_name").ok(),
            expiry_date: r.try_get("expiry_date").unwrap_or_default(),
            days_left,
            bucket: renewal_bucket(days_left).to_string(),
            total_amount,
            ordered_amount,
            remaining_amount: remaining,
            execution_rate: rate,
            hint: renewal_hint(days_left, remaining, rate),
        });
    }

    let total = count_i64(rows.len());
    let overdue = count_i64(rows.iter().filter(|r| r.days_left < 0).count());
    let within30 = count_i64(
        rows.iter()
            .filter(|r| (0..=30).contains(&r.days_left))
            .count(),
    );
    let amount = (rows.iter().map(|r| r.total_amount).sum::<f64>() * 100.0).round() / 100.0;
    let hint = if total == 0 {
        format!("未来 {window_days} 天内没有到期的生效合同")
    } else {
        format!(
            "{total} 份合同将在 {window_days} 天内到期（合同额 {amount:.2} 元），其中 {overdue} 份已过期、{within30} 份 30 天内到期"
        )
    };

    ApiResponse::success(
        RenewalBoard {
            rows,
            total,
            overdue,
            within30,
            amount,
            window_days,
            hint,
        },
        "合同到期续签看板",
    )
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenewEarlyRequest {
    pub expiry_date: String,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenewEarlyOutcome {
    pub contract_id: String,
    pub contract_no: String,
    pub status: String,
    pub expiry_date: String,
    pub reason: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-contract:write"])),
    path = "/purchase-contracts/{id}/renew-early",
    params(("id" = String, Path, description = "采购合同 id")),
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-contracts"
)]
pub async fn renew_early(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<RenewEarlyRequest>,
) -> ApiResponse<RenewEarlyOutcome> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-contract:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let contract_id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购合同ID".to_string(),
            ))
        }
    };
    let new_expiry = match NaiveDate::parse_from_str(req.expiry_date.trim(), "%Y-%m-%d") {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "新到期日格式应为 YYYY-MM-DD".to_string(),
            ))
        }
    };
    let reason = req.reason.as_deref().unwrap_or("").trim();
    if reason.chars().count() < MIN_REASON_LEN {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "请填写至少 {MIN_REASON_LEN} 个字的续签原因"
        )));
    }

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let current = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT contract_no, expiry_date, remarks
        FROM scm.purchase_contracts
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
          AND status = 'approved'
        FOR UPDATE
        "#
    ))
    .bind(contract_id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    let current = match current {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "只有生效中的合同可以提前续签".to_string(),
            ))
        }
        Err(e) => {
            tracing::error!("读取待续签合同失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("读取待续签合同失败".to_string()));
        }
    };

    let contract_no: String = current.try_get("contract_no").unwrap_or_default();
    let old_expiry: Option<NaiveDate> = current.try_get("expiry_date").ok();
    if let Some(old) = old_expiry {
        if new_expiry <= old {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "新到期日必须晚于当前到期日".to_string(),
            ));
        }
    }
    let existing_remarks: Option<String> = current.try_get("remarks").ok();
    let audit = append_note(
        existing_remarks.as_deref(),
        &claims.username,
        "提前续签",
        reason,
        Utc::now(),
    );

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_contracts SET
            status = 'draft',
            expiry_date = $1::date,
            approval_status = NULL,
            approver = NULL,
            approved_at = NULL,
            remarks = $2,
            updated_at = now()
        WHERE id = $3 AND tenant_id = $4::uuid AND deleted_at IS NULL
          AND status = 'approved'
        RETURNING contract_no, to_char(expiry_date, 'YYYY-MM-DD') AS expiry_date
        "#
    ))
    .bind(new_expiry)
    .bind(&audit)
    .bind(contract_id)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await;

    let updated = match updated {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("提前续签失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("提前续签失败".to_string()));
        }
    };
    let out_no: String = updated.try_get("contract_no").unwrap_or(contract_no);
    let out_expiry: String = updated.try_get("expiry_date").unwrap_or_default();
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("提前续签提交事务失败: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        RenewEarlyOutcome {
            contract_id: contract_id.to_string(),
            contract_no: out_no,
            status: "draft".to_string(),
            expiry_date: out_expiry,
            reason: reason.to_string(),
        },
        "已发起提前续签，合同退回草稿待重新审批",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_boundaries() {
        assert_eq!(renewal_bucket(-1), "overdue");
        assert_eq!(renewal_bucket(0), "d30");
        assert_eq!(renewal_bucket(30), "d30");
        assert_eq!(renewal_bucket(31), "d60");
        assert_eq!(renewal_bucket(60), "d60");
        assert_eq!(renewal_bucket(61), "d90");
    }

    #[test]
    fn hint_calls_out_overdue_and_unused_quota() {
        let h = renewal_hint(-3, 5000.0, 20.0);
        assert!(h.contains("已过期 3 天"), "{h}");
        assert!(h.contains("剩余额度 5000.00 元"), "{h}");
    }

    #[test]
    fn hint_for_healthy_contract_keeps_short() {
        let h = renewal_hint(45, 0.0, 100.0);
        assert_eq!(h, "还有 45 天到期");
    }

    #[test]
    fn window_defaults_and_clamps() {
        assert_eq!(normalize_window(None), 90);
        assert_eq!(normalize_window(Some(0)), 90);
        assert_eq!(normalize_window(Some(30)), 30);
        assert_eq!(normalize_window(Some(999)), 365);
    }
}
