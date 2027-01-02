//! 草稿补明细与交期顺延（T123）
//!
//! T121/T122 之后，体检里剩下的两类硬阻断仍然只能「知道」不能「处理」：
//! 一粒明细都没有的空壳单，得跳到别的页面加行；交期比供应商约定还短的，
//! 得自己算日子再回订单页改日期。这里把它们也收进弹窗：
//! 空壳单就地挑料补一行（价格默认带最近成交价），交期不够就地按约定天数顺延。

use axum::{
    extract::{Extension, Path, State},
    routing::post,
    Json, Router,
};
use chrono::{Duration, NaiveDate};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use utoipa::ToSchema;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders/{id}/add-line", post(add_line))
        .route(
            "/purchase-orders/{id}/extend-expected",
            post(extend_expected),
        )
}

/// 行金额：数量 × 单价，两位小数（四舍五入，不让一分钱对不上）。
#[must_use]
pub fn line_total(quantity: f64, unit_price: f64) -> f64 {
    if quantity <= 0.0 || unit_price < 0.0 {
        return 0.0;
    }
    (quantity * unit_price * 100.0).round() / 100.0
}

/// 单价取值：人填了就用人的；没填退到最近成交价；都没有就不猜。
#[must_use]
pub fn resolved_price(requested: Option<f64>, last_price: Option<f64>) -> Option<f64> {
    match requested {
        Some(v) if v > 0.0 => Some(v),
        _ => last_price.filter(|v| *v > 0.0),
    }
}

/// 交期要顺延到哪天：下单日 + 约定天数；现在已经不早于它就不用动。
#[must_use]
pub fn extended_target(
    order_date: NaiveDate,
    current: Option<NaiveDate>,
    lead_days: i64,
) -> Option<NaiveDate> {
    let days = lead_days.clamp(0, 180);
    let target = order_date + Duration::days(days);
    match current {
        Some(cur) if cur >= target => None,
        _ => Some(target),
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AddLineRequest {
    pub product_code: String,
    pub product_name: Option<String>,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub quantity: f64,
    pub unit_price: Option<f64>,
    pub lead_days: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddLineReceipt {
    pub order_id: String,
    pub order_no: String,
    pub item_id: String,
    pub product_code: String,
    pub quantity: f64,
    pub unit_price: f64,
    pub line_total: f64,
    pub item_amount: f64,
    pub head_amount: f64,
    pub line_count: i64,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    request_body = AddLineRequest,
    path = "/purchase-orders/{id}/add-line",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
async fn add_line(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
    Json(req): Json<AddLineRequest>,
) -> ApiResponse<AddLineReceipt> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let code = req.product_code.trim();
    if code.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed("得先挑一颗料".to_string()));
    }
    if req.quantity <= 0.0 {
        return ApiResponse::from(TopemsError::ValidationFailed("数量要大于 0".to_string()));
    }

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT po_no, status FROM scm.purchase_orders
          WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;
    let row = match head {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("补明细查询订单失败: {}", e);
            return ApiResponse::server_error("查询采购订单失败");
        }
    };
    let order_no: String = row.try_get("po_no").unwrap_or_default();
    let status: String = row.try_get("status").unwrap_or_default();
    if status != "draft" {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "只有草稿单能补明细，当前状态为 {status}"
        )));
    }

    // 无历史成交价是正常业务态（RowNotFound），真故障要留痕而不是当成「没有历史价」
    let last_price: Option<f64> = match sqlx::query_scalar::<_, Option<f64>>(
        only_own_schema_query!(
            "scm",
            r#"
        SELECT unit_price::float8 FROM scm.purchase_items
        WHERE product_code = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
          AND unit_price IS NOT NULL AND unit_price > 0
        ORDER BY created_at DESC, id DESC
        LIMIT 1
        "#
        ),
    )
    .bind(code)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(sqlx::Error::RowNotFound) => None,
        Err(e) => {
            tracing::warn!(error = %e, product_code = %code, "读取历史成交价失败，按无历史价处理");
            None
        }
    };

    let price = match resolved_price(req.unit_price, last_price) {
        Some(p) => p,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "这颗料没有历史成交价，得填一个单价".to_string(),
            ))
        }
    };
    let total = line_total(req.quantity, price);
    let product_name = req.product_name.clone().unwrap_or_else(|| code.to_string());
    let item_id = Uuid::new_v4();
    let amount = Decimal::try_from(total).unwrap_or_default();

    let inserted = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.purchase_items
            (id, order_id, item_no, item_name, product_code, product_name,
             specification, unit, quantity, unit_price, amount, total_price,
             received_quantity, status, tenant_id, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $3, $4, $5, $6, $7, $8, $9::double precision, $9::numeric, 0, 'pending', $10::uuid, now(), now())
        "#
    ))
    .bind(item_id)
    .bind(id)
    .bind(code)
    .bind(&product_name)
    .bind(&req.specification)
    .bind(req.unit.as_deref().unwrap_or("件"))
    .bind(Decimal::try_from(req.quantity).unwrap_or_default())
    .bind(Decimal::try_from(price).unwrap_or_default())
    .bind(amount)
    .bind(tenant)
    .execute(&mut **txn)
    .await;
    if let Err(e) = inserted {
        tracing::error!("补明细写入失败: {}", e);
        return ApiResponse::server_error("补明细失败");
    }

    let item_amount = match sqlx::query_scalar::<_, f64>(only_own_schema_query!(
        "scm",
        "SELECT COALESCE(SUM(COALESCE(amount, total_price, 0)), 0)::float8
          FROM scm.purchase_items WHERE order_id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("统计订单明细金额失败: {}", e);
            return ApiResponse::server_error("补明细失败");
        }
    };
    let line_count = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*)::bigint FROM scm.purchase_items WHERE order_id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("统计订单明细行数失败: {}", e);
            return ApiResponse::server_error("补明细失败");
        }
    };

    let head_amount = item_amount;
    let synced = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_orders SET total_amount = $1, updated_at = now() WHERE id = $2"
    ))
    .bind(amount_from(item_amount))
    .bind(id)
    .execute(&mut **txn)
    .await;
    if let Err(e) = synced {
        tracing::error!("补明细后回写表头失败: {}", e);
        return ApiResponse::server_error("补明细后回写金额失败");
    }

    ApiResponse::success(
        AddLineReceipt {
            order_id: id.to_string(),
            order_no: order_no.clone(),
            item_id: item_id.to_string(),
            product_code: code.to_string(),
            quantity: req.quantity,
            unit_price: price,
            line_total: total,
            item_amount,
            head_amount,
            line_count,
            hint: format!(
                "{order_no} 补上 1 行（{} × {} = ¥{total:.2}），现在共 {line_count} 行，表头已对齐 ¥{item_amount:.2}",
                req.quantity, price
            ),
        },
        "已补明细",
    )
}

fn amount_from(v: f64) -> Decimal {
    Decimal::try_from(v).unwrap_or_default()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtendReceipt {
    pub order_id: String,
    pub order_no: String,
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub lead_days: i64,
    pub changed: bool,
    pub hint: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-orders/{id}/extend-expected",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
/// 按明细里最长的约定交期，把到货日顺延到「下单日 + 交期」。
async fn extend_expected(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Path(id): Path<Uuid>,
) -> ApiResponse<ExtendReceipt> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let head = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.po_no, po.status, po.order_date::date AS order_date,
               po.expected_date::date AS expected_date, po.supplier_id
        FROM scm.purchase_orders po
        WHERE po.id = $1 AND po.tenant_id = $2::uuid AND po.deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;
    let row = match head {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("顺延到货日查询订单失败: {}", e);
            return ApiResponse::server_error("查询采购订单失败");
        }
    };
    let order_no: String = row.try_get("po_no").unwrap_or_default();
    let status: String = row.try_get("status").unwrap_or_default();
    if status != "draft" {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "只有草稿单能改到货日，当前状态为 {status}"
        )));
    }
    let order_date: Option<NaiveDate> = row.try_get("order_date").ok().flatten();
    let current: Option<NaiveDate> = row.try_get("expected_date").ok().flatten();
    let supplier_id: Option<Uuid> = row.try_get("supplier_id").ok().flatten();
    let order_date = match order_date {
        Some(d) => d,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "这张单没有下单日，算不出交期".to_string(),
            ))
        }
    };

    let lead_days = sqlx::query_scalar::<_, Option<i64>>(only_own_schema_query!(
        "scm",
        r#"
        SELECT MAX(sp.lead_time_days)::bigint
        FROM scm.purchase_items pi
        JOIN scm.supplier_products sp
          ON sp.supplier_id = $2
         AND sp.material_code = pi.product_code
         AND sp.deleted_at IS NULL
        WHERE pi.order_id = $1 AND pi.deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(supplier_id)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按“无记录”继续（降级）");
        None
    })
    .unwrap_or(7)
    .clamp(0, 180);

    let target = extended_target(order_date, current, lead_days);
    let to_date = match target {
        Some(t) => t,
        None => {
            return ApiResponse::success(
                ExtendReceipt {
                    order_id: id.to_string(),
                    order_no: order_no.clone(),
                    from_date: current.map(|d| d.to_string()),
                    to_date: current.map(|d| d.to_string()),
                    lead_days,
                    changed: false,
                    hint: format!("{order_no} 的到货日已经比约定交期宽松，不用改"),
                },
                "到货日无需调整",
            )
        }
    };

    let updated = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_orders SET expected_date = $1, updated_at = now() WHERE id = $2"
    ))
    .bind(to_date)
    .bind(id)
    .execute(&mut **txn)
    .await;
    if let Err(e) = updated {
        tracing::error!("顺延到货日写入失败: {}", e);
        return ApiResponse::server_error("改到货日失败");
    }

    ApiResponse::success(
        ExtendReceipt {
            order_id: id.to_string(),
            order_no: order_no.clone(),
            from_date: current.map(|d| d.to_string()),
            to_date: Some(to_date.to_string()),
            lead_days,
            changed: true,
            hint: match current {
                Some(c) => {
                    format!("{order_no} 到货日从 {c} 顺延到 {to_date}（约定交期 {lead_days} 天）")
                }
                None => format!("{order_no} 补上到货日 {to_date}（约定交期 {lead_days} 天）"),
            },
        },
        "已调整到货日",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_total_rounds_to_cent() {
        assert!((line_total(3.0, 9.99) - 29.97).abs() < 1e-9);
        assert!((line_total(7.0, 0.1) - 0.7).abs() < 1e-9);
    }

    #[test]
    fn zero_or_negative_quantity_gives_zero() {
        assert_eq!(line_total(0.0, 10.0), 0.0);
        assert_eq!(line_total(-2.0, 10.0), 0.0);
    }

    #[test]
    fn price_prefers_what_human_typed() {
        assert_eq!(resolved_price(Some(12.5), Some(9.5)), Some(12.5));
        assert_eq!(resolved_price(None, Some(9.5)), Some(9.5));
        assert_eq!(resolved_price(Some(0.0), Some(9.5)), Some(9.5));
        assert_eq!(resolved_price(None, None), None);
    }

    #[test]
    fn target_is_order_date_plus_lead() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        assert_eq!(
            extended_target(d, None, 7),
            NaiveDate::from_ymd_opt(2026, 12, 9)
        );
    }

    #[test]
    fn already_wide_enough_stays() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let cur = NaiveDate::from_ymd_opt(2026, 12, 20);
        assert_eq!(extended_target(d, cur, 7), None);
    }

    #[test]
    fn tight_date_gets_pushed_out() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        let cur = NaiveDate::from_ymd_opt(2026, 12, 3);
        assert_eq!(
            extended_target(d, cur, 7),
            NaiveDate::from_ymd_opt(2026, 12, 9)
        );
    }

    #[test]
    fn absurd_lead_is_clamped() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 2).unwrap();
        assert_eq!(
            extended_target(d, None, 9999),
            NaiveDate::from_ymd_opt(2027, 5, 31)
        );
    }
}
