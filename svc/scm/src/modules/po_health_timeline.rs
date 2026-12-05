//! 整改时间线（T178）。
//!
//! 整改这件事已经散成了四张表：处置记录（T171）、催办（T172）、复核（T173/T174）、
//! 升级（T177）。单看哪张表都「有据可查」，但要回答「这单到底被追了几轮、谁在什么时候
//! 打回过、现在卡在哪」，得在三个弹窗之间来回跳，还拼不出先后顺序。
//!
//! 本模块按单号把这四张表拉成一条按时间倒序的事件流：
//!
//! | 事件 | 来源 | 说明 |
//! |------|------|------|
//! | 登记处置 | po_health_actions.created_at | 谁认领、承诺哪天关、当时的命中项 |
//! | 处置更新 | po_health_actions.updated_at | 状态/责任人/承诺日被改过 |
//! | 催办 | po_health_reminders | 第几次、催给谁、催办话术 |
//! | 升级 | po_health_escalation_notices | 升级给谁、当时逾期几天 |
//! | 主管确认 | 同上 acked_at | 主管回复与确认时间 |
//! | 复核通过/打回/情况变化 | po_health_closure_audits | 复核结论与前后命中项 |
//! | 当前 | 即时体检结果 | 现在还命不命中，用来对齐结尾 |
//!
//! 口径：
//! - 只读，不改任何业务状态；
//! - 事件按 `at` 倒序（最新在上），同一时刻按类型顺序稳定排列，便于对照；
//! - 时间统一按 Asia/Shanghai 输出到分钟，跨表比较用的是原始 timestamptz。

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

use super::po_health_check::{collect, flag_label};
use super::po_health_escalation::{tier_label, tier_of};
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-orders/health-actions/timeline", get(timeline))
}

#[must_use]
pub fn kind_label(kind: &str) -> &'static str {
    match kind {
        "created" => "登记处置",
        "update" => "处置更新",
        "reminder" => "催办",
        "escalation" => "升级",
        "ack" => "主管确认",
        "audit_pass" => "复核通过",
        "audit_suspect" => "复核打回",
        "audit_changed" => "复核变化",
        "now" => "当前",
        _ => "事件",
    }
}

/// 复核结论 → 事件类型：打回要显眼，通过要能给个了结。
#[must_use]
pub fn verdict_kind(verdict: &str) -> &'static str {
    match verdict {
        "pass" => "audit_pass",
        "suspect" => "audit_suspect",
        _ => "audit_changed",
    }
}

#[must_use]
pub fn status_label(status: &str) -> &'static str {
    match status {
        "notified" => "已通知",
        "closed" => "已闭环",
        _ => "待处置",
    }
}

#[must_use]
pub fn level_label(level: &str) -> &'static str {
    match level {
        "overdue" => "逾期",
        "watch" => "临期",
        "high_risk" => "高危无承诺",
        _ => "提醒",
    }
}

/// 事件轻重，用于同一时刻的稳定排序：越靠前越「重」。
#[must_use]
fn weight_of(kind: &str) -> i32 {
    match kind {
        "audit_suspect" => 0,
        "ack" => 1,
        "escalation" => 2,
        "reminder" => 3,
        "audit_pass" | "audit_changed" => 4,
        "created" => 5,
        "update" => 6,
        _ => 7,
    }
}

#[derive(Debug, Deserialize)]
pub struct TimelineQuery {
    pub po_no: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineEvent {
    pub kind: String,
    pub kind_label: String,
    /// `YYYY-MM-DD HH:MM`，当前状态事件为空。
    pub at: Option<String>,
    pub title: String,
    pub detail: Option<String>,
    pub operator: Option<String>,
    pub flags: Vec<String>,
    pub tone: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    pub po_no: String,
    pub supplier_name: Option<String>,
    pub risk_score: i64,
    pub status: String,
    pub status_label: String,
    pub owner_name: Option<String>,
    pub due_date: Option<String>,
    pub days_past: Option<i64>,
    pub tier: String,
    pub tier_label: String,
    pub flags_now: Vec<String>,
    pub events: Vec<TimelineEvent>,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-actions/timeline",
    operation_id = "scm_po_health_timeline",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn timeline(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<TimelineQuery>,
) -> ApiResponse<Timeline> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let po_no = match q.po_no.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) => v.to_string(),
        None => return ApiResponse::bad_request("缺少单号"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let action_sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT status,
               owner_name,
               supplier_name,
               risk_score,
               flags,
               note,
               to_char(due_date, 'YYYY-MM-DD') AS due_date,
               ((CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date - due_date)::bigint AS days_past,
               to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS created_at,
               to_char(updated_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS updated_at,
               (EXTRACT(EPOCH FROM (updated_at - created_at)))::bigint AS age_seconds
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND po_no = $2 AND deleted_at IS NULL
        LIMIT 1
        "#
    ))
    .bind(tenant)
    .bind(&po_no)
    .fetch_optional(&mut **txn)
    .await;

    let reminder_sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT level,
               owner_name,
               message,
               note,
               to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS at
        FROM scm.po_health_reminders
        WHERE tenant_id = $1::uuid AND po_no = $2
        ORDER BY created_at DESC
        LIMIT 50
        "#
    ))
    .bind(tenant)
    .bind(&po_no)
    .fetch_all(&mut **txn)
    .await;

    let notice_sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT tier,
               days_past::bigint AS days_past,
               escalate_to,
               channel,
               note,
               status,
               operator_name,
               acked_note,
               to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS at,
               to_char(acked_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS acked_at
        FROM scm.po_health_escalation_notices
        WHERE tenant_id = $1::uuid AND po_no = $2
        ORDER BY created_at DESC
        LIMIT 50
        "#
    ))
    .bind(tenant)
    .bind(&po_no)
    .fetch_all(&mut **txn)
    .await;

    let audit_sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT verdict,
               flags_before,
               flags_now,
               note,
               operator_name,
               batch_no,
               to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS at
        FROM scm.po_health_closure_audits
        WHERE tenant_id = $1::uuid AND po_no = $2
        ORDER BY created_at DESC
        LIMIT 50
        "#
    ))
    .bind(tenant)
    .bind(&po_no)
    .fetch_all(&mut **txn)
    .await;

    let health = collect(&mut *txn, tenant, false).await;

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let action = match action_sql {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询处置记录失败({}): {}", po_no, e);
            return ApiResponse::from(TopemsError::internal("查询处置记录失败", e));
        }
    };
    let reminders = match reminder_sql {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询催办记录失败({}): {}", po_no, e);
            return ApiResponse::from(TopemsError::internal("查询催办记录失败", e));
        }
    };
    let notices = match notice_sql {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询升级记录失败({}): {}", po_no, e);
            return ApiResponse::from(TopemsError::internal("查询升级记录失败", e));
        }
    };
    let audits = match audit_sql {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询复核记录失败({}): {}", po_no, e);
            return ApiResponse::from(TopemsError::internal("查询复核记录失败", e));
        }
    };
    let health = match health {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("时间线查询体检结果失败({}): {}", po_no, e);
            return ApiResponse::from(TopemsError::internal("查询体检结果失败", e));
        }
    };

    let split = |raw: Option<String>| -> Vec<String> {
        raw.map(|v| {
            v.split('|')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| flag_label(s).to_string())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
    };

    let mut events: Vec<TimelineEvent> = Vec::new();
    let (mut status, mut owner, mut due, mut days_past) = (
        "open".to_string(),
        None::<String>,
        None::<String>,
        None::<i64>,
    );
    let mut supplier_name: Option<String> = None;
    let mut risk_score = 0_i64;

    if let Some(r) = &action {
        status = r.try_get("status").unwrap_or_else(|_| "open".to_string());
        let owner_raw: Option<String> = r.try_get("owner_name").ok();
        owner = owner_raw.filter(|v| !v.trim().is_empty());
        supplier_name = r.try_get("supplier_name").ok();
        risk_score = r.try_get::<i64, _>("risk_score").unwrap_or(0);
        due = r.try_get("due_date").ok();
        days_past = r.try_get("days_past").ok();
        let flags_raw: Option<String> = r.try_get("flags").ok();
        let flags_then = split(flags_raw);
        let created_at: Option<String> = r.try_get("created_at").ok();
        let updated_at: Option<String> = r.try_get("updated_at").ok();
        let age_seconds: i64 = r.try_get("age_seconds").unwrap_or(0);
        let note: Option<String> = r.try_get("note").ok();

        events.push(TimelineEvent {
            kind: "created".to_string(),
            kind_label: kind_label("created").to_string(),
            at: created_at,
            title: "认领并承诺关闭日期".to_string(),
            detail: Some(format!(
                "责任人 {}；承诺 {}；登记命中 {} 项{}",
                owner.as_deref().unwrap_or("未指派"),
                due.as_deref().unwrap_or("未填"),
                flags_then.len(),
                note.as_deref()
                    .map(|n| format!("；备注 {n}"))
                    .unwrap_or_default()
            )),
            operator: None,
            flags: flags_then.clone(),
            tone: "info".to_string(),
        });

        // 一分钟内的 updated_at 视为登记本身，不算一次改动。
        if age_seconds > 60 {
            events.push(TimelineEvent {
                kind: "update".to_string(),
                kind_label: kind_label("update").to_string(),
                at: updated_at,
                title: format!("处置更新为「{}」", status_label(&status)),
                detail: Some(format!(
                    "当前责任人 {}；承诺 {}",
                    owner.as_deref().unwrap_or("未指派"),
                    due.as_deref().unwrap_or("未填")
                )),
                operator: None,
                flags: Vec::new(),
                tone: if status == "closed" {
                    "success".to_string()
                } else {
                    "info".to_string()
                },
            });
        }
    }

    for r in &reminders {
        let level: String = r.try_get("level").unwrap_or_default();
        let owner_name: Option<String> = r.try_get("owner_name").ok();
        let message: Option<String> = r.try_get("message").ok();
        let note: Option<String> = r.try_get("note").ok();
        let at: Option<String> = r.try_get("at").ok();
        events.push(TimelineEvent {
            kind: "reminder".to_string(),
            kind_label: kind_label("reminder").to_string(),
            at,
            title: format!(
                "催办（{}）→ {}",
                level_label(&level),
                owner_name.as_deref().unwrap_or("未指派")
            ),
            detail: Some(format!(
                "{}{}",
                message.as_deref().unwrap_or(""),
                note.as_deref()
                    .map(|n| format!("；备注 {n}"))
                    .unwrap_or_default()
            )),
            operator: None,
            flags: Vec::new(),
            tone: "warning".to_string(),
        });
    }

    for r in &notices {
        let tier: String = r.try_get("tier").unwrap_or_default();
        let days: Option<i64> = r.try_get("days_past").ok();
        let escalate_to: String = r.try_get("escalate_to").unwrap_or_default();
        let channel: String = r.try_get("channel").unwrap_or_default();
        let note: Option<String> = r.try_get("note").ok();
        let operator: Option<String> = r.try_get("operator_name").ok();
        let acked_at: Option<String> = r.try_get("acked_at").ok();
        let acked_note: Option<String> = r.try_get("acked_note").ok();
        let at: Option<String> = r.try_get("at").ok();
        let channel_label = match channel.as_str() {
            "email" => "邮件",
            "meeting" => "例会",
            _ => "站内",
        };
        events.push(TimelineEvent {
            kind: "escalation".to_string(),
            kind_label: kind_label("escalation").to_string(),
            at,
            title: format!(
                "{}升级至 {}（{}）",
                tier_label(&tier),
                escalate_to,
                channel_label
            ),
            detail: Some(format!(
                "当时逾期 {} 天{}",
                days.map(|d| d.to_string())
                    .unwrap_or_else(|| "-".to_string()),
                note.as_deref()
                    .map(|n| format!("；{}", n))
                    .unwrap_or_default()
            )),
            operator,
            flags: Vec::new(),
            tone: "error".to_string(),
        });
        if acked_at.is_some() {
            events.push(TimelineEvent {
                kind: "ack".to_string(),
                kind_label: kind_label("ack").to_string(),
                at: acked_at,
                title: "主管确认收到升级".to_string(),
                detail: acked_note.map(|n| format!("回复 {n}")),
                operator: None,
                flags: Vec::new(),
                tone: "success".to_string(),
            });
        }
    }

    for r in &audits {
        let verdict: String = r.try_get("verdict").unwrap_or_default();
        let before = split(r.try_get("flags_before").ok());
        let now = split(r.try_get("flags_now").ok());
        let note: Option<String> = r.try_get("note").ok();
        let operator: Option<String> = r.try_get("operator_name").ok();
        let batch_no: Option<String> = r.try_get("batch_no").ok();
        let at: Option<String> = r.try_get("at").ok();
        let kind = verdict_kind(&verdict);
        let title = match kind {
            "audit_pass" => "复核通过：问题已消除".to_string(),
            "audit_suspect" => "复核打回：疑似未整改，退回待处置".to_string(),
            _ => "复核结论：命中项已变化，需人工看一眼".to_string(),
        };
        events.push(TimelineEvent {
            kind: kind.to_string(),
            kind_label: kind_label(kind).to_string(),
            at,
            title,
            detail: Some(format!(
                "复核前命中 {} 项，复核时命中 {} 项{}{}",
                before.len(),
                now.len(),
                batch_no
                    .as_deref()
                    .map(|b| format!("；批次 {b}"))
                    .unwrap_or_default(),
                note.as_deref()
                    .map(|n| format!("；{n}"))
                    .unwrap_or_default()
            )),
            operator,
            flags: now,
            tone: match kind {
                "audit_pass" => "success".to_string(),
                "audit_suspect" => "error".to_string(),
                _ => "warning".to_string(),
            },
        });
    }

    // 当前体检结果：对得上结尾，避免时间线停在「最后一次动作」而看不清现在。
    let now_row = health.rows.iter().find(|h| h.po_no == po_no);
    let flags_now: Vec<String> = now_row
        .map(|h| h.flags.iter().map(|c| flag_label(c).to_string()).collect())
        .unwrap_or_default();
    events.push(TimelineEvent {
        kind: "now".to_string(),
        kind_label: kind_label("now").to_string(),
        at: None,
        title: if flags_now.is_empty() {
            "当前体检已无此单".to_string()
        } else {
            format!("当前体检仍命中 {} 项", flags_now.len())
        },
        detail: Some(if flags_now.is_empty() {
            "体检结果里已经看不到这张单，若处置记录仍显示已闭环则两者一致".to_string()
        } else {
            format!(
                "处置记录状态 {}；承诺日 {}{}",
                status_label(&status),
                due.as_deref().unwrap_or("未填"),
                days_past
                    .map(|d| if d > 0 {
                        format!("（已逾期 {d} 天）")
                    } else {
                        format!("（还剩 {} 天）", -d)
                    })
                    .unwrap_or_default()
            )
        }),
        operator: None,
        flags: flags_now.clone(),
        tone: if flags_now.is_empty() {
            "success".to_string()
        } else {
            "info".to_string()
        },
    });

    // 时间倒序；同一分钟按轻重排，保证同样数据每次打开顺序一致。
    events.sort_by(|a, b| {
        // 「当前」没有时间，按最新处理，排在最上面。
        let at_a = a.at.clone().unwrap_or_else(|| "9999".to_string());
        let at_b = b.at.clone().unwrap_or_else(|| "9999".to_string());
        at_b.cmp(&at_a)
            .then_with(|| weight_of(&a.kind).cmp(&weight_of(&b.kind)))
    });

    let tier = tier_of(days_past).to_string();
    let total = events.len();
    let hint = format!("{po_no} 共 {total} 个事件：{}", summary_of(&events));

    ApiResponse::success(
        Timeline {
            po_no: po_no.clone(),
            supplier_name,
            risk_score,
            status_label: status_label(&status).to_string(),
            status,
            owner_name: owner,
            due_date: due,
            days_past,
            tier_label: tier_label(&tier).to_string(),
            tier,
            flags_now,
            events,
            hint,
        },
        "ok",
    )
}

/// 事件类型计数，用一句话概括「这单被怎么对待过」。
#[must_use]
pub fn summary_of(events: &[TimelineEvent]) -> String {
    let mut reminder = 0;
    let mut escalation = 0;
    let mut audit = 0;
    let mut reopened = 0;
    for e in events {
        match e.kind.as_str() {
            "reminder" => reminder += 1,
            "escalation" => escalation += 1,
            "audit_suspect" => {
                audit += 1;
                reopened += 1;
            }
            "audit_pass" | "audit_changed" => audit += 1,
            _ => {}
        }
    }
    format!("催办 {reminder} 次、升级 {escalation} 次、复核 {audit} 次（打回 {reopened} 次）")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdict_maps_to_readable_kind() {
        assert_eq!(verdict_kind("pass"), "audit_pass");
        assert_eq!(verdict_kind("suspect"), "audit_suspect");
        assert_eq!(verdict_kind("changed"), "audit_changed");
        assert_eq!(kind_label("audit_suspect"), "复核打回");
    }

    #[test]
    fn same_minute_sorts_by_weight() {
        assert!(weight_of("audit_suspect") < weight_of("escalation"));
        assert!(weight_of("escalation") < weight_of("reminder"));
        assert!(weight_of("created") < weight_of("now"));
    }

    #[test]
    fn summary_counts_each_kind() {
        let mk = |kind: &str| TimelineEvent {
            kind: kind.to_string(),
            kind_label: kind_label(kind).to_string(),
            at: Some("2026-12-05 10:00".to_string()),
            title: String::new(),
            detail: None,
            operator: None,
            flags: Vec::new(),
            tone: "info".to_string(),
        };
        let events = vec![
            mk("reminder"),
            mk("reminder"),
            mk("escalation"),
            mk("audit_suspect"),
            mk("audit_pass"),
            mk("now"),
        ];
        let s = summary_of(&events);
        assert!(s.contains("催办 2 次"), "{s}");
        assert!(s.contains("升级 1 次"), "{s}");
        assert!(s.contains("复核 2 次"), "{s}");
        assert!(s.contains("打回 1 次"), "{s}");
    }
}
