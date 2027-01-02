//! 体检整改催办（T172）。
//!
//! T171 把每张问题单挂上了责任人和承诺关闭日期，但跟踪表只有主动打开才看得见：
//! 承诺日期悄悄过期、临期了也没人提，闭环率就卡在原地。
//!
//! 本模块解决「什么时候该催、催给谁、说什么」：
//! - 从体检结果里挑出真正该催的单：已逾期、临近承诺日期（默认 3 天内）、
//!   以及高危但根本没约定关闭日期的；
//! - 按单生成一段可直接发出去的话术；
//! - 一键登记催办批次，留痕进 `scm.po_health_reminders`，并把还是 open 的单推到 notified。
//!
//! 口径：
//! - 只催未闭环的单，已闭环的不再打扰；
//! - 必须落到具体责任人，没指派责任人就不催——催给「未指派」等于没催；
//! - 级别判定 `reminder_level` 是纯函数，前端高亮与后端筛选用同一套规则。

use axum::{
    extract::{Extension, Query, State},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::po_health_check::collect;
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

/// 默认临期窗口（天）。
const DEFAULT_WINDOW: i64 = 3;
/// 一次最多催办多少单，防止误传大数组。
const MAX_BATCH: usize = 200;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/health-actions/reminders", get(board))
        .route("/purchase-orders/health-actions/reminders", post(register))
}

/// 级别判定：逾期 > 临期 > 高危未约定日期；其余返回 None（不催）。
#[must_use]
pub fn reminder_level(days_left: Option<i64>, window: i64, risk: &str) -> Option<&'static str> {
    match days_left {
        Some(d) if d < 0 => Some("overdue"),
        Some(d) if d <= window => Some("due_soon"),
        None if risk == "high" => Some("unplanned"),
        _ => None,
    }
}

/// 级别中文标签。
#[must_use]
pub fn level_label(level: &str) -> &'static str {
    match level {
        "overdue" => "已逾期",
        "due_soon" => "临近承诺",
        "unplanned" => "无承诺日期",
        _ => "待催办",
    }
}

/// 时间口径描述，话术里用。
#[must_use]
pub fn due_phrase(due: Option<&str>, days_left: Option<i64>) -> String {
    match (due, days_left) {
        (Some(d), Some(n)) if n < 0 => format!("承诺 {d} 关闭，已逾期 {} 天", -n),
        (Some(d), Some(n)) => format!("承诺 {d} 关闭，还剩 {n} 天"),
        _ => "尚未约定关闭日期".to_string(),
    }
}

/// 生成催办话术：一段能直接贴进群里/发出去的文字，带单号、问题项和时限。
#[must_use]
pub fn build_message(
    po_no: &str,
    flags: &str,
    owner: &str,
    due: Option<&str>,
    left: Option<i64>,
) -> String {
    let items = if flags.is_empty() {
        "体检命中项".to_string()
    } else {
        flags.replace('|', "、")
    };
    format!(
        "【采购整改催办】{po_no} 体检命中：{items}。{}。请{owner}尽快处理，完成后在系统「整改跟踪」登记闭环。",
        due_phrase(due, left)
    )
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    /// 临期窗口（天），默认 3，限制 1..=30。
    pub days: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderRow {
    pub po_no: String,
    pub supplier_name: Option<String>,
    pub total_amount: f64,
    pub risk_score: i64,
    pub risk: String,
    pub flags: Vec<String>,
    pub flag_labels: Vec<String>,
    pub status: String,
    pub owner_name: Option<String>,
    pub due_date: Option<String>,
    pub level: String,
    pub level_label: String,
    pub days_left: Option<i64>,
    pub remind_count: i64,
    pub last_reminded_at: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderBoard {
    pub rows: Vec<ReminderRow>,
    pub total: i64,
    pub overdue: i64,
    pub due_soon: i64,
    pub unplanned: i64,
    pub no_owner: i64,
    pub days: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-actions/reminders",
    operation_id = "scm_purchase_orders_health_action_reminders",
    params(("days" = Option<i64>, Query, description = "临期窗口（天），默认 3")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<ReminderBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let window = q.days.unwrap_or(DEFAULT_WINDOW).clamp(1, 30);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let health = match collect(&mut *txn, tenant, false).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询体检结果失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询体检结果失败", e));
        }
    };

    let action_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po_no,
               status,
               owner_name,
               to_char(due_date, 'YYYY-MM-DD') AS due_date
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        LIMIT 2000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let remind_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po_no,
               COUNT(*) AS cnt,
               to_char(MAX(created_at) AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS last_at
        FROM scm.po_health_reminders
        WHERE tenant_id = $1::uuid
        GROUP BY po_no
        LIMIT 2000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let (action_rows, remind_rows) = match (action_rows, remind_rows) {
        (Ok(a), Ok(r)) => (a, r),
        (Err(e), _) | (_, Err(e)) => {
            tracing::error!("查询催办数据失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询催办数据失败", e));
        }
    };

    let mut actions: HashMap<String, (String, Option<String>, Option<String>)> = HashMap::new();
    for r in &action_rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let status: String = r.try_get("status").unwrap_or_else(|_| "open".to_string());
        actions.insert(
            po_no,
            (
                status,
                r.try_get("owner_name").ok(),
                r.try_get("due_date").ok(),
            ),
        );
    }

    let mut reminded: HashMap<String, (i64, Option<String>)> = HashMap::new();
    for r in &remind_rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let cnt: i64 = r.try_get("cnt").unwrap_or(0);
        reminded.insert(po_no, (cnt, r.try_get("last_at").ok()));
    }

    let today = chrono::Local::now().date_naive();
    let mut rows: Vec<ReminderRow> = Vec::new();
    let (mut overdue, mut due_soon, mut unplanned, mut no_owner) = (0_i64, 0_i64, 0_i64, 0_i64);

    for h in &health.rows {
        let (status, owner, due) = actions
            .get(&h.po_no)
            .cloned()
            .unwrap_or_else(|| ("open".to_string(), None, None));
        if status == "closed" {
            continue;
        }

        let days_left = due
            .as_deref()
            .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
            .map(|dt| (dt - today).num_days());
        let Some(level) = reminder_level(days_left, window, &h.risk) else {
            continue;
        };

        match level {
            "overdue" => overdue += 1,
            "due_soon" => due_soon += 1,
            _ => unplanned += 1,
        }
        if owner.as_deref().unwrap_or("").trim().is_empty() {
            no_owner += 1;
        }

        let (cnt, last_at) = reminded.get(&h.po_no).cloned().unwrap_or((0, None));
        // 话术里用中文标签（no_contract 这种码没人看得懂）；留痕的 flags 仍存码，便于统计。
        let labels = h.flag_labels.join("|");
        rows.push(ReminderRow {
            po_no: h.po_no.clone(),
            supplier_name: h.supplier_name.clone(),
            total_amount: h.total_amount,
            risk_score: h.score,
            risk: h.risk.clone(),
            flags: h.flags.clone(),
            flag_labels: h.flag_labels.clone(),
            status,
            owner_name: owner.clone(),
            due_date: due.clone(),
            level: level.to_string(),
            level_label: level_label(level).to_string(),
            days_left,
            remind_count: cnt,
            last_reminded_at: last_at,
            message: build_message(
                &h.po_no,
                &labels,
                owner.as_deref().unwrap_or("责任人"),
                due.as_deref(),
                days_left,
            ),
        });
    }

    // 逾期最前，其次临期（剩余天数少的先），最后无承诺；同档按风险分、金额。
    rows.sort_by(|a, b| {
        let rank = |r: &ReminderRow| match r.level.as_str() {
            "overdue" => 0,
            "due_soon" => 1,
            _ => 2,
        };
        rank(a)
            .cmp(&rank(b))
            .then(
                a.days_left
                    .unwrap_or(i64::MAX)
                    .cmp(&b.days_left.unwrap_or(i64::MAX)),
            )
            .then(b.risk_score.cmp(&a.risk_score))
            .then(
                b.total_amount
                    .partial_cmp(&a.total_amount)
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
    });

    let total = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    let hint = format!(
        "{} 张待催办：已逾期 {overdue}、{} 天内到期 {due_soon}、高危无承诺日期 {unplanned}；其中 {no_owner} 张未指派责任人（需先指派才能催办）",
        total, window
    );

    ApiResponse::success(
        ReminderBoard {
            rows,
            total,
            overdue,
            due_soon,
            unplanned,
            no_owner,
            days: window,
            hint,
        },
        "ok",
    )
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RegisterRequest {
    pub po_nos: Vec<String>,
    /// 通知渠道：inapp（站内留痕）/ feishu（飞书），仅记录，不代表已送达。
    pub channel: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkippedRow {
    pub po_no: String,
    pub reason: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterResult {
    pub batch_no: String,
    pub channel: String,
    pub registered: i64,
    pub skipped: Vec<SkippedRow>,
    pub messages: Vec<String>,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = RegisterRequest,
    path = "/purchase-orders/health-actions/reminders",
    operation_id = "scm_purchase_orders_health_action_reminder_register",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn register(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<RegisterRequest>,
) -> ApiResponse<RegisterResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let channel = match req.channel.as_deref().unwrap_or("inapp") {
        "inapp" => "inapp",
        "feishu" => "feishu",
        _ => return ApiResponse::bad_request("通知渠道只支持 inapp/feishu"),
    };

    let mut po_nos: Vec<String> = Vec::new();
    for raw in &req.po_nos {
        let v = raw.trim();
        if v.is_empty() || v.len() > 64 {
            return ApiResponse::bad_request("存在不合法的单号");
        }
        if !po_nos.iter().any(|x| x == v) {
            po_nos.push(v.to_string());
        }
    }
    if po_nos.is_empty() {
        return ApiResponse::bad_request("请先选择要催办的单");
    }
    if po_nos.len() > MAX_BATCH {
        return ApiResponse::bad_request("一次最多催办 200 张单");
    }

    let note = req
        .note
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let changed_by = Uuid::parse_str(&claims.sub).ok();
    let batch_no = Uuid::new_v4();
    let window = DEFAULT_WINDOW;

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let health = match collect(&mut *txn, tenant, false).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("催办时查询体检结果失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询体检结果失败", e));
        }
    };
    let health_map: HashMap<&str, &super::po_health_check::HealthRow> =
        health.rows.iter().map(|h| (h.po_no.as_str(), h)).collect();

    let action_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po_no,
               status,
               owner_name,
               to_char(due_date, 'YYYY-MM-DD') AS due_date
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        LIMIT 2000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let action_rows = match action_rows {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询处置记录失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询处置记录失败", e));
        }
    };

    let mut actions: HashMap<String, (String, Option<String>, Option<String>)> = HashMap::new();
    for r in &action_rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        actions.insert(
            po_no,
            (
                r.try_get("status").unwrap_or_else(|_| "open".to_string()),
                r.try_get("owner_name").ok(),
                r.try_get("due_date").ok(),
            ),
        );
    }

    let today = chrono::Local::now().date_naive();
    let mut registered = 0_i64;
    let mut skipped: Vec<SkippedRow> = Vec::new();
    let mut messages: Vec<String> = Vec::new();

    for po_no in &po_nos {
        let Some((status, owner, due)) = actions.get(po_no).cloned() else {
            skipped.push(SkippedRow {
                po_no: po_no.clone(),
                reason: "未登记者，先指派责任人".to_string(),
            });
            continue;
        };
        if status == "closed" {
            skipped.push(SkippedRow {
                po_no: po_no.clone(),
                reason: "已闭环，不再催办".to_string(),
            });
            continue;
        }
        let owner = owner.unwrap_or_default().trim().to_string();
        if owner.is_empty() {
            skipped.push(SkippedRow {
                po_no: po_no.clone(),
                reason: "未指派责任人".to_string(),
            });
            continue;
        }
        let days_left = due
            .as_deref()
            .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
            .map(|dt| (dt - today).num_days());
        let Some(h) = health_map.get(po_no.as_str()) else {
            skipped.push(SkippedRow {
                po_no: po_no.clone(),
                reason: "当前体检已无问题项".to_string(),
            });
            continue;
        };
        let Some(level) = reminder_level(days_left, window, &h.risk) else {
            skipped.push(SkippedRow {
                po_no: po_no.clone(),
                reason: "未逾期且不在临期窗口内".to_string(),
            });
            continue;
        };

        let flags = h.flags.join("|");
        let labels = h.flag_labels.join("|");
        let message = build_message(po_no, &labels, &owner, due.as_deref(), days_left);

        let outcome = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.po_health_reminders
                (tenant_id, po_no, batch_no, level, owner_name, due_date,
                 risk_score, flags, message, note, created_by)
            VALUES ($1::uuid, $2, $3::uuid, $4, $5, $6::date, $7, $8, $9, $10, $11::uuid)
            "#
        ))
        .bind(tenant)
        .bind(po_no)
        .bind(batch_no.to_string())
        .bind(level)
        .bind(&owner)
        .bind(&due)
        .bind(h.score)
        .bind(&flags)
        .bind(&message)
        .bind(&note)
        .bind(changed_by.map(|u| u.to_string()))
        .execute(&mut **txn)
        .await;

        if let Err(e) = outcome {
            tracing::error!("登记催办失败({}): {}", po_no, e);
            skipped.push(SkippedRow {
                po_no: po_no.clone(),
                reason: "写入失败".to_string(),
            });
            continue;
        }

        // 催过就是通知过了：open 的单顺带推到 notified，免得跟踪表里还挂着待处置。
        if status == "open" {
            let upd = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                UPDATE scm.po_health_actions
                   SET status = 'notified',
                       updated_by = $2::uuid,
                       updated_at = now()
                 WHERE tenant_id = $1::uuid AND po_no = $3 AND deleted_at IS NULL
                   AND status = 'open'
                "#
            ))
            .bind(tenant)
            .bind(changed_by.map(|u| u.to_string()))
            .bind(po_no)
            .execute(&mut **txn)
            .await;
            if let Err(e) = upd {
                tracing::warn!("催办后推进状态失败({}): {}", po_no, e);
            }
        }

        registered += 1;
        messages.push(message);
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("催办登记提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("催办登记提交失败", e));
        }
    }

    let hint = if skipped.is_empty() {
        format!("已登记催办 {registered} 条")
    } else {
        format!(
            "已登记催办 {registered} 条，{} 条跳过（{}）",
            skipped.len(),
            skipped
                .iter()
                .map(|s| format!("{} {}", s.po_no, s.reason))
                .collect::<Vec<_>>()
                .join("；")
        )
    };

    ApiResponse::success(
        RegisterResult {
            batch_no: batch_no.to_string(),
            channel: channel.to_string(),
            registered,
            skipped,
            messages,
            hint,
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_rules_cover_three_buckets_and_exclude_rest() {
        assert_eq!(reminder_level(Some(-2), 3, "high"), Some("overdue"));
        assert_eq!(reminder_level(Some(0), 3, "medium"), Some("due_soon"));
        assert_eq!(reminder_level(Some(3), 3, "ok"), Some("due_soon"));
        assert_eq!(reminder_level(Some(4), 3, "high"), None);
        assert_eq!(reminder_level(None, 3, "high"), Some("unplanned"));
        assert_eq!(reminder_level(None, 3, "medium"), None);
    }

    #[test]
    fn message_carries_po_items_and_deadline() {
        let msg = build_message(
            "PO-1",
            "未挂合同|无请购来源",
            "张伟",
            Some("2026-12-05"),
            Some(-1),
        );
        assert!(msg.contains("PO-1"));
        assert!(msg.contains("未挂合同、无请购来源"));
        assert!(msg.contains("已逾期 1 天"));
        assert!(msg.contains("张伟"));
        assert!(msg.contains("整改跟踪"));

        let msg2 = build_message("PO-2", "", "李娜", None, None);
        assert!(msg2.contains("尚未约定关闭日期"));
        assert!(!msg2.contains("|"));
    }
}
