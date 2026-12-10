//! 采购明细价格体检与批量改价（T145）。
//!
//! T88 的 `price_anomaly` 盯的是**已成交**价格的悄悄上涨，靠议价任务事后追。
//! 但真正能止损的位置在前一步：订单还没批、货还没发的时候，逐行拿单价去比
//! 「同料近 N 天成交均价 / 最低价 / 最高价」。审批体检只会给订单一个
//! `price_deviation_pct` 汇总值，看不到是哪一行贵了、贵多少、多花多少钱，
//! 也没法在系统里把价改回去（只能退回让业务重做单）。
//!
//! 本模块做两件事：
//! 1. `GET /purchase-orders/price-board?only=risk|all&days=180`
//!    对 draft / pending / approved 订单的每条明细，给出与历史成交的对比：
//!    均价、最低、最高、样本数、偏离度、这次多花多少钱，并分档：
//!    零价 / 无历史可比 / 明显偏高 / 略高 / 偏低 / 正常；
//! 2. `POST /purchase-orders/price-revise {items:[{itemId, unitPrice}], dryRun?}`
//!    按给定价格批量改明细：重算行金额与订单总额，写 `po_change_logs`
//!    （逐行前后值 + 变更序号），支持试算不落库。
//!
//! 口径：
//! - 基线只用已下达/已完成订单（approved / confirmed / closed / completed），
//!   排除当前订单自身；同料按 `item_name` 匹配（本库明细没有 material_code）；
//! - 只有一条历史成交也算样本，但会提示「样本少」；
//! - 只允许改 draft / pending / approved 的订单，执行中（confirmed）以后不动价。

use axum::{
    extract::{Extension, Query, State},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::receipt_board::begin_tenant_txn;
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const DEFAULT_DAYS: i32 = 180;
const MAX_LINES: usize = 500;
const REVISE_LIMIT: usize = 100;
const HIGH_PCT: f64 = 50.0;
const WATCH_PCT: f64 = 15.0;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/price-board", get(price_board))
        .route("/purchase-orders/price-revise", post(revise_batch))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PriceAction {
    /// 与历史持平
    Ok,
    /// 略高，建议看一眼
    Watch,
    /// 明显偏高，有硬理由才批
    High,
    /// 明显偏低，警惕报错价/降规格
    Low,
    /// 没有历史成交可比
    NoBaseline,
    /// 单价是 0 或负数
    Zero,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceRow {
    pub item_id: String,
    pub order_id: String,
    pub po_no: String,
    pub status: String,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub line_no: i64,
    pub item_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub quantity: f64,
    pub unit_price: f64,
    pub line_total: f64,
    pub avg_price: Option<f64>,
    pub min_price: Option<f64>,
    pub max_price: Option<f64>,
    pub samples: i64,
    pub deviation_pct: Option<f64>,
    /// 这次相对历史均价多花（少花为负）多少钱
    pub impact_amount: f64,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    pub can_revise: bool,
    pub next_action: PriceAction,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceBoard {
    pub rows: Vec<PriceRow>,
    pub total: i64,
    pub ok: i64,
    pub watch: i64,
    pub high: i64,
    pub low: i64,
    pub no_baseline: i64,
    pub zero: i64,
    pub ready: i64,
    pub overpay_amount: f64,
    pub days: i32,
    pub hint: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PriceQuery {
    #[serde(default)]
    pub only: Option<String>,
    #[serde(default)]
    pub days: Option<i32>,
}

#[derive(Debug, FromRow)]
struct LineRow {
    item_id: Uuid,
    order_id: Uuid,
    po_no: String,
    status: String,
    supplier_id: Option<Uuid>,
    supplier_name: Option<String>,
    line_no: i32,
    item_name: String,
    specification: Option<String>,
    unit: Option<String>,
    quantity: f64,
    unit_price: f64,
    line_total: f64,
    avg_price: Option<f64>,
    min_price: Option<f64>,
    max_price: Option<f64>,
    samples: i64,
}

fn round2(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return 0.0;
    }
    (v * 100.0).round() / 100.0
}

/// 单价 vs 历史基线 → 档位、偏离度、硬挡与提醒。
#[must_use]
pub fn classify(
    unit_price: f64,
    avg_price: Option<f64>,
    max_price: Option<f64>,
    samples: i64,
    days: i32,
) -> (PriceAction, Option<f64>, Vec<String>, Vec<String>) {
    let mut blockers = Vec::new();
    let mut warnings = Vec::new();

    if !unit_price.is_finite() || unit_price <= 0.0 {
        blockers.push("单价是 0 或负数，先补价".to_string());
        return (PriceAction::Zero, None, blockers, warnings);
    }
    let Some(avg) = avg_price.filter(|v| v.is_finite() && *v > 0.0) else {
        warnings.push(format!("近 {days} 天没有同料成交价可比，只能人工核价"));
        return (PriceAction::NoBaseline, None, blockers, warnings);
    };
    if samples <= 1 {
        warnings.push("只有 1 笔历史成交，比较仅供参考".to_string());
    }

    let dev = (unit_price - avg) / avg * 100.0;
    let dev = (dev * 10.0).round() / 10.0;

    if let Some(max) = max_price.filter(|v| v.is_finite() && *v > 0.0) {
        if unit_price > max * 1.05 {
            blockers.push(format!(
                "高于近 {days} 天最高成交价 {max:.2}（当前 {unit_price:.2}）"
            ));
        }
    }

    let action = if dev >= HIGH_PCT {
        blockers.push(format!(
            "单价比近 {days} 天均价 {avg:.2} 高 {dev:.1}%，超过 {HIGH_PCT:.0}%"
        ));
        PriceAction::High
    } else if dev >= WATCH_PCT {
        warnings.push(format!(
            "单价比近 {days} 天均价 {avg:.2} 高 {dev:.1}%，确认是否含加急/小批费用"
        ));
        PriceAction::Watch
    } else if dev <= -WATCH_PCT {
        warnings.push(format!(
            "单价比近 {days} 天均价 {avg:.2} 低 {:.1}%，注意报错价或降规格",
            -dev
        ));
        PriceAction::Low
    } else if blockers.is_empty() {
        PriceAction::Ok
    } else {
        PriceAction::High
    };
    (action, Some(dev), blockers, warnings)
}

fn hint_for(action: PriceAction, avg_price: Option<f64>) -> String {
    match action {
        PriceAction::Ok => "与历史成交持平".to_string(),
        PriceAction::Watch => "略高于历史，可批但建议先确认".to_string(),
        PriceAction::High => match avg_price {
            Some(avg) => format!("明显偏高，建议改到历史均价 {avg:.2} 或退回重谈"),
            None => "明显偏高，建议退回重谈".to_string(),
        },
        PriceAction::Low => "明显偏低，先核对是否报错价".to_string(),
        PriceAction::NoBaseline => "没有历史可比，人工核价后再定".to_string(),
        PriceAction::Zero => "单价缺失，先补价".to_string(),
    }
}

/// 当前订单状态是否还允许改明细价。
#[must_use]
pub fn status_allows_revise(status: &str) -> bool {
    matches!(status, "draft" | "pending" | "approved")
}

pub(crate) async fn load_rows(
    scope: &mut topems_shared_db::ScopedTxn<'_>,
    tenant: Uuid,
    days: i32,
) -> Result<Vec<PriceRow>, sqlx::Error> {
    let lines = sqlx::query_as::<_, LineRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT oi.id AS item_id, oi.order_id, po.po_no, po.status,
               po.supplier_id, s.name AS supplier_name,
               oi.line_no, oi.item_name, oi.specification, oi.unit,
               oi.quantity::float8 AS quantity,
               COALESCE(oi.unit_price, 0)::float8 AS unit_price,
               COALESCE(oi.total_price, 0)::float8 AS line_total,
               b.avg_price, b.min_price, b.max_price, COALESCE(b.samples, 0) AS samples
        FROM scm.purchase_order_items oi
        JOIN scm.purchase_orders po ON po.id = oi.order_id
        LEFT JOIN scm.suppliers s ON s.id = po.supplier_id
        LEFT JOIN LATERAL (
            SELECT AVG(pi.unit_price)::float8 AS avg_price,
                   MIN(pi.unit_price)::float8 AS min_price,
                   MAX(pi.unit_price)::float8 AS max_price,
                   COUNT(*) AS samples
            FROM scm.purchase_order_items pi
            JOIN scm.purchase_orders p2 ON p2.id = pi.order_id
            WHERE pi.deleted_at IS NULL AND p2.deleted_at IS NULL
              AND pi.tenant_id = oi.tenant_id
              AND p2.status IN ('approved', 'confirmed', 'closed', 'completed')
              AND pi.item_name = oi.item_name
              AND p2.id <> oi.order_id
              AND p2.order_date >= (now() - make_interval(days => $2::int))
        ) b ON TRUE
        WHERE oi.deleted_at IS NULL
          AND po.deleted_at IS NULL AND po.tenant_id = $1::uuid
          AND po.status IN ('draft', 'pending', 'approved')
        ORDER BY po.created_at DESC, oi.line_no
        LIMIT $3
        "#
    ))
    .bind(tenant)
    .bind(days)
    .bind(i64::try_from(MAX_LINES).unwrap_or(i64::MAX))
    .fetch_all(&mut *scope)
    .await?;

    let mut out = Vec::with_capacity(lines.len());
    for r in lines {
        let can_revise = status_allows_revise(&r.status) && r.unit_price > 0.0;
        let (action, dev, blockers, warnings) =
            classify(r.unit_price, r.avg_price, r.max_price, r.samples, days);
        let impact = match r.avg_price {
            Some(avg) if avg > 0.0 && r.quantity.is_finite() => {
                round2((r.unit_price - avg) * r.quantity)
            }
            _ => 0.0,
        };
        out.push(PriceRow {
            item_id: r.item_id.to_string(),
            order_id: r.order_id.to_string(),
            po_no: r.po_no,
            status: r.status,
            supplier_id: r.supplier_id.map(|v| v.to_string()),
            supplier_name: r.supplier_name,
            line_no: i64::from(r.line_no),
            item_name: r.item_name,
            specification: r.specification,
            unit: r.unit,
            quantity: r.quantity,
            unit_price: round2(r.unit_price),
            line_total: round2(r.line_total),
            avg_price: r.avg_price.map(round2),
            min_price: r.min_price.map(round2),
            max_price: r.max_price.map(round2),
            samples: r.samples,
            deviation_pct: dev,
            impact_amount: impact,
            can_revise,
            next_action: action,
            hint: hint_for(action, r.avg_price),
            blockers,
            warnings,
        });
    }
    Ok(out)
}

#[utoipa::path(
    get,
    path = "/purchase-orders/price-board",
    tag = "SCM/purchase-order",
    params(
        ("only" = Option<String>, Query, description = "risk|all，默认 all"),
        ("days" = Option<i32>, Query, description = "历史窗口天数，默认 180")
    ),
    responses(
        (status = 200, description = "采购价差看板"),
        (status = 500, description = "服务内部错误")
    ),
    security(("BearerAuth" = ["scm:purchase-order:read"]))
)]
pub async fn price_board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<PriceQuery>,
) -> ApiResponse<PriceBoard> {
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
    let days = q.days.unwrap_or(DEFAULT_DAYS).clamp(1, 720);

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
            tracing::error!("查询价格体检失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询价格体检失败", e));
        }
    };
    drop(scope);
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let total = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    let count = |a: PriceAction| {
        i64::try_from(rows.iter().filter(|r| r.next_action == a).count()).unwrap_or(i64::MAX)
    };
    let ok = count(PriceAction::Ok);
    let watch = count(PriceAction::Watch);
    let high = count(PriceAction::High);
    let low = count(PriceAction::Low);
    let no_baseline = count(PriceAction::NoBaseline);
    let zero = count(PriceAction::Zero);
    let ready = i64::try_from(
        rows.iter()
            .filter(|r| r.can_revise && r.avg_price.is_some())
            .count(),
    )
    .unwrap_or(i64::MAX);
    let overpay = round2(
        rows.iter()
            .filter(|r| {
                r.impact_amount > 0.0
                    && matches!(r.next_action, PriceAction::High | PriceAction::Watch)
            })
            .map(|r| r.impact_amount)
            .sum(),
    );

    if q.only.as_deref() == Some("risk") {
        rows.retain(|r| r.next_action != PriceAction::Ok);
    }

    let hint = format!(
        "{total} 条待下单明细：{high} 条明显偏高、{watch} 条略高、{low} 条偏低、{no_baseline} 条无历史可比、{zero} 条零价；偏高部分合计多花 {overpay:.2} 元"
    );

    ApiResponse::success(
        PriceBoard {
            rows,
            total,
            ok,
            watch,
            high,
            low,
            no_baseline,
            zero,
            ready,
            overpay_amount: overpay,
            days,
            hint,
        },
        "采购价格体检",
    )
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReviseItem {
    pub item_id: String,
    pub unit_price: f64,
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReviseRequest {
    #[serde(default)]
    pub items: Option<Vec<ReviseItem>>,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviseOutcome {
    pub item_id: String,
    pub po_no: String,
    pub line_no: i64,
    pub item_name: String,
    pub before_price: f64,
    pub after_price: f64,
    pub before_total: f64,
    pub after_total: f64,
    pub change_no: Option<i64>,
    pub ok: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviseSummary {
    pub requested: i64,
    pub revised: i64,
    pub skipped: i64,
    pub dry_run: bool,
    pub before_amount: f64,
    pub after_amount: f64,
    pub results: Vec<ReviseOutcome>,
    pub hint: String,
}

#[derive(Debug, FromRow)]
struct ItemCtx {
    item_id: Uuid,
    order_id: Uuid,
    po_no: String,
    status: String,
    line_no: i32,
    item_name: String,
    quantity: f64,
    unit_price: f64,
    total_price: f64,
}

fn fail_item(item_id: &str, reason: String) -> ReviseOutcome {
    ReviseOutcome {
        item_id: item_id.to_string(),
        po_no: String::new(),
        line_no: 0,
        item_name: String::new(),
        before_price: 0.0,
        after_price: 0.0,
        before_total: 0.0,
        after_total: 0.0,
        change_no: None,
        ok: false,
        reason,
    }
}

async fn revise_one(
    state: &ApiState,
    tenant: Uuid,
    item: &ReviseItem,
    dry_run: bool,
    reason: &str,
    changed_by: Option<Uuid>,
) -> ReviseOutcome {
    let item_id = match Uuid::parse_str(&item.item_id) {
        Ok(v) => v,
        Err(_) => return fail_item(&item.item_id, "明细 id 不合法".to_string()),
    };
    if !item.unit_price.is_finite() || item.unit_price <= 0.0 {
        return fail_item(&item.item_id, "新单价必须大于 0".to_string());
    }
    let new_price = round2(item.unit_price);

    let mut txn = match begin_tenant_txn(state, tenant).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("开价格改价事务失败: {}", e);
            return fail_item(&item.item_id, "事务开启失败".to_string());
        }
    };

    let ctx = match sqlx::query_as::<_, ItemCtx>(only_own_schema_query!(
        "scm",
        r#"
        SELECT oi.id AS item_id, oi.order_id, po.po_no, po.status,
               oi.line_no, oi.item_name,
               COALESCE(oi.quantity, 0)::float8 AS quantity,
               COALESCE(oi.unit_price, 0)::float8 AS unit_price,
               COALESCE(oi.total_price, 0)::float8 AS total_price
        FROM scm.purchase_order_items oi
        JOIN scm.purchase_orders po ON po.id = oi.order_id
        WHERE oi.id = $1 AND oi.tenant_id = $2::uuid
          AND oi.deleted_at IS NULL AND po.deleted_at IS NULL
        FOR UPDATE OF oi
        "#
    ))
    .bind(item_id)
    .bind(tenant)
    .fetch_optional(&mut *txn)
    .await
    {
        Ok(Some(v)) => v,
        Ok(None) => {
            let _ = txn.rollback().await;
            return fail_item(&item.item_id, "明细不存在或已删除".to_string());
        }
        Err(e) => {
            tracing::error!("读取明细失败: {}", e);
            let _ = txn.rollback().await;
            return fail_item(&item.item_id, "读取明细失败".to_string());
        }
    };

    if !status_allows_revise(&ctx.status) {
        let _ = txn.rollback().await;
        return fail_item(
            &item.item_id,
            format!("订单状态是 {}，已进入执行，不能改价", ctx.status),
        );
    }
    if (ctx.unit_price - new_price).abs() < 0.005 {
        let _ = txn.rollback().await;
        return fail_item(&item.item_id, "新价与原价相同，跳过".to_string());
    }

    let new_line_total = round2(ctx.quantity * new_price);
    if dry_run {
        let _ = txn.rollback().await;
        return ReviseOutcome {
            item_id: item.item_id.clone(),
            po_no: ctx.po_no,
            line_no: i64::from(ctx.line_no),
            item_name: ctx.item_name,
            before_price: round2(ctx.unit_price),
            after_price: new_price,
            before_total: round2(ctx.total_price),
            after_total: new_line_total,
            change_no: None,
            ok: true,
            reason: "试算，未落库".to_string(),
        };
    }

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_order_items
        SET unit_price = $1::numeric, total_price = $2::numeric, updated_at = now()
        WHERE id = $3 AND tenant_id = $4::uuid
        "#
    ))
    .bind(new_price)
    .bind(new_line_total)
    .bind(item_id)
    .bind(tenant)
    .execute(&mut *txn)
    .await
    {
        tracing::error!("更新明细单价失败: {}", e);
        let _ = txn.rollback().await;
        return fail_item(&item.item_id, "更新明细失败".to_string());
    }

    let after_total: f64 = match sqlx::query_scalar(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(SUM(total_price), 0)::float8
        FROM scm.purchase_order_items
        WHERE order_id = $1 AND deleted_at IS NULL
        "#
    ))
    .bind(ctx.order_id)
    .fetch_one(&mut *txn)
    .await
    {
        Ok(v) => round2(v),
        Err(e) => {
            tracing::error!("重算订单金额失败: {}", e);
            let _ = txn.rollback().await;
            return fail_item(&item.item_id, "重算订单金额失败".to_string());
        }
    };

    let before_order_total: f64 = match sqlx::query_scalar(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(total_amount, 0)::float8 FROM scm.purchase_orders WHERE id = $1
        "#
    ))
    .bind(ctx.order_id)
    .fetch_one(&mut *txn)
    .await
    {
        Ok(v) => round2(v),
        Err(e) => {
            tracing::error!("读取订单金额失败: {}", e);
            let _ = txn.rollback().await;
            return fail_item(&item.item_id, "读取订单金额失败".to_string());
        }
    };

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_orders
        SET total_amount = $1::numeric, updated_at = now()
        WHERE id = $2 AND tenant_id = $3::uuid
        "#
    ))
    .bind(after_total)
    .bind(ctx.order_id)
    .bind(tenant)
    .execute(&mut *txn)
    .await
    {
        tracing::error!("更新订单总额失败: {}", e);
        let _ = txn.rollback().await;
        return fail_item(&item.item_id, "更新订单总额失败".to_string());
    }

    let change_no: i64 = match sqlx::query_scalar(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(MAX(change_no), 0) + 1 FROM scm.po_change_logs WHERE po_id = $1
        "#
    ))
    .bind(ctx.order_id)
    .fetch_one(&mut *txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("计算变更单号失败: {}", e);
            return fail_item(&item.item_id, "计算变更单号失败".to_string());
        }
    };

    let snapshot = serde_json::json!([{
        "lineNo": ctx.line_no,
        "itemName": ctx.item_name,
        "beforePrice": round2(ctx.unit_price),
        "afterPrice": new_price,
        "beforeLineTotal": round2(ctx.total_price),
        "afterLineTotal": new_line_total,
    }]);

    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.po_change_logs
        (id, tenant_id, po_id, po_no, change_no, before_total, after_total,
         before_expected_date, after_expected_date, item_changes, reason, changed_by, created_at)
        VALUES (gen_random_uuid(), $1::uuid, $2, $3, $4, $5::numeric, $6::numeric,
                NULL, NULL, $7::jsonb, $8, $9, now())
        "#
    ))
    .bind(tenant)
    .bind(ctx.order_id)
    .bind(&ctx.po_no)
    .bind(i32::try_from(change_no).unwrap_or(1))
    .bind(before_order_total)
    .bind(after_total)
    .bind(snapshot.to_string())
    .bind(reason)
    .bind(changed_by)
    .execute(&mut *txn)
    .await
    {
        tracing::error!("写改价记录失败: {}", e);
        let _ = txn.rollback().await;
        return fail_item(&item.item_id, "写改价记录失败".to_string());
    }

    if let Err(e) = txn.commit().await {
        tracing::error!("提交改价事务失败: {}", e);
        return fail_item(&item.item_id, "提交失败".to_string());
    }

    ReviseOutcome {
        item_id: item.item_id.clone(),
        po_no: ctx.po_no,
        line_no: i64::from(ctx.line_no),
        item_name: ctx.item_name,
        before_price: round2(ctx.unit_price),
        after_price: new_price,
        before_total: round2(ctx.total_price),
        after_total: new_line_total,
        change_no: Some(change_no),
        ok: true,
        reason: format!("已改价并记变更 #{change_no}"),
    }
}

#[utoipa::path(
    post,
    path = "/purchase-orders/price-revise",
    tag = "SCM/purchase-order",
    request_body = ReviseRequest,
    responses(
        (status = 200, description = "批量改价结果（dryRun 时仅预演）"),
        (status = 400, description = "入参不合法"),
        (status = 500, description = "服务内部错误")
    ),
    security(("BearerAuth" = ["scm:purchase-order:write"]))
)]
pub async fn revise_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ReviseRequest>,
) -> ApiResponse<ReviseSummary> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let items = match req.items {
        Some(v) if !v.is_empty() => v,
        _ => return ApiResponse::error(400, "请指定要改价的明细"),
    };
    if items.len() > REVISE_LIMIT {
        return ApiResponse::error(400, &format!("单次最多改 {REVISE_LIMIT} 条明细"));
    }
    let reason = req
        .reason
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "价格体检批量改价".to_string());
    let changed_by = Uuid::parse_str(&claims.sub).ok();

    let mut results = Vec::with_capacity(items.len());
    let mut before_amount = 0.0;
    let mut after_amount = 0.0;
    for item in &items {
        let out = revise_one(&state, tenant, item, req.dry_run, &reason, changed_by).await;
        if out.ok {
            before_amount += out.before_total;
            after_amount += out.after_total;
        }
        results.push(out);
    }
    let revised = i64::try_from(results.iter().filter(|r| r.ok).count()).unwrap_or(i64::MAX);
    let skipped = i64::try_from(results.len()).unwrap_or(i64::MAX) - revised;
    let before_amount = round2(before_amount);
    let after_amount = round2(after_amount);
    let hint = if req.dry_run {
        format!("试算 {revised} 条：行金额 {before_amount:.2} → {after_amount:.2}，未落库")
    } else {
        format!("改价 {revised} 条：行金额 {before_amount:.2} → {after_amount:.2}，已记变更记录")
    };

    ApiResponse::success(
        ReviseSummary {
            requested: i64::try_from(items.len()).unwrap_or(i64::MAX),
            revised,
            skipped,
            dry_run: req.dry_run,
            before_amount,
            after_amount,
            results,
            hint,
        },
        "价格体检批量改价",
    )
}

/// T167：按给定单价改一条明细（复用 T145 的改价链路，含变更日志）。
pub(crate) async fn revise_item_price(
    state: &ApiState,
    tenant: Uuid,
    item_id: &str,
    unit_price: f64,
    dry_run: bool,
    reason: &str,
    changed_by: Option<Uuid>,
) -> ReviseOutcome {
    let item = ReviseItem {
        item_id: item_id.to_string(),
        unit_price,
    };
    revise_one(state, tenant, &item, dry_run, reason, changed_by).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_price_blocks() {
        let (a, dev, b, _) = classify(0.0, Some(100.0), Some(120.0), 5, 180);
        assert_eq!(a, PriceAction::Zero);
        assert!(dev.is_none());
        assert_eq!(b.len(), 1);
    }

    #[test]
    fn no_baseline_warns_only() {
        let (a, dev, b, w) = classify(100.0, None, None, 0, 180);
        assert_eq!(a, PriceAction::NoBaseline);
        assert!(dev.is_none() && b.is_empty());
        assert_eq!(w.len(), 1);
    }

    #[test]
    fn high_price_over_threshold_is_blocked() {
        let (a, dev, b, _) = classify(200.0, Some(100.0), Some(120.0), 6, 180);
        assert_eq!(a, PriceAction::High);
        assert_eq!(dev, Some(100.0));
        // 涨幅与最高价两条都要落到硬挡里
        assert_eq!(b.len(), 2);
    }

    #[test]
    fn watch_band_and_low_band() {
        let (a, _, b, w) = classify(120.0, Some(100.0), Some(150.0), 5, 180);
        assert_eq!(a, PriceAction::Watch);
        assert!(b.is_empty() && w.len() == 1);

        let (a2, dev2, _, w2) = classify(80.0, Some(100.0), Some(150.0), 5, 180);
        assert_eq!(a2, PriceAction::Low);
        assert_eq!(dev2, Some(-20.0));
        assert_eq!(w2.len(), 1);
    }

    #[test]
    fn flat_price_is_ok() {
        let (a, dev, b, w) = classify(100.0, Some(100.0), Some(110.0), 5, 180);
        assert_eq!(a, PriceAction::Ok);
        assert_eq!(dev, Some(0.0));
        assert!(b.is_empty() && w.is_empty());
    }

    #[test]
    fn order_status_gate() {
        assert!(status_allows_revise("draft"));
        assert!(status_allows_revise("pending"));
        assert!(status_allows_revise("approved"));
        assert!(!status_allows_revise("confirmed"));
        assert!(!status_allows_revise("completed"));
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _ = create_routes();
    }
}
