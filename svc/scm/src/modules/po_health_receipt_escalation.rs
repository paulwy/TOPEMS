//! 供应商回执超时升级（T200）。
//!
//! 回执超时未回只是界面上标红，没人真的去催供应商。
//! 这里把超过 `ESCALATE_AFTER_DAYS` 天仍未回的发起升级给采购主管并留痕，
//! 主管确认后回写 acked，形成「发起→超时→升级→确认」的闭环。
//!
//! 口径：
//! - 等待天数 = 今天 - sent_day，与回执台账同口径；
//! - 只有 pending 且等待 ≥ `ESCALATE_AFTER_DAYS` 的回执才够格升级；
//! - 已升级过的回执不重复生成，界面标「已升级过」；
//! - 预警级复用升级台账的 `tier_of`，保证同一套颜色语义。

use axum::{
    extract::{Extension, State},
    routing::{get, post},
    Json, Router,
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

use super::po_health_escalation::tier_of;
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

pub const ESCALATE_AFTER_DAYS: i64 = 3;
/// 升级发出后 48 小时仍无人确认，自动上报采购负责人（T202）。
pub const LEAD_AFTER_HOURS: i64 = 48;
/// 超时再升级的对象。
pub const LEAD_TARGET: &str = "采购负责人";
/// 默认升级对象：没有组织层级信息时先固定到采购主管。
const DEFAULT_ESCALATE_TO: &str = "采购主管";
const HISTORY_LIMIT: i64 = 50;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-orders/health-supplier-receipts/escalations",
            get(list),
        )
        .route(
            "/purchase-orders/health-supplier-receipts/escalations/run",
            post(run),
        )
        .route(
            "/purchase-orders/health-supplier-receipts/escalations/ack",
            post(ack),
        )
        .route(
            "/purchase-orders/health-supplier-receipts/escalations/remind",
            post(remind),
        )
        .route(
            "/purchase-orders/health-supplier-receipts/escalations/lead-escalate",
            post(lead_escalate),
        )
        .route(
            "/purchase-orders/health-supplier-receipts/escalations/sweep",
            post(sweep),
        )
}

#[must_use]
pub fn should_escalate(days_past: i64) -> bool {
    days_past >= ESCALATE_AFTER_DAYS
}

#[must_use]
pub fn should_lead_escalate(hours_since: i64) -> bool {
    hours_since >= LEAD_AFTER_HOURS
}

#[must_use]
pub fn status_label(status: &str) -> &'static str {
    match status {
        "acked" => "已确认",
        _ => "待确认",
    }
}

#[must_use]
pub fn tier_label(tier: &str) -> &'static str {
    match tier {
        "red" => "红色预警",
        "yellow" => "黄色预警",
        _ => "观察",
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidateRow {
    pub receipt_id: Uuid,
    pub po_no: String,
    pub supplier_name: String,
    pub request_title: String,
    pub sent_day: String,
    pub days_past: i64,
    pub tier: String,
    pub tier_label: String,
    pub already_escalated: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EscalationRow {
    pub id: Uuid,
    pub po_no: String,
    pub supplier_name: String,
    pub request_title: String,
    pub days_past: Option<i64>,
    pub tier: String,
    pub tier_label: String,
    pub escalate_to: String,
    pub status: String,
    pub status_label: String,
    pub acked_name: Option<String>,
    pub acked_at: Option<String>,
    pub created_at: String,
    /// T202：已再提醒次数、最近提醒时间、是否已上报负责人、上报时间。
    pub remind_count: i64,
    pub last_reminded_at: Option<String>,
    pub escalated_to_lead: bool,
    pub lead_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EscalationBoard {
    pub as_of: String,
    pub pending_count: i64,
    pub overdue_count: i64,
    pub escalated_count: i64,
    pub pending_ack: i64,
    /// 已满 48 小时、还没上报负责人的条数（T202）。
    pub pending_lead: i64,
    /// 已上报负责人的条数。
    pub lead_escalated: i64,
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
        SELECT r.id,
               r.po_no,
               COALESCE(r.supplier_name, '') AS supplier_name,
               r.request_title,
               r.sent_day::text AS sent_day,
               ($2::date - r.sent_day)::bigint AS days_past,
               EXISTS (
                   SELECT 1 FROM scm.po_health_receipt_escalations e
                   WHERE e.tenant_id = r.tenant_id
                     AND e.receipt_id = r.id
               ) AS already_escalated
        FROM scm.po_health_supplier_receipts r
        WHERE r.tenant_id = $1::uuid AND r.status = 'pending'
        ORDER BY r.sent_day ASC, r.po_no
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
            receipt_id: r.try_get("id").unwrap_or_default(),
            po_no: r.try_get("po_no").unwrap_or_default(),
            supplier_name: r.try_get("supplier_name").unwrap_or_default(),
            request_title: r.try_get("request_title").unwrap_or_default(),
            sent_day: r.try_get("sent_day").unwrap_or_default(),
            days_past,
            tier_label: tier_label(&tier).to_string(),
            tier,
            already_escalated: already,
        });
    }

    let history_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, po_no, COALESCE(supplier_name, '') AS supplier_name,
               request_title, days_past::bigint AS days_past, tier, escalate_to, status,
               acked_name,
               to_char(acked_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS acked_at,
               to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS created_at,
               remind_count, escalated_to_lead,
               to_char(last_reminded_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS last_reminded_at,
               to_char(lead_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS lead_at,
               (EXTRACT(EPOCH FROM (now() - created_at)) / 3600.0)::bigint AS hours_since
        FROM scm.po_health_receipt_escalations
        WHERE tenant_id = $1::uuid
        ORDER BY (status = 'sent') DESC, created_at DESC
        LIMIT $2
        "#
    ))
    .bind(tenant)
    .bind(HISTORY_LIMIT)
    .fetch_all(&mut *txn)
    .await?;

    let mut history = Vec::with_capacity(history_rows.len());
    let mut escalated = 0_i64;
    let mut pending_ack = 0_i64;
    let mut pending_lead = 0_i64;
    let mut lead_escalated = 0_i64;
    for r in &history_rows {
        escalated += 1;
        let status: String = r.try_get("status").unwrap_or_default();
        let to_lead: bool = r.try_get("escalated_to_lead").unwrap_or(false);
        if to_lead {
            lead_escalated += 1;
        }
        if status == "sent" {
            pending_ack += 1;
            let hours_since: i64 = r.try_get("hours_since").unwrap_or(0);
            if !to_lead && should_lead_escalate(hours_since) {
                pending_lead += 1;
            }
        }
        let tier: String = r.try_get("tier").unwrap_or_default();
        history.push(EscalationRow {
            id: r.try_get("id").unwrap_or_default(),
            po_no: r.try_get("po_no").unwrap_or_default(),
            supplier_name: r.try_get("supplier_name").unwrap_or_default(),
            request_title: r.try_get("request_title").unwrap_or_default(),
            days_past: r.try_get("days_past").ok().flatten(),
            tier_label: tier_label(&tier).to_string(),
            tier,
            escalate_to: r
                .try_get::<String, _>("escalate_to")
                .unwrap_or_else(|_| DEFAULT_ESCALATE_TO.into()),
            status_label: status_label(&status).to_string(),
            status,
            acked_name: r.try_get("acked_name").ok().flatten(),
            acked_at: r.try_get("acked_at").ok().flatten(),
            created_at: r.try_get("created_at").unwrap_or_default(),
            remind_count: i64::from(r.try_get::<i32, _>("remind_count").unwrap_or(0)),
            last_reminded_at: r.try_get("last_reminded_at").ok().flatten(),
            escalated_to_lead: to_lead,
            lead_at: r.try_get("lead_at").ok().flatten(),
        });
    }

    let severity = if pending > 0 {
        "alert"
    } else if pending_ack > 0 {
        "watch"
    } else if overdue > 0 {
        "watch"
    } else {
        "ok"
    };
    let hint = build_hint(pending, overdue, pending_ack, pending_lead);

    Ok(EscalationBoard {
        as_of: today.to_string(),
        pending_count: pending,
        overdue_count: overdue,
        escalated_count: escalated,
        pending_ack,
        pending_lead,
        lead_escalated,
        severity: severity.to_string(),
        hint,
        candidates,
        history,
    })
}

fn build_hint(pending: i64, overdue: i64, pending_ack: i64, pending_lead: i64) -> String {
    if pending_lead > 0 {
        return format!(
            "{pending_lead} 条升级超过 {LEAD_AFTER_HOURS} 小时没人确认，该上报{LEAD_TARGET}了。"
        );
    }
    if pending > 0 {
        return format!(
            "{pending} 条回执超时 ≥{ESCALATE_AFTER_DAYS} 天仍未回，建议现在升级给{DEFAULT_ESCALATE_TO}。"
        );
    }
    if pending_ack > 0 {
        return format!("{pending_ack} 条升级还没确认，主管确认后升级才算落地。");
    }
    if overdue > 0 {
        return format!("{overdue} 条回执待响应但未达升级门槛，继续跟。");
    }
    "回执响应正常，暂无需要升级的超时回执。".to_string()
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-supplier-receipts/escalations",
    operation_id = "scm_po_health_receipt_escalations_list",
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
    // T203：进看板即巡检一次（满 48 小时未确认自动上报负责人）。
    let _ = super::po_health_receipt_escalation_sweep::sweep_for_tenant(&mut **txn, tenant).await;
    let today = today_cst();
    match load_board(&mut **txn, tenant, today).await {
        Ok(b) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!(error = %e, "回执升级台账事务提交失败");
                    return ApiResponse::server_error("回执升级台账事务提交失败");
                }
            }
            ApiResponse::success(b, "ok")
        }
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            ApiResponse::from(TopemsError::internal("读取回执升级台账失败", e))
        }
    }
}

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default, rename_all = "camelCase")]
pub struct RunPayload {
    pub note: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = RunPayload,
    path = "/purchase-orders/health-supplier-receipts/escalations/run",
    operation_id = "scm_po_health_receipt_escalations_run",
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
    Json(payload): Json<RunPayload>,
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
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let today = today_cst();

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT r.id, r.po_no, COALESCE(r.supplier_name, '') AS supplier_name,
               r.request_title, r.sent_day::text AS sent_day,
               ($2::date - r.sent_day)::bigint AS days_past
        FROM scm.po_health_supplier_receipts r
        WHERE r.tenant_id = $1::uuid AND r.status = 'pending'
          AND r.sent_day <= ($2::date - $3::int)
          AND NOT EXISTS (
              SELECT 1 FROM scm.po_health_receipt_escalations e
              WHERE e.tenant_id = r.tenant_id AND e.receipt_id = r.id
          )
        ORDER BY r.sent_day ASC
        "#
    ))
    .bind(tenant)
    .bind(today)
    .bind(i32::try_from(ESCALATE_AFTER_DAYS).unwrap_or(3))
    .fetch_all(&mut **txn)
    .await;

    let rows = match rows {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取超时回执失败", e));
        }
    };

    let mut created = 0_u32;
    for r in &rows {
        let rid: Uuid = match r.try_get("id") {
            Ok(v) => v,
            Err(_) => continue,
        };
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let supplier: String = r.try_get("supplier_name").unwrap_or_default();
        let title: String = r.try_get("request_title").unwrap_or_default();
        let sent_day: Option<NaiveDate> = r
            .try_get::<String, _>("sent_day")
            .ok()
            .and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok());
        let days_past: i64 = r.try_get("days_past").unwrap_or(0);
        let tier = tier_of(Some(days_past)).to_string();
        let note = payload
            .note
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(
                || format!("回执超时 {days_past} 天未回：{po_no} {title}"),
                |n| format!("回执超时 {days_past} 天未回：{po_no} {title}（{n}）"),
            );

        let res = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.po_health_receipt_escalations
                (tenant_id, receipt_id, po_no, supplier_name, request_title, sent_day,
                 days_past, tier, escalate_to, note, status, created_by, operator_name)
            VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6::date, $7, $8, $9, $10,
                    'sent', $11::uuid, $12)
            "#
        ))
        .bind(tenant)
        .bind(rid)
        .bind(&po_no)
        .bind(&supplier)
        .bind(&title)
        .bind(sent_day)
        .bind(i32::try_from(days_past).unwrap_or(0))
        .bind(&tier)
        .bind(DEFAULT_ESCALATE_TO)
        .bind(&note)
        .bind(actor)
        .bind(claims.username.as_str())
        .execute(&mut **txn)
        .await;

        if let Err(e) = res {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("写入回执升级台账失败", e));
        }
        created += 1;
    }

    match load_board(&mut **txn, tenant, today).await {
        Ok(b) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!(error = %e, "回执升级台账事务提交失败");
                    return ApiResponse::server_error("回执升级台账事务提交失败");
                }
            }
            let msg = if created == 0 {
                "没有够格升级的超时回执".to_string()
            } else {
                format!("已升级 {created} 条超时回执")
            };
            ApiResponse::success(b, &msg)
        }
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            ApiResponse::from(TopemsError::internal("读取回执升级台账失败", e))
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AckPayload {
    pub id: String,
    pub note: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = AckPayload,
    path = "/purchase-orders/health-supplier-receipts/escalations/ack",
    operation_id = "scm_po_health_receipt_escalations_ack",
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
    let id = match Uuid::parse_str(payload.id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("升级记录 ID 不合法"),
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

    let upd = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.po_health_receipt_escalations
        SET status = 'acked', acked_at = now(), acked_by = $3::uuid,
            acked_name = $4, acked_note = $5
        WHERE tenant_id = $1::uuid AND id = $2::uuid AND status = 'sent'
        "#
    ))
    .bind(tenant)
    .bind(id)
    .bind(actor)
    .bind(claims.username.as_str())
    .bind(&note)
    .execute(&mut **txn)
    .await;

    if let Err(e) = upd {
        if let Some(t) = guard.take() {
            let _ = t.rollback().await;
        }
        return ApiResponse::from(TopemsError::internal("确认回执升级失败", e));
    }

    let today = today_cst();
    match load_board(&mut **txn, tenant, today).await {
        Ok(b) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!(error = %e, "回执升级台账事务提交失败");
                    return ApiResponse::server_error("回执升级台账事务提交失败");
                }
            }
            ApiResponse::success(b, "已确认")
        }
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            ApiResponse::from(TopemsError::internal("读取回执升级台账失败", e))
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RemindPayload {
    pub id: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = RemindPayload,
    path = "/purchase-orders/health-supplier-receipts/escalations/remind",
    operation_id = "scm_po_health_receipt_escalations_remind",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn remind(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<RemindPayload>,
) -> ApiResponse<EscalationBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let id = match Uuid::parse_str(payload.id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("升级记录 ID 不合法"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let upd = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.po_health_receipt_escalations
        SET remind_count = remind_count + 1, last_reminded_at = now()
        WHERE tenant_id = $1::uuid AND id = $2::uuid AND status = 'sent'
        "#
    ))
    .bind(tenant)
    .bind(id)
    .execute(&mut **txn)
    .await;

    let changed = match upd {
        Ok(v) => v.rows_affected(),
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("再次提醒失败", e));
        }
    };
    if changed == 0 {
        if let Some(t) = guard.take() {
            let _ = t.rollback().await;
        }
        return ApiResponse::bad_request("只有待确认的升级可以再次提醒");
    }

    let today = today_cst();
    match load_board(&mut **txn, tenant, today).await {
        Ok(b) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!(error = %e, "回执升级台账事务提交失败");
                    return ApiResponse::server_error("回执升级台账事务提交失败");
                }
            }
            ApiResponse::success(b, "已再次提醒")
        }
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            ApiResponse::from(TopemsError::internal("读取回执升级台账失败", e))
        }
    }
}

/// 手动触发一次巡检（与每小时后台任务同一逻辑），返回本次上报条数。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/health-supplier-receipts/escalations/sweep",
    operation_id = "scm_po_health_receipt_escalations_sweep",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn sweep(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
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
    match super::po_health_receipt_escalation_sweep::sweep_for_tenant(&mut **txn, tenant).await {
        Ok(n) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!(error = %e, "回执升级台账事务提交失败");
                    return ApiResponse::server_error("回执升级台账事务提交失败");
                }
            }
            ApiResponse::success(serde_json::json!({ "escalated": n }), "巡检完成")
        }
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            ApiResponse::server_error(&format!("sweep failed: {e}"))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/health-supplier-receipts/escalations/lead-escalate",
    operation_id = "scm_po_health_receipt_escalations_lead_escalate",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn lead_escalate(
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

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let upd = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.po_health_receipt_escalations
        SET escalated_to_lead = true, lead_at = now(),
            escalate_to = $3::text
        WHERE tenant_id = $1::uuid AND status = 'sent'
          AND NOT escalated_to_lead
          AND created_at <= now() - make_interval(hours => $2::int)
        "#
    ))
    .bind(tenant)
    .bind(i32::try_from(LEAD_AFTER_HOURS).unwrap_or(48))
    .bind(LEAD_TARGET)
    .execute(&mut **txn)
    .await;

    let changed = match upd {
        Ok(v) => v.rows_affected(),
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("上报采购负责人失败", e));
        }
    };

    let today = today_cst();
    match load_board(&mut **txn, tenant, today).await {
        Ok(b) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!(error = %e, "回执升级台账事务提交失败");
                    return ApiResponse::server_error("回执升级台账事务提交失败");
                }
            }
            let msg = if changed == 0 {
                format!("没有超过 {LEAD_AFTER_HOURS} 小时未确认的升级")
            } else {
                format!("已上报 {changed} 条给{LEAD_TARGET}")
            };
            ApiResponse::success(b, &msg)
        }
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            ApiResponse::from(TopemsError::internal("读取回执升级台账失败", e))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escalate_threshold() {
        assert!(!should_escalate(ESCALATE_AFTER_DAYS - 1));
        assert!(should_escalate(ESCALATE_AFTER_DAYS));
        assert!(should_escalate(ESCALATE_AFTER_DAYS + 5));
    }

    #[test]
    fn lead_threshold() {
        assert!(!should_lead_escalate(LEAD_AFTER_HOURS - 1));
        assert!(should_lead_escalate(LEAD_AFTER_HOURS));
        assert!(should_lead_escalate(LEAD_AFTER_HOURS + 12));
    }

    #[test]
    fn labels_have_fallback() {
        assert_eq!(status_label("acked"), "已确认");
        assert_eq!(status_label("whatever"), "待确认");
        assert_eq!(tier_label("red"), "红色预警");
        assert_eq!(tier_label("none"), "观察");
    }
}
