//! 采购申请僵局恢复：已审批但转不了、也取消不了的申请（T147）。
//!
//! T146 的落地队列能告诉你「这张申请卡住了」，但卡在已审批缺供应商 / 缺明细时
//! 用户其实无路可走：`convert-to-order` 会被挡，`cancel` 只允许 draft/pending，
//! 明细与供应商又只在草稿阶段可改，最后只能在库里躺着，或者绕过系统线下处理。
//!
//! 本模块给这类「已审批、无订单、缺供应商或缺明细」的申请两个正式出口：
//! 1. 退回草稿（reopen）：状态回 draft、审批标记清空，补供应商/明细后重新提交审批；
//! 2. 终止（terminate）：确认不要了，申请置 cancelled，备注留操作人与原因。
//!
//! 安全边界：
//! - 只处理 status='approved' 且没有任何未删采购订单的申请；
//! - 退回/终止都必须填写原因（≥4 字），写进备注形成审计痕迹；
//! - 行锁 + 状态复查，避免与转单、审批并发时把已转单的申请退回。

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

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-requisitions/recovery-board", get(recovery_board))
        .route(
            "/purchase-requisitions/{id}/reopen",
            post(reopen_requisition),
        )
        .route(
            "/purchase-requisitions/{id}/terminate",
            post(terminate_requisition),
        )
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryRow {
    pub requisition_id: String,
    pub requisition_no: Option<String>,
    pub title: String,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub total_amount: Option<f64>,
    pub item_count: i64,
    pub age_days: i64,
    pub issues: Vec<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryBoard {
    pub rows: Vec<RecoveryRow>,
    pub total: i64,
    pub no_items: i64,
    pub no_supplier: i64,
    pub amount: f64,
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
    age_days: i64,
}

/// 申请卡在哪：缺明细 / 缺供应商。
#[must_use]
pub fn recovery_issues(item_count: i64, has_supplier: bool) -> Vec<String> {
    let mut issues = Vec::new();
    if item_count <= 0 {
        issues.push("no_items".to_string());
    }
    if !has_supplier {
        issues.push("no_supplier".to_string());
    }
    issues
}

/// 这种状态的申请是否允许退回/终止：必须已审批且没有任何未删订单。
#[must_use]
pub fn can_recover(status: &str, has_order: bool) -> bool {
    status == "approved" && !has_order
}

fn issue_hint(issues: &[String]) -> String {
    let no_items = issues.iter().any(|i| i == "no_items");
    let no_supplier = issues.iter().any(|i| i == "no_supplier");
    match (no_items, no_supplier) {
        (true, true) => {
            "没有明细也没有供应商，转不出订单；退回草稿补齐，或确认不要后终止".to_string()
        }
        (true, false) => "没有明细，转出来是空壳订单；退回草稿补行，或终止".to_string(),
        (false, true) => "没有供应商，转单会被挡；退回草稿补选供应商，或终止".to_string(),
        (false, false) => "已审批且资料齐全，可直接转采购订单".to_string(),
    }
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

fn parse_reason(req: &RecoveryRequest) -> Result<String, ApiResponse<RecoveryOutcome>> {
    let reason = req.reason.as_deref().unwrap_or("").trim();
    if reason.chars().count() < MIN_REASON_LEN {
        return Err(ApiResponse::from(TopemsError::ValidationFailed(format!(
            "请填写至少 {MIN_REASON_LEN} 个字的原因"
        ))));
    }
    Ok(reason.to_string())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryRequest {
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryOutcome {
    pub requisition_id: String,
    pub requisition_no: Option<String>,
    pub action: String,
    pub status: String,
    pub reason: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-requisition:read"])),
    path = "/purchase-requisitions/recovery-board",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
async fn recovery_board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<RecoveryBoard> {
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
               r.total_amount::float8 AS total_amount,
               GREATEST(0, EXTRACT(DAY FROM now() - r.created_at)::int)::bigint AS age_days,
               (SELECT COUNT(*) FROM scm.purchase_requisition_items i
                 WHERE i.requisition_id = r.id AND i.deleted_at IS NULL) AS item_count
        FROM scm.purchase_requisitions r
        WHERE r.deleted_at IS NULL AND r.tenant_id = $1::uuid
          AND r.status = 'approved'
          AND NOT EXISTS (SELECT 1 FROM scm.purchase_orders po
                           WHERE po.requisition_id = r.id AND po.deleted_at IS NULL)
          AND (r.supplier_id IS NULL
               OR NOT EXISTS (SELECT 1 FROM scm.purchase_requisition_items i
                               WHERE i.requisition_id = r.id AND i.deleted_at IS NULL))
        ORDER BY r.created_at ASC
        LIMIT $2
        "#
    ))
    .bind(tenant)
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
            tracing::error!("查询申请僵局失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询申请僵局失败", e));
        }
    };

    let mut rows = Vec::with_capacity(raws.len());
    for r in raws {
        let issues = recovery_issues(r.item_count, r.supplier_id.is_some());
        rows.push(RecoveryRow {
            requisition_id: r.id.to_string(),
            requisition_no: r.requisition_no,
            title: r.title,
            supplier_id: r.supplier_id.map(|v| v.to_string()),
            supplier_name: r.supplier_name,
            total_amount: r.total_amount,
            item_count: r.item_count,
            age_days: r.age_days,
            hint: issue_hint(&issues),
            issues,
        });
    }

    let total = count_i64(rows.len());
    let no_items = count_i64(
        rows.iter()
            .filter(|r| r.issues.iter().any(|i| i == "no_items"))
            .count(),
    );
    let no_supplier = count_i64(
        rows.iter()
            .filter(|r| r.issues.iter().any(|i| i == "no_supplier"))
            .count(),
    );
    let amount = rows
        .iter()
        .map(|r| r.total_amount.unwrap_or(0.0))
        .sum::<f64>();
    let amount = (amount * 100.0).round() / 100.0;
    let hint = format!(
        "{total} 张已审批但转不了的申请（{amount:.2} 元）：{no_items} 张缺明细、{no_supplier} 张缺供应商；可退回草稿补齐或终止"
    );

    ApiResponse::success(
        RecoveryBoard {
            rows,
            total,
            no_items,
            no_supplier,
            amount,
            hint,
        },
        "采购申请僵局体检",
    )
}

async fn load_locked(
    txn: &mut sqlx::PgConnection,
    id: Uuid,
    tenant: Uuid,
) -> Result<PurchaseRequisition, sqlx::Error> {
    sqlx::query_as::<_, PurchaseRequisition>(only_own_schema_query!(
        "scm",
        "SELECT * FROM scm.purchase_requisitions WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid FOR UPDATE"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_one(&mut *txn)
    .await
}

async fn has_order(txn: &mut sqlx::PgConnection, id: Uuid) -> Result<bool, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) AS c FROM scm.purchase_orders WHERE requisition_id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_one(&mut *txn)
    .await?;
    let count: i64 = sqlx::Row::try_get(&row, "c")?;
    Ok(count > 0)
}

async fn change_status(
    state: &ApiState,
    claims: &Claims,
    txn_arc: RlsTxnCell,
    id: String,
    req: RecoveryRequest,
    target: &'static str,
    action_label: &'static str,
) -> ApiResponse<RecoveryOutcome> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(t) => t,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(claims, "scm:purchase-requisition:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(claims) {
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
    let reason = match parse_reason(&req) {
        Ok(v) => v,
        Err(e) => return e,
    };

    let current = match load_locked(&mut **txn, id, tenant).await {
        Ok(v) => v,
        Err(sqlx::Error::RowNotFound) => {
            return ApiResponse::from(TopemsError::NotFound("采购申请不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("加载采购申请失败: {}", e);
            return ApiResponse::from(TopemsError::internal("加载采购申请失败", e));
        }
    };
    let ordered = match has_order(&mut **txn, id).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("检查申请关联订单失败: {}", e);
            return ApiResponse::from(TopemsError::internal("检查申请关联订单失败", e));
        }
    };
    if !can_recover(&current.status, ordered) {
        return ApiResponse::from(TopemsError::ValidationFailed(if ordered {
            "该申请已生成采购订单，不能退回或终止".to_string()
        } else {
            "只有已审批的申请才能退回或终止".to_string()
        }));
    }

    let remarks = append_note(
        current.remarks.as_deref(),
        &claims.username,
        action_label,
        &reason,
        Utc::now(),
    );
    let updated = if target == "draft" {
        sqlx::query_as::<_, PurchaseRequisition>(only_own_schema_query!(
            "scm",
            "UPDATE scm.purchase_requisitions SET status = 'draft', approval_status = NULL, remarks = $2, updated_at = now() WHERE id = $1 RETURNING *"
        ))
        .bind(id)
        .bind(&remarks)
        .fetch_one(&mut **txn)
        .await
    } else {
        sqlx::query_as::<_, PurchaseRequisition>(only_own_schema_query!(
            "scm",
            "UPDATE scm.purchase_requisitions SET status = 'cancelled', remarks = $2, updated_at = now() WHERE id = $1 RETURNING *"
        ))
        .bind(id)
        .bind(&remarks)
        .fetch_one(&mut **txn)
        .await
    };

    match updated {
        Ok(item) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            let _ = state;
            ApiResponse::success(
                RecoveryOutcome {
                    requisition_id: item.id.to_string(),
                    requisition_no: item.requisition_no,
                    action: action_label.to_string(),
                    status: item.status,
                    reason,
                },
                "采购申请状态已更新",
            )
        }
        Err(e) => {
            tracing::error!("更新采购申请状态失败: {}", e);
            ApiResponse::from(TopemsError::internal("更新采购申请状态失败", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    path = "/purchase-requisitions/{id}/reopen",
    request_body(content = Object, description = "任意 JSON 请求体"),
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
async fn reopen_requisition(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<RecoveryRequest>,
) -> ApiResponse<RecoveryOutcome> {
    change_status(&state, &claims, txn_arc, id, req, "draft", "退回草稿").await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    path = "/purchase-requisitions/{id}/terminate",
    request_body(content = Object, description = "任意 JSON 请求体"),
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
async fn terminate_requisition(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<RecoveryRequest>,
) -> ApiResponse<RecoveryOutcome> {
    change_status(&state, &claims, txn_arc, id, req, "cancelled", "终止申请").await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issues_detects_missing_items_and_supplier() {
        assert_eq!(recovery_issues(0, false), vec!["no_items", "no_supplier"]);
        assert_eq!(recovery_issues(0, true), vec!["no_items"]);
        assert_eq!(recovery_issues(2, false), vec!["no_supplier"]);
        assert!(recovery_issues(2, true).is_empty());
    }

    #[test]
    fn only_approved_without_order_can_recover() {
        assert!(can_recover("approved", false));
        assert!(!can_recover("approved", true));
        assert!(!can_recover("draft", false));
        assert!(!can_recover("converted", false));
    }

    #[test]
    fn append_note_keeps_history() {
        let at = DateTime::parse_from_rfc3339("2026-12-03T02:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let first = append_note(Some("原有备注"), "admin", "退回草稿", " 缺供应商 ", at);
        assert!(first.starts_with("原有备注\n[2026-12-03 02:00 admin] 退回草稿：缺供应商"));
        let only = append_note(None, "admin", "终止申请", "预算取消", at);
        assert!(only.starts_with("[2026-12-03 02:00 admin] 终止申请：预算取消"));
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _ = create_routes();
    }
}
