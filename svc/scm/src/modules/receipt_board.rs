//! 收货台：待收入库单体检与批量收货（T141）。
//!
//! `POST /inbound-orders/{id}/receive` 早就能收货，但收货台只是一个平铺列表：
//! 哪张该到货了没到、哪张单据挂了半个月还没人收、供应商早就被冻结了还在往里收、
//! 采购单其实已经关闭了，这些都得靠人一张张看。批量收货也没有，旺季一次到十几车，
//! 只能一张一张点。
//!
//! 这里做两件事：
//!   * `GET  /inbound-orders/receipt-board?only=risk|all`
//!     把 pending 入库单归入 可收 / 复看 / 先修，带到货日、逾期天数、单据挂账天数、
//!     供应商状态与冻结、采购单状态；
//!   * `POST /inbound-orders/receive-batch {inboundIds?, dryRun?}`
//!     逐张复用 [`super::inbound_receipt::apply_receipt`]（快照置 received、写
//!     purchase_in 流水、采购单 closed 成 completed），**每张一个独立事务**：
//!     收成功一张就落一张，不会因为后面某张失败把前面的回滚掉。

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
use uuid::Uuid;

use super::inbound_receipt::apply_receipt;
use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

/// 一次最多收这么多张：收货会动库存与订单状态，不适合一把梭。
const RECEIVE_LIMIT: usize = 50;
/// 单据挂这么久还没收，值得提示一句。
const AGING_DAYS: i64 = 14;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/inbound-orders/receipt-board", get(board))
        .route("/inbound-orders/receive-batch", post(receive_batch))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReceiptAction {
    /// 可以直接收
    Receive,
    /// 能收，但建议先看一眼
    Review,
    /// 有硬挡，先处理
    Fix,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptRow {
    pub inbound_id: String,
    pub order_number: String,
    pub po_no: Option<String>,
    pub purchase_order_id: Option<String>,
    pub po_status: Option<String>,
    pub supplier_name: Option<String>,
    pub supplier_status: Option<String>,
    pub frozen: bool,
    pub expected_date: Option<String>,
    pub days_late: Option<i64>,
    pub quantity: f64,
    pub amount: f64,
    pub created_at: String,
    pub aging_days: i64,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    pub can_receive: bool,
    pub next_action: ReceiptAction,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptBoard {
    pub rows: Vec<ReceiptRow>,
    pub total: i64,
    pub ready: i64,
    pub review: i64,
    pub fix: i64,
    pub overdue: i64,
    pub frozen: i64,
    pub total_quantity: f64,
    pub total_amount: f64,
    pub oldest_days: i64,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    #[serde(default)]
    pub only: Option<String>,
}

#[derive(Debug, FromRow)]
struct PendingInbound {
    id: Uuid,
    order_number: String,
    quantity: f64,
    created_at: DateTime<Utc>,
    po_id: Option<Uuid>,
    po_no: Option<String>,
    po_status: Option<String>,
    expected_date: Option<DateTime<Utc>>,
    amount: f64,
    supplier_name: Option<String>,
    supplier_status: Option<String>,
    frozen: bool,
    has_movement: bool,
}

fn round2(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return 0.0;
    }
    (v * 100.0).round() / 100.0
}

#[must_use]
pub fn evaluate(
    quantity: f64,
    po_status: Option<&str>,
    has_movement: bool,
    supplier_status: Option<&str>,
    frozen: bool,
    expected_date: Option<NaiveDate>,
    aging_days: i64,
    today: NaiveDate,
) -> (Vec<String>, Vec<String>, ReceiptAction) {
    let mut blockers = Vec::new();
    let mut warnings = Vec::new();

    if quantity <= 0.0 {
        blockers.push("入库单数量为 0，收了也进不了账".to_string());
    }
    match po_status {
        Some("closed") => blockers.push("采购订单已关闭，不能再收货".to_string()),
        Some("cancelled") => blockers.push("采购订单已取消，不能再收货".to_string()),
        Some("completed") => blockers.push("采购订单已完结，疑似重复收货".to_string()),
        _ => {}
    }
    if has_movement {
        blockers.push("已有 purchase_in 流水，疑似重复收货".to_string());
    }
    match supplier_status {
        None => warnings.push("供应商在主档里查不到".to_string()),
        Some("active") => {}
        Some(other) => warnings.push(format!("供应商状态是 {other}")),
    }
    if frozen {
        warnings.push("供应商仍在冻结中，收货前先确认来料是否放行".to_string());
    }
    if let Some(d) = expected_date {
        let late = (today - d).num_days();
        if late > 0 {
            warnings.push(format!("到货日已过 {late} 天"));
        }
    }
    if aging_days >= AGING_DAYS {
        warnings.push(format!("单据已挂 {aging_days} 天还没收"));
    }

    let action = if !blockers.is_empty() {
        ReceiptAction::Fix
    } else if !warnings.is_empty() {
        ReceiptAction::Review
    } else {
        ReceiptAction::Receive
    };

    (blockers, warnings, action)
}

fn hint_for(action: ReceiptAction, qty: f64, warnings: &[String]) -> String {
    match action {
        ReceiptAction::Fix => "先处理问题再收".to_string(),
        ReceiptAction::Review => warnings
            .first()
            .cloned()
            .unwrap_or_else(|| "可以收，先看一眼".to_string()),
        ReceiptAction::Receive => format!("{} 件，可以直接收", round2(qty)),
    }
}

fn board_hint(
    total: i64,
    ready: i64,
    review: i64,
    fix: i64,
    overdue: i64,
    frozen: i64,
    amount: f64,
) -> String {
    if total == 0 {
        return "没有待收货的入库单".to_string();
    }
    let mut parts = vec![format!("{total} 张待收货（{amount:.0} 元）")];
    if ready > 0 {
        parts.push(format!("{ready} 张可直接收"));
    }
    if review > 0 {
        parts.push(format!("{review} 张建议复看"));
    }
    if fix > 0 {
        parts.push(format!("{fix} 张收不了"));
    }
    if overdue > 0 {
        parts.push(format!("{overdue} 张已过到货日"));
    }
    if frozen > 0 {
        parts.push(format!("{frozen} 张供应商冻结中"));
    }
    parts.join("，")
}

pub(crate) async fn load_rows(
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    db: &topems_shared_db::Db,
    tenant: Uuid,
) -> Result<Vec<ReceiptRow>, sqlx::Error> {
    let mut scope = db.scope_with(txn).await.map_err(|e| {
        tracing::error!("建立待收货查询作用域失败: {}", e);
        e
    })?;
    let rows = sqlx::query_as::<_, PendingInbound>(only_own_schema_query!(
        "scm",
        r#"
        SELECT sn.id,
               sn.order_number,
               COALESCE(sn.total_quantity, 0)::float8 AS quantity,
               sn.created_at,
               po.id AS po_id,
               po.po_no,
               po.status AS po_status,
               po.expected_date,
               COALESCE(po.total_amount, 0)::float8 AS amount,
               s.name AS supplier_name,
               s.status AS supplier_status,
               EXISTS (
                   SELECT 1 FROM scm.supplier_freeze_records f
                   WHERE f.supplier_id = sn.supplier_id AND f.deleted_at IS NULL
                     AND f.status <> 'released'
               ) AS frozen,
               EXISTS (
                   SELECT 1 FROM scm.wms_inventory_movement_snapshots m
                   WHERE m.reference_id = sn.id AND m.movement_type = 'purchase_in'
                     AND m.deleted_at IS NULL
               ) AS has_movement
        FROM scm.wms_inbound_order_snapshots sn
        LEFT JOIN scm.purchase_orders po
               ON po.id = sn.purchase_order_id AND po.deleted_at IS NULL
        LEFT JOIN scm.suppliers s ON s.id = sn.supplier_id
        WHERE sn.deleted_at IS NULL AND sn.tenant_id = $1::uuid AND sn.status = 'pending'
        ORDER BY po.expected_date NULLS LAST, sn.created_at
        LIMIT 200
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut scope)
    .await?;

    let now = Utc::now();
    let today = now.date_naive();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let expected = r.expected_date.map(|d| d.date_naive());
        let aging_days = (now - r.created_at).num_days().max(0);
        let (blockers, warnings, action) = evaluate(
            r.quantity,
            r.po_status.as_deref(),
            r.has_movement,
            r.supplier_status.as_deref(),
            r.frozen,
            expected,
            aging_days,
            today,
        );
        let can_receive = action != ReceiptAction::Fix;
        out.push(ReceiptRow {
            inbound_id: r.id.to_string(),
            order_number: r.order_number,
            po_no: r.po_no,
            purchase_order_id: r.po_id.map(|v| v.to_string()),
            po_status: r.po_status,
            supplier_name: r.supplier_name,
            supplier_status: r.supplier_status,
            frozen: r.frozen,
            expected_date: expected.map(|d| d.format("%Y-%m-%d").to_string()),
            days_late: expected.map(|d| (today - d).num_days()),
            quantity: round2(r.quantity),
            amount: round2(r.amount),
            created_at: r.created_at.format("%Y-%m-%d").to_string(),
            aging_days,
            can_receive,
            next_action: action,
            hint: hint_for(action, r.quantity, &warnings),
            blockers,
            warnings,
        });
    }

    Ok(out)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/inbound-orders/receipt-board",
    responses(
        (status = 200, description = "收货看板（待到货/超期/差异）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_receipt_board_board",
    tag = "SCM/purchase"
)]
pub async fn board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<ReceiptBoard> {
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

    let mut rows = match load_rows(txn, &_state.db, tenant).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询待收货入库单失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询待收货入库单失败", e));
        }
    };

    let total = count_i64(rows.len());
    let ready = count_i64(
        rows.iter()
            .filter(|r| r.next_action == ReceiptAction::Receive)
            .count(),
    );
    let review = count_i64(
        rows.iter()
            .filter(|r| r.next_action == ReceiptAction::Review)
            .count(),
    );
    let fix = count_i64(
        rows.iter()
            .filter(|r| r.next_action == ReceiptAction::Fix)
            .count(),
    );
    let overdue = count_i64(
        rows.iter()
            .filter(|r| r.days_late.is_some_and(|d| d > 0))
            .count(),
    );
    let frozen = count_i64(rows.iter().filter(|r| r.frozen).count());
    let total_quantity = round2(rows.iter().map(|r| r.quantity).sum());
    let total_amount = round2(rows.iter().map(|r| r.amount).sum());
    let oldest_days = rows.iter().map(|r| r.aging_days).max().unwrap_or(0);
    let hint = board_hint(total, ready, review, fix, overdue, frozen, total_amount);

    if q.only.as_deref() == Some("risk") {
        rows.retain(|r| r.next_action != ReceiptAction::Receive);
    }

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    ApiResponse::success(
        ReceiptBoard {
            total,
            ready,
            review,
            fix,
            overdue,
            frozen,
            total_quantity,
            total_amount,
            oldest_days,
            rows,
            hint,
        },
        "收货体检",
    )
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReceiveBatchRequest {
    #[serde(default)]
    pub inbound_ids: Option<Vec<String>>,
    #[serde(default)]
    pub dry_run: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiveItemResult {
    pub inbound_id: String,
    pub order_number: String,
    pub po_no: Option<String>,
    pub quantity: f64,
    pub ok: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiveBatchSummary {
    pub requested: i64,
    pub received: i64,
    pub skipped: i64,
    pub dry_run: bool,
    pub results: Vec<ReceiveItemResult>,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/inbound-orders/receive-batch",
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "批量收货并生成入库单", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_receipt_board_receive_batch",
    tag = "SCM/purchase"
)]
pub async fn receive_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ReceiveBatchRequest>,
) -> ApiResponse<ReceiveBatchSummary> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let dry_run = req.dry_run.unwrap_or(false);
    let wanted = req
        .inbound_ids
        .as_ref()
        .map(|v| v.iter().map(|s| s.trim().to_string()).collect::<Vec<_>>());

    // 先读一张快照清单（独立短事务），确定要收哪几张、各自挡点。
    let mut read_txn = match begin_tenant_txn(&state, tenant).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("开启读数事务失败: {}", e);
            return ApiResponse::from(TopemsError::internal("开启事务失败", e));
        }
    };
    let rows = match load_rows(&mut read_txn, &state.db, tenant).await {
        Ok(v) => v,
        Err(e) => {
            let _ = read_txn.rollback().await;
            tracing::error!("查询待收货入库单失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询待收货入库单失败", e));
        }
    };
    let _ = read_txn.rollback().await;

    let mut results = Vec::new();
    let mut received = 0_i64;
    let mut skipped = 0_i64;

    for row in &rows {
        if results.len() >= RECEIVE_LIMIT {
            break;
        }
        if let Some(list) = &wanted {
            if !list
                .iter()
                .any(|v| v == &row.inbound_id || v == &row.order_number)
            {
                continue;
            }
        } else if row.next_action == ReceiptAction::Fix {
            continue;
        }

        if row.next_action == ReceiptAction::Fix {
            skipped += 1;
            results.push(ReceiveItemResult {
                inbound_id: row.inbound_id.clone(),
                order_number: row.order_number.clone(),
                po_no: row.po_no.clone(),
                quantity: row.quantity,
                ok: false,
                reason: row
                    .blockers
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "体检未通过".to_string()),
            });
            continue;
        }

        if dry_run {
            received += 1;
            results.push(ReceiveItemResult {
                inbound_id: row.inbound_id.clone(),
                order_number: row.order_number.clone(),
                po_no: row.po_no.clone(),
                quantity: row.quantity,
                ok: true,
                reason: "可收（试算未落库）".to_string(),
            });
            continue;
        }

        let inbound_id = match Uuid::parse_str(&row.inbound_id) {
            Ok(v) => v,
            Err(_) => {
                skipped += 1;
                results.push(ReceiveItemResult {
                    inbound_id: row.inbound_id.clone(),
                    order_number: row.order_number.clone(),
                    po_no: row.po_no.clone(),
                    quantity: row.quantity,
                    ok: false,
                    reason: "入库单 id 不合法".to_string(),
                });
                continue;
            }
        };

        // 每张一个独立事务：收成功一张就落一张。
        match receive_one(&state, tenant, inbound_id).await {
            Ok(outcome) => {
                received += 1;
                results.push(ReceiveItemResult {
                    inbound_id: row.inbound_id.clone(),
                    order_number: row.order_number.clone(),
                    po_no: row.po_no.clone(),
                    quantity: outcome.quantity,
                    ok: true,
                    reason: if outcome.purchase_order_completed {
                        "已收货，采购单完结".to_string()
                    } else {
                        "已收货".to_string()
                    },
                });
            }
            Err(msg) => {
                skipped += 1;
                results.push(ReceiveItemResult {
                    inbound_id: row.inbound_id.clone(),
                    order_number: row.order_number.clone(),
                    po_no: row.po_no.clone(),
                    quantity: row.quantity,
                    ok: false,
                    reason: msg,
                });
            }
        }
    }

    if let (Some(list), true) = (&wanted, results.is_empty()) {
        return ApiResponse::bad_request(&format!(
            "指定的 {} 张入库单都不在待收货列表里",
            list.len()
        ));
    }

    let hint = if results.is_empty() {
        "没有可收的入库单".to_string()
    } else if dry_run {
        format!("试算：{received} 张可收，{skipped} 张会被挡下")
    } else if received == 0 {
        format!("没有收成，{skipped} 张被挡下，先看原因")
    } else if skipped > 0 {
        format!("收进 {received} 张，{skipped} 张被挡下")
    } else {
        format!("收进 {received} 张")
    };

    ApiResponse::success(
        ReceiveBatchSummary {
            requested: count_i64(results.len()),
            received,
            skipped,
            dry_run,
            results,
            hint,
        },
        "批量收货完成",
    )
}

/// 单张收货：自己开事务、自己提交，失败自己回滚。
async fn receive_one(
    state: &ApiState,
    tenant: Uuid,
    inbound_id: Uuid,
) -> Result<super::inbound_receipt::ReceiptOutcome, String> {
    let mut txn = begin_tenant_txn(state, tenant)
        .await
        .map_err(|e| format!("开启事务失败: {e}"))?;
    let db = state.db.clone();
    let mut scope = match db.scope_with(&mut txn).await {
        Ok(s) => s,
        Err(e) => return Err(format!("建立租户作用域失败: {e}")),
    };
    let applied = apply_receipt(&mut scope, tenant, inbound_id).await;
    drop(scope);
    match applied {
        Ok(outcome) => {
            txn.commit()
                .await
                .map_err(|e| format!("提交事务失败: {e}"))?;
            Ok(outcome)
        }
        Err((_code, msg)) => {
            let _ = txn.rollback().await;
            Err(msg)
        }
    }
}

/// 带租户 GUC 的独立短事务（不经请求事务中间件），复用 data_sync 的同一口径。
pub(crate) async fn begin_tenant_txn(
    state: &ApiState,
    tenant_bind: Uuid,
) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, sqlx::Error> {
    let mut txn = state.system_pool.begin().await?;
    sqlx::query(
        "SELECT set_config('app.tenant_id', $1, true), set_config('app.rls_system', $2, true)",
    )
    .bind(tenant_bind.to_string())
    .bind("off")
    .execute(&mut *txn)
    .await?;
    Ok(txn)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn clean() -> (Vec<String>, Vec<String>, ReceiptAction) {
        evaluate(
            100.0,
            Some("confirmed"),
            false,
            Some("active"),
            false,
            Some(day(2026, 12, 10)),
            1,
            day(2026, 12, 2),
        )
    }

    #[test]
    fn clean_inbound_can_be_received() {
        let (b, w, a) = clean();
        assert!(b.is_empty() && w.is_empty());
        assert_eq!(a, ReceiptAction::Receive);
    }

    #[test]
    fn zero_quantity_is_blocked() {
        let (b, _, a) = evaluate(
            0.0,
            Some("confirmed"),
            false,
            Some("active"),
            false,
            None,
            0,
            day(2026, 12, 2),
        );
        assert!(b.iter().any(|s| s.contains("数量为 0")));
        assert_eq!(a, ReceiptAction::Fix);
    }

    #[test]
    fn closed_purchase_order_is_blocked() {
        let (b, _, a) = evaluate(
            10.0,
            Some("closed"),
            false,
            Some("active"),
            false,
            None,
            0,
            day(2026, 12, 2),
        );
        assert!(b.iter().any(|s| s.contains("已关闭")));
        assert_eq!(a, ReceiptAction::Fix);
    }

    #[test]
    fn existing_movement_is_blocked() {
        let (b, _, a) = evaluate(
            10.0,
            Some("confirmed"),
            true,
            Some("active"),
            false,
            None,
            0,
            day(2026, 12, 2),
        );
        assert!(b.iter().any(|s| s.contains("疑似重复收货")));
        assert_eq!(a, ReceiptAction::Fix);
    }

    #[test]
    fn overdue_only_warns() {
        let (b, w, a) = evaluate(
            10.0,
            Some("confirmed"),
            false,
            Some("active"),
            false,
            Some(day(2026, 11, 28)),
            2,
            day(2026, 12, 2),
        );
        assert!(b.is_empty());
        assert!(w.iter().any(|s| s.contains("已过 4 天")));
        assert_eq!(a, ReceiptAction::Review);
    }

    #[test]
    fn frozen_supplier_warns() {
        let (_, w, a) = evaluate(
            10.0,
            Some("confirmed"),
            false,
            Some("active"),
            true,
            None,
            3,
            day(2026, 12, 2),
        );
        assert!(w.iter().any(|s| s.contains("冻结")));
        assert_eq!(a, ReceiptAction::Review);
    }

    #[test]
    fn aging_warns_after_two_weeks() {
        let (_, w, _) = evaluate(
            10.0,
            Some("confirmed"),
            false,
            Some("active"),
            false,
            None,
            AGING_DAYS,
            day(2026, 12, 2),
        );
        assert!(w.iter().any(|s| s.contains("挂 14 天")));
    }

    #[test]
    fn board_hint_lists_buckets() {
        let h = board_hint(6, 3, 2, 1, 2, 1, 12345.0);
        assert!(h.contains("可直接收"));
        assert!(h.contains("已过到货日"));
    }
}
