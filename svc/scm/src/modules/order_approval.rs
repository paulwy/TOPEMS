//! 采购订单审批体检与批量审批（T139）
//!
//! 草稿提交这一头 T124 已经做了体检和硬门禁，但**审批**这一头还是裸状态机：
//! `POST /purchase-orders/{id}/approve` 只校验「当前是 pending」就置 approved。
//! 于是空壳单（没有明细）、明细合计和表头金额对不上、交期早就过了、
//! 供应商已经停用或还在冻结、挂着的合同已经过期、单价填错的单子，点一下都能批。
//! 一旦批了，后面收货、入库、对账全按这张错单走。
//!
//! 这里先把「这张 pending 单能不能批」算清楚，再提供批量审批：
//! - `GET  /purchase-orders/approval-board?only=risk|all`
//! - `POST /purchase-orders/approve-batch {orderIds?, dryRun?, remarks?}`
//!
//! 审批写库口径与单张 `approve_order` 一致：置 approved、remarks 追加「审批通过 (审批人)」。

use std::collections::HashMap;

use axum::{
    extract::{Query, State},
    routing::{get, post},
    Extension, Json, Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use topems_shared_db::ScopedTxn;
use uuid::Uuid;

use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

/// 一次最多批这么多张，审批是放行真金白银，手滑代价大。
const APPROVE_LIMIT: usize = 50;
/// 单价高于近半年同料均价的这个比例，提示复核。
const PRICE_WARN_PCT: f64 = 20.0;
/// 高到这个程度基本是填错了，直接硬挡。
const PRICE_BLOCK_PCT: f64 = 100.0;
/// 金额超过这个数、又没挂合同的，提示一句。
const LARGE_NO_CONTRACT: f64 = 5_000.0;
/// 金额超过这个数，提示复核。
const LARGE_ORDER: f64 = 100_000.0;
/// 离交期不足这么多天，提示可能来不及。
const TIGHT_LEAD_DAYS: i64 = 7;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/approval-board", get(board))
        .route("/purchase-orders/approve-batch", post(approve_batch))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalAction {
    /// 可以直接批
    Approve,
    /// 能批，但建议先看一眼
    Review,
    /// 有硬挡，先修
    Fix,
}

#[must_use]
pub fn next_action(blockers: usize, warnings: usize) -> ApprovalAction {
    if blockers > 0 {
        ApprovalAction::Fix
    } else if warnings > 0 {
        ApprovalAction::Review
    } else {
        ApprovalAction::Approve
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRow {
    pub order_id: String,
    pub po_no: String,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub supplier_status: Option<String>,
    pub frozen: bool,
    pub order_date: Option<String>,
    pub expected_date: Option<String>,
    pub days_to_deliver: Option<i64>,
    pub total_amount: f64,
    pub item_count: i64,
    pub line_total: f64,
    pub amount_gap: f64,
    pub contract_no: Option<String>,
    pub contract_expiry: Option<String>,
    pub contract_total: Option<f64>,
    pub contract_used: f64,
    pub contract_remaining: Option<f64>,
    pub price_deviation_pct: Option<f64>,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    pub can_approve: bool,
    pub next_action: ApprovalAction,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalBoard {
    pub rows: Vec<ApprovalRow>,
    pub total: i64,
    pub ready: i64,
    pub review: i64,
    pub blocked: i64,
    pub ready_amount: f64,
    pub hint: String,
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    #[serde(default)]
    pub only: Option<String>,
}

#[derive(Debug, FromRow)]
struct PendingRow {
    id: Uuid,
    po_no: String,
    supplier_id: Option<Uuid>,
    supplier_name: Option<String>,
    supplier_status: Option<String>,
    frozen: bool,
    order_date: Option<DateTime<Utc>>,
    expected_date: Option<DateTime<Utc>>,
    total_amount: f64,
    contract_id: Option<Uuid>,
    contract_no: Option<String>,
    contract_expiry: Option<NaiveDate>,
    contract_total: Option<f64>,
    contract_used: f64,
    item_count: i64,
    line_total: f64,
}

fn round2(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return 0.0;
    }
    (v * 100.0).round() / 100.0
}

/// 逐单组装体检结论。
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn evaluate(
    supplier_status: Option<&str>,
    frozen: bool,
    item_count: i64,
    total_amount: f64,
    line_total: f64,
    expected_date: Option<NaiveDate>,
    contract_expiry: Option<NaiveDate>,
    contract_id: Option<Uuid>,
    contract_total: Option<f64>,
    contract_used: f64,
    price_deviation_pct: Option<f64>,
    today: NaiveDate,
) -> (Vec<String>, Vec<String>) {
    let mut blockers = Vec::new();
    let mut warnings = Vec::new();

    match supplier_status {
        None => blockers.push("供应商在主档里查不到".to_string()),
        Some("active") => {}
        Some(other) => blockers.push(format!("供应商状态是 {other}，不是启用")),
    }
    if frozen {
        blockers.push("供应商仍在冻结中，先解冻再批".to_string());
    }
    if item_count == 0 {
        blockers.push("空壳订单：一条明细都没有，先补齐明细".to_string());
    }
    if total_amount <= 0.0 {
        blockers.push("订单金额为 0，先核对明细金额".to_string());
    }
    let gap = round2(line_total - total_amount);
    if item_count > 0 && gap.abs() > 0.01 {
        blockers.push(format!(
            "明细合计 {:.2} 与表头 {:.2} 差 {:.2}，先对齐金额",
            line_total, total_amount, gap
        ));
    }
    if let Some(d) = expected_date {
        if d < today {
            blockers.push(format!(
                "交期 {} 已过 {} 天，批了也收不到货",
                d.format("%Y-%m-%d"),
                (today - d).num_days()
            ));
        }
    }
    if let Some(expiry) = contract_expiry {
        if expiry < today {
            blockers.push(format!("挂的合同 {} 已到期", expiry.format("%Y-%m-%d")));
        }
    }
    if let Some(dev) = price_deviation_pct {
        if dev > PRICE_BLOCK_PCT {
            blockers.push(format!("有明细单价高于近半年同料均价 {dev:.0}%，疑似填错"));
        }
    }

    if contract_id.is_none() && total_amount >= LARGE_NO_CONTRACT {
        warnings.push(format!(
            "{:.0} 元以上的单子没挂合同，额度无从校验",
            LARGE_NO_CONTRACT
        ));
    }
    if let (Some(total), true) = (contract_total, contract_id.is_some()) {
        let remaining = round2(total - contract_used);
        if remaining < total_amount {
            warnings.push(format!(
                "合同剩余额度 {remaining:.2} 不够本单 {total_amount:.2}"
            ));
        }
    }
    if let Some(dev) = price_deviation_pct {
        if dev > PRICE_WARN_PCT && dev <= PRICE_BLOCK_PCT {
            warnings.push(format!("有明细单价高于近半年同料均价 {dev:.0}%"));
        }
    }
    if let Some(d) = expected_date {
        let left = (d - today).num_days();
        if (0..TIGHT_LEAD_DAYS).contains(&left) {
            warnings.push(format!("离交期只剩 {left} 天，供应商可能来不及"));
        }
    }
    if total_amount >= LARGE_ORDER {
        warnings.push(format!("单张 {total_amount:.0} 元，金额偏大，建议复核"));
    }

    (blockers, warnings)
}

fn hint_for(
    action: ApprovalAction,
    total: f64,
    blockers: &[String],
    warnings: &[String],
) -> String {
    match action {
        ApprovalAction::Fix => blockers
            .first()
            .cloned()
            .unwrap_or_else(|| "有硬挡，先修".to_string()),
        ApprovalAction::Review => warnings
            .first()
            .cloned()
            .unwrap_or_else(|| "可以批，但先看一眼".to_string()),
        ApprovalAction::Approve => format!("{total:.2}，明细与供应商都对得上，可以批"),
    }
}

fn board_hint(total: i64, ready: i64, review: i64, blocked: i64, amount: f64) -> String {
    if total == 0 {
        return "没有待审批的采购订单".to_string();
    }
    let mut parts = vec![format!("{total} 张待审批（{amount:.0} 元）")];
    if ready > 0 {
        parts.push(format!("{ready} 张可直接批"));
    }
    if review > 0 {
        parts.push(format!("{review} 张建议复看"));
    }
    if blocked > 0 {
        parts.push(format!("{blocked} 张被挡"));
    }
    if ready == 0 && review == 0 && blocked == 0 {
        parts.push("都已经处理过".to_string());
    }
    parts.join("，")
}

pub(crate) async fn load_rows(
    scope: &mut ScopedTxn<'_>,
    tenant: Uuid,
) -> Result<Vec<ApprovalRow>, sqlx::Error> {
    let pending = sqlx::query_as::<_, PendingRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.id, po.po_no, po.supplier_id,
               s.name AS supplier_name, s.status AS supplier_status,
               EXISTS (
                   SELECT 1 FROM scm.supplier_freeze_records f
                   WHERE f.supplier_id = po.supplier_id AND f.deleted_at IS NULL
                     AND f.status <> 'released'
               ) AS frozen,
               po.order_date, po.expected_date,
               po.total_amount::float8 AS total_amount,
               po.contract_id,
               pc.contract_no, pc.expiry_date AS contract_expiry,
               pc.total_amount::float8 AS contract_total,
               COALESCE((
                   SELECT SUM(o2.total_amount) FROM scm.purchase_orders o2
                   WHERE o2.contract_id = po.contract_id AND o2.deleted_at IS NULL
                     AND o2.tenant_id = po.tenant_id AND o2.id <> po.id
                     AND o2.status IN ('approved', 'confirmed', 'closed')
               ), 0)::float8 AS contract_used,
               COALESCE(it.cnt, 0)::bigint AS item_count,
               COALESCE(it.amount, 0)::float8 AS line_total
        FROM scm.purchase_orders po
        LEFT JOIN scm.suppliers s ON s.id = po.supplier_id
        LEFT JOIN scm.purchase_contracts pc
               ON pc.id = po.contract_id AND pc.deleted_at IS NULL
        LEFT JOIN LATERAL (
            SELECT COUNT(*)::bigint AS cnt, SUM(i.total_price)::float8 AS amount
            FROM scm.purchase_order_items i
            WHERE i.order_id = po.id AND i.deleted_at IS NULL
        ) it ON TRUE
        WHERE po.deleted_at IS NULL AND po.tenant_id = $1::uuid AND po.status = 'pending'
        ORDER BY po.expected_date NULLS LAST, po.created_at
        LIMIT 200
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut *scope)
    .await?;

    if pending.is_empty() {
        return Ok(Vec::new());
    }

    let ids: Vec<Uuid> = pending.iter().map(|p| p.id).collect();
    let deviations = sqlx::query_as::<_, (Uuid, f64)>(only_own_schema_query!(
        "scm",
        r#"
        SELECT oi.order_id,
               COALESCE(MAX((oi.unit_price - av.avg_price) / av.avg_price * 100), 0)::float8 AS max_dev
        FROM scm.purchase_order_items oi
        JOIN LATERAL (
            SELECT AVG(pi.unit_price) AS avg_price
            FROM scm.purchase_order_items pi
            JOIN scm.purchase_orders p2 ON p2.id = pi.order_id
            WHERE pi.item_name = oi.item_name AND pi.deleted_at IS NULL
              AND p2.deleted_at IS NULL AND p2.tenant_id = oi.tenant_id
              AND p2.status IN ('approved', 'confirmed', 'closed')
              AND p2.order_date >= (now() - interval '180 days')
        ) av ON TRUE
        WHERE oi.order_id = ANY($1) AND oi.deleted_at IS NULL
          AND av.avg_price > 0
          AND oi.tenant_id = $2::uuid AND oi.unit_price IS NOT NULL
        GROUP BY oi.order_id
        "#
    ))
    .bind(&ids)
    .bind(tenant)
    .fetch_all(&mut *scope)
    .await?;

    let dev_map: HashMap<Uuid, f64> = deviations
        .into_iter()
        .filter(|(_, d)| d.is_finite())
        .collect();

    let today = Utc::now().date_naive();
    let mut out = Vec::with_capacity(pending.len());
    for p in pending {
        let expected_date = p.expected_date.map(|d| d.date_naive());
        let dev = dev_map
            .get(&p.id)
            .copied()
            .map(|d| (d * 10.0).round() / 10.0);
        let (blockers, warnings) = evaluate(
            p.supplier_status.as_deref(),
            p.frozen,
            p.item_count,
            p.total_amount,
            p.line_total,
            expected_date,
            p.contract_expiry,
            p.contract_id,
            p.contract_total,
            p.contract_used,
            dev,
            today,
        );
        let action = next_action(blockers.len(), warnings.len());
        let contract_remaining = p.contract_total.map(|t| round2(t - p.contract_used));

        out.push(ApprovalRow {
            order_id: p.id.to_string(),
            po_no: p.po_no.clone(),
            supplier_id: p.supplier_id.map(|v| v.to_string()),
            supplier_name: p.supplier_name.clone(),
            supplier_status: p.supplier_status.clone(),
            frozen: p.frozen,
            order_date: p.order_date.map(|d| d.format("%Y-%m-%d").to_string()),
            expected_date: expected_date.map(|d| d.format("%Y-%m-%d").to_string()),
            days_to_deliver: expected_date.map(|d| (d - today).num_days()),
            total_amount: round2(p.total_amount),
            item_count: p.item_count,
            line_total: round2(p.line_total),
            amount_gap: round2(p.line_total - p.total_amount),
            contract_no: p.contract_no.clone(),
            contract_expiry: p.contract_expiry.map(|d| d.format("%Y-%m-%d").to_string()),
            contract_total: p.contract_total.map(round2),
            contract_used: round2(p.contract_used),
            contract_remaining,
            price_deviation_pct: dev,
            can_approve: matches!(action, ApprovalAction::Approve | ApprovalAction::Review),
            next_action: action,
            hint: hint_for(action, round2(p.total_amount), &blockers, &warnings),
            blockers,
            warnings,
        });
    }

    Ok(out)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:approve"])),
    path = "/purchase-orders/approval-board",
    responses(
        (status = 200, description = "采购订单审批看板（待批/已批/驳回一屏）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_order_approval_board",
    tag = "SCM/purchase"
)]
pub async fn board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<ApprovalBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(t) => t,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:approve",
        &ModulePermission::PurchaseOrderApprove,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立审批体检作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let mut rows = match load_rows(&mut scope, tenant).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询待审批订单失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询待审批订单失败", e));
        }
    };

    let total = count_i64(rows.len());
    let ready = count_i64(
        rows.iter()
            .filter(|r| r.next_action == ApprovalAction::Approve)
            .count(),
    );
    let review = count_i64(
        rows.iter()
            .filter(|r| r.next_action == ApprovalAction::Review)
            .count(),
    );
    let blocked = count_i64(
        rows.iter()
            .filter(|r| r.next_action == ApprovalAction::Fix)
            .count(),
    );
    let ready_amount = round2(
        rows.iter()
            .filter(|r| r.can_approve)
            .map(|r| r.total_amount)
            .sum(),
    );
    let hint = board_hint(total, ready, review, blocked, ready_amount);

    if q.only.as_deref() == Some("risk") {
        rows.retain(|r| r.next_action != ApprovalAction::Approve);
    }

    drop(scope);
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    ApiResponse::success(
        ApprovalBoard {
            total,
            ready,
            review,
            blocked,
            ready_amount,
            rows,
            hint,
        },
        "审批体检",
    )
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ApproveBatchRequest {
    #[serde(default)]
    pub order_ids: Option<Vec<String>>,
    #[serde(default)]
    pub dry_run: Option<bool>,
    #[serde(default)]
    pub remarks: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApproveResult {
    pub order_id: String,
    pub po_no: String,
    pub supplier_name: Option<String>,
    pub total_amount: f64,
    pub ok: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApproveSummary {
    pub requested: i64,
    pub approved: i64,
    pub skipped: i64,
    pub dry_run: bool,
    pub results: Vec<ApproveResult>,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:approve"])),
    path = "/purchase-orders/approve-batch",
    request_body = serde_json::Value,
    responses(
        (status = 200, description = "批量审批采购订单（支持部分失败明细）", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    operation_id = "scm_order_approval_approve_batch",
    tag = "SCM/purchase"
)]
pub async fn approve_batch(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApproveBatchRequest>,
) -> ApiResponse<ApproveSummary> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(t) => t,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:purchase-order:approve",
        &ModulePermission::PurchaseOrderApprove,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立批量审批作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let rows = match load_rows(&mut scope, tenant).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询待审批订单失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询待审批订单失败", e));
        }
    };

    let wanted: Option<Vec<String>> = req
        .order_ids
        .as_ref()
        .map(|v| v.iter().map(|s| s.trim().to_string()).collect());
    let dry_run = req.dry_run.unwrap_or(false);
    let approver = claims.username.clone();
    let extra = req
        .remarks
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut results = Vec::new();
    let mut approved = 0_i64;
    let mut skipped = 0_i64;

    for row in rows.iter() {
        if results.len() >= APPROVE_LIMIT {
            break;
        }
        if let Some(list) = &wanted {
            if !list.iter().any(|v| v == &row.order_id || v == &row.po_no) {
                continue;
            }
        } else if !row.can_approve {
            continue;
        }

        if !row.can_approve {
            skipped += 1;
            results.push(ApproveResult {
                order_id: row.order_id.clone(),
                po_no: row.po_no.clone(),
                supplier_name: row.supplier_name.clone(),
                total_amount: row.total_amount,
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
            approved += 1;
            results.push(ApproveResult {
                order_id: row.order_id.clone(),
                po_no: row.po_no.clone(),
                supplier_name: row.supplier_name.clone(),
                total_amount: row.total_amount,
                ok: true,
                reason: "可审批（试算未落库）".to_string(),
            });
            continue;
        }

        let order_id = match Uuid::parse_str(&row.order_id) {
            Ok(v) => v,
            Err(_) => {
                skipped += 1;
                results.push(ApproveResult {
                    order_id: row.order_id.clone(),
                    po_no: row.po_no.clone(),
                    supplier_name: row.supplier_name.clone(),
                    total_amount: row.total_amount,
                    ok: false,
                    reason: "订单 id 不合法".to_string(),
                });
                continue;
            }
        };

        let now = Utc::now();
        let note = match extra {
            Some(e) => format!("审批通过 ({approver}): {e}"),
            None => format!("审批通过 ({approver})"),
        };
        let updated = sqlx::query(only_own_schema_query!(
            "scm",
            "UPDATE scm.purchase_orders \
             SET status = 'approved', updated_at = $1, \
                 remarks = CASE WHEN remarks IS NULL OR remarks = '' THEN $2 \
                                ELSE remarks || ' | ' || $2 END \
             WHERE id = $3 AND tenant_id = $4::uuid AND deleted_at IS NULL AND status = 'pending'"
        ))
        .bind(now)
        .bind(&note)
        .bind(order_id)
        .bind(tenant)
        .execute(&mut scope)
        .await;

        match updated {
            Ok(r) if r.rows_affected() == 0 => {
                skipped += 1;
                results.push(ApproveResult {
                    order_id: row.order_id.clone(),
                    po_no: row.po_no.clone(),
                    supplier_name: row.supplier_name.clone(),
                    total_amount: row.total_amount,
                    ok: false,
                    reason: "状态已变化（可能刚被别人处理），刷新后再试".to_string(),
                });
            }
            Ok(_) => {
                approved += 1;
                results.push(ApproveResult {
                    order_id: row.order_id.clone(),
                    po_no: row.po_no.clone(),
                    supplier_name: row.supplier_name.clone(),
                    total_amount: row.total_amount,
                    ok: true,
                    reason: "已审批".to_string(),
                });
            }
            Err(e) => {
                tracing::error!("批量审批写入失败: {}", e);
                skipped += 1;
                results.push(ApproveResult {
                    order_id: row.order_id.clone(),
                    po_no: row.po_no.clone(),
                    supplier_name: row.supplier_name.clone(),
                    total_amount: row.total_amount,
                    ok: false,
                    reason: "写入审批结果失败".to_string(),
                });
            }
        }
    }

    // 指定了单号却没匹配到任何待审批单
    if let (Some(list), true) = (&wanted, results.is_empty()) {
        return ApiResponse::bad_request(&format!(
            "指定的 {} 张订单都不在待审批列表里（可能已审批或已取消）",
            list.len()
        ));
    }

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    let hint = if results.is_empty() {
        "没有可审批的订单".to_string()
    } else if dry_run {
        format!("试算：{approved} 张可批，{skipped} 张会被挡下")
    } else if approved == 0 {
        format!("没有批成，{skipped} 张被挡下，先看原因")
    } else if skipped > 0 {
        format!("审批 {approved} 张，{skipped} 张被挡下")
    } else {
        format!("审批 {approved} 张")
    };

    ApiResponse::success(
        ApproveSummary {
            requested: count_i64(results.len()),
            approved,
            skipped,
            dry_run,
            results,
            hint,
        },
        "批量审批完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn clean() -> (Vec<String>, Vec<String>) {
        evaluate(
            Some("active"),
            false,
            2,
            100.0,
            100.0,
            Some(day(2026, 12, 20)),
            None,
            None,
            None,
            0.0,
            None,
            day(2026, 12, 2),
        )
    }

    #[test]
    fn clean_order_can_be_approved() {
        let (b, w) = clean();
        assert!(b.is_empty() && w.is_empty());
        assert_eq!(next_action(b.len(), w.len()), ApprovalAction::Approve);
    }

    #[test]
    fn shell_order_is_blocked() {
        let (b, _) = evaluate(
            Some("active"),
            false,
            0,
            0.0,
            0.0,
            Some(day(2026, 12, 20)),
            None,
            None,
            None,
            0.0,
            None,
            day(2026, 12, 2),
        );
        assert!(b.iter().any(|s| s.contains("空壳")));
        assert_eq!(next_action(b.len(), 0), ApprovalAction::Fix);
    }

    #[test]
    fn amount_gap_is_blocked() {
        let (b, _) = evaluate(
            Some("active"),
            false,
            2,
            100.0,
            120.0,
            Some(day(2026, 12, 20)),
            None,
            None,
            None,
            0.0,
            None,
            day(2026, 12, 2),
        );
        assert!(b.iter().any(|s| s.contains("差 20.00")));
    }

    #[test]
    fn frozen_supplier_is_blocked() {
        let (b, _) = evaluate(
            Some("active"),
            true,
            1,
            100.0,
            100.0,
            Some(day(2026, 12, 20)),
            None,
            None,
            None,
            0.0,
            None,
            day(2026, 12, 2),
        );
        assert!(b.iter().any(|s| s.contains("冻结")));
    }

    #[test]
    fn past_delivery_date_is_blocked() {
        let (b, _) = evaluate(
            Some("active"),
            false,
            1,
            100.0,
            100.0,
            Some(day(2026, 11, 28)),
            None,
            None,
            None,
            0.0,
            None,
            day(2026, 12, 2),
        );
        assert!(b.iter().any(|s| s.contains("已过 4 天")));
    }

    #[test]
    fn small_price_deviation_only_warns() {
        let (b, w) = evaluate(
            Some("active"),
            false,
            1,
            100.0,
            100.0,
            Some(day(2026, 12, 20)),
            None,
            None,
            None,
            0.0,
            Some(35.0),
            day(2026, 12, 2),
        );
        assert!(b.is_empty());
        assert!(w.iter().any(|s| s.contains("35%")));
        assert_eq!(next_action(0, w.len()), ApprovalAction::Review);
    }

    #[test]
    fn absurd_price_is_blocked() {
        let (b, _) = evaluate(
            Some("active"),
            false,
            1,
            100.0,
            100.0,
            Some(day(2026, 12, 20)),
            None,
            None,
            None,
            0.0,
            Some(180.0),
            day(2026, 12, 2),
        );
        assert!(b.iter().any(|s| s.contains("疑似填错")));
    }

    #[test]
    fn contract_remaining_shortage_warns() {
        let (b, w) = evaluate(
            Some("active"),
            false,
            1,
            80.0,
            80.0,
            Some(day(2026, 12, 20)),
            Some(day(2027, 1, 1)),
            Some(Uuid::nil()),
            Some(100.0),
            50.0,
            None,
            day(2026, 12, 2),
        );
        assert!(b.is_empty());
        assert!(w.iter().any(|s| s.contains("剩余额度")));
    }

    #[test]
    fn board_hint_counts_buckets() {
        let h = board_hint(5, 3, 1, 1, 12_000.0);
        assert!(h.contains("可直接批"));
        assert!(h.contains("被挡"));
    }
}
