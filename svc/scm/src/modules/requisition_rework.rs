//! 采购申请退回后的返工队列（T148）。
//!
//! T147 把「已审批却转不了」的申请退回草稿，但退回只是把死局换成了新的停滞：
//! 谁被退回过、退回后补没补、补完有没有重新提交，没有任何页面盯。
//! 草稿列表和普通草稿混在一起，时间一长就彻底沉底。
//!
//! 本模块只盯「被退回草稿」的申请：
//! 1. 台账：按退回后停留天数排序，算缺明细/缺供应商/零金额三类返工项，
//!    齐套的标记可重新提交；
//! 2. 重新提交：校验明细、供应商、金额都齐了才置 pending，并写备注痕迹；
//! 3. 放弃：确认不再采购，置 cancelled，原因必填并写进备注。
//!
//! 识别口径：T147 退回时会在 remarks 追加「退回草稿：」，本模块按该标记筛选；
//! 停留天数从 updated_at 起算（退回动作会刷新 updated_at）。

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
const REOPEN_MARKER: &str = "退回草稿：";

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-requisitions/rework-board", get(rework_board))
        .route(
            "/purchase-requisitions/{id}/rework/resubmit",
            post(resubmit_requisition),
        )
        .route(
            "/purchase-requisitions/{id}/rework/abandon",
            post(abandon_requisition),
        )
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReworkRow {
    pub requisition_id: String,
    pub requisition_no: Option<String>,
    pub title: String,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub total_amount: Option<f64>,
    pub item_count: i64,
    pub idle_days: i64,
    pub blockers: Vec<String>,
    pub can_resubmit: bool,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReworkBoard {
    pub rows: Vec<ReworkRow>,
    pub total: i64,
    pub ready: i64,
    pub blocked: i64,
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
    idle_days: i64,
}

/// 返工缺口：缺明细 / 缺供应商 / 金额为 0。
#[must_use]
pub fn rework_blockers(item_count: i64, has_supplier: bool, amount: f64) -> Vec<String> {
    let mut blockers = Vec::new();
    if item_count <= 0 {
        blockers.push("no_items".to_string());
    }
    if !has_supplier {
        blockers.push("no_supplier".to_string());
    }
    if amount <= 0.0 {
        blockers.push("zero_amount".to_string());
    }
    blockers
}

fn rework_hint(blockers: &[String]) -> String {
    if blockers.is_empty() {
        return "明细、供应商、金额已齐，可重新提交审批".to_string();
    }
    let mut parts = Vec::new();
    if blockers.iter().any(|b| b == "no_items") {
        parts.push("补明细");
    }
    if blockers.iter().any(|b| b == "no_supplier") {
        parts.push("补供应商");
    }
    if blockers.iter().any(|b| b == "zero_amount") {
        parts.push("补单价");
    }
    format!("{}后再提交，或确认不要后放弃", parts.join("、"))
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
    let line = if reason.trim().is_empty() {
        format!("[{} {}] {}", at.format("%Y-%m-%d %H:%M"), operator, action)
    } else {
        format!(
            "[{} {}] {}：{}",
            at.format("%Y-%m-%d %H:%M"),
            operator,
            action,
            reason.trim()
        )
    };
    match existing.map(str::trim).filter(|s| !s.is_empty()) {
        Some(prev) => format!("{prev}\n{line}"),
        None => line,
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-requisition:read"])),
    path = "/purchase-requisitions/rework-board",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
async fn rework_board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ReworkBoard> {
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
               GREATEST(0, EXTRACT(DAY FROM now() - r.updated_at)::int)::bigint AS idle_days,
               (SELECT COUNT(*) FROM scm.purchase_requisition_items i
                 WHERE i.requisition_id = r.id AND i.deleted_at IS NULL) AS item_count
        FROM scm.purchase_requisitions r
        WHERE r.deleted_at IS NULL AND r.tenant_id = $1::uuid
          AND r.status = 'draft'
          AND COALESCE(r.remarks, '') LIKE '%' || $2 || '%'
        ORDER BY r.updated_at ASC
        LIMIT $3
        "#
    ))
    .bind(tenant)
    .bind(REOPEN_MARKER)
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
            tracing::error!("查询申请返工队列失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询申请返工队列失败", e));
        }
    };

    let mut rows = Vec::with_capacity(raws.len());
    for r in raws {
        let amount = r.total_amount.unwrap_or(0.0);
        let blockers = rework_blockers(r.item_count, r.supplier_id.is_some(), amount);
        rows.push(ReworkRow {
            requisition_id: r.id.to_string(),
            requisition_no: r.requisition_no,
            title: r.title,
            supplier_id: r.supplier_id.map(|v| v.to_string()),
            supplier_name: r.supplier_name,
            total_amount: r.total_amount,
            item_count: r.item_count,
            idle_days: r.idle_days,
            can_resubmit: blockers.is_empty(),
            hint: rework_hint(&blockers),
            blockers,
        });
    }

    let total = count_i64(rows.len());
    let ready = count_i64(rows.iter().filter(|r| r.can_resubmit).count());
    let blocked = total - ready;
    let amount = rows
        .iter()
        .map(|r| r.total_amount.unwrap_or(0.0))
        .sum::<f64>();
    let amount = (amount * 100.0).round() / 100.0;
    let hint = format!(
        "{total} 张被退回的申请仍在草稿（{amount:.2} 元）：{ready} 张已补齐可重提、{blocked} 张还缺资料"
    );

    ApiResponse::success(
        ReworkBoard {
            rows,
            total,
            ready,
            blocked,
            amount,
            hint,
        },
        "采购申请返工队列",
    )
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReworkRequest {
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReworkOutcome {
    pub requisition_id: String,
    pub requisition_no: Option<String>,
    pub action: String,
    pub status: String,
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

async fn item_stats(txn: &mut sqlx::PgConnection, id: Uuid) -> Result<(i64, f64), sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) AS c, COALESCE(SUM(COALESCE(total_price, quantity * COALESCE(unit_price, 0))), 0)::float8 AS amount FROM scm.purchase_requisition_items WHERE requisition_id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_one(&mut *txn)
    .await?;
    let count: i64 = sqlx::Row::try_get(&row, "c")?;
    let amount: f64 = sqlx::Row::try_get(&row, "amount")?;
    Ok((count, amount))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    path = "/purchase-requisitions/{id}/rework/resubmit",
    request_body(content = Object, description = "任意 JSON 请求体"),
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
async fn resubmit_requisition(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<ReworkRequest>,
) -> ApiResponse<ReworkOutcome> {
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
    if current.status != "draft" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "只有草稿状态的申请才能重新提交".to_string(),
        ));
    }
    let (item_count, item_amount) = match item_stats(&mut **txn, id).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("统计申请明细失败: {}", e);
            return ApiResponse::from(TopemsError::internal("统计申请明细失败", e));
        }
    };
    let blockers = rework_blockers(item_count, current.supplier_id.is_some(), item_amount);
    if !blockers.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "申请还没补齐（{}），不能重新提交",
            rework_hint(&blockers)
        )));
    }

    let reason = req.reason.as_deref().unwrap_or("").trim();
    let remarks = append_note(
        current.remarks.as_deref(),
        &claims.username,
        "重新提交审批",
        reason,
        Utc::now(),
    );
    let updated = sqlx::query_as::<_, PurchaseRequisition>(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_requisitions SET status = 'pending', approval_status = 'pending', remarks = $2, updated_at = now() WHERE id = $1 RETURNING *"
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
                ReworkOutcome {
                    requisition_id: item.id.to_string(),
                    requisition_no: item.requisition_no,
                    action: "重新提交审批".to_string(),
                    status: item.status,
                },
                "采购申请已重新提交审批",
            )
        }
        Err(e) => {
            tracing::error!("重新提交采购申请失败: {}", e);
            ApiResponse::from(TopemsError::internal("重新提交采购申请失败", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    path = "/purchase-requisitions/{id}/rework/abandon",
    request_body(content = Object, description = "任意 JSON 请求体"),
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-requisition"
)]
async fn abandon_requisition(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<ReworkRequest>,
) -> ApiResponse<ReworkOutcome> {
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
    if current.status != "draft" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "只有草稿状态的申请才能放弃".to_string(),
        ));
    }

    let remarks = append_note(
        current.remarks.as_deref(),
        &claims.username,
        "放弃返工",
        reason,
        Utc::now(),
    );
    let updated = sqlx::query_as::<_, PurchaseRequisition>(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_requisitions SET status = 'cancelled', remarks = $2, updated_at = now() WHERE id = $1 RETURNING *"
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
                ReworkOutcome {
                    requisition_id: item.id.to_string(),
                    requisition_no: item.requisition_no,
                    action: "放弃返工".to_string(),
                    status: item.status,
                },
                "采购申请已放弃",
            )
        }
        Err(e) => {
            tracing::error!("放弃采购申请失败: {}", e);
            ApiResponse::from(TopemsError::internal("放弃采购申请失败", e))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blockers_detect_missing_parts() {
        assert_eq!(
            rework_blockers(0, false, 0.0),
            vec!["no_items", "no_supplier", "zero_amount"]
        );
        assert_eq!(rework_blockers(2, true, 0.0), vec!["zero_amount"]);
        assert_eq!(rework_blockers(2, false, 100.0), vec!["no_supplier"]);
        assert!(rework_blockers(2, true, 100.0).is_empty());
    }

    #[test]
    fn hint_mentions_each_missing_part() {
        assert!(rework_hint(&rework_blockers(0, false, 0.0)).contains("补明细"));
        assert!(rework_hint(&rework_blockers(1, false, 10.0)).contains("补供应商"));
        assert!(rework_hint(&rework_blockers(1, true, 0.0)).contains("补单价"));
        assert!(rework_hint(&[]).contains("可重新提交"));
    }

    #[test]
    fn append_note_keeps_history_and_optional_reason() {
        let at = DateTime::parse_from_rfc3339("2026-12-03T03:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let with_reason = append_note(Some("原有备注"), "admin", "放弃返工", "预算取消", at);
        assert!(with_reason.starts_with("原有备注\n[2026-12-03 03:00 admin] 放弃返工：预算取消"));
        let without = append_note(None, "admin", "重新提交审批", "", at);
        assert_eq!(without, "[2026-12-03 03:00 admin] 重新提交审批");
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _ = create_routes();
    }
}
