//! 退货单库存冲销体检与补记（T143）。
//!
//! T76 把退货做成了单据（pending → shipped → completed），T127 补了结算台账。
//! 但「发出去的退货到底有没有从库存里减掉」一直没人管：退货物料本来就不在良品库里，
//! 真发走时如果没有 `return_out` 流水，账上库存就虚高；反过来多冲一次，
//! 库存又被凭空吃掉。真实库里 3 张退货单（2 张已发运、1 张已办结）一条流水都没有。
//!
//! 本模块按退货单对账：
//!   * `GET  /incoming-returns/stock-board?only=risk|all`
//!     看已发运/已办结的退货单有没有按数量冲减库存，顺带提示未结算、发运后长期没办结；
//!   * `POST /incoming-returns/stock-post {returnIds?, dryRun?}`
//!     没冲的补一张 `return_out`，少冲的补差额；多冲的补一张 `stock_in` 冲回。
//!     只追加、不改历史；每张单独立事务，事务内重算，幂等。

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

use super::receipt_board::begin_tenant_txn;
use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const POST_LIMIT: usize = 50;
const GAP_EPS: f64 = 0.01;
/// 发运后这么久还没办结，值得催一句。
const STALE_DAYS: i64 = 30;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/incoming-returns/stock-board", get(board))
        .route("/incoming-returns/stock-post", post(post_batch))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ClosureAction {
    /// 已冲平
    Ok,
    /// 没冲或少冲，补 return_out
    Post,
    /// 多冲了，补 stock_in 冲回
    Reverse,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosureRow {
    pub return_id: String,
    pub return_number: String,
    pub status: String,
    pub material_name: Option<String>,
    pub material_code: Option<String>,
    pub unit: Option<String>,
    pub quantity: f64,
    pub supplier_name: Option<String>,
    pub po_no: Option<String>,
    pub warehouse_name: Option<String>,
    pub shipped_at: Option<String>,
    pub days_since: Option<i64>,
    pub movement_count: i64,
    pub movement_quantity: f64,
    pub gap: f64,
    pub movement_no: Option<String>,
    pub settlement_mode: Option<String>,
    pub settlement_amount: f64,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    pub can_post: bool,
    pub next_action: ClosureAction,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosureBoard {
    pub rows: Vec<ClosureRow>,
    pub total: i64,
    pub matched: i64,
    pub missing: i64,
    pub over: i64,
    pub unsettled: i64,
    pub stale: i64,
    pub total_quantity: f64,
    pub hint: String,
}

fn round3(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return 0.0;
    }
    (v * 1000.0).round() / 1000.0
}

/// 退货单库存冲销判定。返回（档位、硬问题、提醒）。
#[must_use]
pub fn classify(
    status: &str,
    quantity: f64,
    movement_count: i64,
    movement_quantity: f64,
    settled: bool,
    days_since_ship: Option<i64>,
) -> (ClosureAction, Vec<String>, Vec<String>) {
    let mut blockers = Vec::new();
    let mut warnings = Vec::new();
    let gap = quantity - movement_quantity;

    if movement_count == 0 {
        if quantity <= 0.0 {
            blockers.push("退货数量是 0，没法冲库存".to_string());
            return (ClosureAction::Ok, blockers, warnings);
        }
        blockers.push("已发运但库存没冲减（没有 return_out 流水）".to_string());
    } else if gap > GAP_EPS {
        blockers.push(format!("库存少冲 {}，账上还挂着", round3(gap)));
    } else if gap < -GAP_EPS {
        blockers.push(format!("库存多冲 {}，要冲回来", round3(-gap)));
        warnings.push("多冲通常是重复发运或重复记账，补冲前先确认".to_string());
    }

    if !settled {
        warnings.push("还没有结算结论（退款 / 换货 / 折让 / 核销）".to_string());
    }
    if status == "shipped" {
        if let Some(d) = days_since_ship {
            if d >= STALE_DAYS {
                warnings.push(format!("发运 {d} 天还没办结"));
            }
        }
    }

    let action = if gap.abs() > GAP_EPS && quantity > 0.0 {
        if gap > 0.0 {
            ClosureAction::Post
        } else {
            ClosureAction::Reverse
        }
    } else {
        ClosureAction::Ok
    };

    (action, blockers, warnings)
}

fn hint_for(action: ClosureAction, gap: f64) -> String {
    match action {
        ClosureAction::Ok => "库存已冲平".to_string(),
        ClosureAction::Post => format!("可补冲 {} 件", round3(gap)),
        ClosureAction::Reverse => format!("可冲回 {} 件", round3(-gap)),
    }
}

fn board_hint(total: i64, matched: i64, missing: i64, over: i64, unsettled: i64) -> String {
    if total == 0 {
        return "没有已发运或已办结的退货单".to_string();
    }
    if missing + over == 0 {
        return format!("{total} 张退货单库存都已冲平");
    }
    let mut parts = vec![format!("{total} 张里 {matched} 张已冲平")];
    if missing > 0 {
        parts.push(format!("{missing} 张没冲库存"));
    }
    if over > 0 {
        parts.push(format!("{over} 张多冲"));
    }
    if unsettled > 0 {
        parts.push(format!("{unsettled} 张还没结算"));
    }
    parts.join("，")
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    #[serde(default)]
    pub only: Option<String>,
}

#[derive(Debug, FromRow)]
struct ReturnRow {
    id: Uuid,
    return_number: String,
    status: String,
    quantity: f64,
    material_name: Option<String>,
    material_code: Option<String>,
    unit: Option<String>,
    supplier_name: Option<String>,
    po_no: Option<String>,
    warehouse_id: Option<Uuid>,
    warehouse_name: Option<String>,
    shipped_at: Option<DateTime<Utc>>,
    settlement_mode: Option<String>,
    settlement_amount: f64,
    movement_count: i64,
    movement_quantity: f64,
    last_no: Option<String>,
}

pub(crate) async fn load_rows(
    scope: &mut topems_shared_db::ScopedTxn<'_>,
    tenant: Uuid,
) -> Result<Vec<ClosureRow>, sqlx::Error> {
    let rows = sqlx::query_as::<_, ReturnRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT r.id,
               r.return_number,
               r.status,
               COALESCE(r.return_quantity, 0)::float8 AS quantity,
               r.material_name,
               r.material_code,
               r.unit,
               r.supplier_name,
               r.purchase_order_number AS po_no,
               r.warehouse_id,
               r.warehouse_name,
               r.shipped_at,
               r.settlement_mode,
               COALESCE(r.settlement_amount, 0)::float8 AS settlement_amount,
               COALESCE(m.cnt, 0)::int8 AS movement_count,
               COALESCE(m.total, 0)::float8 AS movement_quantity,
               m.last_no
        FROM scm.incoming_return_orders r
        LEFT JOIN LATERAL (
            SELECT COUNT(*) FILTER (WHERE x.movement_type = 'return_out') AS cnt,
                   COALESCE(SUM(
                       CASE WHEN x.movement_type = 'return_out' THEN x.quantity
                            WHEN x.movement_type IN ('return_in', 'stock_in') THEN -x.quantity
                            ELSE 0 END
                   ), 0) AS total,
                   MAX(x.movement_no) AS last_no
            FROM scm.wms_inventory_movement_snapshots x
            WHERE x.reference_id = r.id
              AND x.movement_type IN ('return_out', 'return_in', 'stock_in')
              AND x.deleted_at IS NULL
        ) m ON TRUE
        WHERE r.tenant_id = $1::uuid AND r.deleted_at IS NULL
          AND r.status IN ('shipped', 'completed')
        ORDER BY r.shipped_at DESC NULLS LAST, r.created_at DESC
        LIMIT 300
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut *scope)
    .await?;

    let now = Utc::now();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let gap = r.quantity - r.movement_quantity;
        let days_since = r.shipped_at.map(|d| (now - d).num_days().max(0));
        let (action, blockers, warnings) = classify(
            &r.status,
            r.quantity,
            r.movement_count,
            r.movement_quantity,
            r.settlement_mode.is_some(),
            days_since,
        );
        out.push(ClosureRow {
            return_id: r.id.to_string(),
            return_number: r.return_number,
            status: r.status,
            material_name: r.material_name,
            material_code: r.material_code,
            unit: r.unit,
            quantity: round3(r.quantity),
            supplier_name: r.supplier_name,
            po_no: r.po_no,
            warehouse_name: r.warehouse_name,
            shipped_at: r.shipped_at.map(|d| d.format("%Y-%m-%d").to_string()),
            days_since,
            movement_count: r.movement_count,
            movement_quantity: round3(r.movement_quantity),
            gap: round3(gap),
            movement_no: r.last_no,
            settlement_mode: r.settlement_mode,
            settlement_amount: round3(r.settlement_amount),
            can_post: action != ClosureAction::Ok,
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
    path = "/incoming-returns/stock-board",
    responses(
        (status = 200, description = "退货冲销看板（待冲销/已冲销/差异）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_return_stock_closure_board",
    tag = "SCM/purchase"
)]
pub async fn board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<ClosureBoard> {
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

    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("复用请求事务失败: {}", e);
            return ApiResponse::server_error("rls transaction unavailable");
        }
    };
    let mut rows = match load_rows(&mut scope, tenant).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询退货单冲销失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询退货单冲销失败", e));
        }
    };
    drop(scope);
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let total = count_i64(rows.len());
    let matched = count_i64(
        rows.iter()
            .filter(|r| r.next_action == ClosureAction::Ok)
            .count(),
    );
    let missing = count_i64(
        rows.iter()
            .filter(|r| r.next_action == ClosureAction::Post)
            .count(),
    );
    let over = count_i64(
        rows.iter()
            .filter(|r| r.next_action == ClosureAction::Reverse)
            .count(),
    );
    let unsettled = count_i64(rows.iter().filter(|r| r.settlement_mode.is_none()).count());
    let stale = count_i64(
        rows.iter()
            .filter(|r| r.status == "shipped" && r.days_since.is_some_and(|d| d >= STALE_DAYS))
            .count(),
    );
    let total_quantity = round3(rows.iter().map(|r| r.quantity).sum());
    let hint = board_hint(total, matched, missing, over, unsettled);

    if q.only.as_deref() == Some("risk") {
        rows.retain(|r| r.next_action != ClosureAction::Ok);
    }

    ApiResponse::success(
        ClosureBoard {
            rows,
            total,
            matched,
            missing,
            over,
            unsettled,
            stale,
            total_quantity,
            hint,
        },
        "退货库存冲销",
    )
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PostRequest {
    #[serde(default)]
    pub return_ids: Option<Vec<String>>,
    #[serde(default)]
    pub dry_run: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostItemResult {
    pub return_id: String,
    pub return_number: String,
    pub kind: String,
    pub quantity: f64,
    pub ok: bool,
    pub movement_no: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostSummary {
    pub requested: i64,
    pub posted: i64,
    pub skipped: i64,
    pub dry_run: bool,
    pub results: Vec<PostItemResult>,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/incoming-returns/stock-post",
    request_body(content = Object, description = "任意 JSON 请求体"),
    responses(
        (status = 200, description = "退货批量冲销库存", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_return_stock_closure_post_batch",
    tag = "SCM/purchase"
)]
pub async fn post_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<PostRequest>,
) -> ApiResponse<PostSummary> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let dry_run = req.dry_run.unwrap_or(false);
    let wanted = req
        .return_ids
        .as_ref()
        .map(|v| v.iter().map(|s| s.trim().to_string()).collect::<Vec<_>>());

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
                let r = load_rows(&mut scope, tenant).await;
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
            tracing::error!("查询退货单冲销失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询退货单冲销失败", e));
        }
    };

    let mut results = Vec::new();
    let mut posted = 0_i64;
    let mut skipped = 0_i64;

    for row in &rows {
        if results.len() >= POST_LIMIT {
            break;
        }
        if let Some(list) = &wanted {
            if !list
                .iter()
                .any(|v| v == &row.return_id || v == &row.return_number)
            {
                continue;
            }
        } else if !row.can_post {
            continue;
        }

        if !row.can_post {
            skipped += 1;
            results.push(PostItemResult {
                return_id: row.return_id.clone(),
                return_number: row.return_number.clone(),
                kind: "none".to_string(),
                quantity: 0.0,
                ok: false,
                movement_no: None,
                reason: "这张退货单不需要补冲".to_string(),
            });
            continue;
        }

        if dry_run {
            posted += 1;
            results.push(PostItemResult {
                return_id: row.return_id.clone(),
                return_number: row.return_number.clone(),
                kind: if row.next_action == ClosureAction::Post {
                    "post".to_string()
                } else {
                    "reverse".to_string()
                },
                quantity: row.gap.abs(),
                ok: true,
                movement_no: None,
                reason: "可补（试算未落库）".to_string(),
            });
            continue;
        }

        let return_id = match Uuid::parse_str(&row.return_id) {
            Ok(v) => v,
            Err(_) => {
                skipped += 1;
                results.push(PostItemResult {
                    return_id: row.return_id.clone(),
                    return_number: row.return_number.clone(),
                    kind: "none".to_string(),
                    quantity: 0.0,
                    ok: false,
                    movement_no: None,
                    reason: "退货单 id 不合法".to_string(),
                });
                continue;
            }
        };

        match post_one(&state, tenant, return_id).await {
            Ok((kind, qty, movement_no)) => {
                posted += 1;
                results.push(PostItemResult {
                    return_id: row.return_id.clone(),
                    return_number: row.return_number.clone(),
                    kind,
                    quantity: qty,
                    ok: true,
                    movement_no: Some(movement_no),
                    reason: "已补记流水".to_string(),
                });
            }
            Err(msg) => {
                skipped += 1;
                results.push(PostItemResult {
                    return_id: row.return_id.clone(),
                    return_number: row.return_number.clone(),
                    kind: "none".to_string(),
                    quantity: 0.0,
                    ok: false,
                    movement_no: None,
                    reason: msg,
                });
            }
        }
    }

    if let (Some(list), true) = (&wanted, results.is_empty()) {
        return ApiResponse::bad_request(&format!("指定的 {} 张退货单都不需要补冲", list.len()));
    }

    let hint = if results.is_empty() {
        "没有需要补冲的退货单".to_string()
    } else if dry_run {
        format!("试算：{posted} 张可补冲，{skipped} 张要人看")
    } else if posted == 0 {
        format!("没改成，{skipped} 张要人看")
    } else if skipped > 0 {
        format!("补冲 {posted} 张，{skipped} 张要人看")
    } else {
        format!("补冲 {posted} 张流水")
    };

    ApiResponse::success(
        PostSummary {
            requested: count_i64(results.len()),
            posted,
            skipped,
            dry_run,
            results,
            hint,
        },
        "退货库存补冲完成",
    )
}

async fn post_one(
    state: &ApiState,
    tenant: Uuid,
    return_id: Uuid,
) -> Result<(String, f64, String), String> {
    let mut txn = begin_tenant_txn(state, tenant)
        .await
        .map_err(|e| format!("开启事务失败: {e}"))?;
    let db = state.db.clone();
    let mut scope = match db.scope_with(&mut txn).await {
        Ok(s) => s,
        Err(e) => return Err(format!("建立租户作用域失败: {e}")),
    };
    let outcome = post_one_in(&mut scope, tenant, return_id).await;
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

async fn post_one_in(
    scope: &mut topems_shared_db::ScopedTxn<'_>,
    tenant: Uuid,
    return_id: Uuid,
) -> Result<(String, f64, String), String> {
    let current = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT return_number, status, COALESCE(return_quantity, 0)::float8 AS quantity,
               material_name, material_code, unit, warehouse_id
        FROM scm.incoming_return_orders
        WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(return_id)
    .bind(tenant)
    .fetch_optional(&mut *scope)
    .await
    .map_err(|e| format!("查询退货单失败: {e}"))?;

    let current = current.ok_or_else(|| "退货单不存在".to_string())?;
    let return_number: String = current.try_get("return_number").unwrap_or_default();
    let status: String = current.try_get("status").unwrap_or_default();
    let quantity: f64 = current.try_get("quantity").unwrap_or(0.0);
    let material_name: Option<String> = current.try_get("material_name").ok();
    let material_code: Option<String> = current.try_get("material_code").ok();
    let unit: Option<String> = current.try_get("unit").ok();
    let warehouse_id: Option<Uuid> = current.try_get("warehouse_id").ok();

    if status != "shipped" && status != "completed" {
        return Err("退货单还没发运，不能冲库存".to_string());
    }

    let sums = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*) FILTER (WHERE movement_type = 'return_out')::int8 AS cnt,
               COALESCE(SUM(
                   CASE WHEN movement_type = 'return_out' THEN quantity
                        WHEN movement_type IN ('return_in', 'stock_in') THEN -quantity
                        ELSE 0 END
               ), 0)::float8 AS total
        FROM scm.wms_inventory_movement_snapshots
        WHERE reference_id = $1::uuid
          AND movement_type IN ('return_out', 'return_in', 'stock_in')
          AND deleted_at IS NULL
        "#
    ))
    .bind(return_id)
    .fetch_one(&mut *scope)
    .await
    .map_err(|e| format!("查询退货流水失败: {e}"))?;

    let cnt: i64 = sums.try_get("cnt").unwrap_or(0);
    let booked: f64 = sums.try_get("total").unwrap_or(0.0);
    let gap = quantity - booked;

    let (kind, movement_type, move_qty) = if gap.abs() <= GAP_EPS {
        return Err("库存已经冲平，不需要补".to_string());
    } else if cnt == 0 && quantity > 0.0 {
        ("post", "return_out", quantity)
    } else if gap > 0.0 {
        ("post", "return_out", gap)
    } else {
        ("reverse", "stock_in", -gap)
    };

    // 物料 id 尽量按编码/名称对上库存快照，对不上就留空。
    let mut item_id: Option<Uuid> = None;
    if let Some(code) = material_code.as_deref() {
        item_id = sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
            "scm",
            r#"
            SELECT item_id FROM scm.wms_inventory_snapshots
            WHERE item_code = $1::text AND tenant_id = $2::uuid AND deleted_at IS NULL
            ORDER BY snapshot_date DESC LIMIT 1
            "#
        ))
        .bind(code)
        .bind(tenant)
        .fetch_optional(&mut *scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
            None
        })
        .flatten();
    }
    if item_id.is_none() {
        if let Some(name) = material_name.as_deref() {
            item_id = sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
                "scm",
                r#"
                SELECT item_id FROM scm.wms_inventory_snapshots
                WHERE item_name = $1::text AND tenant_id = $2::uuid AND deleted_at IS NULL
                ORDER BY snapshot_date DESC LIMIT 1
                "#
            ))
            .bind(name)
            .bind(tenant)
            .fetch_optional(&mut *scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
                None
            })
            .flatten();
        }
    }

    let base = if kind == "post" {
        format!("RET-{return_number}")
    } else {
        format!("REV-{return_number}")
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

    let reference_type = if kind == "post" {
        "incoming_return"
    } else {
        "incoming_return_reverse"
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
    .bind(item_id)
    .bind(material_code)
    .bind(material_name)
    .bind(move_qty)
    .bind(unit)
    .bind(reference_type)
    .bind(return_id)
    .bind(tenant)
    .execute(&mut *scope)
    .await
    .map_err(|e| format!("写退货流水失败: {e}"))?;

    Ok((kind.to_string(), round3(move_qty), movement_no))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matched_return_is_ok() {
        let (a, b, _) = classify("completed", 5.0, 1, 5.0, true, Some(3));
        assert_eq!(a, ClosureAction::Ok);
        assert!(b.is_empty());
    }

    #[test]
    fn shipped_without_movement_needs_post() {
        let (a, b, _) = classify("shipped", 5.0, 0, 0.0, false, Some(2));
        assert_eq!(a, ClosureAction::Post);
        assert!(b.iter().any(|s| s.contains("没冲减")));
    }

    #[test]
    fn short_booked_needs_post() {
        let (a, b, _) = classify("shipped", 8.0, 1, 3.0, false, Some(1));
        assert_eq!(a, ClosureAction::Post);
        assert!(b.iter().any(|s| s.contains("少冲 5")));
    }

    #[test]
    fn over_booked_needs_reverse() {
        let (a, b, w) = classify("completed", 5.0, 1, 9.0, true, Some(4));
        assert_eq!(a, ClosureAction::Reverse);
        assert!(b.iter().any(|s| s.contains("多冲 4")));
        assert!(w.iter().any(|s| s.contains("重复")));
    }

    #[test]
    fn unsettled_is_warned() {
        let (_, _, w) = classify("shipped", 5.0, 1, 5.0, false, Some(3));
        assert!(w.iter().any(|s| s.contains("还没有结算")));
    }

    #[test]
    fn stale_shipped_is_warned() {
        let (_, _, w) = classify("shipped", 5.0, 1, 5.0, true, Some(STALE_DAYS));
        assert!(w.iter().any(|s| s.contains("还没办结")));
    }

    #[test]
    fn zero_quantity_is_not_postable() {
        let (a, b, _) = classify("shipped", 0.0, 0, 0.0, false, None);
        assert_eq!(a, ClosureAction::Ok);
        assert!(b.iter().any(|s| s.contains("数量是 0")));
    }

    #[test]
    fn board_hint_counts_buckets() {
        let h = board_hint(5, 2, 2, 1, 3);
        assert!(h.contains("没冲库存"));
        assert!(h.contains("多冲"));
        assert!(h.contains("还没结算"));
    }
}
