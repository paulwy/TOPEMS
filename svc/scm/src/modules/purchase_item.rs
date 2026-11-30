use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::get,
    Json, Router,
};
use chrono::Utc;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::Deserialize;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::ScopedTxn;
use uuid::Uuid;

use super::ApiState;
use crate::models::purchase_item::{
    CreatePurchaseItemRequest, PurchaseItem, UpdatePurchaseItemRequest,
};
use crate::modules::audit::log_audit_event;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

#[derive(Debug, Deserialize)]
pub struct PurchaseItemQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub order_id: Option<Uuid>,
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/purchase-items", get(list_items).post(create_item))
        .route(
            "/purchase-items/{id}",
            get(get_item).put(update_item).delete(delete_item),
        )
}

/// 只有未完结的采购订单才允许维护明细（含新增、修改、删除）。
fn is_editable_order_status(status: &str) -> bool {
    matches!(status, "draft" | "pending")
}

/// 明细金额 = 数量 × 单价，保留两位小数；未填单价时金额留空。
fn compute_total_price(quantity: Decimal, unit_price: Option<Decimal>) -> Option<Decimal> {
    unit_price.map(|p| (quantity * p).round_dp(2))
}

/// 把明细合计回写到订单 total_amount，保证「采购明细」页与订单明细接口口径一致。
async fn recalc_order_total(
    conn: &mut ScopedTxn<'_>,
    order_id: Uuid,
    tenant_bind: Uuid,
) -> Result<u64, sqlx::Error> {
    let r = sqlx::query(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.purchase_orders po
        SET total_amount = COALESCE((
                SELECT SUM(COALESCE(pi.total_price, pi.amount::numeric, 0))
                FROM scm.purchase_items pi
                WHERE pi.order_id = po.id AND pi.deleted_at IS NULL
            ), 0),
            updated_at = now()
        WHERE po.id = $1 AND po.tenant_id = $2::uuid
        "#
    ))
    .bind(order_id)
    .bind(tenant_bind)
    .execute(&mut *conn)
    .await?;
    Ok(r.rows_affected())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-item:read"])),
    path = "/purchase-items",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-item"
)]
pub async fn list_items(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PurchaseItemQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:purchase-item:read",
        &ModulePermission::PurchaseItemRead,
    ) {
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

    let result = sqlx::query_as::<_, PurchaseItem>(only_own_schema_query!(
        "scm",
        r#"
        SELECT i.id, i.order_id, po.po_no AS purchase_order_no, i.product_code, i.product_name,
               i.specification, i.unit, i.quantity, i.unit_price, i.amount,
               i.created_at, i.updated_at
        FROM scm.purchase_items i
        LEFT JOIN scm.purchase_orders po ON po.id = i.order_id
        WHERE i.deleted_at IS NULL
          AND ($1::text IS NULL OR i.product_name ILIKE $1 OR i.product_code ILIKE $1
               OR i.item_name ILIKE $1 OR i.item_no ILIKE $1 OR po.po_no ILIKE $1)
          AND ($2::uuid IS NULL OR i.order_id = $2)
          AND i.tenant_id = $5::uuid
        ORDER BY i.created_at DESC
        LIMIT $3 OFFSET $4
        "#
    ))
    .bind(&search_pattern)
    .bind(params.order_id)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "scm",
                r#"
                SELECT COUNT(*)
                FROM scm.purchase_items i
                LEFT JOIN scm.purchase_orders po ON po.id = i.order_id
                WHERE i.deleted_at IS NULL
                  AND ($1::text IS NULL OR i.product_name ILIKE $1 OR i.product_code ILIKE $1
                       OR i.item_name ILIKE $1 OR i.item_no ILIKE $1 OR po.po_no ILIKE $1)
                  AND ($2::uuid IS NULL OR i.order_id = $2)
                  AND i.tenant_id = $3::uuid
                "#
            ))
            .bind(&search_pattern)
            .bind(params.order_id)
            .bind(tenant_bind)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取采购明细列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取采购明细列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取采购明细列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-item:write"])),
    path = "/purchase-items",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]

pub async fn create_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreatePurchaseItemRequest>,
) -> ApiResponse<PurchaseItem> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:purchase-item:write",
        &ModulePermission::PurchaseItemWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };

    let request_data = serde_json::to_value(&req).ok();
    let id = Uuid::new_v4();
    let now = Utc::now();

    if !req.quantity.is_finite() || req.quantity <= 0.0 {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "明细数量必须大于 0".to_string(),
        ));
    }
    let quantity = Decimal::try_from(req.quantity).unwrap_or_default();

    // 明细只能挂在未完结的订单下；金额由后端按数量×单价权威计算，不采信前端传值
    let order = sqlx::query_as::<_, (String, String)>(
        only_own_schema_query!(
            "scm",
            "SELECT po_no, status FROM scm.purchase_orders WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
        ),
    )
    .bind(req.order_id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;
    let (order_no, order_status) = match order {
        Ok(Some(v)) => v,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "关联的采购订单不存在".to_string(),
            ))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询采购订单失败", e)),
    };
    if !is_editable_order_status(&order_status) {
        return ApiResponse::from(TopemsError::ValidationFailed(format!(
            "采购订单当前状态为 {order_status}，不允许维护明细"
        )));
    }

    let total_price = compute_total_price(quantity, req.unit_price);
    let amount = total_price.and_then(|d| d.to_f64());

    let result = sqlx::query_as::<_, PurchaseItem>(
        only_own_schema_query!("scm", r#"
        INSERT INTO scm.purchase_items (
            id, order_id, product_code, product_name, specification, unit, quantity, unit_price,
            amount, total_price, item_no, item_name, created_at, updated_at, tenant_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $3, $4, $11, $12, $13)
        RETURNING id, order_id, product_code, product_name, specification, unit, quantity, unit_price, amount, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(req.order_id)
    .bind(&req.product_code)
    .bind(&req.product_name)
    .bind(&req.specification)
    .bind(&req.unit)
    .bind(quantity)
    .bind(req.unit_price)
    .bind(amount)
    .bind(total_price)
    .bind(now)
    .bind(now)
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    // 回填订单号，避免前端只能看到 order_id
    let result = result.map(|mut item| {
        item.purchase_order_no = Some(order_no.clone());
        item
    });

    let (response, status, error_msg) = match &result {
        Ok(item) => {
            if let Err(e) = recalc_order_total(&mut scope, req.order_id, tenant_bind).await {
                tracing::error!("重算采购订单总额失败: {}", e);
                return ApiResponse::from(TopemsError::internal("重算采购订单总额失败", e));
            }
            drop(scope);
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success(item.clone(), "采购明细创建成功"),
                "success",
                None,
            )
        }
        Err(e) => {
            tracing::error!("创建采购明细失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("采购明细创建失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(item) = &result {
        serde_json::to_value(item).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "create".to_string(),
        "purchase_item".to_string(),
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

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:purchase-item:read"])),
    path = "/purchase-items/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/purchase-item"
)]
pub async fn get_item(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PurchaseItem> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:purchase-item:read",
        &ModulePermission::PurchaseItemRead,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let result = sqlx::query_as::<_, PurchaseItem>(only_own_schema_query!(
        "scm",
        r#"
        SELECT i.id, i.order_id, po.po_no AS purchase_order_no, i.product_code, i.product_name,
               i.specification, i.unit, i.quantity, i.unit_price, i.amount,
               i.created_at, i.updated_at
        FROM scm.purchase_items i
        LEFT JOIN scm.purchase_orders po ON po.id = i.order_id
        WHERE i.id = $1 AND i.tenant_id = $2::uuid AND i.deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(item)) => ApiResponse::success(item, "获取采购明细成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("采购明细不存在".to_string())),
        Err(e) => {
            tracing::error!("获取采购明细失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取采购明细失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:purchase-item:write"])),
    path = "/purchase-items/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]

pub async fn update_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdatePurchaseItemRequest>,
) -> ApiResponse<PurchaseItem> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(
        &claims,
        "scm:purchase-item:write",
        &ModulePermission::PurchaseItemWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };

    let request_data = serde_json::to_value(&req).ok();

    let existing = sqlx::query_as::<_, PurchaseItem>(only_own_schema_query!(
        "scm",
        r#"
        SELECT i.id, i.order_id, po.po_no AS purchase_order_no, i.product_code, i.product_name,
               i.specification, i.unit, i.quantity, i.unit_price, i.amount,
               i.created_at, i.updated_at
        FROM scm.purchase_items i
        LEFT JOIN scm.purchase_orders po ON po.id = i.order_id
        WHERE i.id = $1 AND i.tenant_id = $2::uuid AND i.deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;

    let existing = match existing {
        Ok(Some(i)) => i,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购明细不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询采购明细失败", e)),
    };

    let order_no = existing.purchase_order_no.clone();
    let order_status = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT status FROM scm.purchase_orders WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(existing.order_id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;
    match order_status {
        Ok(Some(s)) if !is_editable_order_status(&s) => {
            return ApiResponse::from(TopemsError::ValidationFailed(format!(
                "采购订单当前状态为 {s}，不允许维护明细"
            )))
        }
        Ok(Some(_)) => {}
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "关联的采购订单不存在".to_string(),
            ))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询采购订单失败", e)),
    }

    let product_code = req.product_code.or(existing.product_code);
    let product_name = req.product_name.unwrap_or(existing.product_name);
    let specification = req.specification.or(existing.specification);
    let unit = req.unit.or(existing.unit);
    let quantity = req
        .quantity
        .map(|q| Decimal::try_from(q).unwrap_or_default())
        .unwrap_or(existing.quantity);
    let unit_price = req.unit_price.or(existing.unit_price);
    let total_price = compute_total_price(quantity, unit_price);
    let amount = total_price.and_then(|d| d.to_f64());
    let now = Utc::now();

    let result = sqlx::query_as::<_, PurchaseItem>(
        only_own_schema_query!("scm", r#"
        UPDATE scm.purchase_items SET
            product_code = $2, product_name = $3, specification = $4, unit = $5, quantity = $6,
            unit_price = $7, amount = $8, total_price = $9, item_no = $2, item_name = $3,
            updated_at = $10
        WHERE id = $1 AND tenant_id = $11::uuid AND deleted_at IS NULL
        RETURNING id, order_id, product_code, product_name, specification, unit, quantity, unit_price, amount, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(&product_code)
    .bind(&product_name)
    .bind(&specification)
    .bind(&unit)
    .bind(quantity)
    .bind(unit_price)
    .bind(amount)
    .bind(total_price)
    .bind(now)
    .bind(tenant_bind)
    .fetch_one(&mut scope)
    .await;

    let result = result.map(|mut item| {
        item.purchase_order_no = order_no.clone();
        item
    });

    let (response, status_str, error_msg) = match &result {
        Ok(item) => {
            if let Err(e) = recalc_order_total(&mut scope, item.order_id, tenant_bind).await {
                tracing::error!("重算采购订单总额失败: {}", e);
                return ApiResponse::from(TopemsError::internal("重算采购订单总额失败", e));
            }
            drop(scope);
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success(item.clone(), "采购明细更新成功"),
                "success",
                None,
            )
        }
        Err(e) => {
            tracing::error!("更新采购明细失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("采购明细更新失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(item) = &result {
        serde_json::to_value(item).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        "update".to_string(),
        "purchase_item".to_string(),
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
    security(("BearerAuth" = ["scm:purchase-item:write"])),
    path = "/purchase-items/{id}",
    params(
        ("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM"
)]
pub async fn delete_item(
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
    match check_scm_code(
        &claims,
        "scm:purchase-item:write",
        &ModulePermission::PurchaseItemWrite,
    ) {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };

    // 先定位明细与所属订单：已完结订单的明细不允许再删，删后必须回写订单总额
    let existing = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
        "scm",
        "SELECT order_id FROM scm.purchase_items WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;
    let order_id = match existing {
        Ok(Some(v)) => v,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("采购明细不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询采购明细失败", e)),
    };
    let order_status = sqlx::query_scalar::<_, String>(only_own_schema_query!(
        "scm",
        "SELECT status FROM scm.purchase_orders WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(order_id)
    .bind(tenant_bind)
    .fetch_optional(&mut scope)
    .await;
    match order_status {
        Ok(Some(s)) if !is_editable_order_status(&s) => {
            return ApiResponse::from(TopemsError::ValidationFailed(format!(
                "采购订单当前状态为 {s}，不允许删除明细"
            )))
        }
        Ok(Some(_)) => {}
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "关联的采购订单不存在".to_string(),
            ))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询采购订单失败", e)),
    }

    let now = Utc::now();
    let result = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.purchase_items SET deleted_at = $3, updated_at = $3 WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant_bind)
    .bind(now)
    .execute(&mut scope)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Err(e) = recalc_order_total(&mut scope, order_id, tenant_bind).await {
                tracing::error!("重算采购订单总额失败: {}", e);
                return ApiResponse::from(TopemsError::internal("重算采购订单总额失败", e));
            }
            drop(scope);
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success("".to_string(), "采购明细删除成功"),
                "success",
                None,
            )
        }
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("采购明细不存在".to_string())),
            "error",
            Some("采购明细不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除采购明细失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("采购明细删除失败".to_string())),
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
        "purchase_item".to_string(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn purchase_item_query_params_defaults_via_serde() {
        let q: PurchaseItemQueryParams = serde_json::from_str("{}").expect("deserialize empty");
        assert!(q.page.is_none());
        assert!(q.page_size.is_none());
        assert!(q.search.is_none());
        assert!(q.order_id.is_none());
    }

    #[test]
    fn purchase_item_query_params_roundtrip_preserves_fields() {
        let order_id = Uuid::new_v4();
        let json = serde_json::json!({
            "page": 1,
            "page_size": 20,
            "search": "widget",
            "order_id": order_id,
        });
        let q: PurchaseItemQueryParams = serde_json::from_value(json).expect("deserialize");
        assert_eq!(q.page, Some(1));
        assert_eq!(q.page_size, Some(20));
        assert_eq!(q.search.as_deref(), Some("widget"));
        assert_eq!(q.order_id, Some(order_id));
    }

    #[test]
    fn purchase_item_query_params_partial_population() {
        let json = r#"{"search": "abc"}"#;
        let q: PurchaseItemQueryParams = serde_json::from_str(json).expect("deserialize");
        assert_eq!(q.search.as_deref(), Some("abc"));
        assert!(q.page.is_none());
        assert!(q.order_id.is_none());
    }

    #[test]
    fn purchase_item_query_params_ignores_unknown_fields() {
        let json = r#"{"page": 3, "extra": "ignored"}"#;
        let q: PurchaseItemQueryParams = serde_json::from_str(json).expect("deserialize");
        assert_eq!(q.page, Some(3));
    }

    #[test]
    fn create_routes_returns_router_without_panic() {
        let _router = create_routes();
    }
}
