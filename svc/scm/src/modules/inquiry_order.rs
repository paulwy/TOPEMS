//! SCM「询价定标 → 采购订单」。
//!
//! 链路：询价单 → 受邀供应商 → 供应商报价 → 定标（inquiry_award）→ **生成采购订单（本模块）**。
//! 此前定标之后没有任何自动化落点：采购订单只能新建一张空壳单手工重录，
//! 而 `scm.purchase_orders` 本身连明细表都没有（T33 补 `scm.purchase_order_items`）。
//!
//! 口径：
//! - 只有已定标（`awarded_quote_id` 非空）的询价单可以下单，中标报价必须是 `submitted`；
//! - 明细直接由中标报价行 `supplier_quote_items JOIN purchase_inquiry_items` 复制，
//!   数量取询价行（询价才是需求的权威），单价/交期取报价行；
//! - 同一询价单只允许一张有效订单（库层部分唯一索引 + 应用层预检），避免重复下单；
//! - 订单落 `draft`，后续审批/确认/同步走采购订单模块既有流程；
//! - 单号 `PO-YYYYMMDD-NNN`，全局唯一约束下碰撞自动顺延重试。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;
use topems_shared_db::ScopedTxn;
use uuid::Uuid;

use super::supplier_quote_status::SupplierQuoteStatus;
use super::ApiState;
use crate::shared::permission::{check_scm_code, require_tenant_bind};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/inquiries/{id}/create-order",
            post(create_order_from_award),
        )
        .route("/inquiries/{id}/orders", get(list_inquiry_orders))
}

#[derive(Debug, Clone, FromRow, Serialize)]
struct AwardedInquiryRow {
    inquiry_no: String,
    title: String,
    status: String,
    deadline: Option<DateTime<Utc>>,
    awarded_quote_id: Option<Uuid>,
    awarded_supplier_id: Option<Uuid>,
    awarded_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, FromRow)]
struct QuoteLineSourceRow {
    inquiry_item_id: Uuid,
    item_name: String,
    specification: Option<String>,
    unit: Option<String>,
    quantity: f64,
    unit_price: Option<f64>,
    total_price: Option<f64>,
    lead_time_days: Option<i32>,
    remarks: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default, utoipa::ToSchema)]
pub struct CreateOrderFromInquiryRequest {
    /// 期望到货日期，缺省取询价截止日
    #[serde(default, alias = "expectedDate", alias = "expected_date")]
    pub expected_date: Option<DateTime<Utc>>,
    #[serde(default)]
    pub remarks: Option<String>,
}

fn round2(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 100.0).round() / 100.0
}

fn round4(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    (v * 10000.0).round() / 10000.0
}

/// 当日下一个可用单号（本租户可见范围内取最大序号 + 1）。
async fn next_po_no(scope: &mut ScopedTxn<'_>, tenant_id: Uuid) -> Result<String, TopemsError> {
    let day = Utc::now().format("%Y%m%d").to_string();
    let prefix = format!("PO-{day}-");
    let last = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT po_no FROM scm.purchase_orders \
         WHERE po_no LIKE $1 AND tenant_id = $2::uuid \
         ORDER BY po_no DESC LIMIT 1"
    ))
    .bind(format!("{prefix}%"))
    .bind(tenant_id)
    .fetch_optional(&mut *scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
        None
    });

    let seq = last
        .as_deref()
        .and_then(|no| no.rsplit('-').next())
        .and_then(|tail| tail.parse::<i32>().ok())
        .unwrap_or(0)
        + 1;
    Ok(format!("{prefix}{seq:03}"))
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/scm/inquiries/{id}/create-order",
    request_body = CreateOrderFromInquiryRequest,
    params(("id" = Uuid, Path, description = "询价单 id")),
    responses(
        (status = 200, description = "create-order OK", body = serde_json::Value),
        (status = 400, description = "Validation failed"),
        (status = 404, description = "Inquiry not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn create_order_from_award(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateOrderFromInquiryRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:write") {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 询价下单作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("租户作用域创建失败", e));
        }
    };

    let head = sqlx::query_as::<_, AwardedInquiryRow>(only_own_schema_query!(
        "scm",
        "SELECT inquiry_no, title, status, deadline, \
                awarded_quote_id, awarded_supplier_id, awarded_at \
         FROM scm.purchase_inquiries \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;

    let head = match head {
        Ok(Some(v)) => v,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("询价单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询询价单失败", e)),
    };

    let (quote_id, supplier_id) = match (head.awarded_quote_id, head.awarded_supplier_id) {
        (Some(q), Some(s)) => (q, s),
        (Some(q), None) => {
            // 历史数据只写了报价单没写供应商，从报价单补齐
            let sid = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
                "scm",
                "SELECT supplier_id FROM scm.supplier_quotes \
                 WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
            ))
            .bind(q)
            .bind(tenant_bind)
            .fetch_optional(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
                None
            });
            match sid {
                Some(s) => (q, s),
                None => {
                    return ApiResponse::from(TopemsError::ValidationFailed(
                        "中标报价单已不存在，请重新定标后再下单".to_string(),
                    ))
                }
            }
        }
        _ => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "询价单还没有定标，请先在报价对比里选定中标供应商".to_string(),
            ))
        }
    };

    if head.status == "cancelled" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "已取消的询价单不能生成采购订单".to_string(),
        ));
    }

    // 已有有效订单则直接拦截（一询价一单）
    let existing = sqlx::query_as::<_, (Uuid, String)>(only_own_schema_query!(
        "scm",
        "SELECT id, po_no FROM scm.purchase_orders \
         WHERE inquiry_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL \
         ORDER BY created_at DESC LIMIT 1"
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "SCM 查询失败，按降级值继续");
        None
    });
    if let Some((order_id, po_no)) = existing {
        return ApiResponse::success(
            json!({
                "inquiryId": id,
                "orderId": order_id,
                "orderNo": po_no,
                "created": false,
            }),
            "该询价单已生成采购订单",
        );
    }

    let quote_status = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT status FROM scm.supplier_quotes \
         WHERE id = $1 AND inquiry_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL"
    ))
    .bind(quote_id)
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;

    let quote_status = match quote_status {
        Ok(Some(s)) => s,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "中标报价单不存在或不属于该询价单".to_string(),
            ))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询中标报价单失败", e)),
    };
    if SupplierQuoteStatus::normalize(&quote_status) != SupplierQuoteStatus::Submitted.as_db_str() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "中标报价单未提交，不能生成采购订单".to_string(),
        ));
    }

    let lines = sqlx::query_as::<_, QuoteLineSourceRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT qi.id AS inquiry_item_id, qi.item_name, qi.specification, qi.unit,
               qi.quantity::float8 AS quantity,
               sqi.unit_price::float8 AS unit_price,
               sqi.total_price::float8 AS total_price,
               sqi.lead_time_days, sqi.remarks
        FROM scm.supplier_quote_items sqi
        JOIN scm.purchase_inquiry_items qi ON qi.id = sqi.inquiry_item_id
        WHERE sqi.quote_id = $1 AND sqi.tenant_id = $2::uuid AND sqi.deleted_at IS NULL
          AND qi.deleted_at IS NULL
        ORDER BY qi.created_at, qi.ctid
        "#
    ))
    .bind(quote_id)
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    let lines = match lines {
        Ok(v) => v,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询中标报价明细失败", e)),
    };
    if lines.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "中标报价单没有明细行，无法生成采购订单".to_string(),
        ));
    }

    let total: f64 = round2(
        lines
            .iter()
            .map(|l| {
                l.total_price
                    .unwrap_or_else(|| round2(l.quantity * l.unit_price.unwrap_or(0.0)))
            })
            .sum(),
    );

    let now = Utc::now();
    let order_id = Uuid::new_v4();
    let expected_date = req.expected_date.or(head.deadline);
    let remarks = req
        .remarks
        .clone()
        .unwrap_or_else(|| format!("由询价单 {} 定标生成", head.inquiry_no));

    // 单号全局唯一，碰撞顺延重试
    let mut inserted = None;
    let mut last_error = None;
    for attempt in 0..8 {
        let po_no = match next_po_no(&mut scope, tenant_bind).await {
            Ok(no) => {
                if attempt == 0 {
                    no
                } else {
                    let seq = no
                        .rsplit('-')
                        .next()
                        .and_then(|t| t.parse::<i32>().ok())
                        .unwrap_or(0)
                        + i32::try_from(attempt).unwrap_or(0);
                    format!(
                        "{}-{:03}",
                        no.rsplit_once('-').map(|(p, _)| p).unwrap_or("PO"),
                        seq
                    )
                }
            }
            Err(e) => return ApiResponse::from(e),
        };

        let result = sqlx::query(only_own_schema_query!(
            "scm",
            "INSERT INTO scm.purchase_orders \
             (id, po_no, supplier_id, order_date, expected_date, total_amount, status, remarks, \
              created_at, updated_at, tenant_id, inquiry_id, quote_id) \
             VALUES ($1, $2, $3, $4, $5, $6, 'draft', $7, $4, $4, $8, $9, $10)"
        ))
        .bind(order_id)
        .bind(&po_no)
        .bind(supplier_id)
        .bind(now)
        .bind(expected_date)
        .bind(total)
        .bind(&remarks)
        .bind(tenant_bind)
        .bind(id)
        .bind(quote_id)
        .execute(&mut scope)
        .await;

        match result {
            Ok(_) => {
                inserted = Some(po_no);
                break;
            }
            Err(e) => {
                let duplicate = e
                    .as_database_error()
                    .and_then(|d| d.code())
                    .map(|c| c == "23505")
                    .unwrap_or(false);
                if duplicate {
                    last_error = Some(e);
                    continue;
                }
                tracing::error!("生成采购订单失败: {}", e);
                return ApiResponse::from(TopemsError::internal("生成采购订单失败", e));
            }
        }
    }

    let po_no = match inserted {
        Some(no) => no,
        None => {
            return ApiResponse::from(TopemsError::internal(
                "生成采购单号失败",
                last_error.unwrap_or_else(|| sqlx::Error::RowNotFound),
            ))
        }
    };

    for (idx, line) in lines.iter().enumerate() {
        let unit_price = line.unit_price.map(round4);
        let line_total = line
            .total_price
            .map(round2)
            .or_else(|| unit_price.map(|p| round2(line.quantity * p)));
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "scm",
            "INSERT INTO scm.purchase_order_items \
             (tenant_id, order_id, line_no, item_name, specification, unit, quantity, unit_price, \
              total_price, lead_time_days, inquiry_item_id, remarks) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)"
        ))
        .bind(tenant_bind)
        .bind(order_id)
        .bind(i32::try_from(idx + 1).unwrap_or(i32::MAX))
        .bind(&line.item_name)
        .bind(&line.specification)
        .bind(&line.unit)
        .bind(line.quantity)
        .bind(unit_price)
        .bind(line_total)
        .bind(line.lead_time_days)
        .bind(line.inquiry_item_id)
        .bind(&line.remarks)
        .execute(&mut scope)
        .await
        {
            tracing::error!("写入采购订单明细失败: {}", e);
            return ApiResponse::from(TopemsError::internal("写入采购订单明细失败", e));
        }
    }

    let supplier_name = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT name FROM scm.suppliers WHERE id = $1 AND tenant_id = $2::uuid LIMIT 1"
    ))
    .bind(supplier_id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await
    .ok()
    .flatten();

    drop(scope);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("rls commit failed: {}", e);
            return ApiResponse::server_error("提交事务失败");
        }
    }

    ApiResponse::success(
        json!({
            "inquiryId": id,
            "inquiryNo": head.inquiry_no,
            "inquiryTitle": head.title,
            "orderId": order_id,
            "orderNo": po_no,
            "quoteId": quote_id,
            "supplierId": supplier_id,
            "supplierName": supplier_name,
            "status": "draft",
            "itemCount": lines.len(),
            "totalAmount": total,
            "expectedDate": expected_date,
            "created": true,
        }),
        "已生成采购订单",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/scm/inquiries/{id}/orders",
    params(("id" = Uuid, Path, description = "询价单 id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "Inquiry not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn list_inquiry_orders(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:read") {
        return e.0;
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    #[derive(Debug, Clone, FromRow, Serialize)]
    struct InquiryOrderRow {
        id: Uuid,
        po_no: String,
        status: String,
        total_amount: Option<f64>,
        order_date: DateTime<Utc>,
        expected_date: Option<DateTime<Utc>>,
        item_count: i64,
        supplier_name: Option<String>,
    }

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立询价单关联订单查询作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("获取询价单关联订单失败", e));
        }
    };
    let result = sqlx::query_as::<_, InquiryOrderRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT po.id, po.po_no, po.status, po.total_amount::float8 AS total_amount,
               po.order_date, po.expected_date,
               (SELECT COUNT(*) FROM scm.purchase_order_items poi
                 WHERE poi.order_id = po.id AND poi.deleted_at IS NULL) AS item_count,
               s.name AS supplier_name
        FROM scm.purchase_orders po
        LEFT JOIN scm.suppliers s ON s.id = po.supplier_id
        WHERE po.inquiry_id = $1 AND po.tenant_id = $2::uuid AND po.deleted_at IS NULL
        ORDER BY po.created_at DESC
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    match result {
        Ok(rows) => ApiResponse::success(
            json!({
                "inquiryId": id,
                "items": rows,
                "total": rows.len(),
            }),
            "获取询价单关联订单成功",
        ),
        Err(e) => ApiResponse::from(TopemsError::internal("获取询价单关联订单失败", e)),
    }
}
