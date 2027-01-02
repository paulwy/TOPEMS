//! 采购申请「重提后的审批」追踪（T149）。
//!
//! T147 退回、T148 补齐重提之后，申请重新进入 pending，但和普通待审申请混在一起：
//! 审批人看不出这是「被退回返工过、已经改过一轮」的单子，也不知道等了几天，
//! 重提的努力很容易再次沉底。
//!
//! 本模块只盯「备注里带重新提交审批标记」的 pending 申请：
//! - 台账：按重提后等待天数排序，算明细/供应商/金额、重提轮次与最近一次说明；
//! - 撤回：审批人暂时不批或申请人要再改，填原因把申请撤回草稿（清空审批标记），
//!   不占用「已提交」名额，避免为了改一个字只能驳回重来。
//!
//! 审批通过 / 驳回仍走原有的 approve / reject：那条路径带自动转单开关与权限校验，
//! 不在本模块重复实现，前端在这张队列里可直接对单张调用。
//!
//! 口径：等待天数从 updated_at 起算（T148 重提会刷新 updated_at）；
//! 重提轮次按备注中「重新提交审批」出现次数计。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::models::purchase_requisition::PurchaseRequisition;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const MAX_ROWS: i64 = 500;
const MIN_REASON_LEN: usize = 4;
const RESUBMIT_MARKER: &str = "重新提交审批";

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-requisitions/resubmit-approval-board",
            get(resubmit_board),
        )
        .route(
            "/purchase-requisitions/{id}/withdraw",
            post(withdraw_requisition),
        )
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResubmitRow {
    pub requisition_id: String,
    pub requisition_no: Option<String>,
    pub title: String,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub total_amount: Option<f64>,
    pub item_count: i64,
    pub wait_days: i64,
    pub round: i64,
    pub last_note: Option<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResubmitBoard {
    pub rows: Vec<ResubmitRow>,
    pub total: i64,
    pub overdue: i64,
    pub amount: f64,
    pub stale_days: i64,
    pub hint: String,
}

#[derive(Debug, FromRow)]
struct RawRow {
    id: Uuid,
    requisition_no: Option<String>,
    title: String,
    supplier_id: Option<Uuid>,
    supplier_name: Option<String>,
    total_amount: Option<f64>,
    item_count: i64,
    wait_days: i64,
    remarks: Option<String>,
}

/// 备注里「重新提交审批」出现过几次，即返工重提轮次。
#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
#[must_use]
pub fn resubmit_round(remarks: Option<&str>) -> i64 {
    count_i64(
        remarks
            .map(|r| r.matches(RESUBMIT_MARKER).count())
            .unwrap_or(0),
    )
}

/// 最近一条重提说明（备注里含标记的最后一行）。
#[must_use]
pub fn last_resubmit_note(remarks: Option<&str>) -> Option<String> {
    remarks
        .and_then(|r| {
            r.lines()
                .rev()
                .find(|line| line.contains(RESUBMIT_MARKER))
                .map(str::trim)
                .map(str::to_string)
        })
        .filter(|s| !s.is_empty())
}

fn row_hint(wait_days: i64, stale_days: i64, has_supplier: bool, item_count: i64) -> String {
    let mut parts = Vec::new();
    if wait_days >= stale_days {
        parts.push(format!("重提后已等待 {wait_days} 天，建议尽快处理"));
    } else {
        parts.push("重提后待审批".to_string());
    }
    if item_count <= 0 {
        parts.push("但没有明细，通过后也转不了单".to_string());
    }
    if !has_supplier {
        parts.push("且缺供应商，自动转单会跳过".to_string());
    }
    parts.join("；")
}

/// 备注追加审计行，保留原备注。
#[must_use]
pub fn append_note(
    existing: Option<&str>,
    operator: &str,
    action: &str,
    reason: &str,
    at: DateTime<Utc>,
) -> String {
    let line = format!(
        "[{} {}] {}：{}",
        at.format("%Y-%m-%d %H:%M"),
        operator,
        action,
        reason.trim()
    );
    match existing.map(str::trim).filter(|s| !s.is_empty()) {
        Some(prev) => format!("{prev}\n{line}"),
        None => line,
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-requisition:read"])),
    path = "/purchase-requisitions/resubmit-approval-board",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
pub async fn resubmit_board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ResubmitBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(t) => t,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-requisition:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("复用请求事务失败: {}", e);
            return ApiResponse::server_error("rls transaction unavailable");
        }
    };
    let raws = sqlx::query_as::<_, RawRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT r.id, r.requisition_no, r.title, r.supplier_id, r.supplier_name,
               COALESCE(r.total_amount, 0)::float8 AS total_amount,
               GREATEST(0, EXTRACT(DAY FROM now() - r.updated_at)::int)::bigint AS wait_days,
               (SELECT COUNT(*) FROM scm.purchase_requisition_items i
                 WHERE i.requisition_id = r.id AND i.deleted_at IS NULL) AS item_count,
               r.remarks
        FROM scm.purchase_requisitions r
        WHERE r.deleted_at IS NULL AND r.tenant_id = $1::uuid
          AND r.status = 'pending'
          AND COALESCE(r.remarks, '') LIKE '%' || $2 || '%'
        ORDER BY r.updated_at ASC
        LIMIT $3
        "#
    ))
    .bind(tenant)
    .bind(RESUBMIT_MARKER)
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
            tracing::error!("查询重提待审申请失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询重提待审申请失败", e));
        }
    };

    const STALE_DAYS: i64 = 3;
    let mut rows = Vec::with_capacity(raws.len());
    for r in raws {
        let round = resubmit_round(r.remarks.as_deref());
        rows.push(ResubmitRow {
            requisition_id: r.id.to_string(),
            requisition_no: r.requisition_no,
            title: r.title,
            supplier_id: r.supplier_id.map(|v| v.to_string()),
            supplier_name: r.supplier_name,
            total_amount: r.total_amount,
            item_count: r.item_count,
            wait_days: r.wait_days,
            round,
            last_note: last_resubmit_note(r.remarks.as_deref()),
            hint: row_hint(
                r.wait_days,
                STALE_DAYS,
                r.supplier_id.is_some(),
                r.item_count,
            ),
        });
    }

    let total = count_i64(rows.len());
    let overdue = count_i64(rows.iter().filter(|r| r.wait_days >= STALE_DAYS).count());
    let amount = rows
        .iter()
        .map(|r| r.total_amount.unwrap_or(0.0))
        .sum::<f64>();
    let amount = (amount * 100.0).round() / 100.0;
    let hint = format!(
        "{total} 张返工重提的申请在等审批（{amount:.2} 元），其中 {overdue} 张已超过 {STALE_DAYS} 天"
    );

    ApiResponse::success(
        ResubmitBoard {
            rows,
            total,
            overdue,
            amount,
            stale_days: STALE_DAYS,
            hint,
        },
        "重提待审申请队列",
    )
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WithdrawRequest {
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WithdrawOutcome {
    pub requisition_id: String,
    pub requisition_no: Option<String>,
    pub status: String,
    pub reason: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    path = "/purchase-requisitions/{id}/withdraw",
    request_body(content = Object, description = "任意 JSON 请求体"),
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
pub async fn withdraw_requisition(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<WithdrawRequest>,
) -> ApiResponse<WithdrawOutcome> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(t) => t,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-requisition:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "无效的采购申请ID".to_string(),
            ))
        }
    };
    let reason = req.reason.as_deref().unwrap_or("").trim();
    if reason.chars().count() < MIN_REASON_LEN {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "请填写至少 {MIN_REASON_LEN} 个字的原因"
        )));
    }

    let current = sqlx::query_as::<_, PurchaseRequisition>(only_own_schema_query!(
        "scm",
        "SELECT * FROM scm.purchase_requisitions WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid FOR UPDATE"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await;
    let current = match current {
        Ok(v) => v,
        Err(sqlx::Error::RowNotFound) => {
            return ApiResponse::from(TopemsError::NotFound("采购申请不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("加载采购申请失败: {}", e);
            return ApiResponse::from(TopemsError::internal("加载采购申请失败", e));
        }
    };
    if current.status != "pending" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "只有审批中的申请才能撤回".to_string(),
        ));
    }

    let remarks = append_note(
        current.remarks.as_deref(),
        &claims.username,
        "撤回草稿",
        reason,
        Utc::now(),
    );
    let updated = sqlx::query_as::<_, PurchaseRequisition>(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_requisitions SET status = 'draft', approval_status = NULL, remarks = $2, updated_at = now() WHERE id = $1 RETURNING *"
    ))
    .bind(id)
    .bind(&remarks)
    .fetch_one(&mut **txn)
    .await;

    match updated {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(
                WithdrawOutcome {
                    requisition_id: item.id.to_string(),
                    requisition_no: item.requisition_no,
                    status: item.status,
                    reason: reason.to_string(),
                },
                "采购申请已撤回草稿",
            )
        }
        Err(e) => {
            tracing::error!("撤回采购申请失败: {}", e);
            ApiResponse::from(TopemsError::internal("撤回采购申请失败", e))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_counts_marker_occurrences() {
        assert_eq!(resubmit_round(None), 0);
        assert_eq!(resubmit_round(Some("普通备注")), 0);
        assert_eq!(
            resubmit_round(Some("[t] 重新提交审批：a\n[t] 重新提交审批：b")),
            2
        );
    }

    #[test]
    fn last_note_picks_latest_marker_line() {
        let remarks = "[1] 退回草稿：缺明细\n[2] 重新提交审批：补齐\n[3] 普通";
        assert_eq!(
            last_resubmit_note(Some(remarks)).as_deref(),
            Some("[2] 重新提交审批：补齐")
        );
        assert_eq!(last_resubmit_note(Some("无标记")), None);
    }

    #[test]
    fn hint_mentions_wait_and_data_gaps() {
        assert!(row_hint(5, 3, true, 2).contains("已等待 5 天"));
        assert!(row_hint(1, 3, true, 2).contains("重提后待审批"));
        assert!(row_hint(1, 3, false, 0).contains("没有明细"));
        assert!(row_hint(1, 3, false, 2).contains("缺供应商"));
    }

    #[test]
    fn append_note_keeps_history() {
        let at = DateTime::parse_from_rfc3339("2026-12-04T02:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let note = append_note(Some("旧备注"), "admin", "撤回草稿", "再改数量", at);
        assert!(note.starts_with("旧备注\n[2026-12-04 02:00 admin] 撤回草稿：再改数量"));
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _ = create_routes();
    }
}
