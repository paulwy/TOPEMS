//! 一颗料，一张单（T119）
//!
//! T118 的「物料供应商对照」能算出这颗料该找谁买，但算出之后要落地还是得：
//! 关掉弹窗 → 进采购订单页 → 新建 → 在下拉里再挑一遍供应商 → 提交 → 点明细 → 再加一条明细。
//! 五步里只有第一步有信息量。这里把后半段压成一个接口：给供应商、料、数量、单价，
//! 在一次事务里建「订单头 + 一行明细」，并把 T118 的可用性判断在落单口再兜一遍。

use axum::{
    extract::{Extension, State},
    routing::post,
    Json, Router,
};
use chrono::{Duration, FixedOffset, NaiveDate, Utc};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_permission, require_tenant_bind, ModulePermission};

pub fn create_routes() -> Router<ApiState> {
    Router::new().route("/purchase-items/quick-order", post(quick_order))
}

/// 单号：`PO-QK-<yyyyMMddHHmmss>`，撞号时追加尝试序号。
#[must_use]
pub fn quick_order_no(stamp: &str, attempt: u32) -> String {
    if attempt == 0 {
        format!("PO-QK-{stamp}")
    } else {
        format!("PO-QK-{stamp}-{attempt}")
    }
}

/// 订单金额：数量 × 单价，保留两位（不采信前端传的金额）。
#[must_use]
pub fn quote_total(quantity: f64, unit_price: f64) -> f64 {
    ((quantity * unit_price) * 100.0).round() / 100.0
}

/// 预计到货日：下单日 + 交期天数，交期缺失按 7 天；最长不超过 180 天。
#[must_use]
pub fn expected_date(order_date: NaiveDate, lead_days: Option<i64>) -> NaiveDate {
    let days = lead_days.unwrap_or(7).clamp(0, 180);
    order_date + Duration::days(days)
}

/// 这家供应商现在能不能下单。不能就返回一句人话，能就 None。
#[must_use]
pub fn block_reason(status: Option<&str>) -> Option<String> {
    let s = status.unwrap_or("active").trim().to_ascii_lowercase();
    match s.as_str() {
        "" | "active" | "caution" | "pending" | "approved" => None,
        "inactive" => Some("这家供应商当前处于冻结状态，不能下单；请先解冻或换一家".to_string()),
        "blacklist" | "blacklisted" | "blocked" => Some("这家供应商已被拉黑，不能下单".to_string()),
        other => Some(format!("这家供应商当前状态为 {other}，不能下单")),
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickOrderRequest {
    pub supplier_id: Uuid,
    pub product_code: String,
    pub product_name: Option<String>,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub quantity: f64,
    pub unit_price: Option<f64>,
    /// 交期天数；不传按 7 天
    pub lead_days: Option<i64>,
    pub remarks: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickOrderReceipt {
    pub order_id: String,
    pub order_no: String,
    pub supplier_id: String,
    pub supplier_name: String,
    pub product_code: String,
    pub product_name: String,
    pub quantity: f64,
    pub unit_price: f64,
    pub total_amount: f64,
    pub expected_date: String,
    pub status: String,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = [])),
    path = "/api/scm/purchase-items/quick-order",
    tag = "Auto-Backfill",
    responses((status = 200, description = "post /api/scm/purchase-items/quick-order"), (status = 500, description = "服务内部错误")),
)]
pub(crate) async fn quick_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<QuickOrderRequest>,
) -> ApiResponse<QuickOrderReceipt> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::PurchaseItemWrite).await
    {
        return e.0;
    }
    if let Err(e) =
        check_permission(&state.db, &claims, &ModulePermission::PurchaseOrderWrite).await
    {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let code = req.product_code.trim().to_string();
    if code.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "物料编码不能为空".to_string(),
        ));
    }
    if !req.quantity.is_finite() || req.quantity <= 0.0 {
        return ApiResponse::from(TopemsError::ValidationFailed("数量必须大于 0".to_string()));
    }
    let unit_price = req.unit_price.unwrap_or(0.0);
    if !unit_price.is_finite() || unit_price < 0.0 {
        return ApiResponse::from(TopemsError::ValidationFailed("单价不能为负".to_string()));
    }

    // 落单口再兜一次可用性：T118 界面上已经挡了，接口不能靠界面挡
    let supplier = sqlx::query_as::<_, (String, Option<String>)>(only_own_schema_query!(
        "scm",
        "SELECT s.name, s.status FROM scm.suppliers s WHERE s.id = $1 AND s.tenant_id = $2::uuid AND s.deleted_at IS NULL"
    ))
    .bind(req.supplier_id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;
    let (supplier_name, supplier_status) = match supplier {
        Ok(Some(v)) => v,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("供应商不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("快速下单查询供应商失败: {}", e);
            return ApiResponse::server_error("查询供应商失败");
        }
    };
    if let Some(reason) = block_reason(supplier_status.as_deref()) {
        return ApiResponse::from(TopemsError::ValidationFailed(reason));
    }

    let product_name = req
        .product_name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| code.clone());

    // 单号与到货日必须按北京时间算：直接用 Utc::now() 会在凌晨 0~8 点落成前一天
    let cst = FixedOffset::east_opt(8 * 3600).unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
    let now = Utc::now().with_timezone(&cst);
    let today = now.date_naive();
    let expected = expected_date(today, req.lead_days);
    let total = quote_total(req.quantity, unit_price);
    let quantity = Decimal::try_from(req.quantity).unwrap_or_default();
    let price = Decimal::try_from(unit_price).unwrap_or_default();
    let amount = (quantity * price).round_dp(2);

    // 单号：先试不带序号，撞了再加序号
    let stamp = now.format("%Y%m%d%H%M%S").to_string();
    let mut order_no = String::new();
    for attempt in 0..5u32 {
        let candidate = quick_order_no(&stamp, attempt);
        let exists = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "scm",
            "SELECT COUNT(*)::bigint FROM scm.purchase_orders WHERE po_no = $1 AND tenant_id = $2::uuid"
        ))
        .bind(&candidate)
        .bind(tenant)
        .fetch_one(&mut **txn)
        .await;
        match exists {
            Ok(0) => {
                order_no = candidate;
                break;
            }
            Ok(_) => continue,
            Err(e) => {
                tracing::error!("快速下单校验单号失败: {}", e);
                return ApiResponse::server_error("生成采购单号失败");
            }
        }
    }
    if order_no.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "同一秒内单号冲突过多，请稍后重试".to_string(),
        ));
    }

    let order_id = Uuid::new_v4();
    let inserted = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.purchase_orders
            (id, po_no, supplier_id, order_date, expected_date, total_amount, status,
             remarks, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, 'draft', $7, $8, $8, $9)
        "#
    ))
    .bind(order_id)
    .bind(&order_no)
    .bind(req.supplier_id)
    .bind(today)
    .bind(expected)
    .bind(Decimal::try_from(total).unwrap_or_default())
    .bind(&req.remarks)
    .bind(now)
    .bind(tenant)
    .execute(&mut **txn)
    .await;
    if let Err(e) = inserted {
        tracing::error!("快速下单创建订单失败: {}", e);
        return ApiResponse::from(TopemsError::Internal("创建采购订单失败".to_string()));
    }

    let item_id = Uuid::new_v4();
    let item = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.purchase_items
            (id, order_id, product_code, product_name, specification, unit, quantity,
             unit_price, amount, total_price, item_no, item_name, status,
             created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9, $3, $4, 'pending', $10, $10, $11)
        "#
    ))
    .bind(item_id)
    .bind(order_id)
    .bind(&code)
    .bind(&product_name)
    .bind(&req.specification)
    .bind(&req.unit)
    .bind(quantity)
    .bind(price)
    .bind(amount)
    .bind(now)
    .bind(tenant)
    .execute(&mut **txn)
    .await;
    if let Err(e) = item {
        tracing::error!("快速下单创建明细失败: {}", e);
        return ApiResponse::from(TopemsError::Internal("创建采购明细失败".to_string()));
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("快速下单事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    let hint = format!(
        "已建草稿单 {order_no}：{product_name} {qty}，预计 {expected} 到货",
        qty = quantity
            .to_f64()
            .map(|v| format!("{v}"))
            .unwrap_or_else(|| req.quantity.to_string()),
        expected = expected.format("%Y-%m-%d"),
    );

    ApiResponse::success(
        QuickOrderReceipt {
            order_id: order_id.to_string(),
            order_no,
            supplier_id: req.supplier_id.to_string(),
            supplier_name,
            product_code: code.clone(),
            product_name: product_name.clone(),
            quantity: req.quantity,
            unit_price,
            total_amount: total,
            expected_date: expected.format("%Y-%m-%d").to_string(),
            status: "draft".to_string(),
            hint,
        },
        "草稿单已创建",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_attempt_has_no_suffix() {
        assert_eq!(quick_order_no("20261202153000", 0), "PO-QK-20261202153000");
        assert_eq!(
            quick_order_no("20261202153000", 2),
            "PO-QK-20261202153000-2"
        );
    }

    #[test]
    fn total_is_rounded_to_two() {
        assert_eq!(quote_total(230.0, 12.6), 2898.0);
        assert_eq!(quote_total(3.0, 11.11), 33.33);
    }

    #[test]
    fn lead_time_defaults_to_a_week() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        assert_eq!(
            expected_date(d, None),
            NaiveDate::from_ymd_opt(2026, 12, 9).unwrap()
        );
        assert_eq!(
            expected_date(d, Some(5)),
            NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()
        );
        // 异常交期被夹住，不能算出十年后的到货日
        assert_eq!(
            expected_date(d, Some(9999)),
            NaiveDate::from_ymd_opt(2027, 5, 31).unwrap()
        );
    }

    #[test]
    fn frozen_supplier_is_blocked_with_a_reason() {
        assert!(block_reason(Some("inactive")).unwrap().contains("冻结"));
        assert!(block_reason(Some("blacklist")).unwrap().contains("拉黑"));
        assert!(block_reason(Some("weird")).unwrap().contains("weird"));
    }

    #[test]
    fn healthy_supplier_passes() {
        assert!(block_reason(Some("active")).is_none());
        assert!(block_reason(Some("caution")).is_none());
        assert!(block_reason(None).is_none());
    }
}
