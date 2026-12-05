//! 采购订单终止剩余台账（T157）。
//!
//! 「终止剩余」只把订单置 `closed` 并写 `closed_reason`，页面关掉就再也找不到：
//! 这个月停了几单、哪家供应商老是被终止、什么原因居多，全靠回忆。
//!
//! 本模块把终止动作汇总成台账：
//! - `GET /purchase-orders/termination-ledger`：按关闭时间倒序列出被终止的订单，
//!   带供应商、合同、订单金额、明细行数、已入库单数、原因与开启天数；
//! - 汇总终止单数、涉及供应商、关闭金额、重复终止供应商，并按原因聚类给出
//!   占比最高的前几条。

use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::shared::cast::{clamp_i32, count_i64, ratio_i64};
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const MAX_ROWS: i64 = 500;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route(
        "/purchase-orders/termination-ledger",
        get(termination_ledger),
    )
}

#[derive(Debug, Deserialize)]
pub struct LedgerQuery {
    /// 最近多少天，默认 90。
    pub days: Option<i64>,
    /// 单号 / 供应商 / 原因关键字。
    pub keyword: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminationRow {
    pub order_id: String,
    pub order_no: String,
    pub supplier_name: Option<String>,
    pub contract_no: Option<String>,
    pub total_amount: f64,
    pub item_count: i64,
    pub inbound_count: i64,
    pub reason: String,
    pub closed_at: Option<String>,
    pub open_days: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminationReason {
    pub reason: String,
    pub count: i64,
    pub amount: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminationLedger {
    pub rows: Vec<TerminationRow>,
    pub total: i64,
    pub suppliers: i64,
    pub closed_amount: f64,
    pub repeat_suppliers: i64,
    pub avg_open_days: f64,
    pub top_reasons: Vec<TerminationReason>,
    pub window_days: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase:read"])),
    path = "/purchase-orders/termination-ledger",
    params(
        ("days" = Option<i64>, Query, description = "最近多少天，默认 90"),
        ("keyword" = Option<String>, Query, description = "单号 / 供应商 / 原因关键字")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn termination_ledger(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<LedgerQuery>,
) -> ApiResponse<TerminationLedger> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let days = q.days.unwrap_or(90).clamp(1, 3650);
    let keyword = q
        .keyword
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let raws = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT o.id, o.po_no, COALESCE(o.total_amount, 0)::float8 AS total_amount,
               COALESCE(o.closed_reason, '') AS closed_reason, o.closed_at,
               to_char(o.closed_at, 'YYYY-MM-DD HH24:MI') AS closed_at_text,
               (o.closed_at::date - o.created_at::date)::int AS open_days,
               COALESCE(sup.name, c.supplier_name) AS supplier_name,
               c.contract_no,
               (
                   SELECT COUNT(*)::int8 FROM scm.purchase_order_items i
                   WHERE i.order_id = o.id AND i.tenant_id = o.tenant_id
                     AND i.deleted_at IS NULL
               ) AS item_count,
               (
                   SELECT COUNT(*)::int8 FROM scm.wms_inbound_order_snapshots s
                   WHERE s.purchase_order_id = o.id AND s.tenant_id = o.tenant_id
                     AND s.deleted_at IS NULL
               ) AS inbound_count
        FROM scm.purchase_orders o
        LEFT JOIN scm.suppliers sup ON sup.id = o.supplier_id
        LEFT JOIN scm.purchase_contracts c
          ON c.id = o.contract_id AND c.tenant_id = o.tenant_id AND c.deleted_at IS NULL
        WHERE o.tenant_id = $1::uuid AND o.deleted_at IS NULL
          AND o.status = 'closed'
          AND o.closed_at IS NOT NULL
          AND COALESCE(o.closed_reason, '') <> ''
          AND o.closed_at >= NOW() - ($2::int * INTERVAL '1 day')
          AND (
                $3::text IS NULL
                OR o.po_no ILIKE '%' || $3::text || '%'
                OR COALESCE(sup.name, '') ILIKE '%' || $3::text || '%'
                OR COALESCE(o.closed_reason, '') ILIKE '%' || $3::text || '%'
              )
        ORDER BY o.closed_at DESC
        LIMIT $4
        "#
    ))
    .bind(tenant)
    .bind(clamp_i32(days))
    .bind(keyword)
    .bind(MAX_ROWS)
    .fetch_all(&mut **txn)
    .await;
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let raws = match raws {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询终止剩余台账失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询终止剩余台账失败", e));
        }
    };

    let mut rows = Vec::with_capacity(raws.len());
    let mut supplier_counts: HashMap<String, i64> = HashMap::new();
    let mut reason_counts: HashMap<String, (i64, f64)> = HashMap::new();
    let mut open_days_sum = 0_i64;
    let mut open_days_cnt = 0_i64;

    for r in raws {
        let order_id: Uuid = r.try_get("id").unwrap_or_default();
        let order_no: String = r.try_get("po_no").unwrap_or_default();
        let supplier_name: Option<String> = r.try_get("supplier_name").ok();
        let contract_no: Option<String> = r.try_get("contract_no").ok();
        let total_amount: f64 = r.try_get("total_amount").unwrap_or(0.0);
        let item_count: i64 = r.try_get("item_count").unwrap_or(0);
        let inbound_count: i64 = r.try_get("inbound_count").unwrap_or(0);
        let reason: String = r.try_get("closed_reason").unwrap_or_default();
        let closed_at: Option<String> = r.try_get("closed_at_text").ok();
        let open_days: Option<i64> = r
            .try_get::<Option<i32>, _>("open_days")
            .ok()
            .flatten()
            .map(i64::from);

        if let Some(name) = supplier_name.as_deref() {
            if !name.is_empty() {
                *supplier_counts.entry(name.to_string()).or_insert(0) += 1;
            }
        }
        let entry = reason_counts.entry(reason.clone()).or_insert((0, 0.0));
        entry.0 += 1;
        entry.1 += total_amount;
        if let Some(d) = open_days {
            if d >= 0 {
                open_days_sum += d;
                open_days_cnt += 1;
            }
        }

        rows.push(TerminationRow {
            order_id: order_id.to_string(),
            order_no,
            supplier_name,
            contract_no,
            total_amount,
            item_count,
            inbound_count,
            reason,
            closed_at,
            open_days,
        });
    }

    let total = count_i64(rows.len());
    let suppliers = count_i64(supplier_counts.len());
    let closed_amount: f64 = rows.iter().map(|r| r.total_amount).sum();
    let repeat_suppliers = count_i64(supplier_counts.values().filter(|v| **v >= 2).count());
    let avg_open_days = if open_days_cnt > 0 {
        ratio_i64(open_days_sum) / ratio_i64(open_days_cnt)
    } else {
        0.0
    };

    let mut top_reasons: Vec<TerminationReason> = reason_counts
        .into_iter()
        .map(|(reason, (count, amount))| TerminationReason {
            reason,
            count,
            amount,
        })
        .collect();
    top_reasons.sort_by(|a, b| b.count.cmp(&a.count).then(b.amount.total_cmp(&a.amount)));
    top_reasons.truncate(5);

    let hint = if total == 0 {
        format!("最近 {days} 天没有终止剩余的采购订单")
    } else {
        let main = top_reasons
            .first()
            .map(|r| format!("，最常见原因「{}」占 {} 单", r.reason, r.count))
            .unwrap_or_default();
        format!(
            "最近 {days} 天终止 {total} 单、涉及 {suppliers} 家供应商、关闭金额 {closed_amount:.2} 元，其中 {repeat_suppliers} 家被重复终止{main}"
        )
    };

    ApiResponse::success(
        TerminationLedger {
            rows,
            total,
            suppliers,
            closed_amount,
            repeat_suppliers,
            avg_open_days,
            top_reasons,
            window_days: days,
            hint,
        },
        "终止剩余台账查询完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(
        clippy::as_conversions,
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        clippy::cast_sign_loss
    )]
    #[test]
    fn avg_open_days_handles_zero() {
        let sum = 0_i64;
        let cnt = 0_i64;
        let avg = if cnt > 0 {
            ratio_i64(sum) / ratio_i64(cnt)
        } else {
            0.0
        };
        assert_eq!(avg, 0.0);
    }

    #[test]
    fn repeat_supplier_threshold_is_two() {
        let mut counts: HashMap<String, i64> = HashMap::new();
        counts.insert("A".to_string(), 1);
        counts.insert("B".to_string(), 2);
        counts.insert("C".to_string(), 3);
        let repeat = counts.values().filter(|v| **v >= 2).count();
        assert_eq!(repeat, 2);
    }
}
