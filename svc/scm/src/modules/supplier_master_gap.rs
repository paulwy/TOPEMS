//! 供应商主数据缺口体检（T162）。
//!
//! T159 的覆盖率看板上出现「未登记供应商」时才发现：合同和订单里挂着 supplier_id，
//! 但供应商主档里根本没有这条记录（或已被删除）。这类数据不报错、不影响下单，
//! 只在对账、绩效、冻结、退出时集中爆雷——因为所有按供应商维度的动作都找不到主档。
//!
//! 本模块把合同/订单引用的供应商与 `scm.suppliers` 对一遍，列出缺口：
//! - 未登记：主档完全没有这个 id；
//! - 已删除：主档有记录但 deleted_at 非空；
//! 同时统计「订单压根没填供应商」的数量，避免漏掉另一类无主数据。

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

const MAX_ROWS: i64 = 200;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/suppliers/master-data-gaps", get(board))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapKind {
    Unregistered,
    Deleted,
}

impl GapKind {
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Unregistered => "unregistered",
            Self::Deleted => "deleted",
        }
    }
}

/// 缺口风险：还有在途/已成交订单的最要紧，只有合同挂在空 id 上的次之。
#[must_use]
pub fn risk_of(order_count: i64) -> &'static str {
    if order_count > 0 {
        "high"
    } else {
        "medium"
    }
}

#[derive(Debug, Deserialize)]
pub struct GapQuery {
    /// 只看未登记（unregistered）或已删除（deleted）。
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GapRow {
    pub supplier_id: String,
    pub supplier_name: Option<String>,
    pub master_name: Option<String>,
    pub kind: String,
    pub contract_count: i64,
    pub contract_amount: f64,
    pub order_count: i64,
    pub order_amount: f64,
    pub last_seen: Option<String>,
    pub risk: String,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GapBoard {
    pub rows: Vec<GapRow>,
    pub total_gaps: i64,
    pub unregistered: i64,
    pub deleted: i64,
    pub contract_count: i64,
    pub order_count: i64,
    pub order_amount: f64,
    pub unassigned_orders: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier:read"])),
    path = "/suppliers/master-data-gaps",
    params(
        ("kind" = Option<String>, Query, description = "unregistered / deleted")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/suppliers"
)]
pub(crate) async fn board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<GapQuery>,
) -> ApiResponse<GapBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:supplier:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let kind_filter = q
        .kind
        .as_deref()
        .map(str::trim)
        .filter(|v| matches!(*v, "unregistered" | "deleted"));

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let raws = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        WITH refs AS (
            SELECT o.supplier_id::text AS sid, 'order' AS src, COALESCE(o.total_amount, 0) AS amt,
                   o.created_at, NULL::varchar AS fallback_name
            FROM scm.purchase_orders o
            WHERE o.tenant_id = $1::uuid AND o.deleted_at IS NULL
              AND o.supplier_id IS NOT NULL AND o.status <> 'cancelled'
            UNION ALL
            SELECT c.supplier_id, 'contract', COALESCE(c.total_amount, 0), c.created_at, c.supplier_name
            FROM scm.purchase_contracts c
            WHERE c.tenant_id = $1::uuid AND c.deleted_at IS NULL
              AND c.supplier_id IS NOT NULL AND BTRIM(c.supplier_id) <> ''
        ),
        agg AS (
            SELECT sid,
                   COUNT(*) FILTER (WHERE src = 'contract')::int8 AS contract_count,
                   COALESCE(SUM(amt) FILTER (WHERE src = 'contract'), 0)::float8 AS contract_amount,
                   COUNT(*) FILTER (WHERE src = 'order')::int8 AS order_count,
                   COALESCE(SUM(amt) FILTER (WHERE src = 'order'), 0)::float8 AS order_amount,
                   MAX(created_at) AS last_seen,
                   MAX(fallback_name) AS fallback_name
            FROM refs
            GROUP BY sid
        )
        SELECT a.sid,
               a.fallback_name AS supplier_name,
               s.name AS master_name,
               (s.deleted_at IS NOT NULL) AS is_deleted,
               a.contract_count,
               a.contract_amount,
               a.order_count,
               a.order_amount,
               to_char(a.last_seen, 'YYYY-MM-DD') AS last_seen
        FROM agg a
        LEFT JOIN scm.suppliers s
          ON s.id::text = a.sid AND s.tenant_id = $1::uuid
        WHERE s.id IS NULL OR s.deleted_at IS NOT NULL
        ORDER BY a.order_amount DESC, a.contract_amount DESC, a.sid
        LIMIT $2
        "#
    ))
    .bind(tenant)
    .bind(MAX_ROWS)
    .fetch_all(&mut **txn)
    .await;

    let unassigned_orders = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        r#"
        SELECT COUNT(*)::int8
        FROM scm.purchase_orders
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL
          AND supplier_id IS NULL AND status <> 'cancelled'
        "#
    ))
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await
    .ok()
    .flatten()
    .unwrap_or(0);

    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let raws = match raws {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询供应商主数据缺口失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询供应商主数据缺口失败", e));
        }
    };

    let mut rows = Vec::with_capacity(raws.len());
    let mut unregistered = 0_i64;
    let mut deleted = 0_i64;
    let mut contract_count = 0_i64;
    let mut order_count = 0_i64;
    let mut order_amount = 0.0_f64;

    for r in raws {
        let is_deleted: bool = r.try_get("is_deleted").unwrap_or(false);
        let kind = if is_deleted {
            GapKind::Deleted
        } else {
            GapKind::Unregistered
        };
        if let Some(filter) = kind_filter {
            if filter != kind.key() {
                continue;
            }
        }
        match kind {
            GapKind::Deleted => deleted += 1,
            GapKind::Unregistered => unregistered += 1,
        }
        let c_count: i64 = r.try_get("contract_count").unwrap_or(0);
        let o_count: i64 = r.try_get("order_count").unwrap_or(0);
        let o_amount: f64 = r.try_get("order_amount").unwrap_or(0.0);
        contract_count += c_count;
        order_count += o_count;
        order_amount += o_amount;

        let risk = risk_of(o_count);
        rows.push(GapRow {
            supplier_id: r.try_get("sid").unwrap_or_default(),
            supplier_name: r.try_get("supplier_name").ok(),
            master_name: r.try_get("master_name").ok(),
            kind: kind.key().to_string(),
            contract_count: c_count,
            contract_amount: r.try_get("contract_amount").unwrap_or(0.0),
            order_count: o_count,
            order_amount: o_amount,
            last_seen: r.try_get("last_seen").ok(),
            risk: risk.to_string(),
            hint: match kind {
                GapKind::Deleted => format!(
                    "主档已删除，但仍有 {c_count} 份合同、{o_count} 张订单引用，需恢复或改挂其他供应商"
                ),
                GapKind::Unregistered => format!(
                    "主档无此供应商，却有 {c_count} 份合同、{o_count} 张订单引用，需补登记主数据"
                ),
            },
        });
    }

    let total_gaps = count_i64(rows.len());
    let kind_text = match kind_filter {
        Some("unregistered") => "未登记",
        Some("deleted") => "已删除",
        _ => "未登记/已删除",
    };
    let hint = if total_gaps == 0 {
        "合同与订单引用的供应商在主档里都能找到".to_string()
    } else {
        format!(
            "{total_gaps} 个供应商在主档{kind_text}（未登记 {unregistered}、已删除 {deleted}），涉及 {contract_count} 份合同、{order_count} 张订单、{order_amount:.2} 元"
        )
    };

    ApiResponse::success(
        GapBoard {
            rows,
            total_gaps,
            unregistered,
            deleted,
            contract_count,
            order_count,
            order_amount,
            unassigned_orders,
            hint,
        },
        "供应商主数据缺口查询完成",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_make_it_high() {
        assert_eq!(risk_of(1), "high");
    }

    #[test]
    fn contract_only_is_medium() {
        assert_eq!(risk_of(0), "medium");
    }

    #[test]
    fn kinds_are_stable_keys() {
        assert_eq!(GapKind::Unregistered.key(), "unregistered");
        assert_eq!(GapKind::Deleted.key(), "deleted");
    }
}
