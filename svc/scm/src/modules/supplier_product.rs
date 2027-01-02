use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::get,
    Json, Router,
};
use chrono::Utc;
use rust_decimal::Decimal;
use serde::Deserialize;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::ApiState;
use crate::models::supplier_product::{
    CreateSupplierProductRequest, SupplierProduct, UpdateSupplierProductRequest,
};
use crate::shared::permission::{check_scm_code, require_tenant_bind};
use topems_shared_auth::auth::Claims;
use topems_shared_core::locale::Locale;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

#[derive(Debug, Deserialize)]
pub struct SupplierProductQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub supplier_id: Option<Uuid>,
    pub status: Option<String>,
    /// 模糊搜索：产品编号 / 物料编码 / 名称 / 供应商名称
    pub search: Option<String>,
}

const STATUS_ALLOWED: [&str; 3] = ["active", "inactive", "archived"];

fn normalize_optional(value: Option<&String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn validate_numbers(
    unit_price: Option<Decimal>,
    min_order_qty: Option<i32>,
    lead_time_days: Option<i32>,
    priority: Option<i32>,
) -> Result<(), TopemsError> {
    if matches!(unit_price, Some(p) if p.is_sign_negative() && p != Decimal::ZERO) {
        return Err(TopemsError::ValidationFailed("单价不能为负数".to_string()));
    }
    if matches!(min_order_qty, Some(q) if q < 0) {
        return Err(TopemsError::ValidationFailed(
            "最小订购量不能为负数".to_string(),
        ));
    }
    if matches!(lead_time_days, Some(d) if d < 0) {
        return Err(TopemsError::ValidationFailed(
            "交货周期不能为负数".to_string(),
        ));
    }
    if matches!(priority, Some(p) if p < 0) {
        return Err(TopemsError::ValidationFailed(
            "优先级不能为负数".to_string(),
        ));
    }
    Ok(())
}

fn validate_status(status: &str) -> Result<(), TopemsError> {
    if STATUS_ALLOWED.contains(&status) {
        Ok(())
    } else {
        Err(TopemsError::ValidationFailed(
            "无效的状态，仅支持 active / inactive / archived".to_string(),
        ))
    }
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/supplier-materials",
            get(list_supplier_products).post(create_supplier_product),
        )
        .route(
            "/supplier-materials/{id}",
            get(get_supplier_product)
                .put(update_supplier_product)
                .delete(delete_supplier_product),
        )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier-product:read"])),
    path = "/supplier-materials",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "SCM/supplier_product"
)]
pub async fn list_supplier_products(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Query(params): Query<SupplierProductQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:supplier-product:read") {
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

    let status_filter = match params.status.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => {
            if !STATUS_ALLOWED.contains(&raw) {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的状态，仅支持 active / inactive / archived".to_string(),
                ));
            }
            Some(raw.to_string())
        }
    };
    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let locale = Locale::from_headers(&headers).as_sql();

    let result = sqlx::query_as::<_, SupplierProduct>(only_own_schema_query!(
        "scm",
        r#"
        SELECT sp.id, sp.product_no, sp.supplier_id, sp.name, sp.description, sp.category,
               sp.unit, sp.unit_price, sp.currency, sp.min_order_qty, sp.lead_time_days,
               sp.priority, sp.status, sp.specifications, sp.material_code,
               sp.created_at, sp.updated_at,
               s.supplier_no,
               CASE WHEN $6 = 'en' THEN COALESCE(s.name_en, s.name) ELSE s.name END AS supplier_name
        FROM scm.supplier_products sp
        LEFT JOIN scm.suppliers s ON s.id = sp.supplier_id AND s.deleted_at IS NULL
        WHERE ($1::uuid IS NULL OR sp.supplier_id = $1)
          AND ($2::text IS NULL OR sp.status = $2)
          AND ($5::text IS NULL OR sp.product_no ILIKE $5 OR sp.material_code ILIKE $5
               OR sp.name ILIKE $5 OR s.name ILIKE $5 OR s.supplier_no ILIKE $5)
          AND sp.tenant_id = $7::uuid
          AND sp.deleted_at IS NULL
        ORDER BY sp.priority, sp.created_at DESC
        LIMIT $3 OFFSET $4
        "#
    ))
    .bind(params.supplier_id)
    .bind(status_filter.clone())
    .bind(page_size)
    .bind(offset)
    .bind(&search_pattern)
    .bind(locale)
    .bind(tenant_bind)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "scm",
                r#"
                SELECT COUNT(*)
                FROM scm.supplier_products sp
                LEFT JOIN scm.suppliers s ON s.id = sp.supplier_id AND s.deleted_at IS NULL
                WHERE sp.deleted_at IS NULL
                  AND ($1::uuid IS NULL OR sp.supplier_id = $1)
                  AND ($2::text IS NULL OR sp.status = $2)
                  AND ($4::text IS NULL OR sp.product_no ILIKE $4 OR sp.material_code ILIKE $4
                       OR sp.name ILIKE $4 OR s.name ILIKE $4 OR s.supplier_no ILIKE $4)
                  AND sp.tenant_id = $3::uuid
                "#
            ))
            .bind(params.supplier_id)
            .bind(status_filter)
            .bind(tenant_bind)
            .bind(&search_pattern)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);
            ApiResponse::success(
                serde_json::json!({
                    "items": &items,
                    "products": &items,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取供应商物料列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取供应商物料列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取供应商物料列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:supplier-product:write"])),
    request_body = CreateSupplierProductRequest,
    path = "/supplier-materials",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request")
    ),
    tag = "SCM/supplier_product"
)]
pub async fn create_supplier_product(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateSupplierProductRequest>,
) -> ApiResponse<SupplierProduct> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:supplier-product:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    if req.name.trim().is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed("名称不能为空".to_string()));
    }
    if let Err(e) = validate_numbers(
        req.unit_price,
        req.min_order_qty,
        req.lead_time_days,
        req.priority,
    ) {
        return ApiResponse::from(e);
    }
    let status = normalize_optional(req.status.as_ref()).unwrap_or_else(|| "active".to_string());
    if let Err(e) = validate_status(&status) {
        return ApiResponse::from(e);
    }

    let supplier_exists = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.suppliers WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(req.supplier_id)
    .fetch_one(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "供应商存在性校验失败，拒绝新增供应关系");
            return ApiResponse::from(TopemsError::internal(
                "供应商存在性校验失败，拒绝新增供应关系",
                e,
            ));
        }
    };
    if supplier_exists == 0 {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "供应商不存在或已删除".to_string(),
        ));
    }

    let material_code = normalize_optional(req.material_code.as_ref());

    // 同一供应商 + 同一物料只保留一条供应关系，否则 MRP 选供应商会有歧义
    if let Some(code) = material_code.as_deref() {
        let dup = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "scm",
            r#"
            SELECT COUNT(*) FROM scm.supplier_products
            WHERE supplier_id = $1 AND material_code = $2
              AND deleted_at IS NULL AND tenant_id = $3::uuid
            "#
        ))
        .bind(req.supplier_id)
        .bind(code)
        .bind(tenant_bind)
        .fetch_one(&mut **txn)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error = %e, "供应商物料重复校验失败，拒绝新增供应关系");
                return ApiResponse::from(TopemsError::internal(
                    "供应商物料重复校验失败，拒绝新增供应关系",
                    e,
                ));
            }
        };
        if dup > 0 {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "该供应商已维护此物料，请直接编辑已有记录".to_string(),
            ));
        }
    }

    let product_no = match normalize_optional(req.product_no.as_ref()) {
        Some(no) => no,
        None => format!("SP-{}", &Uuid::new_v4().to_string().replace('-', "")[..8]),
    };

    let id = Uuid::new_v4();
    let now = Utc::now();
    let user_id = Uuid::parse_str(&claims.sub).ok();

    let result = sqlx::query_as::<_, SupplierProduct>(only_own_schema_query!(
        "scm",
        r#"
        INSERT INTO scm.supplier_products (
            id, tenant_id, product_no, supplier_id, name, description, category, unit,
            unit_price, currency, min_order_qty, lead_time_days, priority, status,
            specifications, material_code, created_by, created_at, updated_at
        ) VALUES (
            $1, $2, $3, $4, $5, $6, $7, $8,
            $9, COALESCE($10, 'CNY'), $11, $12, COALESCE($13, 1), $14,
            $15, $16, $17, $18, $18
        )
        RETURNING id, product_no, supplier_id, name, description, category, unit,
                  unit_price, currency, min_order_qty, lead_time_days,
                  priority, status, specifications, material_code, created_at, updated_at,
                  NULL::text AS supplier_no,
                  (SELECT name FROM scm.suppliers WHERE id = $4 AND deleted_at IS NULL) AS supplier_name
        "#
    ))
    .bind(id)
    .bind(tenant_bind)
    .bind(&product_no)
    .bind(req.supplier_id)
    .bind(req.name.trim())
    .bind(&req.description)
    .bind(&req.category)
    .bind(&req.unit)
    .bind(req.unit_price)
    .bind(&req.currency)
    .bind(req.min_order_qty)
    .bind(req.lead_time_days)
    .bind(req.priority)
    .bind(&status)
    .bind(&req.specifications)
    .bind(&material_code)
    .bind(user_id)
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
            ApiResponse::success(product, "供应商物料创建成功")
        }
        Err(e) => {
            if let Some(db_err) = e.as_database_error() {
                if db_err.is_unique_violation() {
                    return ApiResponse::from(TopemsError::ValidationFailed(
                        "产品编号已存在，请换一个编号".to_string(),
                    ));
                }
            }
            tracing::error!("创建供应商物料失败: {}", e);
            ApiResponse::from(TopemsError::Internal("创建供应商物料失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:supplier-product:read"])),
    path = "/supplier-materials/{id}",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "Not found")
    ),
    tag = "SCM/supplier_product"
)]
pub async fn get_supplier_product(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<SupplierProduct> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:supplier-product:read") {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let result = sqlx::query_as::<_, SupplierProduct>(only_own_schema_query!(
        "scm",
        r#"
        SELECT sp.id, sp.product_no, sp.supplier_id, sp.name, sp.description, sp.category,
               sp.unit, sp.unit_price, sp.currency, sp.min_order_qty, sp.lead_time_days,
               sp.priority, sp.status, sp.specifications, sp.material_code,
               sp.created_at, sp.updated_at,
               s.supplier_no, s.name AS supplier_name
        FROM scm.supplier_products sp
        LEFT JOIN scm.suppliers s ON s.id = sp.supplier_id AND s.deleted_at IS NULL
        WHERE sp.id = $1 AND sp.deleted_at IS NULL
        "#
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(product)) => ApiResponse::success(product, "获取供应商物料成功"),
        Ok(None) => ApiResponse::from(TopemsError::NotFound("供应商物料不存在".to_string())),
        Err(e) => {
            tracing::error!("获取供应商物料失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取供应商物料失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:supplier-product:write"])),
    request_body = UpdateSupplierProductRequest,
    path = "/supplier-materials/{id}",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "Not found")
    ),
    tag = "SCM/supplier_product"
)]
pub async fn update_supplier_product(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateSupplierProductRequest>,
) -> ApiResponse<SupplierProduct> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:supplier-product:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_bind = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let current = sqlx::query_as::<_, (Option<Uuid>, Option<String>)>(only_own_schema_query!(
        "scm",
        "SELECT supplier_id, material_code FROM scm.supplier_products WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;
    let (cur_supplier, cur_material) = match current {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::NotFound("供应商物料不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("查询供应商物料失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询供应商物料失败".to_string()));
        }
    };

    if let Some(name) = req.name.as_deref() {
        if name.trim().is_empty() {
            return ApiResponse::from(TopemsError::ValidationFailed("名称不能为空".to_string()));
        }
    }
    if let Err(e) = validate_numbers(
        req.unit_price,
        req.min_order_qty,
        req.lead_time_days,
        req.priority,
    ) {
        return ApiResponse::from(e);
    }
    if let Some(status) = req.status.as_deref() {
        if let Err(e) = validate_status(status) {
            return ApiResponse::from(e);
        }
    }

    if let Some(supplier_id) = req.supplier_id {
        let exists = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "scm",
            "SELECT COUNT(*) FROM scm.suppliers WHERE id = $1 AND deleted_at IS NULL"
        ))
        .bind(supplier_id)
        .fetch_one(&mut **txn)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error = %e, "供应商存在性校验失败，拒绝更新供应关系");
                return ApiResponse::from(TopemsError::internal(
                    "供应商存在性校验失败，拒绝更新供应关系",
                    e,
                ));
            }
        };
        if exists == 0 {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "供应商不存在或已删除".to_string(),
            ));
        }
    }

    let supplier_for_check = req.supplier_id.or(cur_supplier);
    let material_for_check = req
        .material_code
        .as_ref()
        .map(|s| normalize_optional(Some(s)))
        .unwrap_or(cur_material);
    if let (Some(supplier_id), Some(code)) = (supplier_for_check, material_for_check.as_deref()) {
        let dup = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "scm",
            r#"
            SELECT COUNT(*) FROM scm.supplier_products
            WHERE supplier_id = $1 AND material_code = $2 AND id <> $3
              AND deleted_at IS NULL AND tenant_id = $4::uuid
            "#
        ))
        .bind(supplier_id)
        .bind(code)
        .bind(id)
        .bind(tenant_bind)
        .fetch_one(&mut **txn)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error = %e, "供应商物料重复校验失败，拒绝更新供应关系");
                return ApiResponse::from(TopemsError::internal(
                    "供应商物料重复校验失败，拒绝更新供应关系",
                    e,
                ));
            }
        };
        if dup > 0 {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "该供应商已维护此物料，请直接编辑已有记录".to_string(),
            ));
        }
    }

    let result = sqlx::query_as::<_, SupplierProduct>(only_own_schema_query!(
        "scm",
        r#"
        UPDATE scm.supplier_products sp SET
            product_no = COALESCE($2, product_no),
            supplier_id = COALESCE($3, supplier_id),
            name = COALESCE($4, name),
            material_code = COALESCE($5, material_code),
            description = COALESCE($6, description),
            category = COALESCE($7, category),
            unit = COALESCE($8, unit),
            unit_price = COALESCE($9, unit_price),
            currency = COALESCE($10, currency),
            min_order_qty = COALESCE($11, min_order_qty),
            lead_time_days = COALESCE($12, lead_time_days),
            priority = COALESCE($13, priority),
            status = COALESCE($14, status),
            specifications = COALESCE($15, specifications),
            updated_at = $16
        WHERE sp.id = $1 AND sp.deleted_at IS NULL
        RETURNING sp.id, sp.product_no, sp.supplier_id, sp.name, sp.description, sp.category,
                  sp.unit, sp.unit_price, sp.currency, sp.min_order_qty, sp.lead_time_days,
                  sp.priority, sp.status, sp.specifications, sp.material_code,
                  sp.created_at, sp.updated_at,
                  (SELECT supplier_no FROM scm.suppliers WHERE id = sp.supplier_id) AS supplier_no,
                  (SELECT name FROM scm.suppliers WHERE id = sp.supplier_id AND deleted_at IS NULL) AS supplier_name
        "#
    ))
    .bind(id)
    .bind(normalize_optional(req.product_no.as_ref()))
    .bind(req.supplier_id)
    .bind(req.name.as_deref().map(str::trim))
    .bind(normalize_optional(req.material_code.as_ref()))
    .bind(&req.description)
    .bind(&req.category)
    .bind(&req.unit)
    .bind(req.unit_price)
    .bind(&req.currency)
    .bind(req.min_order_qty)
    .bind(req.lead_time_days)
    .bind(req.priority)
    .bind(&req.status)
    .bind(&req.specifications)
    .bind(Utc::now())
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(product)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(product, "供应商物料更新成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::NotFound("供应商物料不存在".to_string())),
        Err(e) => {
            if let Some(db_err) = e.as_database_error() {
                if db_err.is_unique_violation() {
                    return ApiResponse::from(TopemsError::ValidationFailed(
                        "产品编号已存在，请换一个编号".to_string(),
                    ));
                }
            }
            tracing::error!("更新供应商物料失败: {}", e);
            ApiResponse::from(TopemsError::Internal("更新供应商物料失败".to_string()))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:supplier-product:write"])),
    path = "/supplier-materials/{id}",
    params(("id" = String, Path, description = "id")),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 404, description = "Not found")
    ),
    tag = "SCM/supplier_product"
)]
pub async fn delete_supplier_product(
    State(_state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_scm_code(&claims, "scm:supplier-product:write") {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.supplier_products SET deleted_at = $2 WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(Utc::now())
    .execute(&mut **txn)
    .await;

    match result {
        Ok(done) if done.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("rls commit failed: {}", e);
                    return ApiResponse::server_error("提交事务失败");
                }
            }
            ApiResponse::success(serde_json::json!({ "id": id }), "供应商物料已删除")
        }
        Ok(_) => ApiResponse::from(TopemsError::NotFound("供应商物料不存在".to_string())),
        Err(e) => {
            tracing::error!("删除供应商物料失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除供应商物料失败".to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn dec(raw: &str) -> Decimal {
        Decimal::from_str(raw).expect("测试字面量应能解析")
    }

    #[test]
    fn unit_price_rejects_negative_but_allows_zero() {
        let err = validate_numbers(Some(dec("-0.01")), Some(1), Some(1), Some(1));
        assert!(err.is_err(), "负单价必须拒绝");
        assert!(validate_numbers(Some(dec("0")), Some(1), Some(1), Some(1)).is_ok());
        assert!(validate_numbers(Some(dec("12.34")), None, None, None).is_ok());
        assert!(validate_numbers(None, None, None, None).is_ok());
        // Decimal 没有 -0 与 NaN，负零按 0 放行
        assert!(validate_numbers(Some(Decimal::ZERO), None, None, None).is_ok());
    }

    #[test]
    fn other_numbers_reject_negative() {
        assert!(validate_numbers(None, Some(-1), None, None).is_err());
        assert!(validate_numbers(None, None, Some(-1), None).is_err());
        assert!(validate_numbers(None, None, None, Some(-1)).is_err());
    }

    #[test]
    fn status_vocabulary() {
        assert!(validate_status("active").is_ok());
        assert!(validate_status("archived").is_ok());
        assert!(validate_status("deleted").is_err());
    }
}
