//! 入库单与库存流水对账（T142）。
//!
//! 收货动作本身会写 `purchase_in` 流水（T58/T141），但入库单还有别的来路：
//! 质检入库、发货登记、WMS 同步进来的快照——这些路径把单据置成 received，
//! 却不一定写库存流水。结果就是「货收了、单结了，库里没这笔账」，
//! 而库存台账（T59）只在 SKU 维度看得到账实差异，指不出是哪张入库单漏了。
//!
//! 这里按入库单维度对账：
//!   * `GET  /inbound-orders/stock-reconcile?only=risk|all&days=90`
//!     比对 快照数量 vs 该单 purchase_in 流水合计，分出：
//!     已对平 / 缺流水（收货没进账）/ 数量对不上 / 一条单多条流水 / 单据未收但流水已记；
//!   * `POST /inbound-orders/stock-reconcile-fix {inboundIds?, dryRun?}`
//!     缺流水 → 补记一张 `purchase_in`；数量对不上 → 补一张 `stock_in`/`stock_out`
//!     调整流水（只追加、不改历史）。每张单独立事务，事务内重新核对，幂等。

use axum::{
    extract::{Extension, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, Row};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::inbound_receipt::resolve_item_fields;
use super::receipt_board::begin_tenant_txn;
use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

const FIX_LIMIT: usize = 50;
const DEFAULT_DAYS: i32 = 90;
/// 数量差在这个范围内算对平（NUMERIC 三位小数误差）。
const GAP_EPS: f64 = 0.01;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/inbound-orders/stock-reconcile", get(board))
        .route("/inbound-orders/stock-reconcile-fix", post(fix_batch))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReconcileAction {
    /// 账实相符
    Ok,
    /// 收货没进账，可补记流水
    Backfill,
    /// 数量对不上，可补调整流水
    Adjust,
    /// 需要人看，不自动改
    Review,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileRow {
    pub inbound_id: String,
    pub order_number: String,
    pub po_no: Option<String>,
    pub supplier_name: Option<String>,
    pub status: String,
    pub received_at: Option<String>,
    pub days_since: Option<i64>,
    pub quantity: f64,
    pub movement_count: i64,
    pub movement_quantity: f64,
    pub gap: f64,
    pub unit: Option<String>,
    pub item_name: Option<String>,
    pub movement_no: Option<String>,
    pub warehouse_id: Option<String>,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    pub can_fix: bool,
    pub next_action: ReconcileAction,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileBoard {
    pub rows: Vec<ReconcileRow>,
    pub total: i64,
    pub matched: i64,
    pub missing: i64,
    pub mismatch: i64,
    pub duplicate: i64,
    pub orphan: i64,
    pub gap_quantity: f64,
    pub days: i32,
    pub hint: String,
}

fn round3(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return 0.0;
    }
    (v * 1000.0).round() / 1000.0
}

/// 单据状态 + 快照数量 + 流水汇总 → 档位。
#[must_use]
pub fn classify(
    status: &str,
    quantity: f64,
    movement_count: i64,
    movement_quantity: f64,
) -> (ReconcileAction, Vec<String>, Vec<String>) {
    let mut blockers = Vec::new();
    let mut warnings = Vec::new();
    let gap = quantity - movement_quantity;

    match status {
        "received" => {
            if movement_count == 0 {
                blockers.push("已收货但库存没有进账（没有 purchase_in 流水）".to_string());
                if quantity <= 0.0 {
                    blockers.push("入库单数量为 0，补记也无意义".to_string());
                    return (ReconcileAction::Review, blockers, warnings);
                }
                if quantity > 0.0 && movement_quantity > 0.0 {
                    warnings.push("流水数量与单据不一致".to_string());
                }
                return (ReconcileAction::Backfill, blockers, warnings);
            }
            if movement_count > 1 {
                blockers.push(format!(
                    "同一入库单有 {movement_count} 条入库流水，疑似重复记账"
                ));
                return (ReconcileAction::Review, blockers, warnings);
            }
            if gap > GAP_EPS {
                blockers.push(format!("流水比入库单少 {}，库存少记", round3(gap)));
                return (ReconcileAction::Adjust, blockers, warnings);
            }
            if gap < -GAP_EPS {
                blockers.push(format!("流水比入库单多 {}，库存多记", round3(-gap)));
                return (ReconcileAction::Adjust, blockers, warnings);
            }
            (ReconcileAction::Ok, blockers, warnings)
        }
        "pending" => {
            if movement_count > 0 {
                blockers.push("流水已记但单据仍是待收货，疑似提前记账或重复收货".to_string());
                (ReconcileAction::Review, blockers, warnings)
            } else {
                (ReconcileAction::Ok, blockers, warnings)
            }
        }
        _ => {
            if movement_count > 0 {
                blockers.push(format!("入库单状态是 {status}，流水却还在"));
                (ReconcileAction::Review, blockers, warnings)
            } else {
                (ReconcileAction::Ok, blockers, warnings)
            }
        }
    }
}

fn hint_for(action: ReconcileAction, gap: f64) -> String {
    match action {
        ReconcileAction::Ok => "账实相符".to_string(),
        ReconcileAction::Backfill => "可补记入库流水".to_string(),
        ReconcileAction::Adjust => format!("可补 {} 件调整流水", round3(gap.abs())),
        ReconcileAction::Review => "需要人看，不自动改".to_string(),
    }
}

fn board_hint(total: i64, matched: i64, missing: i64, mismatch: i64, duplicate: i64) -> String {
    if total == 0 {
        return "没有可对账的入库单".to_string();
    }
    if missing + mismatch + duplicate == 0 {
        return format!("{total} 张入库单全部对平");
    }
    let mut parts = vec![format!("{total} 张里 {matched} 张对平")];
    if missing > 0 {
        parts.push(format!("{missing} 张收货没进账"));
    }
    if mismatch > 0 {
        parts.push(format!("{mismatch} 张数量对不上"));
    }
    if duplicate > 0 {
        parts.push(format!("{duplicate} 张流水重复或异常"));
    }
    parts.join("，")
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    #[serde(default)]
    pub only: Option<String>,
    #[serde(default)]
    pub days: Option<i32>,
}

#[derive(Debug, FromRow)]
struct SnapshotRow {
    id: Uuid,
    order_number: String,
    status: String,
    quantity: f64,
    warehouse_id: Option<Uuid>,
    received_at: Option<DateTime<Utc>>,
    po_id: Option<Uuid>,
    po_no: Option<String>,
    supplier_name: Option<String>,
    movement_count: i64,
    movement_quantity: f64,
    last_no: Option<String>,
    last_unit: Option<String>,
    last_name: Option<String>,
}

pub(crate) async fn load_rows(
    scope: &mut topems_shared_db::ScopedTxn<'_>,
    tenant: Uuid,
    days: i32,
) -> Result<Vec<ReconcileRow>, sqlx::Error> {
    let rows = sqlx::query_as::<_, SnapshotRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT s.id,
               s.order_number,
               s.status,
               COALESCE(s.total_quantity, 0)::float8 AS quantity,
               s.warehouse_id,
               s.received_at,
               s.purchase_order_id AS po_id,
               po.po_no,
               sup.name AS supplier_name,
               COALESCE(m.cnt, 0)::int8 AS movement_count,
               COALESCE(m.total, 0)::float8 AS movement_quantity,
               m.last_no,
               m.last_unit,
               m.last_name
        FROM scm.wms_inbound_order_snapshots s
        LEFT JOIN scm.purchase_orders po
               ON po.id = s.purchase_order_id AND po.deleted_at IS NULL
        LEFT JOIN scm.suppliers sup
               ON sup.id = s.supplier_id AND sup.deleted_at IS NULL
        LEFT JOIN LATERAL (
            SELECT COUNT(*) FILTER (WHERE x.movement_type = 'purchase_in') AS cnt,
                   COALESCE(SUM(
                       CASE WHEN x.movement_type IN ('purchase_in', 'stock_in') THEN x.quantity
                            WHEN x.movement_type = 'stock_out' THEN -x.quantity
                            ELSE 0 END
                   ), 0) AS total,
                   MAX(x.movement_no) AS last_no,
                   MAX(x.unit) AS last_unit,
                   MAX(x.item_name) AS last_name
            FROM scm.wms_inventory_movement_snapshots x
            WHERE x.reference_id = s.id
              AND x.movement_type IN ('purchase_in', 'stock_in', 'stock_out')
              AND x.deleted_at IS NULL
        ) m ON TRUE
        WHERE s.tenant_id = $1::uuid AND s.deleted_at IS NULL
          AND (
                (s.status = 'received'
                 AND s.received_at >= now() - make_interval(days => $2::int))
             OR (s.status <> 'received' AND COALESCE(m.cnt, 0) > 0)
          )
        ORDER BY s.received_at DESC NULLS LAST, s.created_at DESC
        LIMIT 300
        "#
    ))
    .bind(tenant)
    .bind(days)
    .fetch_all(&mut *scope)
    .await?;

    let now = Utc::now();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let gap = r.quantity - r.movement_quantity;
        let (action, blockers, warnings) =
            classify(&r.status, r.quantity, r.movement_count, r.movement_quantity);
        out.push(ReconcileRow {
            inbound_id: r.id.to_string(),
            order_number: r.order_number,
            po_no: r.po_no,
            supplier_name: r.supplier_name,
            status: r.status,
            received_at: r
                .received_at
                .map(|d| d.format("%Y-%m-%d %H:%M").to_string()),
            days_since: r.received_at.map(|d| (now - d).num_days().max(0)),
            quantity: round3(r.quantity),
            movement_count: r.movement_count,
            movement_quantity: round3(r.movement_quantity),
            gap: round3(gap),
            unit: r.last_unit,
            item_name: r.last_name,
            movement_no: r.last_no,
            warehouse_id: r.warehouse_id.map(|v| v.to_string()),
            can_fix: matches!(action, ReconcileAction::Backfill | ReconcileAction::Adjust),
            next_action: action,
            hint: hint_for(action, gap),
            blockers,
            warnings,
        });
    }
    Ok(out)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/inbound-orders/stock-reconcile",
    responses(
        (status = 200, description = "入库单与库存流水对账看板", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_stock_reconcile_board",
    tag = "SCM/purchase"
)]
pub async fn board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<ReconcileBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(t) => t,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let days = q.days.unwrap_or(DEFAULT_DAYS).clamp(1, 730);

    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("复用请求事务失败: {}", e);
            return ApiResponse::server_error("rls transaction unavailable");
        }
    };

    let mut rows = match load_rows(&mut scope, tenant, days).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询入库单对账失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询入库单对账失败", e));
        }
    };
    drop(scope);
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let total = count_i64(rows.len());
    let matched = count_i64(
        rows.iter()
            .filter(|r| r.next_action == ReconcileAction::Ok)
            .count(),
    );
    let missing = count_i64(
        rows.iter()
            .filter(|r| r.next_action == ReconcileAction::Backfill)
            .count(),
    );
    let mismatch = count_i64(
        rows.iter()
            .filter(|r| r.next_action == ReconcileAction::Adjust)
            .count(),
    );
    let duplicate = count_i64(
        rows.iter()
            .filter(|r| r.next_action == ReconcileAction::Review)
            .count(),
    );
    let orphan = count_i64(
        rows.iter()
            .filter(|r| r.status != "received" && r.movement_count > 0)
            .count(),
    );
    let gap_quantity = round3(
        rows.iter()
            .filter(|r| r.status == "received")
            .map(|r| r.gap)
            .sum(),
    );
    let hint = board_hint(total, matched, missing, mismatch, duplicate);

    if q.only.as_deref() == Some("risk") {
        rows.retain(|r| r.next_action != ReconcileAction::Ok);
    }

    ApiResponse::success(
        ReconcileBoard {
            rows,
            total,
            matched,
            missing,
            mismatch,
            duplicate,
            orphan,
            gap_quantity,
            days,
            hint,
        },
        "入库对账",
    )
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FixRequest {
    #[serde(default)]
    pub inbound_ids: Option<Vec<String>>,
    #[serde(default)]
    pub dry_run: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FixItemResult {
    pub inbound_id: String,
    pub order_number: String,
    pub kind: String,
    pub quantity: f64,
    pub ok: bool,
    pub movement_no: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FixSummary {
    pub requested: i64,
    pub fixed: i64,
    pub skipped: i64,
    pub dry_run: bool,
    pub results: Vec<FixItemResult>,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/inbound-orders/stock-reconcile-fix",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "对账差异批量补记", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_stock_reconcile_fix_batch",
    tag = "SCM/purchase"
)]
pub async fn fix_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<FixRequest>,
) -> ApiResponse<FixSummary> {
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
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

    // 先取一份可修清单（独立短事务）。
    let mut read_txn = match begin_tenant_txn(&state, tenant).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("开启读数事务失败: {}", e);
            return ApiResponse::from(TopemsError::internal("开启事务失败", e));
        }
    };
    let rows = {
        let db = state.db.clone();
        let scoped = db.scope_with(&mut read_txn).await;
        match scoped {
            Ok(mut scope) => {
                let r = load_rows(&mut scope, tenant, DEFAULT_DAYS).await;
                drop(scope);
                r
            }
            Err(e) => Err(e),
        }
    };
    let _ = read_txn.rollback().await;

    let rows = match rows {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询入库单对账失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询入库单对账失败", e));
        }
    };

    let mut results = Vec::new();
    let mut fixed = 0_i64;
    let mut skipped = 0_i64;

    for row in &rows {
        if results.len() >= FIX_LIMIT {
            break;
        }
        if let Some(list) = &wanted {
            if !list
                .iter()
                .any(|v| v == &row.inbound_id || v == &row.order_number)
            {
                continue;
            }
        } else if !row.can_fix {
            continue;
        }

        if !row.can_fix {
            skipped += 1;
            results.push(FixItemResult {
                inbound_id: row.inbound_id.clone(),
                order_number: row.order_number.clone(),
                kind: "manual".to_string(),
                quantity: row.quantity,
                ok: false,
                movement_no: None,
                reason: row
                    .blockers
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "这张单不能自动修".to_string()),
            });
            continue;
        }

        if dry_run {
            fixed += 1;
            results.push(FixItemResult {
                inbound_id: row.inbound_id.clone(),
                order_number: row.order_number.clone(),
                kind: if row.next_action == ReconcileAction::Backfill {
                    "backfill".to_string()
                } else {
                    "adjust".to_string()
                },
                quantity: if row.next_action == ReconcileAction::Backfill {
                    row.quantity
                } else {
                    round3(row.gap.abs())
                },
                ok: true,
                movement_no: None,
                reason: "可修（试算未落库）".to_string(),
            });
            continue;
        }

        let inbound_id = match Uuid::parse_str(&row.inbound_id) {
            Ok(v) => v,
            Err(_) => {
                skipped += 1;
                results.push(FixItemResult {
                    inbound_id: row.inbound_id.clone(),
                    order_number: row.order_number.clone(),
                    kind: "manual".to_string(),
                    quantity: row.quantity,
                    ok: false,
                    movement_no: None,
                    reason: "入库单 id 不合法".to_string(),
                });
                continue;
            }
        };

        match fix_one(&state, tenant, inbound_id).await {
            Ok((kind, qty, movement_no)) => {
                fixed += 1;
                results.push(FixItemResult {
                    inbound_id: row.inbound_id.clone(),
                    order_number: row.order_number.clone(),
                    kind,
                    quantity: qty,
                    ok: true,
                    movement_no: Some(movement_no.clone()),
                    reason: "已补记流水".to_string(),
                });
            }
            Err(msg) => {
                skipped += 1;
                results.push(FixItemResult {
                    inbound_id: row.inbound_id.clone(),
                    order_number: row.order_number.clone(),
                    kind: "manual".to_string(),
                    quantity: row.quantity,
                    ok: false,
                    movement_no: None,
                    reason: msg,
                });
            }
        }
    }

    if let (Some(list), true) = (&wanted, results.is_empty()) {
        return ApiResponse::bad_request(&format!("指定的 {} 张入库单都不需要对账", list.len()));
    }

    let hint = if results.is_empty() {
        "没有需要修的入库单".to_string()
    } else if dry_run {
        format!("试算：{fixed} 张可补记，{skipped} 张要人看")
    } else if fixed == 0 {
        format!("没改成，{skipped} 张要人看")
    } else if skipped > 0 {
        format!("补记 {fixed} 张，{skipped} 张要人看")
    } else {
        format!("补记 {fixed} 张流水")
    };

    ApiResponse::success(
        FixSummary {
            requested: count_i64(results.len()),
            fixed,
            skipped,
            dry_run,
            results,
            hint,
        },
        "入库对账补记完成",
    )
}

/// 单张对账补记：自己开事务，事务内重新核对，幂等。
/// 返回 (kind, quantity, movement_no)。
async fn fix_one(
    state: &ApiState,
    tenant: Uuid,
    inbound_id: Uuid,
) -> Result<(String, f64, String), String> {
    let mut txn = begin_tenant_txn(state, tenant)
        .await
        .map_err(|e| format!("开启事务失败: {e}"))?;
    let db = state.db.clone();
    let mut scope = match db.scope_with(&mut txn).await {
        Ok(s) => s,
        Err(e) => return Err(format!("建立租户作用域失败: {e}")),
    };

    let outcome = fix_one_in(&mut scope, tenant, inbound_id).await;
    drop(scope);
    match outcome {
        Ok(v) => {
            txn.commit()
                .await
                .map_err(|e| format!("提交事务失败: {e}"))?;
            Ok(v)
        }
        Err(e) => {
            let _ = txn.rollback().await;
            Err(e)
        }
    }
}

async fn fix_one_in(
    scope: &mut topems_shared_db::ScopedTxn<'_>,
    tenant: Uuid,
    inbound_id: Uuid,
) -> Result<(String, f64, String), String> {
    let current = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT order_number, status, COALESCE(total_quantity, 0)::float8 AS quantity,
               purchase_order_id, warehouse_id
        FROM scm.wms_inbound_order_snapshots
        WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(inbound_id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await
    .map_err(|e| format!("查询入库单失败: {e}"))?;

    let current = current.ok_or_else(|| "入库单不存在".to_string())?;
    let order_number: String = current.try_get("order_number").unwrap_or_default();
    let status: String = current.try_get("status").unwrap_or_default();
    let quantity: f64 = current.try_get("quantity").unwrap_or(0.0);
    let po_id: Option<Uuid> = current.try_get("purchase_order_id").ok();
    let warehouse_id: Option<Uuid> = current.try_get("warehouse_id").ok();

    if status != "received" {
        return Err("入库单已不是已收货状态，不再补记".to_string());
    }

    let sums = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) FILTER (WHERE movement_type = 'purchase_in')::int8 AS cnt,
               COALESCE(SUM(
                   CASE WHEN movement_type IN ('purchase_in', 'stock_in') THEN quantity
                        WHEN movement_type = 'stock_out' THEN -quantity
                        ELSE 0 END
               ), 0)::float8 AS total
        FROM scm.wms_inventory_movement_snapshots
        WHERE reference_id = $1::uuid
          AND movement_type IN ('purchase_in', 'stock_in', 'stock_out')
          AND deleted_at IS NULL
        "#
    ))
    .bind(inbound_id)
    .fetch_one(&mut *scope)
    .await
    .map_err(|e| format!("查询入库流水失败: {e}"))?;

    let cnt: i64 = sums.try_get("cnt").unwrap_or(0);
    let booked: f64 = sums.try_get("total").unwrap_or(0.0);
    let gap = quantity - booked;

    let (kind, movement_type, move_qty) = if cnt == 0 && quantity > 0.0 {
        ("backfill", "purchase_in", quantity)
    } else if gap.abs() <= GAP_EPS {
        return Err("已经对平，不需要补记".to_string());
    } else if cnt > 1 {
        return Err(format!("有 {cnt} 条入库流水，疑似重复记账，需人工核"));
    } else if gap > 0.0 {
        ("adjust", "stock_in", gap)
    } else {
        ("adjust", "stock_out", -gap)
    };

    let fields = resolve_item_fields(scope, tenant, po_id)
        .await
        .map_err(|(_, msg)| msg)?;

    // movement_no 可能被占用（例如历史补记过），退避加后缀。
    let base = if kind == "backfill" {
        format!("MV-{order_number}")
    } else {
        format!("ADJ-{order_number}")
    };
    let mut movement_no = base.clone();
    for i in 2..=9 {
        let exists = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "scm",
            r#"
            SELECT COUNT(*)::int8 FROM scm.wms_inventory_movement_snapshots
            WHERE movement_no = $1::text AND deleted_at IS NULL
            "#
        ))
        .bind(&movement_no)
        .fetch_one(&mut *scope)
        .await
        .map_err(|e| format!("校验流水号失败: {e}"))?;
        if exists == 0 {
            break;
        }
        movement_no = format!("{base}-R{i}");
    }

    let reference_type = if kind == "backfill" {
        "inbound_order"
    } else {
        "inbound_order_adjust"
    };

    sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.wms_inventory_movement_snapshots (
            movement_no, movement_type, warehouse_id, item_id, item_code, item_name,
            quantity, unit, total_value, reference_type, reference_id, movement_date,
            tenant_id, synced_at, created_at
        )
        VALUES (
            $1, $2, $3, $4, $5, $6,
            $7, $8, 0, $9, $10, now(),
            $11::uuid, now(), now()
        )
        "#
    ))
    .bind(&movement_no)
    .bind(movement_type)
    .bind(warehouse_id)
    .bind(fields.id)
    .bind(fields.code)
    .bind(fields.name)
    .bind(move_qty)
    .bind(fields.unit)
    .bind(reference_type)
    .bind(inbound_id)
    .bind(tenant)
    .execute(&mut *scope)
    .await
    .map_err(|e| format!("写库存流水失败: {e}"))?;

    Ok((kind.to_string(), round3(move_qty), movement_no))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matched_when_received_and_quantity_equal() {
        let (a, b, w) = classify("received", 100.0, 1, 100.0);
        assert_eq!(a, ReconcileAction::Ok);
        assert!(b.is_empty() && w.is_empty());
    }

    #[test]
    fn received_without_movement_needs_backfill() {
        let (a, b, _) = classify("received", 10.0, 0, 0.0);
        assert_eq!(a, ReconcileAction::Backfill);
        assert!(b.iter().any(|s| s.contains("没有进账")));
    }

    #[test]
    fn zero_quantity_backfill_is_manual() {
        let (a, _, _) = classify("received", 0.0, 0, 0.0);
        assert_eq!(a, ReconcileAction::Review);
    }

    #[test]
    fn short_movement_needs_adjust() {
        let (a, b, _) = classify("received", 100.0, 1, 60.0);
        assert_eq!(a, ReconcileAction::Adjust);
        assert!(b.iter().any(|s| s.contains("少 40")));
    }

    #[test]
    fn over_movement_needs_adjust() {
        let (a, b, _) = classify("received", 100.0, 1, 150.0);
        assert_eq!(a, ReconcileAction::Adjust);
        assert!(b.iter().any(|s| s.contains("多 50")));
    }

    #[test]
    fn duplicate_movements_are_manual() {
        let (a, b, _) = classify("received", 100.0, 2, 200.0);
        assert_eq!(a, ReconcileAction::Review);
        assert!(b.iter().any(|s| s.contains("疑似重复记账")));
    }

    #[test]
    fn pending_with_movement_is_orphan() {
        let (a, b, _) = classify("pending", 10.0, 1, 10.0);
        assert_eq!(a, ReconcileAction::Review);
        assert!(b.iter().any(|s| s.contains("提前记账")));
    }

    #[test]
    fn pending_without_movement_is_fine() {
        let (a, _, _) = classify("pending", 10.0, 0, 0.0);
        assert_eq!(a, ReconcileAction::Ok);
    }

    #[test]
    fn board_hint_reports_buckets() {
        let h = board_hint(10, 6, 2, 1, 1);
        assert!(h.contains("收货没进账"));
        assert!(h.contains("数量对不上"));
    }
}
