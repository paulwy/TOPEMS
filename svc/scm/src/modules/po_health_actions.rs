//! 体检整改跟踪（T171）。
//!
//! T166 / T170 解决了「发现问题」，但没解决「问题归谁」。检出 18 张单有问题以后，
//! 谁在跟、跟到哪一步、承诺哪天关，全在群聊和一张手工表里；
//! 下一轮体检还是同一批单报同样的命中项，没人认账。
//!
//! 本模块把当前体检结果与 `scm.po_health_actions` 里的处置记录合到一张表：
//! 每张问题单给出处置状态（待处置 / 已通知 / 已闭环）、责任人、承诺日期、
//! 是否逾期未闭环，并在顶部给出闭环率。
//!
//! 口径：
//! - 体检结果直接复用 `po_health_check::collect`，不另算一套，避免看板与跟踪表对不上；
//! - 处置记录以 `po_no` 为键，删单重建后单号仍能对上；
//! - 逾期 = 有承诺日期、已过日期、且状态不是已闭环；
//! - 命中项在登记时快照进 actions.flags，用于日后对比「同一类问题是不是又犯了」。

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
use crate::shared::cast::{count_i64, ratio_i64};
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/health-actions", get(board))
        .route("/purchase-orders/health-actions", post(save))
}

/// 处置状态只允许这三档，前端下拉同口径。
#[must_use]
pub fn normalize_status(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "open" => Some("open"),
        "notified" => Some("notified"),
        "closed" => Some("closed"),
        _ => None,
    }
}

/// 状态中文标签，导出与提示共用。
#[must_use]
pub fn status_label(status: &str) -> &'static str {
    match status {
        "notified" => "已通知",
        "closed" => "已闭环",
        _ => "待处置",
    }
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    /// 只看未闭环（open / notified）。
    pub unfinished: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionRow {
    pub po_no: String,
    pub supplier_name: Option<String>,
    pub total_amount: f64,
    pub risk_score: i64,
    pub risk: String,
    pub flags: Vec<String>,
    pub flag_labels: Vec<String>,
    pub status: String,
    pub status_label: String,
    pub owner_name: Option<String>,
    pub due_date: Option<String>,
    pub note: Option<String>,
    pub overdue: bool,
    pub days_to_due: Option<i64>,
    /// 已催办次数（T172 留痕）。
    pub remind_count: i64,
    /// 最近一次催办时间（北京时间，精确到分）。
    pub last_reminded_at: Option<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionBoard {
    pub rows: Vec<ActionRow>,
    pub total_orders: i64,
    pub open: i64,
    pub notified: i64,
    pub closed: i64,
    pub overdue: i64,
    pub closure_rate: f64,
    pub high_unclosed: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-actions",
    operation_id = "scm_purchase_orders_health_actions",
    params(("unfinished" = Option<bool>, Query, description = "只看未闭环")),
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
) -> ApiResponse<ActionBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let unfinished_only = q.unfinished.unwrap_or(false);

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
               to_char(due_date, 'YYYY-MM-DD') AS due_date,
               (due_date IS NOT NULL AND due_date < CURRENT_DATE) AS overdue_flag,
               (due_date IS NOT NULL)::int AS has_due,
               (CURRENT_DATE - due_date)::int AS days_past,
               note,
               flags
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
        LIMIT 2000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    // 催办次数一起取，同一个 txn 里查完再提交（跨 txn 会拿到过期快照）。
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

    let action_rows = match action_rows {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询体检处置记录失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询体检处置记录失败", e));
        }
    };

    let mut actions: HashMap<String, (String, Option<String>, Option<String>, Option<String>)> =
        HashMap::new();
    for r in &action_rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let status: String = r.try_get("status").unwrap_or_else(|_| "open".to_string());
        let owner: Option<String> = r.try_get("owner_name").ok();
        let due: Option<String> = r.try_get("due_date").ok();
        let note: Option<String> = r.try_get("note").ok();
        actions.insert(po_no, (status, owner, due, note));
    }

    let remind_rows = match remind_rows {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询催办记录失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询催办记录失败", e));
        }
    };
    let mut reminded: HashMap<String, (i64, Option<String>)> = HashMap::new();
    for r in &remind_rows {
        let po_no: String = r.try_get("po_no").unwrap_or_default();
        let cnt: i64 = r.try_get("cnt").unwrap_or(0);
        reminded.insert(po_no, (cnt, r.try_get("last_at").ok()));
    }

    let today = chrono::Local::now().date_naive();
    let mut rows: Vec<ActionRow> = Vec::with_capacity(health.rows.len());
    let mut open = 0_i64;
    let mut notified = 0_i64;
    let mut closed = 0_i64;
    let mut overdue = 0_i64;
    let mut high_unclosed = 0_i64;

    for h in &health.rows {
        let (status, owner, due, note) = actions
            .get(&h.po_no)
            .cloned()
            .unwrap_or_else(|| ("open".to_string(), None, None, None));

        let days_to_due = due.as_deref().and_then(|d| {
            chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d")
                .ok()
                .map(|dt| (dt - today).num_days())
        });
        let is_overdue = status != "closed" && days_to_due.map(|d| d < 0).unwrap_or(false);

        match status.as_str() {
            "notified" => notified += 1,
            "closed" => closed += 1,
            _ => open += 1,
        }
        if is_overdue {
            overdue += 1;
        }
        if status != "closed" && h.risk == "high" {
            high_unclosed += 1;
        }

        let hint = if status == "closed" {
            format!(
                "已闭环{}",
                owner
                    .as_deref()
                    .map(|o| format!("（{o}）"))
                    .unwrap_or_default()
            )
        } else if is_overdue {
            format!(
                "承诺 {} 关闭，已逾期 {} 天",
                due.clone().unwrap_or_default(),
                days_to_due.map(|d| -d).unwrap_or(0)
            )
        } else if let Some(d) = days_to_due {
            format!(
                "承诺 {} 关闭，还剩 {} 天",
                due.clone().unwrap_or_default(),
                d
            )
        } else {
            format!("{}，未约定关闭日期", status_label(&status))
        };

        let (remind_count, last_reminded_at) = reminded.get(&h.po_no).cloned().unwrap_or((0, None));
        rows.push(ActionRow {
            po_no: h.po_no.clone(),
            supplier_name: h.supplier_name.clone(),
            total_amount: h.total_amount,
            risk_score: h.score,
            risk: h.risk.clone(),
            flags: h.flags.clone(),
            flag_labels: h.flag_labels.clone(),
            status: status.clone(),
            status_label: status_label(&status).to_string(),
            owner_name: owner,
            due_date: due,
            note,
            overdue: is_overdue,
            days_to_due,
            remind_count,
            last_reminded_at,
            hint,
        });
    }

    // 汇总永远按全量算，否则勾「未闭环」后问题单数会跟着变，闭环率也就没意义了。
    let total_orders = count_i64(rows.len());
    let closure_rate = if total_orders > 0 {
        ratio_i64(closed) / ratio_i64(total_orders) * 100.0
    } else {
        0.0
    };

    if unfinished_only {
        rows.retain(|r| r.status != "closed");
    }

    // 未闭环优先，其次逾期，再按风险分与金额排。
    rows.sort_by(|a, b| {
        let rank = |r: &ActionRow| {
            let s = if r.status == "closed" { 2 } else { 0 };
            s + i64::from(r.overdue)
        };
        rank(a)
            .cmp(&rank(b))
            .then(b.risk_score.cmp(&a.risk_score))
            .then(
                b.total_amount
                    .partial_cmp(&a.total_amount)
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
    });

    let hint = format!(
        "{} 张问题单：待处置 {}、已通知 {}、已闭环 {}（闭环率 {:.1}%）；逾期未闭环 {}，高危未闭环 {}",
        total_orders, open, notified, closed, closure_rate, overdue, high_unclosed
    );

    ApiResponse::success(
        ActionBoard {
            total_orders,
            open,
            notified,
            closed,
            overdue,
            closure_rate,
            high_unclosed,
            hint,
            rows,
        },
        "ok",
    )
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SaveRequest {
    pub po_no: String,
    pub status: String,
    pub owner_name: Option<String>,
    pub due_date: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResult {
    pub po_no: String,
    pub status: String,
    pub status_label: String,
    pub updated: bool,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = SaveRequest,
    path = "/purchase-orders/health-actions",
    operation_id = "scm_purchase_orders_health_action_save",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数不合法"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn save(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<SaveRequest>,
) -> ApiResponse<SaveResult> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let po_no = req.po_no.trim().to_string();
    if po_no.is_empty() || po_no.len() > 64 {
        return ApiResponse::bad_request("单号不合法");
    }
    let Some(status) = normalize_status(&req.status) else {
        return ApiResponse::bad_request("处置状态只支持 open/notified/closed");
    };
    if let Some(d) = req.due_date.as_deref().filter(|d| !d.is_empty()) {
        if chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_err() {
            return ApiResponse::bad_request("承诺日期格式应为 YYYY-MM-DD");
        }
    }

    let due_date = req
        .due_date
        .as_deref()
        .filter(|d| !d.is_empty())
        .map(str::to_string);
    let owner_name = req
        .owner_name
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let note = req
        .note
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let changed_by = Uuid::parse_str(&claims.sub).ok();

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    // 处置记录跟着当前体检结果走：顺手把命中项和供应商快照进去，
    // 免得三个月后没人记得当初是哪几项问题。
    let health = match collect(&mut *txn, tenant, false).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("登记处置时查询体检结果失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询体检结果失败", e));
        }
    };
    let target = health.rows.iter().find(|r| r.po_no == po_no);
    let (order_id, supplier_name, score, flags) = match target {
        Some(h) => (
            Uuid::parse_str(&h.order_id).ok(),
            h.supplier_name.clone(),
            h.score,
            h.flags.join("|"),
        ),
        None => (None, None, 0_i64, String::new()),
    };

    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id
        FROM scm.po_health_actions
        WHERE tenant_id = $1::uuid AND po_no = $2 AND deleted_at IS NULL
        LIMIT 1
        "#
    ))
    .bind(tenant)
    .bind(&po_no)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询处置记录失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询处置记录失败", e));
        }
    };

    // 先记下是不是更新，下面 match 会把 existing 移走。
    let is_update = existing.is_some();

    let result = if let Some(row) = existing {
        let id: String = row.try_get("id").unwrap_or_default();
        sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            UPDATE scm.po_health_actions
               SET status = $3,
                   owner_name = COALESCE($4, owner_name),
                   due_date = COALESCE($5::date, due_date),
                   note = COALESCE($6, note),
                   risk_score = $7,
                   flags = COALESCE(NULLIF($8, ''), flags),
                   supplier_name = COALESCE($9, supplier_name),
                   order_id = COALESCE($10::uuid, order_id),
                   updated_by = $11::uuid,
                   updated_at = now()
             WHERE id = $12::uuid AND tenant_id = $1::uuid AND deleted_at IS NULL
            "#
        ))
        .bind(tenant)
        .bind(&po_no)
        .bind(status)
        .bind(&owner_name)
        .bind(&due_date)
        .bind(&note)
        .bind(score)
        .bind(&flags)
        .bind(&supplier_name)
        .bind(order_id.map(|u| u.to_string()))
        .bind(changed_by.map(|u| u.to_string()))
        .bind(&id)
        .execute(&mut **txn)
        .await
    } else {
        sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.po_health_actions
                (tenant_id, po_no, order_id, supplier_name, risk_score, flags,
                 status, owner_name, due_date, note, created_by, updated_by)
            VALUES ($1::uuid, $2, $3::uuid, $4, $5, $6, $7, $8, $9::date, $10, $11::uuid, $11::uuid)
            "#
        ))
        .bind(tenant)
        .bind(&po_no)
        .bind(order_id.map(|u| u.to_string()))
        .bind(&supplier_name)
        .bind(score)
        .bind(&flags)
        .bind(status)
        .bind(&owner_name)
        .bind(&due_date)
        .bind(&note)
        .bind(changed_by.map(|u| u.to_string()))
        .execute(&mut **txn)
        .await
    };

    let updated = is_update;
    let outcome = result;

    if let Err(e) = outcome {
        tracing::error!("保存处置记录失败: {}", e);
        return ApiResponse::from(TopemsError::internal("保存处置记录失败", e));
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("保存处置记录提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("保存处置记录提交失败", e));
        }
    }

    ApiResponse::success(
        SaveResult {
            po_no,
            status: status.to_string(),
            status_label: status_label(status).to_string(),
            updated,
        },
        status_label(status),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_whitelist_is_closed() {
        assert_eq!(normalize_status("open"), Some("open"));
        assert_eq!(normalize_status(" closed "), Some("closed"));
        assert_eq!(normalize_status("done"), None);
        assert_eq!(normalize_status(""), None);
    }

    #[test]
    fn status_labels_are_chinese() {
        assert_eq!(status_label("open"), "待处置");
        assert_eq!(status_label("notified"), "已通知");
        assert_eq!(status_label("closed"), "已闭环");
    }
}
