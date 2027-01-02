//! 合同额度守卫（T133）
//!
//! T132 让人把合同外的单挂回合同，但挂上去之后没人看额度：合同额 10 万、挂了 12 万
//! 的单也照样挂，台账上「执行率 120%」没人拦。合同到期同样没人管。
//!
//! - `GET  /purchase-contracts/quota-board`          每份已批准合同的额度占用与风险
//! - `GET  /purchase-contracts/{id}/attached-orders` 这份合同下挂了哪些单
//! - `POST /purchase-orders/detach-contract`         挂错了摘下来（已完成/已关闭的不许摘）
//!
//! 超额不阻止挂单（业务上确实会有先执行后补合同），但必须让人看见。

use axum::{
    extract::{Path, Query, State},
    routing::{get, post},
    Extension, Json, Router,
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

/// 用到这个比例就该盯了。
const WATCH_PCT: f64 = 80.0;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-contracts/quota-board", get(quota_board))
        .route(
            "/purchase-contracts/{id}/attached-orders",
            get(attached_orders),
        )
        .route("/purchase-orders/detach-contract", post(detach_contract))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum QuotaLevel {
    /// 额度还宽松
    Ok,
    /// 快用完了
    Watch,
    /// 已经超了
    Over,
    /// 合同没填总额，判断不了
    NoQuota,
    /// 合同过期还在挂单
    Expired,
}

#[must_use]
pub fn usage_level(has_quota: bool, expired: bool, used: f64, total: f64) -> QuotaLevel {
    if !has_quota {
        return QuotaLevel::NoQuota;
    }
    if expired {
        return QuotaLevel::Expired;
    }
    let pct = if total > 0.0 {
        used / total * 100.0
    } else {
        100.0
    };
    if pct > 100.0 {
        QuotaLevel::Over
    } else if pct >= WATCH_PCT {
        QuotaLevel::Watch
    } else {
        QuotaLevel::Ok
    }
}

#[must_use]
pub fn usage_pct(used: f64, total: f64) -> f64 {
    if total > 0.0 {
        (used / total * 1000.0).round() / 10.0
    } else {
        0.0
    }
}

#[must_use]
pub fn quota_hint(
    level: QuotaLevel,
    used: f64,
    total: f64,
    remaining: f64,
    expiry: Option<&str>,
) -> String {
    let pct = usage_pct(used, total);
    match level {
        QuotaLevel::Over => format!("超额 {:.0} 元（已用 {}%）", used - total, pct),
        QuotaLevel::Watch => format!("已用 {}%，额度只剩 {:.0} 元", pct, remaining),
        QuotaLevel::Ok => format!("已用 {}%，额度还剩 {:.0} 元", pct, remaining),
        QuotaLevel::NoQuota => "合同没填总额，挂上去也判断不了超额，先把合同额补上".to_string(),
        QuotaLevel::Expired => match expiry {
            Some(d) => format!("合同 {d} 已到期，还挂着单要重新走合同"),
            None => "合同已到期，还挂着单要重新走合同".to_string(),
        },
    }
}

/// 能不能把这张单从合同上摘下来。
#[must_use]
pub fn detach_blocker(status: &str, has_contract: bool) -> Option<String> {
    if !has_contract {
        return Some("这张单本来就没挂合同".to_string());
    }
    if status == "completed" || status == "closed" {
        return Some(format!("单子已经是 {status}，有到货或结算在途，不能摘"));
    }
    None
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaRow {
    pub contract_id: String,
    pub contract_no: String,
    pub title: String,
    pub supplier_name: String,
    pub total_amount: f64,
    pub used_amount: f64,
    pub remaining_amount: f64,
    pub usage_pct: f64,
    pub order_count: i64,
    pub last_order_day: Option<String>,
    pub expiry_date: Option<String>,
    pub level: QuotaLevel,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaBoard {
    pub contracts: Vec<QuotaRow>,
    pub total_contracts: i64,
    pub over_count: i64,
    pub watch_count: i64,
    pub expired_count: i64,
    pub total_amount: f64,
    pub used_amount: f64,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    /// risk = 只看有问题的；all = 全部
    #[serde(default)]
    pub only: Option<String>,
}

#[must_use]
pub fn board_hint(
    total: i64,
    over: i64,
    watch: i64,
    expired: i64,
    total_amt: f64,
    used: f64,
) -> String {
    if total == 0 {
        return "还没有已批准的合同，额度无从算起".to_string();
    }
    let mut parts = vec![format!(
        "{total} 份已批准合同，合同额 {total_amt:.0}、已挂单 {used:.0}"
    )];
    if over > 0 {
        parts.push(format!("{over} 份超额"));
    }
    if watch > 0 {
        parts.push(format!("{watch} 份快满"));
    }
    if expired > 0 {
        parts.push(format!("{expired} 份已过期"));
    }
    if over == 0 && watch == 0 && expired == 0 {
        parts.push("额度都还安全".to_string());
    }
    parts.join("，")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-contracts/quota-board",
    responses(
        (status = 200, description = "采购合同配额看板", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_contract_quota_guard_quota_board",
    tag = "SCM/purchase"
)]
pub async fn quota_board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<QuotaBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT c.id, c.contract_no, COALESCE(c.title, c.contract_no, '') AS title,
               COALESCE(NULLIF(c.supplier_name, ''), s.name, '未登记供应商') AS supplier_name,
               COALESCE(c.total_amount, 0)::float8 AS total_amount,
               to_char(c.expiry_date, 'YYYY-MM-DD') AS expiry_date,
               (c.expiry_date IS NOT NULL AND c.expiry_date < CURRENT_DATE) AS expired,
               COALESCE(a.used, 0)::float8 AS used_amount,
               COALESCE(a.cnt, 0)::bigint AS order_count,
               to_char(a.last_day, 'YYYY-MM-DD') AS last_order_day
        FROM scm.purchase_contracts c
        LEFT JOIN scm.suppliers s
               ON s.id::text = c.supplier_id AND s.deleted_at IS NULL
        LEFT JOIN LATERAL (
            SELECT SUM(o.total_amount) AS used, COUNT(*) AS cnt, MAX(o.order_date) AS last_day
            FROM scm.purchase_orders o
            WHERE o.contract_id = c.id AND o.deleted_at IS NULL
              AND o.status NOT IN ('cancelled', 'rejected')
        ) a ON TRUE
        WHERE c.deleted_at IS NULL AND c.tenant_id = $1::uuid AND c.status = 'approved'
        ORDER BY (COALESCE(a.used, 0) / NULLIF(c.total_amount, 0)) DESC NULLS LAST
        LIMIT 200
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("合同额度查询失败: {}", e);
            return ApiResponse::from(TopemsError::internal("合同额度查询失败", e));
        }
    };

    let only_risk = q.only.as_deref() == Some("risk");
    let mut contracts: Vec<QuotaRow> = Vec::new();
    let (mut over_count, mut watch_count, mut expired_count) = (0_i64, 0_i64, 0_i64);
    let (mut total_amount, mut used_amount) = (0.0_f64, 0.0_f64);
    let total_contracts = crate::shared::cast::count_i64(rows.len());

    for r in rows {
        let total: f64 = r
            .try_get::<Option<f64>, _>("total_amount")
            .ok()
            .flatten()
            .unwrap_or(0.0);
        let used: f64 = r.try_get("used_amount").unwrap_or(0.0);
        let expired: bool = r.try_get("expired").unwrap_or(false);
        let expiry_date: Option<String> = r.try_get("expiry_date").ok().flatten();
        let level = usage_level(total > 0.0, expired, used, total);
        match level {
            QuotaLevel::Over => over_count += 1,
            QuotaLevel::Watch => watch_count += 1,
            QuotaLevel::Expired => expired_count += 1,
            _ => {}
        }
        total_amount += total;
        used_amount += used;
        let remaining = (total - used).max(0.0);
        if only_risk && level == QuotaLevel::Ok {
            continue;
        }
        contracts.push(QuotaRow {
            contract_id: r
                .try_get::<Uuid, _>("id")
                .map(|v| v.to_string())
                .unwrap_or_default(),
            contract_no: r.try_get("contract_no").unwrap_or_default(),
            title: r.try_get("title").unwrap_or_default(),
            supplier_name: r.try_get("supplier_name").unwrap_or_default(),
            total_amount: total,
            used_amount: used,
            remaining_amount: remaining,
            usage_pct: usage_pct(used, total),
            order_count: r.try_get("order_count").unwrap_or(0),
            last_order_day: r.try_get("last_order_day").ok().flatten(),
            expiry_date: expiry_date.clone(),
            level,
            hint: quota_hint(level, used, total, remaining, expiry_date.as_deref()),
        });
    }

    let hint = board_hint(
        total_contracts,
        over_count,
        watch_count,
        expired_count,
        total_amount,
        used_amount,
    );
    ApiResponse::success(
        QuotaBoard {
            contracts,
            total_contracts,
            over_count,
            watch_count,
            expired_count,
            total_amount,
            used_amount,
            hint,
        },
        "合同额度已加载",
    )
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachedOrder {
    pub order_id: String,
    pub po_no: String,
    pub amount: f64,
    pub status: String,
    pub order_day: Option<String>,
    pub detachable: bool,
    pub block_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachedOrders {
    pub contract_id: String,
    pub contract_no: String,
    pub total_amount: f64,
    pub orders: Vec<AttachedOrder>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-contracts/{id}/attached-orders",
    params(("id" = String, Path, description = "合同 ID")),
    responses(
        (status = 200, description = "合同已挂订单明细", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_contract_quota_guard_attached_orders",
    tag = "SCM/purchase"
)]
pub async fn attached_orders(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(contract_id): Path<String>,
) -> ApiResponse<AttachedOrders> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let Ok(contract_uuid) = Uuid::parse_str(&contract_id) else {
        return ApiResponse::bad_request("合同 id 不合法");
    };

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT contract_no FROM scm.purchase_contracts WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(contract_uuid)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
        Default::default()
    });
    let Some(head) = head else {
        return ApiResponse::not_found("合同不存在");
    };

    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, po_no, COALESCE(total_amount, 0)::float8 AS amount, status,
               to_char(order_date, 'YYYY-MM-DD') AS order_day
        FROM scm.purchase_orders
        WHERE contract_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
          AND status NOT IN ('cancelled', 'rejected')
        ORDER BY order_date DESC
        LIMIT 200
        "#
    ))
    .bind(contract_uuid)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
        Default::default()
    });

    let mut total_amount = 0.0_f64;
    let mut orders = Vec::with_capacity(rows.len());
    for r in rows {
        let amount: f64 = r
            .try_get::<Option<f64>, _>("amount")
            .ok()
            .flatten()
            .unwrap_or(0.0);
        let status: String = r.try_get("status").unwrap_or_default();
        let block = detach_blocker(&status, true);
        total_amount += amount;
        orders.push(AttachedOrder {
            order_id: r
                .try_get::<Uuid, _>("id")
                .map(|v| v.to_string())
                .unwrap_or_default(),
            po_no: r.try_get("po_no").unwrap_or_default(),
            amount,
            status,
            order_day: r.try_get("order_day").ok().flatten(),
            detachable: block.is_none(),
            block_reason: block,
        });
    }

    ApiResponse::success(
        AttachedOrders {
            contract_id,
            contract_no: head.try_get("contract_no").unwrap_or_default(),
            total_amount,
            orders,
        },
        "已挂订单已加载",
    )
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetachRequest {
    /// 指定几张单
    #[serde(default)]
    pub order_ids: Option<Vec<Uuid>>,
    /// 或者按「供应商 + 合同」批量摘
    #[serde(default)]
    pub supplier_id: Option<Uuid>,
    #[serde(default)]
    pub contract_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetachReceipt {
    pub detached: i64,
    pub amount: f64,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/detach-contract",
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "采购订单解挂合同", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_contract_quota_guard_detach_contract",
    tag = "SCM/purchase"
)]
pub async fn detach_contract(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<DetachRequest>,
) -> ApiResponse<DetachReceipt> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let has_ids = req.order_ids.as_ref().is_some_and(|v| !v.is_empty());
    if !has_ids && (req.supplier_id.is_none() || req.contract_id.is_none()) {
        return ApiResponse::bad_request("要么给 orderIds，要么同时给 supplierId 和 contractId");
    }
    let ids = req.order_ids.unwrap_or_default();
    let supplier_id = req.supplier_id;
    let contract_id = req.contract_id;

    // 先把要摘的单捞出来（含状态），有已完成/已关闭的整批拒绝，避免摘一半
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, po_no, status, COALESCE(total_amount, 0)::float8 AS amount
        FROM scm.purchase_orders
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND contract_id IS NOT NULL
          AND ($2::uuid[] IS NULL OR id = ANY($2))
          AND ($3::uuid IS NULL OR supplier_id = $3)
          AND ($4::uuid IS NULL OR contract_id = $4)
        ORDER BY order_date DESC
        "#
    ))
    .bind(tenant)
    .bind(if has_ids { Some(ids.clone()) } else { None })
    .bind(supplier_id)
    .bind(contract_id)
    .fetch_all(&mut **txn)
    .await;
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::from(TopemsError::internal("解挂查询失败", e)),
    };
    if rows.is_empty() {
        return ApiResponse::success(
            DetachReceipt {
                detached: 0,
                amount: 0.0,
                hint: "没有挂着合同的单可摘".to_string(),
            },
            "无可解挂订单",
        );
    }

    let mut blocked: Vec<String> = Vec::new();
    let mut targets: Vec<Uuid> = Vec::new();
    for r in &rows {
        let status: String = r.try_get("status").unwrap_or_default();
        if let Some(reason) = detach_blocker(&status, true) {
            let po_no: String = r.try_get("po_no").unwrap_or_default();
            blocked.push(format!("{po_no}（{reason}）"));
        } else if let Ok(id) = r.try_get::<Uuid, _>("id") {
            targets.push(id);
        }
    }
    if !blocked.is_empty() {
        return ApiResponse::bad_request(&format!("这些单不能摘合同：{}", blocked.join("、")));
    }

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_orders SET contract_id = NULL, updated_at = NOW() WHERE id = ANY($1) RETURNING id"
    ))
    .bind(&targets)
    .fetch_all(&mut **txn)
    .await;
    let updated = match updated {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::from(TopemsError::internal("解挂失败", e)),
    };
    let detached = crate::shared::cast::count_i64(updated.len());
    // 金额统计失败不能降级成 0：会把「已摘掉 N 张单（0 元）」写进提示，金额假为零
    let amount: f64 = match sqlx::query_scalar::<_, Option<f64>>(only_own_schema_query!(
        "scm",
        "SELECT COALESCE(SUM(total_amount), 0)::float8 FROM scm.purchase_orders WHERE id = ANY($1)"
    ))
    .bind(&targets)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => v.unwrap_or(0.0),
        Err(e) => {
            tracing::error!(error = %e, "统计解挂金额失败");
            return ApiResponse::from(TopemsError::internal("统计解挂金额失败", e));
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("解挂提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("解挂提交失败", e));
        }
    }
    ApiResponse::success(
        DetachReceipt {
            detached,
            amount,
            hint: format!("已摘掉 {detached} 张单（{amount:.0} 元），它们回到合同外"),
        },
        "已解挂",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn over_quota_is_flagged() {
        assert_eq!(
            usage_level(true, false, 120_000.0, 100_000.0),
            QuotaLevel::Over
        );
        assert_eq!(
            usage_level(true, false, 100_000.0, 100_000.0),
            QuotaLevel::Watch
        );
    }

    #[test]
    fn eighty_percent_is_watch() {
        assert_eq!(
            usage_level(true, false, 80_000.0, 100_000.0),
            QuotaLevel::Watch
        );
        assert_eq!(
            usage_level(true, false, 79_000.0, 100_000.0),
            QuotaLevel::Ok
        );
    }

    #[test]
    fn missing_quota_or_expired_is_not_ok() {
        assert_eq!(usage_level(false, false, 0.0, 0.0), QuotaLevel::NoQuota);
        assert_eq!(
            usage_level(true, true, 1_000.0, 100_000.0),
            QuotaLevel::Expired
        );
    }

    #[test]
    fn over_hint_shows_the_gap() {
        let h = quota_hint(QuotaLevel::Over, 120_000.0, 100_000.0, 0.0, None);
        assert!(h.contains("超额"), "{h}");
        assert!(h.contains("120"), "{h}");
    }

    #[test]
    fn completed_order_cannot_be_detached() {
        assert!(detach_blocker("completed", true).is_some());
        assert!(detach_blocker("closed", true).is_some());
        assert!(detach_blocker("draft", true).is_none());
        assert!(detach_blocker("draft", false).is_some());
    }

    #[test]
    fn board_hint_counts_problems() {
        let h = board_hint(3, 1, 1, 0, 300_000.0, 280_000.0);
        assert!(h.contains("1 份超额"), "{h}");
        assert!(h.contains("1 份快满"), "{h}");
    }
}
