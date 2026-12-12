use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::*,
    Json, Router,
};
use chrono::Utc;
use serde::Deserialize;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::office_supply_status::OfficeSupplyStatus;
use super::ApiState;
use crate::models::{CreateOfficeSupplyRequest, OfficeSupply, UpdateOfficeSupplyRequest};
use crate::modules::audit::{log_audit_event, AuditEventParams};
use crate::utils::validate_required_field;
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::PaginatedResponse;
use topems_shared_core::{response::ApiResponse, TopemsError};

#[derive(Debug, Deserialize)]
pub struct SupplyQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub category: Option<String>,
}

/// 办公用品响应归一：未知历史值回落默认态
fn normalize_supply(mut supply: OfficeSupply) -> OfficeSupply {
    supply.status = OfficeSupplyStatus::normalize(&supply.status).to_string();
    supply
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/office-supplies", get(list_supplies).post(create_supply))
        .route(
            "/office-supplies/{id}",
            get(get_supply).put(update_supply).delete(delete_supply),
        )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/office-supplies",
    responses(
        (status = 200, description = "list_supplies OK")
    ),
    tag = "ERP/office-supplies"
)]
pub async fn list_supplies(
    State(_state): State<ApiState>,
    Query(params): Query<SupplyQueryParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<OfficeSupply>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter: Option<String> =
        match OfficeSupplyStatus::parse_filter(params.status.as_deref()) {
            Ok(Some(status)) => Some(status.as_db_str().to_string()),
            Ok(None) => None,
            Err(_) => {
                return ApiResponse::error(
                    400,
                    "status 取值非法，允许 in_stock/low_stock/out_of_stock/discontinued",
                )
            }
        };
    let category_filter = params.category.clone();

    let result = sqlx::query_as::<_, OfficeSupply>(only_own_schema_query!(
        "erp",
        r#"
        SELECT id, name, category, quantity, unit, price, location, status, created_at, updated_at
        FROM erp.office_supplies
        WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR name ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::text IS NULL OR category = $3)
        ORDER BY created_at DESC
        LIMIT $4 OFFSET $5
        "#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(&category_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(supplies) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "erp",
                r#"
                SELECT COUNT(*) FROM erp.office_supplies
                WHERE deleted_at IS NULL AND ($1::text IS NULL OR name ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND ($3::text IS NULL OR category = $3)
                "#
            ))
            .bind(&search_pattern)
            .bind(&status_filter)
            .bind(&category_filter)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                PaginatedResponse::new(
                    supplies
                        .into_iter()
                        .map(normalize_supply)
                        .collect::<Vec<_>>(),
                    total,
                    page,
                    page_size,
                ),
                "获取办公用品列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取办公用品列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取办公用品列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:master-data:write"])),
    path = "/erp/office-supplies",
    request_body = CreateOfficeSupplyRequest,
    responses(
        (status = 200, description = "create_supply OK")
    ),
    tag = "ERP/office-supplies"
)]
pub async fn create_supply(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateOfficeSupplyRequest>,
) -> ApiResponse<OfficeSupply> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = validate_required_field("用品名称", &req.name) {
        return ApiResponse::from(TopemsError::ValidationFailed(e.to_string()));
    }

    let id = Uuid::new_v4();
    let now = Utc::now();

    let result = sqlx::query_as::<_, OfficeSupply>(
        only_own_schema_query!("erp", r#"
        INSERT INTO erp.office_supplies (id, name, category, quantity, unit, price, location, status, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        RETURNING id, name, category, quantity, unit, price, location, status, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(&req.name)
    .bind(&req.category)
    .bind(req.quantity)
    .bind(&req.unit)
    .bind(req.price)
    .bind(&req.location)
    .bind(OfficeSupplyStatus::DEFAULT.as_db_str())
    .bind(now)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(supply) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success(normalize_supply(supply.clone()), "办公用品创建成功"),
                "success".to_string(),
                None,
            )
        }
        Err(e) => {
            tracing::error!("创建办公用品失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("办公用品创建失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };

    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(supply) = &result {
        serde_json::to_value(supply).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "create".to_string(),
            entity_type: "office_supply".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: request_data,
            response_details: response_data,
            status,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/erp/office-supplies/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "get_supply OK")
    ),
    tag = "ERP/office-supplies"
)]
pub async fn get_supply(
    State(_state): State<ApiState>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<OfficeSupply> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let result = sqlx::query_as::<_, OfficeSupply>(only_own_schema_query!(
        "erp",
        r#"
        SELECT id, name, category, quantity, unit, price, location, status, created_at, updated_at
        FROM erp.office_supplies WHERE id = $1
        "#
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(supply)) => ApiResponse::success(normalize_supply(supply), "获取办公用品成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("办公用品不存在".to_string())),
        Err(e) => {
            tracing::error!("获取办公用品失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取办公用品失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:update"])),
    path = "/erp/office-supplies/{id}",
    request_body = UpdateOfficeSupplyRequest,
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "update_supply OK")
    ),
    tag = "ERP/office-supplies"
)]
pub async fn update_supply(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<UpdateOfficeSupplyRequest>,
) -> ApiResponse<OfficeSupply> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let existing = sqlx::query_as::<_, OfficeSupply>(
        only_own_schema_query!("erp", "SELECT id, name, category, quantity, unit, price, location, status, created_at, updated_at FROM erp.office_supplies WHERE deleted_at IS NULL AND id = $1"),
    )
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(s)) => s,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("办公用品不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询办公用品失败: {}", e)),
    };

    let request_data = serde_json::to_value(&req).ok();

    let name = req.name.unwrap_or(existing.name);
    let category = req.category.or(existing.category);
    let quantity = req.quantity.or(Some(existing.quantity));
    let unit = req.unit.or(existing.unit);
    let price = req.price.or(existing.price);
    let location = req.location.or(existing.location);
    let status: String = match req.status.as_deref() {
        None => existing.status,
        Some(raw) => match OfficeSupplyStatus::from_db_str(raw) {
            Some(status) => status.as_db_str().to_string(),
            None => {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "status 取值非法，允许 in_stock/low_stock/out_of_stock/discontinued"
                        .to_string(),
                ))
            }
        },
    };
    let now = Utc::now();

    let result = sqlx::query_as::<_, OfficeSupply>(
        only_own_schema_query!("erp", r#"
        UPDATE erp.office_supplies SET
            name = $2, category = $3, quantity = $4, unit = $5, price = $6, location = $7, status = $8, updated_at = $9
        WHERE id = $1
        RETURNING id, name, category, quantity, unit, price, location, status, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(&name)
    .bind(&category)
    .bind(quantity)
    .bind(&unit)
    .bind(price)
    .bind(&location)
    .bind(&status)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(supply) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success(normalize_supply(supply.clone()), "办公用品更新成功"),
                "success".to_string(),
                None,
            )
        }
        Err(e) => {
            tracing::error!("更新办公用品失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("办公用品更新失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(supply) = &result {
        serde_json::to_value(supply).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "update".to_string(),
            entity_type: "office_supply".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: request_data,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:delete"])),
    path = "/erp/office-supplies/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "delete_supply OK")
    ),
    tag = "ERP/office-supplies"
)]
pub async fn delete_supply(
    State(state): State<ApiState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    let result = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.office_supplies SET deleted_at = NOW() WHERE id = $1"
    ))
    .bind(id)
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
                ApiResponse::success("".to_string(), "办公用品删除成功"),
                "success".to_string(),
                None,
            )
        }
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("办公用品不存在".to_string())),
            "error".to_string(),
            Some("办公用品不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除办公用品失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("办公用品删除失败".to_string())),
                "error".to_string(),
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
        AuditEventParams {
            action: "delete".to_string(),
            entity_type: "office_supply".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id,
            user_id: None,
            user_name: None,
            request_details: None,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn test_supply_query_params_deserialize() {
        let query = "page=1&page_size=20&search=pen&status=active&category=stationery";
        let params: SupplyQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.page, Some(1));
        assert_eq!(params.page_size, Some(20));
        assert_eq!(params.search.as_deref(), Some("pen"));
        assert_eq!(params.status.as_deref(), Some("active"));
        assert_eq!(params.category.as_deref(), Some("stationery"));
    }

    #[test]
    fn test_supply_query_params_default() {
        let query = "";
        let params: SupplyQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
        assert!(params.search.is_none());
        assert!(params.status.is_none());
        assert!(params.category.is_none());
    }
}
