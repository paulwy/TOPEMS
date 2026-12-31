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
use crate::modules::audit::log_audit_event;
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
/// 库存流水允许的移动类型：与库内实际写入的取值对齐
/// （`shared::util::VALID_STOCK_MOVE_TYPES` 是旧五值口径，缺 `adjustment_in/out`，
/// 直接拿来校验会把盘点调整与差异调整都拒掉）。
///
/// 不收 `cycle_count_adjustment`（22 字符）：`wms.inventory_movements.movement_type`
/// 是 `character varying(20)`
/// （`database/migrations/20261120210000_wms_schema_canonical.sql:343`、
/// `20260725000000_business_base_tables.sql:2719`），放进来就会「通过白名单 → 入库报
/// 22001 value too long → 500」。该值只用于 `wms.inventory.last_movement_type`
/// （varchar(50)，见 `discrepancy.rs` 的盘点差异回写），盘点产生的流水按
/// `adjustment_in` / `adjustment_out` 记账；要放宽列宽得单独走迁移治理 PR。
const ALLOWED_MOVEMENT_TYPES: &[&str] = &[
    "inbound",
    "outbound",
    "transfer",
    "return",
    "adjustment",
    "adjustment_in",
    "adjustment_out",
];

/// 方向校验：流水没有仓库/库位方向就无法归属，报表按仓库聚合时这类行会被丢掉。
fn validate_movement_direction(
    movement_type: &str,
    from_warehouse_id: Option<Uuid>,
    from_location_id: Option<Uuid>,
    to_warehouse_id: Option<Uuid>,
    to_location_id: Option<Uuid>,
) -> Result<(), String> {
    let has_from = from_warehouse_id.is_some() || from_location_id.is_some();
    let has_to = to_warehouse_id.is_some() || to_location_id.is_some();
    match movement_type {
        "inbound" | "return" if !has_to => Err("入库/退货流水必须指定去向仓库或库位".to_string()),
        "outbound" if !has_from => Err("出库流水必须指定来源仓库或库位".to_string()),
        "transfer" if !has_from || !has_to => {
            Err("调拨流水必须同时指定来源与去向仓库或库位".to_string())
        }
        _ => Ok(()),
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
          AND tenant_id = $8::uuid
          AND ($1::text IS NULL OR movement_type = $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::text IS NULL OR reference_id = $3)
          AND ($4::text IS NULL OR reference_type = $4)
          AND ($5::uuid IS NULL OR material_id = $5)
          AND ($6::date IS NULL OR created_at >= $6::date)
          AND ($7::date IS NULL OR created_at < ($7::date + INTERVAL '1 day'))
        ORDER BY created_at DESC, id DESC
        LIMIT $9 OFFSET $10
        "#
    ))
    .bind(&movement_type_filter)
    .bind(&status_filter)
    .bind(&reference_filter)
    .bind(&reference_type_filter)
    .bind(params.material_id)
    .bind(params.start_date)
    .bind(params.end_date)
    .bind(tenant_id)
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
                  AND tenant_id = $8::uuid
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
            .bind(tenant_id)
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
    headers: HeaderMap,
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

    // 缺少/非法租户属请求上下文问题，按 400 返回（原实现给 401，语义是「凭据无效」，会误导前端跳登录）。
    let tenant_id = match claims
        .tenant_id
        .as_deref()
        .and_then(|id| Uuid::parse_str(id).ok())
    {
        Some(id) => id,
        None => return ApiResponse::bad_request("缺少租户上下文（超管需携带 x-tenant-id）"),
    };
    let request_data = serde_json::to_value(&req).ok();

    // 移动类型：trim 后必须命中白名单，任意字符串入库会让按类型聚合的报表漏数。
    let movement_type = normalize_filter(Some(req.movement_type.as_str())).unwrap_or_default();
    if !ALLOWED_MOVEMENT_TYPES.contains(&movement_type.as_str()) {
        return ApiResponse::bad_request(&format!(
            "无效的库存移动类型: {}，允许值 {}",
            req.movement_type,
            ALLOWED_MOVEMENT_TYPES.join("/")
        ));
    }

    // 数量：NaN / 负数量写进 float8 会把库存与流水一起带偏。
    if !req.quantity.is_finite() || req.quantity <= 0.0 {
        return ApiResponse::bad_request("流水数量必须为大于 0 的有限数值");
    }

    // 物料标识：material_id 与 material_code 全空时流水无法与任何库存行对账。
    let material_code = normalize_filter(req.material_code.as_deref());
    if req.material_id.is_none() && material_code.is_none() {
        return ApiResponse::bad_request("material_id 与 material_code 至少需要提供一个");
    }

    if let Err(msg) = validate_movement_direction(
        &movement_type,
        req.from_warehouse_id,
        req.from_location_id,
        req.to_warehouse_id,
        req.to_location_id,
    ) {
        return ApiResponse::bad_request(&msg);
    }

    let material_name = normalize_filter(req.material_name.as_deref());
    let notes = normalize_filter(req.notes.as_deref());
    let reference_id = normalize_filter(req.reference_id.as_deref());
    let reference_type = normalize_filter(req.reference_type.as_deref());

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
    .bind(&movement_type)
    .bind(&reference_id)
    .bind(&reference_type)
    .bind(req.material_id)
    .bind(&material_code)
    .bind(&material_name)
    .bind(req.quantity)
    .bind(req.from_location_id)
    .bind(req.to_location_id)
    .bind(req.from_warehouse_id)
    .bind(req.to_warehouse_id)
    .bind(operator_id)
    .bind(now)
    .bind(&notes)
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(record) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success(record.clone(), "创建库存移动记录成功"),
                "success",
                None,
            )
        }
        Err(e) => {
            tracing::error!("创建库存移动记录失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("创建库存移动记录失败".to_string())),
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

    // 流水是库存账的原始凭证，写操作必须留审计（本模块原实现整个写路径没有审计）。
    log_audit_event(
        &state.db,
        "create".to_string(),
        "inventory_movement".to_string(),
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
        WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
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
    fn test_validate_movement_direction() {
        let wh = Some(Uuid::new_v4());
        let kh = Some(Uuid::new_v4());
        // 出库必须有来源
        assert!(validate_movement_direction("outbound", None, None, wh, None).is_err());
        assert!(validate_movement_direction("outbound", wh, None, None, None).is_ok());
        // 入库/退货必须有去向
        assert!(validate_movement_direction("inbound", wh, None, None, None).is_err());
        assert!(validate_movement_direction("inbound", None, None, None, kh).is_ok());
        assert!(validate_movement_direction("return", None, None, None, None).is_err());
        // 调拨两端都要有
        assert!(validate_movement_direction("transfer", wh, None, None, None).is_err());
        assert!(validate_movement_direction("transfer", wh, None, kh, None).is_ok());
        // 调整类不校验方向
        assert!(validate_movement_direction("adjustment_in", None, None, None, None).is_ok());
    }

    #[test]
    fn test_allowed_movement_types_covers_codebase_writes() {
        // 这些是库内实际会写入 wms.inventory_movements.movement_type 的取值
        // （inventory.rs 初始化/调整、discrepancy.rs 差异调整）。
        for value in [
            "inbound",
            "outbound",
            "transfer",
            "return",
            "adjustment",
            "adjustment_in",
            "adjustment_out",
        ] {
            assert!(ALLOWED_MOVEMENT_TYPES.contains(&value), "missing {value}");
        }
        // 列宽棘轮：movement_type 是 varchar(20)，白名单里任何超长值都等于
        // 「通过校验 → 入库 22001 → 500」。cycle_count_adjustment(22 字符) 就是这样被剔掉的，
        // 它只属于 inventory.last_movement_type（varchar(50)）。
        for value in ALLOWED_MOVEMENT_TYPES {
            assert!(
                value.chars().count() <= 20,
                "{value} 超过 movement_type 列宽 20"
            );
        }
        assert!(!ALLOWED_MOVEMENT_TYPES.contains(&"cycle_count_adjustment"));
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
