//! 供应商协同回执台账（T198）。
//!
//! 催办、提醒发出去就断了：供应商看没看、多久回，台账里查不到。
//! 这里给每次对外发起留一条回执记录，回来后标「已响应」并记首次响应时间，
//! 由此得到可考核的响应率、平均首次响应时长，以及超时未响应的点名清单。
//!
//! 口径：
//! - 超过 `STALE_AFTER_DAYS` 天仍 pending 记为「超时未响应」；
//! - 响应率 = 已响应 / 发起总数；
//! - 平均首次响应时长只统计已响应条目，单位小时，保留 1 位小数；
//! - 渠道取 followup / reminder / escalation，未知值按 followup 记，不静默吞掉。

use axum::{
    extract::{Extension, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::modules::po_health_supplier_scorecard::{load_scores, WATCH_SCORE};
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

const LIST_LIMIT: i64 = 60;
const STALE_AFTER_DAYS: i64 = 3;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/health-supplier-receipts", get(board))
        .route("/purchase-orders/health-supplier-receipts/send", post(send))
        .route("/purchase-orders/health-supplier-receipts/ack", post(ack))
}

/// 渠道中文名；未知值按催办展示，避免静默。
#[must_use]
pub fn channel_label(code: &str) -> &str {
    match code {
        "followup" => "催办",
        "reminder" => "提醒",
        "escalation" => "升级通知",
        _ => "催办",
    }
}

/// 等待天数：发起日到今天的自然日，倒挂按 0。
#[must_use]
pub fn days_waiting(sent_day: NaiveDate, today: NaiveDate) -> i64 {
    let d = (today - sent_day).num_days();
    if d < 0 {
        return 0;
    }
    d
}

/// 响应率百分比，保留 1 位小数；无发起记录时为 0。
#[must_use]
pub fn response_rate(responded: u32, total: u32) -> f64 {
    if total == 0 {
        return 0.0;
    }
    (f64::from(responded) / f64::from(total) * 1000.0).round() / 10.0
}

/// 首次响应小时数，保留 1 位小数，倒挂按 0。
// 理由（clippy::cast_*）：秒差 i64 转 f64 只为算小时数并保留 1 位小数，量级远小于 2^53。
#[allow(clippy::cast_precision_loss, clippy::as_conversions)]
#[must_use]
pub fn first_response_hours(sent: DateTime<Utc>, responded: DateTime<Utc>) -> f64 {
    let secs = (responded - sent).num_seconds();
    if secs <= 0 {
        return 0.0;
    }
    ((secs as f64 / 3600.0) * 10.0).round() / 10.0
}

fn today_cst() -> NaiveDate {
    let now = Utc::now();
    (now + chrono::Duration::hours(8)).date_naive()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptRow {
    pub id: String,
    pub po_no: String,
    pub supplier_name: String,
    pub channel: String,
    pub channel_label: String,
    pub request_title: String,
    pub status: String,
    pub sent_on: String,
    pub sent_at: String,
    pub days_waiting: i64,
    pub stale: bool,
    pub responded_at: Option<String>,
    pub response_hours: Option<f64>,
    pub response_note: Option<String>,
    pub responded_by: Option<String>,
    pub operator_name: Option<String>,
    /// T208：该供应商属于「整改销号后再次低于考核线」，回执里标出来。
    pub supplier_relapsed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptBoard {
    pub as_of: String,
    pub request_count: u32,
    pub pending_count: u32,
    pub responded_count: u32,
    pub stale_count: u32,
    pub response_rate: f64,
    pub avg_response_hours: Option<f64>,
    pub severity: String,
    pub hint: String,
    pub rows: Vec<ReceiptRow>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SendPayload {
    pub po_no: String,
    pub request_title: String,
    pub supplier_name: Option<String>,
    pub channel: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AckPayload {
    pub id: String,
    pub note: Option<String>,
    pub responded_by: Option<String>,
}

// 理由（clippy::cast_*）：请求数 usize 转 u32 填看板计数，行数受查询上限约束，远小于 2^32。
#[allow(clippy::cast_possible_truncation, clippy::as_conversions)]
async fn load_board(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
    today: NaiveDate,
) -> Result<ReceiptBoard, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id,
               po_no,
               COALESCE(supplier_name, '') AS supplier_name,
               channel,
               request_title,
               status,
               (sent_day)::text AS sent_on,
               sent_at,
               responded_at,
               response_note,
               responded_by,
               operator_name
        FROM scm.po_health_supplier_receipts
        WHERE tenant_id = $1::uuid
        ORDER BY (status = 'pending') DESC, sent_at DESC
        LIMIT $2
        "#
    ))
    .bind(tenant)
    .bind(LIST_LIMIT)
    .fetch_all(&mut *txn)
    .await?;

    let relapsed_names: std::collections::BTreeSet<String> = load_scores(txn, tenant)
        .await?
        .into_iter()
        .filter(|s| s.score < WATCH_SCORE && s.actions_closed > 0)
        .map(|s| s.supplier_name)
        .collect();

    let mut out: Vec<ReceiptRow> = Vec::with_capacity(rows.len());
    let mut pending = 0u32;
    let mut responded = 0u32;
    let mut stale = 0u32;
    let mut hours_sum = 0.0f64;
    let mut hours_n = 0u32;

    for r in &rows {
        let status: String = r.try_get("status").unwrap_or_default();
        let sent: DateTime<Utc> = r.try_get("sent_at").unwrap_or_else(|_| Utc::now());
        let responded_at: Option<DateTime<Utc>> = r.try_get("responded_at").ok().flatten();
        let sent_day: NaiveDate = r
            .try_get::<String, _>("sent_on")
            .ok()
            .and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok())
            .unwrap_or(today);
        let wait = days_waiting(sent_day, today);
        let is_pending = status != "responded";
        let is_stale = is_pending && wait >= STALE_AFTER_DAYS;
        if is_pending {
            pending += 1;
            if is_stale {
                stale += 1;
            }
        } else {
            responded += 1;
        }
        let hours = responded_at.map(|a| first_response_hours(sent, a));
        if let Some(h) = hours {
            hours_sum += h;
            hours_n += 1;
        }
        let channel: String = r.try_get("channel").unwrap_or_else(|_| "followup".into());
        let supplier_name: String = r.try_get("supplier_name").unwrap_or_default();
        let supplier_relapsed = relapsed_names.contains(&supplier_name);
        out.push(ReceiptRow {
            id: r.try_get("id").unwrap_or_default(),
            po_no: r.try_get("po_no").unwrap_or_default(),
            supplier_name,
            channel_label: channel_label(&channel).to_string(),
            channel,
            request_title: r.try_get("request_title").unwrap_or_default(),
            responded_at: responded_at.map(|t| {
                (t + chrono::Duration::hours(8))
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            }),
            status,
            sent_on: sent_day.to_string(),
            sent_at: (sent + chrono::Duration::hours(8))
                .format("%Y-%m-%d %H:%M")
                .to_string(),
            days_waiting: wait,
            stale: is_stale,
            response_hours: hours,
            response_note: r.try_get("response_note").ok().flatten(),
            responded_by: r.try_get("responded_by").ok().flatten(),
            operator_name: r.try_get("operator_name").ok().flatten(),
            supplier_relapsed,
        });
    }

    let request_count = out.len() as u32;
    let rate = response_rate(responded, request_count);
    let avg = if hours_n > 0 {
        Some((hours_sum / f64::from(hours_n) * 10.0).round() / 10.0)
    } else {
        None
    };
    let severity = if stale > 0 {
        "alert"
    } else if request_count > 0 && rate < 60.0 {
        "watch"
    } else {
        "ok"
    };
    let hint = build_hint(request_count, pending, stale, rate, avg);

    Ok(ReceiptBoard {
        as_of: today.to_string(),
        request_count,
        pending_count: pending,
        responded_count: responded,
        stale_count: stale,
        response_rate: rate,
        avg_response_hours: avg,
        severity: severity.to_string(),
        hint,
        rows: out,
    })
}

fn build_hint(total: u32, pending: u32, stale: u32, rate: f64, avg: Option<f64>) -> String {
    if total == 0 {
        return "还没有对外发起记录，先给供应商发一条催办回执再来看响应。".to_string();
    }
    if stale > 0 {
        return format!(
            "{stale} 条回执超过 {STALE_AFTER_DAYS} 天没回，建议电话跟进并把结果写回回执。"
        );
    }
    if pending > 0 {
        return format!("{pending} 条待响应，响应率 {rate:.1}%，继续跟到有回音为止。");
    }
    match avg {
        Some(h) => format!("全部已响应，响应率 {rate:.1}%，平均首次响应 {h:.1} 小时。"),
        None => "全部已响应。".to_string(),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-supplier-receipts",
    operation_id = "scm_po_health_supplier_receipts_get",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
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
    let today = today_cst();
    let res = load_board(&mut **txn, tenant, today).await;
    match res {
        Ok(b) => {
            if let Some(t) = guard.take() {
                let _ = t.commit().await;
            }
            ApiResponse::success(b, "ok")
        }
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            ApiResponse::from(TopemsError::internal("读取供应商回执失败", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = SendPayload,
    path = "/purchase-orders/health-supplier-receipts/send",
    operation_id = "scm_po_health_supplier_receipts_send",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn send(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<SendPayload>,
) -> ApiResponse<ReceiptBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let po_no = payload.po_no.trim().to_string();
    if po_no.is_empty() {
        return ApiResponse::bad_request("请填写采购单号");
    }
    if po_no.chars().count() > 64 {
        return ApiResponse::bad_request("采购单号最多 64 字");
    }
    let title = payload.request_title.trim().to_string();
    if title.is_empty() {
        return ApiResponse::bad_request("请填写回执事由");
    }
    if title.chars().count() > 200 {
        return ApiResponse::bad_request("回执事由最多 200 字");
    }
    let channel = match payload.channel.as_deref().map(str::trim) {
        Some("reminder") => "reminder",
        Some("escalation") => "escalation",
        Some("followup") | Some("") | None => "followup",
        Some(_) => return ApiResponse::bad_request("回执渠道只能是 followup/reminder/escalation"),
    };
    let actor = match Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("登录用户不合法"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    // 供应商名没填就按单号从采购单反查供应商，查不到留空并由界面提示补填。
    let mut supplier = payload
        .supplier_name
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if supplier.is_none() {
        let q = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            SELECT COALESCE(s.name, '') AS supplier_name
            FROM scm.purchase_orders o
            LEFT JOIN scm.suppliers s ON s.id = o.supplier_id AND s.tenant_id = o.tenant_id
            WHERE o.tenant_id = $1::uuid AND o.po_no = $2
              AND o.deleted_at IS NULL
            LIMIT 1
            "#
        ))
        .bind(tenant)
        .bind(&po_no)
        .fetch_optional(&mut **txn)
        .await;
        match q {
            Ok(Some(r)) => {
                let name: String = r.try_get("supplier_name").unwrap_or_default();
                if !name.trim().is_empty() {
                    supplier = Some(name);
                }
            }
            Ok(None) => return ApiResponse::bad_request("采购单不存在，请核对单号"),
            Err(e) => {
                if let Some(t) = guard.take() {
                    let _ = t.rollback().await;
                }
                return ApiResponse::from(TopemsError::internal("反查供应商失败", e));
            }
        }
    }

    let today = today_cst();
    let ins = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.po_health_supplier_receipts
            (tenant_id, po_no, supplier_name, channel, request_title, sent_day,
             sent_at, status, created_by, operator_name)
        VALUES ($1::uuid, $2, $3, $4, $5, $6::date, now(), 'pending', $7::uuid, $8)
        "#
    ))
    .bind(tenant)
    .bind(&po_no)
    .bind(&supplier)
    .bind(channel)
    .bind(&title)
    .bind(today)
    .bind(actor)
    .bind(claims.username.as_str())
    .execute(&mut **txn)
    .await;

    if let Err(e) = ins {
        if let Some(t) = guard.take() {
            let _ = t.rollback().await;
        }
        return ApiResponse::from(TopemsError::internal("登记供应商回执失败", e));
    }

    match load_board(&mut **txn, tenant, today).await {
        Ok(b) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("供应商回执提交失败: {}", e);
                    return ApiResponse::from(TopemsError::internal("供应商回执提交失败", e));
                }
            }
            ApiResponse::success(b, "已发起回执")
        }
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            ApiResponse::from(TopemsError::internal("读取供应商回执失败", e))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = AckPayload,
    path = "/purchase-orders/health-supplier-receipts/ack",
    operation_id = "scm_po_health_supplier_receipts_ack",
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
) -> ApiResponse<ReceiptBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let id = match Uuid::parse_str(payload.id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("回执 ID 不合法"),
    };
    let note = payload
        .note
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let by = payload
        .responded_by
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| claims.username.clone());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let upd = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.po_health_supplier_receipts
        SET status = 'responded',
            responded_at = now(),
            response_note = $3,
            responded_by = $4,
            updated_at = now()
        WHERE tenant_id = $1::uuid AND id = $2::uuid AND status = 'pending'
        "#
    ))
    .bind(tenant)
    .bind(id)
    .bind(&note)
    .bind(&by)
    .execute(&mut **txn)
    .await;

    if let Err(e) = upd {
        if let Some(t) = guard.take() {
            let _ = t.rollback().await;
        }
        return ApiResponse::from(TopemsError::internal("更新回执失败", e));
    }

    let today = today_cst();
    match load_board(&mut **txn, tenant, today).await {
        Ok(b) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("供应商回执确认提交失败: {}", e);
                    return ApiResponse::from(TopemsError::internal("供应商回执确认提交失败", e));
                }
            }
            ApiResponse::success(b, "已登记响应")
        }
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            ApiResponse::from(TopemsError::internal("读取供应商回执失败", e))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waiting_days_guard() {
        let sent = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        assert_eq!(days_waiting(sent, today), 4);
        assert_eq!(days_waiting(today, sent), 0);
    }

    #[test]
    fn rate_rounds_one_decimal() {
        assert_eq!(response_rate(1, 3), 33.3);
        assert_eq!(response_rate(3, 3), 100.0);
        assert_eq!(response_rate(0, 0), 0.0);
    }

    #[test]
    fn hours_guard_and_round() {
        let sent = Utc::now();
        let later = sent + chrono::Duration::minutes(95);
        assert_eq!(first_response_hours(sent, later), 1.6);
        assert_eq!(first_response_hours(later, sent), 0.0);
    }

    #[test]
    fn channel_label_fallback() {
        assert_eq!(channel_label("reminder"), "提醒");
        assert_eq!(channel_label("whatever"), "催办");
    }
}
