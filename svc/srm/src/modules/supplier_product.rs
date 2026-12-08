use axum::{
    extract::{Extension, Path, Query, State},
    routing::get,
    Json, Router,
};
use chrono::Utc;
use serde::Deserialize;
use std::sync::Arc;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::Result;
use topems_shared_db::scope::Db;
use uuid::Uuid;

use crate::models::{CreateSupplierProductRequest, SupplierProduct, UpdateSupplierProductRequest};
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;

#[derive(Debug, Deserialize)]
pub struct ProductQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub supplier_id: Option<String>,
    pub category: Option<String>,
}

pub struct AppState {
    pub db: Db,
}

pub async fn create_routes(db: Db) -> Result<Router> {
    let state = Arc::new(AppState { db });

    let app = Router::new()
        .route(
            "/supplier-products",
            get(list_products).post(create_product),
        )
        .route(
            "/supplier-products/{id}",
            get(get_product).put(update_product).delete(delete_product),
        )
        .with_state(state);

    Ok(app)
}

// ==================== 码值定义 ====================

/// 供应商产品分类码值（与前端 srm.supplier_product.category 选项一一对应）
pub const SUPPLIER_PRODUCT_CATEGORY_CODES: [&str; 8] = [
    "raw",
    "component",
    "equipment_part",
    "chemical",
    "electronics",
    "packaging",
    "service",
    "other",
];

/// 供应商产品状态码值
pub const SUPPLIER_PRODUCT_STATUS_CODES: [&str; 3] = ["active", "inactive", "pending"];

/// 结算币种码值
pub const SUPPLIER_PRODUCT_CURRENCY_CODES: [&str; 4] = ["CNY", "USD", "EUR", "HKD"];

pub fn supplier_product_category_hint() -> String {
    SUPPLIER_PRODUCT_CATEGORY_CODES.join("/")
}

fn normalize_category(raw: Option<&str>) -> std::result::Result<Option<String>, String> {
    let Some(value) = raw else { return Ok(None) };
    let v = value.trim();
    if v.is_empty() {
        return Ok(None);
    }
    if SUPPLIER_PRODUCT_CATEGORY_CODES.contains(&v) {
        Ok(Some(v.to_string()))
    } else {
        Err(format!(
            "无效的产品分类 \"{}\", 允许: {}",
            v,
            supplier_product_category_hint()
        ))
    }
}

fn normalize_status(raw: Option<&str>, fallback: &str) -> std::result::Result<String, String> {
    let v = raw.map(|s| s.trim()).unwrap_or("");
    let v = if v.is_empty() { fallback } else { v };
    if SUPPLIER_PRODUCT_STATUS_CODES.contains(&v) {
        Ok(v.to_string())
    } else {
        Err(format!(
            "无效的产品状态 \"{}\", 允许: {}",
            v,
            SUPPLIER_PRODUCT_STATUS_CODES.join("/")
        ))
    }
}

fn normalize_currency(raw: Option<&str>, fallback: &str) -> std::result::Result<String, String> {
    let v = raw.map(|s| s.trim().to_uppercase()).unwrap_or_default();
    let v = if v.is_empty() {
        fallback.to_string()
    } else {
        v
    };
    if SUPPLIER_PRODUCT_CURRENCY_CODES.contains(&v.as_str()) {
        Ok(v)
    } else {
        Err(format!(
            "无效的币种 \"{}\", 允许: {}",
            v,
            SUPPLIER_PRODUCT_CURRENCY_CODES.join("/")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_codes_accept_known_and_reject_chinese() {
        assert_eq!(
            normalize_category(Some("raw")).unwrap(),
            Some("raw".to_string())
        );
        assert_eq!(normalize_category(Some(" ")).unwrap(), None);
        assert!(normalize_category(Some("原材料")).is_err());
    }

    #[test]
    fn status_and_currency_default_and_validate() {
        assert_eq!(normalize_status(Some(""), "active").unwrap(), "active");
        assert_eq!(
            normalize_status(Some("pending"), "active").unwrap(),
            "pending"
        );
        assert!(normalize_status(Some("在售"), "active").is_err());
        assert_eq!(normalize_currency(None, "CNY").unwrap(), "CNY");
        assert_eq!(normalize_currency(Some("usd"), "CNY").unwrap(), "USD");
        assert!(normalize_currency(Some("人民币"), "CNY").is_err());
    }
}

// ==================== Product Handlers ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["srm:supplier_product:read"])),
    path = "/supplier-products",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier_product"
)]
pub async fn list_products(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ProductQueryParams>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter = params.status.clone();
    let supplier_id_filter = params
        .supplier_id
        .clone()
        .and_then(|s| Uuid::parse_str(&s).ok());
    let category_filter = params.category.clone();

    let result = sqlx::query_as::<_, SupplierProduct>(
        only_own_schema_query!("srm", r#"
        SELECT id, tenant_id, product_no, supplier_id, name, description, category, unit, unit_price::float8 AS unit_price, currency, min_order_qty, lead_time_days, status, specifications, created_by, created_at, updated_at,
          (SELECT s.name FROM srm.suppliers s WHERE s.id = supplier_id) AS supplier_name
        FROM srm.supplier_products
          WHERE ($1::text IS NULL OR name ILIKE $1 OR product_no ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::uuid IS NULL OR supplier_id = $3)
          AND ($4::text IS NULL OR category = $4)
        ORDER BY created_at DESC
        LIMIT $5 OFFSET $6
        "#, "srm"),
    )
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(supplier_id_filter)
    .bind(&category_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(products) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "srm",
                r#"
                SELECT COUNT(*) FROM srm.supplier_products
                WHERE deleted_at IS NULL
                  AND ($1::text IS NULL OR name ILIKE $1 OR product_no ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND ($3::uuid IS NULL OR supplier_id = $3)
                  AND ($4::text IS NULL OR category = $4)
                "#,
                "srm"
            ))
            .bind(&search_pattern)
            .bind(&status_filter)
            .bind(supplier_id_filter)
            .bind(&category_filter)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "products": products,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取供应商产品列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取供应商产品列表失败: {}", e);
            ApiResponse::<serde_json::Value>::server_error("获取供应商产品列表失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["srm:supplier_product:write"])),
    path = "/supplier-products",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier_product"
)]
pub async fn create_product(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateSupplierProductRequest>,
) -> ApiResponse<SupplierProduct> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    if req.product_no.is_empty() || req.name.is_empty() {
        return ApiResponse::<SupplierProduct>::bad_request("产品编号和名称不能为空");
    }

    let supplier_id = match Uuid::parse_str(&req.supplier_id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return ApiResponse::<SupplierProduct>::bad_request("供应商ID格式错误");
        }
    };

    let supplier_exists = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "srm",
        "SELECT COUNT(*) FROM srm.suppliers WHERE id = $1 AND status != 'deleted'",
        "srm"
    ))
    .bind(supplier_id)
    .fetch_one(&mut **txn)
    .await;

    if supplier_exists.unwrap_or(0) == 0 {
        return ApiResponse::<SupplierProduct>::bad_request("供应商不存在或已删除");
    }

    let existing = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "srm",
        "SELECT COUNT(*) FROM srm.supplier_products WHERE deleted_at IS NULL AND product_no = $1",
        "srm"
    ))
    .bind(&req.product_no)
    .fetch_one(&mut **txn)
    .await;

    if existing.unwrap_or(0) > 0 {
        return ApiResponse::<SupplierProduct>::bad_request("产品编号已存在");
    }

    if let Some(price) = req.unit_price {
        if price < 0.0 {
            return ApiResponse::<SupplierProduct>::bad_request("单价不能为负数");
        }
    }

    if let Some(min_qty) = req.min_order_qty {
        if min_qty < 0 {
            return ApiResponse::<SupplierProduct>::bad_request("最小订购量不能为负数");
        }
    }

    if let Some(lead_time) = req.lead_time_days {
        if lead_time < 0 {
            return ApiResponse::<SupplierProduct>::bad_request("交货周期不能为负数");
        }
    }

    let category = match normalize_category(req.category.as_deref()) {
        Ok(v) => v,
        Err(hint) => return ApiResponse::<SupplierProduct>::bad_request(&hint),
    };
    let status = match normalize_status(Some(&req.status), "active") {
        Ok(v) => v,
        Err(hint) => return ApiResponse::<SupplierProduct>::bad_request(&hint),
    };
    let currency = match normalize_currency(Some(&req.currency), "CNY") {
        Ok(v) => v,
        Err(hint) => return ApiResponse::<SupplierProduct>::bad_request(&hint),
    };

    let id = Uuid::new_v4();
    let now = Utc::now();
    let user_id = Uuid::parse_str(&claims.sub).ok();

    let result = sqlx::query_as::<_, SupplierProduct>(
        only_own_schema_query!("srm", r#"
        INSERT INTO srm.supplier_products (id, tenant_id, product_no, supplier_id, name, description, category, unit, unit_price, currency, min_order_qty, lead_time_days, status, specifications, created_by, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, ($9::float8)::numeric(10,2), $10, $11, $12, $13, $14, $15, $16, $17)
        RETURNING id, tenant_id, product_no, supplier_id, name, description, category, unit, unit_price::float8, currency, min_order_qty, lead_time_days, status, specifications, created_by, created_at, updated_at
        "#, "srm"),
    )
    .bind(id)
    .bind(tenant_id)
    .bind(&req.product_no)
    .bind(supplier_id)
    .bind(&req.name)
    .bind(&req.description)
    .bind(&category)
    .bind(&req.unit)
    .bind(req.unit_price)
    .bind(&currency)
    .bind(req.min_order_qty)
    .bind(req.lead_time_days)
    .bind(&status)
    .bind(&req.specifications)
    .bind(user_id)
    .bind(now)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(product) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(product, "供应商产品创建成功")
        }
        Err(e) => {
            tracing::error!("创建供应商产品失败: {}", e);
            ApiResponse::<SupplierProduct>::server_error("供应商产品创建失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["srm:supplier_product:read"])),
    path = "/supplier-products/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier_product"
)]
pub async fn get_product(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<SupplierProduct> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let result = sqlx::query_as::<_, SupplierProduct>(
        only_own_schema_query!("srm", r#"
        SELECT id, tenant_id, product_no, supplier_id, name, description, category, unit, unit_price::float8 AS unit_price, currency, min_order_qty, lead_time_days, status, specifications, created_by, created_at, updated_at,
          (SELECT s.name FROM srm.suppliers s WHERE s.id = supplier_id) AS supplier_name
        FROM srm.supplier_products WHERE id = $1
        "#, "srm"),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(product)) => ApiResponse::success(product, "获取供应商产品成功"),
        Ok(None) => ApiResponse::<SupplierProduct>::not_found("供应商产品不存在"),
        Err(e) => {
            tracing::error!("获取供应商产品失败: {}", e);
            ApiResponse::<SupplierProduct>::server_error("获取供应商产品失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["srm:supplier_product:write"])),
    path = "/supplier-products/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier_product"
)]
pub async fn update_product(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateSupplierProductRequest>,
) -> ApiResponse<SupplierProduct> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let existing = sqlx::query_as::<_, SupplierProduct>(
        only_own_schema_query!("srm", "SELECT id, tenant_id, product_no, supplier_id, name, description, category, unit, unit_price::float8 AS unit_price, currency, min_order_qty, lead_time_days, status, specifications, created_by, created_at, updated_at, (SELECT s.name FROM srm.suppliers s WHERE s.id = supplier_id) AS supplier_name FROM srm.supplier_products WHERE deleted_at IS NULL AND id = $1", "srm"),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(p)) => p,
        Ok(None) => return ApiResponse::<SupplierProduct>::not_found("供应商产品不存在"),
        Err(e) => {
            return ApiResponse::<SupplierProduct>::from(TopemsError::internal(
                "查询供应商产品失败",
                e,
            ))
        }
    };

    let supplier_id = if let Some(supplier_id_str) = &req.supplier_id {
        let supplier_uuid_val = match Uuid::parse_str(supplier_id_str) {
            Ok(uuid) => uuid,
            Err(_) => {
                return ApiResponse::<SupplierProduct>::bad_request("供应商ID格式错误");
            }
        };

        let supplier_exists = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "srm",
            "SELECT COUNT(*) FROM srm.suppliers WHERE id = $1 AND status != 'deleted'",
            "srm"
        ))
        .bind(supplier_uuid_val)
        .fetch_one(&mut **txn)
        .await;

        if supplier_exists.unwrap_or(0) == 0 {
            return ApiResponse::<SupplierProduct>::bad_request("供应商不存在或已删除");
        }

        supplier_uuid_val
    } else {
        existing.supplier_id
    };

    if let Some(price) = req.unit_price {
        if price < 0.0 {
            return ApiResponse::<SupplierProduct>::bad_request("单价不能为负数");
        }
    }

    if let Some(min_qty) = req.min_order_qty {
        if min_qty < 0 {
            return ApiResponse::<SupplierProduct>::bad_request("最小订购量不能为负数");
        }
    }

    if let Some(lead_time) = req.lead_time_days {
        if lead_time < 0 {
            return ApiResponse::<SupplierProduct>::bad_request("交货周期不能为负数");
        }
    }

    if req.category.is_some() {
        if let Err(hint) = normalize_category(req.category.as_deref()) {
            return ApiResponse::<SupplierProduct>::bad_request(&hint);
        }
    }
    if req.status.is_some() {
        if let Err(hint) = normalize_status(req.status.as_deref(), "active") {
            return ApiResponse::<SupplierProduct>::bad_request(&hint);
        }
    }
    if req.currency.is_some() {
        if let Err(hint) = normalize_currency(req.currency.as_deref(), "CNY") {
            return ApiResponse::<SupplierProduct>::bad_request(&hint);
        }
    }

    let product_no = req.product_no.unwrap_or(existing.product_no);
    let name = req.name.unwrap_or(existing.name);
    let description = req.description.or(existing.description);
    let category = req.category.or(existing.category);
    let unit = req.unit.or(existing.unit);
    let unit_price = req.unit_price.or(existing.unit_price);
    let currency = req.currency.unwrap_or(existing.currency);
    let min_order_qty = req.min_order_qty.or(existing.min_order_qty);
    let lead_time_days = req.lead_time_days.or(existing.lead_time_days);
    let status = req.status.unwrap_or(existing.status);
    let specifications = req.specifications.or(existing.specifications);
    let now = Utc::now();

    let result = sqlx::query_as::<_, SupplierProduct>(
        only_own_schema_query!("srm", r#"
        UPDATE srm.supplier_products SET
            product_no = $2, supplier_id = $3, name = $4, description = $5, category = $6, unit = $7, unit_price = ($8::float8)::numeric(10,2), currency = $9, min_order_qty = $10, lead_time_days = $11, status = $12, specifications = $13, updated_at = $14
        WHERE id = $1 AND tenant_id = $15
        RETURNING id, tenant_id, product_no, supplier_id, name, description, category, unit, unit_price::float8, currency, min_order_qty, lead_time_days, status, specifications, created_by, created_at, updated_at
        "#, "srm"),
    )
    .bind(id)
    .bind(product_no)
    .bind(supplier_id)
    .bind(name)
    .bind(description)
    .bind(category)
    .bind(unit)
    .bind(unit_price)
    .bind(currency)
    .bind(min_order_qty)
    .bind(lead_time_days)
    .bind(status)
    .bind(specifications)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(product) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(product, "供应商产品更新成功")
        }
        Err(e) => {
            tracing::error!("更新供应商产品失败: {}", e);
            ApiResponse::<SupplierProduct>::server_error("供应商产品更新失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["srm:supplier_product:write"])),
    path = "/supplier-products/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SRM/supplier_product"
)]
pub async fn delete_product(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    _headers: axum::http::HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::SupplierWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let result = sqlx::query(only_own_schema_query!(
        "srm",
        "UPDATE srm.supplier_products SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2",
        "srm"
    ))
    .bind(id)
    .bind(tenant_id)
    .execute(&mut **txn)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success("".to_string(), "供应商产品删除成功")
        }
        Ok(_) => ApiResponse::<String>::not_found("供应商产品不存在"),
        Err(e) => {
            tracing::error!("删除供应商产品失败: {}", e);
            ApiResponse::<String>::server_error("供应商产品删除失败")
        }
    }
}
