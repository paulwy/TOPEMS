use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    http::HeaderMap,
    routing::get,
    Json, Router,
};
use chrono::Utc;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use crate::models::{
    CreateInventoryMovementRequest, InventoryMovement, InventoryMovementQueryParams,
};
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

/// 生成移动单号: MV-YYYYMMDD-6位序列号
/// 暴露为 pub 供集成测试验证编号规则（tests/inventory_movement_numbering.rs）。
///
/// 2026-12-15：改用 `topems_shared_db::document_no`（advisory 锁 + 当天最大号 +1）。
/// 原实现是 `COUNT(*)+1`，删过行就重号；查询失败还会返回 `-000001`，直接产重号。
/// 现在失败即抛错，由 handler 拒绝写入。
#[doc(hidden)]
pub async fn generate_movement_no(
    db: &topems_shared_db::scope::Db,
    txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    tenant_id: Uuid,
) -> Result<String, TopemsError> {
    let _ = db;
    let today = Utc::now().format("%Y%m%d").to_string();
    let prefix = format!("MV-{}", today);

    topems_shared_db::document_no::next_daily_serial(
        &mut *txn,
        "wms.inventory_movements",
        "movement_no",
        &prefix,
        tenant_id,
        6,
    )
    .await
    .map_err(|e| {
        tracing::error!(error = %e, "生成库存流水号失败，拒绝写入");
        TopemsError::DatabaseQuery(format!("生成库存流水号失败: {e}"))
    })
}

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route(
            "/inventory-movements",
            get(list_inventory_movements).post(create_inventory_movement),
        )
        .route("/inventory-movements/{id}", get(get_inventory_movement))
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/inventory-movements",
    tag = "inventory_movement",
    operation_id = "list_inventory_movements",
    responses(
        (status = 200, description = "OK"),
    ),
)]
async fn list_inventory_movements(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Query(params): Query<InventoryMovementQueryParams>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        return e.0;
    }

    // 租户严格解析（超管已由中间件写入 claims.tenant_id），不再降级为 NULL。
    let tenant_id = match crate::shared::scope::tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    // ref_id 优先于 reference_id（跨服务调用使用 ref_id）
    let reference_filter = params.ref_id.or(params.reference_id.clone());
    let reference_type_filter = params.ref_type.or(params.reference_type.clone());

    let result = sqlx::query_as::<_, InventoryMovement>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, movement_no, tenant_id, movement_type, reference_id, reference_type,
               material_id, material_code, material_name, quantity,
               from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
               status, performed_by, performed_at, notes, created_at, updated_at
        FROM wms.inventory_movements
          WHERE tenant_id = $6::uuid
          AND ($1::text IS NULL OR movement_type = $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::text IS NULL OR reference_id = $3)
          AND ($4::text IS NULL OR reference_type = $4)
          AND ($5::uuid IS NULL OR material_id = $5)
        ORDER BY created_at DESC
        LIMIT $7 OFFSET $8
        "#
    ))
    .bind(&params.movement_type)
    .bind(&params.status)
    .bind(&reference_filter)
    .bind(&reference_type_filter)
    .bind(params.material_id)
    .bind(tenant_id)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(records) => {
            let total: i64 = sqlx::query_scalar(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.inventory_movements
                  WHERE tenant_id = $6::uuid
                  AND ($1::text IS NULL OR movement_type = $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND ($3::text IS NULL OR reference_id = $3)
                  AND ($4::text IS NULL OR reference_type = $4)
                  AND ($5::uuid IS NULL OR material_id = $5)
                "#
            ))
            .bind(&params.movement_type)
            .bind(&params.status)
            .bind(&reference_filter)
            .bind(&reference_type_filter)
            .bind(params.material_id)
            .bind(tenant_id)
            .fetch_one(&mut **txn)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "total 统计失败，按 0 展示");
                0
            });

            ApiResponse::success(
                serde_json::json!({
                    "items": records,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                }),
                "获取库存移动记录列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取库存移动记录列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal(
                "获取库存移动记录列表失败".to_string(),
            ))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/inventory-movements",
    tag = "inventory_movement",
    operation_id = "create_inventory_movement",
    responses(
        (status = 200, description = "OK"),
    ),
)]
async fn create_inventory_movement(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateInventoryMovementRequest>,
) -> ApiResponse<InventoryMovement> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        return e.0;
    }

    let tenant_id = match &claims.tenant_id {
        Some(id) => match Uuid::parse_str(id) {
            Ok(id) => id,
            Err(_) => {
                return ApiResponse::from(TopemsError::AuthenticationFailed(
                    "无效的租户ID".to_string(),
                ))
            }
        },
        None => {
            return ApiResponse::from(TopemsError::AuthenticationFailed("缺少租户ID".to_string()))
        }
    };

    let now = Utc::now();
    let id = Uuid::new_v4();
    let movement_no = match generate_movement_no(
        &crate::shared::scope::wms_db(&state.db),
        &mut *txn,
        tenant_id,
    )
    .await
    {
        Ok(no) => no,
        Err(e) => return ApiResponse::from(e),
    };
    let operator_id = Uuid::parse_str(&claims.sub).ok();

    let result = sqlx::query_as::<_, InventoryMovement>(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.inventory_movements (
            id, movement_no, tenant_id, movement_type, reference_id, reference_type,
            material_id, material_code, material_name, quantity,
            from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
            status, performed_by, performed_at, notes, created_at, updated_at
        ) VALUES (
            $1, $2, $3, $4, $5, $6,
            $7, $8, $9, $10,
            $11, $12, $13, $14,
            'completed', $15, $16, $17, $18, $18
        )
        RETURNING id, movement_no, tenant_id, movement_type, reference_id, reference_type,
                  material_id, material_code, material_name, quantity,
                  from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
                  status, performed_by, performed_at, notes, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(&movement_no)
    .bind(tenant_id)
    .bind(&req.movement_type)
    .bind(&req.reference_id)
    .bind(&req.reference_type)
    .bind(req.material_id)
    .bind(&req.material_code)
    .bind(&req.material_name)
    .bind(req.quantity)
    .bind(req.from_location_id)
    .bind(req.to_location_id)
    .bind(req.from_warehouse_id)
    .bind(req.to_warehouse_id)
    .bind(operator_id)
    .bind(now)
    .bind(&req.notes)
    .bind(now)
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
            ApiResponse::success(record, "创建库存移动记录成功")
        }
        Err(e) => {
            tracing::error!("创建库存移动记录失败: {}", e);
            ApiResponse::from(TopemsError::Internal("创建库存移动记录失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/inventory-movements/{id}",
    tag = "inventory_movement",
    operation_id = "get_inventory_movement",
    responses(
        (status = 200, description = "OK"),
    ),
)]
async fn get_inventory_movement(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
) -> ApiResponse<InventoryMovement> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        return e.0;
    }

    // 租户严格解析（超管已由中间件写入 claims.tenant_id），不再降级为 NULL。
    let tenant_id = match crate::shared::scope::tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let result = sqlx::query_as::<_, InventoryMovement>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, movement_no, tenant_id, movement_type, reference_id, reference_type,
               material_id, material_code, material_name, quantity,
               from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
               status, performed_by, performed_at, notes, created_at, updated_at
        FROM wms.inventory_movements
        WHERE id = $1 AND tenant_id = $2
        "#
    ))
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(record)) => ApiResponse::success(record, "获取库存移动记录成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound(
            "库存移动记录不存在".to_string(),
        )),
        Err(e) => {
            tracing::error!("获取库存移动记录失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取库存移动记录失败".to_string()))
        }
    }
}
