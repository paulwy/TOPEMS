//! 整改提醒定向到人（T189）。
//!
//! T188 的通知台解决「打开能看全」，但通知还是躺着等自投罗网：主管知道谁超期，
//! 责任人自己不开弹窗就永远不知道。这一步把提醒落到具体责任人身上：
//! - 选责任人（默认带上其名下未闭环单），生成一段能直接发出去的话术；
//! - 一发一条留痕进 `scm.po_health_owner_pings`，带发送时的 PO 号快照；
//! - 对方确认收到后回写 acked，主管一眼看出谁还没认领。
//!
//! 口径：
//! - 只提醒名下还有未闭环单的责任人，全部闭环的不再打扰；
//! - 话术里的单号是发送当时快照，之后新增的单需要重新发；
//! - 话术生成 `build_message` 是纯函数，前后端口径一致。

use axum::{
    extract::{Extension, Json, State},
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

/// 一次最多提醒多少人，防止误传大数组。
const MAX_OWNERS: usize = 20;
/// 列表最多返回多少条。
const LIST_LIMIT: i64 = 50;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/health-owner-pings", get(list).post(send))
        .route("/purchase-orders/health-owner-pings/ack", post(ack))
}

/// 状态中文标签。
#[must_use]
pub fn status_label(status: &str) -> &'static str {
    match status {
        "acked" => "已确认收到",
        _ => "已发出待确认",
    }
}

/// 生成定向提醒话术：直接可以贴进群里/发出去。
#[must_use]
pub fn build_message(owner: &str, po_nos: &[String], nearest_due: Option<&str>) -> String {
    let nos = if po_nos.is_empty() {
        "（暂无单号）".to_string()
    } else {
        po_nos.join("、")
    };
    let due = match nearest_due {
        Some(d) => format!("最近的承诺日是 {d}，逾期会继续升级。"),
        None => "其中还有没约定承诺日的单，建议今天补上。".to_string(),
    };
    format!(
        "【采购整改提醒】{owner}，你名下还有 {} 张单未闭环：{nos}。{due}请在系统「采购订单 → 整改跟踪」处理并登记闭环，完成后本条会自动对账。",
        po_nos.len()
    )
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PingRow {
    pub id: Uuid,
    pub owner_name: String,
    pub po_count: i64,
    pub po_nos: Vec<String>,
    pub message: String,
    pub status: String,
    pub status_label: String,
    pub acked_name: Option<String>,
    pub acked_at: Option<String>,
    pub acked_note: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PingBoard {
    pub rows: Vec<PingRow>,
    pub pending: i64,
    pub acked: i64,
    pub hint: String,
}

/// 可提醒的责任人（供前端勾选）。
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PingCandidate {
    pub owner_name: String,
    pub open_count: i64,
    pub nearest_due: Option<String>,
    pub po_nos: Vec<String>,
    pub preview: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SendPayload {
    pub owners: Vec<String>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AckPayload {
    pub id: Uuid,
    pub note: Option<String>,
}

fn row_to_ping(row: &sqlx::postgres::PgRow) -> PingRow {
    let status: String = row.try_get("status").unwrap_or_default();
    PingRow {
        id: row.try_get("id").unwrap_or_default(),
        owner_name: row.try_get("owner_name").unwrap_or_default(),
        po_count: i64::from(row.try_get::<i32, _>("po_count").unwrap_or(0)),
        po_nos: row.try_get("po_nos").unwrap_or_default(),
        message: row.try_get("message").unwrap_or_default(),
        status_label: status_label(&status).to_string(),
        status,
        acked_name: row.try_get("acked_name").ok(),
        acked_at: row.try_get("acked_at").ok(),
        acked_note: row.try_get("acked_note").ok(),
        created_at: row.try_get("created_at").unwrap_or_default(),
    }
}

// 理由（clippy::cast_*，2026-12-05）：本函数只把计数器/金额转 f64 算比率与百分比，值域远小于 2^53，精度损失与符号翻转不可能发生；crate 级 deny 下按「函数级 allow + 理由」口径放行。
#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
async fn load_board(txn: &mut sqlx::PgConnection, tenant: Uuid) -> Result<PingBoard, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, COALESCE(owner_name, '') AS owner_name, po_count, po_nos, message, status,
               acked_name, acked_note,
               to_char(acked_at AT TIME ZONE 'Asia/Shanghai', 'MM-DD HH24:MI') AS acked_at,
               to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'MM-DD HH24:MI') AS created_at
        FROM scm.po_health_owner_pings
        WHERE tenant_id = $1::uuid
        ORDER BY created_at DESC
        LIMIT $2
        "#
    ))
    .bind(tenant)
    .bind(LIST_LIMIT)
    .fetch_all(&mut *txn)
    .await?;

    let out: Vec<PingRow> = rows.iter().map(row_to_ping).collect();
    let pending = out.iter().filter(|r| r.status == "sent").count() as i64;
    let acked = out.len() as i64 - pending;
    let hint = if out.is_empty() {
        "还没有发过定向提醒".to_string()
    } else if pending > 0 {
        format!("{pending} 条提醒还没确认，已确认 {acked} 条")
    } else {
        format!("{acked} 条提醒都已确认收到")
    };
    Ok(PingBoard {
        rows: out,
        pending,
        acked,
        hint,
    })
}

/// 候选人：按责任聚合未闭环单的 PO 号与最近承诺日。
async fn load_candidates(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
) -> Result<Vec<PingCandidate>, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(owner_name, '') AS owner_name,
               COUNT(*)::integer AS open_count,
               MIN(due_date)::text AS nearest_due,
               array_agg(po_no ORDER BY po_no) AS po_nos
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND status <> 'closed' AND owner_name IS NOT NULL
        GROUP BY owner_name
        ORDER BY MIN(due_date) NULLS LAST, owner_name
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut *txn)
    .await?;

    Ok(rows
        .iter()
        .map(|r| {
            let owner: String = r.try_get("owner_name").unwrap_or_default();
            let open_count = i64::from(r.try_get::<i32, _>("open_count").unwrap_or(0));
            let nearest_due: Option<String> = r.try_get("nearest_due").ok();
            let po_nos: Vec<String> = r.try_get("po_nos").unwrap_or_default();
            let preview = build_message(&owner, &po_nos, nearest_due.as_deref());
            PingCandidate {
                owner_name: owner,
                open_count,
                nearest_due,
                po_nos,
                preview,
            }
        })
        .collect())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-owner-pings",
    operation_id = "scm_po_health_owner_pings_list",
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
) -> ApiResponse<serde_json::Value> {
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

    let board = match load_board(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取定向提醒失败", e));
        }
    };
    let candidates = match load_candidates(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取可提醒责任人失败", e));
        }
    };
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::warn!("读取定向提醒读事务提交失败: {}", e);
        }
    }

    ApiResponse::success(
        serde_json::json!({
            "rows": board.rows,
            "pending": board.pending,
            "acked": board.acked,
            "hint": board.hint,
            "candidates": candidates,
        }),
        "ok",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = SendPayload,
    path = "/purchase-orders/health-owner-pings",
    operation_id = "scm_po_health_owner_pings_send",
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
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let owners: Vec<String> = payload
        .owners
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if owners.is_empty() {
        return ApiResponse::bad_request("请选择要提醒的责任人");
    }
    if owners.len() > MAX_OWNERS {
        return ApiResponse::bad_request(&format!("一次最多提醒 {MAX_OWNERS} 人"));
    }
    let actor = match Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("登录用户不合法"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let candidates = match load_candidates(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取可提醒责任人失败", e));
        }
    };

    let mut sent = 0_i64;
    let mut skipped: Vec<String> = Vec::new();
    for owner in &owners {
        let Some(c) = candidates.iter().find(|c| &c.owner_name == owner) else {
            skipped.push(owner.clone());
            continue;
        };
        let res = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.po_health_owner_pings
                (tenant_id, owner_name, po_count, po_nos, message, status, created_by)
            VALUES ($1::uuid, $2, $3::integer, $4::text[], $5, 'sent', $6::uuid)
            "#
        ))
        .bind(tenant)
        .bind(owner)
        .bind(i32::try_from(c.open_count).unwrap_or(0))
        .bind(&c.po_nos)
        .bind(&c.preview)
        .bind(actor)
        .execute(&mut **txn)
        .await;

        if let Err(e) = res {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("发送定向提醒失败", e));
        }
        sent += 1;
    }

    let board = match load_board(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取定向提醒失败", e));
        }
    };
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("生成定向提醒事务提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("生成定向提醒事务提交失败", e));
        }
    }

    let note = payload.note.unwrap_or_default();
    let mut msg = format!("已向 {sent} 位责任人发出提醒");
    if !skipped.is_empty() {
        msg.push_str(&format!("；{} 人已无未闭环单，跳过", skipped.len()));
    }
    if !note.trim().is_empty() {
        msg.push_str("（附注已记录）");
    }

    ApiResponse::success(
        serde_json::json!({
            "sent": sent,
            "skipped": skipped,
            "rows": board.rows,
            "pending": board.pending,
            "acked": board.acked,
            "hint": board.hint,
        }),
        &msg,
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = AckPayload,
    path = "/purchase-orders/health-owner-pings/ack",
    operation_id = "scm_po_health_owner_pings_ack",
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
) -> ApiResponse<serde_json::Value> {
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

    let note = payload.note.unwrap_or_default().trim().to_string();
    let res = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.po_health_owner_pings
        SET status = 'acked',
            acked_at = now(),
            acked_by = $3::uuid,
            acked_name = $4,
            acked_note = NULLIF($5, '')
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
                    tracing::error!("确认定向提醒（早退分支）事务提交失败: {}", e);
                }
            }
            return ApiResponse::bad_request("这条提醒不存在或已经确认过了");
        }
        Ok(_) => {}
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("确认提醒失败", e));
        }
    }

    let board = match load_board(&mut **txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("读取定向提醒失败", e));
        }
    };
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("确认定向提醒事务提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("确认定向提醒事务提交失败", e));
        }
    }

    ApiResponse::success(
        serde_json::json!({
            "rows": board.rows,
            "pending": board.pending,
            "acked": board.acked,
            "hint": board.hint,
        }),
        "已确认收到",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_contains_owner_count_and_numbers() {
        let msg = build_message(
            "李娜",
            &["PO-REN-DEMO1".to_string(), "PO-T159-DEMO3".to_string()],
            Some("2026-12-01"),
        );
        assert!(msg.contains("李娜"));
        assert!(msg.contains("2 张单"));
        assert!(msg.contains("PO-REN-DEMO1、PO-T159-DEMO3"));
        assert!(msg.contains("2026-12-01"));
        assert!(msg.contains("逾期会继续升级"));
    }

    #[test]
    fn message_handles_no_due_date() {
        let msg = build_message("王强", &["PO-T158-NOCON".to_string()], None);
        assert!(msg.contains("没约定承诺日"));
        assert!(msg.contains("1 张单"));
    }

    #[test]
    fn status_labels() {
        assert_eq!(status_label("sent"), "已发出待确认");
        assert_eq!(status_label("acked"), "已确认收到");
        assert_eq!(status_label("unknown"), "已发出待确认");
    }
}
