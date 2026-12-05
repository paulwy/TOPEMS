//! 升级记录的供应商维度汇总（T180）。
//!
//! T177 的升级台账是「按次」的：一条记录一行，看得到谁被升级，但看不出
//! 「哪家供应商在反复把单拖黄」。同一个供应商的单被升级 5 次、另一个只 1 次，
//! 在台账里都是一行行排着，主管只能自己数。
//!
//! 本模块把升级记录按供应商聚合，回答三个问题：
//!
//! - 哪家供应商被升级最多（`notices`）？其中几张是同一张单反复升（`repeat_extra`）；
//! - 有没有一直没人确认的（`pending`）、被系统兜底自动升的（`auto`）；
//! - 确认得快不快（`avg_ack_hours`：从发起到主管确认的平均小时数）。
//!
//! 口径：
//! - 供应商名取自订单上的 `supplier_id` 关联 `scm.suppliers.name`，取不到就叫「未知供应商」；
//! - 升级记录本身没有供应商字段，所以按 `po_no` 回连订单，同一单的多次升级算到同一家；
//! - `avg_ack_hours` 只统计已确认的记录，未确认的不进平均，避免把平均值拖成无穷大。

use axum::{
    extract::{Extension, Query, State},
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

/// 同一家供应商升级记录达到这个条数，且还有未确认的，就算「高风险」。
pub const HIGH_NOTICES: i64 = 3;
/// 达到这个条数算「需关注」。
pub const WATCH_NOTICES: i64 = 2;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route(
        "/purchase-orders/health-actions/escalation-suppliers",
        get(suppliers),
    )
}

/// 风险等级：只看升级条数与是否还有未确认，纯函数便于单测。
#[must_use]
pub fn risk_of(notices: i64, pending: i64) -> &'static str {
    if notices >= HIGH_NOTICES && pending > 0 {
        "high"
    } else if notices >= WATCH_NOTICES {
        "watch"
    } else {
        "low"
    }
}

#[must_use]
pub fn risk_label(risk: &str) -> &'static str {
    match risk {
        "high" => "高风险",
        "watch" => "需关注",
        _ => "正常",
    }
}

#[derive(Debug, Deserialize)]
pub struct SupplierQuery {
    /// 只看高风险与需关注的供应商
    pub only_risk: Option<bool>,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupplierRow {
    pub supplier_name: String,
    pub notices: i64,
    pub pos: i64,
    /// 同一张单被升级超过一次的次数（notices - pos）
    pub repeat_extra: i64,
    pub pending: i64,
    pub acked: i64,
    pub auto: i64,
    pub red: i64,
    pub days_past_max: Option<i64>,
    pub avg_ack_hours: Option<f64>,
    pub last_at: Option<String>,
    pub risk: String,
    pub risk_label: String,
}

#[derive(Debug, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SupplierBoard {
    pub rows: Vec<SupplierRow>,
    pub total_suppliers: i64,
    pub total_notices: i64,
    pub pending: i64,
    pub auto: i64,
    pub avg_ack_hours: Option<f64>,
    /// 升级次数最多的供应商，用于一句话点名
    pub worst_supplier: Option<String>,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/purchase-orders/health-actions/escalation-suppliers",
    operation_id = "scm_po_health_escalation_suppliers",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-orders"
)]
// 理由（clippy::cast_*，2026-12-05）：本函数只把计数器/金额转 f64 算比率与百分比，值域远小于 2^53，精度损失与符号翻转不可能发生；crate 级 deny 下按「函数级 allow + 理由」口径放行。
#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub(crate) async fn suppliers(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<SupplierQuery>,
) -> ApiResponse<SupplierBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };

    let query = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT COALESCE(s.name, '未知供应商') AS supplier_name,
               COUNT(*)::bigint AS notices,
               COUNT(DISTINCT n.po_no)::bigint AS pos,
               COUNT(*) FILTER (WHERE n.status = 'sent')::bigint AS pending,
               COUNT(*) FILTER (WHERE n.status = 'acked')::bigint AS acked,
               COUNT(*) FILTER (WHERE n.auto)::bigint AS auto,
               COUNT(*) FILTER (WHERE n.tier = 'red')::bigint AS red,
               MAX(n.days_past)::bigint AS days_past_max,
               AVG(EXTRACT(EPOCH FROM (n.acked_at - n.created_at)) / 3600)::float8 AS avg_ack_hours,
               to_char(MAX(n.created_at) AT TIME ZONE 'Asia/Shanghai', 'YYYY-MM-DD HH24:MI') AS last_at
        FROM scm.po_health_escalation_notices n
        LEFT JOIN scm.purchase_orders p
               ON p.po_no = n.po_no AND p.tenant_id = n.tenant_id
        LEFT JOIN scm.suppliers s ON s.id = p.supplier_id
        WHERE n.tenant_id = $1::uuid
        GROUP BY 1
        ORDER BY notices DESC, pending DESC, supplier_name
        "#
    ))
    .bind(tenant);

    let fetched = match query.fetch_all(&mut **txn).await {
        Ok(v) => v,
        Err(e) => {
            if let Some(t) = guard.take() {
                let _ = t.rollback().await;
            }
            tracing::error!("供应商维度升级汇总失败: {}", e);
            return ApiResponse::from(TopemsError::internal("供应商维度升级汇总失败", e));
        }
    };

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let mut rows: Vec<SupplierRow> = fetched
        .iter()
        .map(|r| {
            let notices: i64 = r.try_get("notices").unwrap_or(0);
            let pos: i64 = r.try_get("pos").unwrap_or(0);
            let pending: i64 = r.try_get("pending").unwrap_or(0);
            let risk = risk_of(notices, pending);
            SupplierRow {
                supplier_name: r
                    .try_get("supplier_name")
                    .unwrap_or_else(|_| "未知供应商".to_string()),
                notices,
                pos,
                repeat_extra: (notices - pos).max(0),
                pending,
                acked: r.try_get("acked").unwrap_or(0),
                auto: r.try_get("auto").unwrap_or(0),
                red: r.try_get("red").unwrap_or(0),
                days_past_max: r.try_get("days_past_max").ok(),
                avg_ack_hours: r.try_get("avg_ack_hours").ok(),
                last_at: r.try_get("last_at").ok(),
                risk: risk.to_string(),
                risk_label: risk_label(risk).to_string(),
            }
        })
        .collect();

    let all_rows = rows.clone();
    if q.only_risk.unwrap_or(false) {
        rows.retain(|r| r.risk != "low");
    }

    let total_suppliers = count_i64(all_rows.len());
    let total_notices: i64 = all_rows.iter().map(|r| r.notices).sum();
    let pending: i64 = all_rows.iter().map(|r| r.pending).sum();
    let auto: i64 = all_rows.iter().map(|r| r.auto).sum();
    let acked_hours: Vec<f64> = all_rows.iter().filter_map(|r| r.avg_ack_hours).collect();
    let avg_ack_hours = if acked_hours.is_empty() {
        None
    } else {
        Some(acked_hours.iter().sum::<f64>() / count_i64(acked_hours.len()) as f64)
    };
    let worst_supplier = all_rows
        .iter()
        .max_by_key(|r| (r.notices, r.pending))
        .map(|r| r.supplier_name.clone());
    let high = all_rows.iter().filter(|r| r.risk == "high").count();

    let hint = if all_rows.is_empty() {
        "还没有升级记录，先升级红黄预警才会在这里按供应商汇总".to_string()
    } else {
        let mut s = format!(
            "{total_suppliers} 家供应商共被升级 {total_notices} 次，尚有 {pending} 次未确认"
        );
        if let Some(name) = &worst_supplier {
            s.push_str(&format!("；最多的是 {name}"));
        }
        if high > 0 {
            s.push_str(&format!("，其中 {high} 家高风险"));
        }
        if auto > 0 {
            s.push_str(&format!("（含系统兜底自动升级 {auto} 次）"));
        }
        s
    };

    ApiResponse::success(
        SupplierBoard {
            rows,
            total_suppliers,
            total_notices,
            pending,
            auto,
            avg_ack_hours,
            worst_supplier,
            hint,
        },
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risk_only_flags_repeat_with_pending() {
        assert_eq!(risk_of(1, 0), "low");
        assert_eq!(risk_of(2, 0), "watch");
        assert_eq!(risk_of(3, 0), "watch");
        assert_eq!(risk_of(3, 1), "high");
    }

    #[test]
    fn labels_stay_chinese() {
        assert_eq!(risk_label("high"), "高风险");
        assert_eq!(risk_label("watch"), "需关注");
        assert_eq!(risk_label("low"), "正常");
    }
}
