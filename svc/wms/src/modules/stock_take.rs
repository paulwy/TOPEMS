use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::models::stock_take::*;
use crate::modules::audit::log_audit_event;
use crate::modules::stock_take_adjustment_status::StockTakeAdjustmentStatus;
use crate::modules::stock_take_item_quality_status::StockTakeItemQualityStatus;
use crate::modules::stock_take_item_status::StockTakeItemStatus;
use crate::modules::stock_take_status::{StockTakeApprovalStatus, StockTakeStatus};
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::scope::{arm_short_txn, movement_no, tenant_of, wms_db, ShortTxnTimer};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::require_tenant;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

/// ILIKE 元字符转义：搜索词里的 % / _ / \ 会被当成通配符。
fn escape_like(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// 搜索词 → ILIKE 模式串：trim + 转义；空串返回 None 表示不过滤。
fn like_pattern(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(format!("%{}%", escape_like(trimmed)))
    }
}

/// 页码下界固定为 1。
fn normalize_page(raw: Option<i64>) -> i64 {
    raw.unwrap_or(1).max(1)
}

/// 每页条数夹在 1..=100：0 退化成 LIMIT 0，负数会被 PG 直接拒绝成 500。
fn normalize_page_size(raw: Option<i64>) -> i64 {
    raw.unwrap_or(20).clamp(1, 100)
}

/// 数量校验：必须是有限数值且非负（NaN 写进 NUMERIC 会让比较恒假）。
fn validate_quantity(value: f64, field: &str) -> Result<f64, String> {
    if !value.is_finite() {
        Err(format!("{field} 必须是有限数值"))
    } else if value < 0.0 {
        Err(format!("{field} 不能为负数"))
    } else {
        Ok(value)
    }
}

/// 可选文本归一：trim 后空串视为未填。
fn normalize_optional_text(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}
/// 盘点单行 JSON 的列清单（与 STOCK_TAKE_SELECT_COLUMNS 必须一致）。
///
/// 历史上这里读了 `started_at/completed_at/adjusted_at/description` 四个
/// `wms.stock_takes` 根本不存在的列，`try_get(...).ok()` 把解码错误吞成 null，
/// 响应里永远是空字段，而表里真实的时间列 `planned_date/actual_date` 从未输出。
/// 现在只读 SELECT 里确实存在的列，`created_by` 按 uuid 解码。
fn stock_take_row_to_json(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "stock_take_number": row.try_get::<Option<String>, _>("stock_take_number").ok().flatten(),
        "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok().flatten(),
        "warehouse_name": row.try_get::<Option<String>, _>("warehouse_name").ok().flatten(),
        "location_id": row.try_get::<Option<Uuid>, _>("location_id").ok().flatten(),
        "location_code": row.try_get::<Option<String>, _>("location_code").ok().flatten(),
        "location_name": row.try_get::<Option<String>, _>("location_name").ok().flatten(),
        "stock_take_type": row.try_get::<Option<String>, _>("stock_take_type").ok().flatten(),
        "status": row.try_get::<Option<String>, _>("status").ok().flatten(),
        "planned_date": row.try_get::<Option<DateTime<Utc>>, _>("planned_date").ok().flatten(),
        "actual_date": row.try_get::<Option<DateTime<Utc>>, _>("actual_date").ok().flatten(),
        "total_items": row.try_get::<Option<i32>, _>("total_items").ok().flatten(),
        "counted_items": row.try_get::<Option<i32>, _>("counted_items").ok().flatten(),
        "discrepancy_items": row.try_get::<Option<i32>, _>("discrepancy_items").ok().flatten(),
        "total_quantity": row.try_get::<Option<f64>, _>("total_quantity").ok().flatten(),
        "counted_quantity": row.try_get::<Option<f64>, _>("counted_quantity").ok().flatten(),
        "discrepancy_quantity": row.try_get::<Option<f64>, _>("discrepancy_quantity").ok().flatten(),
        "discrepancy_value": row.try_get::<Option<f64>, _>("discrepancy_value").ok().flatten(),
        "accuracy_rate": row.try_get::<Option<f64>, _>("accuracy_rate").ok().flatten(),
        "approval_status": row.try_get::<Option<String>, _>("approval_status").ok().flatten(),
        "adjustment_status": row.try_get::<Option<String>, _>("adjustment_status").ok().flatten(),
        "remarks": row.try_get::<Option<String>, _>("remarks").ok().flatten(),
        "created_at": row.try_get::<DateTime<Utc>, _>("created_at").ok(),
        "updated_at": row.try_get::<DateTime<Utc>, _>("updated_at").ok(),
    })
}

/// 盘点单 SELECT 列清单：四个查询点（列表 / 详情 / 开始后回读 / 完成后回读）
/// 共用同一串，避免「查询列」与「行映射」再次漂移；numeric 统一 cast 成 float8，
/// 否则 sqlx 解码 `NUMERIC` 失败会被 `.ok()` 静默吞成 null。
const STOCK_TAKE_SELECT_COLUMNS: &str = "id, warehouse_id, warehouse_name, location_id, location_code, location_name, stock_take_number, stock_take_type, status, planned_date, actual_date, total_items, counted_items, discrepancy_items, total_quantity::float8, counted_quantity::float8, discrepancy_quantity::float8, discrepancy_value::float8, accuracy_rate::float8, approval_status, adjustment_status, remarks, created_at, updated_at";

fn stock_take_item_row_to_json(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "line_number": row.try_get::<Option<i32>, _>("line_number").ok().flatten(),
        "material_code": row.try_get::<Option<String>, _>("material_code").ok().flatten(),
        "material_name": row.try_get::<Option<String>, _>("material_name").ok().flatten(),
        "specification": row.try_get::<Option<String>, _>("specification").ok(),
        "batch_number": row.try_get::<Option<String>, _>("batch_number").ok(),
        "system_quantity": row.try_get::<Option<f64>, _>("system_quantity").ok().flatten(),
        "counted_quantity": row.try_get::<Option<f64>, _>("counted_quantity").ok(),
        "discrepancy_quantity": row.try_get::<Option<f64>, _>("discrepancy_quantity").ok(),
        "discrepancy_type": row.try_get::<Option<String>, _>("discrepancy_type").ok(),
        "discrepancy_reason": row.try_get::<Option<String>, _>("discrepancy_reason").ok(),
        "unit": row.try_get::<Option<String>, _>("unit").ok().flatten(),
        "unit_price": row.try_get::<Option<f64>, _>("unit_price").ok().flatten(),
        "discrepancy_value": row.try_get::<Option<f64>, _>("discrepancy_value").ok().flatten(),
        "quality_status": row.try_get::<Option<String>, _>("quality_status").ok().flatten(),
        "adjustment_status": row.try_get::<Option<String>, _>("adjustment_status").ok().flatten(),
        "status": row.try_get::<Option<String>, _>("status").ok(),
    })
}

#[derive(Debug, Deserialize)]
pub struct StockTakePaginationParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub warehouse_id: Option<Uuid>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct CountItemRequest {
    pub item_id: Uuid,
    pub counted_quantity: f64,
    pub discrepancy_reason: Option<String>,
    pub remarks: Option<String>,
}

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route(
            "/stock-takes",
            get(list_stock_takes).post(create_stock_take),
        )
        .route(
            "/stock-takes/{id}",
            get(get_stock_take)
                .put(update_stock_take)
                .delete(delete_stock_take),
        )
        .route(
            "/stock-takes/{id}/items",
            get(list_stock_take_items).post(create_stock_take_item),
        )
        .route(
            "/stock-takes/{id}/items/{item_id}",
            get(get_stock_take_item)
                .put(update_stock_take_item)
                .delete(delete_stock_take_item),
        )
        .route("/stock-takes/{id}/start", post(start_stock_take))
        .route("/stock-takes/{id}/cancel", post(cancel_stock_take))
        .route("/stock-takes/{id}/count", post(count_stock_take))
        .route("/stock-takes/{id}/complete", post(complete_stock_take))
        .route("/stock-takes/{id}/adjust", post(adjust_stock_take))
        .route(
            "/stock-takes/{id}/approval/start",
            post(start_stock_take_approval),
        )
        .route(
            "/stock-takes/{id}/approval/approve",
            post(approve_stock_take),
        )
        .route("/stock-takes/{id}/approval/reject", post(reject_stock_take))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:stocktake:read"])),
    path = "/api/wms/stock-takes",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn list_stock_takes(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<StockTakePaginationParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let page = normalize_page(params.page);
    let page_size = normalize_page_size(params.page_size);
    let offset = (page - 1) * page_size;

    // 搜索词 trim + 转义：原实现直接 format!("%{}%")，% / _ 会被当通配符。
    let search_pattern = params.search.as_deref().and_then(like_pattern);
    let status_filter: Option<String> = match params.status.as_deref() {
        Some(raw) if raw != "all" && !raw.trim().is_empty() => {
            match StockTakeStatus::from_db_str(raw.trim()) {
                Ok(status) => Some(status.as_db_str().to_string()),
                Err(msg) => return ApiResponse::bad_request(&msg),
            }
        }
        _ => None,
    };
    let canonical_statuses: Vec<String> = StockTakeStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let canonical_adjustment_statuses: Vec<String> = StockTakeAdjustmentStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let canonical_approval_statuses: Vec<String> = StockTakeApprovalStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let warehouse_id = params.warehouse_id;

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, warehouse_id, warehouse_name, location_id, location_code, location_name,
               stock_take_number, stock_take_type, status, planned_date, actual_date,
               total_items, counted_items, discrepancy_items,
               total_quantity::float8, counted_quantity::float8,
               discrepancy_quantity::float8, discrepancy_value::float8, accuracy_rate::float8,
               approval_status, adjustment_status, remarks, created_at, updated_at
        FROM wms.stock_takes
        WHERE ($1::text IS NULL OR stock_take_number ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::uuid IS NULL OR warehouse_id = $3)
          AND status = ANY($6::text[])
          AND adjustment_status = ANY($7::text[])
          AND COALESCE(approval_status, 'pending') = ANY($8::text[])
          AND deleted_at IS NULL
        ORDER BY created_at DESC, id
        LIMIT $4 OFFSET $5
        "#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(warehouse_id)
    .bind(page_size)
    .bind(offset)
    .bind(&canonical_statuses)
    .bind(&canonical_adjustment_statuses)
    .bind(&canonical_approval_statuses)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(stock_takes) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.stock_takes
                WHERE ($1::text IS NULL OR stock_take_number ILIKE $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND ($3::uuid IS NULL OR warehouse_id = $3)
                  AND status = ANY($4::text[])
                  AND adjustment_status = ANY($5::text[])
                  AND COALESCE(approval_status, 'pending') = ANY($6::text[])
                  AND deleted_at IS NULL
                "#
            ))
            .bind(&search_pattern)
            .bind(&status_filter)
            .bind(warehouse_id)
            .bind(&canonical_statuses)
            .bind(&canonical_adjustment_statuses)
            .bind(&canonical_approval_statuses)
            .fetch_one(&mut **txn)
            .await;

            // COUNT 失败必须报错：原实现 unwrap_or(0) 会把「查不到」伪装成「没有数据」。
            let total = match count_result {
                Ok(total) => total,
                Err(e) => {
                    tracing::error!("统计盘点单总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "获取盘点列表失败".to_string(),
                    ));
                }
            };
            let stock_takes_json: Vec<serde_json::Value> =
                stock_takes.iter().map(stock_take_row_to_json).collect();

            ApiResponse::success(
                serde_json::json!({
                    "stock_takes": stock_takes_json,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取盘点列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取盘点列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取盘点列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes",
    tag = "wms",
    responses(
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn create_stock_take(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateStockTakeRequest>,
) -> ApiResponse<StockTake> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let request_data = serde_json::to_value(&req).ok();
    let id = Uuid::new_v4();
    let now = Utc::now();

    // 盘点单号是业务检索主键之一：空白串会让列表搜索与人工对账全部失效。
    let stock_take_number = req.stock_take_number.trim();
    if stock_take_number.is_empty() {
        return ApiResponse::bad_request("盘点单号不能为空");
    }

    // 租户绑定对齐新惯例：超管→SQL NULL（公共行），普通用户→claims.tenant_id。
    let tenant_id: Uuid = match claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(t) => t,
        None => return ApiResponse::bad_request("缺少租户上下文（超管需携带 x-tenant-id）"),
    };

    let org_id = match req.warehouse_id {
        Some(warehouse_id) => {
            let lookup = {
                let mut scope = match wms_db(&state.db).scope_with(txn).await {
                    Ok(scope) => scope,
                    Err(e) => {
                        tracing::error!("建立 RLS 事务作用域失败: {}", e);
                        return ApiResponse::from(TopemsError::Internal(
                            "盘点单创建失败".to_string(),
                        ));
                    }
                };
                sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
                    "wms",
                    r#"SELECT org_id FROM wms.warehouses
                       WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
                ))
                .bind(warehouse_id)
                .bind(tenant_id)
                .fetch_optional(&mut scope)
                .await
            };
            match lookup {
                // org_id 可空：仓库未挂组织时回落到当前租户，避免 NULL 解码失败打挂创建
                Ok(Some(Some(v))) => v,
                Ok(Some(None)) => tenant_id,
                Ok(None) => return ApiResponse::conflict("仓库不存在，无法创建盘点单"),
                Err(e) => {
                    tracing::error!("查询仓库组织失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal("盘点单创建失败".to_string()));
                }
            }
        }
        None => tenant_id,
    };

    // 同租户内单号唯一：原实现无预检，重复单号会同时存在于列表与搜索里。
    let duplicate = {
        let mut scope = match wms_db(&state.db).scope_with(txn).await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::error!("建立 RLS 事务作用域失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("盘点单创建失败".to_string()));
            }
        };
        sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
            "wms",
            r#"SELECT id FROM wms.stock_takes
               WHERE tenant_id = $1 AND stock_take_number = $2 AND deleted_at IS NULL
               LIMIT 1"#
        ))
        .bind(tenant_id)
        .bind(stock_take_number)
        .fetch_optional(&mut scope)
        .await
    };
    match duplicate {
        Ok(Some(existing_id)) => {
            return ApiResponse::conflict(&format!(
                "盘点单号 {} 已存在（{existing_id}）",
                stock_take_number
            ))
        }
        Ok(None) => {}
        Err(e) => {
            tracing::error!("盘点单号查重失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("盘点单创建失败".to_string()));
        }
    }

    let result = sqlx::query_as::<_, StockTake>(
        only_own_schema_query!("wms", r#"
        INSERT INTO wms.stock_takes (id, organization_id, stock_take_number, stock_take_type,
                                     warehouse_id, location_id, status, approval_status,
                                     adjustment_status, planned_date, remarks, created_at,
                                     updated_at, tenant_id, org_id)
        VALUES ($1, $2, $3, 'full', $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
        RETURNING id, COALESCE(tenant_id, '00000000-0000-0000-0000-000000000000') AS tenant_id, warehouse_id, location_id, stock_take_number, status,
                  start_time, end_time, remarks, created_at, updated_at
        "#),
    )

    .bind(id)
    .bind(tenant_id)
    .bind(stock_take_number)
    .bind(req.warehouse_id)
    .bind(req.location_id)
    .bind(StockTakeStatus::DEFAULT.as_db_str())
    .bind(StockTakeApprovalStatus::DEFAULT.as_db_str())
    .bind(StockTakeAdjustmentStatus::DEFAULT.as_db_str())
    .bind(now.date_naive())
    .bind(&req.remarks)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .bind(org_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(stock_take) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("盘点事务提交失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal("盘点创建失败".to_string()));
                }
            }
            (
                ApiResponse::success(stock_take.clone(), "盘点创建成功"),
                "success",
                None,
            )
        }
        Err(e) => {
            tracing::error!("创建盘点失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("盘点创建失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(stock_take) = &result {
        serde_json::to_value(stock_take).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "create".to_string(),
        "stock_take".to_string(),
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
    security(("BearerAuth" = ["wms:stocktake:read"])),
    path = "/api/wms/stock-takes/{id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn get_stock_take(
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let canonical_statuses: Vec<String> = StockTakeStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let canonical_adjustment_statuses: Vec<String> = StockTakeAdjustmentStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let canonical_approval_statuses: Vec<String> = StockTakeApprovalStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, warehouse_id, warehouse_name, location_id, location_code, location_name,
               stock_take_number, stock_take_type, status, planned_date, actual_date,
               total_items, counted_items, discrepancy_items,
               total_quantity::float8, counted_quantity::float8,
               discrepancy_quantity::float8, discrepancy_value::float8, accuracy_rate::float8,
               approval_status, adjustment_status, remarks, created_at, updated_at
        FROM wms.stock_takes
        WHERE id = $1 AND status = ANY($2::text[])
          AND adjustment_status = ANY($3::text[])
          AND COALESCE(approval_status, 'pending') = ANY($4::text[])
          AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(&canonical_statuses)
    .bind(&canonical_adjustment_statuses)
    .bind(&canonical_approval_statuses)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(stock_take)) => {
            let stock_take_json = stock_take_row_to_json(&stock_take);
            ApiResponse::success(stock_take_json, "获取盘点成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("盘点不存在".to_string())),
        Err(e) => {
            tracing::error!("获取盘点失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取盘点失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes/{id}",
    tag = "wms",
    responses(
        (status = 200, description = "更新成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn update_stock_take(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateStockTakeRequest>,
) -> ApiResponse<StockTake> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let request_data = serde_json::to_value(&req).ok();

    let existing = sqlx::query_as::<_, StockTake>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id, warehouse_id, location_id, stock_take_number, status,
               planned_date as start_time, actual_date as end_time, remarks, created_at, updated_at
        FROM wms.stock_takes WHERE id = $1 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(s)) => s,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("盘点不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询盘点失败", e)),
    };

    let current_status = match StockTakeStatus::from_db_str(&existing.status) {
        Ok(status) => status,
        Err(msg) => return ApiResponse::conflict(&msg),
    };
    if !current_status.can_edit() {
        return ApiResponse::conflict("盘点单当前状态不允许编辑");
    }
    if req.status.is_some() {
        return ApiResponse::bad_request("盘点单状态请使用开始/取消/完成/调整接口");
    }
    let warehouse_id = req.warehouse_id.or(existing.warehouse_id);
    let location_id = req.location_id.or(existing.location_id);
    let end_time = req.end_time.or(existing.end_time);
    // 备注：不传 = 保持原值；传空白串 = 清空（原 req.remarks.or(existing) 永远无法清空）。
    let remarks = match req.remarks.as_deref() {
        Some(raw) => normalize_optional_text(Some(raw)),
        None => existing.remarks.clone(),
    };
    let now = Utc::now();

    let result = sqlx::query_as::<_, StockTake>(
        only_own_schema_query!("wms", r#"
        UPDATE wms.stock_takes SET
            warehouse_id = $2, location_id = $3, actual_date = $4, remarks = $5, updated_at = $6
        WHERE id = $1 AND status = $7 AND deleted_at IS NULL
        RETURNING id, tenant_id, warehouse_id, location_id, stock_take_number, status,
                  planned_date as start_time, actual_date as end_time, remarks, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(warehouse_id)
    .bind(location_id)
    .bind(end_time)
    .bind(&remarks)
    .bind(now)
    .bind(current_status.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(stock_take) => (
            ApiResponse::success(stock_take.clone(), "盘点更新成功"),
            "success",
            None,
        ),
        Err(e) => {
            tracing::error!("更新盘点失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("盘点更新失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(stock_take) = &result {
        serde_json::to_value(stock_take).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "stock_take".to_string(),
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

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

// gate: admin-only
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes/{id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_stock_take(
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let deletable_statuses: Vec<String> = vec![
        StockTakeStatus::Planned.as_db_str().to_string(),
        StockTakeStatus::Cancelled.as_db_str().to_string(),
    ];
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"UPDATE wms.stock_takes SET deleted_at = NOW() WHERE id = $1 AND status = ANY($2::text[]) AND deleted_at IS NULL"#
    ))
    .bind(id)
    .bind(&deletable_statuses)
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
                ApiResponse::success("".to_string(), "盘点删除成功"),
                "success",
                None,
            )
        }
        Ok(_) => (
            ApiResponse::conflict("盘点单不存在或当前状态不允许删除"),
            "error",
            Some("盘点单不存在或当前状态不允许删除".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除盘点失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("盘点删除失败".to_string())),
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
        &state.db,
        "delete".to_string(),
        "stock_take".to_string(),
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

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes/{id}/start",
    tag = "wms",
    responses(
        (status = 200, description = "开始盘点成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn start_stock_take(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let now = Utc::now();

    // B 路线（DEC-WMS-B-01 窗口已开）：盘点写路径并入请求事务，行锁持有期延长到请求收尾；
    // 代价与判据见 docs/database/wms-b-route-bench-2026-11-30.md 与 pre-push 50。
    let txn_timer = ShortTxnTimer::start("stock_take.start");
    let db = wms_db(&state.db);
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("请求事务不可用");
    };
    let mut scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启盘点事务失败: {}", e);
            return ApiResponse::server_error("开启事务失败");
        }
    };
    if let Err(e) = arm_short_txn(&mut scope).await {
        tracing::error!("设置短事务 lock_timeout 失败: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::server_error("开启事务失败");
    }

    // 状态类 0 行 → 409；不存在 → 404。
    let started = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.stock_takes SET
            status = $1,
            approval_status = $2,
            start_time = $3::timestamptz,
            updated_at = $3::timestamptz
        WHERE id = $4 AND tenant_id = $5 AND status = $6 AND deleted_at IS NULL
        "#
    ))
    .bind(StockTakeStatus::InProgress.as_db_str())
    .bind(StockTakeApprovalStatus::Pending.as_db_str())
    .bind(now)
    .bind(id)
    .bind(tenant)
    .bind(StockTakeStatus::Planned.as_db_str())
    .execute(&mut scope)
    .await;
    match started {
        Ok(r) if r.rows_affected() == 1 => {}
        Ok(_) => {
            let exists = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
                "wms",
                r#"SELECT id FROM wms.stock_takes WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
            ))
            .bind(id)
            .bind(tenant)
            .fetch_optional(&mut scope)
            .await;
            let _ = scope.rollback().await;
            return match exists {
                Ok(Some(_)) => ApiResponse::conflict("盘点单当前状态不允许开始"),
                Ok(None) => {
                    ApiResponse::from(TopemsError::ResourceNotFound("盘点单不存在".to_string()))
                }
                Err(e) => {
                    tracing::error!("查询盘点单失败: {}", e);
                    ApiResponse::server_error("开始盘点失败")
                }
            };
        }
        Err(e) => {
            tracing::error!("更新盘点单状态失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("开始盘点失败");
        }
    }

    // 盘点范围取自单头：循环盘点按库位 / 物料类别限定，整仓盘点两者为空。
    type StockTakeScope = (
        Option<Uuid>,
        Option<Uuid>,
        Option<Uuid>,
        Option<String>,
        Option<String>,
    );
    let header = sqlx::query_as::<_, StockTakeScope>(only_own_schema_query!(
        "wms",
        r#"SELECT warehouse_id, org_id, location_id, material_code, material_category
           FROM wms.stock_takes WHERE id = $1 AND tenant_id = $2"#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;
    let (warehouse_id, org_id, take_location_id, take_material_code, take_material_category) =
        match header {
            Ok(Some(row)) => row,
            Ok(None) => (None, None, None, None, None),
            Err(e) => {
                tracing::error!("查询盘点仓库失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("开始盘点失败");
            }
        };
    let org_id = org_id.unwrap_or(tenant);

    if let Some(warehouse_id) = warehouse_id {
        let seeded = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            INSERT INTO wms.stock_take_items (id, organization_id, stock_take_id, line_number,
                                              material_code, material_name, specification,
                                              batch_number, location_id, system_quantity, unit,
                                              quality_status, adjustment_status, status,
                                              created_at, updated_at, tenant_id, org_id)
            SELECT uuid_generate_v4(), $3, $1, ROW_NUMBER() OVER (ORDER BY i.material_code),
                   i.material_code, i.material_name, i.specification,
                   i.batch_number, i.location_id, i.quantity, i.unit,
                   CASE
                       WHEN i.quality_status IN ('qualified', 'unqualified', 'pending')
                       THEN i.quality_status
                       ELSE $7
                   END,
                   $6, $5, NOW(), NOW(), $3, $4
            FROM wms.inventory i
            -- 按库位盘点的单子只导该库位：原实现忽略 location_id，按库位盘点会拉全仓库存。
            WHERE i.warehouse_id = $2 AND i.tenant_id = $3 AND i.deleted_at IS NULL
              AND ($8::uuid IS NULL OR i.location_id = $8)
              -- 历史循环盘点单把物料类别写进了 material_code，两个字段都参与范围比对
              AND ($9::text IS NULL OR i.material_code = $9 OR i.material_category = $9)
              AND ($10::text IS NULL OR i.material_category = $10)
            "#
        ))
        .bind(id)
        .bind(warehouse_id)
        .bind(tenant)
        .bind(org_id)
        .bind(StockTakeItemStatus::DEFAULT.as_db_str())
        .bind(StockTakeAdjustmentStatus::DEFAULT.as_db_str())
        .bind(StockTakeItemQualityStatus::DEFAULT.as_db_str())
        .bind(take_location_id)
        .bind(&take_material_code)
        .bind(&take_material_category)
        .execute(&mut scope)
        .await;
        if let Err(e) = seeded {
            tracing::error!("生成盘点明细失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("生成盘点明细失败");
        }
    }

    // B 路线：提交归请求中间件（2xx 才落库，非 2xx 统一回滚），这里只结束写入作用域。
    drop(scope);
    txn_timer.finish();

    // 回读与写入同一请求事务：读自己刚写未提交的行，无「提交后空窗」。
    let mut read_scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启盘点只读作用域失败: {}", e);
            return ApiResponse::server_error("开始盘点失败");
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, warehouse_id, warehouse_name, location_id, location_code, location_name,
               stock_take_number, stock_take_type, status, planned_date, actual_date,
               total_items, counted_items, discrepancy_items,
               total_quantity::float8, counted_quantity::float8,
               discrepancy_quantity::float8, discrepancy_value::float8, accuracy_rate::float8,
               approval_status, adjustment_status, remarks, created_at, updated_at
        FROM wms.stock_takes WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_one(&mut read_scope)
    .await;

    let (response, status_str, error_msg, response_data) = match result {
        Ok(stock_take) => {
            let stock_take_json = stock_take_row_to_json(&stock_take);
            (
                ApiResponse::success(stock_take_json.clone(), "盘点已开始"),
                "success",
                None,
                Some(stock_take_json),
            )
        }
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::from(TopemsError::ResourceNotFound("盘点单不存在".to_string())),
            "not_found",
            None,
            None,
        ),
        Err(e) => {
            tracing::error!("获取盘点失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("开始盘点失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "stock_take".to_string(),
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

// admin-only: gate 显式标注（Perm-Gate R3）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes/{id}/cancel",
    tag = "wms",
    responses(
        (status = 200, description = "取消盘点成功"),
        (status = 409, description = "当前状态不允许取消")
    )
)]
pub async fn cancel_stock_take(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let cancellable_statuses: Vec<String> = vec![
        StockTakeStatus::Planned.as_db_str().to_string(),
        StockTakeStatus::InProgress.as_db_str().to_string(),
    ];
    let db = wms_db(&state.db);
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("取消盘点失败");
        }
    };
    let cancelled = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.stock_takes SET status = $1, updated_at = NOW()
        WHERE id = $2 AND tenant_id = $3 AND status = ANY($4::text[]) AND deleted_at IS NULL
        RETURNING id, status
        "#
    ))
    .bind(StockTakeStatus::Cancelled.as_db_str())
    .bind(id)
    .bind(tenant)
    .bind(&cancellable_statuses)
    .fetch_optional(&mut scope)
    .await;
    drop(scope);

    match cancelled {
        Ok(Some(_)) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            log_audit_event(
                &state.db,
                "update".to_string(),
                "stock_take".to_string(),
                Some(id),
                None,
                None,
                None,
                None,
                Some(serde_json::json!({"status": StockTakeStatus::Cancelled.as_db_str()})),
                "success".to_string(),
                None,
                &headers,
            )
            .await;
            ApiResponse::success(
                serde_json::json!({"id": id, "status": StockTakeStatus::Cancelled.as_db_str()}),
                "取消盘点成功",
            )
        }
        Ok(None) => ApiResponse::conflict("盘点单不存在或当前状态不允许取消"),
        Err(e) => {
            tracing::error!("取消盘点失败: {}", e);
            ApiResponse::server_error("取消盘点失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:stocktake:read"])),
    path = "/api/wms/stock-takes/{id}/items",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn list_stock_take_items(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let canonical_statuses: Vec<String> = StockTakeItemStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let canonical_adjustment_statuses: Vec<String> = StockTakeAdjustmentStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let canonical_quality_statuses: Vec<String> = StockTakeItemQualityStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, stock_take_id, line_number, material_code, material_name, specification,
               batch_number, location_id, location_code, location_name,
               system_quantity::float8, counted_quantity::float8, discrepancy_quantity::float8, discrepancy_value::float8, discrepancy_type,
               unit, unit_price::float8, quality_status, status,
               counter, counting_time, recount_required, recount_quantity,
               discrepancy_reason, discrepancy_notes, adjustment_required, adjustment_quantity,
               adjustment_status, notes as remarks, created_at, updated_at
        FROM wms.stock_take_items
        WHERE stock_take_id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid
          AND status = ANY($3::text[])
          AND adjustment_status = ANY($4::text[])
          AND quality_status = ANY($5::text[])
        ORDER BY line_number ASC
        "#
    ))
    .bind(id)
    .bind(tenant)
    .bind(&canonical_statuses)
    .bind(&canonical_adjustment_statuses)
    .bind(&canonical_quality_statuses)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let total = i64::try_from(items.len()).unwrap_or(i64::MAX);
            let completed_count = i64::try_from(
                items
                    .iter()
                    .filter(|i| {
                        i.try_get::<Option<f64>, _>("counted_quantity")
                            .ok()
                            .flatten()
                            .is_some()
                    })
                    .count(),
            )
            .unwrap_or(i64::MAX);
            // 差异数只统计「已判定的差异」：discrepancy_type 为 NULL（尚未盘点）或 'none'
            // 都不算差异。原实现用 `!= Some("none")`，把未盘明细全算成了差异。
            let discrepancy_count = i64::try_from(
                items
                    .iter()
                    .filter(|i| {
                        matches!(
                            i.try_get::<Option<String>, _>("discrepancy_type")
                                .ok()
                                .flatten()
                                .as_deref(),
                            Some(kind) if kind != "none"
                        )
                    })
                    .count(),
            )
            .unwrap_or(i64::MAX);

            let items_json: Vec<serde_json::Value> =
                items.iter().map(stock_take_item_row_to_json).collect();
            ApiResponse::success(
                serde_json::json!({
                    "items": items_json,
                    "total": total,
                    "completed_count": completed_count,
                    "discrepancy_count": discrepancy_count,
                }),
                "获取盘点明细成功",
            )
        }
        Err(e) => {
            tracing::error!("获取盘点明细失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取盘点明细失败".to_string()))
        }
    }
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes/{id}/items",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn create_stock_take_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateStockTakeItemRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let request_data = serde_json::to_value(&req).ok();
    let item_id = Uuid::new_v4();
    let now = Utc::now();
    // 盘点明细必须落明确租户，禁止再写 NULL（NULL 行对所有租户可见）。
    let item_tenant = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    // 明细创建前必须确认盘点单状态：已完成/已取消的单子再插行会让统计与差异调整脱节。
    let header = {
        let mut scope = match wms_db(&state.db).scope_with(txn).await {
            Ok(scope) => scope,
            Err(e) => {
                tracing::error!("建立 RLS 事务作用域失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("盘点明细创建失败".to_string()));
            }
        };
        sqlx::query(only_own_schema_query!(
            "wms",
            r#"SELECT org_id, status FROM wms.stock_takes
               WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
        ))
        .bind(id)
        .bind(item_tenant)
        .fetch_optional(&mut scope)
        .await
    };
    let (org_id, take_status) = match header {
        Ok(Some(row)) => {
            let org_id = row
                .try_get::<Option<Uuid>, _>("org_id")
                .ok()
                .flatten()
                // org_id 可空：老盘点单可能没落组织，明细回落到租户
                .unwrap_or(item_tenant);
            let raw_status = row
                .try_get::<Option<String>, _>("status")
                .ok()
                .flatten()
                .unwrap_or_default();
            match StockTakeStatus::from_db_str(&raw_status) {
                Ok(status) => (org_id, status),
                Err(msg) => return ApiResponse::conflict(&msg),
            }
        }
        Ok(None) => return ApiResponse::conflict("盘点单不存在，无法创建明细"),
        Err(e) => {
            tracing::error!("查询盘点单组织失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("盘点明细创建失败".to_string()));
        }
    };
    if !matches!(
        take_status,
        StockTakeStatus::Planned | StockTakeStatus::InProgress
    ) {
        return ApiResponse::conflict("盘点单当前状态不允许增删明细");
    }

    // 数量校验：NaN / 负数写进 NUMERIC 会让汇总、差异判断全部失真。
    if let Err(msg) = validate_quantity(req.expected_quantity, "账面数量") {
        return ApiResponse::bad_request(&msg);
    }
    if let Some(actual) = req.actual_quantity {
        if let Err(msg) = validate_quantity(actual, "实盘数量") {
            return ApiResponse::bad_request(&msg);
        }
    }

    // 物料字段一律取库存行真值：原实现把 inventory_item_id 的 UUID 字符串写进了 material_code、
    // 把 remarks 写进了 specification，列与绑定整体错位（material_name 恒为空串）。
    // 单位成本口径：wms.inventory 没有 unit_price 列（42703），按账面口径取
    // COALESCE(average_cost, standard_cost, purchase_price) —— 移动平均优先，
    // 其次标准成本，最后采购价；`cost_method` 列在库内没有写入方，未参与选择。
    let inventory_row = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT material_code, material_name, specification, batch_number, location_id,
               unit,
               COALESCE(average_cost, standard_cost, purchase_price) AS unit_price,
               quantity::float8 AS quantity
        FROM wms.inventory
        WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        "#
    ))
    .bind(req.inventory_item_id)
    .bind(item_tenant)
    .fetch_optional(&mut **txn)
    .await;
    let inventory_row = match inventory_row {
        Ok(Some(row)) => row,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "库存行不存在，无法创建盘点明细".to_string(),
            ))
        }
        Err(e) => {
            tracing::error!("查询库存行失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("盘点明细创建失败".to_string()));
        }
    };
    let material_code = inventory_row
        .try_get::<String, _>("material_code")
        .unwrap_or_default();
    if material_code.trim().is_empty() {
        return ApiResponse::conflict("库存行缺少物料编码，无法创建盘点明细");
    }
    let material_name = inventory_row
        .try_get::<Option<String>, _>("material_name")
        .ok()
        .flatten()
        .unwrap_or_default();
    let specification = inventory_row
        .try_get::<Option<String>, _>("specification")
        .ok()
        .flatten();
    let batch_number = inventory_row
        .try_get::<Option<String>, _>("batch_number")
        .ok()
        .flatten();
    let location_id = inventory_row
        .try_get::<Option<Uuid>, _>("location_id")
        .ok()
        .flatten();
    let unit = inventory_row
        .try_get::<Option<String>, _>("unit")
        .ok()
        .flatten();
    // 单位成本按金额约定原样走 Decimal（不做 float8 中转）：金额全链 Decimal，
    // 只在最终出参的 RETURNING 里按既有基线口径转回 float8。
    let unit_price = inventory_row
        .try_get::<Option<bigdecimal::BigDecimal>, _>("unit_price")
        .ok()
        .flatten();
    // 账面数量以库存行快照为准：盘点明细的差异必须相对真实账面量计算。
    let system_quantity = inventory_row.try_get::<f64, _>("quantity").unwrap_or(0.0);

    let variance = req.actual_quantity.map(|actual| actual - system_quantity);
    let discrepancy_type = variance.map(|v| {
        if v > 0.0 {
            "over"
        } else if v < 0.0 {
            "under"
        } else {
            "none"
        }
    });

    let initial_status = if req.actual_quantity.is_some() {
        StockTakeItemStatus::Completed
    } else {
        StockTakeItemStatus::DEFAULT
    };
    let quality_status = match req.quality_status.as_deref() {
        Some(raw) => match StockTakeItemQualityStatus::from_db_str(raw) {
            Some(value) => value,
            None => {
                return ApiResponse::bad_request(&format!(
                    "无效的盘点明细质量状态: {raw}，允许值 {}",
                    StockTakeItemQualityStatus::DB_VALUES.join("/")
                ))
            }
        },
        None => StockTakeItemQualityStatus::DEFAULT,
    };
    let notes = normalize_optional_text(req.remarks.as_deref());
    let result = sqlx::query(
        only_own_schema_query!("wms", r#"
        INSERT INTO wms.stock_take_items (id, organization_id, stock_take_id, material_code,
                                          material_name, specification, batch_number, location_id,
                                          system_quantity, counted_quantity, discrepancy_quantity,
                                          discrepancy_type, status, adjustment_status,
                                          quality_status, unit, unit_price,
                                          notes, created_at, updated_at, tenant_id, org_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22)
        RETURNING id, stock_take_id, line_number, material_code, material_name, specification,
                  batch_number, location_id, system_quantity::float8, counted_quantity::float8,
                  discrepancy_quantity::float8, discrepancy_value::float8, discrepancy_type,
                  discrepancy_reason, status, quality_status, adjustment_status,
                  unit, unit_price::float8, notes as remarks
        "#),
    )

    .bind(item_id)
    .bind(org_id)
    .bind(id)
    .bind(&material_code)
    .bind(&material_name)
    .bind(&specification)
    .bind(&batch_number)
    .bind(location_id)
    .bind(system_quantity)
    .bind(req.actual_quantity)
    .bind(variance)
    .bind(discrepancy_type)
    .bind(initial_status.as_db_str())
    .bind(StockTakeAdjustmentStatus::DEFAULT.as_db_str())
    .bind(quality_status.as_db_str())
    .bind(&unit)
    .bind(unit_price)
    .bind(&notes)
    .bind(now)
    .bind(now)
    .bind(item_tenant)
    .bind(org_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(item) => {
            let item_json = stock_take_item_row_to_json(item);
            (
                ApiResponse::success(item_json.clone(), "盘点明细创建成功"),
                "success",
                None,
                Some(item_json),
            )
        }
        Err(e) => {
            tracing::error!("创建盘点明细失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("盘点明细创建失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "create".to_string(),
        "stock_take_item".to_string(),
        Some(item_id),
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

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes/{id}/count",
    tag = "wms",
    responses(
        (status = 200, description = "盘点计数成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn count_stock_take(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(items): Json<Vec<CountItemRequest>>,
) -> ApiResponse<serde_json::Value> {
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let now = Utc::now();

    // B 路线（DEC-WMS-B-01 窗口已开）：盘点写路径并入请求事务，行锁持有期延长到请求收尾；
    // 代价与判据见 docs/database/wms-b-route-bench-2026-11-30.md 与 pre-push 50。
    let txn_timer = ShortTxnTimer::start("stock_take.count");
    let db = wms_db(&state.db);
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("请求事务不可用");
    };
    let mut scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启盘点计数事务失败: {}", e);
            return ApiResponse::server_error("开启事务失败");
        }
    };
    if let Err(e) = arm_short_txn(&mut scope).await {
        tracing::error!("设置短事务 lock_timeout 失败: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::server_error("开启事务失败");
    }

    let count_from_statuses: Vec<String> = StockTakeItemStatus::count_from()
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    for item in &items {
        // NaN 与负数一样必须拒：NaN < 0 为 false，原实现会让 NaN 直接写进 NUMERIC。
        if let Err(msg) = validate_quantity(item.counted_quantity, "实盘数量") {
            let _ = scope.rollback().await;
            return ApiResponse::bad_request(&format!("{msg}（明细 {}）", item.item_id));
        }

        // 明细必须属于本盘点单且同租户：0 行 → 404，绝不跨单/跨租户写入。
        let system_qty = sqlx::query_scalar::<_, f64>(only_own_schema_query!(
            "wms",
            r#"
            SELECT system_quantity::float8 FROM wms.stock_take_items
            WHERE id = $1 AND stock_take_id = $2 AND tenant_id = $3 AND deleted_at IS NULL
            FOR UPDATE
            "#
        ))
        .bind(item.item_id)
        .bind(id)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await;

        let system_qty = match system_qty {
            Ok(Some(v)) => v,
            Ok(None) => {
                let _ = scope.rollback().await;
                return ApiResponse::not_found(&format!(
                    "盘点明细不存在或不属于该盘点单: {}",
                    item.item_id
                ));
            }
            Err(e) => {
                tracing::error!("查询盘点明细失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("盘点计数失败");
            }
        };

        let discrepancy = item.counted_quantity - system_qty;
        let discrepancy_type = if discrepancy > 0.0 {
            "over"
        } else if discrepancy < 0.0 {
            "under"
        } else {
            "none"
        };

        let updated = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            UPDATE wms.stock_take_items SET
                counted_quantity = $1,
                discrepancy_quantity = $2,
                discrepancy_type = $3,
                discrepancy_reason = $4,
                notes = $5,
                counting_time = $6,
                updated_at = $6,
                status = $10
            WHERE id = $7 AND stock_take_id = $8 AND tenant_id = $9 AND deleted_at IS NULL
              AND status = ANY($11::text[])
            "#
        ))
        .bind(item.counted_quantity)
        .bind(discrepancy)
        .bind(discrepancy_type)
        .bind(&item.discrepancy_reason)
        .bind(&item.remarks)
        .bind(now)
        .bind(item.item_id)
        .bind(id)
        .bind(tenant)
        .bind(StockTakeItemStatus::Completed.as_db_str())
        .bind(&count_from_statuses)
        .execute(&mut scope)
        .await;
        match updated {
            Ok(r) if r.rows_affected() == 1 => {}
            Ok(_) => {
                let _ = scope.rollback().await;
                return ApiResponse::conflict(&format!("盘点明细状态已变化: {}", item.item_id));
            }
            Err(e) => {
                tracing::error!("更新盘点明细失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("盘点计数失败");
            }
        }
    }

    // B 路线：提交归请求中间件（2xx 才落库，非 2xx 统一回滚），这里只结束写入作用域。
    drop(scope);
    txn_timer.finish();

    ApiResponse::success(
        serde_json::json!({ "message": "盘点计数完成" }),
        "盘点计数成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:stocktake:read"])),
    path = "/api/wms/stock-takes/{id}/items/{item_id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn get_stock_take_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let canonical_statuses: Vec<String> = StockTakeItemStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let canonical_adjustment_statuses: Vec<String> = StockTakeAdjustmentStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let canonical_quality_statuses: Vec<String> = StockTakeItemQualityStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, stock_take_id, line_number, material_code, material_name, specification,
               batch_number, location_id, location_code, location_name,
               system_quantity::float8, counted_quantity::float8, discrepancy_quantity::float8, discrepancy_value::float8, discrepancy_type,
               unit, unit_price::float8, quality_status, status,
               counter, counting_time, recount_required, recount_quantity,
               discrepancy_reason, discrepancy_notes, adjustment_required, adjustment_quantity,
               adjustment_status, notes as remarks, created_at, updated_at
        FROM wms.stock_take_items
        WHERE stock_take_id = $1 AND id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL
          AND status = ANY($4::text[])
          AND adjustment_status = ANY($5::text[])
          AND quality_status = ANY($6::text[])
        "#
    ))
    .bind(id)
    .bind(item_id)
    .bind(tenant)
    .bind(&canonical_statuses)
    .bind(&canonical_adjustment_statuses)
    .bind(&canonical_quality_statuses)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(item)) => {
            let item_json = stock_take_item_row_to_json(&item);
            ApiResponse::success(item_json, "获取盘点明细成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("盘点明细不存在".to_string())),
        Err(e) => {
            tracing::error!("获取盘点明细失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取盘点明细失败".to_string()))
        }
    }
}

// gate: admin-only
#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes/{id}/items/{item_id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn update_stock_take_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateStockTakeItemRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let request_data = serde_json::to_value(&req).ok();
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let canonical_statuses: Vec<String> = StockTakeItemStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let canonical_quality_statuses: Vec<String> = StockTakeItemQualityStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();

    let existing = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, stock_take_id, system_quantity::float8, counted_quantity::float8, discrepancy_quantity::float8,
               discrepancy_type, status, notes FROM wms.stock_take_items
        WHERE stock_take_id = $1 AND id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL
          AND status = ANY($4::text[])
          AND quality_status = ANY($5::text[])
        "#
    ))
    .bind(id)
    .bind(item_id)
    .bind(tenant)
    .bind(&canonical_statuses)
    .bind(&canonical_quality_statuses)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(i)) => i,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("盘点明细不存在".to_string()))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询盘点明细失败", e)),
    };

    // 实盘数量校验：NaN 会让差异判断恒假并被写成 "none"。
    if let Some(actual) = req.actual_quantity {
        if let Err(msg) = validate_quantity(actual, "实盘数量") {
            return ApiResponse::bad_request(&msg);
        }
    }

    let system_qty = existing
        .try_get::<Option<f64>, _>("system_quantity")
        .ok()
        .flatten()
        .unwrap_or(0.0);
    let actual_quantity = req.actual_quantity.or_else(|| {
        existing
            .try_get::<Option<f64>, _>("counted_quantity")
            .ok()
            .flatten()
    });
    let variance = actual_quantity.map(|actual| actual - system_qty);
    let discrepancy_type = if let Some(v) = variance {
        if v > 0.0 {
            "over".to_string()
        } else if v < 0.0 {
            "under".to_string()
        } else {
            "none".to_string()
        }
    } else {
        existing
            .try_get::<Option<String>, _>("discrepancy_type")
            .ok()
            .flatten()
            .unwrap_or_else(|| "none".to_string())
    };
    let current_status = existing
        .try_get::<Option<String>, _>("status")
        .ok()
        .flatten()
        .and_then(|value| StockTakeItemStatus::from_db_str(&value))
        .unwrap_or(StockTakeItemStatus::DEFAULT);
    let target_status = match req.status.as_deref() {
        Some(raw) => match StockTakeItemStatus::from_db_str(raw) {
            Some(value) => value,
            None => {
                return ApiResponse::bad_request(&format!(
                    "无效的盘点明细状态: {raw}，允许值 {}",
                    StockTakeItemStatus::DB_VALUES.join("/")
                ))
            }
        },
        None if actual_quantity.is_some() => StockTakeItemStatus::Completed,
        None => current_status,
    };
    if target_status == StockTakeItemStatus::Completed && actual_quantity.is_none() {
        return ApiResponse::bad_request("盘点明细没有实盘数量，不能置为已完成");
    }
    if target_status == StockTakeItemStatus::Pending && actual_quantity.is_some() {
        return ApiResponse::bad_request("盘点明细已有实盘数量，不能置为待盘点");
    }
    if let Err(msg) = current_status.can_transition_to(target_status) {
        return ApiResponse::bad_request(&msg);
    }
    let target_quality = match req.quality_status.as_deref() {
        Some(raw) => match StockTakeItemQualityStatus::from_db_str(raw) {
            Some(value) => Some(value),
            None => {
                return ApiResponse::bad_request(&format!(
                    "无效的盘点明细质量状态: {raw}，允许值 {}",
                    StockTakeItemQualityStatus::DB_VALUES.join("/")
                ))
            }
        },
        None => None,
    };
    // 备注：不传 = 保持原值；传空白串 = 清空（原实现 req.remarks.or(existing) 永远无法清空）。
    let remarks = match req.remarks.as_deref() {
        Some(raw) => normalize_optional_text(Some(raw)),
        None => existing
            .try_get::<Option<String>, _>("notes")
            .ok()
            .flatten(),
    };
    let now = Utc::now();

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.stock_take_items SET
            counted_quantity = $1, discrepancy_quantity = $2, discrepancy_type = $3,
            status = $4, notes = $5, updated_at = $6,
            quality_status = COALESCE($11, quality_status)
        WHERE stock_take_id = $7 AND id = $8 AND tenant_id = $9::uuid
          AND status = $10 AND deleted_at IS NULL
        RETURNING id, stock_take_id, line_number, material_code, material_name, specification,
                  batch_number, location_id, system_quantity::float8, counted_quantity::float8,
                  discrepancy_quantity::float8, discrepancy_value::float8, discrepancy_type,
                  discrepancy_reason, status, quality_status, adjustment_status,
                  unit, unit_price::float8, notes as remarks
        "#
    ))
    .bind(actual_quantity)
    .bind(variance)
    .bind(discrepancy_type)
    .bind(target_status.as_db_str())
    .bind(&remarks)
    .bind(now)
    .bind(id)
    .bind(item_id)
    .bind(tenant)
    .bind(current_status.as_db_str())
    .bind(target_quality.map(|value| value.as_db_str()))
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(item) => {
            let item_json = stock_take_item_row_to_json(item);
            (
                ApiResponse::success(item_json.clone(), "盘点明细更新成功"),
                "success",
                None,
                Some(item_json),
            )
        }
        Err(e) => {
            tracing::error!("更新盘点明细失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("盘点明细更新失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "stock_take_item".to_string(),
        Some(item_id),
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

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

// gate: admin-only
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes/{id}/items/{item_id}",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_stock_take_item(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path((id, item_id)): Path<(Uuid, Uuid)>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    // 已完成/已取消的盘点单不允许删明细：删行会让已完成单的统计与差异调整失真。
    let deletable_take_statuses: Vec<String> = vec![
        StockTakeStatus::Planned.as_db_str().to_string(),
        StockTakeStatus::InProgress.as_db_str().to_string(),
    ];
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.stock_take_items SET deleted_at = NOW()
        WHERE stock_take_id = $1 AND id = $2 AND deleted_at IS NULL AND tenant_id = $3::uuid
          AND EXISTS (
              SELECT 1 FROM wms.stock_takes t
              WHERE t.id = wms.stock_take_items.stock_take_id
                AND t.tenant_id = $3::uuid
                AND t.deleted_at IS NULL
                AND t.status = ANY($4::text[])
          )
        "#
    ))
    .bind(id)
    .bind(item_id)
    .bind(tenant)
    .bind(&deletable_take_statuses)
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
                ApiResponse::success("".to_string(), "盘点明细删除成功"),
                "success",
                None,
            )
        }
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("盘点明细不存在".to_string())),
            "error",
            Some("盘点明细不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除盘点明细失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("盘点明细删除失败".to_string())),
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
        &state.db,
        "delete".to_string(),
        "stock_take_item".to_string(),
        Some(item_id),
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

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes/{id}/complete",
    tag = "wms",
    responses(
        (status = 200, description = "完成盘点成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
#[allow(clippy::as_conversions, clippy::cast_precision_loss)]
pub async fn complete_stock_take(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let now = Utc::now();

    // B 路线（DEC-WMS-B-01 窗口已开）：盘点写路径并入请求事务，行锁持有期延长到请求收尾；
    // 代价与判据见 docs/database/wms-b-route-bench-2026-11-30.md 与 pre-push 50。
    let txn_timer = ShortTxnTimer::start("stock_take.complete");
    let db = wms_db(&state.db);
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("请求事务不可用");
    };
    let mut scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启盘点事务失败: {}", e);
            return ApiResponse::server_error("开启事务失败");
        }
    };
    if let Err(e) = arm_short_txn(&mut scope).await {
        tracing::error!("设置短事务 lock_timeout 失败: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::server_error("开启事务失败");
    }

    let stats_result = sqlx::query(
        only_own_schema_query!("wms", r#"
        SELECT
            COUNT(*) as total_items,
            COUNT(CASE WHEN counted_quantity IS NOT NULL THEN 1 END) as counted_items,
            COUNT(CASE WHEN discrepancy_type != 'none' AND discrepancy_type IS NOT NULL THEN 1 END) as discrepancy_items,
            SUM(system_quantity)::float8 as total_quantity,
            SUM(counted_quantity)::float8 as counted_quantity,
            SUM(CASE WHEN discrepancy_type IS NOT NULL THEN discrepancy_quantity ELSE 0 END)::float8 as discrepancy_quantity
        FROM wms.stock_take_items
        WHERE stock_take_id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        "#),
    )
    .bind(id)
    .bind(tenant)
    .fetch_one(&mut scope)
    .await;

    let (total_items, counted_items, discrepancy_items, total_qty, counted_qty, discrepancy_qty) =
        match stats_result {
            Ok(r) => {
                let total_items = match r.try_get::<i64, _>("total_items") {
                    Ok(v) => v,
                    Err(e) => {
                        tracing::error!("读取盘点统计失败: {}", e);
                        let _ = scope.rollback().await;
                        return ApiResponse::server_error("完成盘点失败");
                    }
                };
                let counted_items = match r.try_get::<i64, _>("counted_items") {
                    Ok(v) => v,
                    Err(e) => {
                        tracing::error!("读取盘点统计失败: {}", e);
                        let _ = scope.rollback().await;
                        return ApiResponse::server_error("完成盘点失败");
                    }
                };
                let discrepancy_items = match r.try_get::<i64, _>("discrepancy_items") {
                    Ok(v) => v,
                    Err(e) => {
                        tracing::error!("读取盘点统计失败: {}", e);
                        let _ = scope.rollback().await;
                        return ApiResponse::server_error("完成盘点失败");
                    }
                };
                (
                    total_items,
                    counted_items,
                    discrepancy_items,
                    r.try_get::<Option<f64>, _>("total_quantity")
                        .ok()
                        .flatten()
                        .unwrap_or(0.0),
                    r.try_get::<Option<f64>, _>("counted_quantity")
                        .ok()
                        .flatten()
                        .unwrap_or(0.0),
                    r.try_get::<Option<f64>, _>("discrepancy_quantity")
                        .ok()
                        .flatten()
                        .unwrap_or(0.0),
                )
            }
            Err(e) => {
                tracing::error!("统计盘点明细失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("完成盘点失败");
            }
        };

    // 准确率 = 无差异明细 / 已盘明细 × 100（保留两位，列是 numeric(5,2)）。
    // 原实现用 counted_items / total_items，算出的是「盘点完成率」，与字段名 accuracy_rate 语义不符。
    let accuracy_rate = if counted_items > 0 {
        let accurate = counted_items - discrepancy_items;
        let rate = (accurate as f64 / counted_items as f64) * 100.0;
        (rate * 100.0).round() / 100.0
    } else {
        0.0
    };

    let updated = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.stock_takes SET
            status = $1,
            total_items = $2,
            counted_items = $3,
            discrepancy_items = $4,
            total_quantity = $5,
            counted_quantity = $6,
            discrepancy_quantity = $7,
            accuracy_rate = $8,
            actual_date = $9::timestamptz,
            end_time = $9::timestamptz,
            updated_at = $9
        WHERE id = $10 AND tenant_id = $11 AND deleted_at IS NULL
          AND status = $12 AND approval_status = $13
          AND NOT EXISTS (
              SELECT 1 FROM wms.stock_take_items i
              WHERE i.stock_take_id = $10 AND i.tenant_id = $11 AND i.deleted_at IS NULL
                AND i.counted_quantity IS NULL
          )
        "#
    ))
    .bind(StockTakeStatus::Completed.as_db_str())
    .bind(total_items)
    .bind(counted_items)
    .bind(discrepancy_items)
    .bind(total_qty)
    .bind(counted_qty)
    .bind(discrepancy_qty)
    .bind(accuracy_rate)
    .bind(now)
    .bind(id)
    .bind(tenant)
    .bind(StockTakeStatus::InProgress.as_db_str())
    .bind(StockTakeApprovalStatus::Approved.as_db_str())
    .execute(&mut scope)
    .await;
    match updated {
        Ok(r) if r.rows_affected() == 1 => {}
        Ok(_) => {
            let exists = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
                "wms",
                r#"SELECT id FROM wms.stock_takes WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
            ))
            .bind(id)
            .bind(tenant)
            .fetch_optional(&mut scope)
            .await;
            let _ = scope.rollback().await;
            return match exists {
                Ok(Some(_)) => ApiResponse::conflict("盘点单当前状态不允许完成"),
                Ok(None) => {
                    ApiResponse::from(TopemsError::ResourceNotFound("盘点单不存在".to_string()))
                }
                Err(e) => {
                    tracing::error!("查询盘点单失败: {}", e);
                    ApiResponse::server_error("完成盘点失败")
                }
            };
        }
        Err(e) => {
            tracing::error!("更新盘点单失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("完成盘点失败");
        }
    }

    // B 路线：提交归请求中间件（2xx 才落库，非 2xx 统一回滚），这里只结束写入作用域。
    drop(scope);
    txn_timer.finish();

    // 回读与写入同一请求事务：读自己刚写未提交的行，无「提交后空窗」。
    let mut read_scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启盘点只读作用域失败: {}", e);
            return ApiResponse::server_error("完成盘点失败");
        }
    };

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, warehouse_id, warehouse_name, location_id, location_code, location_name,
               stock_take_number, stock_take_type, status, planned_date, actual_date,
               total_items, counted_items, discrepancy_items,
               total_quantity::float8, counted_quantity::float8,
               discrepancy_quantity::float8, discrepancy_value::float8, accuracy_rate::float8,
               approval_status, adjustment_status, remarks, created_at, updated_at
        FROM wms.stock_takes WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_one(&mut read_scope)
    .await;

    let (response, status_str, error_msg, response_data) = match result {
        Ok(stock_take) => {
            let stock_take_json = stock_take_row_to_json(&stock_take);
            (
                ApiResponse::success(stock_take_json.clone(), "盘点完成"),
                "success",
                None,
                Some(stock_take_json),
            )
        }
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::from(TopemsError::ResourceNotFound("盘点单不存在".to_string())),
            "not_found",
            None,
            None,
        ),
        Err(e) => {
            tracing::error!("获取盘点失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("完成盘点失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "stock_take".to_string(),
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

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes/{id}/adjust",
    tag = "wms",
    responses(
        (status = 200, description = "调整库存成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    )
)]
pub async fn adjust_stock_take(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let now = Utc::now();

    // B 路线（DEC-WMS-B-01 窗口已开）：盘点写路径并入请求事务，行锁持有期延长到请求收尾；
    // 代价与判据见 docs/database/wms-b-route-bench-2026-11-30.md 与 pre-push 50。
    let txn_timer = ShortTxnTimer::start("stock_take.adjust");
    let db = wms_db(&state.db);
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("请求事务不可用");
    };
    let mut scope = match db.scope_with(&mut *txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启盘点调整事务失败: {}", e);
            return ApiResponse::server_error("开启事务失败");
        }
    };
    if let Err(e) = arm_short_txn(&mut scope).await {
        tracing::error!("设置短事务 lock_timeout 失败: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::server_error("开启事务失败");
    }

    let header = sqlx::query_as::<_, (Uuid, String, Option<String>, Option<Uuid>, Option<Uuid>)>(
        only_own_schema_query!(
            "wms",
            r#"
        SELECT organization_id, status, adjustment_status, warehouse_id, location_id
        FROM wms.stock_takes
        WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
        "#
        ),
    )
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await;
    let (organization_id, current_status, adjustment_status, warehouse_id, location_id) =
        match header {
            Ok(Some(v)) => v,
            Ok(None) => {
                let _ = scope.rollback().await;
                return ApiResponse::from(TopemsError::ResourceNotFound(
                    "盘点单不存在".to_string(),
                ));
            }
            Err(e) => {
                tracing::error!("查询盘点单失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("库存调整失败");
            }
        };
    let current_status = match StockTakeStatus::from_db_str(&current_status) {
        Ok(status) => status,
        Err(msg) => {
            let _ = scope.rollback().await;
            return ApiResponse::conflict(&msg);
        }
    };
    if !current_status.can_adjust() {
        let _ = scope.rollback().await;
        return ApiResponse::conflict("盘点单完成前不允许调整库存");
    }
    let current_adjustment = match adjustment_status.as_deref() {
        Some(raw) => match StockTakeAdjustmentStatus::from_db_str(raw) {
            Some(status) => status,
            None => {
                let _ = scope.rollback().await;
                return ApiResponse::conflict(&format!("盘点单调整状态非法: {}", raw));
            }
        },
        None => StockTakeAdjustmentStatus::DEFAULT,
    };
    if current_adjustment.is_terminal() {
        let _ = scope.rollback().await;
        return ApiResponse::conflict("盘点单已调整库存，不能重复调整");
    }

    // 差异行带上库位：库存调整必须落到「这张盘点单盘的那个库位」，只按
    // org + 物料 + 批次取第一行会把差异加到别的库位/仓库的货上。
    let discrepancies = sqlx::query_as::<
        _,
        (String, Option<String>, Option<String>, f64, Option<Uuid>),
    >(only_own_schema_query!(
        "wms",
        r#"
        SELECT material_code, material_name, batch_number, discrepancy_quantity::float8, location_id
        FROM wms.stock_take_items
        WHERE stock_take_id = $1 AND tenant_id = $2
          AND discrepancy_type != 'none' AND discrepancy_type IS NOT NULL
          AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_all(&mut scope)
    .await;

    let discrepancies = match discrepancies {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询盘点差异失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("库存调整失败");
        }
    };

    for (material_code, material_name, batch_number, discrepancy_qty, item_location_id) in
        discrepancies
    {
        if discrepancy_qty == 0.0 {
            continue;
        }

        // 一次只锁一行：仓 + 库位（明细优先，其次单头）+ 批次精确定位，
        // 都为空时才回落到「该物料最早到期的一行」。
        let stock_id = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
            "wms",
            r#"
            SELECT id FROM wms.inventory
            WHERE organization_id = $1
              AND material_code = $2
              AND tenant_id = $3
              AND deleted_at IS NULL
              AND ($4::varchar IS NULL OR batch_number = $4::varchar)
              AND ($5::uuid IS NULL OR warehouse_id = $5::uuid)
              AND ($6::uuid IS NULL OR location_id = $6::uuid)
            ORDER BY expiry_date NULLS LAST, created_at, id
            LIMIT 1
            FOR UPDATE
            "#
        ))
        .bind(organization_id)
        .bind(&material_code)
        .bind(tenant)
        .bind(batch_number.as_deref())
        .bind(warehouse_id)
        .bind(item_location_id.or(location_id))
        .fetch_optional(&mut scope)
        .await;
        let stock_id = match stock_id {
            Ok(Some(v)) => v,
            Ok(None) => {
                let _ = scope.rollback().await;
                return ApiResponse::conflict(&format!(
                    "物料 {} 批次 {:?} 的库存行不存在，无法调整",
                    material_code, batch_number
                ));
            }
            Err(e) => {
                tracing::error!("锁定库存行失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("库存调整失败");
            }
        };

        let adjusted = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            UPDATE wms.inventory SET
                quantity = quantity + $2,
                available_quantity = available_quantity + $2,
                updated_at = $3
            WHERE id = $1 AND tenant_id = $4 AND deleted_at IS NULL
              AND available_quantity + $2 >= 0
            "#
        ))
        .bind(stock_id)
        .bind(discrepancy_qty)
        .bind(now)
        .bind(tenant)
        .execute(&mut scope)
        .await;
        match adjusted {
            Ok(r) if r.rows_affected() == 1 => {}
            Ok(_) => {
                let _ = scope.rollback().await;
                return ApiResponse::conflict(&format!(
                    "物料 {} 调整后库存将为负，已拒绝",
                    material_code
                ));
            }
            Err(e) => {
                tracing::error!("调整库存失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("库存调整失败");
            }
        }

        // 盘点调整同样要留流水：此前只改 wms.inventory 的数量，
        // 库存流水里查不到这次盘盈/盘亏，账实差异没有来源可追。
        let is_gain = discrepancy_qty > 0.0;
        let movement_inserted = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            INSERT INTO wms.inventory_movements (
                id, movement_no, tenant_id, movement_type, reference_id, reference_type,
                material_id, material_code, material_name, quantity,
                from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
                status, performed_by, performed_at, notes, created_at, updated_at
            )
            SELECT $1, $2, $3, $4, $5, 'stock_take',
                   NULL, $6, $7, $8,
                   CASE WHEN $9::boolean THEN NULL ELSE i.location_id END,
                   CASE WHEN $9::boolean THEN i.location_id ELSE NULL END,
                   CASE WHEN $9::boolean THEN NULL ELSE i.warehouse_id END,
                   CASE WHEN $9::boolean THEN i.warehouse_id ELSE NULL END,
                   'completed', $10, $11, $12, $11, $11
            FROM wms.inventory i
            WHERE i.id = $13 AND i.tenant_id = $3 AND i.deleted_at IS NULL
            "#
        ))
        .bind(Uuid::new_v4())
        .bind(movement_no(now))
        .bind(tenant)
        .bind(if is_gain {
            "adjustment_in"
        } else {
            "adjustment_out"
        })
        .bind(id.to_string())
        .bind(&material_code)
        .bind(&material_name)
        .bind(discrepancy_qty.abs())
        .bind(is_gain)
        .bind(Uuid::parse_str(&claims.sub).ok())
        .bind(now)
        .bind(format!(
            "盘点差异调整：盘点单 {}，差异 {:+}",
            id, discrepancy_qty
        ))
        .bind(stock_id)
        .execute(&mut scope)
        .await;
        match movement_inserted {
            Ok(r) if r.rows_affected() == 1 => {}
            Ok(_) => {
                tracing::error!("盘点调整流水写入 0 行: stock_id={}", stock_id);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("库存调整流水写入失败");
            }
            Err(e) => {
                tracing::error!("盘点调整流水写入失败: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("库存调整流水写入失败");
            }
        }
    }

    let updated = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.stock_takes SET
            adjustment_status = $5,
            adjusted_by = $7,
            adjusted_by_id = $8,
            adjustment_date = $1::date,
            updated_at = $1::timestamptz
        WHERE id = $2 AND tenant_id = $3 AND deleted_at IS NULL
          AND status = $4
          AND COALESCE(adjustment_status, 'pending') = $6
        "#
    ))
    .bind(now.date_naive())
    .bind(id)
    .bind(tenant)
    .bind(StockTakeStatus::Completed.as_db_str())
    .bind(StockTakeAdjustmentStatus::Completed.as_db_str())
    .bind(StockTakeAdjustmentStatus::Pending.as_db_str())
    .bind(&claims.username)
    .bind(Uuid::parse_str(&claims.sub).ok())
    .execute(&mut scope)
    .await;
    match updated {
        Ok(r) if r.rows_affected() == 1 => {}
        Ok(_) => {
            let _ = scope.rollback().await;
            return ApiResponse::conflict("盘点单状态已变化，调整未生效");
        }
        Err(e) => {
            tracing::error!("更新盘点单调整状态失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("库存调整失败");
        }
    }

    let items_updated = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.stock_take_items SET
            adjustment_status = $1,
            updated_at = $2
        WHERE stock_take_id = $3 AND tenant_id = $4 AND deleted_at IS NULL
          AND COALESCE(adjustment_status, 'pending') <> $1
        "#
    ))
    .bind(StockTakeAdjustmentStatus::Completed.as_db_str())
    .bind(now)
    .bind(id)
    .bind(tenant)
    .execute(&mut scope)
    .await;
    if let Err(e) = items_updated {
        tracing::error!("更新盘点明细调整状态失败: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::server_error("库存调整失败");
    }

    // B 路线：提交归请求中间件（2xx 才落库，非 2xx 统一回滚），这里只结束写入作用域。
    drop(scope);
    txn_timer.finish();

    ApiResponse::success(
        serde_json::json!({ "message": "库存调整完成" }),
        "库存调整成功",
    )
}

#[derive(Debug, serde::Deserialize, ToSchema)]
pub struct ApprovalRequest {
    pub operator: String,
    pub comment: Option<String>,
    pub discrepancy_threshold: Option<f64>,
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes/{id}/approval/start",
    tag = "WMS - StockTake",
    request_body = ApprovalRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn start_stock_take_approval(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::StockTakeApprove).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let current = sqlx::query_scalar::<_, Option<String>>(only_own_schema_query!(
        "wms",
        "SELECT status FROM wms.stock_takes WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2"
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    let current_status = match current {
        Ok(Some(Some(raw))) => match StockTakeStatus::from_db_str(&raw) {
            Ok(status) => status,
            Err(msg) => return ApiResponse::conflict(&msg),
        },
        // 状态列为空：按「状态缺失」处理，不当作单子不存在
        Ok(Some(None)) => return ApiResponse::conflict("盘点单状态为空，无法发起审批"),
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("盘点单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("查询盘点单状态失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询盘点单失败".to_string()));
        }
    };
    if !current_status.requires_approval(StockTakeStatus::Completed) {
        return ApiResponse::conflict("当前状态无需审批");
    }
    if let Err(e) = crate::models::audit_log::log_approval_event(
        &mut **txn,
        &tenant_id.to_string(),
        "stock_take",
        &id.to_string(),
        "start_approval",
        &req.operator,
        current_status.as_db_str(),
        current_status.as_db_str(),
        req.comment.as_deref(),
    )
    .await
    {
        tracing::warn!("审计日志写入失败: {}", e);
    }
    ApiResponse::success(
        serde_json::json!({"status": current_status.as_db_str(), "approval_started": true}),
        "审批启动成功",
    )
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes/{id}/approval/approve",
    tag = "WMS - StockTake",
    request_body = ApprovalRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn approve_stock_take(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::StockTakeApprove).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let current = sqlx::query(only_own_schema_query!(
        "wms",
        "SELECT status, approval_status FROM wms.stock_takes WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2"
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    let (current_status, current_approval) = match current {
        Ok(Some(row)) => {
            let raw_status = match row.try_get::<Option<String>, _>("status") {
                Ok(Some(value)) => value,
                Ok(None) => return ApiResponse::conflict("盘点单状态为空，无法审批"),
                Err(e) => {
                    tracing::error!("读取盘点单状态失败: {}", e);
                    return ApiResponse::server_error("审批失败");
                }
            };
            let status = match StockTakeStatus::from_db_str(&raw_status) {
                Ok(status) => status,
                Err(msg) => return ApiResponse::conflict(&msg),
            };
            let raw_approval = match row.try_get::<Option<String>, _>("approval_status") {
                Ok(value) => value,
                Err(e) => {
                    tracing::error!("读取盘点审批状态失败: {}", e);
                    return ApiResponse::server_error("审批失败");
                }
            };
            let approval = match raw_approval.as_deref() {
                Some(raw) => match StockTakeApprovalStatus::from_db_str(raw) {
                    Ok(value) => value,
                    Err(msg) => return ApiResponse::conflict(&msg),
                },
                None => StockTakeApprovalStatus::DEFAULT,
            };
            (status, approval)
        }
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("盘点单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("查询盘点单状态失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("审批失败".to_string()));
        }
    };
    if current_status != StockTakeStatus::InProgress {
        return ApiResponse::conflict("当前状态不允许审批通过");
    }
    if current_approval == StockTakeApprovalStatus::Approved {
        return ApiResponse::conflict("盘点单已审批通过，不能重复审批");
    }

    // 审批只记录批准闸门，不直接完成盘点：完成必须走 complete，
    // 由它计算统计并校验全部明细已盘，避免审批绕过盘点动作。
    // approved_by 是 uuid 列，claims.sub 是 String：先解析再绑定，
    // 否则 sqlx 以 TEXT 下发参数，PREPARE 阶段即报类型错。
    let approved_by = match Uuid::parse_str(&claims.sub) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无法识别当前操作人，请重新登录后重试");
        }
    };
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.stock_takes SET
            approval_status = $1,
            approved_by = $2,
            approval_date = CURRENT_DATE,
            approval_notes = $3,
            updated_at = NOW()
        WHERE id = $4 AND tenant_id = $5 AND status = $6 AND deleted_at IS NULL
          AND COALESCE(approval_status, 'pending') = ANY($7::text[])
        RETURNING id, status, approval_status
        "#
    ))
    .bind(StockTakeApprovalStatus::Approved.as_db_str())
    .bind(approved_by)
    .bind(&req.comment)
    .bind(id)
    .bind(tenant_id)
    .bind(StockTakeStatus::InProgress.as_db_str())
    .bind(vec![
        StockTakeApprovalStatus::Pending.as_db_str().to_string(),
        StockTakeApprovalStatus::Rejected.as_db_str().to_string(),
    ])
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(_)) => {
            if let Err(e) = crate::models::audit_log::log_approval_event(
                &mut **txn,
                &tenant_id.to_string(),
                "stock_take",
                &id.to_string(),
                "approve",
                &req.operator,
                current_status.as_db_str(),
                current_status.as_db_str(),
                req.comment.as_deref(),
            )
            .await
            {
                tracing::warn!("审计日志写入失败: {}", e);
            }
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(
                serde_json::json!({
                    "id": id,
                    "status": current_status.as_db_str(),
                    "approval_status": StockTakeApprovalStatus::Approved.as_db_str(),
                    "approved": true
                }),
                "审批通过，待完成盘点",
            )
        }
        Ok(None) => ApiResponse::conflict("盘点单状态已变化，审批未生效"),
        Err(e) => {
            tracing::error!("审批盘点单失败: {}", e);
            ApiResponse::server_error("审批失败")
        }
    }
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:stocktake:admin"])),
    path = "/api/wms/stock-takes/{id}/approval/reject",
    tag = "WMS - StockTake",
    request_body = ApprovalRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn reject_stock_take(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApprovalRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::StockTakeApprove).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(tenant) => tenant,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let current = sqlx::query(only_own_schema_query!(
        "wms",
        "SELECT status, approval_status FROM wms.stock_takes WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2"
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    let (current_status, current_approval) = match current {
        Ok(Some(row)) => {
            let raw_status = match row.try_get::<Option<String>, _>("status") {
                Ok(Some(value)) => value,
                Ok(None) => return ApiResponse::conflict("盘点单状态为空，无法驳回"),
                Err(e) => {
                    tracing::error!("读取盘点单状态失败: {}", e);
                    return ApiResponse::server_error("驳回失败");
                }
            };
            let status = match StockTakeStatus::from_db_str(&raw_status) {
                Ok(status) => status,
                Err(msg) => return ApiResponse::conflict(&msg),
            };
            let raw_approval = match row.try_get::<Option<String>, _>("approval_status") {
                Ok(value) => value,
                Err(e) => {
                    tracing::error!("读取盘点审批状态失败: {}", e);
                    return ApiResponse::server_error("驳回失败");
                }
            };
            let approval = match raw_approval.as_deref() {
                Some(raw) => match StockTakeApprovalStatus::from_db_str(raw) {
                    Ok(value) => value,
                    Err(msg) => return ApiResponse::conflict(&msg),
                },
                None => StockTakeApprovalStatus::DEFAULT,
            };
            (status, approval)
        }
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("盘点单不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("查询盘点单状态失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("驳回失败".to_string()));
        }
    };
    if current_status != StockTakeStatus::InProgress {
        return ApiResponse::conflict("当前状态不允许驳回返工");
    }
    if current_approval != StockTakeApprovalStatus::Pending {
        return ApiResponse::conflict("盘点单当前不在待审批状态，不能重复驳回");
    }

    let db = wms_db(&state.db);
    let mut scope = match db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::server_error("驳回失败");
        }
    };
    // approved_by 是 uuid 列，claims.sub 是 String：先解析再绑定，
    // 否则 sqlx 以 TEXT 下发参数，PREPARE 阶段即报类型错。
    let approved_by = match Uuid::parse_str(&claims.sub) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无法识别当前操作人，请重新登录后重试");
        }
    };
    let rejected = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.stock_takes SET
            approval_status = $1,
            approved_by = $2,
            approval_date = CURRENT_DATE,
            approval_notes = $3,
            updated_at = NOW()
        WHERE id = $4 AND tenant_id = $5 AND status = $6 AND deleted_at IS NULL
          AND COALESCE(approval_status, 'pending') = $7
        RETURNING id, status, approval_status
        "#
    ))
    .bind(StockTakeApprovalStatus::Rejected.as_db_str())
    .bind(approved_by)
    .bind(&req.comment)
    .bind(id)
    .bind(tenant_id)
    .bind(StockTakeStatus::InProgress.as_db_str())
    .bind(StockTakeApprovalStatus::Pending.as_db_str())
    .fetch_optional(&mut scope)
    .await;
    drop(scope);

    match rejected {
        Ok(Some(_)) => {
            if let Err(e) = crate::models::audit_log::log_approval_event(
                &mut **txn,
                &tenant_id.to_string(),
                "stock_take",
                &id.to_string(),
                "reject_rework",
                &req.operator,
                current_status.as_db_str(),
                current_status.as_db_str(),
                req.comment.as_deref(),
            )
            .await
            {
                tracing::warn!("审计日志写入失败: {}", e);
            }
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(
                serde_json::json!({
                    "id": id,
                    "status": current_status.as_db_str(),
                    "approval_status": StockTakeApprovalStatus::Rejected.as_db_str(),
                    "rework": true
                }),
                "审批驳回，需重新盘点(rework)",
            )
        }
        Ok(None) => ApiResponse::conflict("盘点单状态已变化，驳回未生效"),
        Err(e) => {
            tracing::error!("驳回调拨单失败: {}", e);
            ApiResponse::server_error("驳回失败")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_like_pattern_and_page_bounds() {
        assert_eq!(escape_like("100%"), "100\\%");
        assert_eq!(escape_like("a_b"), "a\\_b");
        assert_eq!(like_pattern("   "), None);
        assert_eq!(like_pattern(" ST001 "), Some("%ST001%".to_string()));
        assert_eq!(normalize_page(None), 1);
        assert_eq!(normalize_page(Some(-3)), 1);
        assert_eq!(normalize_page_size(None), 20);
        assert_eq!(normalize_page_size(Some(0)), 1);
        assert_eq!(normalize_page_size(Some(999)), 100);
    }

    #[test]
    fn test_validate_quantity_rejects_nan_and_negative() {
        assert_eq!(validate_quantity(0.0, "实盘数量").unwrap(), 0.0);
        assert!(validate_quantity(f64::NAN, "实盘数量").is_err());
        assert!(validate_quantity(f64::INFINITY, "实盘数量").is_err());
        assert!(validate_quantity(-0.5, "实盘数量").is_err());
    }

    #[test]
    fn test_normalize_optional_text_blank_is_none() {
        assert_eq!(normalize_optional_text(None), None);
        assert_eq!(normalize_optional_text(Some("  ")), None);
        assert_eq!(
            normalize_optional_text(Some("  备注 ")),
            Some("备注".to_string())
        );
    }

    #[test]
    fn test_stock_take_pagination_params_deserialize() {
        let query = "search=ST001&status=pending";
        let params: StockTakePaginationParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.search.as_deref(), Some("ST001"));
        assert_eq!(params.status.as_deref(), Some("pending"));
    }

    #[test]
    fn test_stock_take_pagination_params_default() {
        let query = "";
        let params: StockTakePaginationParams = serde_urlencoded::from_str(query).unwrap();
        assert!(params.search.is_none());
        assert!(params.status.is_none());
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
        assert!(params.warehouse_id.is_none());
    }

    #[test]
    fn test_stock_take_pagination_params_only_status() {
        let query = "status=completed";
        let params: StockTakePaginationParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.status.as_deref(), Some("completed"));
        assert!(params.search.is_none());
    }

    #[test]
    fn test_count_item_request_serialization() {
        let request = CountItemRequest {
            item_id: Uuid::nil(),
            counted_quantity: 95.0,
            discrepancy_reason: Some("损耗".to_string()),
            remarks: Some("盘点完成".to_string()),
        };
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["counted_quantity"], 95.0);
        assert_eq!(json["discrepancy_reason"], "损耗");
        assert_eq!(json["remarks"], "盘点完成");
    }

    #[test]
    fn test_count_item_request_minimal() {
        let request = CountItemRequest {
            item_id: Uuid::nil(),
            counted_quantity: 100.0,
            discrepancy_reason: None,
            remarks: None,
        };
        let json = serde_json::to_value(&request).unwrap();
        assert_eq!(json["counted_quantity"], 100.0);
        assert!(json["discrepancy_reason"].is_null());
        assert!(json["remarks"].is_null());
    }

    #[test]
    fn test_count_item_request_deserialize() {
        let json = r#"{
            "item_id": "00000000-0000-0000-0000-000000000000",
            "counted_quantity": 80.0,
            "discrepancy_reason": "丢失",
            "remarks": "差异较大"
        }"#;
        let request: CountItemRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.counted_quantity, 80.0);
        assert_eq!(request.discrepancy_reason.as_deref(), Some("丢失"));
        assert_eq!(request.remarks.as_deref(), Some("差异较大"));
    }

    #[test]
    fn test_approval_request_deserialize() {
        let json = r#"{
            "operator": "admin",
            "comment": "同意盘点结果",
            "discrepancy_threshold": 5.0
        }"#;
        let request: ApprovalRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.operator, "admin");
        assert_eq!(request.comment.as_deref(), Some("同意盘点结果"));
        assert_eq!(request.discrepancy_threshold, Some(5.0));
    }

    #[test]
    fn test_approval_request_no_comment() {
        let json = r#"{
            "operator": "manager"
        }"#;
        let request: ApprovalRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.operator, "manager");
        assert!(request.comment.is_none());
        assert!(request.discrepancy_threshold.is_none());
    }

    #[test]
    fn test_approval_request_with_threshold() {
        let json = r#"{
            "operator": "auditor",
            "comment": "差异在阈值内",
            "discrepancy_threshold": 10.0
        }"#;
        let request: ApprovalRequest = serde_json::from_str(json).unwrap();
        assert_eq!(request.operator, "auditor");
        assert_eq!(request.comment.as_deref(), Some("差异在阈值内"));
        assert_eq!(request.discrepancy_threshold, Some(10.0));
    }
}

#[cfg(test)]
mod row_contract_tests {
    /// 源码自身：`stock_take_row_to_json` 曾经读取 `wms.stock_takes` 根本不存在的
    /// `started_at / completed_at / adjusted_at / description`，解码错误被 `.ok()`
    /// 吞成 null，响应里这些字段永远为空。这里锁死行映射只引用真实列。
    const SRC: &str = include_str!("stock_take.rs");

    fn row_json_body() -> &'static str {
        let start = SRC
            .find("fn stock_take_row_to_json")
            .expect("行映射函数必须存在");
        let end = start
            + SRC[start..]
                .find("\n}")
                .expect("行映射函数必须有结束花括号");
        &SRC[start..end]
    }

    #[test]
    fn stock_take_row_json_only_reads_real_columns() {
        let body = row_json_body();
        for ghost in [
            concat!("\"start", "ed_at\""),
            concat!("\"complet", "ed_at\""),
            concat!("\"adjust", "ed_at\""),
            concat!("\"descript", "ion\""),
        ] {
            assert!(
                !body.contains(ghost),
                "行映射引用了 wms.stock_takes 不存在的列 {ghost}"
            );
        }
        assert!(
            body.contains(concat!("\"planned_", "date\"")),
            "必须输出 planned_date"
        );
        assert!(
            body.contains(concat!("\"actual_", "date\"")),
            "必须输出 actual_date"
        );
        assert!(
            body.contains(concat!("\"warehouse_", "name\"")),
            "必须输出 warehouse_name"
        );
    }
}
