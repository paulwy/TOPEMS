use axum::{
    extract::{Extension, Path, Query, State},
    routing::*,
    Json, Router,
};
use chrono::Utc;
use rust_decimal::prelude::FromPrimitive;
use rust_decimal::Decimal;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::ApiState;
use crate::models::material::{
    CreatePurchaseOrderRequest, PurchaseOrder, UpdatePurchaseOrderRequest,
};
use crate::modules::material_calc::{
    calculate_purchase_order_amounts, calculate_purchase_order_amounts_from_total,
};
use crate::modules::purchase_order_status::PurchaseOrderStatus;
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::{PaginatedResponse, PaginationParams};
use topems_shared_core::{response::ApiResponse, TopemsError};
use topems_shared_event::event::{PurchaseOrderApprovedPayload, PurchaseOrderCreatedPayload};

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/purchase-orders",
            get(list_purchase_orders).post(create_purchase_order),
        )
        .route(
            "/purchase-orders/{id}",
            get(get_purchase_order)
                .put(update_purchase_order)
                .delete(delete_purchase_order),
        )
        .route("/purchase-orders/{id}/approve", put(approve_purchase_order))
        .route("/purchase-orders/{id}/cancel", put(cancel_purchase_order))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/purchase-orders",
    responses(
        (status = 200, description = "list_purchase_orders OK")
    ),
    tag = "ERP/purchase-order"
)]
pub async fn list_purchase_orders(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PaginationParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<PurchaseOrder>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::FinanceRead).await {
        return e.0;
    }

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter = match params.status.as_deref() {
        None => None,
        Some(raw) => match PurchaseOrderStatus::from_db_str(raw) {
            Some(v) => Some(v.as_db_str().to_string()),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(format!(
                    "invalid purchase order status \"{}\", allowed: {}",
                    raw,
                    PurchaseOrderStatus::DB_VALUES.join("/")
                )))
            }
        },
    };

    let purchase_orders_result = if search_pattern.is_some() || status_filter.is_some() {
        let search = search_pattern.unwrap_or_default();
        let status = status_filter.clone();

        sqlx::query_as::<_, PurchaseOrder>(
            only_own_schema_query!("erp", r#"SELECT id, order_no, supplier_id, supplier_name, order_date, delivery_date, total_amount, tax_amount, discount_amount, payable_amount, status, remark, created_at, updated_at
               FROM erp.purchase_orders
               WHERE deleted_at IS NULL
                 AND status IN ('pending','approved','cancelled')
                 AND (order_no ILIKE $1 OR supplier_name ILIKE $1)
                 AND ($2 = '' OR status = $2)
               ORDER BY created_at DESC LIMIT $3 OFFSET $4"#)
        )
        .bind(search)
        .bind(status.unwrap_or_default())
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut **txn)
        .await
    } else {
        sqlx::query_as::<_, PurchaseOrder>(
            only_own_schema_query!("erp", "SELECT id, order_no, supplier_id, supplier_name, order_date, delivery_date, total_amount, tax_amount, discount_amount, payable_amount, status, remark, created_at, updated_at FROM erp.purchase_orders WHERE deleted_at IS NULL AND status IN ('pending','approved','cancelled') ORDER BY created_at DESC LIMIT $1 OFFSET $2")
        )
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut **txn)
        .await
    };

    let purchase_orders = match purchase_orders_result {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("查询采购订单失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询采购订单失败".to_string()));
        }
    };

    let total = match sqlx::query_scalar::<_, i64>(
        only_own_schema_query!("erp", r#"SELECT COUNT(*) FROM erp.purchase_orders WHERE deleted_at IS NULL AND status IN ('pending','approved','cancelled') AND (order_no ILIKE $1 OR supplier_name ILIKE $1) AND ($2 = '' OR status = $2)"#)
    )
    .bind(params.search.as_deref().map(|s| format!("%{}%", s)).unwrap_or_else(|| "%%".to_string()))
    .bind(status_filter.as_deref().unwrap_or(""))
    .fetch_one(&mut **txn)
    .await
    {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("查询采购订单总数失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询采购订单总数失败".to_string()));
        }
    };

    ApiResponse::success(
        PaginatedResponse::new(purchase_orders, total, page, page_size),
        "获取采购订单列表成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/purchase-orders/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "get_purchase_order OK")
    ),
    tag = "ERP/purchase-order"
)]
pub async fn get_purchase_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PurchaseOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::FinanceRead).await {
        return e.0;
    }

    let purchase_order = match sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("erp", "SELECT id, order_no, supplier_id, supplier_name, order_date, delivery_date, total_amount, tax_amount, discount_amount, payable_amount, status, remark, created_at, updated_at FROM erp.purchase_orders WHERE deleted_at IS NULL AND status IN ('pending','approved','cancelled') AND id = $1")
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(o)) => o,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("查询采购订单失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询采购订单失败".to_string()));
        }
    };

    ApiResponse::success(purchase_order, "获取采购订单成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/erp/purchase-orders",
    request_body = CreatePurchaseOrderRequest,
    responses(
        (status = 200, description = "create_purchase_order OK")
    ),
    tag = "ERP/purchase-order"
)]
pub async fn create_purchase_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreatePurchaseOrderRequest>,
) -> ApiResponse<PurchaseOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::FinanceWrite).await {
        return e.0;
    }

    // W13：创建主单必须写请求公司上下文；缺失即拒绝（fail-closed），不静默置空。
    let company_id = match super::order_company::require_order_company(
        "采购订单",
        claims.tenant_id.as_deref(),
        &claims.sub,
    ) {
        Ok(id) => id,
        Err(e) => return ApiResponse::from(e),
    };

    // 供应商必须存在于当前租户：查不到就拒绝，不再静默写入空名称
    let supplier_name = match sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "erp",
        "SELECT name FROM erp.suppliers WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(req.supplier_id)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(Some(name)) => name,
        Ok(None) => return ApiResponse::from(TopemsError::Validation("供应商不存在".to_string())),
        Err(e) => {
            tracing::error!("查询供应商失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询供应商失败".to_string()));
        }
    };

    let order_no = format!(
        "PO-{}-{}",
        chrono::Local::now().format("%Y%m%d"),
        Uuid::new_v4().to_string().split('-').next().unwrap_or("0")
    );

    // 明细非空时按明细计算；仅录订单金额时按总额计算（同一套税率/折扣口径）
    let amounts = if req.items.is_empty() {
        calculate_purchase_order_amounts_from_total(
            req.total_amount,
            req.tax_rate,
            req.discount_rate,
        )
    } else {
        calculate_purchase_order_amounts(&req.items, req.tax_rate, req.discount_rate)
    };
    let total_amount = amounts.total_amount;
    let tax_amount = amounts.tax_amount;
    let discount_amount = amounts.discount_amount;
    let payable_amount = amounts.payable_amount;

    let result = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("erp", r#"INSERT INTO erp.purchase_orders (order_no, supplier_id, supplier_name, order_date, delivery_date, 
            total_amount, tax_amount, discount_amount, payable_amount, status, remark, tenant_id, company_id)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, NULLIF(current_setting('app.tenant_id', true), '')::UUID, $12)
            RETURNING id, order_no, supplier_id, supplier_name, order_date, delivery_date, 
                      total_amount, tax_amount, discount_amount, payable_amount, status, remark, created_at, updated_at"#)
    )
    .bind(order_no)
    .bind(req.supplier_id)
    .bind(supplier_name)
    .bind(req.order_date)
    .bind(req.delivery_date)
    .bind(total_amount)
    .bind(tax_amount)
    .bind(discount_amount)
    .bind(payable_amount)
    .bind(PurchaseOrderStatus::DEFAULT.as_db_str())
    .bind(req.remark)
    .bind(company_id)
    .fetch_one(&mut **txn)
    .await;

    let purchase_order = match result {
        Ok(o) => o,
        Err(e) => {
            tracing::error!("创建采购订单失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建采购订单失败".to_string()));
        }
    };

    // tenant_id 必须在请求事务内读取：commit 后走裸池没有 app.tenant_id，RLS fail-closed 会读空。
    let db = state.db.clone();
    let mut scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
        }
    };
    let tenant_id: Option<Uuid> =
        sqlx::query_scalar("SELECT tenant_id FROM erp.purchase_orders WHERE id = $1")
            .bind(purchase_order.id)
            .fetch_optional(&mut scope)
            .await
            .ok()
            .flatten();
    drop(scope);

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
        }
    }
    // D6：commit 成功后发布 PurchaseOrderCreated；失败入重试队列。
    if let Some(ref publisher) = state.event_publisher {
        let payload = PurchaseOrderCreatedPayload {
            order_id: purchase_order.id,
            order_no: purchase_order.order_no.clone(),
            supplier_id: Some(purchase_order.supplier_id),
            supplier_name: Some(purchase_order.supplier_name.clone()),
            total_amount: Some(
                Decimal::from_f64(purchase_order.total_amount).unwrap_or(Decimal::ZERO),
            ),
            payable_amount: Some(
                Decimal::from_f64(purchase_order.payable_amount).unwrap_or(Decimal::ZERO),
            ),
            created_by: Some(claims.sub.clone()),
            tenant_id,
        };
        match publisher
            .publish_purchase_order_created(payload.clone())
            .await
        {
            Ok(_) => tracing::info!(
                "[erp] 发布 PurchaseOrderCreated 事件成功 - order_id={}",
                purchase_order.id
            ),
            Err(e) => {
                tracing::warn!("[erp] 发布 PurchaseOrderCreated 失败: {}，入重试队列", e);
                crate::modules::searchable_projection::push_retry_typed(
                    topems_shared_event::event::EventType::PurchaseOrderCreated,
                    &payload,
                )
                .await;
            }
        }
    }
    crate::modules::searchable_projection::emit_after_commit(
        &state.system_pool,
        &state.event_publisher,
        "purchase_order",
        purchase_order.id,
    )
    .await;
    ApiResponse::success(purchase_order, "创建采购订单成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/erp/purchase-orders/{id}",
    request_body = UpdatePurchaseOrderRequest,
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "update_purchase_order OK")
    ),
    tag = "ERP/purchase-order"
)]
pub async fn update_purchase_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdatePurchaseOrderRequest>,
) -> ApiResponse<PurchaseOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::FinanceWrite).await {
        return e.0;
    }

    // 换供应商时以传入 ID 回查名称，保证 supplier_id 与 supplier_name 始终一致
    let supplier_name = match req.supplier_id {
        Some(supplier_id) => match sqlx::query_scalar::<_, String>(only_own_schema_query!(
            "erp",
            "SELECT name FROM erp.suppliers WHERE id = $1 AND deleted_at IS NULL"
        ))
        .bind(supplier_id)
        .fetch_optional(&mut **txn)
        .await
        {
            Ok(Some(name)) => Some(name),
            Ok(None) => {
                return ApiResponse::from(TopemsError::Validation("供应商不存在".to_string()))
            }
            Err(e) => {
                tracing::error!("查询供应商失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("查询供应商失败".to_string()));
            }
        },
        None => req.supplier_name,
    };

    let result = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("erp", r#"UPDATE erp.purchase_orders SET supplier_id = COALESCE($1, supplier_id),
            supplier_name = COALESCE($2, supplier_name),
            delivery_date = COALESCE($3, delivery_date),
            remark = COALESCE($4, remark),
            updated_at = $5
            WHERE id = $6 AND status IN ('pending','approved','cancelled')
            RETURNING id, order_no, supplier_id, supplier_name, order_date, delivery_date, 
                      total_amount, tax_amount, discount_amount, payable_amount, status, remark, created_at, updated_at"#)
    )
    .bind(req.supplier_id)
    .bind(supplier_name)
    .bind(req.delivery_date)
    .bind(req.remark)
    .bind(Utc::now())
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let purchase_order = match result {
        Ok(Some(o)) => o,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购订单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("更新采购订单失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("更新采购订单失败".to_string()));
        }
    };

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
        }
    }
    crate::modules::searchable_projection::emit_after_commit(
        &state.system_pool,
        &state.event_publisher,
        "purchase_order",
        purchase_order.id,
    )
    .await;
    ApiResponse::success(purchase_order, "更新采购订单成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:delete"])),
    path = "/erp/purchase-orders/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "delete_purchase_order OK")
    ),
    tag = "ERP/purchase-order"
)]
pub async fn delete_purchase_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::FinanceWrite).await {
        return e.0;
    }

    let result = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.purchase_orders SET deleted_at = NOW() WHERE id = $1"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(_r) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
                }
            }
            crate::modules::searchable_projection::emit_after_commit(
                &state.system_pool,
                &state.event_publisher,
                "purchase_order",
                id,
            )
            .await;
            ApiResponse::success("".to_string(), "删除采购订单成功")
        }
        Err(e) => {
            tracing::error!("删除采购订单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除采购订单失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/erp/purchase-orders/{id}/approve",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "approve_purchase_order OK")
    ),
    tag = "ERP/purchase-order"
)]
pub async fn approve_purchase_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PurchaseOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::FinanceWrite).await {
        return e.0;
    }

    let result = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("erp", r#"UPDATE erp.purchase_orders SET status = $3, updated_at = $1
            WHERE id = $2 AND status = $4
            RETURNING id, order_no, supplier_id, supplier_name, order_date, delivery_date, 
                      total_amount, tax_amount, discount_amount, payable_amount, status, remark, created_at, updated_at"#)
    )
    .bind(Utc::now())
    .bind(id)
    .bind(PurchaseOrderStatus::Approved.as_db_str())
    .bind(&[PurchaseOrderStatus::Pending.as_db_str()][..])
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(order)) => {
            let tenant_id: Option<Uuid> = sqlx::query_scalar(
                "SELECT NULLIF(current_setting('app.tenant_id', true), '')::uuid",
            )
            .fetch_optional(&mut **txn)
            .await
            .ok()
            .flatten();
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
                }
            }
            crate::modules::searchable_projection::emit_after_commit(
                &state.system_pool,
                &state.event_publisher,
                "purchase_order",
                order.id,
            )
            .await;
            if let Some(ref publisher) = state.event_publisher {
                let payload = PurchaseOrderApprovedPayload {
                    order_id: order.id,
                    order_no: order.order_no.clone(),
                    supplier_id: Some(order.supplier_id),
                    supplier_name: Some(order.supplier_name.clone()),
                    total_amount: Some(
                        Decimal::from_f64(order.total_amount).unwrap_or(Decimal::ZERO),
                    ),
                    payable_amount: Some(
                        Decimal::from_f64(order.payable_amount).unwrap_or(Decimal::ZERO),
                    ),
                    approved_by: Some(claims.sub.clone()),
                    approved_at: Some(Utc::now()),
                    company_id: topems_shared_auth::company_context::current_company_id(),
                    tenant_id,
                };
                match publisher
                    .publish_purchase_order_approved(payload.clone())
                    .await
                {
                    Ok(_) => tracing::info!(
                        "[erp] 发布 PurchaseOrderApproved 事件成功 - order_id={}",
                        order.id
                    ),
                    Err(e) => {
                        tracing::warn!("[erp] 发布 PurchaseOrderApproved 失败: {}，入重试队列", e);
                        crate::modules::searchable_projection::push_retry_typed(
                            topems_shared_event::event::EventType::PurchaseOrderApproved,
                            &payload,
                        )
                        .await;
                    }
                }
            }
            ApiResponse::success(order, "采购订单审批成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound(
            "采购订单不存在或状态不是待审批".to_string(),
        )),
        Err(e) => {
            tracing::error!("审批采购订单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("审批采购订单失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/erp/purchase-orders/{id}/cancel",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses(
        (status = 200, description = "cancel_purchase_order OK")
    ),
    tag = "ERP/purchase-order"
)]
pub async fn cancel_purchase_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PurchaseOrder> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::FinanceWrite).await {
        return e.0;
    }

    let result = sqlx::query_as::<_, PurchaseOrder>(
        only_own_schema_query!("erp", r#"UPDATE erp.purchase_orders SET status = $3, updated_at = $1
            WHERE id = $2 AND status = ANY($4)
            RETURNING id, order_no, supplier_id, supplier_name, order_date, delivery_date, 
                      total_amount, tax_amount, discount_amount, payable_amount, status, remark, created_at, updated_at"#)
    )
    .bind(Utc::now())
    .bind(id)
    .bind(PurchaseOrderStatus::Cancelled.as_db_str())
    .bind(&[
        PurchaseOrderStatus::Pending.as_db_str(),
        PurchaseOrderStatus::Approved.as_db_str(),
    ][..])
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(r)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
                }
            }
            crate::modules::searchable_projection::emit_after_commit(
                &state.system_pool,
                &state.event_publisher,
                "purchase_order",
                r.id,
            )
            .await;
            ApiResponse::success(r, "采购订单已取消")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound(
            "采购订单不存在或状态不可取消".to_string(),
        )),
        Err(e) => {
            tracing::error!("取消采购订单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("取消采购订单失败".to_string()))
        }
    }
}
