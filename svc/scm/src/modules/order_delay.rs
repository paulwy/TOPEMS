//! 采购订单交期延误预警与催办闭环（T89）。
//!
//! 订单下达之后最常问的一句话是「这张单还来得及吗」。系统里 expected_date 是死的，
//! 供应商口头答应改期也只在微信里，没人把它写回系统；催了几次、谁催的、答应了哪天，
//! 全散在外面。这里的做法：
//!
//! 1. 台账：把所有「还没交完」的订单按承诺日排序，算出还剩多少没交、逾期几天，
//!    自动分级（逾期 ≥30 天 critical / ≥7 天 warn / 逾期 notice / 7 天内到期 due_soon）；
//! 2. 催办：一键给供应商发催办，落一条跟进记录（催了几次、最近一次什么时候、谁催的）；
//! 3. 新交期：供应商答应改期，登记新日期后直接回写订单的 expected_date / delivery_date，
//!    台账上的逾期天数立刻按新日期重算，跟进记录标记为 promised。
//!
//! 口径：
//! - 只追踪「已下达且未收完」的订单，draft / pending / rejected / cancelled / closed /
//!   completed 都不算；
//! - 承诺日 = expected_date，空则回退 delivery_date，再空回退 order_date；
//! - 未交量 = 订单明细合计 - 采购入库流水合计（与 T86 履约台账同一口径）。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Router,
};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::cast::{days_i32, ratio_i64};
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

const QTY_EPSILON: f64 = 0.0005;

/// 不参与交期追踪的订单状态（草稿/待审/已驳回/已取消/已收尾/已完成）。
const UNTRACKED_STATUSES: [&str; 6] = [
    "draft",
    "pending",
    "rejected",
    "cancelled",
    "closed",
    "completed",
];

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/delay-watch", get(delay_ledger))
        .route("/purchase-orders/{id}/delay/urge", post(urge))
        .route("/purchase-orders/{id}/delay/promise", post(promise))
        .route("/purchase-orders/{id}/delay/followups", get(followups))
}

// ===================== 纯判定 =====================

#[must_use]
pub fn round3(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 1000.0).round() / 1000.0
}

/// 逾期天数：正数表示已经过了承诺日几天，0 表示今天到期，负数表示还没到。
#[must_use]
pub fn overdue_days(promised: NaiveDate, today: NaiveDate) -> i64 {
    (today - promised).num_days()
}

/// 延误分级：
/// - `critical`：逾期 30 天以上，基本可以判定供应商交付能力有问题；
/// - `warn`：逾期 7 天以上；
/// - `notice`：已经逾期但还在 7 天内；
/// - `due_soon`：还没逾期（今天到期或 7 天内到期）。
#[must_use]
pub fn delay_level(days: i64) -> &'static str {
    if days >= 30 {
        "critical"
    } else if days >= 7 {
        "warn"
    } else if days > 0 {
        "notice"
    } else {
        "due_soon"
    }
}

/// 未交量 = 订单量 - 已入库量，不足 0 记 0。
#[must_use]
pub fn remaining_quantity(ordered: f64, received: f64) -> f64 {
    let gap = ordered - received;
    if gap <= QTY_EPSILON {
        0.0
    } else {
        round3(gap)
    }
}

/// 是否要进预警台账：还有没交完的量，且承诺日已经进入观察窗（默认 7 天）。
#[must_use]
pub fn in_watch_scope(ordered: f64, received: f64, days_to_promise: i64, horizon: i64) -> bool {
    remaining_quantity(ordered, received) > QTY_EPSILON && days_to_promise <= horizon
}

/// 已入库量是否够了（用来判断订单其实已经交完，只是没改状态）。
#[must_use]
pub fn is_delivered(ordered: f64, received: f64) -> bool {
    ordered > QTY_EPSILON && received >= ordered - QTY_EPSILON
}

// ===================== 台账 =====================

#[derive(Debug, Deserialize)]
pub struct DelayQuery {
    /// 临期观察窗，默认 7 天
    pub horizon: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DelayRow {
    pub id: String,
    pub po_no: String,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub status: String,
    pub order_date: Option<String>,
    pub promised_date: String,
    pub ordered_quantity: f64,
    pub received_quantity: f64,
    pub remaining_quantity: f64,
    pub overdue_days: i64,
    pub level: String,
    pub line_count: i64,
    /// 催办次数
    pub urge_count: i64,
    pub last_urge_at: Option<String>,
    pub last_owner: Option<String>,
    /// 供应商最近一次答应的新交期
    pub next_promise_date: Option<String>,
    pub last_remark: Option<String>,
    pub last_followup_id: Option<String>,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DelaySummary {
    pub orders: i64,
    pub overdue_orders: i64,
    pub critical: i64,
    pub warn: i64,
    pub notice: i64,
    pub due_soon: i64,
    pub overdue_quantity: f64,
    pub avg_overdue_days: f64,
    pub max_overdue_days: i64,
    pub urged_orders: i64,
    pub promised_orders: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DelayLedger {
    pub horizon_days: i64,
    pub summary: DelaySummary,
    pub items: Vec<DelayRow>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/purchase-orders/delay-watch",
    responses(
        (status = 200, description = "采购订单交期延迟监控台账", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn delay_ledger(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<DelayQuery>,
) -> ApiResponse<DelayLedger> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderRead).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let horizon = params.horizon.unwrap_or(7).clamp(0, 90);
    let limit = params.limit.unwrap_or(200).clamp(1, 500);

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.id::text AS id,
               po.po_no,
               po.supplier_id::text AS supplier_id,
               (SELECT s.name FROM scm.suppliers s
                WHERE s.id = po.supplier_id AND s.deleted_at IS NULL) AS supplier_name,
               po.status,
               to_char(po.order_date, 'YYYY-MM-DD') AS order_date,
               to_char(COALESCE(po.expected_date, po.delivery_date, po.order_date),
                       'YYYY-MM-DD') AS promised_date,
               (SELECT COUNT(*) FROM scm.purchase_order_items i
                WHERE i.order_id = po.id AND i.deleted_at IS NULL) AS line_count,
               (SELECT COALESCE(SUM(i.quantity), 0) FROM scm.purchase_order_items i
                WHERE i.order_id = po.id AND i.deleted_at IS NULL)::float8 AS ordered_quantity,
               (SELECT COALESCE(SUM(m.quantity), 0)
                FROM scm.wms_inventory_movement_snapshots m
                JOIN scm.wms_inbound_order_snapshots s ON s.id = m.reference_id
                WHERE m.movement_type = 'purchase_in'
                  AND m.reference_type = 'inbound_order'
                  AND m.deleted_at IS NULL AND s.deleted_at IS NULL
                  AND s.purchase_order_id = po.id)::float8 AS received_quantity,
               (SELECT COUNT(*) FROM scm.order_delay_followups f
                WHERE f.order_id = po.id AND f.deleted_at IS NULL
                  AND f.action = 'urge') AS urge_count,
               (SELECT to_char(MAX(f.created_at), 'YYYY-MM-DD HH24:MI')
                FROM scm.order_delay_followups f
                WHERE f.order_id = po.id AND f.deleted_at IS NULL
                  AND f.action = 'urge') AS last_urge_at,
               (SELECT f.owner FROM scm.order_delay_followups f
                WHERE f.order_id = po.id AND f.deleted_at IS NULL
                  AND f.action = 'urge'
                ORDER BY f.created_at DESC LIMIT 1) AS last_owner,
               (SELECT to_char(f.promised_date, 'YYYY-MM-DD')
                FROM scm.order_delay_followups f
                WHERE f.order_id = po.id AND f.deleted_at IS NULL
                  AND f.action = 'promise'
                ORDER BY f.created_at DESC LIMIT 1) AS next_promise_date,
               (SELECT f.remark FROM scm.order_delay_followups f
                WHERE f.order_id = po.id AND f.deleted_at IS NULL
                ORDER BY f.created_at DESC LIMIT 1) AS last_remark,
               (SELECT f.id::text FROM scm.order_delay_followups f
                WHERE f.order_id = po.id AND f.deleted_at IS NULL
                ORDER BY f.created_at DESC LIMIT 1) AS last_followup_id
        FROM scm.purchase_orders po
        WHERE po.tenant_id = $1::uuid AND po.deleted_at IS NULL
          AND NOT (po.status = ANY($2::text[]))
        ORDER BY COALESCE(po.expected_date, po.delivery_date, po.order_date) ASC NULLS LAST
        LIMIT $3
        "#
    ))
    .bind(tenant)
    .bind(UNTRACKED_STATUSES.to_vec())
    .bind(limit)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("读取交期延误台账失败: {}", e);
            return ApiResponse::server_error("读取交期延误台账失败");
        }
    };

    let today = Utc::now().date_naive();
    let mut out = DelayLedger {
        horizon_days: horizon,
        summary: DelaySummary::default(),
        items: Vec::new(),
    };

    for row in rows {
        let ordered: f64 = row.try_get("ordered_quantity").unwrap_or(0.0);
        let received: f64 = row.try_get("received_quantity").unwrap_or(0.0);
        if is_delivered(ordered, received) {
            continue;
        }
        let promised_raw: Option<String> = row.try_get("promised_date").ok().flatten();
        let Some(promised_raw) = promised_raw else {
            continue;
        };
        let Ok(promised) = NaiveDate::parse_from_str(&promised_raw, "%Y-%m-%d") else {
            continue;
        };
        let days = overdue_days(promised, today);
        if !in_watch_scope(ordered, received, -days, horizon) {
            continue;
        }
        let level = delay_level(days).to_string();
        let remaining = remaining_quantity(ordered, received);
        let urge_count: i64 = row.try_get("urge_count").unwrap_or(0);
        let next_promise: Option<String> = row.try_get("next_promise_date").ok().flatten();

        out.summary.orders += 1;
        if days > 0 {
            out.summary.overdue_orders += 1;
            out.summary.overdue_quantity += remaining;
            if days > out.summary.max_overdue_days {
                out.summary.max_overdue_days = days;
            }
        }
        match level.as_str() {
            "critical" => out.summary.critical += 1,
            "warn" => out.summary.warn += 1,
            "notice" => out.summary.notice += 1,
            _ => out.summary.due_soon += 1,
        }
        if urge_count > 0 {
            out.summary.urged_orders += 1;
        }
        if next_promise.is_some() {
            out.summary.promised_orders += 1;
        }

        out.items.push(DelayRow {
            id: row.try_get("id").unwrap_or_default(),
            po_no: row.try_get("po_no").unwrap_or_default(),
            supplier_id: row.try_get("supplier_id").ok().flatten(),
            supplier_name: row.try_get("supplier_name").ok().flatten(),
            status: row.try_get("status").unwrap_or_default(),
            order_date: row.try_get("order_date").ok().flatten(),
            promised_date: promised_raw,
            ordered_quantity: round3(ordered),
            received_quantity: round3(received),
            remaining_quantity: remaining,
            overdue_days: days,
            level,
            line_count: row.try_get("line_count").unwrap_or(0),
            urge_count,
            last_urge_at: row.try_get("last_urge_at").ok().flatten(),
            last_owner: row.try_get("last_owner").ok().flatten(),
            next_promise_date: next_promise,
            last_remark: row.try_get("last_remark").ok().flatten(),
            last_followup_id: row.try_get("last_followup_id").ok().flatten(),
        });
    }

    // 逾期久的排前面，其次未交量大的
    out.items.sort_by(|a, b| {
        b.overdue_days.cmp(&a.overdue_days).then_with(|| {
            b.remaining_quantity
                .partial_cmp(&a.remaining_quantity)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });

    let overdue_sum: i64 = out
        .items
        .iter()
        .filter(|r| r.overdue_days > 0)
        .map(|r| r.overdue_days)
        .sum();
    if out.summary.overdue_orders > 0 {
        out.summary.avg_overdue_days =
            (ratio_i64(overdue_sum) / ratio_i64(out.summary.overdue_orders)).round();
    }
    out.summary.overdue_quantity = round3(out.summary.overdue_quantity);

    ApiResponse::success(out, "采购订单交期预警")
}

// ===================== 跟进记录 =====================

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Followup {
    pub id: String,
    pub order_id: String,
    pub order_no: String,
    pub action: String,
    pub level: Option<String>,
    pub overdue_days: i64,
    pub remaining_quantity: f64,
    pub promised_date: Option<String>,
    pub channel: Option<String>,
    pub owner: Option<String>,
    pub remark: Option<String>,
    pub status: String,
    pub created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UrgeRequest {
    pub channel: Option<String>,
    pub owner: Option<String>,
    pub remark: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromiseRequest {
    pub promised_date: String,
    pub remark: Option<String>,
    pub owner: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UrgeResult {
    pub followup: Followup,
    pub urge_count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromiseResult {
    pub followup: Followup,
    pub previous_promised_date: Option<String>,
    pub new_promised_date: String,
    pub previous_overdue_days: i64,
    pub new_overdue_days: i64,
}

fn parse_followup(row: &sqlx::postgres::PgRow) -> Followup {
    Followup {
        id: row.try_get("id").unwrap_or_default(),
        order_id: row.try_get("order_id").unwrap_or_default(),
        order_no: row.try_get("order_no").unwrap_or_default(),
        action: row.try_get("action").unwrap_or_default(),
        level: row.try_get("level").ok().flatten(),
        overdue_days: row.try_get("overdue_days").unwrap_or(0),
        remaining_quantity: row.try_get("remaining_quantity").unwrap_or(0.0),
        promised_date: row.try_get("promised_date").ok().flatten(),
        channel: row.try_get("channel").ok().flatten(),
        owner: row.try_get("owner").ok().flatten(),
        remark: row.try_get("remark").ok().flatten(),
        status: row.try_get("status").unwrap_or_default(),
        created_at: row.try_get("created_at").ok().flatten(),
    }
}

async fn load_followup(
    txn: &mut sqlx::PgConnection,
    id: Uuid,
) -> Result<Option<Followup>, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, order_id::text AS order_id, order_no, action,
               level, overdue_days::bigint AS overdue_days, remaining_quantity::float8 AS remaining_quantity,
               to_char(promised_date, 'YYYY-MM-DD') AS promised_date,
               channel, owner, remark, status,
               to_char(created_at, 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.order_delay_followups
        WHERE id = $1::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .fetch_optional(&mut *txn)
    .await?;
    Ok(row.as_ref().map(parse_followup))
}

/// 取订单当前的交期事实（承诺日 / 订单量 / 已入库量），催办与改期都要用。
struct OrderFacts {
    po_no: String,
    supplier_id: Option<Uuid>,
    supplier_name: Option<String>,
    status: String,
    promised: Option<NaiveDate>,
    ordered: f64,
    received: f64,
}

async fn load_order_facts(
    txn: &mut sqlx::PgConnection,
    order_id: Uuid,
) -> Result<Option<OrderFacts>, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.po_no,
               po.supplier_id,
               (SELECT s.name FROM scm.suppliers s
                WHERE s.id = po.supplier_id AND s.deleted_at IS NULL) AS supplier_name,
               po.status,
               to_char(COALESCE(po.expected_date, po.delivery_date, po.order_date),
                       'YYYY-MM-DD') AS promised,
               (SELECT COALESCE(SUM(i.quantity), 0) FROM scm.purchase_order_items i
                WHERE i.order_id = po.id AND i.deleted_at IS NULL)::float8 AS ordered_quantity,
               (SELECT COALESCE(SUM(m.quantity), 0)
                FROM scm.wms_inventory_movement_snapshots m
                JOIN scm.wms_inbound_order_snapshots s ON s.id = m.reference_id
                WHERE m.movement_type = 'purchase_in'
                  AND m.reference_type = 'inbound_order'
                  AND m.deleted_at IS NULL AND s.deleted_at IS NULL
                  AND s.purchase_order_id = po.id)::float8 AS received_quantity
        FROM scm.purchase_orders po
        WHERE po.id = $1::uuid AND po.deleted_at IS NULL
        "#
    ))
    .bind(order_id)
    .fetch_optional(&mut *txn)
    .await?;
    Ok(row.map(|r| OrderFacts {
        po_no: r.try_get("po_no").unwrap_or_default(),
        supplier_id: r.try_get("supplier_id").ok(),
        supplier_name: r.try_get("supplier_name").ok().flatten(),
        status: r.try_get("status").unwrap_or_default(),
        promised: r
            .try_get::<Option<String>, _>("promised")
            .ok()
            .flatten()
            .and_then(|v| NaiveDate::parse_from_str(&v, "%Y-%m-%d").ok()),
        ordered: r.try_get("ordered_quantity").unwrap_or(0.0),
        received: r.try_get("received_quantity").unwrap_or(0.0),
    }))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/purchase-orders/{id}/delay/urge",
    params(("id" = String, Path, description = "采购订单 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "交期延迟催办", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn urge(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    body: Option<axum::Json<UrgeRequest>>,
) -> ApiResponse<UrgeResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) =
        check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderWrite).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let order_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("订单 id 非法".into())),
    };
    let facts = match load_order_facts(txn, order_uuid).await {
        Ok(Some(f)) => f,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".into()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load order failed", e)),
    };
    if UNTRACKED_STATUSES.contains(&facts.status.as_str()) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "这张订单已经收尾/取消，不需要再催".into(),
        ));
    }
    if is_delivered(facts.ordered, facts.received) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "订单已经交完，不需要再催".into(),
        ));
    }
    let req = body.map(|b| b.0).unwrap_or(UrgeRequest {
        channel: None,
        owner: None,
        remark: None,
    });
    let today = Utc::now().date_naive();
    let days = facts.promised.map(|d| overdue_days(d, today)).unwrap_or(0);
    let remaining = remaining_quantity(facts.ordered, facts.received);
    let channel = req
        .channel
        .as_deref()
        .filter(|c| !c.is_empty())
        .unwrap_or("phone")
        .to_string();

    let inserted = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.order_delay_followups
            (tenant_id, order_id, order_no, supplier_id, supplier_name, action,
             level, overdue_days, remaining_quantity, channel, owner, remark, status)
        VALUES ($1::uuid, $2::uuid, $3, $4, $5, 'urge', $6, $7, $8, $9, $10, $11, 'open')
        RETURNING id::text AS id
        "#
    ))
    .bind(tenant)
    .bind(order_uuid)
    .bind(&facts.po_no)
    .bind(facts.supplier_id)
    .bind(&facts.supplier_name)
    .bind(delay_level(days))
    .bind(days_i32(days))
    .bind(remaining)
    .bind(&channel)
    .bind(&req.owner)
    .bind(&req.remark)
    .fetch_one(&mut **txn)
    .await;
    let followup_id = match inserted {
        Ok(row) => {
            let raw: String = row.try_get("id").unwrap_or_default();
            Uuid::parse_str(&raw).ok()
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("create urge failed", e)),
    };
    let Some(followup_id) = followup_id else {
        return ApiResponse::from(TopemsError::internal("create urge failed", "no id"));
    };

    let count_row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) AS cnt FROM scm.order_delay_followups
        WHERE order_id = $1::uuid AND deleted_at IS NULL AND action = 'urge'
        "#
    ))
    .bind(order_uuid)
    .fetch_one(&mut **txn)
    .await;
    let urge_count: i64 = match count_row {
        Ok(r) => r.try_get("cnt").unwrap_or(0),
        Err(_) => 1,
    };

    let followup = match load_followup(txn, followup_id).await {
        Ok(Some(f)) => f,
        Ok(None) => {
            return ApiResponse::from(TopemsError::internal("reload followup failed", "missing"))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("reload followup failed", e)),
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            return ApiResponse::from(TopemsError::internal("commit failed", e));
        }
    }
    ApiResponse::success(
        UrgeResult {
            followup,
            urge_count,
        },
        "催办已记录",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/purchase-orders/{id}/delay/promise",
    params(("id" = String, Path, description = "采购订单 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "供应商承诺交期更新", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn promise(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    axum::Json(req): axum::Json<PromiseRequest>,
) -> ApiResponse<PromiseResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) =
        check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderWrite).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let order_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("订单 id 非法".into())),
    };
    let new_date = match NaiveDate::parse_from_str(req.promised_date.trim(), "%Y-%m-%d") {
        Ok(d) => d,
        Err(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "新交期格式必须是 YYYY-MM-DD".into(),
            ))
        }
    };
    let today = Utc::now().date_naive();
    if new_date < today {
        return ApiResponse::from(TopemsError::ValidationFailed("新交期不能早于今天".into()));
    }
    let facts = match load_order_facts(txn, order_uuid).await {
        Ok(Some(f)) => f,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".into()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load order failed", e)),
    };
    if UNTRACKED_STATUSES.contains(&facts.status.as_str()) {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "这张订单已经收尾/取消，不能再改交期".into(),
        ));
    }
    let previous = facts.promised;
    let previous_days = previous.map(|d| overdue_days(d, today)).unwrap_or(0);
    let new_days = overdue_days(new_date, today);
    let remaining = remaining_quantity(facts.ordered, facts.received);

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_orders
           SET expected_date = $2,
               delivery_date = $2,
               updated_at = now()
         WHERE id = $1::uuid
        "#
    ))
    .bind(order_uuid)
    .bind(new_date)
    .execute(&mut **txn)
    .await;
    if let Err(e) = updated {
        return ApiResponse::from(TopemsError::internal("update expected_date failed", e));
    }

    let inserted = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.order_delay_followups
            (tenant_id, order_id, order_no, supplier_id, supplier_name, action,
             level, overdue_days, remaining_quantity, promised_date, owner, remark, status)
        VALUES ($1::uuid, $2::uuid, $3, $4, $5, 'promise', $6, $7, $8, $9, $10, $11, 'promised')
        RETURNING id::text AS id
        "#
    ))
    .bind(tenant)
    .bind(order_uuid)
    .bind(&facts.po_no)
    .bind(facts.supplier_id)
    .bind(&facts.supplier_name)
    .bind(delay_level(new_days))
    .bind(days_i32(new_days))
    .bind(remaining)
    .bind(new_date)
    .bind(&req.owner)
    .bind(&req.remark)
    .fetch_one(&mut **txn)
    .await;
    let followup_id = match inserted {
        Ok(row) => row
            .try_get::<String, _>("id")
            .ok()
            .and_then(|s| Uuid::parse_str(&s).ok()),
        Err(e) => return ApiResponse::from(TopemsError::internal("create promise failed", e)),
    };
    let Some(followup_id) = followup_id else {
        return ApiResponse::from(TopemsError::internal("create promise failed", "no id"));
    };

    let followup = match load_followup(txn, followup_id).await {
        Ok(Some(f)) => f,
        _ => return ApiResponse::from(TopemsError::internal("reload followup failed", "missing")),
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            return ApiResponse::from(TopemsError::internal("commit failed", e));
        }
    }
    ApiResponse::success(
        PromiseResult {
            followup,
            previous_promised_date: previous.map(|d| d.format("%Y-%m-%d").to_string()),
            new_promised_date: new_date.format("%Y-%m-%d").to_string(),
            previous_overdue_days: previous_days,
            new_overdue_days: new_days,
        },
        "交期已更新",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/purchase-orders/{id}/delay/followups",
    params(("id" = String, Path, description = "采购订单 ID")),
    responses(
        (status = 200, description = "订单延迟跟进记录", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn followups(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
) -> ApiResponse<Vec<Followup>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderRead).await
    {
        return e.0;
    }
    let _tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let order_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("订单 id 非法".into())),
    };
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, order_id::text AS order_id, order_no, action,
               level, overdue_days::bigint AS overdue_days, remaining_quantity::float8 AS remaining_quantity,
               to_char(promised_date, 'YYYY-MM-DD') AS promised_date,
               channel, owner, remark, status,
               to_char(created_at, 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.order_delay_followups
        WHERE order_id = $1::uuid AND deleted_at IS NULL
        ORDER BY created_at DESC
        LIMIT 100
        "#
    ))
    .bind(order_uuid)
    .fetch_all(&mut **txn)
    .await;
    match rows {
        Ok(rows) => ApiResponse::success(rows.iter().map(parse_followup).collect(), "催办记录"),
        Err(e) => ApiResponse::from(TopemsError::internal("list followups failed", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn overdue_counts_calendar_days() {
        assert_eq!(overdue_days(d("2026-11-01"), d("2026-12-01")), 30);
        assert_eq!(overdue_days(d("2026-12-01"), d("2026-12-01")), 0);
        assert_eq!(overdue_days(d("2026-12-10"), d("2026-12-01")), -9);
    }

    #[test]
    fn level_split_by_thirty_and_seven() {
        assert_eq!(delay_level(45), "critical");
        assert_eq!(delay_level(30), "critical");
        assert_eq!(delay_level(29), "warn");
        assert_eq!(delay_level(7), "warn");
        assert_eq!(delay_level(6), "notice");
        assert_eq!(delay_level(1), "notice");
        assert_eq!(delay_level(0), "due_soon");
        assert_eq!(delay_level(-5), "due_soon");
    }

    #[test]
    fn remaining_never_negative() {
        assert!((remaining_quantity(600.0, 450.0) - 150.0).abs() < 1e-9);
        assert_eq!(remaining_quantity(100.0, 120.0), 0.0);
    }

    #[test]
    fn watch_scope_skips_fully_delivered() {
        // 已交完，再逾期也不该出现在预警里
        assert!(!in_watch_scope(100.0, 100.0, 30, 7));
        // 还有 40 没交，逾期 3 天 → 要看
        assert!(in_watch_scope(100.0, 60.0, -3, 7));
        // 还有 40 没交，但还要 30 天才到期 → 暂不看
        assert!(!in_watch_scope(100.0, 60.0, 30, 7));
        // 临期 5 天到期 → 要看
        assert!(in_watch_scope(100.0, 60.0, 5, 7));
    }

    #[test]
    fn delivered_detects_completion() {
        assert!(is_delivered(500.0, 500.0));
        assert!(is_delivered(500.0, 500.0001));
        assert!(!is_delivered(500.0, 499.0));
        assert!(!is_delivered(0.0, 0.0));
    }
}
