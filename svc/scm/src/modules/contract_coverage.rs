//! 合同覆盖体检（T132）
//!
//! 合同台账上写着「有效合同 1 份、执行率 24.9%」，另一半真相在采购订单里：
//! 大量订单 `contract_id` 是空的，钱照花、货照到，就是没有合同兜着。
//! 谁家该签年度框架、谁家按单采购就行，没人算过这笔账。
//!
//! - `GET  /purchase-orders/contract-coverage`  未挂合同的订单按供应商聚合 + 有没有现成合同可挂
//! - `POST /purchase-orders/attach-contract`    把某家（或指定的几张单）挂到一份已批准的合同上
//!
//! 挂之前三道校验：合同已批准、没过期、供应商对得上 —— 挂错合同比不挂更难查。

// 计数/长度转换：来源都是内存集合长度，量级远小于 2^53 且非负；沿用 delivery_receipt.rs 约定。
#![allow(
    clippy::as_conversions,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)]
use axum::{
    extract::{Extension, State},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::BTreeMap;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

/// 建议签年度框架的门槛：单数多且金额够大。
const FRAMEWORK_ORDER_MIN: i64 = 3;
const FRAMEWORK_AMOUNT_MIN: f64 = 20_000.0;
/// 还没到框架门槛，但金额已经不小，值得盯一眼。
const WATCH_AMOUNT_MIN: f64 = 5_000.0;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/contract-coverage", get(coverage))
        .route("/purchase-orders/attach-contract", post(attach_contract))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Advice {
    /// 该签年度框架
    SignFramework,
    /// 金额起来了，先盯着
    Watch,
    /// 按单采购就行
    PerOrder,
}

#[must_use]
pub fn coverage_advice(order_count: i64, amount: f64) -> Advice {
    if order_count >= FRAMEWORK_ORDER_MIN && amount >= FRAMEWORK_AMOUNT_MIN {
        Advice::SignFramework
    } else if amount >= WATCH_AMOUNT_MIN {
        Advice::Watch
    } else {
        Advice::PerOrder
    }
}

#[must_use]
pub fn advice_hint(advice: Advice, order_count: i64, amount: f64) -> String {
    match advice {
        Advice::SignFramework => {
            format!("{order_count} 单、{amount:.0} 元都在合同外走，够签年度框架了")
        }
        Advice::Watch => format!("{amount:.0} 元没合同兜着，金额起来了，先盯一下"),
        Advice::PerOrder => "零星采购，按单走就行".to_string(),
    }
}

#[must_use]
pub fn attach_blocker(contract_status: &str, expired: bool, same_supplier: bool) -> Option<String> {
    if contract_status != "approved" {
        return Some(format!("合同还没批准（{contract_status}），不能挂单"));
    }
    if expired {
        return Some("合同已过期，续签后再挂".to_string());
    }
    if !same_supplier {
        return Some("合同不是这家的，挂上去对不上账".to_string());
    }
    None
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContractOption {
    pub contract_id: String,
    pub contract_no: String,
    pub title: String,
    pub total_amount: f64,
    pub expiry_date: Option<String>,
    pub remaining_amount: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageRow {
    pub supplier_id: String,
    pub supplier_name: String,
    pub order_count: i64,
    pub amount: f64,
    pub first_day: Option<String>,
    pub last_day: Option<String>,
    pub advice: Advice,
    pub hint: String,
    pub contracts: Vec<ContractOption>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverageBoard {
    pub total_orders: i64,
    pub total_amount: f64,
    /// 有现成合同能直接挂的家数
    pub attachable: i64,
    pub rows: Vec<CoverageRow>,
    pub hint: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = [])),
    path = "/api/scm/purchase-orders/contract-coverage",
    tag = "Auto-Backfill",
    responses((status = 200, description = "get /api/scm/purchase-orders/contract-coverage"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn coverage(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<CoverageBoard> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderRead).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let orders = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT o.supplier_id,
               COALESCE(s.name, '未登记供应商') AS supplier_name,
               COUNT(*)::bigint AS order_count,
               COALESCE(SUM(o.total_amount), 0)::float8 AS amount,
               MIN(o.order_date) AS first_day,
               MAX(o.order_date) AS last_day
        FROM scm.purchase_orders o
        LEFT JOIN scm.suppliers s
               ON s.id = o.supplier_id AND s.deleted_at IS NULL
        WHERE o.deleted_at IS NULL AND o.tenant_id = $1::uuid
          AND o.contract_id IS NULL
          AND o.status NOT IN ('cancelled', 'rejected')
        GROUP BY o.supplier_id, s.name
        ORDER BY amount DESC
        LIMIT 100
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;
    let orders = match orders {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("合同覆盖查询失败: {}", e);
            return ApiResponse::from(TopemsError::internal("合同覆盖查询失败", e));
        }
    };

    let contracts = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT c.id, c.contract_no, COALESCE(c.title, c.contract_no, '') AS title,
               COALESCE(c.total_amount, 0)::float8 AS total_amount,
               c.supplier_id,
               to_char(c.expiry_date, 'YYYY-MM-DD') AS expiry_date,
               COALESCE((
                   SELECT SUM(po.total_amount)
                   FROM scm.purchase_orders po
                   WHERE po.contract_id = c.id AND po.deleted_at IS NULL
                     AND po.status NOT IN ('cancelled', 'rejected')
               ), 0)::float8 AS used_amount
        FROM scm.purchase_contracts c
        WHERE c.deleted_at IS NULL AND c.tenant_id = $1::uuid
          AND c.status = 'approved'
        ORDER BY c.expiry_date DESC NULLS LAST
        "#
    ))
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await
    .unwrap_or_default();

    let mut by_supplier: BTreeMap<String, Vec<ContractOption>> = BTreeMap::new();
    for c in contracts {
        // purchase_contracts.supplier_id 是 varchar（历史遗留），统一按文本对
        let supplier_id: Option<String> = c.try_get("supplier_id").ok().flatten();
        let Some(supplier_id) = supplier_id else {
            continue;
        };
        let total: f64 = c.try_get("total_amount").unwrap_or(0.0);
        let used: f64 = c.try_get("used_amount").unwrap_or(0.0);
        let option = ContractOption {
            contract_id: c
                .try_get::<Uuid, _>("id")
                .map(|v| v.to_string())
                .unwrap_or_default(),
            contract_no: c.try_get("contract_no").unwrap_or_default(),
            title: c.try_get("title").unwrap_or_default(),
            total_amount: total,
            expiry_date: c.try_get("expiry_date").ok().flatten(),
            remaining_amount: (total - used).max(0.0),
        };
        by_supplier.entry(supplier_id).or_default().push(option);
    }

    let mut total_orders = 0_i64;
    let mut total_amount = 0.0_f64;
    let mut attachable = 0_i64;
    let mut rows: Vec<CoverageRow> = Vec::new();
    for r in orders {
        let order_count: i64 = r.try_get("order_count").unwrap_or(0);
        let amount: f64 = r.try_get("amount").unwrap_or(0.0);
        total_orders += order_count;
        total_amount += amount;
        let supplier_id = r
            .try_get::<Uuid, _>("supplier_id")
            .map(|v| v.to_string())
            .unwrap_or_default();
        let contracts = by_supplier.remove(&supplier_id).unwrap_or_default();
        if !contracts.is_empty() {
            attachable += 1;
        }
        let advice = coverage_advice(order_count, amount);
        rows.push(CoverageRow {
            supplier_id,
            supplier_name: r.try_get("supplier_name").unwrap_or_default(),
            order_count,
            amount,
            first_day: r
                .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("first_day")
                .ok()
                .flatten()
                .map(|d| d.format("%Y-%m-%d").to_string()),
            last_day: r
                .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("last_day")
                .ok()
                .flatten()
                .map(|d| d.format("%Y-%m-%d").to_string()),
            advice,
            hint: advice_hint(advice, order_count, amount),
            contracts,
        });
    }
    rows.sort_by(|a, b| {
        b.amount
            .partial_cmp(&a.amount)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let hint = if total_orders == 0 {
        "没有合同外的订单".to_string()
    } else {
        format!(
            "{total_orders} 张单、{total_amount:.0} 元在合同外，其中 {attachable} 家有现成合同可直接挂"
        )
    };
    ApiResponse::success(
        CoverageBoard {
            total_orders,
            total_amount,
            attachable,
            rows,
            hint,
        },
        "合同覆盖已加载",
    )
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachRequest {
    pub contract_id: String,
    /// 只挂这家；不给 order_ids 时按供应商整体挂
    pub supplier_id: Option<String>,
    /// 指定订单，给了就只挂这几张
    pub order_ids: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachReceipt {
    pub contract_no: String,
    pub attached: i64,
    pub amount: f64,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/scm/purchase-orders/attach-contract",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/scm/purchase-orders/attach-contract"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn attach_contract(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<AttachRequest>,
) -> ApiResponse<AttachReceipt> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) =
        check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderWrite).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let contract_id = match Uuid::parse_str(&req.contract_id) {
        Ok(id) => id,
        Err(_) => return ApiResponse::from(TopemsError::ValidationFailed("合同 id 不对".into())),
    };

    let contract = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT c.contract_no,
               c.status,
               c.supplier_id,
               (c.expiry_date IS NOT NULL AND c.expiry_date < CURRENT_DATE) AS expired
        FROM scm.purchase_contracts c
        WHERE c.id = $1 AND c.tenant_id = $2::uuid AND c.deleted_at IS NULL
        "#
    ))
    .bind(contract_id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;
    let contract = match contract {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::from(TopemsError::NotFound("合同不存在".into())),
        Err(e) => return ApiResponse::from(TopemsError::internal("读合同失败", e)),
    };

    let contract_supplier: Option<String> = contract.try_get("supplier_id").ok().flatten();
    let supplier_id = match (&req.supplier_id, &req.order_ids) {
        (Some(s), _) => Uuid::parse_str(s).ok(),
        (None, Some(ids)) => {
            let first = ids.first().and_then(|s| Uuid::parse_str(s).ok());
            match first {
                Some(order_id) => sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
                    "scm",
                    "SELECT supplier_id FROM scm.purchase_orders WHERE id = $1"
                ))
                .bind(order_id)
                .fetch_optional(&mut **txn)
                .await
                .ok()
                .flatten(),
                None => None,
            }
        }
        (None, None) => contract_supplier
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok()),
    };
    let Some(supplier_id) = supplier_id else {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "不知道要挂哪家的单，给个 supplierId 或 orderIds".into(),
        ));
    };

    let status: String = contract.try_get("status").unwrap_or_default();
    let expired: bool = contract.try_get("expired").unwrap_or(false);
    let same_supplier = contract_supplier
        .as_deref()
        .map(|s| s == supplier_id.to_string())
        .unwrap_or(false);
    if let Some(reason) = attach_blocker(&status, expired, same_supplier) {
        return ApiResponse::from(TopemsError::ValidationFailed(reason));
    }

    let order_ids: Vec<Uuid> = match &req.order_ids {
        Some(ids) if !ids.is_empty() => {
            ids.iter().filter_map(|s| Uuid::parse_str(s).ok()).collect()
        }
        _ => {
            let rows = sqlx::query(only_own_schema_query!(
                "scm",
                r#"
                SELECT id FROM scm.purchase_orders
                WHERE tenant_id = $1::uuid AND supplier_id = $2
                  AND contract_id IS NULL AND deleted_at IS NULL
                  AND status NOT IN ('cancelled', 'rejected')
                "#
            ))
            .bind(tenant)
            .bind(supplier_id)
            .fetch_all(&mut **txn)
            .await
            .unwrap_or_default();
            rows.into_iter()
                .filter_map(|r| r.try_get::<Uuid, _>("id").ok())
                .collect()
        }
    };

    if order_ids.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "这家没有待挂合同的订单".into(),
        ));
    }

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_orders
        SET contract_id = $1, updated_at = NOW()
        WHERE tenant_id = $2::uuid AND supplier_id = $3
          AND contract_id IS NULL AND deleted_at IS NULL
          AND status NOT IN ('cancelled', 'rejected')
          AND id = ANY($4)
        RETURNING id
        "#
    ))
    .bind(contract_id)
    .bind(tenant)
    .bind(supplier_id)
    .bind(&order_ids)
    .fetch_all(&mut **txn)
    .await;
    let rows = match updated {
        Ok(rows) => rows,
        Err(e) => return ApiResponse::from(TopemsError::internal("挂合同失败", e)),
    };
    let attached = rows.len() as i64;
    let ids: Vec<Uuid> = rows
        .iter()
        .filter_map(|r| r.try_get::<Uuid, _>("id").ok())
        .collect();
    let amount: f64 = sqlx::query_scalar::<_, Option<f64>>(only_own_schema_query!(
        "scm",
        "SELECT COALESCE(SUM(total_amount), 0)::float8 FROM scm.purchase_orders WHERE id = ANY($1)"
    ))
    .bind(&ids)
    .fetch_one(&mut **txn)
    .await
    .ok()
    .flatten()
    .unwrap_or(0.0);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("挂合同提交失败: {}", e);
            return ApiResponse::from(TopemsError::internal("挂合同提交失败", e));
        }
    }

    let contract_no: String = contract.try_get("contract_no").unwrap_or_default();
    ApiResponse::success(
        AttachReceipt {
            contract_no: contract_no.clone(),
            attached,
            amount,
            hint: format!("{attached} 张单（{amount:.0} 元）挂到 {contract_no}"),
        },
        "已挂合同",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_volume_should_sign_framework() {
        assert_eq!(coverage_advice(21, 70_583.0), Advice::SignFramework);
        assert_eq!(coverage_advice(3, 20_000.0), Advice::SignFramework);
    }

    #[test]
    fn few_orders_but_large_amount_is_watch() {
        assert_eq!(coverage_advice(1, 9_000.0), Advice::Watch);
        assert_eq!(coverage_advice(2, 4_200.0), Advice::PerOrder);
    }

    #[test]
    fn tiny_orders_are_per_order() {
        assert_eq!(coverage_advice(1, 25.0), Advice::PerOrder);
        assert!(advice_hint(Advice::PerOrder, 1, 25.0).contains("零星"));
    }

    #[test]
    fn unapproved_contract_cannot_be_attached() {
        assert!(attach_blocker("draft", false, true)
            .unwrap()
            .contains("没批准"));
        assert!(attach_blocker("approved", true, true)
            .unwrap()
            .contains("过期"));
        assert!(attach_blocker("approved", false, false)
            .unwrap()
            .contains("不是这家"));
        assert!(attach_blocker("approved", false, true).is_none());
    }

    #[test]
    fn framework_hint_mentions_volume() {
        let h = advice_hint(Advice::SignFramework, 21, 70_583.0);
        assert!(h.contains("21") && h.contains("框架"));
    }
}
