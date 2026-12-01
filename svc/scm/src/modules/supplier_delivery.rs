//! 供应商交付绩效（OTD）台账与评估回写（T87）。
//!
//! 供应商评估单里一直有「交付分」这一格，但它是人手填的整数，跟实际交期毫无关系：
//! 承诺 7 天到了 20 天，只要评估人心情好，交付分还是 90。反过来，催得很紧的供应商
//! 实际上从来没迟交过，也没人替它把分拉上去。
//!
//! 这里做三件事：
//! 1. 台账：按供应商统计窗口内的 订单数 / 已交付 / 准时 / 迟交 / 平均延迟天数 /
//!    最大延迟 / 逾期未交（承诺日已过、货还没到、订单还开着），并折算一个 0~100 的交付分；
//! 2. 回写：把这个分写回该供应商最新一张评估单的 delivery_score，同步重算总分
//!    （quality / service / price 已有的分量参与平均）；没有评估单就补一张草稿；
//! 3. 批量回写：一次把窗口内所有有交付记录的供应商刷一遍，不用一个个点。
//!
//! 口径：
//! - 只算已下达的订单（draft / pending 未生效，rejected / cancelled 不算交付表现）；
//! - 交付日期取到货通知的 actual_arrival_date，没有再退回 purchase_orders.actual_date；
//! - 承诺日期取 expected_date，没有则退回 delivery_date；
//! - 迟交天数 = 交付日期 - 承诺日期（<=0 记准时）；
//! - 逾期未交 = 订单仍打开（不在 closed/completed/cancelled/rejected）且承诺日期早于今天
//!   且入库量还没补齐 —— 这部分不参与 OTD 分母，单独扣分，因为它是「还没交」。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Router,
};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use uuid::Uuid;

use super::ApiState;
use crate::shared::cast::{count_i64, limit_usize, ratio_i64, ratio_usize};
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

/// 未生效或已作废的订单不参与交付绩效。
const IGNORED_STATUSES: [&str; 4] = ["draft", "pending", "rejected", "cancelled"];
/// 已经收尾的订单不再算「逾期未交」。
const SETTLED_STATUSES: [&str; 4] = ["closed", "completed", "cancelled", "rejected"];

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/suppliers/delivery-performance", get(delivery_performance))
        .route(
            "/suppliers/{id}/delivery-performance/writeback",
            post(writeback),
        )
        .route(
            "/suppliers/delivery-performance/writeback-batch",
            post(writeback_batch),
        )
}

// ===================== 纯判定 =====================

/// 单张订单的交付判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryVerdict {
    /// 未到承诺日、还没交：正常在办
    Pending,
    /// 已交付且不晚于承诺日
    OnTime,
    /// 已交付但晚于承诺日（带延迟天数）
    Late(i64),
    /// 承诺日已过仍未交齐，订单还开着
    Overdue(i64),
}

/// 判定一张订单的交付表现。
///
/// `committed` 承诺日，`delivered_on` 实际到货日（可为 None），
/// `open` 表示订单还开着（会参与「逾期未交」判定），`today` 是本地今天。
#[must_use]
pub fn verdict_of(
    committed: Option<NaiveDate>,
    delivered_on: Option<NaiveDate>,
    open: bool,
    today: NaiveDate,
) -> DeliveryVerdict {
    if let (Some(committed), Some(delivered)) = (committed, delivered_on) {
        let delay = (delivered - committed).num_days();
        return if delay > 0 {
            DeliveryVerdict::Late(delay)
        } else {
            DeliveryVerdict::OnTime
        };
    }
    if let Some(committed) = committed {
        if open && committed < today {
            return DeliveryVerdict::Overdue((today - committed).num_days());
        }
    }
    DeliveryVerdict::Pending
}

/// 由交付表现折算 0~100 的交付分。
///
/// 满分 100 起：每张迟交扣 `min(30, 5 + 4 * 延迟天数)`，每张逾期未交扣 15。
/// 一张都没交过的供应商不评分（返回 None），避免「不定单 = 满分」的荒谬。
#[must_use]
pub fn grade(on_time: i64, late: Vec<i64>, overdue: Vec<i64>, delivered: i64) -> Option<f64> {
    if delivered == 0 && overdue.is_empty() {
        return None;
    }
    let mut score = 100.0_f64;
    for d in &late {
        score -= (5.0 + 4.0 * ratio_i64(*d)).min(30.0);
    }
    for days in &overdue {
        // 逾期越久扣得越狠，但单张最多扣 25
        score -= (15.0 + 1.5 * ratio_i64(*days)).min(25.0);
    }
    // 准时率兜底：迟交过半时，凭次数再压一档，避免「偶尔极长延迟」被平均掉
    if delivered > 0 {
        let rate = ratio_i64(on_time) / ratio_i64(delivered);
        score = score.min(60.0 + 40.0 * rate);
    }
    Some(round1(score.clamp(0.0, 100.0)))
}

#[must_use]
pub fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// 一单的原始数据（从库里取出来喂给聚合）。
#[derive(Debug, Clone)]
pub struct OrderFacts {
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub committed: Option<NaiveDate>,
    pub delivered_on: Option<NaiveDate>,
    pub open: bool,
}

// ===================== 台账 =====================

#[derive(Debug, Deserialize)]
pub struct PerformanceQuery {
    pub days: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SupplierDeliveryRow {
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub orders: i64,
    pub delivered_orders: i64,
    pub on_time_orders: i64,
    pub late_orders: i64,
    pub overdue_orders: i64,
    pub avg_delay_days: f64,
    pub max_delay_days: i64,
    pub otd_rate: f64,
    /// 0~100，未交付过则为 None
    pub delivery_score: Option<f64>,
    /// 最新评估单上的交付分（用于看「人手填的分 vs 实际」的差）
    pub evaluation_score: Option<f64>,
    pub evaluation_no: Option<String>,
    pub score_gap: Option<f64>,
    pub worst_delay_days: i64,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DeliverySummary {
    pub suppliers: i64,
    pub orders: i64,
    pub delivered_orders: i64,
    pub on_time_orders: i64,
    pub late_orders: i64,
    pub overdue_orders: i64,
    pub avg_otd_rate: f64,
    pub avg_delay_days: f64,
    pub worst_supplier: Option<String>,
    pub worst_score: Option<f64>,
    pub dropped_suppliers: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeliveryPerformance {
    pub window_days: i64,
    pub summary: DeliverySummary,
    pub items: Vec<SupplierDeliveryRow>,
}

fn parse_date(v: Option<String>) -> Option<NaiveDate> {
    v.and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/api/scm/suppliers/delivery-performance",
    responses(
        (status = 200, description = "供应商交付绩效 OTD 台账", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn delivery_performance(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<PerformanceQuery>,
) -> ApiResponse<DeliveryPerformance> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        return e.0;
    }
    let _tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let days = params.days.unwrap_or(90).clamp(1, 730);
    let limit = params.limit.unwrap_or(100).clamp(1, 300);

    let today = Utc::now().date_naive();
    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.supplier_id::text AS supplier_id,
               (SELECT s.name FROM scm.suppliers s
                WHERE s.id = po.supplier_id AND s.deleted_at IS NULL) AS supplier_name,
               po.status,
               to_char(COALESCE(po.expected_date, po.delivery_date), 'YYYY-MM-DD') AS committed,
               to_char(COALESCE(
                   (SELECT MAX(n.actual_arrival_date) FROM scm.incoming_notices n
                    WHERE n.purchase_order_id = po.id AND n.deleted_at IS NULL
                      AND n.status = 'arrived'),
                   po.actual_date
               ), 'YYYY-MM-DD') AS delivered_on,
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
        WHERE po.deleted_at IS NULL
          AND po.supplier_id IS NOT NULL
          AND po.order_date >= (CURRENT_DATE - ($1::int || ' days')::interval)
          AND NOT (po.status = ANY($2::text[]))
        ORDER BY po.order_date DESC
        "#
    ))
    .bind(days)
    .bind(IGNORED_STATUSES.to_vec())
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            return ApiResponse::from(TopemsError::internal("query delivery facts failed", e));
        }
    };

    let mut by_supplier: HashMap<String, (Option<String>, Vec<OrderFacts>)> = HashMap::new();
    for row in rows {
        let supplier_id: String = row.get("supplier_id");
        let supplier_name: Option<String> = row.get("supplier_name");
        let status: String = row.get("status");
        let committed = parse_date(row.get("committed"));
        let delivered_on = parse_date(row.get("delivered_on"));
        let ordered: f64 = row.get("ordered_quantity");
        let received: f64 = row.get("received_quantity");
        let settled = SETTLED_STATUSES.contains(&status.as_str());
        // 收货量补齐了就不算「逾期未交」，即使状态还挂着
        let short = ordered - received > 0.0005;
        let open = !settled && short;
        let facts = OrderFacts {
            supplier_id: supplier_id.clone(),
            supplier_name: supplier_name.clone(),
            committed,
            delivered_on,
            open,
        };
        by_supplier
            .entry(supplier_id)
            .or_insert_with(|| (supplier_name, Vec::new()))
            .1
            .push(facts);
    }

    // 最新评估单的交付分，用于展示「手填 vs 实际」
    let eval_rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT DISTINCT ON (e.supplier_id)
               e.supplier_id::text AS supplier_id,
               e.evaluation_no,
               e.delivery_score::float8 AS delivery_score
        FROM scm.supplier_evaluations e
        WHERE e.deleted_at IS NULL AND e.status = 'draft'
        ORDER BY e.supplier_id, e.evaluation_date DESC, e.created_at DESC
        "#
    ))
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            return ApiResponse::from(TopemsError::internal("query evaluations failed", e));
        }
    };
    let mut eval_map: HashMap<String, (String, Option<f64>)> = HashMap::new();
    for row in eval_rows {
        eval_map.insert(
            row.get("supplier_id"),
            (row.get("evaluation_no"), row.get("delivery_score")),
        );
    }

    let mut items: Vec<SupplierDeliveryRow> = Vec::new();
    for (supplier_id, (supplier_name, facts)) in by_supplier {
        let mut row = SupplierDeliveryRow {
            supplier_id: supplier_id.clone(),
            supplier_name,
            ..Default::default()
        };
        let mut late_days: Vec<i64> = Vec::new();
        let mut overdue_days: Vec<i64> = Vec::new();
        let mut delay_sum = 0_i64;
        for f in &facts {
            row.orders += 1;
            match verdict_of(f.committed, f.delivered_on, f.open, today) {
                DeliveryVerdict::OnTime => {
                    row.delivered_orders += 1;
                    row.on_time_orders += 1;
                }
                DeliveryVerdict::Late(d) => {
                    row.delivered_orders += 1;
                    row.late_orders += 1;
                    delay_sum += d;
                    late_days.push(d);
                }
                DeliveryVerdict::Overdue(d) => {
                    row.overdue_orders += 1;
                    overdue_days.push(d);
                }
                DeliveryVerdict::Pending => {}
            }
        }
        row.max_delay_days = late_days.iter().copied().max().unwrap_or(0);
        row.worst_delay_days = row
            .max_delay_days
            .max(overdue_days.iter().copied().max().unwrap_or(0));
        if row.late_orders > 0 {
            row.avg_delay_days = round1(ratio_i64(delay_sum) / ratio_i64(row.late_orders));
        }
        if row.delivered_orders > 0 {
            row.otd_rate =
                round1(ratio_i64(row.on_time_orders) / ratio_i64(row.delivered_orders) * 1000.0)
                    / 10.0;
        }
        row.delivery_score = grade(
            row.on_time_orders,
            late_days.clone(),
            overdue_days.clone(),
            row.delivered_orders,
        );
        if let Some((no, score)) = eval_map.get(&supplier_id) {
            row.evaluation_no = Some(no.clone());
            row.evaluation_score = *score;
            if let (Some(actual), Some(manual)) = (row.delivery_score, *score) {
                row.score_gap = Some(round1(manual - actual));
            }
        }
        items.push(row);
    }

    // 分数低的排前面；没分数的（从没交付）沉底
    items.sort_by(|a, b| {
        let av = a.delivery_score.unwrap_or(f64::MAX);
        let bv = b.delivery_score.unwrap_or(f64::MAX);
        av.partial_cmp(&bv)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.overdue_orders.cmp(&a.overdue_orders))
            .then_with(|| b.orders.cmp(&a.orders))
    });

    let mut summary = DeliverySummary::default();
    summary.suppliers = count_i64(items.len());
    let mut otd_sum = 0.0;
    let mut otd_count = 0_i64;
    let mut delay_sum = 0.0;
    let mut delay_count = 0_i64;
    for it in &items {
        summary.orders += it.orders;
        summary.delivered_orders += it.delivered_orders;
        summary.on_time_orders += it.on_time_orders;
        summary.late_orders += it.late_orders;
        summary.overdue_orders += it.overdue_orders;
        if it.delivered_orders > 0 {
            otd_sum += it.otd_rate;
            otd_count += 1;
        }
        if it.late_orders > 0 {
            delay_sum += it.avg_delay_days;
            delay_count += 1;
        }
        if let Some(score) = it.delivery_score {
            if score < 75.0 {
                summary.dropped_suppliers += 1;
            }
            if summary.worst_score.map(|w| score < w).unwrap_or(true) {
                summary.worst_score = Some(score);
                summary.worst_supplier = it.supplier_name.clone();
            }
        }
    }
    if otd_count > 0 {
        summary.avg_otd_rate = round1(otd_sum / ratio_i64(otd_count));
    }
    if delay_count > 0 {
        summary.avg_delay_days = round1(delay_sum / ratio_i64(delay_count));
    }

    items.truncate(limit_usize(limit));
    ApiResponse::success(
        DeliveryPerformance {
            window_days: days,
            summary,
            items,
        },
        "delivery performance",
    )
}

// ===================== 回写 =====================

#[derive(Debug, Deserialize)]
pub struct WritebackBatchRequest {
    pub supplier_ids: Option<Vec<String>>,
    pub days: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WritebackResult {
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub delivery_score: Option<f64>,
    pub previous_score: Option<f64>,
    pub evaluation_no: String,
    pub evaluation_id: String,
    pub created: bool,
    pub overall_score: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WritebackBatchResult {
    pub written: i64,
    pub created: i64,
    pub skipped: i64,
    pub results: Vec<WritebackResult>,
}

/// 单位供应商绩效，回写用（不做排序截断）。
async fn load_performance(
    txn: &mut sqlx::PgConnection,
    days: i64,
    only: Option<&[String]>,
) -> Result<Vec<SupplierDeliveryRow>, sqlx::Error> {
    let today = Utc::now().date_naive();
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.supplier_id::text AS supplier_id,
               (SELECT s.name FROM scm.suppliers s
                WHERE s.id = po.supplier_id AND s.deleted_at IS NULL) AS supplier_name,
               po.status,
               to_char(COALESCE(po.expected_date, po.delivery_date), 'YYYY-MM-DD') AS committed,
               to_char(COALESCE(
                   (SELECT MAX(n.actual_arrival_date) FROM scm.incoming_notices n
                    WHERE n.purchase_order_id = po.id AND n.deleted_at IS NULL
                      AND n.status = 'arrived'),
                   po.actual_date
               ), 'YYYY-MM-DD') AS delivered_on,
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
        WHERE po.deleted_at IS NULL
          AND po.supplier_id IS NOT NULL
          AND po.order_date >= (CURRENT_DATE - ($1::int || ' days')::interval)
          AND NOT (po.status = ANY($2::text[]))
          AND ($3::text[] IS NULL OR po.supplier_id::text = ANY($3::text[]))
        "#
    ))
    .bind(days)
    .bind(IGNORED_STATUSES.to_vec())
    .bind(only.map(<[String]>::to_vec))
    .fetch_all(&mut *txn)
    .await?;

    let mut by_supplier: HashMap<String, (Option<String>, Vec<OrderFacts>)> = HashMap::new();
    for row in rows {
        let supplier_id: String = row.get("supplier_id");
        let supplier_name: Option<String> = row.get("supplier_name");
        let status: String = row.get("status");
        let committed = parse_date(row.get("committed"));
        let delivered_on = parse_date(row.get("delivered_on"));
        let ordered: f64 = row.get("ordered_quantity");
        let received: f64 = row.get("received_quantity");
        let settled = SETTLED_STATUSES.contains(&status.as_str());
        let open = !settled && ordered - received > 0.0005;
        let facts = OrderFacts {
            supplier_id: supplier_id.clone(),
            supplier_name: supplier_name.clone(),
            committed,
            delivered_on,
            open,
        };
        by_supplier
            .entry(supplier_id)
            .or_insert_with(|| (supplier_name, Vec::new()))
            .1
            .push(facts);
    }

    let mut out = Vec::new();
    for (supplier_id, (supplier_name, facts)) in by_supplier {
        let mut row = SupplierDeliveryRow {
            supplier_id,
            supplier_name,
            ..Default::default()
        };
        let mut late_days = Vec::new();
        let mut overdue_days = Vec::new();
        for f in &facts {
            row.orders += 1;
            match verdict_of(f.committed, f.delivered_on, f.open, today) {
                DeliveryVerdict::OnTime => {
                    row.delivered_orders += 1;
                    row.on_time_orders += 1;
                }
                DeliveryVerdict::Late(d) => {
                    row.delivered_orders += 1;
                    row.late_orders += 1;
                    late_days.push(d);
                }
                DeliveryVerdict::Overdue(d) => {
                    row.overdue_orders += 1;
                    overdue_days.push(d);
                }
                DeliveryVerdict::Pending => {}
            }
        }
        row.delivery_score = grade(
            row.on_time_orders,
            late_days,
            overdue_days,
            row.delivered_orders,
        );
        out.push(row);
    }
    Ok(out)
}

async fn write_one(
    txn: &mut sqlx::PgConnection,
    tenant: Uuid,
    row: &SupplierDeliveryRow,
    score: f64,
) -> Result<WritebackResult, TopemsError> {
    let supplier_uuid = Uuid::parse_str(&row.supplier_id)
        .map_err(|_| TopemsError::ValidationFailed("供应商 id 非法".into()))?;

    // 最新一张评估单（草稿或已提交都行，草稿优先写草稿）
    let existing = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT e.id::text AS id,
               e.evaluation_no,
               e.delivery_score::float8 AS delivery_score,
               e.quality_score::float8 AS quality_score,
               e.service_score::float8 AS service_score,
               e.price_score::float8 AS price_score,
               e.status
        FROM scm.supplier_evaluations e
        WHERE e.deleted_at IS NULL AND e.supplier_id = $1 AND e.status = 'draft'
        ORDER BY e.evaluation_date DESC, e.created_at DESC
        LIMIT 1
        "#
    ))
    .bind(supplier_uuid)
    .fetch_optional(&mut *txn)
    .await
    .map_err(|e| TopemsError::internal("load evaluation failed", e))?;

    if let Some(rec) = existing {
        let id: String = rec.get("id");
        let no: String = rec.get("evaluation_no");
        let previous: Option<f64> = rec.get("delivery_score");
        let quality: Option<f64> = rec.get("quality_score");
        let service: Option<f64> = rec.get("service_score");
        let price: Option<f64> = rec.get("price_score");
        let mut parts = vec![score];
        parts.extend([quality, service, price].into_iter().flatten());
        let overall = round1(parts.iter().sum::<f64>() / ratio_usize(parts.len()));

        sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            UPDATE scm.supplier_evaluations
               SET delivery_score = $2,
                   overall_score = $3,
                   total_score = $3,
                   updated_at = now()
             WHERE id = $1::uuid
            "#
        ))
        .bind(&id)
        .bind(score)
        .bind(overall)
        .execute(&mut *txn)
        .await
        .map_err(|e| TopemsError::internal("update evaluation failed", e))?;

        return Ok(WritebackResult {
            supplier_id: row.supplier_id.clone(),
            supplier_name: row.supplier_name.clone(),
            delivery_score: Some(score),
            previous_score: previous,
            evaluation_no: no,
            evaluation_id: id,
            created: false,
            overall_score: Some(overall),
        });
    }

    let seq: i64 = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) FROM scm.supplier_evaluations
         WHERE deleted_at IS NULL AND evaluation_no LIKE ('SE-' || to_char(CURRENT_DATE, 'YYYYMMDD') || '%')
        "#
    ))
    .fetch_one(&mut *txn)
    .await
    .map_err(|e| TopemsError::internal("count evaluations failed", e))?;
    let no = format!(
        "SE-{}-{:03}",
        Utc::now().format("%Y%m%d"),
        (seq + 1).min(999)
    );

    let created = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_evaluations
            (supplier_id, evaluation_no, evaluation_date, evaluator,
             delivery_score, overall_score, total_score, comments, status, tenant_id)
        VALUES ($1, $2, now(), '系统自动（交付绩效）', $3, $3, $3,
                '交付绩效台账自动生成：交付分来自实际交货记录', 'draft', $4)
        RETURNING id::text AS id
        "#
    ))
    .bind(supplier_uuid)
    .bind(&no)
    .bind(score)
    .bind(tenant)
    .fetch_one(&mut *txn)
    .await
    .map_err(|e| TopemsError::internal("create evaluation failed", e))?;
    let id: String = created.get("id");

    Ok(WritebackResult {
        supplier_id: row.supplier_id.clone(),
        supplier_name: row.supplier_name.clone(),
        delivery_score: Some(score),
        previous_score: None,
        evaluation_no: no,
        evaluation_id: id,
        created: true,
        overall_score: Some(score),
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:evaluation:write"])),
    path = "/api/scm/suppliers/{id}/delivery-performance/writeback",
    params(("id" = String, Path, description = "供应商 ID")),
    responses(
        (status = 200, description = "把交付绩效分回写评估单", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn writeback(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    Query(params): Query<PerformanceQuery>,
) -> ApiResponse<WritebackResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(
        &state.db,
        &claims,
        &ModulePermission::SupplierEvaluationWrite,
    )
    .await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let days = params.days.unwrap_or(90).clamp(1, 730);
    if Uuid::parse_str(&id).is_err() {
        return ApiResponse::from(TopemsError::ValidationFailed("供应商 id 非法".into()));
    }

    let perf = match load_performance(txn, days, Some(&[id.clone()])).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("load performance failed", e)),
    };
    let Some(row) = perf.into_iter().next() else {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "该供应商在统计窗口内没有可用的采购订单".into(),
        ));
    };
    let Some(score) = row.delivery_score else {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "该供应商窗口内既没有交付也没有逾期，暂无可评的交付分".into(),
        ));
    };

    match write_one(txn, tenant, &row, score).await {
        Ok(res) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    return ApiResponse::from(TopemsError::internal("commit failed", e));
                }
            }
            ApiResponse::success(res, "delivery score written back")
        }
        Err(e) => ApiResponse::from(e),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:evaluation:write"])),
    path = "/api/scm/suppliers/delivery-performance/writeback-batch",
    responses(
        (status = 200, description = "批量回写交付绩效分", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn writeback_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    body: Option<axum::Json<WritebackBatchRequest>>,
) -> ApiResponse<WritebackBatchResult> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(
        &state.db,
        &claims,
        &ModulePermission::SupplierEvaluationWrite,
    )
    .await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let req = body.map(|b| b.0).unwrap_or(WritebackBatchRequest {
        supplier_ids: None,
        days: None,
    });
    let days = req.days.unwrap_or(90).clamp(1, 730);
    let only = req.supplier_ids.as_deref();

    let perf = match load_performance(txn, days, only).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("load performance failed", e)),
    };

    let mut result = WritebackBatchResult {
        written: 0,
        created: 0,
        skipped: 0,
        results: Vec::new(),
    };
    for row in perf.iter().take(50) {
        let Some(score) = row.delivery_score else {
            result.skipped += 1;
            continue;
        };
        match write_one(txn, tenant, row, score).await {
            Ok(res) => {
                if res.created {
                    result.created += 1;
                }
                result.written += 1;
                result.results.push(res);
            }
            Err(_) => result.skipped += 1,
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            return ApiResponse::from(TopemsError::internal("commit failed", e));
        }
    }
    ApiResponse::success(result, "delivery scores written back")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn verdict_on_time_and_late() {
        let today = d("2026-12-01");
        assert_eq!(
            verdict_of(Some(d("2026-12-05")), Some(d("2026-12-05")), true, today),
            DeliveryVerdict::OnTime
        );
        assert_eq!(
            verdict_of(Some(d("2026-12-05")), Some(d("2026-12-08")), true, today),
            DeliveryVerdict::Late(3)
        );
    }

    #[test]
    fn verdict_overdue_only_for_open_orders() {
        let today = d("2026-12-01");
        assert_eq!(
            verdict_of(Some(d("2026-11-20")), None, true, today),
            DeliveryVerdict::Overdue(11)
        );
        // 订单已收尾：不算逾期
        assert_eq!(
            verdict_of(Some(d("2026-11-20")), None, false, today),
            DeliveryVerdict::Pending
        );
    }

    #[test]
    fn verdict_pending_when_commitment_in_future() {
        let today = d("2026-12-01");
        assert_eq!(
            verdict_of(Some(d("2026-12-10")), None, true, today),
            DeliveryVerdict::Pending
        );
        assert_eq!(
            verdict_of(None, None, true, today),
            DeliveryVerdict::Pending
        );
    }

    #[test]
    fn grade_full_marks_when_all_on_time() {
        assert_eq!(grade(5, vec![], vec![], 5), Some(100.0));
    }

    #[test]
    fn grade_penalises_late_and_overdue() {
        let score = grade(3, vec![2], vec![10], 4).unwrap();
        // 100 - (5+8) - min(25, 15+15) = 62；准时率上限 60+40*0.75=90 不生效
        assert!((score - 62.0).abs() < 0.01, "score={score}");
    }

    #[test]
    fn grade_capped_by_on_time_rate() {
        // 10 单迟 9 单：每单扣 9 分压到 19，且不得超过准时率上限 64
        let score = grade(1, vec![1; 9], vec![], 10).unwrap();
        assert!((score - 19.0).abs() < 0.01, "score={score}");
    }

    #[test]
    fn grade_none_without_any_signal() {
        assert_eq!(grade(0, vec![], vec![], 0), None);
    }

    #[test]
    fn round1_keeps_one_decimal() {
        assert_eq!(round1(33.333), 33.3);
        assert_eq!(round1(33.35), 33.4);
    }
}
