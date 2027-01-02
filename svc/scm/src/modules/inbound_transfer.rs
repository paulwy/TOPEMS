//! 已审批订单转入库单的落地体检与批量转单（T140）
//!
//! `POST /sync/purchase-order/{id}/to-inbound` 本身是完整的：锁单防重、要求
//! `approved`、要求至少一行明细、按 `purchase_order_id` 判重、写快照后回写
//! `confirmed`。但前端只有一个「转入库单」的行按钮，人工一张张点；点失败以后
//! 只有 `sync_retry_count` / `sync_error` 两个字段躺在库里，页头「转单失败 0」
//! 也看不出是没失败还是没人点过。
//!
//! 更常见的一类脏数据是：订单状态已经是 `confirmed`、`inbound_order_id` 有值，
//! 但 `wms_inbound_order_snapshots` 里找不到对应快照（历史手工改状态、早期
//! 判重键写错留下的）。这类单在收货台永远等不到货，页面上却显示「已转入库」。
//!
//! 所以这里做两件事：
//!   * `GET  /purchase-orders/transfer-board?only=risk|all`
//!     把 approved / confirmed 单逐张归入 待转 / 待重试 / 先修 / 已转 / 数据不一致，
//!     带上次失败原因、重试次数、明细行数与数量合计、入库单号；
//!   * `POST /purchase-orders/transfer-batch {orderIds?, dryRun?, warehouseId?}`
//!     对「待转 / 待重试」批量转单，**复用**单张那条链路的内部实现，
//!     每张单一个保存点，一张失败不拖累其余。

use axum::{
    extract::{Extension, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use topems_shared_event::InboundOrderRequestedPayload;
use uuid::Uuid;

use super::data_sync::{create_inbound_from_purchase_internal, emit_inbound_after_commit};
use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

/// 一次最多转这么多张：转单会生成入库单并发事件，手滑代价不小。
const TRANSFER_LIMIT: usize = 50;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/transfer-board", get(board))
        .route("/purchase-orders/transfer-batch", post(transfer_batch))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransferAction {
    /// 可以转
    Transfer,
    /// 上次失败过，可以重试
    Retry,
    /// 有硬挡，先修
    Fix,
    /// 已经转了
    Done,
    /// 状态说转了，但快照找不到
    Broken,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferRow {
    pub order_id: String,
    pub po_no: String,
    pub status: String,
    pub supplier_name: Option<String>,
    pub supplier_status: Option<String>,
    pub frozen: bool,
    pub expected_date: Option<String>,
    pub days_to_deliver: Option<i64>,
    pub total_amount: f64,
    pub item_count: i64,
    pub quantity_total: f64,
    pub line_amount: f64,
    pub inbound_order_number: Option<String>,
    pub inbound_status: Option<String>,
    pub transferred_at: Option<String>,
    pub failed_before: i64,
    pub last_error: Option<String>,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    pub can_transfer: bool,
    pub next_action: TransferAction,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferBoard {
    pub rows: Vec<TransferRow>,
    pub total: i64,
    pub ready: i64,
    pub retry: i64,
    pub fix: i64,
    pub done: i64,
    pub broken: i64,
    pub ready_quantity: f64,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    #[serde(default)]
    pub only: Option<String>,
}

#[derive(Debug, FromRow)]
struct OrderRow {
    id: Uuid,
    po_no: String,
    status: String,
    supplier_name: Option<String>,
    supplier_status: Option<String>,
    frozen: bool,
    expected_date: Option<DateTime<Utc>>,
    total_amount: f64,
    inbound_order_id: Option<Uuid>,
    inbound_order_number: Option<String>,
    sync_retry_count: i32,
    sync_error: Option<String>,
    item_count: i64,
    quantity_total: f64,
    line_amount: f64,
    has_snapshot: bool,
    snapshot_status: Option<String>,
    snapshot_received_at: Option<DateTime<Utc>>,
}

fn round2(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return 0.0;
    }
    (v * 100.0).round() / 100.0
}

/// 逐单给出结论。`has_snapshot` 是「入库单快照真的存在」。
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn evaluate(
    status: &str,
    item_count: i64,
    quantity_total: f64,
    total_amount: f64,
    line_amount: f64,
    has_snapshot: bool,
    retry_count: i32,
    supplier_status: Option<&str>,
    frozen: bool,
    expected_date: Option<NaiveDate>,
    today: NaiveDate,
) -> (Vec<String>, Vec<String>, TransferAction) {
    let mut blockers = Vec::new();
    let mut warnings = Vec::new();

    if status == "confirmed" {
        if has_snapshot {
            return (blockers, warnings, TransferAction::Done);
        }
        blockers.push("订单状态是已转入库，但入库单快照查不到，需人工核对".to_string());
        return (blockers, warnings, TransferAction::Broken);
    }

    // approved
    if item_count == 0 {
        blockers.push("没有明细行，后端会直接拒单".to_string());
    }
    if quantity_total <= 0.0 {
        blockers.push("明细数量合计为 0，转出来也收不出数".to_string());
    }
    let gap = round2(line_amount - total_amount);
    if item_count > 0 && gap.abs() > 0.01 {
        warnings.push(format!(
            "明细合计 {:.2} 与表头 {:.2} 差 {:.2}",
            line_amount, total_amount, gap
        ));
    }
    match supplier_status {
        None => warnings.push("供应商在主档里查不到".to_string()),
        Some("active") => {}
        Some(other) => warnings.push(format!("供应商状态是 {other}，收货时可能对不上")),
    }
    if frozen {
        warnings.push("供应商仍在冻结中，货到了也别急着收".to_string());
    }
    if let Some(d) = expected_date {
        let left = (d - today).num_days();
        if left < 0 {
            warnings.push(format!("交期已过 {} 天", -left));
        } else if left < 3 {
            warnings.push(format!("离交期只剩 {left} 天"));
        }
    }

    let action = if !blockers.is_empty() {
        TransferAction::Fix
    } else if retry_count > 0 {
        TransferAction::Retry
    } else {
        TransferAction::Transfer
    };

    (blockers, warnings, action)
}

fn hint_for(action: TransferAction, qty: f64, warnings: &[String]) -> String {
    match action {
        TransferAction::Fix => "先补明细，再转".to_string(),
        TransferAction::Broken => "状态与入库单对不上，先人工核对".to_string(),
        TransferAction::Done => "已转入库单".to_string(),
        TransferAction::Retry => {
            format!("上次失败过，可重试（{} 件）", round2(qty))
        }
        TransferAction::Transfer => {
            if warnings.is_empty() {
                format!("{} 件，可以直接转", round2(qty))
            } else {
                warnings
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "可以直接转".to_string())
            }
        }
    }
}

fn board_hint(total: i64, ready: i64, retry: i64, fix: i64, done: i64, broken: i64) -> String {
    if total == 0 {
        return "没有待转入库的订单".to_string();
    }
    let mut parts = vec![format!("{total} 张已审批/已转单订单")];
    if ready > 0 {
        parts.push(format!("{ready} 张待转"));
    }
    if retry > 0 {
        parts.push(format!("{retry} 张待重试"));
    }
    if fix > 0 {
        parts.push(format!("{fix} 张转不了"));
    }
    if broken > 0 {
        parts.push(format!("{broken} 张状态与入库单不一致"));
    }
    if done > 0 {
        parts.push(format!("{done} 张已转"));
    }
    parts.join("，")
}

pub(crate) async fn load_rows(
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    db: &topems_shared_db::Db,
    tenant: Uuid,
) -> Result<Vec<TransferRow>, sqlx::Error> {
    let mut scope = db.scope_with(txn).await.map_err(|e| {
        tracing::error!("建立待转单查询作用域失败: {}", e);
        e
    })?;
    let orders = sqlx::query_as::<_, OrderRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.id, po.po_no, po.status,
               s.name AS supplier_name, s.status AS supplier_status,
               EXISTS (
                   SELECT 1 FROM scm.supplier_freeze_records f
                   WHERE f.supplier_id = po.supplier_id AND f.deleted_at IS NULL
                     AND f.status <> 'released'
               ) AS frozen,
               po.expected_date,
               COALESCE(po.total_amount, 0)::float8 AS total_amount,
               po.inbound_order_id, po.inbound_order_number,
               po.sync_retry_count,
               po.sync_error,
               COALESCE(it.cnt, 0)::bigint AS item_count,
               COALESCE(it.qty, 0)::float8 AS quantity_total,
               COALESCE(it.amt, 0)::float8 AS line_amount,
               (sn.id IS NOT NULL) AS has_snapshot,
               sn.status AS snapshot_status,
               sn.received_at AS snapshot_received_at
        FROM scm.purchase_orders po
        LEFT JOIN scm.suppliers s ON s.id = po.supplier_id
        LEFT JOIN LATERAL (
            SELECT COUNT(*) AS cnt, SUM(i.quantity) AS qty, SUM(i.total_price) AS amt
            FROM scm.purchase_order_items i
            WHERE i.order_id = po.id AND i.deleted_at IS NULL
        ) it ON TRUE
        LEFT JOIN LATERAL (
            SELECT sn.id, sn.status, sn.received_at
            FROM scm.wms_inbound_order_snapshots sn
            WHERE sn.purchase_order_id = po.id AND sn.deleted_at IS NULL
            ORDER BY sn.created_at
            LIMIT 1
        ) sn ON TRUE
        WHERE po.deleted_at IS NULL AND po.tenant_id = $1::uuid
          AND po.status IN ('approved', 'confirmed')
        ORDER BY (po.status = 'approved') DESC, po.expected_date NULLS LAST, po.created_at
        LIMIT 200
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut scope)
    .await?;

    let today = Utc::now().date_naive();
    let mut out = Vec::with_capacity(orders.len());
    for o in orders {
        let expected_date = o.expected_date.map(|d| d.date_naive());
        let (blockers, warnings, action) = evaluate(
            &o.status,
            o.item_count,
            o.quantity_total,
            o.total_amount,
            o.line_amount,
            o.has_snapshot,
            o.sync_retry_count,
            o.supplier_status.as_deref(),
            o.frozen,
            expected_date,
            today,
        );

        let can_transfer = matches!(action, TransferAction::Transfer | TransferAction::Retry);
        let hint = hint_for(action, o.quantity_total, &warnings);
        out.push(TransferRow {
            order_id: o.id.to_string(),
            po_no: o.po_no,
            status: o.status,
            supplier_name: o.supplier_name,
            supplier_status: o.supplier_status,
            frozen: o.frozen,
            expected_date: expected_date.map(|d| d.format("%Y-%m-%d").to_string()),
            days_to_deliver: expected_date.map(|d| (d - today).num_days()),
            total_amount: round2(o.total_amount),
            item_count: o.item_count,
            quantity_total: round2(o.quantity_total),
            line_amount: round2(o.line_amount),
            inbound_order_number: o.inbound_order_number,
            inbound_status: o.snapshot_status,
            transferred_at: o
                .snapshot_received_at
                .map(|d| d.format("%Y-%m-%d %H:%M").to_string()),
            failed_before: i64::from(o.sync_retry_count),
            last_error: o.sync_error,
            blockers,
            warnings,
            can_transfer,
            next_action: action,
            hint,
        });
    }

    Ok(out)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/transfer-board",
    responses(
        (status = 200, description = "采购申请待转单看板", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_inbound_transfer_board",
    tag = "SCM/purchase"
)]
pub async fn board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<TransferBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(t) => t,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut rows = match load_rows(txn, &state.db, tenant).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询待转单订单失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询待转单订单失败", e));
        }
    };

    let total = count_i64(rows.len());
    let ready = count_i64(
        rows.iter()
            .filter(|r| r.next_action == TransferAction::Transfer)
            .count(),
    );
    let retry = count_i64(
        rows.iter()
            .filter(|r| r.next_action == TransferAction::Retry)
            .count(),
    );
    let fix = count_i64(
        rows.iter()
            .filter(|r| r.next_action == TransferAction::Fix)
            .count(),
    );
    let done = count_i64(
        rows.iter()
            .filter(|r| r.next_action == TransferAction::Done)
            .count(),
    );
    let broken = count_i64(
        rows.iter()
            .filter(|r| r.next_action == TransferAction::Broken)
            .count(),
    );
    let ready_quantity = round2(
        rows.iter()
            .filter(|r| r.can_transfer)
            .map(|r| r.quantity_total)
            .sum(),
    );
    let hint = board_hint(total, ready, retry, fix, done, broken);

    if q.only.as_deref() == Some("risk") {
        rows.retain(|r| {
            !matches!(
                r.next_action,
                TransferAction::Transfer | TransferAction::Done
            )
        });
    }

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    ApiResponse::success(
        TransferBoard {
            total,
            ready,
            retry,
            fix,
            done,
            broken,
            ready_quantity,
            rows,
            hint,
        },
        "转单体检",
    )
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TransferBatchRequest {
    #[serde(default)]
    pub order_ids: Option<Vec<String>>,
    #[serde(default)]
    pub dry_run: Option<bool>,
    #[serde(default)]
    pub warehouse_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferResult {
    pub order_id: String,
    pub po_no: String,
    pub quantity: f64,
    pub ok: bool,
    pub inbound_order_number: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferSummary {
    pub requested: i64,
    pub transferred: i64,
    pub skipped: i64,
    pub dry_run: bool,
    pub results: Vec<TransferResult>,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/transfer-batch",
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "采购申请批量转采购订单", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_inbound_transfer_transfer_batch",
    tag = "SCM/purchase"
)]
pub async fn transfer_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<TransferBatchRequest>,
) -> ApiResponse<TransferSummary> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(t) => t,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let warehouse_id = req
        .warehouse_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok());
    let dry_run = req.dry_run.unwrap_or(false);
    let wanted = req
        .order_ids
        .as_ref()
        .map(|v| v.iter().map(|s| s.trim().to_string()).collect::<Vec<_>>());

    let rows = match load_rows(txn, &state.db, tenant).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询待转单订单失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询待转单订单失败", e));
        }
    };

    let mut results: Vec<TransferResult> = Vec::new();
    let mut transferred = 0_i64;
    let mut skipped = 0_i64;
    let mut events: Vec<InboundOrderRequestedPayload> = Vec::new();

    for row in &rows {
        if results.len() >= TRANSFER_LIMIT {
            break;
        }
        if let Some(list) = &wanted {
            if !list.iter().any(|v| v == &row.order_id || v == &row.po_no) {
                continue;
            }
        } else if !row.can_transfer {
            continue;
        }

        if !row.can_transfer {
            skipped += 1;
            results.push(TransferResult {
                order_id: row.order_id.clone(),
                po_no: row.po_no.clone(),
                quantity: row.quantity_total,
                ok: false,
                inbound_order_number: None,
                reason: row
                    .blockers
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "体检未通过".to_string()),
            });
            continue;
        }

        if dry_run {
            transferred += 1;
            results.push(TransferResult {
                order_id: row.order_id.clone(),
                po_no: row.po_no.clone(),
                quantity: row.quantity_total,
                ok: true,
                inbound_order_number: None,
                reason: "可转（试算未落库）".to_string(),
            });
            continue;
        }

        let order_id = match Uuid::parse_str(&row.order_id) {
            Ok(v) => v,
            Err(_) => {
                skipped += 1;
                results.push(TransferResult {
                    order_id: row.order_id.clone(),
                    po_no: row.po_no.clone(),
                    quantity: row.quantity_total,
                    ok: false,
                    inbound_order_number: None,
                    reason: "订单 id 不合法".to_string(),
                });
                continue;
            }
        };

        // 每张单一个保存点：单条失败只回滚这一条。
        if let Err(e) = sqlx::query("SAVEPOINT purchase_transfer_item")
            .execute(&mut **txn)
            .await
        {
            return ApiResponse::from(TopemsError::internal("创建保存点失败", e));
        }

        let (resp, to_emit, insert_error) = create_inbound_from_purchase_internal(
            &state,
            order_id,
            warehouse_id,
            None,
            tenant,
            &mut *txn,
        )
        .await;

        let ok = insert_error.is_none() && resp.success;
        if ok {
            if let Err(e) = sqlx::query("RELEASE SAVEPOINT purchase_transfer_item")
                .execute(&mut **txn)
                .await
            {
                return ApiResponse::from(TopemsError::internal("释放保存点失败", e));
            }
            if let Some(ev) = to_emit {
                events.push(ev);
            }
            transferred += 1;
            results.push(TransferResult {
                order_id: row.order_id.clone(),
                po_no: row.po_no.clone(),
                quantity: row.quantity_total,
                ok: true,
                inbound_order_number: Some(format!("INB-{}", row.po_no)),
                reason: "已转入库".to_string(),
            });
        } else {
            if let Err(e) = sqlx::query("ROLLBACK TO SAVEPOINT purchase_transfer_item")
                .execute(&mut **txn)
                .await
            {
                tracing::error!("回滚保存点失败: {}", e);
                return ApiResponse::from(TopemsError::internal("回滚保存点失败", e));
            }
            skipped += 1;
            results.push(TransferResult {
                order_id: row.order_id.clone(),
                po_no: row.po_no.clone(),
                quantity: row.quantity_total,
                ok: false,
                inbound_order_number: None,
                reason: insert_error.unwrap_or_else(|| resp.message.clone()),
            });
        }
    }

    if let (Some(list), true) = (&wanted, results.is_empty()) {
        return ApiResponse::bad_request(&format!(
            "指定的 {} 张订单都不在「已审批 / 已转单」范围里",
            list.len()
        ));
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }
    for ev in events {
        emit_inbound_after_commit(&state, Some(ev)).await;
    }

    let hint = if results.is_empty() {
        "没有可转的订单".to_string()
    } else if dry_run {
        format!("试算：{transferred} 张可转，{skipped} 张会被挡下")
    } else if transferred == 0 {
        format!("没有转成，{skipped} 张被挡下，先看原因")
    } else if skipped > 0 {
        format!("转出 {transferred} 张，{skipped} 张被挡下")
    } else {
        format!("转出 {transferred} 张")
    };

    ApiResponse::success(
        TransferSummary {
            requested: count_i64(results.len()),
            transferred,
            skipped,
            dry_run,
            results,
            hint,
        },
        "批量转入库完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn ok_order() -> (Vec<String>, Vec<String>, TransferAction) {
        evaluate(
            "approved",
            2,
            120.0,
            1000.0,
            1000.0,
            false,
            0,
            Some("active"),
            false,
            Some(day(2026, 12, 20)),
            day(2026, 12, 2),
        )
    }

    #[test]
    fn clean_approved_is_transferable() {
        let (b, w, a) = ok_order();
        assert!(b.is_empty() && w.is_empty());
        assert_eq!(a, TransferAction::Transfer);
    }

    #[test]
    fn shell_order_cannot_transfer() {
        let (b, _, a) = evaluate(
            "approved",
            0,
            0.0,
            0.0,
            0.0,
            false,
            0,
            Some("active"),
            false,
            None,
            day(2026, 12, 2),
        );
        assert!(b.iter().any(|s| s.contains("没有明细")));
        assert_eq!(a, TransferAction::Fix);
    }

    #[test]
    fn zero_quantity_cannot_transfer() {
        let (b, _, a) = evaluate(
            "approved",
            1,
            0.0,
            10.0,
            10.0,
            false,
            0,
            Some("active"),
            false,
            None,
            day(2026, 12, 2),
        );
        assert!(b.iter().any(|s| s.contains("数量合计为 0")));
        assert_eq!(a, TransferAction::Fix);
    }

    #[test]
    fn retry_count_marks_retry() {
        let (b, _, a) = evaluate(
            "approved",
            1,
            10.0,
            100.0,
            100.0,
            false,
            2,
            Some("active"),
            false,
            None,
            day(2026, 12, 2),
        );
        assert!(b.is_empty());
        assert_eq!(a, TransferAction::Retry);
    }

    #[test]
    fn confirmed_with_snapshot_is_done() {
        let (_, _, a) = evaluate(
            "confirmed",
            1,
            10.0,
            100.0,
            100.0,
            true,
            0,
            Some("active"),
            false,
            None,
            day(2026, 12, 2),
        );
        assert_eq!(a, TransferAction::Done);
    }

    #[test]
    fn confirmed_without_snapshot_is_broken() {
        let (b, _, a) = evaluate(
            "confirmed",
            1,
            10.0,
            100.0,
            100.0,
            false,
            0,
            Some("active"),
            false,
            None,
            day(2026, 12, 2),
        );
        assert!(b.iter().any(|s| s.contains("快照查不到")));
        assert_eq!(a, TransferAction::Broken);
    }

    #[test]
    fn frozen_supplier_only_warns() {
        let (b, w, a) = evaluate(
            "approved",
            1,
            10.0,
            100.0,
            100.0,
            false,
            0,
            Some("active"),
            true,
            Some(day(2026, 12, 20)),
            day(2026, 12, 2),
        );
        assert!(b.is_empty());
        assert!(w.iter().any(|s| s.contains("冻结")));
        assert_eq!(a, TransferAction::Transfer);
    }

    #[test]
    fn overdue_delivery_warns() {
        let (_, w, _) = evaluate(
            "approved",
            1,
            10.0,
            100.0,
            100.0,
            false,
            0,
            Some("active"),
            false,
            Some(day(2026, 11, 28)),
            day(2026, 12, 2),
        );
        assert!(w.iter().any(|s| s.contains("交期已过 4 天")));
    }

    #[test]
    fn board_hint_lists_buckets() {
        let h = board_hint(9, 5, 1, 2, 1, 0);
        assert!(h.contains("待转"));
        assert!(h.contains("转不了"));
    }
}
