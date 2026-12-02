//! 采购异常总览（T144）。
//!
//! T139~T143 把采购链路上的每段都做了体检：待审批卡点、转单失败、没收货、
//! 库存没进账、退货没冲销、退货未结算。但六个体检入口分散在三个页面，
//! 采购负责人想知道「今天到底哪里卡住了」，得挨个点开看。
//!
//! 本模块不复刻判定规则，直接复用各体检模块的 `load_rows`，把六类结果
//! 收敛成一屏：每类给出问题数、涉及金额、最久天数、前几条问题单据，
//! 并带上目标页面与体检参数，前端点进去就是对应面板。

use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use super::order_approval::{self, ApprovalAction};
use super::po_price_board::{self, PriceAction};
use super::receipt_board::{self, ReceiptAction};
use super::return_stock_closure::{self, ClosureAction};
use super::stock_reconcile::{self, ReconcileAction};
use super::{inbound_transfer, ApiState};
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};

/// 每类最多带回几条问题单据。
const DEFAULT_LIMIT: usize = 6;
const DEFAULT_DAYS: i32 = 90;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-anomalies/overview", get(overview))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnomalyItem {
    pub id: String,
    pub doc_no: String,
    pub party: Option<String>,
    pub detail: String,
    pub amount: f64,
    pub days: Option<i64>,
    /// critical / warning / ok
    pub severity: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnomalySection {
    pub key: &'static str,
    pub title: &'static str,
    /// 前端跳转的页面路由
    pub page: &'static str,
    /// 前端跳转时带上的体检参数（?check=）
    pub check: &'static str,
    pub total: i64,
    pub issues: i64,
    pub ready: i64,
    /// 能处理但还没处理的（待办，不算异常）
    pub pending: i64,
    pub amount: f64,
    pub oldest_days: Option<i64>,
    pub severity: &'static str,
    pub hint: String,
    pub items: Vec<AnomalyItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AnomalyOverview {
    pub sections: Vec<AnomalySection>,
    pub total_issues: i64,
    pub total_amount: f64,
    pub worst: Option<&'static str>,
    pub worst_title: Option<&'static str>,
    pub days: i32,
    pub generated_at: DateTime<Utc>,
    pub hint: String,
}

#[derive(Debug, Deserialize, Default)]
pub struct OverviewQuery {
    #[serde(default)]
    pub days: Option<i32>,
    #[serde(default)]
    pub limit: Option<usize>,
}

fn round2(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return 0.0;
    }
    (v * 100.0).round() / 100.0
}

#[must_use]
pub fn severity_rank(s: &str) -> u8 {
    match s {
        "critical" => 3,
        "warning" => 2,
        "ok" => 1,
        _ => 0,
    }
}

#[must_use]
pub fn worst_of<'a>(a: &'a str, b: &'a str) -> &'a str {
    if severity_rank(a) >= severity_rank(b) {
        a
    } else {
        b
    }
}

/// 把一组单据收敛成一段总览。
#[must_use]
pub fn build_section(
    key: &'static str,
    title: &'static str,
    page: &'static str,
    check: &'static str,
    total: i64,
    ready: i64,
    pending: i64,
    hint: String,
    mut items: Vec<AnomalyItem>,
    limit: usize,
) -> AnomalySection {
    items.sort_by(|a, b| {
        severity_rank(b.severity)
            .cmp(&severity_rank(a.severity))
            .then(b.amount.total_cmp(&a.amount))
            .then(b.days.unwrap_or(-1).cmp(&a.days.unwrap_or(-1)))
    });
    let issues =
        i64::try_from(items.iter().filter(|i| i.severity != "ok").count()).unwrap_or(i64::MAX);
    let amount = round2(
        items
            .iter()
            .filter(|i| i.severity != "ok")
            .map(|i| i.amount)
            .sum(),
    );
    let oldest_days = items.iter().filter_map(|i| i.days).max();
    let mut severity = "ok";
    for i in &items {
        severity = worst_of(severity, i.severity);
    }
    items.truncate(limit);
    AnomalySection {
        key,
        title,
        page,
        check,
        total,
        issues,
        ready,
        pending,
        amount,
        oldest_days,
        severity,
        hint,
        items,
    }
}

/// 六类体检的问题总数与金额。
#[must_use]
pub fn summarize(sections: &[AnomalySection]) -> (i64, f64, Option<(&'static str, &'static str)>) {
    let total_issues = sections.iter().map(|s| s.issues).sum();
    let total_amount = round2(
        sections
            .iter()
            .filter(|s| s.issues > 0)
            .map(|s| s.amount)
            .sum(),
    );
    let worst = sections
        .iter()
        .filter(|s| s.issues > 0)
        .max_by(|a, b| {
            severity_rank(a.severity)
                .cmp(&severity_rank(b.severity))
                .then(a.issues.cmp(&b.issues))
                .then(a.amount.total_cmp(&b.amount))
        })
        .map(|s| (s.key, s.title));
    (total_issues, total_amount, worst)
}

fn severity_of(blockers: usize, warnings: usize) -> &'static str {
    if blockers > 0 {
        "critical"
    } else if warnings > 0 {
        "warning"
    } else {
        "ok"
    }
}

fn first_reason(blockers: &[String], warnings: &[String], hint: &str) -> String {
    blockers
        .first()
        .or_else(|| warnings.first())
        .cloned()
        .unwrap_or_else(|| hint.to_string())
}

fn approval_items(rows: Vec<order_approval::ApprovalRow>) -> (i64, i64, i64, Vec<AnomalyItem>) {
    let total = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    let ready = i64::try_from(
        rows.iter()
            .filter(|r| r.next_action == ApprovalAction::Approve)
            .count(),
    )
    .unwrap_or(i64::MAX);
    let mut items = Vec::with_capacity(rows.len());
    for r in &rows {
        let severity = match r.next_action {
            ApprovalAction::Approve => "ok",
            ApprovalAction::Review => "warning",
            ApprovalAction::Fix => "critical",
        };
        items.push(AnomalyItem {
            id: r.order_id.clone(),
            doc_no: r.po_no.clone(),
            party: r.supplier_name.clone(),
            detail: first_reason(&r.blockers, &r.warnings, &r.hint),
            amount: round2(r.total_amount),
            days: r.days_to_deliver,
            severity,
        });
    }
    (total, ready, ready, items)
}

fn transfer_items(rows: Vec<inbound_transfer::TransferRow>) -> (i64, i64, i64, Vec<AnomalyItem>) {
    let total = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    let ready = i64::try_from(rows.iter().filter(|r| r.can_transfer).count()).unwrap_or(i64::MAX);
    let mut items = Vec::with_capacity(rows.len());
    for r in &rows {
        let severity = match r.next_action {
            inbound_transfer::TransferAction::Transfer => "ok",
            inbound_transfer::TransferAction::Retry => "warning",
            inbound_transfer::TransferAction::Done => "ok",
            inbound_transfer::TransferAction::Fix | inbound_transfer::TransferAction::Broken => {
                "critical"
            }
        };
        items.push(AnomalyItem {
            id: r.order_id.clone(),
            doc_no: r.po_no.clone(),
            party: r.supplier_name.clone(),
            detail: first_reason(&r.blockers, &r.warnings, &r.hint),
            amount: round2(r.total_amount),
            days: r.days_to_deliver,
            severity,
        });
    }
    (total, ready, ready, items)
}

fn receipt_items(rows: Vec<receipt_board::ReceiptRow>) -> (i64, i64, i64, Vec<AnomalyItem>) {
    let total = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    let ready = i64::try_from(rows.iter().filter(|r| r.can_receive).count()).unwrap_or(i64::MAX);
    let mut items = Vec::with_capacity(rows.len());
    for r in &rows {
        let severity = match r.next_action {
            ReceiptAction::Receive => "ok",
            ReceiptAction::Review => "warning",
            ReceiptAction::Fix => "critical",
        };
        items.push(AnomalyItem {
            id: r.inbound_id.clone(),
            doc_no: r.order_number.clone(),
            party: r.supplier_name.clone(),
            detail: first_reason(&r.blockers, &r.warnings, &r.hint),
            amount: round2(r.amount),
            days: r.days_late.or(Some(r.aging_days)),
            severity,
        });
    }
    (total, ready, ready, items)
}

fn reconcile_items(rows: Vec<stock_reconcile::ReconcileRow>) -> (i64, i64, i64, Vec<AnomalyItem>) {
    let total = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    let ready = i64::try_from(
        rows.iter()
            .filter(|r| r.next_action == ReconcileAction::Ok)
            .count(),
    )
    .unwrap_or(i64::MAX);
    let pending = i64::try_from(rows.iter().filter(|r| r.can_fix).count()).unwrap_or(i64::MAX);
    let mut items = Vec::with_capacity(rows.len());
    for r in &rows {
        let severity = match r.next_action {
            ReconcileAction::Ok => "ok",
            ReconcileAction::Backfill | ReconcileAction::Adjust => "warning",
            ReconcileAction::Review => "critical",
        };
        items.push(AnomalyItem {
            id: r.inbound_id.clone(),
            doc_no: r.order_number.clone(),
            party: r.supplier_name.clone(),
            detail: first_reason(&r.blockers, &r.warnings, &r.hint),
            amount: 0.0,
            days: r.days_since,
            severity,
        });
    }
    (total, ready, pending, items)
}

fn closure_items(rows: Vec<return_stock_closure::ClosureRow>) -> (i64, i64, i64, Vec<AnomalyItem>) {
    let total = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    let ready = i64::try_from(
        rows.iter()
            .filter(|r| r.next_action == ClosureAction::Ok)
            .count(),
    )
    .unwrap_or(i64::MAX);
    let pending = i64::try_from(rows.iter().filter(|r| r.can_post).count()).unwrap_or(i64::MAX);
    let mut items = Vec::with_capacity(rows.len());
    for r in &rows {
        let severity = match r.next_action {
            ClosureAction::Ok => "ok",
            ClosureAction::Post => "warning",
            ClosureAction::Reverse => "critical",
        };
        items.push(AnomalyItem {
            id: r.return_id.clone(),
            doc_no: r.return_number.clone(),
            party: r.supplier_name.clone(),
            detail: first_reason(&r.blockers, &r.warnings, &r.hint),
            amount: round2(r.settlement_amount),
            days: r.days_since,
            severity,
        });
    }
    (total, ready, pending, items)
}

fn price_items(rows: Vec<po_price_board::PriceRow>) -> (i64, i64, i64, Vec<AnomalyItem>) {
    let mut items = Vec::new();
    let mut used = 0i64;
    let mut ready = 0i64;
    let mut pending = 0i64;
    for r in rows {
        used += 1;
        // 没有历史成交不算异常，只是核价时缺参照，单独记成待办
        if r.next_action == PriceAction::NoBaseline {
            pending += 1;
            items.push(AnomalyItem {
                id: r.item_id.clone(),
                doc_no: format!("{} 行{}", r.po_no, r.line_no),
                party: r.supplier_name.clone(),
                detail: format!("{} 缺同料历史成交价，需人工核价", r.item_name),
                amount: 0.0,
                days: None,
                severity: "ok",
            });
            continue;
        }
        if r.next_action == PriceAction::Ok {
            continue;
        }
        if r.can_revise {
            ready += 1;
        }
        let severity = match r.next_action {
            PriceAction::High | PriceAction::Zero => "critical",
            PriceAction::Low | PriceAction::Watch => "warning",
            _ => "ok",
        };
        items.push(AnomalyItem {
            id: r.item_id.clone(),
            doc_no: format!("{} 行{}", r.po_no, r.line_no),
            party: r.supplier_name.clone(),
            detail: first_reason(
                &r.blockers,
                &r.warnings,
                &format!("{} 单价 {:.2}", r.item_name, r.unit_price),
            ),
            amount: r.impact_amount,
            days: None,
            severity,
        });
    }
    (used, ready, pending, items)
}

fn settlement_items(
    rows: &[return_stock_closure::ClosureRow],
) -> (i64, i64, i64, Vec<AnomalyItem>) {
    let total = i64::try_from(rows.len()).unwrap_or(i64::MAX);
    let mut items = Vec::new();
    let mut unsettled = 0i64;
    for r in rows {
        if r.settlement_mode.is_some() {
            continue;
        }
        unsettled += 1;
        items.push(AnomalyItem {
            id: r.return_id.clone(),
            doc_no: r.return_number.clone(),
            party: r.supplier_name.clone(),
            detail: format!(
                "退货已{}，但退款/换货/折让/核销还没定",
                if r.status == "completed" {
                    "办结"
                } else {
                    "发运"
                }
            ),
            amount: round2(r.settlement_amount),
            days: r.days_since,
            severity: "warning",
        });
    }
    (total, total - unsettled, unsettled, items)
}

#[utoipa::path(
    get,
    path = "/api/scm/purchase-anomalies/overview",
    tag = "SCM/purchase-anomaly",
    params(
        ("days" = Option<i32>, Query, description = "统计窗口天数，默认 90"),
        ("limit" = Option<usize>, Query, description = "每类最多返回条数，默认 6")
    ),
    responses(
        (status = 200, description = "采购异常总览（六类体检收成一屏）"),
        (status = 500, description = "服务内部错误")
    ),
    security(("BearerAuth" = ["scm:purchase-order:read"]))
)]
pub async fn overview(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<OverviewQuery>,
) -> ApiResponse<AnomalyOverview> {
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
    let days = q.days.unwrap_or(DEFAULT_DAYS).clamp(1, 365);
    let limit = q.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, 20);

    let transfer_rows = match inbound_transfer::load_rows(txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("总览查询转单体检失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询转单体检失败", e));
        }
    };
    let receipt_rows = match receipt_board::load_rows(txn, tenant).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("总览查询收货体检失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询收货体检失败", e));
        }
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("总览复用请求事务失败: {}", e);
            return ApiResponse::server_error("rls transaction unavailable");
        }
    };
    let approval_rows = match order_approval::load_rows(&mut scope, tenant).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("总览查询审批体检失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询审批体检失败", e));
        }
    };
    let reconcile_rows = match stock_reconcile::load_rows(&mut scope, tenant, days).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("总览查询入库对账失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询入库对账失败", e));
        }
    };
    let price_rows = match po_price_board::load_rows(&mut scope, tenant, days).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("总览查询价格体检失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询价格体检失败", e));
        }
    };
    let closure_rows = match return_stock_closure::load_rows(&mut scope, tenant).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("总览查询退货冲销失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询退货冲销失败", e));
        }
    };
    drop(scope);
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let (a_total, a_ready, a_pending, a_items) = approval_items(approval_rows);
    let (t_total, t_ready, t_pending, t_items) = transfer_items(transfer_rows);
    let (r_total, r_ready, r_pending, r_items) = receipt_items(receipt_rows);
    let (s_total, s_ready, s_pending, s_items) = reconcile_items(reconcile_rows);
    let (p_total, p_ready, p_pending, p_items) = price_items(price_rows);
    let (k_total, k_ready, k_pending, k_items) = closure_items(closure_rows.clone());
    let (st_total, st_ready, st_pending, st_items) = settlement_items(&closure_rows);

    let sections = vec![
        build_section(
            "approval",
            "待审批卡点",
            "/scm/purchase-orders",
            "approval",
            a_total,
            a_ready,
            a_pending,
            format!("待审批 {a_total} 张，其中 {} 张可直接批", a_ready),
            a_items,
            limit,
        ),
        build_section(
            "transfer",
            "审批后没转单",
            "/scm/purchase-orders",
            "transfer",
            t_total,
            t_ready,
            t_pending,
            format!("已审批待转 {t_total} 张，其中 {t_ready} 张可转"),
            t_items,
            limit,
        ),
        build_section(
            "receipt",
            "该收没收 / 收货异常",
            "/scm/purchase-orders",
            "receipt",
            r_total,
            r_ready,
            r_pending,
            format!("待收货 {r_total} 张，其中 {r_ready} 张可收"),
            r_items,
            limit,
        ),
        build_section(
            "stock",
            "收货没进库存账",
            "/scm/inventory-ledger",
            "stock",
            s_total,
            s_ready,
            s_pending,
            format!("近 {days} 天入库 {s_total} 张，{s_ready} 张已对平"),
            s_items,
            limit,
        ),
        build_section(
            "price",
            "待下单明细价格异常",
            "/scm/purchase-orders",
            "price",
            p_total,
            p_ready,
            p_pending,
            format!("{p_total} 条待下单明细，{p_ready} 条偏高可按均价改价，{p_pending} 条缺历史价"),
            p_items,
            limit,
        ),
        build_section(
            "return",
            "退货没冲库存 / 多冲",
            "/scm/incoming-returns",
            "return",
            k_total,
            k_ready,
            k_pending,
            format!("退货 {k_total} 张，{k_ready} 张已冲平"),
            k_items,
            limit,
        ),
        build_section(
            "settle",
            "退货未结算",
            "/scm/incoming-returns",
            "settle",
            st_total,
            st_ready,
            st_pending,
            format!(
                "{st_total} 张退货里 {} 张还没定结算方式",
                st_total - st_ready
            ),
            st_items,
            limit,
        ),
    ];

    let (total_issues, total_amount, worst) = summarize(&sections);
    let hint = match worst {
        Some((_, title)) if total_issues > 0 => format!(
            "七类体检 {total_issues} 处异常，涉及 {:.2} 元；先处理「{title}」",
            total_amount
        ),
        _ => "七类体检全部干净，没有待处理异常".to_string(),
    };

    ApiResponse::success(
        AnomalyOverview {
            sections,
            total_issues,
            total_amount,
            worst: worst.map(|w| w.0),
            worst_title: worst.map(|w| w.1),
            days,
            generated_at: Utc::now(),
            hint,
        },
        "采购异常总览",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(doc: &str, severity: &'static str, amount: f64, days: Option<i64>) -> AnomalyItem {
        AnomalyItem {
            id: doc.to_string(),
            doc_no: doc.to_string(),
            party: None,
            detail: String::new(),
            amount,
            days,
            severity,
        }
    }

    #[test]
    fn severity_rank_orders_critical_first() {
        assert_eq!(severity_rank("critical"), 3);
        assert_eq!(severity_rank("warning"), 2);
        assert_eq!(severity_rank("ok"), 1);
        assert_eq!(worst_of("ok", "warning"), "warning");
        assert_eq!(worst_of("critical", "warning"), "critical");
    }

    #[test]
    fn build_section_counts_and_sorts() {
        let s = build_section(
            "x",
            "X",
            "/p",
            "x",
            4,
            1,
            2,
            "h".into(),
            vec![
                item("A", "ok", 100.0, Some(1)),
                item("B", "warning", 50.0, Some(9)),
                item("C", "critical", 10.0, Some(3)),
                item("D", "critical", 500.0, None),
            ],
            3,
        );
        assert_eq!(s.issues, 3);
        assert_eq!(s.amount, 560.0);
        assert_eq!(s.oldest_days, Some(9));
        assert_eq!(s.severity, "critical");
        assert_eq!(s.items.len(), 3);
        // 同为 critical 时金额大的在前
        assert_eq!(s.items[0].doc_no, "D");
        assert_eq!(s.items[1].doc_no, "C");
        assert_eq!(s.items[2].doc_no, "B");
    }

    #[test]
    fn build_section_all_clean_is_ok() {
        let s = build_section(
            "x",
            "X",
            "/p",
            "x",
            1,
            1,
            0,
            "h".into(),
            vec![item("A", "ok", 100.0, None)],
            6,
        );
        assert_eq!(s.issues, 0);
        assert_eq!(s.severity, "ok");
        assert_eq!(s.amount, 0.0);
    }

    #[test]
    fn summarize_picks_most_severe() {
        let clean = build_section(
            "a",
            "A",
            "/p",
            "a",
            1,
            1,
            0,
            String::new(),
            vec![item("1", "ok", 0.0, None)],
            6,
        );
        let warn = build_section(
            "b",
            "B",
            "/p",
            "b",
            2,
            0,
            2,
            String::new(),
            vec![
                item("2", "warning", 30.0, None),
                item("3", "warning", 20.0, None),
            ],
            6,
        );
        let crit = build_section(
            "c",
            "C",
            "/p",
            "c",
            1,
            0,
            0,
            String::new(),
            vec![item("4", "critical", 5.0, None)],
            6,
        );
        let (issues, amount, worst) = summarize(&[clean, warn, crit]);
        assert_eq!(issues, 3);
        assert_eq!(amount, 55.0);
        assert_eq!(worst.map(|w| w.0), Some("c"));
    }

    #[test]
    fn summarize_empty_is_quiet() {
        let (issues, amount, worst) = summarize(&[]);
        assert_eq!(issues, 0);
        assert_eq!(amount, 0.0);
        assert!(worst.is_none());
    }

    #[test]
    fn settlement_items_skip_settled_rows() {
        let mk = |no: &str, mode: Option<&str>, status: &str| return_stock_closure::ClosureRow {
            return_id: no.to_string(),
            return_number: no.to_string(),
            status: status.to_string(),
            material_name: None,
            material_code: None,
            unit: None,
            quantity: 1.0,
            supplier_name: None,
            po_no: None,
            warehouse_name: None,
            shipped_at: None,
            days_since: Some(5),
            movement_count: 0,
            movement_quantity: 0.0,
            gap: 0.0,
            movement_no: None,
            settlement_mode: mode.map(str::to_string),
            settlement_amount: 12.0,
            blockers: vec![],
            warnings: vec![],
            can_post: false,
            next_action: ClosureAction::Ok,
            hint: String::new(),
        };
        let rows = vec![
            mk("R1", None, "shipped"),
            mk("R2", None, "completed"),
            mk("R3", Some("refund"), "completed"),
        ];
        let (total, ready, pending, items) = settlement_items(&rows);
        assert_eq!(total, 3);
        assert_eq!(ready, 1);
        assert_eq!(pending, 2);
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|i| i.severity == "warning"));
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _ = create_routes();
    }
}
