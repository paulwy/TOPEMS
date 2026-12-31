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

/// 差异处理域权限：模块级 `wms:read` / `wms:write`（含 `wms:admin`、superuser）
/// 与子域码 `wms:discrepancy:read` / `wms:discrepancy:create` 都放行。
/// 只认模块级码会让「只授了差异子域」的角色在注解写着 discrepancy 码的端点上 403。
async fn require_discrepancy_permission<T>(
    state: &ApiState,
    claims: &Claims,
    write: bool,
) -> Result<(), ApiResponse<T>> {
    let module_perm = if write {
        ModulePermission::InventoryWrite
    } else {
        ModulePermission::InventoryRead
    };
    match check_permission(&state.db, claims, &module_perm).await {
        Ok(()) => Ok(()),
        Err(rejected) => {
            let scope_code = if write {
                "wms:discrepancy:create"
            } else {
                "wms:discrepancy:read"
            };
            if claims.has_permission(scope_code) {
                Ok(())
            } else {
                Err(rejected.0)
            }
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct DiscrepancyQueryParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub stock_take_id: Option<Uuid>,
    pub adjustment_status: Option<String>,
}

/// 调账请求体。前端一直会传（`apps/web/src/api/wms/discrepancy.ts`：
/// `adjust(id, { adjustment_quantity, reason })`），但 handler 原来不解析，
/// 传了等于被静默丢弃。
#[derive(Debug, Clone, Deserialize)]
pub struct AdjustDiscrepancyRequest {
    pub adjustment_quantity: Option<f64>,
    pub reason: Option<String>,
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
    security(("BearerAuth" = ["wms:discrepancy:read"])),
    path = "/api/wms/discrepancies",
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
    if let Err(rejected) =
        require_discrepancy_permission::<serde_json::Value>(&state, &claims, false).await
    {
        return rejected;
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
    // 不再用 `adjustment_status = ANY(规范集)` 过滤：表上没有 CHECK，
    // 历史值（如 adjusted）或 NULL 的行会被整行藏掉，列表里既看不到也处理不了。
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
                  AND deleted_at IS NULL
                  AND tenant_id = $3::uuid
                "#
            ))
            .bind(stock_take_id)
            .bind(&adjustment_status)
            .bind(tenant)
            .fetch_one(&mut **txn)
            .await;

            // 计数失败不能当 0：否则前端拿到「有数据但 total=0」的空分页。
            let total = match count_result {
                Ok(total) => total,
                Err(e) => {
                    tracing::error!("统计差异记录数量失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "统计差异记录数量失败".to_string(),
                    ));
                }
            };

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
            .fetch_one(&mut **txn)
            .await;

            // 汇总失败不能回一份全 0：前端会把「有差异」显示成 0。
            let summary = match summary {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!("获取差异汇总失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "获取差异汇总失败".to_string(),
                    ));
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
    if let Err(rejected) =
        require_discrepancy_permission::<DiscrepancyRecord>(&state, &claims, false).await
    {
        return rejected;
    }

    let result = sqlx::query_as::<_, DiscrepancyRecord>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, tenant_id, stock_take_id, stock_take_item_id, inventory_id, material_code, material_name,
               system_quantity, counted_quantity, discrepancy_quantity, discrepancy_type,
               adjustment_quantity, adjustment_status, approved_by, approval_date,
               adjustment_date, reason, notes, created_at, updated_at
        FROM wms.discrepancy_records
        WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid
        "#
    ))
    .bind(id)
    .bind(tenant)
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
    security(("BearerAuth" = ["wms:discrepancy:read"])),
    path = "/api/wms/discrepancies",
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
    if let Err(rejected) =
        require_discrepancy_permission::<DiscrepancyRecord>(&state, &claims, true).await
    {
        return rejected;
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
            Option<Uuid>,
            i64,
        ),
    >(
        r#"
        SELECT sti.id, sti.stock_take_id, sti.material_code, sti.material_name,
               sti.system_quantity, sti.counted_quantity, sti.discrepancy_quantity,
               inv.inventory_id, inv.inventory_count
        FROM wms.stock_take_items sti
        JOIN wms.stock_takes st
          ON st.id = sti.stock_take_id
         AND st.tenant_id = $2
         AND st.deleted_at IS NULL
        LEFT JOIN LATERAL (
            SELECT (array_agg(i.id ORDER BY i.created_at))[1] AS inventory_id,
                   COUNT(*) AS inventory_count
            FROM wms.inventory i
            WHERE i.material_code = sti.material_code
              AND i.tenant_id = $2
              AND i.deleted_at IS NULL
              AND (st.warehouse_id IS NULL OR i.warehouse_id = st.warehouse_id)
              AND (sti.batch_number IS NULL OR i.batch_number = sti.batch_number)
              AND (sti.lot_number IS NULL OR i.lot_number = sti.lot_number)
              AND (sti.serial_number IS NULL OR i.serial_number = sti.serial_number)
              AND (sti.location_id IS NULL OR i.location_id = sti.location_id)
        ) inv ON TRUE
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

    let (
        stock_take_item_id,
        stock_take_id,
        material_code,
        material_name,
        system_quantity,
        counted_quantity,
        discrepancy_quantity,
        inventory_id,
        inventory_count,
    ) = stock_take_item;

    // 同物料可能有多批次/多库位/多序列号的库存行，必须唯一确定一行再落差异，
    // 否则会绑到别的批次上，后续调账调到错误库存。
    let inventory_id = match (inventory_id, inventory_count) {
        (Some(id), 1) => id,
        (Some(_), n) if n > 1 => {
            return ApiResponse::conflict(
                "该盘点明细匹配到多条库存记录（批次/序列号/库位不同），请先唯一确定库存行后再生成差异记录",
            )
        }
        _ => {
            return ApiResponse::from(TopemsError::ResourceNotFound(
                "盘点明细没有对应库存记录".to_string(),
            ))
        }
    };
    if counted_quantity.is_none() {
        return ApiResponse::bad_request("盘点明细尚未录入实盘数量，不能生成差异记录");
    }
    if discrepancy_quantity
        .as_ref()
        .is_some_and(|v| *v == sqlx::types::BigDecimal::from(0))
    {
        return ApiResponse::bad_request("该盘点明细没有差异，无需生成差异记录");
    }

    // 同一盘点明细只能有一张差异单：允许重复创建会让 approve + adjust 把同一差异重复调账。
    let duplicated = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "wms",
        r#"SELECT COUNT(*) FROM wms.discrepancy_records WHERE stock_take_item_id = $1 AND tenant_id = $2 AND deleted_at IS NULL"#
    ))
    .bind(stock_take_item_id)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;
    match duplicated {
        Ok(0) => {}
        Ok(_) => {
            return ApiResponse::conflict("该盘点明细已生成过差异记录，如需重新处理请先删除原记录")
        }
        Err(e) => return ApiResponse::from(TopemsError::internal("校验差异记录唯一性失败", e)),
    }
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
        VALUES (
            $1, $2, $3, $4, $5, $6,
            $7, $8,
            ($8::numeric - $7::numeric),
            CASE
                WHEN ($8::numeric - $7::numeric) > 0 THEN 'over'
                WHEN ($8::numeric - $7::numeric) < 0 THEN 'under'
                ELSE 'none'
            END,
            ($8::numeric - $7::numeric),
            $9, $10, $11, $12, $12, $13, $14, $14
        )
        RETURNING id, tenant_id, stock_take_id, stock_take_item_id, inventory_id, material_code, material_name,
                  system_quantity, counted_quantity, discrepancy_quantity, discrepancy_type,
                  adjustment_quantity, adjustment_status, approved_by, approval_date,
                  adjustment_date, reason, notes, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(stock_take_id)
    .bind(stock_take_item_id)
    .bind(inventory_id)
    .bind(&material_code)
    .bind(&material_name)
    .bind(&system_quantity)
    .bind(&counted_quantity)
    .bind(DiscrepancyStatus::DEFAULT.as_db_str())
    .bind(&req.reason)
    .bind(&req.notes)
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
    security(("BearerAuth" = ["wms:discrepancy:create"])),
    path = "/api/wms/discrepancies/{id}/approve",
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
    if let Err(rejected) =
        require_discrepancy_permission::<DiscrepancyRecord>(&state, &claims, true).await
    {
        return rejected;
    }

    let now = Utc::now();
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let approval_status = match req.action.trim().to_ascii_lowercase().as_str() {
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
    security(("BearerAuth" = ["wms:discrepancy:create"])),
    path = "/api/wms/discrepancies/{id}/adjust",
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
    payload: Option<Json<AdjustDiscrepancyRequest>>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(rejected) =
        require_discrepancy_permission::<serde_json::Value>(&state, &claims, true).await
    {
        return rejected;
    }

    let now = Utc::now();
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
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
          AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .bind(DiscrepancyStatus::Approved.as_db_str())
    .fetch_optional(&mut **txn)
    .await;

    let record = match record {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::conflict("差异处理记录不存在、未审批或不在当前租户"),
        Err(e) => return ApiResponse::from(TopemsError::internal("查询差异处理记录失败", e)),
    };

    // 调整量：请求体给了就以它为准，但必须与盘点差异一致；没给则退回记录里的调整量。
    // 允许两者不一致会让「界面填一个数、后台按另一个数调账」，账实对不上还查不出来。
    let requested_qty = payload
        .as_ref()
        .and_then(|Json(body)| body.adjustment_quantity);
    let requested_reason = payload.as_ref().and_then(|Json(body)| body.reason.clone());
    let effective_quantity = match requested_qty {
        Some(v) => {
            if (v - record.discrepancy_quantity).abs() > 0.01 {
                return ApiResponse::bad_request("调整数量与盘点差异不一致，请按实盘差异调整");
            }
            v
        }
        None => record
            .adjustment_quantity
            .unwrap_or(record.discrepancy_quantity),
    };

    // 执行库存调整：按主键原子增量，并保证调整后数量与可用量都不为负。
    let adjust_qty = {
        use std::str::FromStr;
        match sqlx::types::BigDecimal::from_str(&format!("{:.2}", effective_quantity)) {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("差异调整量无法转换为数值: {}", e);
                return ApiResponse::from(TopemsError::Internal("库存调整数量非法".to_string()));
            }
        }
    };

    let adjust_result = sqlx::query_as::<_, (Option<Uuid>, Option<Uuid>)>(only_own_schema_query!(
        "wms",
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
        RETURNING location_id, warehouse_id
        "#
    ))
    .bind(record.inventory_id)
    .bind(&adjust_qty)
    .bind(now)
    .bind(record.tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    let (location_id, warehouse_id) = match adjust_result {
        Ok(Some(v)) => v,
        Ok(None) => {
            return ApiResponse::conflict("库存调整后数量将为负，已拒绝");
        }
        Err(e) => {
            tracing::error!("库存调整失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("库存调整失败".to_string()));
        }
    };

    // 库位现存量同步：库位看板与库位统计读的是 wms.locations.current_quantity，
    // 只改 inventory 会让同一批实物在两处对不上。
    if let Some(location_id) = location_id {
        let loc_result = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            UPDATE wms.locations SET
                current_quantity = current_quantity + $2,
                updated_at = $3
            WHERE id = $1 AND deleted_at IS NULL AND current_quantity + $2 >= 0
            "#
        ))
        .bind(location_id)
        .bind(&adjust_qty)
        .bind(now)
        .execute(&mut **txn)
        .await;
        match loc_result {
            Ok(r) if r.rows_affected() == 1 => {}
            Ok(_) => return ApiResponse::conflict("库位现存量调整后将为负，已拒绝"),
            Err(e) => {
                tracing::error!("库位现存量同步失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("库位现存量同步失败".to_string()));
            }
        }
    }

    // 调账流水：与 inventory.rs 的库存调整同口径写 inventory_movements，
    // 否则流水表看不到这次调账，差异闭环缺一条链路。
    let zero = sqlx::types::BigDecimal::from(0);
    let is_out = adjust_qty < zero;
    let abs_qty = if is_out {
        -&adjust_qty
    } else {
        adjust_qty.clone()
    };
    let movement_id = Uuid::new_v4();
    let movement_no_value = movement_no(now);
    let operator_id = Uuid::parse_str(&claims.sub).ok();
    let (from_location, to_location) = if is_out {
        (location_id, None)
    } else {
        (None, location_id)
    };
    let (from_warehouse, to_warehouse) = if is_out {
        (warehouse_id, None)
    } else {
        (None, warehouse_id)
    };
    let movement_result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.inventory_movements (
            id, movement_no, tenant_id, movement_type, reference_id, reference_type,
            material_id, material_code, material_name, quantity,
            from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
            status, performed_by, performed_at, notes, created_at, updated_at
        ) VALUES (
            $1, $2, $3, $4, $5, 'inventory_discrepancy',
            NULL, $6, $7, $8,
            $9, $10, $11, $12,
            'completed', $13, $14, $15, $16, $16
        )
        "#
    ))
    .bind(movement_id)
    .bind(&movement_no_value)
    .bind(record.tenant_id)
    .bind(if is_out {
        "adjustment_out"
    } else {
        "adjustment_in"
    })
    .bind(record.id.to_string())
    .bind(&record.material_code)
    .bind(&record.material_name)
    .bind(&abs_qty)
    .bind(from_location)
    .bind(to_location)
    .bind(from_warehouse)
    .bind(to_warehouse)
    .bind(operator_id)
    .bind(now)
    .bind(match &requested_reason {
        Some(reason) => format!(
            "盘点差异调账：{}{}（{}）",
            if is_out { "-" } else { "+" },
            abs_qty,
            reason
        ),
        None => format!(
            "盘点差异调账：{}{}",
            if is_out { "-" } else { "+" },
            abs_qty
        ),
    })
    .bind(now)
    .execute(&mut **txn)
    .await;
    if let Err(e) = movement_result {
        tracing::error!("写入调账流水失败: {}", e);
        return ApiResponse::server_error("调账流水写入失败");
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
    security(("BearerAuth" = ["wms:discrepancy:create"])),
    path = "/api/wms/discrepancies/process-stock-take/{stock_take_id}",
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
    if let Err(rejected) =
        require_discrepancy_permission::<serde_json::Value>(&state, &claims, true).await
    {
        return rejected;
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
            Option<Uuid>,
            i64,
        ),
    >(
        r#"
        SELECT sti.id, sti.stock_take_id, sti.material_code, sti.material_name,
               sti.system_quantity, sti.counted_quantity, sti.discrepancy_quantity,
               inv.inventory_id, inv.inventory_count
        FROM wms.stock_take_items sti
        JOIN wms.stock_takes st
          ON st.id = sti.stock_take_id
         AND st.tenant_id = $2
         AND st.deleted_at IS NULL
        LEFT JOIN LATERAL (
            SELECT (array_agg(i.id ORDER BY i.created_at))[1] AS inventory_id,
                   COUNT(*) AS inventory_count
            FROM wms.inventory i
            WHERE i.material_code = sti.material_code
              AND i.tenant_id = $2
              AND i.deleted_at IS NULL
              AND (st.warehouse_id IS NULL OR i.warehouse_id = st.warehouse_id)
              AND (sti.batch_number IS NULL OR i.batch_number = sti.batch_number)
              AND (sti.lot_number IS NULL OR i.lot_number = sti.lot_number)
              AND (sti.serial_number IS NULL OR i.serial_number = sti.serial_number)
              AND (sti.location_id IS NULL OR i.location_id = sti.location_id)
        ) inv ON TRUE
        WHERE sti.stock_take_id = $1
          AND sti.tenant_id = $2
          AND sti.deleted_at IS NULL
          AND sti.adjustment_status = $3
          AND sti.discrepancy_quantity IS NOT NULL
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
    let mut skipped: Vec<serde_json::Value> = Vec::new();

    for item in items {
        let (
            stock_take_item_id,
            item_stock_take_id,
            material_code,
            material_name,
            system_quantity,
            counted_quantity,
            discrepancy_quantity,
            inventory_id,
            inventory_count,
        ) = item;

        // 库存行必须唯一命中：以前 INNER JOIN 会让 1 条盘点明细 × N 条库存行生成 N 张差异单，
        // 每张都能各自调账，等于同一差异被重复调整。
        let inventory_id = match (inventory_id, inventory_count) {
            (Some(id), 1) => id,
            (Some(_), n) if n > 1 => {
                skipped.push(serde_json::json!({
                    "stock_take_item_id": stock_take_item_id,
                    "material_code": material_code,
                    "reason": format!("匹配到 {n} 条库存记录（批次/序列号/库位不同），无法唯一确定")
                }));
                continue;
            }
            _ => {
                skipped.push(serde_json::json!({
                    "stock_take_item_id": stock_take_item_id,
                    "material_code": material_code,
                    "reason": "没有对应库存记录"
                }));
                continue;
            }
        };
        if counted_quantity.is_none() || discrepancy_quantity.is_none() {
            skipped.push(serde_json::json!({
                "stock_take_item_id": stock_take_item_id,
                "material_code": material_code,
                "reason": "实盘数量或差异量缺失"
            }));
            continue;
        }

        let discrepancy_id = Uuid::new_v4();
        let create_result = sqlx::query_scalar::<_, Uuid>(only_own_schema_query!(
            "wms",
            r#"
            INSERT INTO wms.discrepancy_records (
                id, stock_take_id, stock_take_item_id, inventory_id, material_code, material_name,
                system_quantity, counted_quantity, discrepancy_quantity, discrepancy_type,
                adjustment_quantity, adjustment_status, created_at, updated_at, tenant_id,
                organization_id, org_id
            )
            VALUES (
                $1, $2, $3, $4, $5, $6,
                $7, $8,
                ($8::numeric - $7::numeric),
                CASE
                    WHEN ($8::numeric - $7::numeric) > 0 THEN 'over'
                    WHEN ($8::numeric - $7::numeric) < 0 THEN 'under'
                    ELSE 'none'
                END,
                ($8::numeric - $7::numeric),
                $9, $10, $10, $11, $12, $12
            )
            RETURNING id
            "#
        ))
        .bind(discrepancy_id)
        .bind(item_stock_take_id)
        .bind(stock_take_item_id)
        .bind(inventory_id)
        .bind(&material_code)
        .bind(&material_name)
        .bind(&system_quantity)
        .bind(&counted_quantity)
        .bind(DiscrepancyStatus::DEFAULT.as_db_str())
        .bind(now)
        .bind(tenant_id)
        .bind(org_id)
        .fetch_one(&mut **txn)
        .await;

        match create_result {
            Ok(_) => {
                created_count += 1;
                results.push(serde_json::json!({
                    "discrepancy_id": discrepancy_id,
                    "material_code": material_code,
                    "material_name": material_name,
                    "discrepancy_quantity": discrepancy_quantity
                }));
            }
            Err(e) => {
                tracing::error!(
                    "生成差异记录失败 stock_take_item_id={}: {}",
                    stock_take_item_id,
                    e
                );
                skipped.push(serde_json::json!({
                    "stock_take_item_id": stock_take_item_id,
                    "material_code": material_code,
                    "reason": format!("写入差异记录失败: {e}")
                }));
            }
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
    if !skipped.is_empty() {
        tracing::warn!(
            "盘点 {} 生成差异记录：成功 {} 条，跳过 {} 条",
            stock_take_id,
            created_count,
            skipped.len()
        );
    }
    ApiResponse::success(
        serde_json::json!({
            "created_count": created_count,
            "skipped_count": skipped.len(),
            "skipped": skipped,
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

    #[test]
    fn test_adjust_payload_deserialize() {
        let payload: AdjustDiscrepancyRequest =
            serde_json::from_str(r#"{"adjustment_quantity":-5.5,"reason":"破损"}"#).unwrap();
        assert_eq!(payload.adjustment_quantity, Some(-5.5));
        assert_eq!(payload.reason.as_deref(), Some("破损"));
    }

    #[test]
    fn test_adjust_payload_empty_body() {
        // 前端可以不传 body（`adjust(id)`），两个字段都缺省时不得报错
        let payload: AdjustDiscrepancyRequest = serde_json::from_str("{}").unwrap();
        assert!(payload.adjustment_quantity.is_none());
        assert!(payload.reason.is_none());
    }
}
