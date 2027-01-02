//! 会议待办逾期升级（T196）。
//!
//! T190 的待办到期只会标红，T195 只算了完成率。逾期了没人往上递，
//! 责任人就一直拖。这一步把逾期 ≥2 天的待办升级给采购主管，留痕并要求确认。
//!
//! 口径：
//! - 逾期天数 = 今天 - 承诺日，未完成且 ≥2 天才算「该升级」；
//! - 等级直接复用整改升级台账的 tier_of，保证两处预警一致；
//! - 同一条待办只要有过升级记录（未作废）就不再重复生成；
//! - 确认只回写 acked，不改待办本身状态。

use axum::{
    extract::{Extension, Json, State},
    routing::{get, post},
    Router,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::po_health_escalation::{tier_label, tier_of};
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

/// 逾期几天起升级。
pub const ESCALATE_AFTER_DAYS: i64 = 2;
/// 默认升级对象：没有组织层级信息时先固定到采购主管。
const DEFAULT_ESCALATE_TO: &str = "采购主管";

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-orders/health-followups/escalations",
            get(list).post(run),
        )
        .route(
            "/purchase-orders/health-followups/escalations/ack",
            post(ack),
        )
}

/// 是否够格升级：只按逾期天数判断。
#[must_use]
pub fn should_escalate(days_past: i64) -> bool {
    days_past >= ESCALATE_AFTER_DAYS
}

/// 状态中文。
#[must_use]
pub fn status_label(status: &str) -> &'static str {
    match status {
        "acked" => "已确认",
        _ => "待确认",
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateRow {
    pub followup_id: Uuid,
    pub title: String,
    /// 责任人姓名；数据缺失时为 None。
    pub owner_name: Option<String>,
    pub due_date: String,
    pub days_past: i64,
    pub tier: String,
    pub tier_label: String,
    pub already_escalated: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EscalationRow {
    pub id: Uuid,
    pub title: String,
    /// 责任人姓名；数据缺失时为 None。
    pub owner_name: Option<String>,
    pub due_date: Option<String>,
    pub days_past: Option<i64>,
    pub tier: String,
    pub tier_label: String,
    pub escalate_to: String,
    pub status: String,
    pub status_label: String,
    pub acked_name: Option<String>,
    pub acked_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EscalationBoard {
    pub as_of: String,
    pub pending_count: i64,
    pub overdue_count: i64,
    pub escalated_count: i64,
    pub pending_ack: i64,
    pub severity: String,
    pub hint: String,
    pub candidates: Vec<CandidateRow>,
    pub history: Vec<EscalationRow>,
}

fn today_cst() -> NaiveDate {
    let now = chrono::Utc::now();
    (now + chrono::Duration::hours(8)).date_naive()
}

async fn load_board(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
    today: NaiveDate,
) -> Result<EscalationBoard, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT f.id,
               f.title,
               NULLIF(NULLIF(f.owner_name, ''), 'unassigned') AS owner_name,
               f.due_date::text AS due_date,
               ($2::date - f.due_date)::bigint AS days_past,
               EXISTS (
                   SELECT 1 FROM scm.po_health_followup_escalations e
                   WHERE e.tenant_id = f.tenant_id
                     AND e.followup_id = f.id
                     AND e.status <> 'dismissed'
               ) AS already_escalated
        FROM scm.po_health_followups f
        WHERE f.tenant_id = $1::uuid AND f.status = 'open'
        ORDER BY f.due_date ASC
        "#
    ))
    .bind(tenant)
    .bind(today)
    .fetch_all(&mut *txn)
    .await?;

    let mut candidates = Vec::new();
    let mut pending = 0_i64;
    let mut overdue = 0_i64;
    for r in &rows {
        let days_past: i64 = r.try_get("days_past").unwrap_or(0);
        let already: bool = r.try_get("already_escalated").unwrap_or(false);
        if days_past > 0 {
            overdue += 1;
        }
        if !should_escalate(days_past) {
            continue;
        }
        if !already {
            pending += 1;
        }
        let tier = tier_of(Some(days_past)).to_string();
        candidates.push(CandidateRow {
            followup_id: r.try_get("id").unwrap_or_default(),
            title: r.try_get("title").unwrap_or_default(),
            owner_name: r.try_get::<Option<String>, _>("owner_name").unwrap_or(None),
            due_date: r.try_get("due_date").unwrap_or_default(),
            days_past,
            tier_label: tier_label(&tier).to_string(),
            tier,
            already_escalated: already,
        });
    }

    let history_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, title, NULLIF(NULLIF(owner_name, ''), 'unassigned') AS owner_name, due_date::text AS due_date,
               days_past::bigint AS days_past, tier, escalate_to, status,
               acked_name,
               to_char(acked_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS acked_at,
               to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.po_health_followup_escalations
        WHERE tenant_id = $1::uuid
        ORDER BY created_at DESC
        LIMIT 50
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut *txn)
    .await?;

    let mut history = Vec::new();
    let mut escalated_count = 0_i64;
    let mut pending_ack = 0_i64;
    for r in &history_rows {
        let status: String = r.try_get("status").unwrap_or_default();
        escalated_count += 1;
        if status != "acked" {
            pending_ack += 1;
        }
        let tier: String = r.try_get("tier").unwrap_or_default();
        history.push(EscalationRow {
            id: r.try_get("id").unwrap_or_default(),
            title: r.try_get("title").unwrap_or_default(),
            owner_name: r.try_get::<Option<String>, _>("owner_name").unwrap_or(None),
            due_date: r.try_get("due_date").ok(),
            days_past: r.try_get("days_past").ok(),
            tier_label: tier_label(&tier).to_string(),
            tier,
            escalate_to: r.try_get("escalate_to").unwrap_or_default(),
            status_label: status_label(&status).to_string(),
            status,
            acked_name: r.try_get("acked_name").ok(),
            acked_at: r.try_get("acked_at").ok(),
            created_at: r.try_get("created_at").unwrap_or_default(),
        });
    }

    let severity = if pending > 0 {
        "alert"
    } else if pending_ack > 0 {
        "watch"
    } else {
        "ok"
    };
    let hint = if pending > 0 {
        format!(
            "{pending} 条待办逾期 ≥{ESCALATE_AFTER_DAYS} 天，建议现在升级给{t0}",
            t0 = DEFAULT_ESCALATE_TO
        )
    } else if escalated_count == 0 {
        "没有逾期的会议待办，暂时不用升级。".to_string()
    } else if pending_ack > 0 {
        format!("已升级 {escalated_count} 条，其中 {pending_ack} 条主管还没确认。")
    } else {
        format!("已升级 {escalated_count} 条，主管均已确认。")
    };

    Ok(EscalationBoard {
        as_of: today.to_string(),
        pending_count: pending,
        overdue_count: overdue,
        escalated_count,
        pending_ack,
        severity: severity.to_string(),
        hint,
        candidates,
        history,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-followups/escalations",
    operation_id = "scm_po_health_followup_escalations_get",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn list(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<EscalationBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let today = today_cst();
    let board = match load_board(&mut **txn, tenant, today).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取待办升级台账失败", e));
        }
    };
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::warn!("待办升级台账读事务提交失败: {}", e);
        }
    }
    ApiResponse::success(board, "ok")
}

/// 一键升级：把够格且没升级过的待办全部升级。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/health-followups/escalations",
    operation_id = "scm_po_health_followup_escalations_run",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn run(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<EscalationBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let actor = Uuid::parse_str(claims.sub.trim()).ok();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let today = today_cst();

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT f.id, f.title, NULLIF(NULLIF(f.owner_name, ''), 'unassigned') AS owner_name, f.due_date::text AS due_date,
               ($2::date - f.due_date)::bigint AS days_past
        FROM scm.po_health_followups f
        WHERE f.tenant_id = $1::uuid
          AND f.status = 'open'
          AND f.due_date < $2::date - ($3::integer - 1)
          AND NOT EXISTS (
              SELECT 1 FROM scm.po_health_followup_escalations e
              WHERE e.tenant_id = f.tenant_id
                AND e.followup_id = f.id
                AND e.status <> 'dismissed'
          )
        ORDER BY f.due_date ASC
        "#
    ))
    .bind(tenant)
    .bind(today)
    .bind(i32::try_from(ESCALATE_AFTER_DAYS).unwrap_or(2))
    .fetch_all(&mut **txn)
    .await;

    let rows = match rows {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取待升级待办失败", e));
        }
    };

    let mut created = 0u32;
    for r in &rows {
        let fid: Uuid = match r.try_get("id") {
            Ok(v) => v,
            Err(_) => continue,
        };
        let title: String = r.try_get("title").unwrap_or_default();
        let owner: Option<String> = r.try_get("owner_name").ok();
        let due: Option<NaiveDate> = r
            .try_get("due_date")
            .ok()
            .and_then(|s: String| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok());
        let days_past: i64 = r.try_get("days_past").unwrap_or(0);
        let tier = tier_of(Some(days_past)).to_string();
        let note = format!("会议待办逾期 {days_past} 天：{title}");

        let res = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.po_health_followup_escalations
                (tenant_id, followup_id, title, owner_name, due_date, days_past, tier,
                 escalate_to, note, status, created_by, operator_name)
            VALUES ($1::uuid, $2::uuid, $3, $4, $5::date, $6, $7, $8, $9, 'sent',
                    $10::uuid, $11)
            "#
        ))
        .bind(tenant)
        .bind(fid)
        .bind(&title)
        .bind(owner.as_deref())
        .bind(due)
        .bind(i32::try_from(days_past).unwrap_or(0))
        .bind(&tier)
        .bind(DEFAULT_ESCALATE_TO)
        .bind(&note)
        .bind(actor)
        .bind(claims.username.as_str())
        .execute(&mut **txn)
        .await;
        match res {
            Ok(r) if r.rows_affected() > 0 => created += 1,
            Ok(_) => {}
            Err(e) => {
                if let Some(t) = guard.take() {
                    let _ = t.rollback().await;
                }
                return ApiResponse::from(TopemsError::internal("写入待办升级失败", e));
            }
        }
    }

    let board = match load_board(&mut **txn, tenant, today).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取待办升级台账失败", e));
        }
    };
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("一键升级事务提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("一键升级事务提交失败", e));
        }
    }
    ApiResponse::success(board, &format!("已升级 {created} 条逾期待办"))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AckPayload {
    pub id: Uuid,
    pub note: Option<String>,
}

/// 主管确认收到。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = AckPayload,
    path = "/purchase-orders/health-followups/escalations/ack",
    operation_id = "scm_po_health_followup_escalations_ack",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn ack(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<AckPayload>,
) -> ApiResponse<EscalationBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let actor = match Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("登录用户不合法"),
    };
    let note = payload
        .note
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let res = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.po_health_followup_escalations
        SET status = 'acked', acked_at = now(), acked_by = $3::uuid,
            acked_name = $4, acked_note = $5
        WHERE tenant_id = $1::uuid AND id = $2::uuid AND status = 'sent'
        "#
    ))
    .bind(tenant)
    .bind(payload.id)
    .bind(actor)
    .bind(claims.username.as_str())
    .bind(&note)
    .execute(&mut **txn)
    .await;

    match res {
        Ok(r) if r.rows_affected() == 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("确认升级（早退分支）事务提交失败: {}", e);
                }
            }
            return ApiResponse::bad_request("这条升级不存在或已确认");
        }
        Ok(_) => {}
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("确认升级失败", e));
        }
    }

    let today = today_cst();
    let board = match load_board(&mut **txn, tenant, today).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取待办升级台账失败", e));
        }
    };
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("确认升级事务提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("确认升级事务提交失败", e));
        }
    }
    ApiResponse::success(board, "已确认收到")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escalate_threshold() {
        assert!(!should_escalate(0));
        assert!(!should_escalate(1));
        assert!(should_escalate(2));
        assert!(should_escalate(9));
    }

    #[test]
    fn status_labels() {
        assert_eq!(status_label("sent"), "待确认");
        assert_eq!(status_label("acked"), "已确认");
        assert_eq!(status_label("weird"), "待确认");
    }
}
