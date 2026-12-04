//! 采购订单综合体检（T166）。
//!
//! T151–T165 每一项体检都单独一个弹窗：合同挂接、请购来源、额度、合同价、供应商主数据……
//! 采购要判断「这张单到底能不能往下走」，得把五六个窗一个个点开对单号。
//! 这里把同一张订单上的所有硬信号合成一行一档：
//! 无合同 / 合同失效 / 超合同额度 / 高于合同价 / 无请购来源 / 供应商未登记，
//! 给出命中项、风险分与一句话处置建议，一页看完再决定批不批。
//!
//! 口径：
//! - 只看在途订单（排除 closed / cancelled / rejected / draft / pending），
//!   已关闭的单不再体检；
//! - 合同状态取 approved / active 且未过期才算有效；
//! - 超额度 = 同合同下所有在途订单金额之和 > 合同总额（本单计入）；
//! - 高于合同价沿用 T164 的名称归一化匹配与 ±2% 容忍带；
//! - 供应商未登记 = supplier_id 在 `scm.suppliers` 里找不到（含已删除）。

use axum::{
    extract::{Extension, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::contract_item_execution::name_matches;
use super::po_contract_price::{classify, PriceStatus};
use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

/// 风险分拿到这个数算高危。
const HIGH_SCORE: i64 = 3;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/health-check", get(board))
        .route("/purchase-orders/health-check/export", get(export))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    NoContract,
    ContractInvalid,
    OverQuota,
    PriceAboveContract,
    NoRequisition,
    SupplierMissing,
}

impl Flag {
    fn code(self) -> &'static str {
        match self {
            Self::NoContract => "no_contract",
            Self::ContractInvalid => "contract_invalid",
            Self::OverQuota => "over_quota",
            Self::PriceAboveContract => "price_above_contract",
            Self::NoRequisition => "no_requisition",
            Self::SupplierMissing => "supplier_missing",
        }
    }

    fn weight(self) -> i64 {
        match self {
            Self::NoContract | Self::ContractInvalid | Self::OverQuota => 2,
            Self::PriceAboveContract | Self::NoRequisition | Self::SupplierMissing => 1,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::NoContract => "未挂合同",
            Self::ContractInvalid => "合同失效",
            Self::OverQuota => "超合同额度",
            Self::PriceAboveContract => "单价高于合同价",
            Self::NoRequisition => "无请购来源",
            Self::SupplierMissing => "供应商未登记",
        }
    }
}

/// 命中项编码 → 中文标签（复核、导出共用）。
#[must_use]
pub(crate) fn flag_label(code: &str) -> &'static str {
    match code {
        "no_contract" => "未挂合同",
        "contract_invalid" => "合同失效",
        "over_quota" => "超合同额度",
        "price_above_contract" => "单价高于合同价",
        "no_requisition" => "无请购来源",
        "supplier_missing" => "供应商未登记",
        _ => "其他",
    }
}

/// 风险档：>=3 高危、1–2 关注、0 正常。
#[must_use]
pub fn risk_of(score: i64) -> &'static str {
    if score >= HIGH_SCORE {
        "high"
    } else if score > 0 {
        "medium"
    } else {
        "ok"
    }
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    /// 只看有风险（风险分 > 0）的订单。
    pub risk: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthRow {
    pub order_id: String,
    pub po_no: String,
    pub status: String,
    pub supplier_name: Option<String>,
    pub total_amount: f64,
    pub order_date: Option<String>,
    pub contract_no: Option<String>,
    pub score: i64,
    pub risk: String,
    pub flags: Vec<String>,
    pub flag_labels: Vec<String>,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthBoard {
    pub rows: Vec<HealthRow>,
    pub total_orders: i64,
    pub high: i64,
    pub medium: i64,
    pub ok: i64,
    pub no_contract: i64,
    pub contract_invalid: i64,
    pub over_quota: i64,
    pub price_above_contract: i64,
    pub no_requisition: i64,
    pub supplier_missing: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-check",
    operation_id = "scm_purchase_orders_health_check",
    params(("risk" = Option<bool>, Query, description = "只看有风险的订单")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<HealthBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let risk_only = q.risk.unwrap_or(false);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let result = collect(&mut *txn, tenant, risk_only).await;
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    match result {
        Ok(data) => ApiResponse::success(data, "ok"),
        Err(e) => {
            tracing::error!("查询订单综合体检失败: {}", e);
            ApiResponse::from(TopemsError::internal("查询订单综合体检失败", e))
        }
    }
}

/// 体检清单导出（T170）。
///
/// 周会留档、给供应商发整改函都要这张表。为了不出现“看板和导出两张口径”，
/// 导出直接复用 `collect`，只是把同样的行换成 CSV。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-check/export",
    operation_id = "scm_purchase_orders_health_check_export",
    params(("risk" = Option<bool>, Query, description = "只看有风险的订单")),
    responses(
        (status = 200, description = "CSV 附件"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
pub async fn export(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> Response {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        // 这里返回的是 CSV 而不是 JSON，需要显式钉住 ApiResponse 的类型参数。
        let denied: axum::Json<ApiResponse<HealthBoard>> = e;
        return denied.0.into_response();
    }
    let tenant = match require_tenant_bind::<HealthBoard>(&claims) {
        Ok(v) => v,
        Err(e) => return e.0.into_response(),
    };
    let risk_only = q.risk.unwrap_or(false);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return csv_failure("rls transaction unavailable");
    };
    let result = collect(&mut *txn, tenant, risk_only).await;
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let board = match result {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("导出订单综合体检失败: {}", e);
            return csv_failure("导出订单综合体检失败");
        }
    };

    let mut csv =
        String::from("订单号,状态,供应商,订单金额,订单日期,合同号,风险分,风险档,命中项,结论\n");
    for r in &board.rows {
        let line = [
            r.po_no.as_str(),
            r.status.as_str(),
            r.supplier_name.as_deref().unwrap_or(""),
            &format!("{:.2}", r.total_amount),
            r.order_date.as_deref().unwrap_or(""),
            r.contract_no.as_deref().unwrap_or(""),
            &r.score.to_string(),
            risk_label(&r.risk),
            &r.flag_labels.join("|"),
            r.hint.as_str(),
        ]
        .iter()
        .map(|v| csv_field(v))
        .collect::<Vec<_>>()
        .join(",");
        csv.push_str(&line);
        csv.push('\n');
    }

    // 汇总行留档，省得事后只看到明细对不上总数。
    csv.push('\n');
    csv.push_str(&csv_field(&board.hint));
    csv.push('\n');

    // Excel 打开 UTF-8 CSV 需要 BOM，否则中文列名会变乱码。
    csv_to_response(format!("\u{feff}{csv}"), "采购订单体检清单")
}

fn risk_label(risk: &str) -> &'static str {
    match risk {
        "high" => "高危",
        "medium" => "关注",
        _ => "正常",
    }
}

pub(crate) fn csv_field(v: &str) -> String {
    if v.contains(',') || v.contains('"') || v.contains('\n') || v.contains('\r') {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.to_string()
    }
}

pub(crate) fn csv_to_response(body: String, stem: &str) -> Response {
    let filename = format!("{stem}_{}.csv", chrono::Local::now().format("%Y%m%d_%H%M"));
    // 中文文件名在部分客户端会乱码，同时给一个 ASCII 兜底名。
    let ascii = format!(
        "po_health_check_{}.csv",
        chrono::Local::now().format("%Y%m%d_%H%M")
    );
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename=\"{ascii}\"; filename*=UTF-8''{}",
                    url_escape(&filename)
                ),
            ),
        ],
        body,
    )
        .into_response()
}

fn url_escape(raw: &str) -> String {
    raw.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                char::from(b).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub(crate) fn csv_failure(msg: &str) -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        [(
            header::CONTENT_TYPE,
            "application/json; charset=utf-8".to_string(),
        )],
        format!("{{\"code\":500,\"message\":\"{}\"}}", msg),
    )
        .into_response()
}

/// 只读聚合，JSON 看板与 CSV 导出共用，保证两边口径一致。
pub(crate) async fn collect(
    txn: &mut PgConnection,
    tenant: Uuid,
    risk_only: bool,
) -> Result<HealthBoard, sqlx::Error> {
    let order_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT o.id::text AS order_id,
               o.po_no,
               o.status,
               COALESCE(o.supplier_id::text, '') AS supplier_id,
               s.name AS supplier_name,
               COALESCE(o.total_amount, 0)::float8 AS total_amount,
               COALESCE(to_char(o.order_date, 'YYYY-MM-DD'), '') AS order_date,
               COALESCE(o.requisition_id::text, '') AS requisition_id,
               COALESCE(o.contract_id::text, '') AS contract_id,
               c.contract_no,
               c.status AS contract_status,
               (c.expiry_date IS NOT NULL AND c.expiry_date < CURRENT_DATE) AS contract_expired,
               COALESCE(c.total_amount, 0)::float8 AS contract_amount
        FROM scm.purchase_orders o
        LEFT JOIN scm.suppliers s ON s.id = o.supplier_id AND s.deleted_at IS NULL
        LEFT JOIN scm.purchase_contracts c ON c.id = o.contract_id AND c.deleted_at IS NULL
        WHERE o.tenant_id = $1::uuid AND o.deleted_at IS NULL
          AND o.status NOT IN ('draft', 'pending', 'rejected', 'cancelled', 'closed')
        ORDER BY o.po_no ASC
        LIMIT 2000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut *txn)
    .await;

    let contract_item_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(ci.product_name, '') AS product_name,
               COALESCE(ci.unit_price, 0)::float8 AS unit_price
        FROM scm.purchase_contract_items ci
        JOIN scm.purchase_contracts c ON c.id = ci.contract_id
        WHERE ci.tenant_id = $1::uuid AND ci.deleted_at IS NULL
          AND c.tenant_id = $1::uuid AND c.deleted_at IS NULL
          AND c.status IN ('approved', 'active')
          AND (c.expiry_date IS NULL OR c.expiry_date >= CURRENT_DATE)
        LIMIT 4000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut *txn)
    .await;

    let order_item_rows = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT oi.order_id::text AS order_id,
               COALESCE(oi.item_name, '') AS item_name,
               COALESCE(oi.unit_price, 0)::float8 AS unit_price
        FROM scm.purchase_order_items oi
        JOIN scm.purchase_orders o ON o.id = oi.order_id
        WHERE oi.tenant_id = $1::uuid AND oi.deleted_at IS NULL
          AND o.tenant_id = $1::uuid AND o.deleted_at IS NULL
          AND o.status NOT IN ('draft', 'pending', 'rejected', 'cancelled', 'closed')
        LIMIT 6000
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut *txn)
    .await;

    let order_rows = order_rows?;
    let contract_item_rows = contract_item_rows?;
    let order_item_rows = order_item_rows?;

    let contract_items: Vec<(String, f64)> = contract_item_rows
        .iter()
        .filter_map(|r| {
            let name: String = r.try_get("product_name").ok()?;
            let price: f64 = r.try_get("unit_price").unwrap_or(0.0);
            Some((name, price))
        })
        .collect();

    // 订单 → 是否存在高于合同价的明细
    let mut price_above: HashMap<String, bool> = HashMap::new();
    for r in order_item_rows {
        let order_id: String = r.try_get("order_id").unwrap_or_default();
        let item_name: String = r.try_get("item_name").unwrap_or_default();
        let unit_price: f64 = r.try_get("unit_price").unwrap_or(0.0);
        let mut worse = false;
        for (cname, cprice) in &contract_items {
            if *cprice <= 0.0 || !name_matches(&item_name, cname) {
                continue;
            }
            if matches!(
                classify(unit_price, Some(*cprice)),
                PriceStatus::High | PriceStatus::Over
            ) {
                worse = true;
                break;
            }
        }
        price_above
            .entry(order_id)
            .and_modify(|v| *v |= worse)
            .or_insert(worse);
    }

    let mut orders: Vec<_> = order_rows.iter().collect();
    // 同合同在途金额合计（用于超额度判定）
    let mut by_contract: HashMap<String, f64> = HashMap::new();
    for r in &order_rows {
        let cid: String = r.try_get("contract_id").unwrap_or_default();
        if cid.is_empty() {
            continue;
        }
        let amount: f64 = r.try_get("total_amount").unwrap_or(0.0);
        *by_contract.entry(cid).or_insert(0.0) += amount;
    }
    // 稳定排序：风险分高的在前，同分按金额降序
    orders.sort_by(|a, b| {
        let score_of = |r: &sqlx::postgres::PgRow| -> i64 {
            let mut s = 0;
            let cid: String = r.try_get("contract_id").unwrap_or_default();
            if cid.is_empty() {
                s += 2;
            }
            let cstatus: String = r.try_get("contract_status").unwrap_or_default();
            let expired: bool = r.try_get("contract_expired").unwrap_or(false);
            if !cid.is_empty() && (expired || !matches!(cstatus.as_str(), "approved" | "active")) {
                s += 2;
            }
            let ca: f64 = r.try_get("contract_amount").unwrap_or(0.0);
            if !cid.is_empty() && ca > 0.0 && by_contract.get(&cid).copied().unwrap_or(0.0) > ca {
                s += 2;
            }
            if r.try_get::<String, _>("requisition_id")
                .unwrap_or_default()
                .is_empty()
            {
                s += 1;
            }
            if r.try_get::<Option<String>, _>("supplier_name")
                .unwrap_or(None)
                .is_none()
            {
                s += 1;
            }
            s
        };
        score_of(b).cmp(&score_of(a)).then_with(|| {
            let av: f64 = a.try_get("total_amount").unwrap_or(0.0);
            let bv: f64 = b.try_get("total_amount").unwrap_or(0.0);
            bv.partial_cmp(&av).unwrap_or(std::cmp::Ordering::Equal)
        })
    });

    let mut rows = Vec::with_capacity(orders.len());
    let mut high = 0_i64;
    let mut medium = 0_i64;
    let mut ok = 0_i64;
    let mut count = HashMap::<&'static str, i64>::new();

    for r in orders {
        let order_id: String = r.try_get("order_id").unwrap_or_default();
        let contract_id: String = r.try_get("contract_id").unwrap_or_default();
        let contract_status: String = r.try_get("contract_status").unwrap_or_default();
        let contract_expired: bool = r.try_get("contract_expired").unwrap_or(false);
        let contract_amount: f64 = r.try_get("contract_amount").unwrap_or(0.0);
        let amount: f64 = r.try_get("total_amount").unwrap_or(0.0);
        let requisition_id: String = r.try_get("requisition_id").unwrap_or_default();
        let supplier_name: Option<String> = r.try_get("supplier_name").ok();

        let mut flags: Vec<Flag> = Vec::new();
        if contract_id.is_empty() {
            flags.push(Flag::NoContract);
        } else if contract_expired || !matches!(contract_status.as_str(), "approved" | "active") {
            flags.push(Flag::ContractInvalid);
        } else if contract_amount > 0.0
            && by_contract.get(&contract_id).copied().unwrap_or(0.0) > contract_amount
        {
            flags.push(Flag::OverQuota);
        }
        if price_above.get(&order_id).copied().unwrap_or(false) {
            flags.push(Flag::PriceAboveContract);
        }
        if requisition_id.is_empty() {
            flags.push(Flag::NoRequisition);
        }
        if supplier_name.is_none() {
            flags.push(Flag::SupplierMissing);
        }

        let score: i64 = flags.iter().map(|f| f.weight()).sum();
        for f in &flags {
            *count.entry(f.code()).or_insert(0) += 1;
        }
        let risk = risk_of(score);
        match risk {
            "high" => high += 1,
            "medium" => medium += 1,
            _ => ok += 1,
        }

        let hint = if flags.is_empty() {
            "六项检查全部通过".to_string()
        } else {
            format!(
                "命中 {} 项：{}",
                flags.len(),
                flags
                    .iter()
                    .map(|f| f.label())
                    .collect::<Vec<_>>()
                    .join("、")
            )
        };

        rows.push(HealthRow {
            order_id,
            po_no: r.try_get("po_no").unwrap_or_default(),
            status: r.try_get("status").unwrap_or_default(),
            supplier_name,
            total_amount: amount,
            order_date: r.try_get("order_date").ok(),
            contract_no: r.try_get("contract_no").ok(),
            score,
            risk: risk.to_string(),
            flags: flags.iter().map(|f| f.code().to_string()).collect(),
            flag_labels: flags.iter().map(|f| f.label().to_string()).collect(),
            hint,
        });
    }

    if risk_only {
        rows.retain(|r| r.score > 0);
    }

    let hint = format!(
        "{} 张在途订单：高危 {}、关注 {}、正常 {}；未挂合同 {}、合同失效 {}、超额度 {}、高于合同价 {}、无请购 {}、供应商未登记 {}",
        rows.len(),
        high,
        medium,
        ok,
        count.get("no_contract").copied().unwrap_or(0),
        count.get("contract_invalid").copied().unwrap_or(0),
        count.get("over_quota").copied().unwrap_or(0),
        count.get("price_above_contract").copied().unwrap_or(0),
        count.get("no_requisition").copied().unwrap_or(0),
        count.get("supplier_missing").copied().unwrap_or(0)
    );

    Ok(HealthBoard {
        total_orders: count_i64(rows.len()),
        high,
        medium,
        ok,
        no_contract: count.get("no_contract").copied().unwrap_or(0),
        contract_invalid: count.get("contract_invalid").copied().unwrap_or(0),
        over_quota: count.get("over_quota").copied().unwrap_or(0),
        price_above_contract: count.get("price_above_contract").copied().unwrap_or(0),
        no_requisition: count.get("no_requisition").copied().unwrap_or(0),
        supplier_missing: count.get("supplier_missing").copied().unwrap_or(0),
        hint,
        rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_maps_to_three_bands() {
        assert_eq!(risk_of(0), "ok");
        assert_eq!(risk_of(1), "medium");
        assert_eq!(risk_of(2), "medium");
        assert_eq!(risk_of(3), "high");
        assert_eq!(risk_of(6), "high");
    }

    #[test]
    fn hard_flags_weigh_more_than_soft() {
        assert_eq!(Flag::NoContract.weight(), 2);
        assert_eq!(Flag::ContractInvalid.weight(), 2);
        assert_eq!(Flag::OverQuota.weight(), 2);
        assert_eq!(Flag::PriceAboveContract.weight(), 1);
        assert_eq!(Flag::NoRequisition.weight(), 1);
        assert_eq!(Flag::SupplierMissing.weight(), 1);
    }

    #[test]
    fn flags_have_stable_codes() {
        assert_eq!(Flag::NoContract.code(), "no_contract");
        assert_eq!(Flag::SupplierMissing.code(), "supplier_missing");
        assert_eq!(Flag::NoContract.label(), "未挂合同");
    }
    #[test]
    fn csv_fields_escape_separators_and_quotes() {
        assert_eq!(csv_field("plain"), "plain");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field("line\nbreak"), "\"line\nbreak\"");
    }

    #[test]
    fn risk_labels_are_chinese_for_exports() {
        assert_eq!(risk_label("high"), "高危");
        assert_eq!(risk_label("medium"), "关注");
        assert_eq!(risk_label("ok"), "正常");
    }

    #[test]
    fn url_escape_keeps_ascii_and_encodes_cjk() {
        assert_eq!(
            url_escape("po_health_check_20260101.csv"),
            "po_health_check_20260101.csv"
        );
        assert_eq!(url_escape("体检"), "%E4%BD%93%E6%A3%80");
    }
}
