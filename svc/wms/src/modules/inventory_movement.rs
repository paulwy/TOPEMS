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

/// 过滤词归一：trim 后空串视为「不筛选」，避免 `movement_type= inbound ` 这类带空格查询查不到数据。
fn normalize_filter(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string())
}

fn normalize_page(raw: Option<i64>) -> i64 {
    raw.unwrap_or(1).max(1)
}

fn normalize_page_size(raw: Option<i64>) -> i64 {
    match raw {
        Some(v) if v > 0 => v.min(100),
        // 0 / 负数一律回落到默认页长：原实现只有 .min(100)，传 0 会变成 LIMIT 0、传负数直接 500。
        _ => 20,
    }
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
    _headers: HeaderMap,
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

    let page = normalize_page(params.page);
    let page_size = normalize_page_size(params.page_size);
    let offset = (page - 1).saturating_mul(page_size);

    // ref_id 优先于 reference_id（跨服务调用使用 ref_id）；两者都 trim，空串视为不过滤。
    let movement_type_filter = normalize_filter(params.movement_type.as_deref());
    let status_filter = normalize_filter(params.status.as_deref());
    let reference_filter = normalize_filter(params.ref_id.as_deref())
        .or_else(|| normalize_filter(params.reference_id.as_deref()));
    let reference_type_filter = normalize_filter(params.ref_type.as_deref())
        .or_else(|| normalize_filter(params.reference_type.as_deref()));

    // 日期区间：前端一直传 start_date/end_date，原实现没有对应字段，筛选被静默忽略。
    if let (Some(start), Some(end)) = (params.start_date, params.end_date) {
        if start > end {
            return ApiResponse::bad_request("开始日期不能晚于结束日期");
        }
    }

    let result = sqlx::query_as::<_, InventoryMovement>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, movement_no, tenant_id, movement_type, reference_id, reference_type,
               material_id, material_code, material_name, quantity,
               from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
               status, performed_by, performed_at, notes, created_at, updated_at
        FROM wms.inventory_movements
          WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR movement_type = $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::text IS NULL OR reference_id = $3)
          AND ($4::text IS NULL OR reference_type = $4)
          AND ($5::uuid IS NULL OR material_id = $5)
          AND ($6::date IS NULL OR created_at >= $6::date)
          AND ($7::date IS NULL OR created_at < ($7::date + INTERVAL '1 day'))
        ORDER BY created_at DESC, id DESC
        LIMIT $8 OFFSET $9
        "#
    ))
    .bind(&movement_type_filter)
    .bind(&status_filter)
    .bind(&reference_filter)
    .bind(&reference_type_filter)
    .bind(params.material_id)
    .bind(params.start_date)
    .bind(params.end_date)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(records) => {
            // COUNT 失败必须报错：原实现 unwrap_or(0) 会把查询错误伪装成「没有数据」，
            // 前端看到 total=0 就按空列表渲染，问题被掩盖。
            let total = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.inventory_movements
                  WHERE deleted_at IS NULL
                  AND ($1::text IS NULL OR movement_type = $1)
                  AND ($2::text IS NULL OR status = $2)
                  AND ($3::text IS NULL OR reference_id = $3)
                  AND ($4::text IS NULL OR reference_type = $4)
                  AND ($5::uuid IS NULL OR material_id = $5)
                  AND ($6::date IS NULL OR created_at >= $6::date)
                  AND ($7::date IS NULL OR created_at < ($7::date + INTERVAL '1 day'))
                "#
            ))
            .bind(&movement_type_filter)
            .bind(&status_filter)
            .bind(&reference_filter)
            .bind(&reference_type_filter)
            .bind(params.material_id)
            .bind(params.start_date)
            .bind(params.end_date)
            .fetch_one(&mut **txn)
            .await;

            let total = match total {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("统计库存移动记录失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "获取库存移动记录列表失败".to_string(),
                    ));
                }
            };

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
    _headers: HeaderMap,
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

    let result = sqlx::query_as::<_, InventoryMovement>(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, movement_no, tenant_id, movement_type, reference_id, reference_type,
               material_id, material_code, material_name, quantity,
               from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
               status, performed_by, performed_at, notes, created_at, updated_at
        FROM wms.inventory_movements
        WHERE id = $1 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_filter_trims_and_drops_blank() {
        assert_eq!(normalize_filter(None), None);
        assert_eq!(normalize_filter(Some("")), None);
        assert_eq!(normalize_filter(Some("   ")), None);
        assert_eq!(
            normalize_filter(Some(" inbound ")),
            Some("inbound".to_string())
        );
    }

    #[test]
    fn test_normalize_pagination_bounds() {
        assert_eq!(normalize_page(None), 1);
        assert_eq!(normalize_page(Some(0)), 1);
        assert_eq!(normalize_page(Some(-5)), 1);
        assert_eq!(normalize_page(Some(3)), 3);
        assert_eq!(normalize_page_size(None), 20);
        assert_eq!(normalize_page_size(Some(0)), 20);
        assert_eq!(normalize_page_size(Some(-1)), 20);
        assert_eq!(normalize_page_size(Some(999)), 100);
        assert_eq!(normalize_page_size(Some(50)), 50);
    }
}
