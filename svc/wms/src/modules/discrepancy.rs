use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use crate::models::inventory_alert::{
    ApproveDiscrepancyRequest, CreateDiscrepancyRequest, DiscrepancyRecord,
};
use crate::modules::audit::log_audit_event;
use crate::modules::discrepancy_status::DiscrepancyStatus;
use crate::modules::stock_take_adjustment_status::StockTakeAdjustmentStatus;
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::scope::{movement_no, tenant_of, wms_db};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

#[derive(Debug, Deserialize)]
pub struct DiscrepancyQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub stock_take_id: Option<Uuid>,
    pub adjustment_status: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DiscrepancySummary {
    pub total_count: i64,
    pub pending_count: i64,
    pub approved_count: i64,
    pub completed_count: i64,
    pub total_discrepancy: Option<f64>,
}

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route(
            "/discrepancies",
            get(list_discrepancies).post(create_discrepancy),
        )
        .route("/discrepancies/{id}", get(get_discrepancy))
        .route("/discrepancies/{id}/approve", post(approve_discrepancy))
        .route("/discrepancies/{id}/adjust", post(adjust_inventory))
        .route(
            "/discrepancies/process-stock-take/{stock_take_id}",
            post(process_stock_take_discrepancies),
        )
}

/// 获取差异处理列表
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/discrepancies",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "discrepancy"
)]
pub async fn list_discrepancies(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<DiscrepancyQueryParams>,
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

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    let stock_take_id = params.stock_take_id;
    let adjustment_status: Option<String> = match params.adjustment_status.as_deref() {
        Some(raw) if raw != "all" && !raw.trim().is_empty() => {
            match DiscrepancyStatus::from_db_str(raw) {
                Some(status) => Some(status.as_db_str().to_string()),
                None => {
                    return ApiResponse::bad_request(&format!(
                        "无效的差异调整状态: {raw}，允许值 {}",
                        DiscrepancyStatus::DB_VALUES.join("/")
                    ))
                }
            }
        }
        _ => None,
    };
    let canonical_statuses: Vec<String> = DiscrepancyStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();

    let result = sqlx::query_as::<_, DiscrepancyRecord>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id, stock_take_id, stock_take_item_id, inventory_id, material_code, material_name,
               system_quantity, counted_quantity, discrepancy_quantity, discrepancy_type,
               adjustment_quantity, adjustment_status, approved_by, approval_date,
               adjustment_date, reason, notes, created_at, updated_at
        FROM wms.discrepancy_records
        WHERE ($1::uuid IS NULL OR stock_take_id = $1)
          AND ($2::text IS NULL OR adjustment_status = $2)
          AND adjustment_status = ANY($6::text[])
          AND deleted_at IS NULL
          AND tenant_id = $5::uuid
        ORDER BY created_at DESC
        LIMIT $3 OFFSET $4
        "#
    ))
    .bind(stock_take_id)
    .bind(&adjustment_status)
    .bind(page_size)
    .bind(offset)
    .bind(tenant)
    .bind(&canonical_statuses)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(records) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.discrepancy_records
                WHERE ($1::uuid IS NULL OR stock_take_id = $1)
                  AND ($2::text IS NULL OR adjustment_status = $2)
                  AND adjustment_status = ANY($4::text[])
                  AND deleted_at IS NULL
                  AND tenant_id = $3::uuid
                "#
            ))
            .bind(stock_take_id)
            .bind(&adjustment_status)
            .bind(tenant)
            .bind(&canonical_statuses)
            .fetch_one(&mut **txn)
            .await;

            let total = count_result.unwrap_or(0);

            // 统计汇总
            let summary = sqlx::query_as::<_, DiscrepancySummary>(only_own_schema_query!(
                "wms",
                r#"
                SELECT 
                    COUNT(*) as total_count,
                    COALESCE(SUM(CASE WHEN adjustment_status = $4 THEN 1 ELSE 0 END), 0) as pending_count,
                    COALESCE(SUM(CASE WHEN adjustment_status = $5 THEN 1 ELSE 0 END), 0) as approved_count,
                    COALESCE(SUM(CASE WHEN adjustment_status = $6 THEN 1 ELSE 0 END), 0) as completed_count,
                    COALESCE(SUM(discrepancy_quantity), 0)::float8 as total_discrepancy
                FROM wms.discrepancy_records
                WHERE ($1::uuid IS NULL OR stock_take_id = $1)
                  AND ($2::text IS NULL OR adjustment_status = $2)
                  AND adjustment_status = ANY($7::text[])
                  AND deleted_at IS NULL
                  AND tenant_id = $3::uuid
                "#
            ))
            .bind(stock_take_id)
            .bind(&adjustment_status)
            .bind(tenant)
            .bind(DiscrepancyStatus::Pending.as_db_str())
            .bind(DiscrepancyStatus::Approved.as_db_str())
            .bind(DiscrepancyStatus::Completed.as_db_str())
            .bind(&canonical_statuses)
            .fetch_one(&mut **txn)
            .await;

            let summary = match summary {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!("获取差异汇总失败: {}", e);
                    DiscrepancySummary {
                        total_count: 0,
                        pending_count: 0,
                        approved_count: 0,
                        completed_count: 0,
                        total_discrepancy: None,
                    }
                }
            };

            ApiResponse::success(
                serde_json::json!({
                    "records": records,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                    "summary": summary
                }),
                "获取差异处理列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取差异处理列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取差异处理列表失败".to_string()))
        }
    }
}

/// 获取差异处理详情
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:discrepancy:read"])),
    path = "/api/wms/discrepancies/{id}",
    responses((status = 200, description = "Get discrepancy")),
    tag = "wms"
)]
pub async fn get_discrepancy(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<DiscrepancyRecord> {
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

    let canonical_statuses: Vec<String> = DiscrepancyStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();

    let result = sqlx::query_as::<_, DiscrepancyRecord>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id, stock_take_id, stock_take_item_id, inventory_id, material_code, material_name,
               system_quantity, counted_quantity, discrepancy_quantity, discrepancy_type,
               adjustment_quantity, adjustment_status, approved_by, approval_date,
               adjustment_date, reason, notes, created_at, updated_at
        FROM wms.discrepancy_records
        WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid
          AND adjustment_status = ANY($3::text[])
        "#
    ))
    .bind(id)
    .bind(tenant)
    .bind(&canonical_statuses)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(record)) => ApiResponse::success(record, "获取差异处理详情成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound(
            "差异处理记录不存在".to_string(),
        )),
        Err(e) => {
            tracing::error!("获取差异处理详情失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取差异处理详情失败".to_string()))
        }
    }
}

/// 取盘点单组织；单头不存在返回错误消息。
async fn fetch_stock_take_org(
    state: &ApiState,
    txn: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    stock_take_id: Uuid,
    tenant_id: Uuid,
) -> Result<Uuid, String> {
    let mut scope = wms_db(&state.db)
        .scope_with(txn)
        .await
        .map_err(|e| format!("建立 RLS 事务作用域失败: {e}"))?;
    sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
        "wms",
        r#"SELECT org_id FROM wms.stock_takes WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
    ))
    .bind(stock_take_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    .map_err(|e| format!("查询盘点单组织失败: {e}"))?
    .flatten()
    .ok_or_else(|| "盘点单不存在或组织为空".to_string())
}

/// 创建差异处理记录
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:read"])),
    path = "/discrepancies",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "wms"
)]
pub async fn create_discrepancy(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateDiscrepancyRequest>,
) -> ApiResponse<DiscrepancyRecord> {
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

    // 租户绑定对齐新惯例：超管→SQL NULL（公共行），普通用户→claims.tenant_id。
    let tenant_id: Uuid = match claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(t) => t,
        None => return ApiResponse::bad_request("缺少租户上下文（超管需携带 x-tenant-id）"),
    };

    // 盘点明细、盘点单、库存必须同租户；库存按盘点仓库匹配，避免同物料跨仓/跨租户错绑。
    let stock_take_item = sqlx::query_as::<
        _,
        (
            Uuid,
            Uuid,
            String,
            String,
            sqlx::types::BigDecimal,
            Option<sqlx::types::BigDecimal>,
            Option<sqlx::types::BigDecimal>,
            Uuid,
        ),
    >(
        r#"
        SELECT sti.id, sti.stock_take_id, sti.material_code, sti.material_name,
               sti.system_quantity, sti.counted_quantity, sti.discrepancy_quantity,
               i.id AS inventory_id
        FROM wms.stock_take_items sti
        JOIN wms.stock_takes st
          ON st.id = sti.stock_take_id
         AND st.tenant_id = $2
         AND st.deleted_at IS NULL
        JOIN wms.inventory i
          ON i.material_code = sti.material_code
         AND i.tenant_id = $2
         AND i.deleted_at IS NULL
         AND (st.warehouse_id IS NULL OR i.warehouse_id = st.warehouse_id)
        WHERE sti.id = $1
          AND sti.tenant_id = $2
          AND sti.deleted_at IS NULL
        "#,
    )
    .bind(req.stock_take_item_id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    let stock_take_item = match stock_take_item {
        Ok(Some(item)) => item,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "盘点明细不存在或不在当前租户".to_string(),
            ))
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("查询盘点明细失败", e)),
    };

    let discrepancy_type = if req.adjustment_quantity > 0.0 {
        "over"
    } else if req.adjustment_quantity < 0.0 {
        "under"
    } else {
        "none"
    };

    // 差异记录继承盘点单的组织；单头不存在则 409。
    let stock_take_id = stock_take_item.1;
    let org_id = match fetch_stock_take_org(&state, txn, stock_take_id, tenant_id).await {
        Ok(v) => v,
        Err(msg) => return ApiResponse::server_error(&msg),
    };

    let result = sqlx::query_as::<_, DiscrepancyRecord>(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.discrepancy_records (
            id, stock_take_id, stock_take_item_id, inventory_id, material_code, material_name,
            system_quantity, counted_quantity, discrepancy_quantity, discrepancy_type,
            adjustment_quantity, adjustment_status, reason, notes, created_at, updated_at,
            tenant_id, organization_id, org_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $18)
        RETURNING id, tenant_id, stock_take_id, stock_take_item_id, inventory_id, material_code, material_name,
                  system_quantity, counted_quantity, discrepancy_quantity, discrepancy_type,
                  adjustment_quantity, adjustment_status, approved_by, approval_date,
                  adjustment_date, reason, notes, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(stock_take_id)
    .bind(stock_take_item.0)
    .bind(stock_take_item.7)
    .bind(&stock_take_item.2)
    .bind(&stock_take_item.3)
    .bind(stock_take_item.4)
    .bind(stock_take_item.5)
    .bind(stock_take_item.6)
    .bind(discrepancy_type)
    .bind(req.adjustment_quantity)
    .bind(DiscrepancyStatus::DEFAULT.as_db_str())
    .bind(&req.reason)
    .bind(&req.notes)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .bind(org_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(record) => (
            ApiResponse::success(record.clone(), "差异处理记录创建成功"),
            "success",
            None,
        ),
        Err(e) => {
            tracing::error!("创建差异处理记录失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("差异处理记录创建失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(record) = &result {
        serde_json::to_value(record).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "create".to_string(),
        "discrepancy_record".to_string(),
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

/// 审批差异处理
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:write"])),
    path = "/discrepancies/{id}/approve",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "discrepancy"
)]
pub async fn approve_discrepancy(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<ApproveDiscrepancyRequest>,
) -> ApiResponse<DiscrepancyRecord> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let now = Utc::now();
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let approval_status = match req.action.as_str() {
        "approve" => DiscrepancyStatus::Approved,
        "reject" => DiscrepancyStatus::Rejected,
        _ => return ApiResponse::from(TopemsError::ValidationFailed("无效的操作类型".to_string())),
    };

    // approved_by 是 uuid 列，claims.sub 是 String：先解析再绑定，
    // 否则 sqlx 以 TEXT 下发参数，PREPARE 阶段即报类型错。
    let approved_by = match Uuid::parse_str(&claims.sub) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无法识别当前操作人，请重新登录后重试");
        }
    };
    let result = sqlx::query_as::<_, DiscrepancyRecord>(
        only_own_schema_query!("wms", r#"
        UPDATE wms.discrepancy_records SET
            adjustment_status = $2, approved_by = $3, approval_date = $4, notes = COALESCE($5, notes), updated_at = $6
        WHERE id = $1 AND tenant_id = $7::uuid AND adjustment_status = $8 AND deleted_at IS NULL
        RETURNING id, tenant_id, stock_take_id, stock_take_item_id, inventory_id, material_code, material_name,
                  system_quantity, counted_quantity, discrepancy_quantity, discrepancy_type,
                  adjustment_quantity, adjustment_status, approved_by, approval_date,
                  adjustment_date, reason, notes, created_at, updated_at
        "#),
    )
    .bind(id)
    .bind(approval_status.as_db_str())
    .bind(approved_by)
    .bind(now)
    .bind(&req.notes)
    .bind(now)
    .bind(tenant)
    .bind(DiscrepancyStatus::Pending.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(Some(record)) => (
            ApiResponse::success(
                record.clone(),
                &format!(
                    "差异处理{}成功",
                    if req.action == "approve" {
                        "审批通过"
                    } else {
                        "审批拒绝"
                    }
                ),
            ),
            "success",
            None,
        ),
        Ok(None) => (
            ApiResponse::conflict("差异处理记录状态已变化，审批未生效"),
            "error",
            Some("记录不存在或已处理".to_string()),
        ),
        Err(e) => {
            tracing::error!("审批差异处理失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("审批差异处理失败".to_string())),
                "error",
                Some(e.to_string()),
            )
        }
    };

    let response_data = if let Ok(record) = &result {
        serde_json::to_value(record).ok()
    } else {
        None
    };

    log_audit_event(
        &state.db,
        "approve".to_string(),
        "discrepancy_record".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        response_data,
        status.to_string(),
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

/// 执行库存调整
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:write"])),
    path = "/discrepancies/{id}/adjust",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "discrepancy"
)]
pub async fn adjust_inventory(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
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

    let now = Utc::now();
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let canonical_statuses: Vec<String> = DiscrepancyStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();

    // 获取当前租户已审批的差异处理记录
    let record = sqlx::query_as::<_, DiscrepancyRecord>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id, stock_take_id, stock_take_item_id, inventory_id, material_code, material_name,
               system_quantity, counted_quantity, discrepancy_quantity, discrepancy_type,
               adjustment_quantity, adjustment_status, approved_by, approval_date,
               adjustment_date, reason, notes, created_at, updated_at
        FROM wms.discrepancy_records
        WHERE id = $1 AND tenant_id = $2::uuid AND adjustment_status = $3
          AND adjustment_status = ANY($4::text[]) AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .bind(DiscrepancyStatus::Approved.as_db_str())
    .bind(&canonical_statuses)
    .fetch_optional(&mut **txn)
    .await;

    let record = match record {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::conflict("差异处理记录不存在、未审批或不在当前租户"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询差异处理记录失败", e)),
    };

    // 执行库存调整：按主键原子增量，并保证调整后数量与可用量都不为负。
    let adjust_qty = match record.adjustment_quantity {
        Some(v) => {
            use std::str::FromStr;
            match sqlx::types::BigDecimal::from_str(&format!("{:.2}", v)) {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("差异调整量无法转换为数值: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "库存调整数量非法".to_string(),
                    ));
                }
            }
        }
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "差异记录缺少调整数量".to_string(),
            ))
        }
    };

    let adjust_result = sqlx::query(
        r#"
        UPDATE wms.inventory SET
            quantity = quantity + $2,
            available_quantity = available_quantity + $2,
            last_movement_date = $3,
            last_movement_type = 'cycle_count_adjustment',
            movement_count = movement_count + 1,
            updated_at = $3
        WHERE id = $1 AND tenant_id = $4 AND deleted_at IS NULL
          AND quantity + $2 >= 0 AND available_quantity + $2 >= 0
        "#,
    )
    .bind(record.inventory_id)
    .bind(&adjust_qty)
    .bind(now)
    .bind(record.tenant_id)
    .execute(&mut **txn)
    .await;

    match adjust_result {
        Ok(r) if r.rows_affected() == 1 => {}
        Ok(_) => {
            return ApiResponse::conflict("库存调整后数量将为负，已拒绝");
        }
        Err(e) => {
            tracing::error!("库存调整失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("库存调整失败".to_string()));
        }
    }

    // 差异调整必须留流水：此前只改 wms.inventory 的数量与 last_movement_*，
    // 不写 wms.inventory_movements，账实差异在库存流水里查不到来源。
    let adjust_amount = record.adjustment_quantity.unwrap_or(0.0);
    let is_gain = adjust_amount >= 0.0;
    let movement_inserted = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.inventory_movements (
            id, movement_no, tenant_id, movement_type, reference_id, reference_type,
            material_id, material_code, material_name, quantity,
            from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
            status, performed_by, performed_at, notes, created_at, updated_at
        )
        SELECT $1, $2, $3, $4, $5, 'discrepancy_record',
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
    .bind(record.tenant_id)
    .bind(if is_gain {
        "adjustment_in"
    } else {
        "adjustment_out"
    })
    .bind(id.to_string())
    .bind(&record.material_code)
    .bind(&record.material_name)
    .bind(adjust_amount.abs())
    .bind(is_gain)
    .bind(Uuid::parse_str(&claims.sub).ok())
    .bind(now)
    .bind(format!("差异调整：记录 {}，差异 {:+}", id, adjust_amount))
    .bind(record.inventory_id)
    .execute(&mut **txn)
    .await;
    match movement_inserted {
        Ok(r) if r.rows_affected() == 1 => {}
        Ok(_) => {
            tracing::error!(
                "差异调整流水写入 0 行: inventory_id={}",
                record.inventory_id
            );
            return ApiResponse::server_error("库存调整流水写入失败");
        }
        Err(e) => {
            tracing::error!("差异调整流水写入失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("库存调整流水写入失败".to_string()));
        }
    }

    // 更新差异处理记录状态
    let result = sqlx::query_as::<_, DiscrepancyRecord>(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.discrepancy_records SET
            adjustment_status = $4, adjustment_date = $2, updated_at = $2
        WHERE id = $1 AND tenant_id = $3 AND adjustment_status = $5 AND deleted_at IS NULL
        RETURNING id, tenant_id, stock_take_id, stock_take_item_id, inventory_id, material_code, material_name,
                  system_quantity, counted_quantity, discrepancy_quantity, discrepancy_type,
                  adjustment_quantity, adjustment_status, approved_by, approval_date,
                  adjustment_date, reason, notes, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(now)
    .bind(record.tenant_id)
    .bind(DiscrepancyStatus::Completed.as_db_str())
    .bind(DiscrepancyStatus::Approved.as_db_str())
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(record) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            log_audit_event(
                &state.db,
                "adjust".to_string(),
                "discrepancy_record".to_string(),
                Some(id),
                None,
                Some(record.inventory_id.to_string()),
                None,
                None,
                None,
                "success".to_string(),
                None,
                &headers,
            )
            .await;

            ApiResponse::success(
                serde_json::json!({
                    "id": record.id,
                    "adjustment_completed": true
                }),
                "库存调整完成",
            )
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::conflict("差异记录状态已变化，调整未生效"),
        Err(e) => {
            tracing::error!("更新差异处理状态失败: {}", e);
            ApiResponse::from(TopemsError::Internal("库存调整失败".to_string()))
        }
    }
}

/// 批量处理盘点差异（从盘点单自动生成差异记录）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:write"])),
    path = "/discrepancies/process-stock-take/{stock_take_id}",
    params(
("stock_take_id" = String, Path, description = "stock_take_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "discrepancy"
)]
pub async fn process_stock_take_discrepancies(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(stock_take_id): Path<Uuid>,
    headers: HeaderMap,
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

    let now = Utc::now();
    // 租户绑定对齐新惯例：超管→SQL NULL（公共行），普通用户→claims.tenant_id。
    let tenant_id: Uuid = match claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
    {
        Some(t) => t,
        None => return ApiResponse::bad_request("缺少租户上下文（超管需携带 x-tenant-id）"),
    };
    let org_id = match fetch_stock_take_org(&state, txn, stock_take_id, tenant_id).await {
        Ok(v) => v,
        Err(msg) => return ApiResponse::server_error(&msg),
    };

    // 获取盘点单中已完成、且有差异、尚未生成差异记录的全部明细；
    // 明细、盘点单、库存必须同租户，库存按盘点仓库匹配。
    let items = sqlx::query_as::<
        _,
        (
            Uuid,
            Uuid,
            String,
            String,
            sqlx::types::BigDecimal,
            Option<sqlx::types::BigDecimal>,
            Option<sqlx::types::BigDecimal>,
            Uuid,
        ),
    >(
        r#"
        SELECT sti.id, sti.stock_take_id, sti.material_code, sti.material_name,
               sti.system_quantity, sti.counted_quantity, sti.discrepancy_quantity,
               i.id AS inventory_id
        FROM wms.stock_take_items sti
        JOIN wms.stock_takes st
          ON st.id = sti.stock_take_id
         AND st.tenant_id = $2
         AND st.deleted_at IS NULL
        JOIN wms.inventory i
          ON i.material_code = sti.material_code
         AND i.tenant_id = $2
         AND i.deleted_at IS NULL
         AND (st.warehouse_id IS NULL OR i.warehouse_id = st.warehouse_id)
        WHERE sti.stock_take_id = $1
          AND sti.tenant_id = $2
          AND sti.deleted_at IS NULL
          AND sti.adjustment_status = $3
          AND sti.discrepancy_quantity != 0
          AND NOT EXISTS (
              SELECT 1 FROM wms.discrepancy_records d
              WHERE d.stock_take_item_id = sti.id AND d.deleted_at IS NULL
          )
        "#,
    )
    .bind(stock_take_id)
    .bind(tenant_id)
    .bind(StockTakeAdjustmentStatus::Completed.as_db_str())
    .fetch_all(&mut **txn)
    .await;

    let items = match items {
        Ok(items) => items,
        Err(e) => return ApiResponse::from(TopemsError::internal("查询盘点明细失败", e)),
    };

    let mut created_count = 0;
    let mut results: Vec<serde_json::Value> = Vec::new();

    for item in items {
        let discrepancy_id = Uuid::new_v4();
        let discrepancy_q = item
            .6
            .as_ref()
            .and_then(|b| b.to_string().parse::<f64>().ok())
            .unwrap_or(0.0);
        let discrepancy_type = if discrepancy_q > 0.0 { "over" } else { "under" };

        let create_result = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
            "wms",
            r#"
            INSERT INTO wms.discrepancy_records (
                id, stock_take_id, stock_take_item_id, inventory_id, material_code, material_name,
                system_quantity, counted_quantity, discrepancy_quantity, discrepancy_type,
                adjustment_quantity, adjustment_status, created_at, updated_at, tenant_id,
                organization_id, org_id
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $13, $14, $14, $15)
            RETURNING id
            "#
        ))
        .bind(discrepancy_id)
        .bind(item.1)
        .bind(item.0)
        .bind(item.7)
        .bind(&item.2)
        .bind(&item.3)
        .bind(&item.4)
        .bind(&item.5)
        .bind(&item.6)
        .bind(discrepancy_type)
        .bind(&item.6)
        .bind(DiscrepancyStatus::DEFAULT.as_db_str())
        .bind(now)
        .bind(tenant_id)
        .bind(org_id)
        .fetch_one(&mut **txn)
        .await;

        if create_result.is_ok() {
            created_count += 1;
            results.push(serde_json::json!({
                "discrepancy_id": discrepancy_id,
                "material_code": item.2,
                "material_name": item.3,
                "discrepancy_quantity": item.6
            }));
        }
    }

    log_audit_event(
        &state.db,
        "process".to_string(),
        "stock_take_discrepancies".to_string(),
        Some(stock_take_id),
        None,
        None,
        None,
        None,
        None,
        "success".to_string(),
        None,
        &headers,
    )
    .await;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(
        serde_json::json!({
            "created_count": created_count,
            "results": results
        }),
        &format!("成功生成 {} 个差异处理记录", created_count),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_discrepancy_query_params_deserialize() {
        let query = "adjustment_status=pending";
        let params: DiscrepancyQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.adjustment_status.as_deref(), Some("pending"));
    }

    #[test]
    fn test_discrepancy_query_params_approved() {
        let query = "adjustment_status=approved";
        let params: DiscrepancyQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.adjustment_status.as_deref(), Some("approved"));
    }

    #[test]
    fn test_discrepancy_query_params_default() {
        let query = "";
        let params: DiscrepancyQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
        assert!(params.stock_take_id.is_none());
        assert!(params.adjustment_status.is_none());
    }

    #[test]
    fn test_discrepancy_query_params_all_fields() {
        let query = "page=1&page_size=20&adjustment_status=rejected";
        let params: DiscrepancyQueryParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.page, Some(1));
        assert_eq!(params.page_size, Some(20));
        assert_eq!(params.adjustment_status.as_deref(), Some("rejected"));
        assert!(params.stock_take_id.is_none());
    }
}
