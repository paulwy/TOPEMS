use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::{get, post, put},
    Json, Router,
};
use chrono::Utc;
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use std::collections::HashMap;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use utoipa::ToSchema;
use uuid::Uuid;

use super::purchase_order_status::PurchaseOrderStatus;
use super::ApiState;
use crate::models::purchase_order::{
    CreatePurchaseOrderRequest, PurchaseOrder, UpdatePurchaseOrderRequest,
};
use crate::modules::audit::log_audit_event;
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::{ApiResponse, PaginationParams};
use topems_shared_core::TopemsError;
use topems_shared_event::event::{commit_retry, EventType, PurchaseOrderApprovedPayload};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-orders", get(list_orders).post(create_order))
        .route(
            "/purchase-orders/{id}",
            get(get_order).put(update_order).delete(delete_order),
        )
        .route(
            "/purchase-orders/{id}/items",
            get(list_order_items).post(create_order_item),
        )
        .route(
            "/purchase-orders/{id}/items/{item_id}",
            put(update_order_item).delete(delete_order_item),
        )
        .route("/purchase-orders/{id}/approve", post(approve_order))
        .route("/purchase-orders/{id}/reject", post(reject_order))
        .route("/purchase-orders/{id}/confirm", post(confirm_order))
        .route("/purchase-orders/{id}/cancel", post(cancel_order))
        .route("/purchase-orders/{id}/close", post(close_order))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/scm/purchase-orders",
    responses(
        (status = 200, description = "list_orders OK")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn list_orders(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PaginationParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-order:read") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter = match params.status.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => match PurchaseOrderStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的采购订单状态".to_string(),
                ))
            }
        },
    };

    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立采购订单列表查询作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("获取采购订单列表失败", e));
        }
    };
    let result = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("scm", r#"
        SELECT po.id, po.po_no AS order_number, po.supplier_id,
               s.supplier_no, s.name AS supplier_name,
               po.contract_id, pc.contract_no,
               po.inbound_order_id, po.inbound_order_number, po.is_synced_to_wms,
               po.order_date, po.expected_date AS delivery_date, po.total_amount, po.status, po.remarks, po.created_at, po.updated_at
        FROM scm.purchase_orders po
        LEFT JOIN scm.suppliers s ON s.id = po.supplier_id AND s.deleted_at IS NULL
        LEFT JOIN scm.purchase_contracts pc ON pc.id = po.contract_id AND pc.deleted_at IS NULL
        WHERE po.deleted_at IS NULL
          AND ($1::text IS NULL OR po.po_no ILIKE $1 OR s.name ILIKE $1 OR s.supplier_no ILIKE $1)
          AND ($2::text IS NULL OR po.status = $2)
          AND po.tenant_id = $5::uuid
        ORDER BY po.created_at DESC
        LIMIT $3 OFFSET $4
        "#),
    )
    .bind(&search_pattern)
    .bind(status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    match result {
        Ok(orders) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "scm",
                r#"
                SELECT COUNT(*) FROM scm.purchase_orders po
                LEFT JOIN scm.suppliers s ON s.id = po.supplier_id AND s.deleted_at IS NULL
                WHERE po.deleted_at IS NULL
                  AND ($1::text IS NULL OR po.po_no ILIKE $1 OR s.name ILIKE $1 OR s.supplier_no ILIKE $1)
                  AND ($2::text IS NULL OR po.status = $2)
                  AND po.tenant_id = $3::uuid
                "#
            ))
            .bind(&search_pattern)
            .bind(status_filter)
            .bind(tenant_bind)
            .fetch_one(&mut scope)
            .await;

            let total = count_result.unwrap_or(0);

            // 明细行数 + 来源询价单（T33 之前订单只有表头，列表看不出买了什么）
            let ids: Vec<Uuid> = orders.iter().map(|o| o.id).collect();
            let mut item_counts: HashMap<Uuid, i64> = HashMap::new();
            // T43：明细金额合计（两表 quantity*unit_price 之和），与表头 total_amount 对照
            // 可发现"改了明细没回头改表头"的金额漂移
            let mut item_amounts: HashMap<Uuid, f64> = HashMap::new();
            let mut sources: HashMap<Uuid, (Option<Uuid>, Option<String>, Option<Uuid>)> =
                HashMap::new();
            if !ids.is_empty() {
                // 明细分落两张表：purchase_order_items（询价转单 / 订单内新增）与
                // purchase_items（采购明细页写入），行数必须两表累加，否则页面恒显 0；
                // 查询失败不再静默吞掉，落 warn 便于定位
                match sqlx::query_as::<_, (Uuid, i64)>(only_own_schema_query!(
                    "scm",
                    "SELECT order_id, COUNT(*) FROM scm.purchase_order_items \
                     WHERE order_id = ANY($1) AND tenant_id = $2::uuid AND deleted_at IS NULL \
                     GROUP BY order_id"
                ))
                .bind(&ids)
                .bind(tenant_bind)
                .fetch_all(&mut scope)
                .await
                {
                    Ok(rows) => {
                        for (order_id, count) in rows {
                            *item_counts.entry(order_id).or_insert(0) += count;
                        }
                    }
                    Err(e) => tracing::warn!("统计订单明细行数失败(purchase_order_items): {}", e),
                }
                match sqlx::query_as::<_, (Uuid, i64)>(only_own_schema_query!(
                    "scm",
                    "SELECT order_id, COUNT(*) FROM scm.purchase_items \
                     WHERE order_id = ANY($1) AND tenant_id = $2::uuid AND deleted_at IS NULL \
                     GROUP BY order_id"
                ))
                .bind(&ids)
                .bind(tenant_bind)
                .fetch_all(&mut scope)
                .await
                {
                    Ok(rows) => {
                        for (order_id, count) in rows {
                            *item_counts.entry(order_id).or_insert(0) += count;
                        }
                    }
                    Err(e) => tracing::warn!("统计订单明细行数失败(purchase_items): {}", e),
                }
                match sqlx::query_as::<_, (Uuid, f64)>(only_own_schema_query!(
                    "scm",
                    "SELECT order_id, COALESCE(SUM(quantity * COALESCE(unit_price, 0)), 0)::float8 \
                     FROM scm.purchase_order_items \
                     WHERE order_id = ANY($1) AND tenant_id = $2::uuid AND deleted_at IS NULL \
                     GROUP BY order_id"
                ))
                .bind(&ids)
                .bind(tenant_bind)
                .fetch_all(&mut scope)
                .await
                {
                    Ok(rows) => {
                        for (order_id, amount) in rows {
                            *item_amounts.entry(order_id).or_insert(0.0) += amount;
                        }
                    }
                    Err(e) => tracing::warn!("统计订单明细金额失败(purchase_order_items): {}", e),
                }
                match sqlx::query_as::<_, (Uuid, f64)>(only_own_schema_query!(
                    "scm",
                    "SELECT order_id, COALESCE(SUM(quantity * COALESCE(unit_price, 0)), 0)::float8 \
                     FROM scm.purchase_items \
                     WHERE order_id = ANY($1) AND tenant_id = $2::uuid AND deleted_at IS NULL \
                     GROUP BY order_id"
                ))
                .bind(&ids)
                .bind(tenant_bind)
                .fetch_all(&mut scope)
                .await
                {
                    Ok(rows) => {
                        for (order_id, amount) in rows {
                            *item_amounts.entry(order_id).or_insert(0.0) += amount;
                        }
                    }
                    Err(e) => tracing::warn!("统计订单明细金额失败(purchase_items): {}", e),
                }
                if let Ok(rows) = sqlx::query_as::<
                    _,
                    (Uuid, Option<Uuid>, Option<String>, Option<Uuid>),
                >(only_own_schema_query!(
                    "scm",
                    "SELECT po.id, po.inquiry_id, pi.inquiry_no, po.quote_id \
                         FROM scm.purchase_orders po \
                         LEFT JOIN scm.purchase_inquiries pi ON pi.id = po.inquiry_id \
                         WHERE po.id = ANY($1) AND po.tenant_id = $2::uuid"
                ))
                .bind(&ids)
                .bind(tenant_bind)
                .fetch_all(&mut scope)
                .await
                {
                    for (order_id, inquiry_id, inquiry_no, quote_id) in rows {
                        sources.insert(order_id, (inquiry_id, inquiry_no, quote_id));
                    }
                }
            }

            let items: Vec<serde_json::Value> = orders
                .iter()
                .map(|order| {
                    let mut value = serde_json::to_value(order).unwrap_or_default();
                    let count = item_counts.get(&order.id).copied().unwrap_or(0);
                    value["itemCount"] = serde_json::json!(count);
                    value["item_count"] = serde_json::json!(count);
                    let amount = item_amounts.get(&order.id).copied().unwrap_or(0.0);
                    // 保留 2 位，避免 0.30000000000000004 这类浮点噪声直接进表格
                    let amount = (amount * 100.0).round() / 100.0;
                    value["itemAmount"] = serde_json::json!(amount);
                    value["item_amount"] = serde_json::json!(amount);
                    if let Some((inquiry_id, inquiry_no, quote_id)) = sources.get(&order.id) {
                        value["inquiryId"] = serde_json::json!(inquiry_id);
                        value["inquiry_id"] = serde_json::json!(inquiry_id);
                        value["inquiryNo"] = serde_json::json!(inquiry_no);
                        value["inquiry_no"] = serde_json::json!(inquiry_no);
                        value["quoteId"] = serde_json::json!(quote_id);
                        value["quote_id"] = serde_json::json!(quote_id);
                    }
                    value
                })
                .collect();

            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取采购订单列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取采购订单列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取采购订单列表失败".to_string()))
        }
    }
}

/// T50：订单挂合同前的存在性校验。
///
/// 只认同租户、未软删的合同；返回合同编号便于审计与直接回显，

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/scm/purchase-orders",
    request_body = CreatePurchaseOrderRequest,
    responses(
        (status = 200, description = "create_order OK")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn create_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreatePurchaseOrderRequest>,
) -> ApiResponse<PurchaseOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-order:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let request_data = serde_json::to_value(&req).ok();
    let id = Uuid::new_v4();
    let now = Utc::now();

    // 供应商在库里是 NOT NULL：不校验就会直接撞约束返回 500，这里翻成可读 400
    let Some(supplier_id) = req.supplier_id else {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "请选择供应商后再创建采购订单".to_string(),
        ));
    };

    // T108：拦下来这件事本身也要留痕，谁想给冻着的供应商下单、本来要下多少钱
    let requester_id = claims.sub.parse::<Uuid>().ok();
    let requester_name = claims.username.clone();
    let want_amount = req
        .total_amount
        .and_then(|v| v.to_string().parse::<f64>().ok());
    let mut blocked_message: Option<String> = None;

    // T90：供应商处于暂停下单/拉黑状态时，先把单拦下来，别等对完账才发现不该下
    match super::supplier_freeze::active_block(&mut *txn, supplier_id).await {
        Ok(Some(block)) => {
            let reason = block.reason.as_deref().unwrap_or("未填写原因");
            let message = format!(
                "供应商已被冻结（{}，自 {} 起）：{}，如需继续采购请先在供应商冻结台账解冻",
                block.level,
                block.frozen_on.format("%Y-%m-%d"),
                reason
            );
            let _ = super::supplier_block_audit::record(
                &mut *txn,
                tenant_bind,
                supplier_id,
                "freeze",
                Some(&block.level),
                &message,
                requester_id,
                &requester_name,
                want_amount,
            )
            .await;
            blocked_message = Some(message);
        }
        Ok(None) => {}
        Err(e) => {
            tracing::error!("校验供应商冻结状态失败: {}", e);
        }
    }

    // T97：黑名单里还在生效的，一样不许下单——冻结是临时的，拉黑是明确禁止
    if blocked_message.is_none() {
        match super::supplier_blacklist::active_block(&mut *txn, supplier_id).await {
            Ok(Some(block)) => {
                let level = if block.severity == "hard" {
                    "硬拉黑"
                } else {
                    "软拉黑"
                };
                let tail = block
                    .effective_to
                    .map(|d| format!("，到期日 {}", d))
                    .unwrap_or_default();
                let message = format!(
                    "供应商在{}名单中（{}）{}：{}，如需继续采购请先在黑名单台账解除",
                    level,
                    block.category,
                    tail,
                    block.reason.as_deref().unwrap_or("未填写原因")
                );
                let _ = super::supplier_block_audit::record(
                    &mut *txn,
                    tenant_bind,
                    supplier_id,
                    "blacklist",
                    Some(block.severity.as_str()),
                    &message,
                    requester_id,
                    &requester_name,
                    want_amount,
                )
                .await;
                blocked_message = Some(message);
            }
            Ok(None) => {}
            Err(e) => {
                tracing::error!("校验供应商黑名单失败: {}", e);
            }
        }
    }

    // T210：复评定级为「降级观察」的供应商，新单不再放过——先复评或改定级
    if blocked_message.is_none() {
        match super::po_health_supplier_scorecard::latest_verdict_for_supplier(
            &mut *txn,
            tenant_bind,
            supplier_id,
        )
        .await
        {
            Ok(Some(v)) if v == "downgrade" => {
                blocked_message = Some(
                    "该供应商在复评中被定级为「降级观察」，暂不允许新下单：请先在供应商响应时效考核里复评改定级，或换供".to_string(),
                );
            }
            Ok(_) => {}
            Err(e) => {
                tracing::error!("校验供应商复评定级失败: {}", e);
            }
        }
    }

    if let Some(message) = blocked_message {
        // 拦截事件要留下来：先提交，再抛错，否则整笔事务回滚把记录也带走了
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("提交拦截留痕失败: {}", e);
            }
        }
        return ApiResponse::from(TopemsError::ValidationFailed(message));
    }

    if let Some(contract_id) = req.contract_id {
        // T153：合同必须生效中、未过期且本单金额不超剩余额度
        let order_amount = req.total_amount.and_then(|v| v.to_f64()).unwrap_or(0.0);
        match super::contract_orderability::ensure_contract_orderable(
            &mut *txn,
            &state.db,
            tenant_bind,
            contract_id,
            order_amount,
            None,
        )
        .await
        {
            Ok((_, contract_supplier)) => {
                if let Some(cs) = contract_supplier.filter(|v| !v.trim().is_empty()) {
                    if cs.trim() != supplier_id.to_string() {
                        return ApiResponse::from(TopemsError::ValidationFailed(
                            "所选合同的签约供应商与订单供应商不一致".to_string(),
                        ));
                    }
                }
            }
            Err(e) => return ApiResponse::from(e),
        }
    }

    let result = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("scm", r#"
        INSERT INTO scm.purchase_orders (id, po_no, supplier_id, order_date, expected_date, total_amount, status, remarks, created_at, updated_at, tenant_id, contract_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
        RETURNING id, po_no AS order_number, supplier_id, order_date, expected_date AS delivery_date, total_amount, status, remarks, created_at, updated_at, contract_id,
                  (SELECT pc.contract_no FROM scm.purchase_contracts pc WHERE pc.id = purchase_orders.contract_id) AS contract_no
        "#),
    )
    .bind(id)
    .bind(&req.order_number)
    .bind(supplier_id)
    .bind(req.order_date)
    .bind(req.delivery_date)
    .bind(req.total_amount)
    .bind(PurchaseOrderStatus::DEFAULT.as_db_str())
    .bind(&req.remarks)
    .bind(now)
    .bind(now)
    .bind(tenant_bind)
    .bind(req.contract_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(order) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success(order.clone(), "采购订单创建成功"),
                "success",
                None,
            )
        }
        Err(e) => {
            tracing::error!("创建采购订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("采购订单创建失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(order) = &result {
        serde_json::to_value(order).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "create".to_string(),
        "purchase_order".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

#[derive(Debug, Clone, FromRow, serde::Serialize)]
struct OrderItemRow {
    id: Uuid,
    line_no: i32,
    item_name: String,
    specification: Option<String>,
    unit: Option<String>,
    quantity: f64,
    unit_price: Option<f64>,
    total_price: Option<f64>,
    lead_time_days: Option<i32>,
    inquiry_item_id: Option<Uuid>,
    remarks: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/scm/purchase-orders/{id}/items",
    params(("id" = Uuid, Path, description = "id")),
    responses(
        (status = 200, description = "list_order_items OK")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn list_order_items(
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
    match check_scm_code(&claims, "scm:purchase-order:read") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let db = state.db.clone();
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立采购订单明细查询作用域失败: {}", e);
            return ApiResponse::from(TopemsError::internal("获取采购订单明细失败", e));
        }
    };
    let exists: Option<(Uuid,)> = match sqlx::query_as(only_own_schema_query!(
        "scm",
        "SELECT id FROM scm.purchase_orders WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("查询采购订单是否存在失败: {}", e);
            return ApiResponse::from(TopemsError::internal("获取采购订单明细失败", e));
        }
    };
    if exists.is_none() {
        return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()));
    }

    let order_items = sqlx::query_as::<_, OrderItemRow>(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, line_no, item_name, specification, unit, quantity::float8 AS quantity,
               unit_price::float8 AS unit_price, total_price::float8 AS total_price,
               lead_time_days, inquiry_item_id, remarks
        FROM scm.purchase_order_items
        WHERE order_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        ORDER BY line_no, created_at
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    let mut merged: Vec<serde_json::Value> = Vec::new();
    match order_items {
        Ok(items) => {
            for it in items {
                merged.push(serde_json::json!({
                    "id": it.id,
                    "lineNo": it.line_no,
                    "line_no": it.line_no,
                    "itemName": it.item_name,
                    "item_name": it.item_name,
                    "specification": it.specification,
                    "unit": it.unit,
                    "quantity": it.quantity,
                    "unitPrice": it.unit_price,
                    "unit_price": it.unit_price,
                    "totalPrice": it.total_price,
                    "total_price": it.total_price,
                    "leadTimeDays": it.lead_time_days,
                    "lead_time_days": it.lead_time_days,
                    "inquiryItemId": it.inquiry_item_id,
                    "inquiry_item_id": it.inquiry_item_id,
                    "remarks": it.remarks,
                    "source": "order",
                    "editable": true,
                }));
            }
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("获取采购订单明细失败", e)),
    }

    // T43：采购明细页（scm.purchase_items）写入的行同样属于这张订单，但写入走另一条路径，
    // 此处只读并入（source=purchase），否则列表算出行数、点开明细却是空表。
    let purchase_rows = sqlx::query_as::<
        _,
        (
            Uuid,
            Option<String>,
            String,
            Option<String>,
            Option<String>,
            f64,
            Option<f64>,
            Option<f64>,
            Option<String>,
        ),
    >(only_own_schema_query!(
        "scm",
        r#"
        SELECT id, item_no, COALESCE(item_name, product_name, '') AS item_name,
               specification, unit, quantity::float8 AS quantity,
               unit_price::float8 AS unit_price, total_price::float8 AS total_price, remarks
        FROM scm.purchase_items
        WHERE order_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        ORDER BY created_at
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_all(&mut scope)
    .await;

    match purchase_rows {
        Ok(rows) => {
            for (
                item_id,
                item_no,
                item_name,
                specification,
                unit,
                quantity,
                unit_price,
                total_price,
                remarks,
            ) in rows
            {
                merged.push(serde_json::json!({
                    "id": item_id,
                    "itemNo": item_no,
                    "item_no": item_no,
                    "itemName": item_name,
                    "item_name": item_name,
                    "specification": specification,
                    "unit": unit,
                    "quantity": quantity,
                    "unitPrice": unit_price,
                    "unit_price": unit_price,
                    "totalPrice": total_price,
                    "total_price": total_price,
                    "leadTimeDays": serde_json::Value::Null,
                    "lead_time_days": serde_json::Value::Null,
                    "remarks": remarks,
                    "source": "purchase",
                    "editable": false,
                }));
            }
        }
        Err(e) => tracing::warn!("读取采购明细页行失败(order {}): {}", id, e),
    }

    // 行号统一重排，保证两类来源混排后 1..n 连续
    for (idx, value) in merged.iter_mut().enumerate() {
        let line_no = i32::try_from(idx + 1).unwrap_or(i32::MAX);
        value["lineNo"] = serde_json::json!(line_no);
        value["line_no"] = serde_json::json!(line_no);
    }

    ApiResponse::success(
        serde_json::json!({
            "orderId": id,
            "items": merged,
            "total": merged.len(),
        }),
        "获取采购订单明细成功",
    )
}

/// T43：来自采购明细页（scm.purchase_items）的行不允许经订单明细接口改/删，
/// 否则会命中「明细行不存在」这类误导性 404。命中时返回带指引的 400。
async fn reject_if_purchase_item_line(
    txn: &mut sqlx::PgConnection,
    order_id: Uuid,
    item_id: Uuid,
    tenant_bind: Uuid,
) -> Option<ApiResponse<serde_json::Value>> {
    let hit = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
        "scm",
        "SELECT id FROM scm.purchase_items \
         WHERE id = $1 AND order_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL"
    ))
    .bind(item_id)
    .bind(order_id)
    .bind(tenant_bind)
    .fetch_optional(&mut *txn)
    .await;
    match hit {
        Ok(Some(_)) => Some(ApiResponse::from(TopemsError::ValidationFailed(
            "该明细行来自采购明细页，请在「采购明细」页面维护".to_string(),
        ))),
        _ => None,
    }
}

/// 明细只在「草稿 / 待审批」阶段可维护；审批后金额已对外承诺，不允许再改。
const ORDER_ITEM_EDITABLE_STATUSES: [&str; 2] = ["draft", "pending"];

#[derive(Debug, Clone, Deserialize, Serialize, utoipa::ToSchema)]
pub struct OrderItemWriteRequest {
    #[serde(default, alias = "itemName")]
    pub item_name: String,
    #[serde(default)]
    pub specification: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub quantity: f64,
    #[serde(default, alias = "unitPrice")]
    pub unit_price: Option<f64>,
    #[serde(default, alias = "leadTimeDays")]
    pub lead_time_days: Option<i32>,
    #[serde(default)]
    pub remarks: Option<String>,
}

fn validate_order_item(req: &OrderItemWriteRequest) -> Result<(), TopemsError> {
    if req.item_name.trim().is_empty() {
        return Err(TopemsError::ValidationFailed(
            "物料名称不能为空".to_string(),
        ));
    }
    if !req.quantity.is_finite() || req.quantity <= 0.0 {
        return Err(TopemsError::ValidationFailed("数量必须大于 0".to_string()));
    }
    if let Some(price) = req.unit_price {
        if !price.is_finite() || price < 0.0 {
            return Err(TopemsError::ValidationFailed("单价不能为负数".to_string()));
        }
    }
    Ok(())
}

fn order_item_total(quantity: f64, unit_price: Option<f64>) -> Option<f64> {
    unit_price.map(|price| {
        let v = quantity * price;
        (v * 100.0).round() / 100.0
    })
}

async fn load_order_status_for_items(
    txn: &mut PgConnection,
    order_id: Uuid,
    tenant_id: Uuid,
) -> Result<String, TopemsError> {
    let status = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT status FROM scm.purchase_orders \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(order_id)
    .bind(tenant_id)
    .fetch_optional(&mut *txn)
    .await
    .map_err(|e| TopemsError::internal("查询采购订单状态失败", e))?;

    match status {
        Some(status) => Ok(status),
        None => Err(TopemsError::ResourceNotFound("采购订单不存在".to_string())),
    }
}

fn ensure_order_items_editable(status: &str) -> Result<(), TopemsError> {
    if ORDER_ITEM_EDITABLE_STATUSES.contains(&status) {
        Ok(())
    } else {
        Err(TopemsError::ValidationFailed(
            "只有草稿或待审批的采购订单可以修改明细".to_string(),
        ))
    }
}

async fn recalc_order_total(
    txn: &mut PgConnection,
    order_id: Uuid,
    tenant_id: Uuid,
) -> Result<f64, sqlx::Error> {
    sqlx::query_scalar::<_, f64>(only_own_schema_query!(
        "scm",
        // T43：明细分落两张表，重算必须两表都算，否则在订单里增删一条明细就会把
        // 采购明细页写入的金额漏掉、表头金额被改小
        "UPDATE scm.purchase_orders po SET \
            total_amount = COALESCE(( \
                SELECT SUM(line_amount) FROM ( \
                    SELECT COALESCE(total_price, quantity * COALESCE(unit_price, 0), 0) AS line_amount \
                    FROM scm.purchase_order_items \
                    WHERE order_id = po.id AND deleted_at IS NULL \
                    UNION ALL \
                    SELECT COALESCE(total_price, quantity * COALESCE(unit_price, 0), 0) \
                    FROM scm.purchase_items \
                    WHERE order_id = po.id AND deleted_at IS NULL \
                ) lines), 0), \
            updated_at = now() \
         WHERE po.id = $1 AND po.tenant_id = $2::uuid \
         RETURNING po.total_amount::float8"
    ))
    .bind(order_id)
    .bind(tenant_id)
    .fetch_one(&mut *txn)
    .await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/scm/purchase-orders/{id}/items",
    request_body = OrderItemWriteRequest,
    params(("id" = Uuid, Path, description = "id")),
    responses(
        (status = 200, description = "create_order_item OK"),
        (status = 400, description = "Validation failed"),
        (status = 404, description = "Order not found")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn create_order_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<OrderItemWriteRequest>,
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

    if let Err(e) = validate_order_item(&req) {
        return ApiResponse::from(e);
    }
    match load_order_status_for_items(txn, id, tenant_bind).await {
        Ok(status) => {
            if let Err(e) = ensure_order_items_editable(&status) {
                return ApiResponse::from(e);
            }
        }
        Err(e) => return ApiResponse::from(e),
    }
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };

    let next_line = match sqlx::query_scalar::<_, i32>(only_own_schema_query!(
        "scm",
        "SELECT COALESCE(MAX(line_no), 0) + 1 FROM scm.purchase_order_items \
         WHERE order_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("计算采购订单行号失败: {}", e);
            return ApiResponse::server_error("计算采购订单行号失败");
        }
    };

    let total = order_item_total(req.quantity, req.unit_price);
    let inserted = sqlx::query_as::<_, OrderItemRow>(only_own_schema_query!(
        "scm",
        "INSERT INTO scm.purchase_order_items \
         (tenant_id, order_id, line_no, item_name, specification, unit, quantity, unit_price, \
          total_price, lead_time_days, remarks) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
         RETURNING id, line_no, item_name, specification, unit, quantity::float8 AS quantity, \
                   unit_price::float8 AS unit_price, total_price::float8 AS total_price, \
                   lead_time_days, inquiry_item_id, remarks"
    ))
    .bind(tenant_bind)
    .bind(id)
    .bind(next_line)
    .bind(&req.item_name)
    .bind(&req.specification)
    .bind(&req.unit)
    .bind(req.quantity)
    .bind(req.unit_price)
    .bind(total)
    .bind(req.lead_time_days)
    .bind(&req.remarks)
    .fetch_one(&mut scope)
    .await;

    let item = match inserted {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("新增采购订单明细失败: {}", e);
            return ApiResponse::from(TopemsError::internal("新增采购订单明细失败", e));
        }
    };

    drop(scope);

    let order_total = match recalc_order_total(txn, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("重算采购订单总额失败: {}", e);
            return ApiResponse::from(TopemsError::internal("重算采购订单总额失败", e));
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        serde_json::json!({ "item": item, "orderId": id, "orderTotal": order_total }),
        "新增采购订单明细成功",
    )
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/scm/purchase-orders/{id}/items/{item_id}",
    request_body = OrderItemWriteRequest,
    params(
        ("id" = Uuid, Path, description = "采购订单 id"),
        ("item_id" = Uuid, Path, description = "明细行 id")
    ),
    responses(
        (status = 200, description = "update_order_item OK"),
        (status = 400, description = "Validation failed"),
        (status = 404, description = "Order or item not found")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn update_order_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<OrderItemWriteRequest>,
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

    if let Err(e) = validate_order_item(&req) {
        return ApiResponse::from(e);
    }
    match load_order_status_for_items(txn, id, tenant_bind).await {
        Ok(status) => {
            if let Err(e) = ensure_order_items_editable(&status) {
                return ApiResponse::from(e);
            }
        }
        Err(e) => return ApiResponse::from(e),
    }
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };

    let total = order_item_total(req.quantity, req.unit_price);
    let updated = sqlx::query_as::<_, OrderItemRow>(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_order_items SET \
            item_name = $1, specification = $2, unit = $3, quantity = $4, unit_price = $5, \
            total_price = $6, lead_time_days = $7, remarks = $8, updated_at = now() \
         WHERE id = $9 AND order_id = $10 AND tenant_id = $11::uuid AND deleted_at IS NULL \
         RETURNING id, line_no, item_name, specification, unit, quantity::float8 AS quantity, \
                   unit_price::float8 AS unit_price, total_price::float8 AS total_price, \
                   lead_time_days, inquiry_item_id, remarks"
    ))
    .bind(&req.item_name)
    .bind(&req.specification)
    .bind(&req.unit)
    .bind(req.quantity)
    .bind(req.unit_price)
    .bind(total)
    .bind(req.lead_time_days)
    .bind(&req.remarks)
    .bind(item_id)
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;

    drop(scope);

    let item = match updated {
        Ok(Some(v)) => v,
        Ok(None) => {
            // 写入 0 行：显式回滚，避免「更新失败」掩盖事务里可能已被改动的内容
            if let Some(resp) =
                reject_if_purchase_item_line(&mut **txn, id, item_id, tenant_bind).await
            {
                if let Some(t) = guard.take() {
                    let _ = t.rollback().await;
                }
                return resp;
            }
            if let Some(t) = guard.take() {
                if let Err(e) = t.rollback().await {
                    tracing::error!("回滚更新采购订单明细事务失败: {}", e);
                }
            }
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "订单明细行不存在".to_string(),
            ));
        }
        Err(e) => {
            tracing::error!("更新采购订单明细失败: {}", e);
            return ApiResponse::from(TopemsError::internal("更新采购订单明细失败", e));
        }
    };

    let order_total = match recalc_order_total(txn, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("重算采购订单总额失败: {}", e);
            return ApiResponse::from(TopemsError::internal("重算采购订单总额失败", e));
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        serde_json::json!({ "item": item, "orderId": id, "orderTotal": order_total }),
        "更新采购订单明细成功",
    )
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/scm/purchase-orders/{id}/items/{item_id}",
    params(
        ("id" = Uuid, Path, description = "采购订单 id"),
        ("item_id" = Uuid, Path, description = "明细行 id")
    ),
    responses(
        (status = 200, description = "delete_order_item OK"),
        (status = 400, description = "Validation failed"),
        (status = 404, description = "Order or item not found")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn delete_order_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    Extension(txn_arc): Extension<RlsTxnCell>,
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

    match load_order_status_for_items(txn, id, tenant_bind).await {
        Ok(status) => {
            if let Err(e) = ensure_order_items_editable(&status) {
                return ApiResponse::from(e);
            }
        }
        Err(e) => return ApiResponse::from(e),
    }
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };

    let deleted = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_order_items SET deleted_at = now(), updated_at = now() \
         WHERE id = $1 AND order_id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL \
         RETURNING id"
    ))
    .bind(item_id)
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;

    drop(scope);

    match deleted {
        Ok(Some(_)) => {}
        Ok(None) => {
            if let Some(resp) =
                reject_if_purchase_item_line(&mut **txn, id, item_id, tenant_bind).await
            {
                if let Some(t) = guard.take() {
                    let _ = t.rollback().await;
                }
                return resp;
            }
            if let Some(t) = guard.take() {
                if let Err(e) = t.rollback().await {
                    tracing::error!("回滚删除采购订单明细事务失败: {}", e);
                }
            }
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "订单明细行不存在".to_string(),
            ));
        }
        Err(e) => {
            tracing::error!("删除采购订单明细失败: {}", e);
            return ApiResponse::from(TopemsError::internal("删除采购订单明细失败", e));
        }
    }

    let order_total = match recalc_order_total(txn, id, tenant_bind).await {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("重算采购订单总额失败: {}", e);
            return ApiResponse::from(TopemsError::internal("重算采购订单总额失败", e));
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }

    ApiResponse::success(
        serde_json::json!({ "deleted": true, "itemId": item_id, "orderId": id, "orderTotal": order_total }),
        "删除采购订单明细成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-order:read"])),
    path = "/scm/purchase-orders/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "get_order OK")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn get_order(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PurchaseOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-order:read") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let result = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("scm", r#"
        SELECT po.id, po.po_no AS order_number, po.supplier_id,
               s.supplier_no, s.name AS supplier_name,
               po.contract_id, pc.contract_no,
               po.order_date, po.expected_date AS delivery_date, po.total_amount, po.status, po.remarks, po.created_at, po.updated_at
        FROM scm.purchase_orders po
        LEFT JOIN scm.suppliers s ON s.id = po.supplier_id AND s.deleted_at IS NULL
        LEFT JOIN scm.purchase_contracts pc ON pc.id = po.contract_id AND pc.deleted_at IS NULL
        WHERE po.id = $1 AND po.tenant_id = $2::uuid AND po.deleted_at IS NULL
        "#),
    )
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(order)) => ApiResponse::success(order, "获取采购订单成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string())),
        Err(e) => {
            tracing::error!("获取采购订单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取采购订单失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/scm/purchase-orders/{id}",
    request_body = UpdatePurchaseOrderRequest,
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "update_order OK")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn update_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdatePurchaseOrderRequest>,
) -> ApiResponse<PurchaseOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-order:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let request_data = serde_json::to_value(&req).ok();

    let existing = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("scm", "SELECT id, po_no AS order_number, supplier_id, order_date, expected_date AS delivery_date, total_amount, status, remarks, created_at, updated_at, contract_id, (SELECT pc.contract_no FROM scm.purchase_contracts pc WHERE pc.id = purchase_orders.contract_id) AS contract_no FROM scm.purchase_orders WHERE deleted_at IS NULL AND id = $1"),
    )
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(o)) => o,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询采购订单失败", e)),
    };

    let supplier_id = req.supplier_id.or(existing.supplier_id);
    let delivery_date = req.delivery_date.or(existing.delivery_date);
    let total_amount = req.total_amount.or(existing.total_amount);
    let status = match req.status.as_deref() {
        None | Some("") => match PurchaseOrderStatus::from_db_str(&existing.status) {
            Some(status) => status,
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "采购订单存量状态非法".to_string(),
                ))
            }
        },
        Some(raw) => match PurchaseOrderStatus::from_db_str(raw) {
            Some(status) => status,
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的采购订单状态".to_string(),
                ))
            }
        },
    };
    let remarks = req.remarks.or(existing.remarks);
    let now = Utc::now();

    if let Some(contract_id) = req.contract_id {
        // T153：改挂合同时同样要过状态 / 到期 / 额度三道闸，且不把本单自身算进已用额度
        let order_amount = total_amount.and_then(|v| v.to_f64()).unwrap_or(0.0);
        match super::contract_orderability::ensure_contract_orderable(
            &mut *txn,
            &state.db,
            tenant_bind,
            contract_id,
            order_amount,
            Some(id),
        )
        .await
        {
            Ok((_, contract_supplier)) => {
                let effective_supplier = req.supplier_id.or(existing.supplier_id);
                if let (Some(cs), Some(sid)) = (
                    contract_supplier.filter(|v| !v.trim().is_empty()),
                    effective_supplier,
                ) {
                    if cs.trim() != sid.to_string() {
                        return ApiResponse::from(TopemsError::ValidationFailed(
                            "所选合同的签约供应商与订单供应商不一致".to_string(),
                        ));
                    }
                }
            }
            Err(e) => return ApiResponse::from(e),
        }
    }

    let result = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("scm", r#"
        UPDATE scm.purchase_orders SET
            supplier_id = $2, expected_date = $3, total_amount = $4, status = $5, remarks = $6, updated_at = $7,
            contract_id = COALESCE($9::uuid, contract_id)
        WHERE id = $1 AND tenant_id = $8::uuid
        RETURNING id, po_no AS order_number, supplier_id, order_date, expected_date AS delivery_date, total_amount, status, remarks, created_at, updated_at, contract_id,
                  (SELECT pc.contract_no FROM scm.purchase_contracts pc WHERE pc.id = purchase_orders.contract_id) AS contract_no
        "#),
    )
    .bind(id)
    .bind(supplier_id)
    .bind(delivery_date)
    .bind(total_amount)
    .bind(status.as_db_str())
    .bind(&remarks)
    .bind(now)
    .bind(tenant_bind)
    .bind(req.contract_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(order) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success(order.clone(), "采购订单更新成功"),
                "success",
                None,
            )
        }
        Err(e) => {
            tracing::error!("更新采购订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("采购订单更新失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(order) = &result {
        serde_json::to_value(order).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "update".to_string(),
        "purchase_order".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:purchase-order:admin"])),
    path = "/scm/purchase-orders/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "delete_order OK")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn delete_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-order:admin") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let result = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_orders SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2::uuid"
    ))
    .bind(id)
    .bind(tenant_bind)
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success("".to_string(), "采购订单删除成功"),
                "success",
                None,
            )
        }
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string())),
            "error",
            Some("采购订单不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除采购订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("采购订单删除失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(r) = &result {
        Some(serde_json::json!({ "rows_affected": r.rows_affected() }))
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "delete".to_string(),
        "purchase_order".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct ApprovalRequest {
    pub approver_id: Option<Uuid>,
    pub approver_name: Option<String>,
    pub remarks: Option<String>,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:admin"])),
    path = "/scm/purchase-orders/{id}/approve",
    request_body = ApprovalRequest,
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "approve_order OK")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn approve_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<PurchaseOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-order:admin") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let existing = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("scm", "SELECT id, po_no AS order_number, supplier_id, order_date, expected_date AS delivery_date, total_amount, status, remarks, created_at, updated_at, contract_id, (SELECT pc.contract_no FROM scm.purchase_contracts pc WHERE pc.id = purchase_orders.contract_id) AS contract_no FROM scm.purchase_orders WHERE deleted_at IS NULL AND id = $1"),
    )
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(o)) => o,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询采购订单失败", e)),
    };

    let current_status = match PurchaseOrderStatus::from_db_str(&existing.status) {
        Some(status) => status,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "采购订单存量状态非法".to_string(),
            ))
        }
    };
    if current_status != PurchaseOrderStatus::Pending {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "采购订单当前状态为{}，无法审批",
            existing.status
        )));
    }

    let approver_name = req.approver_name.clone().or(Some(claims.username.clone()));
    let new_remarks = match (existing.remarks.clone(), req.remarks.clone()) {
        (Some(old), Some(new)) => Some(format!(
            "{} | 审批通过 ({}): {}",
            old,
            approver_name.clone().unwrap_or_default(),
            new
        )),
        (Some(old), None) => Some(format!(
            "{} | 审批通过 ({})",
            old,
            approver_name.clone().unwrap_or_default()
        )),
        (None, Some(new)) => Some(format!(
            "审批通过 ({}): {}",
            approver_name.clone().unwrap_or_default(),
            new
        )),
        (None, None) => Some(format!("审批通过 ({})", approver_name.unwrap_or_default())),
    };

    let now = Utc::now();

    let result = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("scm", r#"
        UPDATE scm.purchase_orders SET
            status = $2, remarks = $3, updated_at = $4
        WHERE id = $1 AND status = $5 AND deleted_at IS NULL
          AND tenant_id = $6::uuid
        RETURNING id, po_no AS order_number, supplier_id, order_date, expected_date AS delivery_date, total_amount, status, remarks, created_at, updated_at, contract_id,
                  (SELECT pc.contract_no FROM scm.purchase_contracts pc WHERE pc.id = purchase_orders.contract_id) AS contract_no
        "#),
    )
    .bind(id)
    .bind(PurchaseOrderStatus::Approved.as_db_str())
    .bind(&new_remarks)
    .bind(now)
    .bind(PurchaseOrderStatus::Pending.as_db_str())
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    let event_tenant_id: Option<Uuid> =
        sqlx::query_scalar("SELECT NULLIF(current_setting('app.tenant_id', true), '')::uuid")
            .fetch_optional(&mut **txn)
            .await
            .ok()
            .flatten();

    let (response, status_str, error_msg) = match &result {
        Ok(order) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            if let Some(ref publisher) = state.event_publisher {
                let publisher = publisher.clone();
                let order_id = order.id;
                let order_no = order.order_number.clone();
                let supplier_id = order.supplier_id;
                let total_amount = order.total_amount;
                let approver_name_val = req.approver_name.clone().or(Some(claims.username.clone()));
                let now_val = Utc::now();
                let tenant_id = event_tenant_id;
                let company_id = topems_shared_auth::company_context::current_company_id();
                tokio::spawn(async move {
                    let payload = PurchaseOrderApprovedPayload {
                        order_id,
                        order_no,
                        supplier_id,
                        supplier_name: None,
                        total_amount,
                        payable_amount: None,
                        approved_by: approver_name_val,
                        approved_at: Some(now_val),
                        company_id,
                        tenant_id,
                    };
                    let et = EventType::PurchaseOrderApproved;
                    match publisher.publish_event(et, &payload).await {
                        Ok(_) => tracing::info!(
                            "[scm] PurchaseOrderApproved 事件发布成功 - order_id={}",
                            order_id
                        ),
                        Err(e) => {
                            tracing::warn!(
                                "[scm] PurchaseOrderApproved 事件发布失败: {}，入重试队列",
                                e
                            );
                            commit_retry::push_retry_typed("scm", et, &payload).await;
                        }
                    }
                });
            }

            (
                ApiResponse::success(order.clone(), "采购订单审批通过"),
                "success",
                None,
            )
        }
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::conflict("采购订单当前状态不允许审批"),
            "conflict",
            Some("状态冲突：仅 pending 可审批".to_string()),
        ),
        Err(e) => {
            tracing::error!("审批采购订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("审批采购订单失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(order) = &result {
        serde_json::to_value(order).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "approve".to_string(),
        "purchase_order".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:admin"])),
    path = "/scm/purchase-orders/{id}/reject",
    request_body = ApprovalRequest,
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "reject_order OK")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn reject_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<PurchaseOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:purchase-order:admin") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let existing = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("scm", "SELECT id, po_no AS order_number, supplier_id, order_date, expected_date AS delivery_date, total_amount, status, remarks, created_at, updated_at, contract_id, (SELECT pc.contract_no FROM scm.purchase_contracts pc WHERE pc.id = purchase_orders.contract_id) AS contract_no FROM scm.purchase_orders WHERE deleted_at IS NULL AND id = $1"),
    )
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(o)) => o,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询采购订单失败", e)),
    };

    let current_status = match PurchaseOrderStatus::from_db_str(&existing.status) {
        Some(status) => status,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "采购订单存量状态非法".to_string(),
            ))
        }
    };
    if current_status != PurchaseOrderStatus::Pending {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "采购订单当前状态为{}，无法驳回",
            existing.status
        )));
    }

    let approver_name = req.approver_name.clone().or(Some(claims.username.clone()));
    let reject_reason = req.remarks.clone().unwrap_or_default();
    let new_remarks = match existing.remarks.clone() {
        Some(old) => Some(format!(
            "{} | 审批驳回 ({}): {}",
            old,
            approver_name.clone().unwrap_or_default(),
            reject_reason
        )),
        None => Some(format!(
            "审批驳回 ({}): {}",
            approver_name.unwrap_or_default(),
            reject_reason
        )),
    };

    let now = Utc::now();

    let result = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("scm", r#"
        UPDATE scm.purchase_orders SET
            status = $2, remarks = $3, updated_at = $4
        WHERE id = $1 AND status = $5 AND deleted_at IS NULL
          AND tenant_id = $6::uuid
        RETURNING id, po_no AS order_number, supplier_id, order_date, expected_date AS delivery_date, total_amount, status, remarks, created_at, updated_at, contract_id,
                  (SELECT pc.contract_no FROM scm.purchase_contracts pc WHERE pc.id = purchase_orders.contract_id) AS contract_no
        "#),
    )
    .bind(id)
    .bind(PurchaseOrderStatus::Rejected.as_db_str())
    .bind(&new_remarks)
    .bind(now)
    .bind(PurchaseOrderStatus::Pending.as_db_str())
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(order) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success(order.clone(), "采购订单已驳回"),
                "success",
                None,
            )
        }
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::conflict("采购订单当前状态不允许驳回"),
            "conflict",
            Some("状态冲突：仅 pending 可驳回".to_string()),
        ),
        Err(e) => {
            tracing::error!("驳回采购订单失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("驳回采购订单失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(order) = &result {
        serde_json::to_value(order).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "reject".to_string(),
        "purchase_order".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

/// 采购订单状态流转通用逻辑（confirm/cancel/close 共用）
async fn transition_order(
    state: State<ApiState>,
    claims: Extension<Claims>,
    id: Uuid,
    headers: HeaderMap,
    txn_arc: RlsTxnCell,
    req: Json<ApprovalRequest>,
    allowed_states: &[PurchaseOrderStatus],
    target_status: PurchaseOrderStatus,
    success_msg: &'static str,
    audit_action: &'static str,
) -> ApiResponse<PurchaseOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };

    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let existing = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("scm", "SELECT id, po_no AS order_number, supplier_id, order_date, expected_date AS delivery_date, total_amount, status, remarks, created_at, updated_at, contract_id, (SELECT pc.contract_no FROM scm.purchase_contracts pc WHERE pc.id = purchase_orders.contract_id) AS contract_no FROM scm.purchase_orders WHERE deleted_at IS NULL AND id = $1"),
    )
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(o)) => o,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询采购订单失败", e)),
    };

    let current_status = match PurchaseOrderStatus::from_db_str(&existing.status) {
        Some(status) => status,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "采购订单存量状态非法".to_string(),
            ))
        }
    };
    if !allowed_states.contains(&current_status) {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "采购订单当前状态为{}，无法{}",
            existing.status, success_msg
        )));
    }

    let operator_name = req.approver_name.clone().or(Some(claims.username.clone()));
    let reason = req.remarks.clone().unwrap_or_default();
    let new_remarks = match existing.remarks.clone() {
        Some(old) => Some(format!(
            "{} | {} ({}): {}",
            old,
            success_msg,
            operator_name.clone().unwrap_or_default(),
            reason
        )),
        None => Some(format!(
            "{} ({}): {}",
            success_msg,
            operator_name.unwrap_or_default(),
            reason
        )),
    };

    let now = Utc::now();

    let result = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("scm", r#"
        UPDATE scm.purchase_orders SET
            status = $2, remarks = $3, updated_at = $4
        WHERE id = $1 AND tenant_id = $5::uuid
        RETURNING id, po_no AS order_number, supplier_id, order_date, expected_date AS delivery_date, total_amount, status, remarks, created_at, updated_at, contract_id,
                  (SELECT pc.contract_no FROM scm.purchase_contracts pc WHERE pc.id = purchase_orders.contract_id) AS contract_no
        "#),
    )
    .bind(id)
    .bind(target_status.as_db_str())
    .bind(&new_remarks)
    .bind(now)
    .bind(tenant_bind)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(order) => (
            ApiResponse::success(order.clone(), &format!("采购订单已{}", success_msg)),
            "success",
            None,
        ),
        Err(e) => {
            tracing::error!("{}采购订单失败: {}", success_msg, e);
            (
                ApiResponse::from(TopemsError::Internal(format!(
                    "{}采购订单失败",
                    success_msg
                ))),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let request_data = serde_json::to_value(&*req).ok();
    let response_data = if let Ok(order) = &result {
        serde_json::to_value(order).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        audit_action.to_string(),
        "purchase_order".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:approve"])),
    path = "/scm/purchase-orders/{id}/confirm",
    request_body = ApprovalRequest,
    responses(
        (status = 200, description = "confirm_order OK")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn confirm_order(
    state: State<ApiState>,
    claims: Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    txn_arc: Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<PurchaseOrder> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:approve") {
        return e.0;
    }

    // T62：金额达到「需审批阈值」的待审批订单不允许直接确认。
    if let Some(reason) =
        super::settings_policy::confirm_block_reason(&txn_arc.0, &state.db, &claims, id).await
    {
        return ApiResponse::from(TopemsError::ValidationFailed(reason));
    }

    transition_order(
        state,
        claims,
        id,
        headers,
        txn_arc.0,
        Json(req),
        &[PurchaseOrderStatus::Pending, PurchaseOrderStatus::Approved],
        PurchaseOrderStatus::Confirmed,
        "确认",
        "confirm",
    )
    .await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:approve"])),
    path = "/scm/purchase-orders/{id}/cancel",
    request_body = ApprovalRequest,
    responses(
        (status = 200, description = "cancel_order OK")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn cancel_order(
    state: State<ApiState>,
    claims: Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    txn_arc: Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<PurchaseOrder> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:approve") {
        return e.0;
    }
    transition_order(
        state,
        claims,
        id,
        headers,
        txn_arc.0,
        Json(req),
        &[PurchaseOrderStatus::Pending, PurchaseOrderStatus::Approved],
        PurchaseOrderStatus::Cancelled,
        "取消",
        "cancel",
    )
    .await
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:approve"])),
    path = "/scm/purchase-orders/{id}/close",
    request_body = ApprovalRequest,
    responses(
        (status = 200, description = "close_order OK")
    ),
    tag = "SCM/purchase-order"
)]
pub async fn close_order(
    state: State<ApiState>,
    claims: Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    txn_arc: Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<PurchaseOrder> {
    if let Err(e) = check_scm_code(&claims, "scm:purchase-order:approve") {
        return e.0;
    }
    transition_order(
        state,
        claims,
        id,
        headers,
        txn_arc.0,
        Json(req),
        &[
            PurchaseOrderStatus::Confirmed,
            PurchaseOrderStatus::Approved,
        ],
        PurchaseOrderStatus::Closed,
        "关闭",
        "close",
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_request_defaults_to_all_none_via_serde() {
        let req: ApprovalRequest = serde_json::from_str("{}").expect("deserialize empty");
        assert!(req.approver_id.is_none());
        assert!(req.approver_name.is_none());
        assert!(req.remarks.is_none());
    }

    #[test]
    fn approval_request_roundtrip_preserves_all_fields() {
        let approver_id = Uuid::new_v4();
        let req = ApprovalRequest {
            approver_id: Some(approver_id),
            approver_name: Some("张三".to_string()),
            remarks: Some("同意".to_string()),
        };
        let json = serde_json::to_string(&req).expect("serialize");
        let back: ApprovalRequest = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.approver_id, req.approver_id);
        assert_eq!(back.approver_name, req.approver_name);
        assert_eq!(back.remarks, req.remarks);
    }

    #[test]
    fn approval_request_partial_population_remarks_only() {
        let json = r#"{"remarks": "待复核"}"#;
        let req: ApprovalRequest = serde_json::from_str(json).expect("deserialize");
        assert!(req.approver_id.is_none());
        assert!(req.approver_name.is_none());
        assert_eq!(req.remarks.as_deref(), Some("待复核"));
    }

    #[test]
    fn approval_request_ignores_unknown_fields() {
        let json = r#"{"approver_name": "李四", "extra": "ignored"}"#;
        let req: ApprovalRequest = serde_json::from_str(json).expect("deserialize");
        assert_eq!(req.approver_name.as_deref(), Some("李四"));
    }

    #[test]
    fn approval_request_clone_is_equal_to_original() {
        let req = ApprovalRequest {
            approver_id: Some(Uuid::new_v4()),
            approver_name: Some("王五".to_string()),
            remarks: None,
        };
        let cloned = req.clone();
        assert_eq!(cloned.approver_id, req.approver_id);
        assert_eq!(cloned.approver_name, req.approver_name);
        assert_eq!(cloned.remarks, req.remarks);
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _router = create_routes();
    }
}
