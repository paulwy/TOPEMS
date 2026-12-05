//! 续签发起后的待重新提审队列（T152）。
//!
//! T151 的提前续签会把合同置回 `draft` 并清空审批标记：期限已改、必须重走
//! submit / approve。但合同列表里它只是一张普通草稿，和新建草稿混在一起，
//! 没人看得出「这是续签回来、还等着重新提审」；而它又已经不在到期看板里
//! （看板只扫 approved），发起续签后很容易永远卡在草稿。
//!
//! 本模块只做一件事：把备注里带「提前续签」审计行、当前仍是 draft 的合同
//! 单独列出来，标出等了几天、当时为什么续、续到什么时候，支持逐行 / 批量
//! 重新提审（复用既有 submit 端点，不新增状态机）。

use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use chrono::{NaiveDate, NaiveDateTime, Utc};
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

const MAX_ROWS: i64 = 500;
const STALE_DAYS: i64 = 3;
const RENEW_MARK: &str = "提前续签：";

pub fn create_routes() -> Router<ApiState> {
    Router::new().route(
        "/purchase-contracts/renewal-followup-board",
        get(followup_board),
    )
}

#[derive(Debug, Deserialize)]
pub struct FollowupQuery {
    /// 仅保留「续签后新到期日还有几天」不超过该值的行；0 表示不过滤。
    pub days: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowupRow {
    pub contract_id: String,
    pub contract_no: String,
    pub title: String,
    pub supplier_name: Option<String>,
    pub expiry_date: String,
    pub days_to_expiry: i64,
    pub total_amount: f64,
    pub wait_days: i64,
    pub renewed_by: String,
    pub reason: String,
    pub stale: bool,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowupBoard {
    pub rows: Vec<FollowupRow>,
    pub total: i64,
    pub stale: i64,
    pub expiring_soon: i64,
    pub amount: f64,
    pub stale_days: i64,
    pub hint: String,
}

/// 从备注里取最后一条「提前续签」审计行：时间、操作人、原因。
#[must_use]
pub fn parse_renew_note(remarks: &str) -> Option<(NaiveDateTime, String, String)> {
    remarks.lines().rev().find_map(|line| {
        let rest = line.strip_prefix('[')?;
        let (stamp, tail) = rest.split_once("] ")?;
        let tail = tail.strip_prefix(RENEW_MARK)?;
        let (dt_part, operator) = stamp.rsplit_once(' ')?;
        let at = NaiveDateTime::parse_from_str(dt_part, "%Y-%m-%d %H:%M").ok()?;
        Some((at, operator.to_string(), tail.trim().to_string()))
    })
}

/// 单行提示：先说等了多久，再说到期日还剩多少。
#[must_use]
pub fn followup_hint(wait_days: i64, days_to_expiry: i64) -> String {
    let waited = if wait_days <= 0 {
        "今天发起，待重新提审".to_string()
    } else {
        format!("已等 {wait_days} 天未重新提审")
    };
    let expiry = match days_to_expiry {
        d if d < 0 => format!("但新到期日已过去 {} 天", -d),
        0 => "且今天就是新到期日".to_string(),
        d if d <= 30 => format!("新到期日只剩 {d} 天"),
        d => format!("新到期日还有 {d} 天"),
    };
    format!("{waited}；{expiry}")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-contract:read"])),
    path = "/purchase-contracts/renewal-followup-board",
    params(("days" = Option<i64>, Query, description = "仅保留新到期日剩余天数不超过该值的行；0/不传表示不过滤")),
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
pub async fn followup_board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<FollowupQuery>,
) -> ApiResponse<FollowupBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-contract:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let only_within = q.days.unwrap_or(0);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let raws = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, contract_no, title, supplier_name, COALESCE(remarks, '') AS remarks,
               to_char(expiry_date, 'YYYY-MM-DD') AS expiry_date,
               (expiry_date - CURRENT_DATE)::int AS days_to_expiry,
               COALESCE(total_amount, 0)::float8 AS total_amount
        FROM scm.purchase_contracts
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND status = 'draft'
          AND remarks LIKE '%提前续签：%'
        ORDER BY updated_at DESC
        LIMIT $2
        "#
    ))
    .bind(tenant)
    .bind(MAX_ROWS)
    .fetch_all(&mut **txn)
    .await;
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let raws = match raws {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询续签待提审队列失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询续签待提审队列失败", e));
        }
    };

    let today = Utc::now().date_naive();
    let now = Utc::now().naive_utc();
    let mut rows = Vec::new();
    for r in raws {
        let remarks: String = r.try_get("remarks").unwrap_or_default();
        let Some((at, operator, reason)) = parse_renew_note(&remarks) else {
            continue;
        };
        let expiry_str: String = r.try_get("expiry_date").unwrap_or_default();
        let days_to_expiry: i64 = match r.try_get::<i32, _>("days_to_expiry") {
            Ok(v) => i64::from(v),
            Err(_) => NaiveDate::parse_from_str(&expiry_str, "%Y-%m-%d")
                .map(|d| (d - today).num_days())
                .unwrap_or(0),
        };
        if only_within > 0 && days_to_expiry > only_within {
            continue;
        }
        let wait_days = (now - at).num_days().max(0);
        rows.push(FollowupRow {
            contract_id: r
                .try_get::<uuid::Uuid, _>("id")
                .map(|v| v.to_string())
                .unwrap_or_default(),
            contract_no: r.try_get("contract_no").unwrap_or_default(),
            title: r.try_get("title").unwrap_or_default(),
            supplier_name: r.try_get("supplier_name").ok(),
            expiry_date: expiry_str,
            days_to_expiry,
            total_amount: r.try_get("total_amount").unwrap_or(0.0),
            wait_days,
            renewed_by: operator,
            reason,
            stale: wait_days > STALE_DAYS,
            hint: followup_hint(wait_days, days_to_expiry),
        });
    }
    rows.sort_by(|a, b| {
        b.wait_days
            .cmp(&a.wait_days)
            .then(a.days_to_expiry.cmp(&b.days_to_expiry))
    });

    let total = count_i64(rows.len());
    let stale = count_i64(rows.iter().filter(|r| r.stale).count());
    let expiring_soon = count_i64(
        rows.iter()
            .filter(|r| (0..=30).contains(&r.days_to_expiry))
            .count(),
    );
    let amount = (rows.iter().map(|r| r.total_amount).sum::<f64>() * 100.0).round() / 100.0;
    let hint = if total == 0 {
        "没有续签后待重新提审的合同".to_string()
    } else if stale > 0 {
        format!("{total} 份续签合同仍停在草稿，其中 {stale} 份已超过 {STALE_DAYS} 天没重新提审")
    } else {
        format!("{total} 份续签合同待重新提审（合同额 {amount:.2} 元）")
    };

    ApiResponse::success(
        FollowupBoard {
            rows,
            total,
            stale,
            expiring_soon,
            amount,
            stale_days: STALE_DAYS,
            hint,
        },
        "续签待重新提审队列",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_last_renew_note() {
        let remarks = "旧备注\n[2026-12-01 09:30 admin] 提前续签：年度框架续签\n[2026-12-03 10:00 ops] 提前续签：价格下调 2%";
        let (at, operator, reason) = parse_renew_note(remarks).unwrap();
        assert_eq!(
            at,
            NaiveDate::from_ymd_opt(2026, 12, 3)
                .unwrap()
                .and_hms_opt(10, 0, 0)
                .unwrap()
        );
        assert_eq!(operator, "ops");
        assert_eq!(reason, "价格下调 2%");
    }

    #[test]
    fn ignores_notes_without_renew_mark() {
        assert!(parse_renew_note("旧备注\n[2026-12-01 09:30 admin] 审批通过：ok").is_none());
        assert!(parse_renew_note("").is_none());
    }

    #[test]
    fn hint_talks_wait_and_expiry() {
        let h = followup_hint(5, 12);
        assert!(h.contains("已等 5 天未重新提审"), "{h}");
        assert!(h.contains("新到期日只剩 12 天"), "{h}");
        assert_eq!(
            followup_hint(0, 45),
            "今天发起，待重新提审；新到期日还有 45 天"
        );
    }
}
