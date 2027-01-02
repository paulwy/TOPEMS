//! 采购申请落地体检与批量转单（T146）。
//!
//! 采购申请（PR）批完就躺在列表里没人管：草稿放半个月、审批过了缺供应商、
//! 有了供应商又没明细、明明能转单却还挂着等月底集中处理。列表只能按状态筛，
//! 看不出「这张卡在哪一步、卡了多久、能不能一键转」。
//!
//! 本模块把 draft / pending / approved / converted 的申请逐张分档：
//! 可转单 / 缺供应商 / 缺明细 / 草稿太久 / 审批太久 / 已转单，
//! 并支持勾选后批量落成 draft 采购订单（试算不落库、逐张独立事务）。
//!
//! 口径：
//! - 「卡太久」默认 3 天（`staleDays` 可调），从 created_at 起算；
//! - 已存在未删采购订单的申请一律视为已转单，不重复落单（幂等）；
//! - 转单复用 `purchase_requisition::insert_order_from_requisition`，
//!   与单张转单完全同一条路径：建单头 → 复制明细 → 重算金额 → 申请置 converted。

use axum::{
    extract::{Extension, Query, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::purchase_requisition::{self, OrderInsertError};
use super::receipt_board::begin_tenant_txn;
use super::ApiState;
use crate::models::purchase_requisition::PurchaseRequisition;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

const DEFAULT_STALE_DAYS: i32 = 3;
const MAX_ROWS: i64 = 500;
const CONVERT_LIMIT: usize = 50;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-requisitions/landing-board", get(landing_board))
        .route(
            "/purchase-requisitions/landing-convert",
            post(landing_convert),
        )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LandingAction {
    /// 已审批、供应商与明细齐全，可以转单
    Ready,
    /// 已审批但缺供应商
    BlockedNoSupplier,
    /// 已审批但没有明细行
    BlockedNoItems,
    /// 草稿停留太久
    StaleDraft,
    /// 审批中停留太久
    StalePending,
    /// 已转单
    Converted,
    /// 正常在途（刚提交/刚建草稿）
    InFlight,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LandingRow {
    pub requisition_id: String,
    pub requisition_no: Option<String>,
    pub title: String,
    pub status: String,
    pub approval_status: Option<String>,
    pub supplier_id: Option<String>,
    pub supplier_name: Option<String>,
    pub total_amount: Option<f64>,
    pub item_count: i64,
    pub has_order: bool,
    pub required_date: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub age_days: i64,
    pub blockers: Vec<String>,
    pub warnings: Vec<String>,
    pub can_convert: bool,
    pub next_action: LandingAction,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LandingBoard {
    pub rows: Vec<LandingRow>,
    pub total: i64,
    pub ready: i64,
    pub blocked: i64,
    pub stale: i64,
    pub converted: i64,
    pub ready_amount: f64,
    pub stale_days: i32,
    pub hint: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LandingQuery {
    #[serde(default)]
    pub only: Option<String>,
    #[serde(default)]
    pub stale_days: Option<i32>,
}

#[derive(Debug, FromRow)]
struct BoardRaw {
    id: Uuid,
    requisition_no: Option<String>,
    title: String,
    status: String,
    approval_status: Option<String>,
    supplier_id: Option<Uuid>,
    supplier_name: Option<String>,
    total_amount: Option<f64>,
    required_date: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    age_days: i64,
    item_count: i64,
    has_order: bool,
}

fn decimal_to_f64(v: rust_decimal::Decimal) -> f64 {
    use rust_decimal::prelude::ToPrimitive;
    v.to_f64().unwrap_or(0.0)
}

fn round2(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return 0.0;
    }
    (v * 100.0).round() / 100.0
}

/// 单张申请的落地判定。
#[must_use]
pub fn classify(
    status: &str,
    age_days: i64,
    item_count: i64,
    has_supplier: bool,
    has_order: bool,
    stale_days: i32,
) -> (LandingAction, Vec<String>, Vec<String>, String) {
    let mut blockers = Vec::new();
    let mut warnings = Vec::new();
    let stale = i64::from(stale_days);

    match status {
        "converted" => (
            LandingAction::Converted,
            blockers,
            warnings,
            "已生成采购订单".to_string(),
        ),
        "approved" => {
            if has_order {
                (
                    LandingAction::Converted,
                    blockers,
                    warnings,
                    "已生成采购订单".to_string(),
                )
            } else if !has_supplier {
                blockers.push("已审批但缺供应商，转单会被挡".to_string());
                (
                    LandingAction::BlockedNoSupplier,
                    blockers,
                    warnings,
                    "先在申请里补选供应商，再转采购订单".to_string(),
                )
            } else if item_count <= 0 {
                blockers.push("已审批但没有明细行，转出来是空壳订单".to_string());
                (
                    LandingAction::BlockedNoItems,
                    blockers,
                    warnings,
                    "先补申请明细，再转采购订单".to_string(),
                )
            } else {
                if age_days >= stale {
                    warnings.push(format!("审批通过后已挂 {age_days} 天未转单"));
                }
                (
                    LandingAction::Ready,
                    blockers,
                    warnings,
                    "可批量转采购订单".to_string(),
                )
            }
        }
        "draft" if age_days >= stale => {
            warnings.push(format!("草稿已停留 {age_days} 天，没人提交"));
            (
                LandingAction::StaleDraft,
                blockers,
                warnings,
                "确认还要不要：提交审批，或删掉重提".to_string(),
            )
        }
        "pending" if age_days >= stale => {
            warnings.push(format!("审批中已等待 {age_days} 天"));
            (
                LandingAction::StalePending,
                blockers,
                warnings,
                "催审批，避免需求过期才下单".to_string(),
            )
        }
        _ => {
            let hint = if status == "draft" {
                "草稿，等待提交".to_string()
            } else {
                "审批中".to_string()
            };
            (LandingAction::InFlight, blockers, warnings, hint)
        }
    }
}

pub(crate) async fn load_rows(
    scope: &mut topems_shared_db::ScopedTxn<'_>,
    tenant: Uuid,
    stale_days: i32,
) -> Result<Vec<LandingRow>, sqlx::Error> {
    let raws = sqlx::query_as::<_, BoardRaw>(only_own_schema_query!(
        "scm",
        r#"
        SELECT r.id, r.requisition_no, r.title, r.status, r.approval_status,
               r.supplier_id, r.supplier_name, r.total_amount::float8 AS total_amount,
               r.required_date, r.created_at,
               GREATEST(0, EXTRACT(DAY FROM now() - r.created_at)::int)::bigint AS age_days,
               (SELECT COUNT(*) FROM scm.purchase_requisition_items i
                 WHERE i.requisition_id = r.id AND i.deleted_at IS NULL) AS item_count,
               EXISTS (SELECT 1 FROM scm.purchase_orders po
                        WHERE po.requisition_id = r.id AND po.deleted_at IS NULL) AS has_order
        FROM scm.purchase_requisitions r
        WHERE r.deleted_at IS NULL AND r.tenant_id = $1::uuid
          AND r.status IN ('draft', 'pending', 'approved', 'converted')
        ORDER BY r.created_at DESC
        LIMIT $2
        "#
    ))
    .bind(tenant)
    .bind(MAX_ROWS)
    .fetch_all(&mut *scope)
    .await?;

    let mut out = Vec::with_capacity(raws.len());
    for r in raws {
        let (action, blockers, warnings, hint) = classify(
            &r.status,
            r.age_days,
            r.item_count,
            r.supplier_id.is_some(),
            r.has_order,
            stale_days,
        );
        let can_convert = action == LandingAction::Ready;
        out.push(LandingRow {
            requisition_id: r.id.to_string(),
            requisition_no: r.requisition_no,
            title: r.title,
            status: r.status,
            approval_status: r.approval_status,
            supplier_id: r.supplier_id.map(|v| v.to_string()),
            supplier_name: r.supplier_name,
            total_amount: r.total_amount.map(round2),
            item_count: r.item_count,
            has_order: r.has_order,
            required_date: r.required_date,
            created_at: r.created_at,
            age_days: r.age_days,
            blockers,
            warnings,
            can_convert,
            next_action: action,
            hint,
        });
    }
    Ok(out)
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-requisition:read"])),
    path = "/purchase-requisitions/landing-board",
    params(
        ("only" = Option<String>, Query, description = "筛选：risk 只看需要处理的"),
        ("stale_days" = Option<i32>, Query, description = "停留超过多少天算卡住，1-90，默认 3")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]
async fn landing_board(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<LandingQuery>,
) -> ApiResponse<LandingBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(t) => t,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-requisition:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let stale_days = q.stale_days.unwrap_or(DEFAULT_STALE_DAYS).clamp(1, 90);

    let mut scope = match state.db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("复用请求事务失败: {}", e);
            return ApiResponse::server_error("rls transaction unavailable");
        }
    };
    let mut rows = match load_rows(&mut scope, tenant, stale_days).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询申请落地体检失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询申请落地体检失败", e));
        }
    };
    drop(scope);
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let total = count_i64(rows.len());
    let ready = count_i64(rows.iter().filter(|r| r.can_convert).count());
    let blocked = count_i64(
        rows.iter()
            .filter(|r| {
                matches!(
                    r.next_action,
                    LandingAction::BlockedNoSupplier | LandingAction::BlockedNoItems
                )
            })
            .count(),
    );
    let stale = count_i64(
        rows.iter()
            .filter(|r| {
                matches!(
                    r.next_action,
                    LandingAction::StaleDraft | LandingAction::StalePending
                )
            })
            .count(),
    );
    let converted_count = rows
        .iter()
        .filter(|r| r.next_action == LandingAction::Converted)
        .count();
    let converted = count_i64(converted_count);
    let ready_amount = round2(
        rows.iter()
            .filter(|r| r.can_convert)
            .map(|r| r.total_amount.unwrap_or(0.0))
            .sum(),
    );

    if q.only.as_deref() == Some("risk") {
        rows.retain(|r| {
            !matches!(
                r.next_action,
                LandingAction::Converted | LandingAction::InFlight
            )
        });
    }

    let hint = format!(
        "{total} 张申请：{ready} 张可直接转单（{ready_amount:.2} 元）、{blocked} 张缺供应商/明细、{stale} 张卡超过 {stale_days} 天、{converted} 张已转单"
    );

    ApiResponse::success(
        LandingBoard {
            rows,
            total,
            ready,
            blocked,
            stale,
            converted,
            ready_amount,
            stale_days,
            hint,
        },
        "采购申请落地体检",
    )
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConvertRequest {
    #[serde(default)]
    pub ids: Option<Vec<String>>,
    #[serde(default)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertOutcome {
    pub requisition_id: String,
    pub requisition_no: Option<String>,
    pub title: String,
    pub ok: bool,
    pub created: bool,
    pub po_no: Option<String>,
    pub amount: Option<f64>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertSummary {
    pub requested: i64,
    pub converted: i64,
    pub skipped: i64,
    pub dry_run: bool,
    pub amount: f64,
    pub results: Vec<ConvertOutcome>,
    pub hint: String,
}

fn fail_outcome(id: &str, reason: String) -> ConvertOutcome {
    ConvertOutcome {
        requisition_id: id.to_string(),
        requisition_no: None,
        title: String::new(),
        ok: false,
        created: false,
        po_no: None,
        amount: None,
        reason,
    }
}

async fn convert_one(state: &ApiState, tenant: Uuid, id: &str, dry_run: bool) -> ConvertOutcome {
    let rid = match Uuid::parse_str(id) {
        Ok(v) => v,
        Err(_) => return fail_outcome(id, "申请 id 不合法".to_string()),
    };
    let mut txn = match begin_tenant_txn(state, tenant).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("开申请转单事务失败: {}", e);
            return fail_outcome(id, "事务开启失败".to_string());
        }
    };
    let mut scope = match state.db.scope_with(&mut txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立申请转单事务作用域失败: {}", e);
            return fail_outcome(id, "事务作用域创建失败".to_string());
        }
    };

    let req = match sqlx::query_as::<_, PurchaseRequisition>(only_own_schema_query!(
        "scm",
        "SELECT * FROM scm.purchase_requisitions \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL \
         FOR UPDATE"
    ))
    .bind(rid)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(v)) => v,
        Ok(None) => return fail_outcome(id, "申请不存在或已删除".to_string()),
        Err(e) => {
            tracing::error!("读取申请失败: {}", e);
            return fail_outcome(id, "读取申请失败".to_string());
        }
    };

    let base = ConvertOutcome {
        requisition_id: id.to_string(),
        requisition_no: req.requisition_no.clone(),
        title: req.title.clone(),
        ok: false,
        created: false,
        po_no: None,
        amount: req.total_amount.map(|v| round2(decimal_to_f64(v))),
        reason: String::new(),
    };

    if req.status != "approved" {
        return ConvertOutcome {
            reason: format!("状态是 {}，只有已审批的申请能转单", req.status),
            ..base
        };
    }
    if req.supplier_id.is_none() {
        return ConvertOutcome {
            reason: "缺供应商，先补选再转单".to_string(),
            ..base
        };
    }

    if let Some(existing) =
        purchase_requisition::load_requisition_order(&mut scope, rid, tenant).await
    {
        let po_no = existing
            .get("po_no")
            .and_then(|v| v.as_str())
            .map(ToString::to_string);
        drop(scope);
        let _ = txn.commit().await;
        return ConvertOutcome {
            ok: true,
            created: false,
            po_no,
            reason: "已有采购订单，跳过".to_string(),
            ..base
        };
    }

    let items: i64 = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.purchase_requisition_items \
         WHERE requisition_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(rid)
    .bind(tenant)
    .fetch_one(&mut scope)
    .await
    {
        Ok(n) => n,
        // 计数失败不得静默成 0——否则会报「没有明细行」而跳过转单，掩盖真实故障
        Err(e) => {
            tracing::warn!(error = %e, requisition_id = %rid, "统计申请单明细行失败");
            return ConvertOutcome {
                reason: "统计申请单明细行失败，未转单".to_string(),
                ..base
            };
        }
    };
    if items <= 0 {
        return ConvertOutcome {
            reason: "没有明细行，转出来是空壳订单".to_string(),
            ..base
        };
    }

    if dry_run {
        return ConvertOutcome {
            ok: true,
            created: true,
            reason: "试算：将生成 draft 采购订单".to_string(),
            ..base
        };
    }

    let inserted =
        purchase_requisition::insert_order_from_requisition(&mut scope, tenant, &req).await;
    match inserted {
        Ok((_order_id, po_no, amount)) => {
            drop(scope);
            if let Err(e) = txn.commit().await {
                tracing::error!("提交申请转单事务失败: {}", e);
                return ConvertOutcome {
                    reason: "提交失败".to_string(),
                    ..base
                };
            }
            ConvertOutcome {
                ok: true,
                created: true,
                po_no: Some(po_no),
                amount: amount.map(round2).or(base.amount),
                reason: "已生成 draft 采购订单".to_string(),
                ..base
            }
        }
        Err(OrderInsertError::AlreadyExists(existing)) => {
            let po_no = existing
                .get("po_no")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            drop(scope);
            let _ = txn.commit().await;
            ConvertOutcome {
                ok: true,
                created: false,
                po_no,
                reason: "并发下已生成订单，按幂等处理".to_string(),
                ..base
            }
        }
        Err(OrderInsertError::MissingItems(msg)) => ConvertOutcome {
            reason: msg,
            ..base
        },
        Err(OrderInsertError::Failed(msg)) => {
            tracing::error!("申请转单失败: {}", msg);
            ConvertOutcome {
                reason: msg,
                ..base
            }
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-requisition:write"])),
    request_body = ConvertRequest,
    path = "/purchase-requisitions/landing-convert",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "参数错误"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]
async fn landing_convert(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<ConvertRequest>,
) -> ApiResponse<ConvertSummary> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-requisition:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let ids = match req.ids {
        Some(v) if !v.is_empty() => v,
        _ => return ApiResponse::error(400, "请选择要转单的采购申请"),
    };
    if ids.len() > CONVERT_LIMIT {
        return ApiResponse::error(400, &format!("单次最多转 {CONVERT_LIMIT} 张申请"));
    }

    let mut results = Vec::with_capacity(ids.len());
    for id in &ids {
        results.push(convert_one(&state, tenant, id, req.dry_run).await);
    }
    let converted = count_i64(results.iter().filter(|r| r.created).count());
    let skipped = count_i64(results.len()) - converted;
    let amount = round2(
        results
            .iter()
            .filter(|r| r.created)
            .map(|r| r.amount.unwrap_or(0.0))
            .sum(),
    );
    let hint = if req.dry_run {
        format!("试算 {converted} 张：将生成 {amount:.2} 元 draft 订单，未落库")
    } else {
        format!("转单 {converted} 张：生成 {amount:.2} 元 draft 订单")
    };

    ApiResponse::success(
        ConvertSummary {
            requested: count_i64(ids.len()),
            converted,
            skipped,
            dry_run: req.dry_run,
            amount,
            results,
            hint,
        },
        "采购申请批量转单",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approved_ready_needs_supplier_and_items() {
        let (a, b, _, _) = classify("approved", 10, 3, true, false, 3);
        assert_eq!(a, LandingAction::Ready);
        assert!(b.is_empty());

        let (a, b, _, _) = classify("approved", 1, 3, false, false, 3);
        assert_eq!(a, LandingAction::BlockedNoSupplier);
        assert_eq!(b.len(), 1);

        let (a, b, _, _) = classify("approved", 1, 0, true, false, 3);
        assert_eq!(a, LandingAction::BlockedNoItems);
        assert_eq!(b.len(), 1);
    }

    #[test]
    fn approved_with_existing_order_is_converted() {
        let (a, _, _, _) = classify("approved", 30, 3, true, true, 3);
        assert_eq!(a, LandingAction::Converted);
    }

    #[test]
    fn stale_buckets_respect_threshold() {
        let (a, _, w, _) = classify("draft", 5, 1, false, false, 3);
        assert_eq!(a, LandingAction::StaleDraft);
        assert_eq!(w.len(), 1);

        let (a, _, w, _) = classify("pending", 5, 1, false, false, 3);
        assert_eq!(a, LandingAction::StalePending);
        assert_eq!(w.len(), 1);

        let (a, _, w, _) = classify("draft", 1, 1, false, false, 3);
        assert_eq!(a, LandingAction::InFlight);
        assert!(w.is_empty());
    }

    #[test]
    fn converted_status_short_circuits() {
        let (a, _, _, hint) = classify("converted", 99, 0, false, false, 3);
        assert_eq!(a, LandingAction::Converted);
        assert!(hint.contains("已生成"));
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _ = create_routes();
    }
}
