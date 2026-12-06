//! 采购合同的下单可用性校验与额度看板（T153）。
//!
//! T151 的看板能看见「剩余额度」，但下单时后端只校验合同存在、未删除：
//! 过期合同、草稿合同、已经下满额度的合同都能继续挂单，合同执行率可以超过
//! 100%，看板上的「剩余额度」也就只是一个数字。
//!
//! 本模块把口径落到写路径：
//! - `ensure_contract_orderable`：创建 / 修改采购订单时强制校验合同
//!   （状态必须 approved、未过期、本单金额不超过剩余额度），返回合同号与
//!   签约供应商供上层继续做供应商一致性校验；
//! - `GET /purchase-contracts/orderability-board`：按剩余额度列出可下单 /
//!   不可下单的合同及原因，下单前可以先查。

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
use uuid::Uuid;

use super::ApiState;
use crate::shared::cast::count_i64;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

const MAX_ROWS: i64 = 500;
const AMOUNT_EPSILON: f64 = 0.005;

pub fn create_routes() -> Router<ApiState> {
    Router::new().route(
        "/purchase-contracts/orderability-board",
        get(orderability_board),
    )
}

/// 合同状态的中文口径，用于拦截提示。
#[must_use]
pub fn status_label(status: &str) -> &'static str {
    match status {
        "approved" => "生效中",
        "draft" => "草稿",
        "pending" => "审批中",
        "rejected" => "已驳回",
        "terminated" => "已终止",
        "expired" => "已过期",
        _ => "未知状态",
    }
}

/// 判断这份合同能不能承接本单：状态、到期、剩余额度三道闸。
///
/// `total_amount` 为 0 视为未约定总额，不做额度限制。
#[must_use]
pub fn order_block_reason(
    contract_no: &str,
    status: &str,
    days_left: Option<i64>,
    total_amount: f64,
    ordered_amount: f64,
    order_amount: f64,
) -> Option<String> {
    if status != "approved" {
        return Some(format!(
            "合同 {contract_no} 当前为{}，只有生效中的合同可以下单",
            status_label(status)
        ));
    }
    if let Some(days) = days_left {
        if days < 0 {
            return Some(format!(
                "合同 {contract_no} 已过期 {} 天，请先续签并重新审批后再下单",
                -days
            ));
        }
    }
    if total_amount > 0.0 {
        let remaining = (total_amount - ordered_amount).max(0.0);
        if order_amount > remaining + AMOUNT_EPSILON {
            return Some(format!(
                "合同 {contract_no} 剩余可下单额度仅 {remaining:.2} 元，本单 {order_amount:.2} 元超出 {:.2} 元",
                order_amount - remaining
            ));
        }
    }
    None
}

/// 创建 / 修改订单时的硬校验。
///
/// 返回 `(合同号, 签约供应商)`，保持与旧 `ensure_contract_available` 的契约，
/// 上层仍可继续校验订单供应商与合同供应商是否一致。
pub async fn ensure_contract_orderable(
    txn: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    db: &topems_shared_db::Db,
    tenant: Uuid,
    contract_id: Uuid,
    order_amount: f64,
    exclude_order_id: Option<Uuid>,
) -> Result<(String, Option<String>), TopemsError> {
    let mut scope = db
        .scope_with(txn)
        .await
        .map_err(|e| TopemsError::internal("建立合同可下单校验作用域失败", e))?;
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT c.contract_no, c.supplier_id::text AS supplier_id, c.status,
               (c.expiry_date - CURRENT_DATE)::int AS days_left,
               COALESCE(c.total_amount, 0)::float8 AS total_amount,
               COALESCE((
                   SELECT SUM(COALESCE(o.total_amount, 0))
                   FROM scm.purchase_orders o
                   WHERE o.contract_id = c.id AND o.tenant_id = c.tenant_id
                     AND o.deleted_at IS NULL
                     AND ($3::uuid IS NULL OR o.id <> $3::uuid)
               ), 0)::float8 AS ordered_amount
        FROM scm.purchase_contracts c
        WHERE c.id = $1 AND c.tenant_id = $2::uuid AND c.deleted_at IS NULL
        "#
    ))
    .bind(contract_id)
    .bind(tenant)
    .bind(exclude_order_id)
    .fetch_optional(&mut scope)
    .await;

    let row = match row {
        Ok(Some(v)) => v,
        Ok(None) => {
            return Err(TopemsError::ValidationFailed(
                "关联的采购合同不存在或已删除".to_string(),
            ))
        }
        Err(e) => return Err(TopemsError::internal("校验采购合同失败", e)),
    };

    let contract_no: String = row.try_get("contract_no").unwrap_or_default();
    let status: String = row.try_get("status").unwrap_or_default();
    let days_left: Option<i64> = row
        .try_get::<Option<i32>, _>("days_left")
        .ok()
        .flatten()
        .map(i64::from);
    let total_amount: f64 = row.try_get("total_amount").unwrap_or(0.0);
    let ordered_amount: f64 = row.try_get("ordered_amount").unwrap_or(0.0);
    let supplier: Option<String> = row.try_get("supplier_id").ok();

    if let Some(reason) = order_block_reason(
        &contract_no,
        &status,
        days_left,
        total_amount,
        ordered_amount,
        order_amount,
    ) {
        return Err(TopemsError::ValidationFailed(reason));
    }

    Ok((contract_no, supplier))
}

#[derive(Debug, Deserialize)]
pub struct BoardQuery {
    /// 只看不可下单的合同。
    pub blocked: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderabilityRow {
    pub contract_id: String,
    pub contract_no: String,
    pub title: String,
    pub supplier_name: Option<String>,
    pub status: String,
    pub expiry_date: Option<String>,
    pub days_left: Option<i64>,
    pub total_amount: f64,
    pub ordered_amount: f64,
    pub remaining_amount: f64,
    pub execution_rate: f64,
    pub can_order: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderabilityBoard {
    pub rows: Vec<OrderabilityRow>,
    pub total: i64,
    pub blocked: i64,
    pub available_amount: f64,
    pub expired: i64,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-contract:read"])),
    path = "/purchase-contracts/orderability-board",
    params(("blocked" = Option<bool>, Query, description = "只看不可下单的合同")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-contracts"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
pub async fn orderability_board(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(q): Query<BoardQuery>,
) -> ApiResponse<OrderabilityBoard> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-contract:read") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let only_blocked = q.blocked.unwrap_or(false);

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    let raws = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT c.id, c.contract_no, c.title, c.supplier_name, c.status,
               to_char(c.expiry_date, 'YYYY-MM-DD') AS expiry_date,
               (c.expiry_date - CURRENT_DATE)::int AS days_left,
               COALESCE(c.total_amount, 0)::float8 AS total_amount,
               COALESCE((
                   SELECT SUM(COALESCE(o.total_amount, 0))
                   FROM scm.purchase_orders o
                   WHERE o.contract_id = c.id AND o.tenant_id = c.tenant_id
                     AND o.deleted_at IS NULL
               ), 0)::float8 AS ordered_amount
        FROM scm.purchase_contracts c
        WHERE c.tenant_id = $1::uuid AND c.deleted_at IS NULL
        ORDER BY c.expiry_date ASC NULLS LAST, c.contract_no ASC
        LIMIT $2
        "#
    ))
    .bind(tenant)
    .bind(MAX_ROWS)
    .fetch_all(&mut **txn)
    .await;
    if let Some(t) = guard.take() {
        let _ = t.commit().await;
    }

    let raws = match raws {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询合同可下单额度失败: {}", e);
            return ApiResponse::from(TopemsError::internal("查询合同可下单额度失败", e));
        }
    };

    let mut rows = Vec::new();
    for r in raws {
        let contract_no: String = r.try_get("contract_no").unwrap_or_default();
        let status: String = r.try_get("status").unwrap_or_default();
        let days_left: Option<i64> = r
            .try_get::<Option<i32>, _>("days_left")
            .ok()
            .flatten()
            .map(i64::from);
        let total_amount: f64 = r.try_get("total_amount").unwrap_or(0.0);
        let ordered_amount: f64 = r.try_get("ordered_amount").unwrap_or(0.0);
        let remaining = (total_amount - ordered_amount).max(0.0);
        let reason = order_block_reason(
            &contract_no,
            &status,
            days_left,
            total_amount,
            ordered_amount,
            0.0,
        );
        // 状态 / 到期会拦，但「额度正好用完」也要标成不可下单
        let reason = reason.or_else(|| {
            (total_amount > 0.0 && remaining <= AMOUNT_EPSILON).then(|| {
                format!("合同 {contract_no} 额度已用完（{total_amount:.2} 元），如需继续采购请续签或变更合同")
            })
        });
        let can_order = reason.is_none();
        if only_blocked && can_order {
            continue;
        }
        rows.push(OrderabilityRow {
            contract_id: r
                .try_get::<Uuid, _>("id")
                .map(|v| v.to_string())
                .unwrap_or_default(),
            contract_no,
            title: r.try_get("title").unwrap_or_default(),
            supplier_name: r.try_get("supplier_name").ok(),
            status,
            expiry_date: r.try_get("expiry_date").ok(),
            days_left,
            total_amount,
            ordered_amount,
            remaining_amount: (remaining * 100.0).round() / 100.0,
            execution_rate: if total_amount > 0.0 {
                ((ordered_amount / total_amount) * 1000.0).round() / 10.0
            } else {
                0.0
            },
            can_order,
            reason,
        });
    }
    let total = count_i64(rows.len());
    let blocked = count_i64(rows.iter().filter(|r| !r.can_order).count());
    let expired = count_i64(
        rows.iter()
            .filter(|r| r.days_left.is_some_and(|d| d < 0))
            .count(),
    );
    let mut available_amount = (rows
        .iter()
        .filter(|r| r.can_order)
        .map(|r| r.remaining_amount)
        .sum::<f64>()
        * 100.0)
        .round()
        / 100.0;
    // 全被过滤时 sum 会得到 -0.0，展示成「¥-0.00」很刺眼
    if available_amount.abs() < AMOUNT_EPSILON {
        available_amount = 0.0;
    }
    let hint = if total == 0 {
        "还没有可下单的采购合同".to_string()
    } else if blocked > 0 && available_amount <= 0.0 {
        format!("{total} 份合同当前均不可下单（{expired} 份已过期）")
    } else if blocked > 0 {
        format!(
            "{total} 份合同中 {blocked} 份当前不可下单（{expired} 份已过期），可用额度合计 {available_amount:.2} 元"
        )
    } else {
        format!("{total} 份合同均可下单，可用额度合计 {available_amount:.2} 元")
    };

    ApiResponse::success(
        OrderabilityBoard {
            rows,
            total,
            blocked,
            available_amount,
            expired,
            hint,
        },
        "合同可下单额度看板",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_approved_contract() {
        let msg = order_block_reason("HT-1", "draft", Some(100), 1000.0, 0.0, 100.0).unwrap();
        assert!(msg.contains("草稿"), "{msg}");
    }

    #[test]
    fn rejects_expired_contract_before_quota_check() {
        let msg = order_block_reason("HT-1", "approved", Some(-3), 1000.0, 0.0, 100.0).unwrap();
        assert!(msg.contains("已过期 3 天"), "{msg}");
    }

    #[test]
    fn rejects_over_quota_and_reports_gap() {
        let msg = order_block_reason("HT-1", "approved", Some(10), 1000.0, 900.0, 150.0).unwrap();
        assert!(msg.contains("剩余可下单额度仅 100.00 元"), "{msg}");
        assert!(msg.contains("超出 50.00 元"), "{msg}");
    }

    #[test]
    fn allows_within_quota_and_ignores_zero_total() {
        assert!(order_block_reason("HT-1", "approved", Some(10), 1000.0, 900.0, 100.0).is_none());
        assert!(order_block_reason("HT-1", "approved", None, 0.0, 0.0, 9999.0).is_none());
    }
}
