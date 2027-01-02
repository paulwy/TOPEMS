//! 整改升级台账（T177）。
//!
//! T176 把逾期分成红/黄/蓝档，但「红色预警要升级给主管」还只是弹窗里的一行建议文案：
//! 谁在什么时候把哪张单升级给了谁，事后一句都查不到，催过没催过全凭记忆。
//!
//! 本模块把升级动作落成台账：
//! - 发起升级（POST）：按单号批量写记录，带上当时的档位、逾期天数、接收人与渠道；
//! - 主管确认（POST .../{id}/ack）：主管点一下确认，记 acked_at / acked_by / 备注；
//! - 台账列表（GET）：按状态、档位、关键字筛，附汇总（累计升级 / 待确认 / 已确认 / 今日升级）；
//! - 导出（GET .../export）：CSV，带 BOM，Excel 直接打开。
//!
//! 口径：
//! - 只允许对红/黄/蓝档发起升级，无承诺日和正常的单先补承诺日，不制造噪音；
//! - 同一张单 24 小时内已有未确认的记录就不再重复发起（`should_raise` 是纯函数）；
//! - 确认只改状态不改档位，历史按发起时的快照保留，便于事后核对当时到底多严重。

use axum::{
    extract::{Extension, Path, Query, State},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use std::collections::HashMap;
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

/// 同一张单在这么多小时内若已有未确认的升级记录，不再重复发起。
pub const REPEAT_WINDOW_HOURS: i64 = 24;
/// 升级后这么多小时主管还没确认，就自动再升一级。
pub const AUTO_AFTER_HOURS: i64 = 48;
/// 自动升级的接收人：比「供应链主管」高一级。
pub const AUTO_TARGET: &str = "采购负责人";

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-orders/health-actions/escalation-notices",
            get(list).post(raise),
        )
        .route(
            "/purchase-orders/health-actions/escalation-notices/export",
            get(export),
        )
        .route(
            "/purchase-orders/health-actions/escalation-notices/{id}/ack",
            post(ack),
        )
        .route(
            "/purchase-orders/health-actions/escalation-notices/sweep",
            post(sweep_now),
        )
}

/// 是否还要再发一次：`last_hours` 是同一张单最近一条未确认记录距今的小时数。
#[must_use]
pub fn should_raise(last_hours: Option<i64>) -> bool {
    match last_hours {
        None => true,
        Some(h) => h >= REPEAT_WINDOW_HOURS,
    }
}

/// 是否该由系统兜底再升一级：还挂着没确认、已过 48 小时、且不是已经升到负责人。
#[must_use]
pub fn needs_auto(status: &str, hours: i64, escalate_to: &str) -> bool {
    status == "sent" && hours >= AUTO_AFTER_HOURS && escalate_to != AUTO_TARGET
}

#[must_use]
pub fn channel_label(channel: &str) -> &'static str {
    match channel {
        "email" => "邮件",
        "meeting" => "例会",
        _ => "站内",
    }
}

#[must_use]
pub fn status_label(status: &str) -> &'static str {
    match status {
        "acked" => "已确认",
        _ => "待确认",
    }
}

/// 允许发起升级的档位：无承诺日和正常的单先补承诺日。
#[must_use]
pub fn raisable(tier: &str) -> bool {
    matches!(tier, "red" | "yellow" | "blue")
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub status: Option<String>,
    pub tier: Option<String>,
    pub keyword: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeRow {
    pub id: String,
    pub po_no: String,
    pub tier: String,
    pub tier_label: String,
    pub days_past: Option<i64>,
    pub owner_name: Option<String>,
    pub escalate_to: String,
    pub channel: String,
    pub channel_label: String,
    pub note: Option<String>,
    pub status: String,
    pub status_label: String,
    pub acked_at: Option<String>,
    pub acked_note: Option<String>,
    pub operator_name: Option<String>,
    pub created_at: Option<String>,
    pub auto: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeBoard {
    pub rows: Vec<NoticeRow>,
    pub total: i64,
    pub pending: i64,
    pub acked: i64,
    pub today: i64,
    pub red: i64,
    pub auto_created: i64,
    pub hint: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RaiseRequest {
    pub po_nos: Vec<String>,
    pub escalate_to: Option<String>,
    pub channel: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RaiseResult {
    pub created: i64,
    pub skipped: i64,
    pub skipped_detail: Vec<String>,
    pub hint: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AckRequest {
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AckResult {
    pub po_no: String,
    pub status: String,
    pub hint: String,
}

/// 台账列表：左联一次拿到汇总，避免前端再算一遍口径。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-actions/escalation-notices",
    operation_id = "scm_purchase_orders_health_actions_escalation_notices_list",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn list(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<ListQuery>,
) -> ApiResponse<NoticeBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let status = q
        .status
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string());
    let tier = q
        .tier
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string());
    let keyword = q
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| format!("%{}%", v.to_lowercase()));

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    // 打开台账时顺手做一次兜底扫描：48 小时没人确认的单自动升到采购负责人，
    // 不需要额外定时任务，也不会在没人看的时候悄悄改数据。
    let auto_created = match sweep(txn, tenant).await {
        Ok(n) => n,
        Err(e) => {
            tracing::warn!("升级超时兜底扫描失败: {}", e);
            0
        }
    };

    let rows_sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id,
               po_no,
               tier,
               days_past::bigint AS days_past,
               owner_name,
               escalate_to,
               channel,
               note,
               status,
               acked_note,
               to_char(acked_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS acked_at,
               operator_name,
               auto,
               to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.po_health_escalation_notices
        WHERE tenant_id = $1::uuid
          AND ($2::text IS NULL OR status = $2)
          AND ($3::text IS NULL OR tier = $3)
          AND ($4::text IS NULL OR lower(po_no) LIKE $4
               OR lower(COALESCE(owner_name, '')) LIKE $4
               OR lower(COALESCE(escalate_to, '')) LIKE $4)
        ORDER BY created_at DESC
        LIMIT 500
        "#
    ))
    .bind(tenant)
    .bind(&status)
    .bind(&tier)
    .bind(&keyword)
    .fetch_all(&mut **txn)
    .await;

    let sum_sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) FILTER (WHERE TRUE) AS total,
               COUNT(*) FILTER (WHERE status = 'sent') AS pending,
               COUNT(*) FILTER (WHERE status = 'acked') AS acked,
               COUNT(*) FILTER (WHERE created_at >= (((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date)::timestamp AT TIME ZONE 'Asia/Shanghai')) AS today,
               COUNT(*) FILTER (WHERE tier = 'red') AS red
        FROM scm.po_health_escalation_notices
        WHERE tenant_id = $1::uuid
        "#
    ))
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await;

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let rows_sql = match rows_sql {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询升级台账失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询升级台账失败", e));
        }
    };
    let (total, pending, acked, today, red) = match sum_sql {
        Ok(r) => (
            r.try_get::<i64, _>("total").unwrap_or(0),
            r.try_get::<i64, _>("pending").unwrap_or(0),
            r.try_get::<i64, _>("acked").unwrap_or(0),
            r.try_get::<i64, _>("today").unwrap_or(0),
            r.try_get::<i64, _>("red").unwrap_or(0),
        ),
        Err(e) => {
            tracing::error!("统计升级台账失败: {}", e);
            return ApiResponse::from(TopemsError::internal("统计升级台账失败", e));
        }
    };

    let mut rows: Vec<NoticeRow> = Vec::with_capacity(rows_sql.len());
    for r in &rows_sql {
        let tier: String = r.try_get("tier").unwrap_or_else(|_| "red".to_string());
        let status: String = r.try_get("status").unwrap_or_else(|_| "sent".to_string());
        let channel: String = r
            .try_get("channel")
            .unwrap_or_else(|_| "in_app".to_string());
        let owner: Option<String> = r.try_get("owner_name").ok();
        let acked: Option<String> = r.try_get("acked_at").ok();
        rows.push(NoticeRow {
            id: r.try_get("id").unwrap_or_default(),
            po_no: r.try_get("po_no").unwrap_or_default(),
            tier_label: tier_label(&tier).to_string(),
            tier,
            days_past: r.try_get("days_past").ok(),
            owner_name: owner.filter(|v| !v.trim().is_empty()),
            escalate_to: r.try_get("escalate_to").unwrap_or_default(),
            channel_label: channel_label(&channel).to_string(),
            channel,
            note: r.try_get("note").ok(),
            status_label: status_label(&status).to_string(),
            status,
            acked_at: acked,
            acked_note: r.try_get("acked_note").ok(),
            operator_name: r.try_get("operator_name").ok(),
            created_at: r.try_get("created_at").ok(),
            auto: r.try_get("auto").unwrap_or(false),
        });
    }

    let mut hint = if pending > 0 {
        format!(
            "累计升级 {total} 次，其中 {pending} 次待确认、{acked} 次已确认；今天发起 {today} 次"
        )
    } else if total > 0 {
        format!("累计升级 {total} 次，全部已确认；今天发起 {today} 次")
    } else {
        "还没有升级记录，红色预警升级后会自动落到这里".to_string()
    };
    if auto_created > 0 {
        hint.push_str(&format!("。本次兜底自动升级 {auto_created} 次"));
    }

    ApiResponse::success(
        NoticeBoard {
            rows,
            total,
            pending,
            acked,
            today,
            red,
            auto_created,
            hint,
        },
        "ok",
    )
}

/// 批量发起升级：按单号列表写记录，重复的跳过。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = RaiseRequest,
    path = "/purchase-orders/health-actions/escalation-notices",
    operation_id = "scm_purchase_orders_health_actions_escalation_notices_raise",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
// 理由（clippy::cast_*，2026-12-05）：本函数只把计数器/金额转 f64 算比率与百分比，值域远小于 2^53，精度损失与符号翻转不可能发生；crate 级 deny 下按「函数级 allow + 理由」口径放行。
#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn raise(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<RaiseRequest>,
) -> ApiResponse<RaiseResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let targets: Vec<String> = req
        .po_nos
        .iter()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .collect();
    if targets.is_empty() {
        return ApiResponse::bad_request("请先选择要升级的订单");
    }

    let escalate_to = req
        .escalate_to
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("供应链主管")
        .to_string();
    let channel = match req.channel.as_deref().map(str::trim) {
        Some("email") => "email",
        Some("meeting") => "meeting",
        _ => "in_app",
    };
    let note = req
        .note
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string());
    let created_by = Uuid::parse_str(&claims.sub).ok();
    let operator = claims.username.clone();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    // 当前档位与逾期天数：以处置记录为准，和 T176 看板同一套口径。
    let action_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po_no,
               owner_name,
               ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date - due_date)::bigint AS days_past
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND status <> 'closed'
        LIMIT 2000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    let action_rows = match action_rows {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("升级时查询处置记录失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询体检处置记录失败", e));
        }
    };

    let mut current: HashMap<String, (Option<String>, Option<i64>)> = HashMap::new();
    for r in &action_rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        current.insert(
            po_no,
            (r.try_get("owner_name").ok(), r.try_get("days_past").ok()),
        );
    }

    // 最近一条升级记录距今多少小时：24 小时内不再重复发起，不论对方是否已确认——
    // 确认过不等于问题解决，同一天反复升级只会把主管的通知栏淹掉。
    let recent_sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po_no,
               (EXTRACT(EPOCH FROM (CURRENT_TIMESTAMP - MAX(created_at)) / 3600))::bigint AS hours
        FROM scm.po_health_escalation_notices
        WHERE tenant_id = $1::uuid
          AND po_no = ANY($2::text[])
        GROUP BY po_no
        "#
    ))
    .bind(tenant)
    .bind(&targets)
    .fetch_all(&mut **txn)
    .await;
    let mut recent: HashMap<String, i64> = HashMap::new();
    match recent_sql {
        Ok(rows) => {
            for r in &rows {
                let po_no: String = r.try_get("po_no").unwrap_or_default();
                recent.insert(po_no, r.try_get("hours").unwrap_or(0));
            }
        }
        Err(e) => {
            tracing::error!("升级时查询最近升级记录失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询最近升级记录失败", e));
        }
    }

    let mut created = 0_i64;
    let mut skipped_detail: Vec<String> = Vec::new();
    for po_no in &targets {
        let Some((owner, days_past)) = current.get(po_no).cloned() else {
            skipped_detail.push(format!("{po_no}：不在未闭环处置记录里"));
            continue;
        };
        let tier = tier_of(days_past);
        if !raisable(tier) {
            skipped_detail.push(format!("{po_no}：{}，先补承诺日", tier_label(tier)));
            continue;
        }
        if !should_raise(recent.get(po_no).copied()) {
            skipped_detail.push(format!("{po_no}：24 小时内已升级未确认"));
            continue;
        }

        let insert = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.po_health_escalation_notices
                (tenant_id, po_no, tier, days_past, owner_name, escalate_to, channel, note,
                 created_by, operator_name)
            VALUES ($1::uuid, $2, $3, $4, $5, $6, $7, $8, $9::uuid, $10)
            "#
        ))
        .bind(tenant)
        .bind(po_no)
        .bind(tier)
        .bind(days_past.and_then(|v| i32::try_from(v).ok()))
        .bind(owner.as_deref().map(str::trim).filter(|v| !v.is_empty()))
        .bind(&escalate_to)
        .bind(channel)
        .bind(&note)
        .bind(created_by.map(|u| u.to_string()))
        .bind(&operator)
        .execute(&mut **txn)
        .await;
        match insert {
            Ok(_) => created += 1,
            Err(e) => {
                tracing::error!("写升级记录失败({}): {}", po_no, e);
                skipped_detail.push(format!("{po_no}：写入失败"));
            }
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("升级记录提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("升级记录提交失败", e));
        }
    }

    let skipped = skipped_detail.len() as i64;
    let hint = if created > 0 {
        format!("已升级 {created} 张给{escalate_to}，{skipped} 张跳过")
    } else {
        format!("没有可升级的单，{skipped} 张被跳过")
    };

    ApiResponse::success(
        RaiseResult {
            created,
            skipped,
            skipped_detail,
            hint,
        },
        "ok",
    )
}

/// 兜底扫描：每条单只看最新一条升级记录，超过 48 小时仍「待确认」就自动再升一级。
///
/// 为什么只看最新一条：如果 48 小时内已经有人手动再升级过，最新记录就是新的，
/// 不需要系统再插一脚；只看最新也能天然避免同一条记录被反复升级。
pub async fn sweep(txn: &mut PgConnection, tenant: Uuid) -> Result<i64, sqlx::Error> {
    let latest = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT DISTINCT ON (po_no)
               id::text AS id,
               po_no,
               tier,
               days_past::bigint AS days_past,
               owner_name,
               escalate_to,
               status,
               channel,
               (EXTRACT(EPOCH FROM (CURRENT_TIMESTAMP - created_at) / 3600))::bigint AS hours
        FROM scm.po_health_escalation_notices
        WHERE tenant_id = $1::uuid
        ORDER BY po_no, created_at DESC
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut *txn)
    .await?;

    let mut created = 0_i64;
    for r in &latest {
        let status: String = r.try_get("status").unwrap_or_else(|_| "sent".to_string());
        let hours: i64 = r.try_get("hours").unwrap_or(0);
        let escalate_to: String = r.try_get("escalate_to").unwrap_or_default();
        if !needs_auto(&status, hours, &escalate_to) {
            continue;
        }
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let tier: String = r.try_get("tier").unwrap_or_else(|_| "red".to_string());
        let days_past: Option<i64> = r.try_get("days_past").ok();
        let owner_name: Option<String> = r.try_get("owner_name").ok();
        let channel: String = r
            .try_get("channel")
            .unwrap_or_else(|_| "in_app".to_string());
        let from_id: Option<String> = r.try_get("id").ok();

        let insert = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.po_health_escalation_notices
                (tenant_id, po_no, tier, days_past, owner_name, escalate_to, channel, note,
                 operator_name, auto, auto_from)
            VALUES ($1::uuid, $2, $3, $4, $5, $6, $7, $8, $9, true, $10::uuid)
            "#
        ))
        .bind(tenant)
        .bind(&po_no)
        .bind(&tier)
        .bind(days_past.and_then(|v| i32::try_from(v).ok()))
        .bind(
            owner_name
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty()),
        )
        .bind(AUTO_TARGET)
        .bind(&channel)
        .bind(format!(
            "升级 {hours} 小时仍未确认，系统自动上报{AUTO_TARGET}"
        ))
        .bind("system")
        .bind(from_id)
        .execute(&mut *txn)
        .await;
        match insert {
            Ok(_) => created += 1,
            Err(e) => tracing::warn!("自动升级失败({}): {}", po_no, e),
        }
    }
    Ok(created)
}

/// 手动触发一次兜底扫描：给前端「立即跑一遍」用，也让联调不必等 48 小时。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/health-actions/escalation-notices/sweep",
    operation_id = "scm_po_health_escalation_notices_sweep",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn sweep_now(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<RaiseResult> {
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
    let result = sweep(txn, tenant).await;
    let auto_created = match result {
        Ok(n) => n,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("升级超时兜底扫描失败: {}", e);
            return ApiResponse::from(TopemsError::internal("升级超时兜底扫描失败", e));
        }
    };
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    ApiResponse::success(
        RaiseResult {
            created: auto_created,
            skipped: 0,
            skipped_detail: Vec::new(),
            hint: if auto_created > 0 {
                format!("自动升级 {auto_created} 张到{AUTO_TARGET}")
            } else {
                "没有超时未确认的升级记录".to_string()
            },
        },
        "ok",
    )
}

/// 主管确认：只改状态与确认信息，原档位快照不动。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = AckRequest,
    path = "/purchase-orders/health-actions/escalation-notices/{id}/ack",
    operation_id = "scm_purchase_orders_health_actions_escalation_notices_ack",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn ack(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Json(req): Json<AckRequest>,
) -> ApiResponse<AckResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let Ok(notice_id) = Uuid::parse_str(id.trim()) else {
        return ApiResponse::bad_request("升级记录编号不合法");
    };
    let acked_by = Uuid::parse_str(&claims.sub).ok();
    let acked_note = req
        .note
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let upd = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.po_health_escalation_notices
           SET status = 'acked',
               acked_at = now(),
               acked_by = $2::uuid,
               acked_note = $3
         WHERE tenant_id = $1::uuid AND id = $4::uuid AND status = 'sent'
        RETURNING po_no
        "#
    ))
    .bind(tenant)
    .bind(acked_by.map(|u| u.to_string()))
    .bind(&acked_note)
    .bind(notice_id.to_string())
    .fetch_optional(&mut **txn)
    .await;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("升级确认提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("升级确认提交失败", e));
        }
    }

    match upd {
        Ok(Some(r)) => {
            let po_no: String = r.try_get("po_no").unwrap_or_default();
            ApiResponse::success(
                AckResult {
                    po_no: po_no.clone(),
                    status: "acked".to_string(),
                    hint: format!("{po_no} 已确认收到升级"),
                },
                "ok",
            )
        }
        Ok(None) => ApiResponse::bad_request("该记录不存在或已确认"),
        Err(e) => {
            tracing::error!("确认升级记录失败: {}", e);
            ApiResponse::from(TopemsError::internal("确认升级记录失败", e))
        }
    }
}

/// CSV 导出：带 BOM，中文文件名，Excel 直接打开不乱码。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-actions/escalation-notices/export",
    operation_id = "scm_purchase_orders_health_actions_escalation_notices_export",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn export(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<ListQuery>,
) -> Response {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        let denied: ApiResponse<NoticeBoard> = e.0;
        return denied.into_response();
    }
    let tenant = match require_tenant_bind::<NoticeBoard>(&claims) {
        Ok(v) => v,
        Err(e) => return e.0.into_response(),
    };
    let status = q
        .status
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string());
    let tier = q
        .tier
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string());
    let keyword = q
        .keyword
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| format!("%{}%", v.to_lowercase()));

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::<()>::server_error("rls transaction unavailable").into_response();
    };

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po_no, tier, days_past::bigint AS days_past, owner_name, escalate_to, channel, note, status, auto,
               acked_note,
               to_char(acked_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS acked_at,
               operator_name,
               to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.po_health_escalation_notices
        WHERE tenant_id = $1::uuid
          AND ($2::text IS NULL OR status = $2)
          AND ($3::text IS NULL OR tier = $3)
          AND ($4::text IS NULL OR lower(po_no) LIKE $4
               OR lower(COALESCE(owner_name, '')) LIKE $4
               OR lower(COALESCE(escalate_to, '')) LIKE $4)
        ORDER BY created_at DESC
        LIMIT 5000
        "#
    ))
    .bind(tenant)
    .bind(&status)
    .bind(&tier)
    .bind(&keyword)
    .fetch_all(&mut **txn)
    .await;

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let rows = match rows {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("导出升级台账失败: {}", e);
            return super::po_health_check::csv_failure("导出升级台账失败");
        }
    };

    let mut csv = String::new();
    let header = [
        "单号",
        "档位",
        "逾期天数",
        "责任人",
        "升级至",
        "渠道",
        "状态",
        "升级时间",
        "升级人",
        "备注",
        "确认时间",
        "确认备注",
        "自动升级",
    ];
    csv.push_str(
        &header
            .iter()
            .map(|v| super::po_health_check::csv_field(v))
            .collect::<Vec<_>>()
            .join(","),
    );
    csv.push('\n');

    for r in &rows {
        let tier: String = r.try_get("tier").unwrap_or_default();
        let status: String = r.try_get("status").unwrap_or_default();
        let channel: String = r.try_get("channel").unwrap_or_default();
        let days_past: Option<i64> = r.try_get("days_past").ok();
        let owner: Option<String> = r.try_get("owner_name").ok();
        let escalate_to: String = r.try_get("escalate_to").unwrap_or_default();
        let note: Option<String> = r.try_get("note").ok();
        let acked_note: Option<String> = r.try_get("acked_note").ok();
        let acked_at: Option<String> = r.try_get("acked_at").ok();
        let operator: Option<String> = r.try_get("operator_name").ok();
        let created_at: Option<String> = r.try_get("created_at").ok();
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let auto: bool = r.try_get("auto").unwrap_or(false);

        let days = days_past.map(|v| v.to_string()).unwrap_or_default();
        let line = [
            po_no.as_str(),
            tier_label(&tier),
            days.as_str(),
            owner.as_deref().unwrap_or(""),
            escalate_to.as_str(),
            channel_label(&channel),
            status_label(&status),
            created_at.as_deref().unwrap_or(""),
            operator.as_deref().unwrap_or(""),
            note.as_deref().unwrap_or(""),
            acked_at.as_deref().unwrap_or(""),
            acked_note.as_deref().unwrap_or(""),
            if auto { "是" } else { "否" },
        ]
        .iter()
        .map(|v| super::po_health_check::csv_field(v))
        .collect::<Vec<_>>()
        .join(",");
        csv.push_str(&line);
        csv.push('\n');
    }

    super::po_health_check::csv_to_response(format!("\u{feff}{csv}"), "采购整改升级台账")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raise_window_is_24h() {
        assert!(should_raise(None));
        assert!(!should_raise(Some(1)));
        assert!(!should_raise(Some(23)));
        assert!(should_raise(Some(24)));
        assert!(should_raise(Some(72)));
    }

    #[test]
    fn only_alert_tiers_are_raisable() {
        assert!(raisable("red"));
        assert!(raisable("yellow"));
        assert!(raisable("blue"));
        assert!(!raisable("none"));
        assert!(!raisable("normal"));
    }

    #[test]
    fn auto_only_after_48h_and_not_to_lead() {
        assert!(!needs_auto("sent", 47, "供应链主管"));
        assert!(needs_auto("sent", 48, "供应链主管"));
        assert!(!needs_auto("acked", 72, "供应链主管"));
        assert!(!needs_auto("sent", 96, AUTO_TARGET));
    }

    #[test]
    fn labels_stay_chinese() {
        assert_eq!(channel_label("email"), "邮件");
        assert_eq!(channel_label("in_app"), "站内");
        assert_eq!(status_label("acked"), "已确认");
        assert_eq!(status_label("sent"), "待确认");
        assert_eq!(tier_label("red"), "红色预警");
    }
}
