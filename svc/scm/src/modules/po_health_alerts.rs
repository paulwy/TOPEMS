//! 整改通知订阅（T188）。
//!
//! T171–T187 把整改链路铺满了，但所有信息都得主动点开看：主管不开弹窗就
//! 不知道今天又超期了几张、有没有人申请改期。这一步做订阅：按事件类型勾选，
//! 打开就只看到自己关心的那几类，未读用「上次标记已读时间」算。

use axum::{
    extract::{Extension, Json, State},
    routing::{get, post},
    Router,
};
use chrono::{DateTime, Utc};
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
        .route("/purchase-orders/health-alerts", get(alerts))
        .route(
            "/purchase-orders/health-alerts/subscription",
            get(get_prefs).put(save_prefs),
        )
        .route("/purchase-orders/health-alerts/ack", post(ack))
}

/// 支持的订阅类型，顺序即展示顺序。
pub const KINDS: [&str; 4] = [
    "overdue_action",
    "pending_escalation",
    "overdue_receipt",
    "pending_due_request",
];

#[must_use]
pub fn kind_label(kind: &str) -> &'static str {
    match kind {
        "overdue_action" => "超期未闭环",
        "pending_escalation" => "升级待确认",
        "overdue_receipt" => "催办超时未回执",
        "pending_due_request" => "改期待审批",
        _ => "其他",
    }
}

/// 把前端传来的类型收敛到已知集合，顺序固定，未知值丢弃。
#[must_use]
pub fn normalize_kinds(input: &[String]) -> Vec<String> {
    KINDS
        .iter()
        .filter(|k| input.iter().any(|v| v == *k))
        .map(|k| (*k).to_string())
        .collect()
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlertItem {
    pub kind: String,
    pub kind_label: String,
    pub title: String,
    pub detail: String,
    pub at: String,
    pub unread: bool,
    /// 跳转用的业务键：PO 号或批次号。
    pub ref_key: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AlertCenter {
    pub kinds: Vec<String>,
    pub items: Vec<AlertItem>,
    pub unread: i64,
    pub hint: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub kinds: Vec<String>,
    pub available: Vec<String>,
    pub hint: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SavePayload {
    pub kinds: Vec<String>,
}

fn label_of(kind: &str) -> String {
    kind_label(kind).to_string()
}

async fn load_prefs(
    txn: &mut sqlx::PgConnection,
    tenant: uuid::Uuid,
    user: uuid::Uuid,
) -> Result<(Vec<String>, DateTime<Utc>), sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT kinds, last_ack_at
        FROM scm.po_health_alert_prefs
        WHERE tenant_id = $1::uuid AND user_id = $2::uuid
        "#
    ))
    .bind(tenant)
    .bind(user)
    .fetch_optional(&mut *txn)
    .await?;

    match row {
        Some(r) => {
            let kinds: Option<Vec<String>> = r.try_get("kinds").ok();
            let last: Option<DateTime<Utc>> = r.try_get("last_ack_at").ok();
            Ok((
                normalize_kinds(&kinds.unwrap_or_default()),
                last.unwrap_or_else(|| Utc::now() - chrono::Duration::days(30)),
            ))
        }
        None => Ok((
            KINDS.iter().map(|k| (*k).to_string()).collect(),
            Utc::now() - chrono::Duration::days(30),
        )),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-alerts",
    operation_id = "scm_po_health_alerts_list",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn alerts(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<AlertCenter> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let user = match uuid::Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("登录用户不合法"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let (kinds, last_ack) = match load_prefs(&mut **txn, tenant, user).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("整改订阅读取失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改订阅读取失败", e));
        }
    };

    let sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT 'overdue_action' AS kind, po_no AS ref_key,
               '超期未闭环' AS label,
               format('%s 承诺日 %s，责任人 %s', po_no, to_char(due_date, 'MM-DD'),
                      COALESCE(owner_name, '未指派')) AS detail,
               (due_date::timestamp AT TIME ZONE 'Asia/Shanghai') AS at
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND status <> 'closed'
          AND due_date IS NOT NULL
          AND due_date < (CURRENT_TIMESTAMP AT TIME ZONE 'Asia/Shanghai')::date
        UNION ALL
        SELECT 'pending_escalation', po_no, '升级待确认',
               format('%s 已升级到 %s，%s 还没人认领', po_no, escalate_to, to_char(created_at AT TIME ZONE 'Asia/Shanghai', 'MM-DD HH24:MI')),
               created_at
        FROM scm.po_health_escalation_notices
        WHERE tenant_id = $1::uuid AND status = 'sent'
        UNION ALL
        SELECT 'overdue_receipt', b.batch_no::text, '催办超时未回执',
               format('批次 %s（%s 张）超过 24 小时没人确认', substring(b.batch_no::text, 1, 8), b.po_count),
               b.sent_at
        FROM (
            SELECT batch_no, MIN(created_at) AS sent_at, COUNT(*)::integer AS po_count
            FROM scm.po_health_reminders
            WHERE tenant_id = $1::uuid
            GROUP BY batch_no
        ) b
        LEFT JOIN scm.po_health_reminder_receipts r
               ON r.tenant_id = $1::uuid AND r.batch_no = b.batch_no
        WHERE r.acked_at IS NULL
          AND b.sent_at < CURRENT_TIMESTAMP - INTERVAL '24 hours'
        UNION ALL
        SELECT 'pending_due_request', po_no, '改期待审批',
               format('%s 申请延到 %s，等主管批准', po_no, to_char(new_due, 'MM-DD')),
               created_at
        FROM scm.po_health_due_requests
        WHERE tenant_id = $1::uuid AND status = 'pending'
        ORDER BY at DESC
        "#
    ))
    .bind(tenant);

    let rows = match sql.fetch_all(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("整改通知汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改通知汇总失败", e));
        }
    };

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let mut items = Vec::new();
    let mut unread = 0_i64;
    for row in &rows {
        let kind: String = row.try_get("kind").unwrap_or_default();
        if !kinds.iter().any(|k| k == &kind) {
            continue;
        }
        let at: Option<DateTime<Utc>> = row.try_get("at").ok();
        let at_str = at
            .map(|v| {
                v.with_timezone(&chrono::FixedOffset::east_opt(8 * 3600).unwrap())
                    .format("%m-%d %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        let is_unread = at.is_some_and(|v| v > last_ack);
        if is_unread {
            unread += 1;
        }
        items.push(AlertItem {
            kind_label: label_of(&kind),
            kind,
            title: row.try_get("label").unwrap_or_default(),
            detail: row.try_get("detail").unwrap_or_default(),
            at: at_str,
            unread: is_unread,
            ref_key: row.try_get("ref_key").unwrap_or_default(),
        });
    }

    let hint = if kinds.is_empty() {
        "还没有订阅任何事件，去「订阅设置」勾选".to_string()
    } else if items.is_empty() {
        "订阅的事件都还干净，没有待处理".to_string()
    } else if unread > 0 {
        format!(
            "{} 条待关注，其中 {unread} 条是上次查看后新增的",
            items.len()
        )
    } else {
        format!("{} 条待关注，都是你看过的", items.len())
    };

    ApiResponse::success(
        AlertCenter {
            kinds,
            items,
            unread,
            hint,
        },
        "ok",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-alerts/subscription",
    operation_id = "scm_po_health_alerts_subscription_get",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn get_prefs(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<Subscription> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let user = match uuid::Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("登录用户不合法"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let (kinds, _) = match load_prefs(&mut **txn, tenant, user).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("整改订阅读取失败", e));
        }
    };
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    ApiResponse::success(
        Subscription {
            kinds,
            available: KINDS.iter().map(|k| (*k).to_string()).collect(),
            hint: "勾选后只在这些事件出现时提醒".to_string(),
        },
        "ok",
    )
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = SavePayload,
    path = "/purchase-orders/health-alerts/subscription",
    operation_id = "scm_po_health_alerts_subscription_put",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub(crate) async fn save_prefs(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(payload): Json<SavePayload>,
) -> ApiResponse<Subscription> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let user = match uuid::Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("登录用户不合法"),
    };
    let kinds = normalize_kinds(&payload.kinds);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.po_health_alert_prefs (tenant_id, user_id, kinds, updated_at)
        VALUES ($1::uuid, $2::uuid, $3::text[], now())
        ON CONFLICT (tenant_id, user_id) DO UPDATE SET
            kinds = EXCLUDED.kinds,
            updated_at = now()
        "#
    ))
    .bind(tenant)
    .bind(user)
    .bind(&kinds);

    if let Err(e) = sql.execute(&mut **txn).await {
        if let Some(t) = guard.take() {
            let _ = t.rollback().await;
        }
        tracing::error!("整改订阅写入失败: {}", e);
        return ApiResponse::from(TopemsError::internal("整改订阅写入失败", e));
    }
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("整改订阅保存提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改订阅保存失败", e));
        }
    }

    ApiResponse::success(
        Subscription {
            kinds,
            available: KINDS.iter().map(|k| (*k).to_string()).collect(),
            hint: "已更新订阅".to_string(),
        },
        "订阅已保存",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/health-alerts/ack",
    operation_id = "scm_po_health_alerts_ack",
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
) -> ApiResponse<Subscription> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let user = match uuid::Uuid::parse_str(claims.sub.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("登录用户不合法"),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let (kinds, _) = match load_prefs(&mut **txn, tenant, user).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            return ApiResponse::from(TopemsError::internal("整改订阅读取失败", e));
        }
    };
    let sql = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.po_health_alert_prefs (tenant_id, user_id, kinds, last_ack_at, updated_at)
        VALUES ($1::uuid, $2::uuid, $3::text[], now(), now())
        ON CONFLICT (tenant_id, user_id) DO UPDATE SET
            last_ack_at = now(),
            updated_at = now()
        "#
    ))
    .bind(tenant)
    .bind(user)
    .bind(&kinds);
    if let Err(e) = sql.execute(&mut **txn).await {
        if let Some(t) = guard.take() {
            let _ = t.rollback().await;
        }
        return ApiResponse::from(TopemsError::internal("标记已读失败", e));
    }
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("整改订阅已读标记提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("整改订阅已读标记失败", e));
        }
    }

    ApiResponse::success(
        Subscription {
            kinds,
            available: KINDS.iter().map(|k| (*k).to_string()).collect(),
            hint: "已全部标记为已读".to_string(),
        },
        "已标记已读",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_are_normalized_in_fixed_order() {
        let input = vec![
            "pending_due_request".to_string(),
            "unknown".to_string(),
            "overdue_action".to_string(),
        ];
        assert_eq!(
            normalize_kinds(&input),
            vec![
                "overdue_action".to_string(),
                "pending_due_request".to_string()
            ]
        );
        assert!(normalize_kinds(&[]).is_empty());
    }

    #[test]
    fn labels_cover_each_kind() {
        assert_eq!(kind_label("overdue_action"), "超期未闭环");
        assert_eq!(kind_label("pending_escalation"), "升级待确认");
        assert_eq!(kind_label("overdue_receipt"), "催办超时未回执");
        assert_eq!(kind_label("pending_due_request"), "改期待审批");
        assert_eq!(kind_label("x"), "其他");
    }
}
