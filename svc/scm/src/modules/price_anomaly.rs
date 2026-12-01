//! 物料价格异常监控与议价闭环（T88）。
//!
//! 采购最怕的不是「贵」，是「悄悄贵了」：同一个物料上次 400，这次 470，
//! 系统里没有任何一页把这两笔并排放着，等财务对账才发现已经多花了几十万。
//!
//! 这里做三件事：
//! 1. 台账：按物料把窗口内的成交价按时间排开，拿「最近一笔」跟「此前各笔的加权均价」
//!    比，涨幅超阈值就挂出来，并算出这次多花了多少钱（成交量 × 价差）；
//! 2. 立任务：异常一键转成议价任务（同一物料已有在谈任务不重复建），目标价回落到历史均价；
//! 3. 落价：谈成后登记成交价，算清省了多少，并把新价写回该供应商的物料报价
//!    （`scm.supplier_products.unit_price`），下次下单才不会还用老价。
//!
//! 口径：
//! - 只用已下达订单（draft / pending / rejected / cancelled 不算成交）；
//! - 物料以 `purchase_order_items.item_name` 标识（本库明细没有 material_code）；
//! - 基线 = 除最近一笔之外、窗口内其它成交的「数量加权均价」；
//!   只有一笔成交的物料没有基线，不参与异常判定（避免把首次采购当涨价）；
//! - 涨幅 =（最近价 - 基线）/ 基线；严重程度：>= 1.5 倍阈值算 high，>= 阈值算 watch。

use axum::{
    extract::{Extension, Path, Query, State},
    routing::{get, post},
    Router,
};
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
use crate::shared::cast::{count_i64, limit_usize, ratio_usize};
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

/// 未生效订单不算成交价。
const IGNORED_STATUSES: [&str; 4] = ["draft", "pending", "rejected", "cancelled"];

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/price-anomalies", get(price_anomalies))
        .route("/price-anomalies/tasks", get(list_tasks).post(create_tasks))
        .route("/price-anomalies/tasks/{id}/resolve", post(resolve_task))
        .route("/price-anomalies/tasks/{id}/waive", post(waive_task))
}

// ===================== 纯判定 =====================

/// 一条成交记录。
#[derive(Debug, Clone)]
pub struct Deal {
    pub price: f64,
    pub quantity: f64,
}

impl Deal {
    fn amount(&self) -> f64 {
        self.price * self.quantity
    }
}

/// 价格异常判定结果。
#[derive(Debug, Clone, PartialEq)]
pub struct Anomaly {
    pub baseline: f64,
    pub latest: f64,
    /// 百分比，正数为涨价
    pub deviation_pct: f64,
    /// 最近一笔成交量
    pub last_quantity: f64,
    /// 这次多花（少花为负）的钱
    pub impact: f64,
}

/// 数量加权均价。总量为 0 时退回算术平均。
#[must_use]
pub fn weighted_average(deals: &[Deal]) -> Option<f64> {
    if deals.is_empty() {
        return None;
    }
    let qty: f64 = deals.iter().map(|d| d.quantity).sum();
    if qty.abs() < 1e-9 {
        let sum: f64 = deals.iter().map(|d| d.price).sum();
        return Some(sum / ratio_usize(deals.len()));
    }
    let amount: f64 = deals.iter().map(Deal::amount).sum();
    Some(amount / qty)
}

/// 判定一组按时间升序排列的成交里，最后一笔是否异常。
///
/// `threshold_pct` 是告警阈值（正数，例如 10 表示涨 10%）。
#[must_use]
pub fn detect(deals: &[Deal], threshold_pct: f64) -> Option<Anomaly> {
    if deals.len() < 2 {
        return None;
    }
    let (latest, history) = deals.split_last()?;
    let baseline = weighted_average(history)?;
    if baseline.abs() < 1e-9 {
        return None;
    }
    let deviation = (latest.price - baseline) / baseline * 100.0;
    if deviation < threshold_pct {
        return None;
    }
    Some(Anomaly {
        baseline: round4(baseline),
        latest: round4(latest.price),
        deviation_pct: round2(deviation),
        last_quantity: latest.quantity,
        impact: round2((latest.price - baseline) * latest.quantity),
    })
}

/// 严重程度：high / watch。
#[must_use]
pub fn severity(deviation_pct: f64, threshold_pct: f64) -> &'static str {
    if deviation_pct >= threshold_pct * 1.5 {
        "high"
    } else {
        "watch"
    }
}

#[must_use]
pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[must_use]
pub fn round4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
}

// ===================== 台账 =====================

#[derive(Debug, Deserialize)]
pub struct AnomalyQuery {
    pub days: Option<i64>,
    pub threshold: Option<f64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnomalyRow {
    pub item_name: String,
    pub unit: Option<String>,
    pub baseline_price: f64,
    pub current_price: f64,
    pub deviation_pct: f64,
    pub last_quantity: f64,
    pub impact_amount: f64,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub last_order_no: Option<String>,
    pub last_deal_date: Option<String>,
    pub deal_count: i64,
    pub level: String,
    /// 该物料是否已有在谈任务
    pub task_id: Option<String>,
    pub task_no: Option<String>,
    pub task_status: Option<String>,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnomalySummary {
    pub materials: i64,
    pub high_cases: i64,
    pub watch_cases: i64,
    pub impact_amount: f64,
    pub avg_deviation_pct: f64,
    pub worst_item: Option<String>,
    pub worst_deviation_pct: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnomalyLedger {
    pub window_days: i64,
    pub threshold_pct: f64,
    pub summary: AnomalySummary,
    pub items: Vec<AnomalyRow>,
}

/// 计算异常台账（台账接口与批量立任务共用同一口径）。
async fn compute_anomalies(
    txn: &mut sqlx::PgConnection,
    days: i64,
    threshold: f64,
    limit: i64,
) -> Result<AnomalyLedger, sqlx::Error> {
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT i.item_name,
               i.unit,
               to_char(po.order_date, 'YYYY-MM-DD') AS deal_date,
               i.unit_price::float8 AS unit_price,
               i.quantity::float8 AS quantity,
               po.po_no,
               po.supplier_id::text AS supplier_id,
               (SELECT s.name FROM scm.suppliers s
                WHERE s.id = po.supplier_id AND s.deleted_at IS NULL) AS supplier_name
        FROM scm.purchase_order_items i
        JOIN scm.purchase_orders po ON po.id = i.order_id
        WHERE i.deleted_at IS NULL AND po.deleted_at IS NULL
          AND i.unit_price IS NOT NULL AND i.unit_price > 0
          AND po.order_date >= (CURRENT_DATE - ($1::int || ' days')::interval)
          AND NOT (po.status = ANY($2::text[]))
        ORDER BY i.item_name, po.order_date ASC, po.created_at ASC
        "#
    ))
    .bind(days)
    .bind(IGNORED_STATUSES.to_vec())
    .fetch_all(&mut *txn)
    .await?;

    struct Bucket {
        unit: Option<String>,
        deals: Vec<Deal>,
        last_supplier_id: Option<String>,
        last_supplier_name: Option<String>,
        last_order_no: Option<String>,
        last_date: Option<String>,
    }
    let mut buckets: HashMap<String, Bucket> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for row in rows {
        let item: String = row.get("item_name");
        let deal = Deal {
            price: row.get("unit_price"),
            quantity: row.get("quantity"),
        };
        let entry = buckets.entry(item.clone()).or_insert_with(|| {
            order.push(item.clone());
            Bucket {
                unit: None,
                deals: Vec::new(),
                last_supplier_id: None,
                last_supplier_name: None,
                last_order_no: None,
                last_date: None,
            }
        });
        if entry.unit.is_none() {
            entry.unit = row.get::<Option<String>, _>("unit");
        }
        entry.deals.push(deal);
        // 行按时间升序，最后赋值即「最近一笔」
        entry.last_supplier_id = row.get("supplier_id");
        entry.last_supplier_name = row.get("supplier_name");
        entry.last_order_no = row.get("po_no");
        entry.last_date = row.get("deal_date");
    }

    // 每个物料最近一条任务，用于标记「已有任务」/「再谈一次」
    let task_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT DISTINCT ON (item_name) id::text AS id, task_no, item_name, status
        FROM scm.price_negotiation_tasks
        WHERE deleted_at IS NULL
        ORDER BY item_name, created_at DESC
        "#
    ))
    .fetch_all(&mut *txn)
    .await?;
    let mut task_map: HashMap<String, (String, String, String)> = HashMap::new();
    for row in task_rows {
        task_map.insert(
            row.get("item_name"),
            (row.get("id"), row.get("task_no"), row.get("status")),
        );
    }

    let mut items: Vec<AnomalyRow> = Vec::new();
    for item in order {
        let Some(bucket) = buckets.remove(&item) else {
            continue;
        };
        let Some(anomaly) = detect(&bucket.deals, threshold) else {
            continue;
        };
        let mut row = AnomalyRow {
            item_name: item.clone(),
            unit: bucket.unit,
            baseline_price: anomaly.baseline,
            current_price: anomaly.latest,
            deviation_pct: anomaly.deviation_pct,
            last_quantity: anomaly.last_quantity,
            impact_amount: anomaly.impact,
            supplier_id: bucket.last_supplier_id,
            supplier_name: bucket.last_supplier_name,
            last_order_no: bucket.last_order_no,
            last_deal_date: bucket.last_date,
            deal_count: count_i64(bucket.deals.len()),
            level: severity(anomaly.deviation_pct, threshold).to_string(),
            ..Default::default()
        };
        if let Some((id, no, status)) = task_map.get(&item) {
            row.task_id = Some(id.clone());
            row.task_no = Some(no.clone());
            row.task_status = Some(status.clone());
        }
        items.push(row);
    }

    items.sort_by(|a, b| {
        b.impact_amount
            .partial_cmp(&a.impact_amount)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut summary = AnomalySummary::default();
    summary.materials = count_i64(items.len());
    let mut dev_sum = 0.0;
    for it in &items {
        summary.impact_amount += it.impact_amount;
        dev_sum += it.deviation_pct;
        if it.level == "high" {
            summary.high_cases += 1;
        } else {
            summary.watch_cases += 1;
        }
        if summary
            .worst_deviation_pct
            .map(|w| it.deviation_pct > w)
            .unwrap_or(true)
        {
            summary.worst_deviation_pct = Some(it.deviation_pct);
            summary.worst_item = Some(it.item_name.clone());
        }
    }
    summary.impact_amount = round2(summary.impact_amount);
    if !items.is_empty() {
        summary.avg_deviation_pct = round2(dev_sum / ratio_usize(items.len()));
    }

    items.truncate(limit_usize(limit));
    Ok(AnomalyLedger {
        window_days: days,
        threshold_pct: threshold,
        summary,
        items,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/price-anomalies",
    responses(
        (status = 200, description = "物料价格异常台账（偏离基准价的采购行）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn price_anomalies(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<AnomalyQuery>,
) -> ApiResponse<AnomalyLedger> {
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
    let days = params.days.unwrap_or(180).clamp(7, 1095);
    let threshold = params.threshold.unwrap_or(10.0).clamp(1.0, 200.0);
    let limit = params.limit.unwrap_or(100).clamp(1, 300);

    match compute_anomalies(txn, days, threshold, limit).await {
        Ok(ledger) => ApiResponse::success(ledger, "price anomalies"),
        Err(e) => ApiResponse::from(TopemsError::internal("query deal prices failed", e)),
    }
}

// ===================== 任务 =====================

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PriceTask {
    pub id: String,
    pub task_no: String,
    pub item_name: String,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub baseline_price: f64,
    pub current_price: f64,
    pub target_price: Option<f64>,
    pub achieved_price: Option<f64>,
    pub deviation_pct: f64,
    pub impact_amount: f64,
    pub last_quantity: f64,
    pub status: String,
    pub owner: Option<String>,
    pub remark: Option<String>,
    pub resolved_at: Option<String>,
    pub created_at: Option<String>,
    /// 办结时省下的钱（仅办结接口返回）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_amount: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTasksRequest {
    /// 指定物料；不传则把当前窗口内所有异常都立任务
    pub item_names: Option<Vec<String>>,
    pub days: Option<i64>,
    pub threshold: Option<f64>,
    pub owner: Option<String>,
    pub remark: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateTasksResult {
    pub created: i64,
    pub skipped: i64,
    pub tasks: Vec<PriceTask>,
}

fn parse_price_task(row: &sqlx::postgres::PgRow) -> PriceTask {
    PriceTask {
        id: row.get("id"),
        task_no: row.get("task_no"),
        item_name: row.get("item_name"),
        supplier_id: row.get("supplier_id"),
        supplier_name: row.get("supplier_name"),
        baseline_price: row.get("baseline_price"),
        current_price: row.get("current_price"),
        target_price: row.get("target_price"),
        achieved_price: row.get("achieved_price"),
        deviation_pct: row.get("deviation_pct"),
        impact_amount: row.get("impact_amount"),
        last_quantity: row.get("last_quantity"),
        status: row.get("status"),
        owner: row.get("owner"),
        remark: row.get("remark"),
        resolved_at: row.get("resolved_at"),
        created_at: row.get("created_at"),
        saved_amount: None,
    }
}

async fn list_tasks_inner(
    txn: &mut sqlx::PgConnection,
    status: Option<&str>,
) -> Result<Vec<PriceTask>, sqlx::Error> {
    let rows = match status {
        Some(st) => {
            sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                SELECT id::text AS id, task_no, item_name,
                       supplier_id::text AS supplier_id, supplier_name,
                       baseline_price::float8 AS baseline_price,
                       current_price::float8 AS current_price,
                       target_price::float8 AS target_price,
                       achieved_price::float8 AS achieved_price,
                       deviation_pct::float8 AS deviation_pct,
                       impact_amount::float8 AS impact_amount,
                       last_quantity::float8 AS last_quantity,
                       status, owner, remark,
                       to_char(resolved_at, 'YYYY-MM-DD HH24:MI') AS resolved_at,
                       to_char(created_at, 'YYYY-MM-DD HH24:MI') AS created_at
                FROM scm.price_negotiation_tasks
                WHERE deleted_at IS NULL AND status = $1
                ORDER BY created_at DESC LIMIT 200
                "#
            ))
            .bind(st)
            .fetch_all(&mut *txn)
            .await?
        }
        None => {
            sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                SELECT id::text AS id, task_no, item_name,
                       supplier_id::text AS supplier_id, supplier_name,
                       baseline_price::float8 AS baseline_price,
                       current_price::float8 AS current_price,
                       target_price::float8 AS target_price,
                       achieved_price::float8 AS achieved_price,
                       deviation_pct::float8 AS deviation_pct,
                       impact_amount::float8 AS impact_amount,
                       last_quantity::float8 AS last_quantity,
                       status, owner, remark,
                       to_char(resolved_at, 'YYYY-MM-DD HH24:MI') AS resolved_at,
                       to_char(created_at, 'YYYY-MM-DD HH24:MI') AS created_at
                FROM scm.price_negotiation_tasks
                WHERE deleted_at IS NULL
                ORDER BY (status IN ('resolved', 'waived')) ASC, created_at DESC LIMIT 200
                "#
            ))
            .fetch_all(&mut *txn)
            .await?
        }
    };
    Ok(rows.iter().map(parse_price_task).collect())
}

#[derive(Debug, Deserialize)]
pub struct TaskListQuery {
    pub status: Option<String>,
}

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TaskSummary {
    pub total: i64,
    pub open_count: i64,
    pub resolved_count: i64,
    pub waived_count: i64,
    pub open_impact_amount: f64,
    pub saved_amount: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskLedger {
    pub summary: TaskSummary,
    pub items: Vec<PriceTask>,
}

fn summarize_tasks(tasks: &[PriceTask]) -> TaskSummary {
    let mut s = TaskSummary::default();
    s.total = count_i64(tasks.len());
    for t in tasks {
        match t.status.as_str() {
            "resolved" => {
                s.resolved_count += 1;
                if let Some(a) = t.achieved_price {
                    s.saved_amount += (t.current_price - a) * t.last_quantity;
                }
            }
            "waived" => s.waived_count += 1,
            _ => {
                s.open_count += 1;
                s.open_impact_amount += t.impact_amount;
            }
        }
    }
    s.saved_amount = round2(s.saved_amount);
    s.open_impact_amount = round2(s.open_impact_amount);
    s
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/api/scm/price-anomalies/tasks",
    responses(
        (status = 200, description = "议价任务列表", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn list_tasks(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<TaskListQuery>,
) -> ApiResponse<TaskLedger> {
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
    match list_tasks_inner(txn, params.status.as_deref()).await {
        Ok(tasks) => {
            let summary = summarize_tasks(&tasks);
            ApiResponse::success(
                TaskLedger {
                    summary,
                    items: tasks,
                },
                "price negotiation tasks",
            )
        }
        Err(e) => ApiResponse::from(TopemsError::internal("list tasks failed", e)),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/price-anomalies/tasks",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "按异常行生成议价任务", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn create_tasks(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    body: Option<axum::Json<CreateTasksRequest>>,
) -> ApiResponse<CreateTasksResult> {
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
    let req = body.map(|b| b.0).unwrap_or(CreateTasksRequest {
        item_names: None,
        days: None,
        threshold: None,
        owner: None,
        remark: None,
    });
    let days = req.days.unwrap_or(180).clamp(7, 1095);
    let threshold = req.threshold.unwrap_or(10.0).clamp(1.0, 200.0);

    let ledger = match compute_anomalies(txn, days, threshold, 300).await {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("compute anomalies failed", e)),
    };
    let wanted: Option<Vec<String>> = req
        .item_names
        .filter(|v| !v.is_empty())
        .map(|v| v.into_iter().collect());

    let mut result = CreateTasksResult {
        created: 0,
        skipped: 0,
        tasks: Vec::new(),
    };
    for row in ledger.items {
        if let Some(ref wanted) = wanted {
            if !wanted.iter().any(|w| w == &row.item_name) {
                continue;
            }
        }
        // 同一物料已有在谈任务，不重复建
        if row.task_id.is_some() {
            result.skipped += 1;
            continue;
        }
        let seq: i64 = match sqlx::query_scalar(only_own_schema_query!(
            "scm",
            r#"
            SELECT COUNT(*) FROM scm.price_negotiation_tasks
             WHERE deleted_at IS NULL AND task_no LIKE ('PN-' || to_char(CURRENT_DATE, 'YYYYMMDD') || '%')
            "#
        ))
        .fetch_one(&mut **txn)
        .await
        {
            Ok(v) => v,
            Err(e) => return ApiResponse::from(TopemsError::internal("count tasks failed", e)),
        };
        let task_no = format!(
            "PN-{}-{:03}",
            chrono::Utc::now().format("%Y%m%d"),
            (seq + 1).min(999)
        );
        let supplier_uuid = row
            .supplier_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok());

        let inserted = match sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            INSERT INTO scm.price_negotiation_tasks
                (tenant_id, task_no, item_name, supplier_id, supplier_name,
                 baseline_price, current_price, target_price, deviation_pct,
                 impact_amount, last_quantity, status, owner, remark)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 'open', $12, $13)
            RETURNING id::text AS id
            "#
        ))
        .bind(tenant)
        .bind(&task_no)
        .bind(&row.item_name)
        .bind(supplier_uuid)
        .bind(&row.supplier_name)
        .bind(row.baseline_price)
        .bind(row.current_price)
        .bind(row.baseline_price)
        .bind(row.deviation_pct)
        .bind(row.impact_amount)
        .bind(row.last_quantity)
        .bind(&req.owner)
        .bind(&req.remark)
        .fetch_one(&mut **txn)
        .await
        {
            Ok(r) => r,
            Err(e) => return ApiResponse::from(TopemsError::internal("create task failed", e)),
        };
        let id: String = inserted.get("id");
        result.created += 1;
        result.tasks.push(PriceTask {
            id,
            task_no,
            item_name: row.item_name.clone(),
            supplier_id: row.supplier_id.clone(),
            supplier_name: row.supplier_name.clone(),
            baseline_price: row.baseline_price,
            current_price: row.current_price,
            target_price: Some(row.baseline_price),
            achieved_price: None,
            deviation_pct: row.deviation_pct,
            impact_amount: row.impact_amount,
            last_quantity: row.last_quantity,
            status: "open".to_string(),
            owner: req.owner.clone(),
            remark: req.remark.clone(),
            resolved_at: None,
            created_at: None,
            saved_amount: None,
        });
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            return ApiResponse::from(TopemsError::internal("commit failed", e));
        }
    }
    ApiResponse::success(result, "price negotiation tasks created")
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveRequest {
    pub achieved_price: Option<f64>,
    pub remark: Option<String>,
    pub owner: Option<String>,
}

async fn load_task(
    txn: &mut sqlx::PgConnection,
    id: Uuid,
) -> Result<Option<PriceTask>, sqlx::Error> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT id::text AS id, task_no, item_name,
               supplier_id::text AS supplier_id, supplier_name,
               baseline_price::float8 AS baseline_price,
               current_price::float8 AS current_price,
               target_price::float8 AS target_price,
               achieved_price::float8 AS achieved_price,
               deviation_pct::float8 AS deviation_pct,
               impact_amount::float8 AS impact_amount,
               last_quantity::float8 AS last_quantity,
               status, owner, remark,
               to_char(resolved_at, 'YYYY-MM-DD HH24:MI') AS resolved_at,
               to_char(created_at, 'YYYY-MM-DD HH24:MI') AS created_at
        FROM scm.price_negotiation_tasks
        WHERE deleted_at IS NULL AND id = $1
        "#
    ))
    .bind(id)
    .fetch_optional(&mut *txn)
    .await?;
    Ok(row.as_ref().map(parse_price_task))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/price-anomalies/tasks/{id}/resolve",
    params(("id" = String, Path, description = "任务 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "议价完成，回填议价后价格", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn resolve_task(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    body: Option<axum::Json<ResolveRequest>>,
) -> ApiResponse<PriceTask> {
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
    let _tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let task_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("任务 id 非法".into())),
    };
    let task = match load_task(txn, task_uuid).await {
        Ok(Some(t)) => t,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("议价任务不存在".into()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load task failed", e)),
    };
    if task.status == "resolved" || task.status == "waived" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "任务已办结或已放弃，无需重复处理".into(),
        ));
    }
    let req = body.map(|b| b.0).unwrap_or(ResolveRequest {
        achieved_price: None,
        remark: None,
        owner: None,
    });

    // 谈成的价：不填就按目标价（历史均价）算
    let achieved = req
        .achieved_price
        .filter(|v| *v > 0.0)
        .unwrap_or_else(|| task.target_price.unwrap_or(task.baseline_price));
    if achieved <= 0.0 {
        return ApiResponse::from(TopemsError::ValidationFailed("成交价必须大于 0".into()));
    }
    let saved = round2((task.current_price - achieved) * task.last_quantity);

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.price_negotiation_tasks
           SET status = 'resolved',
               achieved_price = $2,
               remark = COALESCE($3, remark),
               owner = COALESCE($4, owner),
               resolved_at = now(),
               updated_at = now()
         WHERE id = $1::uuid
        RETURNING id::text AS id
        "#
    ))
    .bind(task_uuid)
    .bind(achieved)
    .bind(&req.remark)
    .bind(&req.owner)
    .execute(&mut **txn)
    .await;
    if let Err(e) = updated {
        return ApiResponse::from(TopemsError::internal("update task failed", e));
    }

    // 新价写回该供应商的物料报价，下次下单才不会还按老价
    let mut price_written = 0_u64;
    if achieved > 0.0 {
        let write = sqlx::query(only_own_schema_query!(
            "scm",
            r#"
            UPDATE scm.supplier_products
               SET unit_price = $2, updated_at = now()
             WHERE deleted_at IS NULL
               AND name = $1
               AND ($3::uuid IS NULL OR supplier_id = $3::uuid)
            "#
        ))
        .bind(&task.item_name)
        .bind(achieved)
        .bind(
            task.supplier_id
                .as_deref()
                .and_then(|s| Uuid::parse_str(s).ok()),
        )
        .execute(&mut **txn)
        .await;
        if let Ok(r) = write {
            price_written = r.rows_affected();
        }
    }

    let mut final_task = match load_task(txn, task_uuid).await {
        Ok(Some(t)) => t,
        Ok(None) => return ApiResponse::from(TopemsError::internal("task vanished", "reload")),
        Err(e) => return ApiResponse::from(TopemsError::internal("reload task failed", e)),
    };
    final_task.saved_amount = Some(saved);
    final_task.remark = Some(match price_written {
        0 => format!(
            "{}（成交价已登记；未找到该供应商的物料报价，未回写报价）",
            final_task.remark.unwrap_or_default()
        ),
        _ => format!(
            "{}（成交价已登记，并回写 {} 条物料报价）",
            final_task.remark.unwrap_or_default(),
            price_written
        ),
    });

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            return ApiResponse::from(TopemsError::internal("commit failed", e));
        }
    }
    ApiResponse::success(final_task, "price negotiation resolved")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/api/scm/price-anomalies/tasks/{id}/waive",
    params(("id" = String, Path, description = "任务 ID")),
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "放弃议价任务（留原因）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/sourcing"
)]
pub async fn waive_task(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<String>,
    body: Option<axum::Json<ResolveRequest>>,
) -> ApiResponse<PriceTask> {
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
    let _tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let task_uuid = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("任务 id 非法".into())),
    };
    let task = match load_task(txn, task_uuid).await {
        Ok(Some(t)) => t,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("议价任务不存在".into()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("load task failed", e)),
    };
    if task.status == "resolved" || task.status == "waived" {
        return ApiResponse::from(TopemsError::ValidationFailed("任务已处理".into()));
    }
    let req = body.map(|b| b.0).unwrap_or(ResolveRequest {
        achieved_price: None,
        remark: None,
        owner: None,
    });
    let res = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.price_negotiation_tasks
           SET status = 'waived', resolved_at = now(), updated_at = now(),
               remark = COALESCE($2, remark),
               owner = COALESCE($3, owner)
         WHERE id = $1::uuid
        "#
    ))
    .bind(task_uuid)
    .bind(&req.remark)
    .bind(&req.owner)
    .execute(&mut **txn)
    .await;
    if let Err(e) = res {
        return ApiResponse::from(TopemsError::internal("waive task failed", e));
    }
    let final_task = match load_task(txn, task_uuid).await {
        Ok(Some(t)) => t,
        _ => return ApiResponse::from(TopemsError::internal("reload task failed", "reload")),
    };
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            return ApiResponse::from(TopemsError::internal("commit failed", e));
        }
    }
    ApiResponse::success(final_task, "price negotiation waived")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(price: f64, qty: f64) -> Deal {
        Deal {
            price,
            quantity: qty,
        }
    }

    #[test]
    fn weighted_average_uses_quantity() {
        let deals = vec![d(100.0, 10.0), d(200.0, 30.0)];
        // (1000 + 6000) / 40 = 175
        assert!((weighted_average(&deals).unwrap() - 175.0).abs() < 1e-9);
    }

    #[test]
    fn weighted_average_falls_back_to_mean_on_zero_qty() {
        let deals = vec![d(100.0, 0.0), d(200.0, 0.0)];
        assert!((weighted_average(&deals).unwrap() - 150.0).abs() < 1e-9);
        assert_eq!(weighted_average(&[]), None);
    }

    #[test]
    fn detect_flags_price_jump() {
        let deals = vec![
            d(400.0, 10.0),
            d(410.0, 10.0),
            d(405.0, 20.0),
            d(470.0, 5.0),
        ];
        let a = detect(&deals, 10.0).unwrap();
        // 基线 = (4000+4100+8100)/40 = 405
        assert!(
            (a.baseline - 405.0).abs() < 0.001,
            "baseline={}",
            a.baseline
        );
        assert!(
            (a.deviation_pct - 16.05).abs() < 0.02,
            "pct={}",
            a.deviation_pct
        );
        assert!((a.impact - 325.0).abs() < 0.01, "impact={}", a.impact);
    }

    #[test]
    fn detect_ignores_small_moves() {
        let deals = vec![d(100.0, 10.0), d(105.0, 10.0)];
        assert!(detect(&deals, 10.0).is_none());
    }

    #[test]
    fn detect_needs_history() {
        assert!(detect(&[d(100.0, 10.0)], 10.0).is_none());
        assert!(detect(&[], 10.0).is_none());
    }

    #[test]
    fn detect_handles_price_drop_as_no_anomaly() {
        let deals = vec![d(500.0, 10.0), d(400.0, 10.0)];
        assert!(detect(&deals, 10.0).is_none(), "降价不该报异常");
    }

    #[test]
    fn severity_splits_at_one_and_a_half_threshold() {
        assert_eq!(severity(15.0, 10.0), "high");
        assert_eq!(severity(14.9, 10.0), "watch");
        assert_eq!(severity(10.0, 10.0), "watch");
    }

    #[test]
    fn round_helpers_are_stable() {
        assert_eq!(round2(16.049), 16.05);
        assert_eq!(round4(405.00499), 405.005);
    }
}
