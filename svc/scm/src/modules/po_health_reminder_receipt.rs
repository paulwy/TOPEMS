//! 催办回执（T182）。
//!
//! T172 起催办能发出去了，但发出去之后就没人管：记录里只有「发了什么」，
//! 没有「对方认没认」。催了三次没人回一句，台账上看和催一次是一样的，
//! 主管也没法据此判断是不是该再升一级。
//!
//! 本模块按**批次**给催办补回执：
//!
//! - 接收人点「已收到」写一条回执（`scm.po_health_reminder_receipts`），
//!   同一批只留一条，重复点不覆盖首次确认时间；
//! - 看板按批次列出催办时间、已过多少小时、覆盖几张单、接收人、回执状态；
//! - 超过 `CHASE_AFTER_HOURS` 小时仍没回执的批次，直接标成「待回执」并排在最前。
//!
//! 口径：
//! - 批次号来自 `scm.po_health_reminders.batch_no`，同一批的多张单聚成一行；
//! - 批次档位取最高级别（overdue > high_risk > watch）；
//! - 回执只认首次，已回执的批次再点不会改时间。

use axum::{
    extract::{Extension, Json, Query, State},
    routing::{get, post},
    Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

/// 催办超过这么多小时还没回执，算「堆积」。
pub const CHASE_AFTER_HOURS: i64 = 24;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-orders/health-actions/reminders/receipts",
            get(receipts),
        )
        .route(
            "/purchase-orders/health-actions/reminders/receipts/ack",
            post(ack),
        )
}

/// 批次档位取最高级别。
#[must_use]
pub fn level_rank(level: &str) -> i32 {
    match level {
        "overdue" => 3,
        "high_risk" => 2,
        _ => 1,
    }
}

#[must_use]
pub fn level_label(level: &str) -> &'static str {
    match level {
        "overdue" => "逾期催办",
        "high_risk" => "高风险催办",
        _ => "临期提醒",
    }
}

#[must_use]
pub fn chase_status(acked: bool, hours: i64) -> &'static str {
    if acked {
        "acked"
    } else if hours >= CHASE_AFTER_HOURS {
        "overdue"
    } else {
        "pending"
    }
}

#[must_use]
pub fn chase_label(status: &str) -> &'static str {
    match status {
        "acked" => "已回执",
        "overdue" => "超时未回执",
        _ => "待回执",
    }
}

#[derive(Debug, Deserialize)]
pub struct ReceiptQuery {
    /// 只看未回执
    pub pending_only: Option<bool>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptRow {
    pub batch_no: String,
    pub level: String,
    pub level_label: String,
    pub po_count: i64,
    pub owner_text: String,
    pub sent_at: Option<String>,
    pub hours: i64,
    pub status: String,
    pub status_label: String,
    pub acked_at: Option<String>,
    pub acked_name: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptBoard {
    pub rows: Vec<ReceiptRow>,
    pub batches: i64,
    pub pending: i64,
    pub acked: i64,
    pub overdue: i64,
    pub oldest_hours: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-actions/reminders/receipts",
    operation_id = "scm_po_health_reminder_receipts",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn receipts(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<ReceiptQuery>,
) -> ApiResponse<ReceiptBoard> {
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

    let rows_sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        WITH reminder_batches AS (
            SELECT batch_no,
                   CASE
                       WHEN bool_or(level = 'overdue') THEN 'overdue'
                       WHEN bool_or(level = 'high_risk') THEN 'high_risk'
                       ELSE 'watch'
                   END AS level,
                   COUNT(*)::bigint AS po_count,
                   string_agg(DISTINCT COALESCE(owner_name, '未指派'), '/') AS owner_text,
                   MIN(created_at) AS sent_at
            FROM scm.po_health_reminders
            WHERE tenant_id = $1::uuid
            GROUP BY batch_no
        )
        SELECT b.batch_no::text AS batch_no,
               b.level,
               b.po_count,
               COALESCE(b.owner_text, '未指派') AS owner_text,
               to_char(b.sent_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS sent_at,
               (EXTRACT(EPOCH FROM (CURRENT_TIMESTAMP - b.sent_at) / 3600))::bigint AS hours,
               (r.acked_at IS NOT NULL) AS acked,
               to_char(r.acked_at AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS acked_at,
               r.acked_name,
               r.note
        FROM reminder_batches b
        LEFT JOIN scm.po_health_reminder_receipts r
               ON r.tenant_id = $1::uuid AND r.batch_no = b.batch_no
        ORDER BY acked ASC, hours DESC, b.sent_at
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    let fetched = match rows_sql {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("催办回执汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("催办回执汇总失败", e));
        }
    };

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let mut rows: Vec<ReceiptRow> = fetched
        .iter()
        .map(|r| {
            let level: String = r.try_get("level").unwrap_or_else(|_| "watch".to_string());
            let hours: i64 = r.try_get("hours").unwrap_or(0);
            let acked: bool = r.try_get("acked").unwrap_or(false);
            let status = chase_status(acked, hours);
            ReceiptRow {
                batch_no: r.try_get("batch_no").unwrap_or_default(),
                level_label: level_label(&level).to_string(),
                level,
                po_count: r.try_get("po_count").unwrap_or(0),
                owner_text: r
                    .try_get("owner_text")
                    .unwrap_or_else(|_| "未指派".to_string()),
                sent_at: r.try_get("sent_at").ok(),
                hours,
                status: status.to_string(),
                status_label: chase_label(status).to_string(),
                acked_at: r.try_get("acked_at").ok(),
                acked_name: r.try_get("acked_name").ok(),
                note: r.try_get("note").ok(),
            }
        })
        .collect();

    let all = rows.clone();
    if q.pending_only.unwrap_or(false) {
        rows.retain(|r| r.status != "acked");
    }

    let batches = count_i64(all.len());
    let pending = all.iter().filter(|r| r.status != "acked").count();
    let acked = all.iter().filter(|r| r.status == "acked").count();
    let overdue = all.iter().filter(|r| r.status == "overdue").count();
    let oldest_hours = all
        .iter()
        .filter(|r| r.status != "acked")
        .map(|r| r.hours)
        .max()
        .unwrap_or(0);

    let hint = if all.is_empty() {
        "还没有催办记录，先在整改跟踪里发一批催办".to_string()
    } else {
        let mut s = format!("{batches} 批催办，{acked} 批已回执、{pending} 批待回执");
        if overdue > 0 {
            s.push_str(&format!(
                "，其中 {overdue} 批超过 {CHASE_AFTER_HOURS} 小时没人认"
            ));
        }
        if oldest_hours > 0 {
            s.push_str(&format!("；最久一条已过 {oldest_hours} 小时"));
        }
        s
    };

    ApiResponse::success(
        ReceiptBoard {
            rows,
            batches,
            pending: count_i64(pending),
            acked: count_i64(acked),
            overdue: count_i64(overdue),
            oldest_hours,
            hint,
        },
        "ok",
    )
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AckPayload {
    pub batch_no: String,
    pub note: Option<String>,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AckResult {
    pub batch_no: String,
    pub acked_at: String,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = AckPayload,
    path = "/purchase-orders/health-actions/reminders/receipts/ack",
    operation_id = "scm_po_health_reminder_receipts_ack",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn ack(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<AckPayload>,
) -> ApiResponse<AckResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let batch_no = match Uuid::parse_str(payload.batch_no.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("批次号不合法"),
    };
    let note = payload
        .note
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string);
    let now = Utc::now();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let snapshot = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT CASE
                   WHEN bool_or(level = 'overdue') THEN 'overdue'
                   WHEN bool_or(level = 'high_risk') THEN 'high_risk'
                   ELSE 'watch'
               END AS level,
               COUNT(*)::bigint AS po_count,
               COALESCE(string_agg(DISTINCT COALESCE(owner_name, '未指派'), '/'), '未指派') AS owner_text,
               MIN(created_at) AS sent_at
        FROM scm.po_health_reminders
        WHERE tenant_id = $1::uuid AND batch_no = $2::uuid
        "#
    ))
    .bind(tenant)
    .bind(batch_no)
    .fetch_optional(&mut **txn)
    .await;

    let snapshot = match snapshot {
        Ok(Some(r)) => r,
        Ok(None) => {
            if let Some(t) = guard.take() {
                let _ = t.commit().await;
            }
            return ApiResponse::bad_request("这批催办不存在");
        }
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取催办批次失败", e));
        }
    };
    let level: String = snapshot
        .try_get("level")
        .unwrap_or_else(|_| "watch".to_string());
    let po_count: i64 = snapshot.try_get("po_count").unwrap_or(0);
    let owner_text: String = snapshot
        .try_get("owner_text")
        .unwrap_or_else(|_| "未指派".to_string());
    let sent_at: chrono::DateTime<Utc> = match snapshot.try_get("sent_at") {
        Ok(v) => v,
        Err(_) => now,
    };

    let write = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.po_health_reminder_receipts
            (tenant_id, batch_no, level, po_count, owner_text, sent_at,
             acked_at, acked_by, acked_name, note)
        VALUES ($1::uuid, $2::uuid, $3, $4, $5, $6, $7, $8::uuid, $9, $10)
        ON CONFLICT (tenant_id, batch_no) DO UPDATE SET
            acked_at = COALESCE(scm.po_health_reminder_receipts.acked_at, EXCLUDED.acked_at),
            acked_by = COALESCE(scm.po_health_reminder_receipts.acked_by, EXCLUDED.acked_by),
            acked_name = COALESCE(scm.po_health_reminder_receipts.acked_name, EXCLUDED.acked_name),
            note = COALESCE(scm.po_health_reminder_receipts.note, EXCLUDED.note)
        "#
    ))
    .bind(tenant)
    .bind(batch_no)
    .bind(&level)
    .bind(i32::try_from(po_count).unwrap_or(0))
    .bind(&owner_text)
    .bind(sent_at)
    .bind(now)
    .bind(claims.sub.parse::<Uuid>().ok())
    .bind(claims.username.clone())
    .bind(note.as_deref())
    .execute(&mut **txn)
    .await;

    if let Err(e) = write {
        if let Some(t) = guard.take() {
            let _ = t.rollback().await;
        }
        tracing::error!("写催办回执失败: {}", e);
        return ApiResponse::from(TopemsError::internal("写催办回执失败", e));
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("催办回执提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("催办回执提交失败", e));
        }
    }

    ApiResponse::success(
        AckResult {
            batch_no: batch_no.to_string(),
            acked_at: now
                .with_timezone(&chrono::FixedOffset::east_opt(8 * 3600).unwrap_or_else(|| {
                    chrono::FixedOffset::east_opt(0).unwrap_or_else(|| unreachable!())
                }))
                .format("%Y-%m-%d %H:%M")
                .to_string(),
            hint: format!("已回执这批催办（{po_count} 张单）"),
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_priority_and_chase_status() {
        assert!(level_rank("overdue") > level_rank("high_risk"));
        assert!(level_rank("high_risk") > level_rank("watch"));
        assert_eq!(level_label("overdue"), "逾期催办");
        assert_eq!(chase_status(true, 100), "acked");
        assert_eq!(chase_status(false, 23), "pending");
        assert_eq!(chase_status(false, 24), "overdue");
        assert_eq!(chase_label("overdue"), "超时未回执");
    }
}
