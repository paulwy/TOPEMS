//! 整改承诺日改期申请（T187）。
//!
//! 到这一步整条整改链路都能闭环了，只剩一个口子：承诺日（due_date）只能
//! 靠改库。责任人遇到确实做不完的单，要么硬扛成超期，要么线下打招呼偷偷改。
//! 这一步把改期变成一条可审的申请：填新日期和原因，主管批了才动 due_date。

use axum::{
    extract::{Extension, Json, Query, State},
    routing::{get, post},
    Router,
};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-orders/health-due-requests",
            get(list).post(create),
        )
        .route("/purchase-orders/health-due-requests/decide", post(decide))
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub status: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DueRequestRow {
    pub id: String,
    pub po_no: String,
    pub owner_name: Option<String>,
    pub old_due: Option<String>,
    pub new_due: String,
    pub days_pushed: i64,
    pub reason: String,
    /// pending / approved / rejected
    pub status: String,
    pub status_label: String,
    pub decided_name: Option<String>,
    pub decided_at: Option<String>,
    pub decision_note: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DueRequestBoard {
    pub rows: Vec<DueRequestRow>,
    pub pending: i64,
    pub approved: i64,
    pub rejected: i64,
    pub hint: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreatePayload {
    pub po_no: String,
    pub new_due: String,
    pub reason: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DecidePayload {
    pub id: String,
    pub approve: bool,
    pub note: Option<String>,
}

#[must_use]
pub fn status_label(status: &str) -> &'static str {
    match status {
        "approved" => "已批准",
        "rejected" => "已驳回",
        _ => "待审批",
    }
}

#[must_use]
pub fn days_between(old_due: Option<NaiveDate>, new_due: NaiveDate) -> i64 {
    old_due.map_or(0, |old| (new_due - old).num_days())
}

fn fmt_date(v: NaiveDate) -> String {
    v.format("%Y-%m-%d").to_string()
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-due-requests",
    operation_id = "scm_po_health_due_requests_list",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn list(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<ListQuery>,
) -> ApiResponse<DueRequestBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let only_pending = q.status.as_deref() == Some("pending");

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, po_no, owner_name,
               to_char(old_due, 'YYYY-MM-DD') AS old_due,
               to_char(new_due, 'YYYY-MM-DD') AS new_due,
               days_pushed, reason, status, decided_name,
               to_char(decided_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS decided_at,
               to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.po_health_due_requests
        WHERE tenant_id = $1::uuid
          AND ($2::boolean = false OR status = 'pending')
        ORDER BY CASE status WHEN 'pending' THEN 0 WHEN 'approved' THEN 1 ELSE 2 END,
                 created_at DESC
        "#
    ))
    .bind(tenant)
    .bind(only_pending);

    let rows = match sql.fetch_all(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("改期申请查询失败: {}", e);
            return ApiResponse::from(TopemsError::internal("改期申请查询失败", e));
        }
    };

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let mut out = Vec::with_capacity(rows.len());
    let (mut pending, mut approved, mut rejected) = (0_i64, 0_i64, 0_i64);
    for row in &rows {
        let status: String = row.try_get("status").unwrap_or_default();
        match status.as_str() {
            "approved" => approved += 1,
            "rejected" => rejected += 1,
            _ => pending += 1,
        }
        out.push(DueRequestRow {
            id: row.try_get("id").unwrap_or_default(),
            po_no: row.try_get("po_no").unwrap_or_default(),
            owner_name: row.try_get("owner_name").ok(),
            old_due: row.try_get("old_due").ok(),
            new_due: row.try_get("new_due").unwrap_or_default(),
            days_pushed: i64::from(row.try_get::<i32, _>("days_pushed").unwrap_or(0)),
            reason: row.try_get("reason").unwrap_or_default(),
            status_label: status_label(&status).to_string(),
            status,
            decided_name: row.try_get("decided_name").ok(),
            decided_at: row.try_get("decided_at").ok(),
            decision_note: row.try_get("decision_note").ok(),
            created_at: row.try_get("created_at").unwrap_or_default(),
        });
    }

    let hint = if out.is_empty() {
        "还没有改期申请".to_string()
    } else if pending > 0 {
        format!("{pending} 条待审批，历史上批准 {approved} 条、驳回 {rejected} 条")
    } else {
        format!("没有待审批；历史批准 {approved} 条、驳回 {rejected} 条")
    };

    ApiResponse::success(
        DueRequestBoard {
            rows: out,
            pending,
            approved,
            rejected,
            hint,
        },
        "ok",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = CreatePayload,
    path = "/purchase-orders/health-due-requests",
    operation_id = "scm_po_health_due_requests_create",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn create(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<CreatePayload>,
) -> ApiResponse<DueRequestRow> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let po_no = payload.po_no.trim().to_string();
    if po_no.is_empty() {
        return ApiResponse::bad_request("请选择要改期的采购订单");
    }
    let reason = payload.reason.trim().to_string();
    if reason.is_empty() {
        return ApiResponse::bad_request("改期必须写原因");
    }
    let actor = match uuid::Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("登录用户不合法"),
    };
    let new_due = match NaiveDate::parse_from_str(payload.new_due.trim(), "%Y-%m-%d") {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("新承诺日格式应为 YYYY-MM-DD"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let action = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT status, owner_name, due_date
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND po_no = $2 AND deleted_at IS NULL
        "#
    ))
    .bind(tenant)
    .bind(&po_no)
    .fetch_optional(&mut **txn)
    .await;

    let action = match action {
        Ok(Some(r)) => r,
        Ok(None) => {
            if let Some(t) = guard.take() {
                let _ = t.commit().await;
            }
            return ApiResponse::bad_request("这张单没有整改处置记录，先登记处置");
        }
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取整改处置失败", e));
        }
    };
    let status: String = action.try_get("status").unwrap_or_default();
    if status == "closed" {
        if let Some(t) = guard.take() {
            let _ = t.commit().await;
        }
        return ApiResponse::bad_request("已闭环的单改不了承诺日");
    }
    let old_due: Option<NaiveDate> = action.try_get("due_date").ok();
    let days_pushed = days_between(old_due, new_due);
    if days_pushed <= 0 && old_due.is_some() {
        if let Some(t) = guard.take() {
            let _ = t.commit().await;
        }
        return ApiResponse::bad_request("新承诺日必须晚于当前承诺日");
    }
    let owner_name: Option<String> = action.try_get("owner_name").ok();

    let pending_exists = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT 1
        FROM scm.po_health_due_requests
        WHERE tenant_id = $1::uuid AND po_no = $2 AND status = 'pending'
        "#
    ))
    .bind(tenant)
    .bind(&po_no)
    .fetch_optional(&mut **txn)
    .await;
    if matches!(pending_exists, Ok(Some(_))) {
        if let Some(t) = guard.take() {
            let _ = t.commit().await;
        }
        return ApiResponse::bad_request("这张单已有待审批的改期申请");
    }

    let insert = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.po_health_due_requests
            (tenant_id, po_no, owner_name, old_due, new_due, days_pushed, reason, created_by)
        VALUES ($1::uuid, $2, $3, $4, $5, $6, $7, $8::uuid)
        RETURNING id::text AS id, po_no, owner_name,
                  to_char(old_due, 'YYYY-MM-DD') AS old_due,
                  to_char(new_due, 'YYYY-MM-DD') AS new_due,
                  days_pushed, reason, status,
                  COALESCE(to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI'), '') AS created_at
        "#
    ))
    .bind(tenant)
    .bind(&po_no)
    .bind(&owner_name)
    .bind(old_due)
    .bind(new_due)
    .bind(days_pushed)
    .bind(&reason)
    .bind(actor);

    let row = match insert.fetch_one(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("改期申请写入失败: {}", e);
            return ApiResponse::from(TopemsError::internal("改期申请写入失败", e));
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::warn!("重复检查后关闭事务失败: {}", e);
        }
    }

    ApiResponse::success(
        DueRequestRow {
            id: row.try_get("id").unwrap_or_default(),
            po_no: row.try_get("po_no").unwrap_or_default(),
            owner_name,
            old_due: row.try_get("old_due").ok(),
            new_due: row.try_get("new_due").unwrap_or_default(),
            days_pushed,
            reason,
            status: "pending".to_string(),
            status_label: status_label("pending").to_string(),
            decided_name: None,
            decided_at: None,
            decision_note: None,
            created_at: row.try_get("created_at").unwrap_or_default(),
        },
        "已提交改期申请",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:approve"])),
    request_body = DecidePayload,
    path = "/purchase-orders/health-due-requests/decide",
    operation_id = "scm_po_health_due_requests_decide",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn decide(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<DecidePayload>,
) -> ApiResponse<DueRequestRow> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:approve") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let id = match uuid::Uuid::parse_str(payload.id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("申请编号不合法"),
    };
    let note = payload
        .note
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let now = Utc::now();
    let actor = match uuid::Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("登录用户不合法"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let req = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po_no, new_due, status
        FROM scm.po_health_due_requests
        WHERE tenant_id = $1::uuid AND id = $2::uuid
        "#
    ))
    .bind(tenant)
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let req = match req {
        Ok(Some(r)) => r,
        Ok(None) => {
            if let Some(t) = guard.take() {
                let _ = t.commit().await;
            }
            return ApiResponse::bad_request("改期申请不存在");
        }
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取改期申请失败", e));
        }
    };
    let status: String = req.try_get("status").unwrap_or_default();
    if status != "pending" {
        if let Some(t) = guard.take() {
            let _ = t.commit().await;
        }
        return ApiResponse::bad_request("这条申请已经处理过了");
    }
    let po_no: String = req.try_get("po_no").unwrap_or_default();
    let new_due: NaiveDate = req
        .try_get("new_due")
        .unwrap_or_else(|_| NaiveDate::from_ymd_opt(1970, 1, 1).unwrap());

    if payload.approve {
        let update = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            UPDATE scm.po_health_actions
            SET due_date = $3, updated_at = $4, updated_by = $5::uuid
            WHERE tenant_id = $1::uuid AND po_no = $2 AND deleted_at IS NULL
            "#
        ))
        .bind(tenant)
        .bind(&po_no)
        .bind(new_due)
        .bind(now)
        .bind(actor)
        .execute(&mut **txn)
        .await;
        if let Err(e) = update {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("改期回写承诺日失败: {}", e);
            return ApiResponse::from(TopemsError::internal("改期回写承诺日失败", e));
        }
    }

    let status = if payload.approve {
        "approved"
    } else {
        "rejected"
    };
    let update_req = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.po_health_due_requests
        SET status = $3, decided_by = $4::uuid,
            decided_name = COALESCE($5, decided_name), decided_at = $6, decision_note = $7
        WHERE tenant_id = $1::uuid AND id = $2::uuid
        RETURNING id::text AS id, po_no, owner_name,
                  to_char(old_due, 'YYYY-MM-DD') AS old_due,
                  to_char(new_due, 'YYYY-MM-DD') AS new_due,
                  days_pushed, reason, status,
                  to_char(decided_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS decided_at,
                  to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS created_at
        "#
    ))
    .bind(tenant)
    .bind(id)
    .bind(status)
    .bind(actor)
    .bind(Some(claims.username.clone()))
    .bind(now)
    .bind(&note);

    let row = match update_req.fetch_one(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("改期申请状态更新失败: {}", e);
            return ApiResponse::from(TopemsError::internal("改期申请状态更新失败", e));
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("改期申请提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("改期申请提交失败", e));
        }
    }

    ApiResponse::success(
        DueRequestRow {
            id: row.try_get("id").unwrap_or_default(),
            po_no: row.try_get("po_no").unwrap_or_default(),
            owner_name: row.try_get("owner_name").ok(),
            old_due: row.try_get("old_due").ok(),
            new_due: row.try_get("new_due").unwrap_or_default(),
            days_pushed: i64::from(row.try_get::<i32, _>("days_pushed").unwrap_or(0)),
            reason: row.try_get("reason").unwrap_or_default(),
            status_label: status_label(status).to_string(),
            status: status.to_string(),
            decided_name: row.try_get("decided_name").ok(),
            decided_at: row.try_get("decided_at").ok(),
            decision_note: row.try_get("decision_note").ok(),
            created_at: row.try_get("created_at").unwrap_or_default(),
        },
        if payload.approve {
            "已批准改期"
        } else {
            "已驳回改期"
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_between_counts_forward_only() {
        let old = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
        let new = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
        assert_eq!(days_between(Some(old), new), 7);
        assert_eq!(days_between(None, new), 0);
    }

    #[test]
    fn labels_are_stable() {
        assert_eq!(status_label("pending"), "待审批");
        assert_eq!(status_label("approved"), "已批准");
        assert_eq!(status_label("rejected"), "已驳回");
    }
}
