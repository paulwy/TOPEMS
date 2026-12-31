use axum::{
    extract::{Extension, FromRef, Path, Query, State},
    http::HeaderMap,
    routing::get,
    Json, Router,
};
use chrono::Utc;
use num_traits::cast::ToPrimitive;
use serde::Deserialize;
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::TopemsError;
use uuid::Uuid;

use crate::models::{CreateInventoryItemRequest, InventoryItem, UpdateInventoryItemRequest};
use crate::modules::audit::log_audit_event;
use crate::modules::inventory_quality_status::InventoryQualityStatus;
use crate::modules::openapi::Inventory;
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::scope::{arm_short_txn, movement_no, tenant_of, wms_db, ShortTxnTimer};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::{ApiResponse, ListResponse};
use topems_shared_db::decimal::big_decimal_to_f64;
/// ILIKE 元字符转义：搜索词里的 % / _ / \ 会被当成通配符，拼模式串前必须转义。
fn escape_like(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// 搜索词 → ILIKE 模式串：trim + 转义；空串返回 None，表示不过滤。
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

/// 每页条数夹在 1..=100：0 会退化成 LIMIT 0，负数会被 PG 直接拒绝成 500。
fn normalize_page_size(raw: Option<i64>) -> i64 {
    raw.unwrap_or(20).clamp(1, 100)
}

/// 数量类字段校验：必须有限（挡住 NaN/Inf）、非负。
fn validate_amount(label: &str, value: f64) -> Result<(), String> {
    if !value.is_finite() {
        return Err(format!("{label}必须是有效数字"));
    }
    if value < 0.0 {
        return Err(format!("{label}不能为负数"));
    }
    Ok(())
}

/// 可用量口径：总量扣掉已预留给待出库单的部分；预留大于总量时按 0（账实已不一致）。
fn available_after_reserve(quantity: f64, reserved: f64) -> f64 {
    (quantity - reserved).max(0.0)
}

fn inventory_row_to_json(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    // 统一走 try_get：各查询返回的列集并不一致（按仓库列表原本不带 warehouse_id），
    // 用 get 一旦缺列就是 panic → 整个接口 500，而不是一个字段为 null。
    let dec = |col: &str| {
        big_decimal_to_f64(
            row.try_get::<Option<bigdecimal::BigDecimal>, _>(col)
                .ok()
                .flatten(),
        )
    };
    serde_json::json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "sku": row.try_get::<String, _>("sku").ok(),
        "name": row.try_get::<String, _>("name").ok(),
        "specification": row.try_get::<Option<String>, _>("specification").ok().flatten(),
        "unit": row.try_get::<Option<String>, _>("unit").ok().flatten(),
        "quantity": dec("quantity"),
        "available_quantity": dec("available_quantity"),
        "reserved_quantity": dec("reserved_quantity"),
        "reorder_point": dec("reorder_point"),
        "min_quantity": dec("min_quantity"),
        "max_quantity": dec("max_quantity"),
        "purchase_price": dec("purchase_price"),
        "total_value": dec("total_value"),
        "batch_number": row.try_get::<Option<String>, _>("batch_number").ok().flatten(),
        "lot_number": row.try_get::<Option<String>, _>("lot_number").ok().flatten(),
        "expiry_date": row.try_get::<Option<chrono::NaiveDate>, _>("expiry_date").ok().flatten(),
        "supplier_name": row.try_get::<Option<String>, _>("supplier_name").ok().flatten(),
        "supplier_code": row.try_get::<Option<String>, _>("supplier_code").ok().flatten(),
        "location_id": row.try_get::<Option<Uuid>, _>("location_id").ok().flatten(),
        "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok().flatten(),
        "status": row.try_get::<String, _>("status").ok(),
        "created_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok(),
        "updated_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("updated_at").ok(),
    })
}

#[derive(Debug, Deserialize)]
pub struct InventoryPaginationParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub warehouse_id: Option<Uuid>,
}

pub fn create_routes<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
    ApiState: FromRef<S>,
{
    Router::new()
        .route("/dashboard", get(get_wms_dashboard))
        .route("/inventory", get(list_inventory).post(create_inventory))
        .route("/inventory/low-stock", get(list_low_stock_inventory))
        .route(
            "/inventory/warehouse/{warehouse_id}",
            get(list_inventory_by_warehouse),
        )
        .route("/inventory/statistics", get(get_inventory_statistics))
        .route("/inventory/abc-analysis", get(get_abc_analysis))
        .route("/inventory/turnover", get(get_turnover))
        .route("/inventory/value-by-warehouse", get(get_value_by_warehouse))
        .route(
            "/inventory/{id}",
            get(get_inventory)
                .put(update_inventory)
                .delete(delete_inventory),
        )
}

/// WMS 总览看板（GET /api/wms/dashboard）。
///
/// 前端 wms/dashboard.ts 真实消费。采用防御式逐指标查询：任一子查询失败
/// 均降级为 0 / 空数组，避免因单表漂移导致整个看板 500。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/dashboard",
    tag = "wms",
    responses((status = 200, description = "OK"))
)]
pub async fn get_wms_dashboard(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::WarehouseRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let scalar_i64 =
        |row: &sqlx::postgres::PgRow, col: &str| -> i64 { row.try_get::<i64, _>(col).unwrap_or(0) };

    let total_inventory: i64 = sqlx::query_scalar(only_own_schema_query!(
        "wms",
        "SELECT COUNT(*) FROM wms.inventory WHERE tenant_id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "total_inventory 统计失败，按 0 展示");
        0
    });

    let pending_inbound: i64 = sqlx::query_scalar(only_own_schema_query!(
        "wms",
        "SELECT COUNT(*) FROM wms.inbound_orders WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND status IN ('created','received')"
    ))
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "pending_inbound 统计失败，按 0 展示");
        0
    });

    let pending_outbound: i64 = sqlx::query_scalar(only_own_schema_query!(
        "wms",
        "SELECT COUNT(*) FROM wms.outbound_orders WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND status IN ('created','confirmed','picking','packing','shipping')"
    ))
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "pending_outbound 统计失败，按 0 展示");
        0
    });

    // 库位利用率：取仓库存量利用率均值（无数据则 0）
    let utilization_row = sqlx::query(only_own_schema_query!(
        "wms",
        "SELECT AVG(utilization_rate)::float8 AS avg_util FROM wms.warehouses WHERE tenant_id = $1::uuid AND deleted_at IS NULL"
    ))
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;
    let location_utilization: f64 = utilization_row
        .as_ref()
        .ok()
        .and_then(|r| r.try_get::<Option<f64>, _>("avg_util").ok().flatten())
        .unwrap_or(0.0);

    // 出入库趋势（近 7 日）—— 防御式：失败返回空数组
    // 失败关闭：趋势图是看板结论，失败出空图会被误读为「近 7 日无入库」。
    let inbound_trend: Vec<serde_json::Value> = match sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT to_char(created_at, 'MM-DD') AS day, COUNT(*) AS cnt
        FROM wms.inbound_orders
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND created_at >= CURRENT_DATE - INTERVAL '7 days'
        GROUP BY 1 ORDER BY 1
        "#
    ))
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!(error = %e, "查询入库趋势失败");
            return ApiResponse::server_error("获取WMS看板失败");
        }
    }
    .into_iter()
    .map(|r| {
        serde_json::json!({
            "name": r.try_get::<String, _>("day").unwrap_or_default(),
            "value": scalar_i64(&r, "cnt"),
        })
    })
    .collect();

    // 失败关闭：趋势图是看板结论，失败出空图会被误读为「近 7 日无出库」。
    let outbound_trend: Vec<serde_json::Value> = match sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT to_char(created_at, 'MM-DD') AS day, COUNT(*) AS cnt
        FROM wms.outbound_orders
        WHERE tenant_id = $1::uuid AND deleted_at IS NULL AND created_at >= CURRENT_DATE - INTERVAL '7 days'
        GROUP BY 1 ORDER BY 1
        "#
    ))
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!(error = %e, "查询出库趋势失败");
            return ApiResponse::server_error("获取WMS看板失败");
        }
    }
    .into_iter()
    .map(|r| {
        serde_json::json!({
            "name": r.try_get::<String, _>("day").unwrap_or_default(),
            "value": scalar_i64(&r, "cnt"),
        })
    })
    .collect();

    ApiResponse::success(
        serde_json::json!({
            "total_inventory": total_inventory,
            "pending_inbound": pending_inbound,
            "pending_outbound": pending_outbound,
            "location_utilization": location_utilization,
            "inbound_trend": inbound_trend,
            "outbound_trend": outbound_trend,
        }),
        "获取WMS看板成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/inventory",
    responses(
        (status = 200, description = "list_inventory OK")
    ),
    tag = "WMS/inventory"
)]
pub async fn list_inventory(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Query(params): Query<InventoryPaginationParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<ListResponse<serde_json::Value>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let page = normalize_page(params.page);
    let page_size = normalize_page_size(params.page_size);
    let offset = (page - 1) * page_size;

    // 搜索词 trim 后转义 ILIKE 元字符；空串按「不过滤」处理。
    let search_pattern = params.search.as_deref().and_then(like_pattern);
    let status_filter = match params.status.as_deref() {
        Some(raw) if raw.trim() != "all" && !raw.trim().is_empty() => {
            match InventoryQualityStatus::from_db_str(raw.trim()) {
                Ok(status) => Some(status.as_db_str()),
                Err(msg) => return ApiResponse::bad_request(&msg),
            }
        }
        _ => None,
    };
    let canonical_statuses: Vec<String> = InventoryQualityStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let warehouse_id = params.warehouse_id;

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, material_code as sku, material_name as name, specification, unit, quantity,
               available_quantity, reserved_quantity, location_id, warehouse_id,
               min_quantity, max_quantity, reorder_point, quality_status as status,
               batch_number, lot_number, expiry_date, supplier_name, total_value,
               created_at, updated_at
        FROM wms.inventory
        WHERE tenant_id = $7::uuid
          AND ($1::text IS NULL OR material_name ILIKE $1 OR material_code ILIKE $1)
          AND ($2::text IS NULL OR quality_status = $2)
          AND quality_status = ANY($6::text[])
          AND ($3::uuid IS NULL OR warehouse_id = $3)
          AND deleted_at IS NULL
        ORDER BY created_at DESC, id DESC
        LIMIT $4 OFFSET $5
        "#
    ))
    .bind(&search_pattern)
    .bind(status_filter)
    .bind(warehouse_id)
    .bind(page_size)
    .bind(offset)
    .bind(&canonical_statuses)
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.inventory
                WHERE tenant_id = $5::uuid
                  AND ($1::text IS NULL OR material_name ILIKE $1 OR material_code ILIKE $1)
                  AND ($2::text IS NULL OR quality_status = $2)
                  AND quality_status = ANY($4::text[])
                  AND ($3::uuid IS NULL OR warehouse_id = $3)
                  AND deleted_at IS NULL
                "#
            ))
            .bind(&search_pattern)
            .bind(status_filter)
            .bind(warehouse_id)
            .bind(&canonical_statuses)
            .bind(tenant_id)
            .fetch_one(&mut **txn)
            .await;

            // COUNT 失败不能静默当 0：会返回「有数据但 total=0」的假列表，前端分页直接错乱。
            let total = match count_result {
                Ok(total) => total,
                Err(e) => {
                    tracing::error!("统计库存总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "获取库存列表失败".to_string(),
                    ));
                }
            };
            let items_json: Vec<serde_json::Value> =
                items.iter().map(inventory_row_to_json).collect();

            ApiResponse::success(
                ListResponse::with_pagination(items_json, total, page, page_size),
                "获取库存列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取库存列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取库存列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/inventory",
    responses(
        (status = 201, description = "创建成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "WMS/inventory"
)]
pub async fn create_inventory(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateInventoryItemRequest>,
) -> ApiResponse<InventoryItem> {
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

    // 严格租户：超管的租户由中间件从 x-tenant-id 写入 claims，这里不再落 NULL。
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    // 物料编码/名称是库存行的业务主键，trim 后必须非空。
    let sku = req.sku.trim().to_string();
    let name = req.name.trim().to_string();
    if sku.is_empty() {
        return ApiResponse::bad_request("物料编码不能为空");
    }
    if name.is_empty() {
        return ApiResponse::bad_request("物料名称不能为空");
    }
    let quantity = req.quantity;
    if let Err(msg) = validate_amount("库存数量", quantity) {
        return ApiResponse::bad_request(&msg);
    }
    if let Some(min) = req.min_quantity {
        if let Err(msg) = validate_amount("最低库存", min) {
            return ApiResponse::bad_request(&msg);
        }
    }
    if let Some(max) = req.max_quantity {
        if let Err(msg) = validate_amount("最高库存", max) {
            return ApiResponse::bad_request(&msg);
        }
    }
    if let (Some(min), Some(max)) = (req.min_quantity, req.max_quantity) {
        if min > max {
            return ApiResponse::bad_request("最低库存不能高于最高库存");
        }
    }

    // 仓库必填：wms.inventory.warehouse_id 是 NOT NULL，此前请求侧是 Option，
    // 不传就一路传到库里变成 NULL → 直接 500。
    let warehouse_id = match req.warehouse_id {
        Some(v) => v,
        None => return ApiResponse::bad_request("新建库存必须指定仓库"),
    };

    // 组织以仓库的 organization_id 为准；此前把 tenant_id 当组织写进 org_id/organization_id，
    // 字段语义是错的。
    let warehouse_org: Option<Option<Uuid>> = match sqlx::query_scalar(only_own_schema_query!(
        "wms",
        "SELECT organization_id FROM wms.warehouses \
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(warehouse_id)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询仓库组织失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建库存失败".to_string()));
        }
    };
    let organization_id = match warehouse_org {
        Some(v) => v.unwrap_or(tenant_id),
        None => return ApiResponse::bad_request("仓库不存在或不属于当前租户"),
    };

    // 同仓库 + 同物料 + 无批次 已经有一行时不允许再插一行（唯一键按仓建立后会拦，
    // 但那样只会得到一个 500）；这里提前给出 409 并指向库存调整。
    // 判据必须与唯一索引同口径：索引是 COALESCE(batch_number, '')，只写
    // `batch_number IS NULL` 会漏掉历史上把空串写进该列的行（'' IS NULL 为假），
    // 预检放过去之后照样撞索引拿 500，正是这段注释承诺要避免的结果。
    let duplicated: Option<Uuid> = match sqlx::query_scalar(only_own_schema_query!(
        "wms",
        r#"
        SELECT id FROM wms.inventory
        WHERE organization_id = $1 AND warehouse_id = $2
          AND material_code = $3 AND COALESCE(batch_number, '') = ''
          AND tenant_id = $4 AND deleted_at IS NULL
        LIMIT 1
        "#
    ))
    .bind(organization_id)
    .bind(warehouse_id)
    .bind(&sku)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询重复库存失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建库存失败".to_string()));
        }
    };
    if duplicated.is_some() {
        return ApiResponse::conflict(
            "该仓库内同物料（无批次）的库存已存在，请改用库存调整而不是新建",
        );
    }

    let result = sqlx::query_as::<_, InventoryItem>(
        only_own_schema_query!("wms", r#"
        INSERT INTO wms.inventory (id, org_id, organization_id, warehouse_id, location_id,
                                   material_code, material_name, specification,
                                   quantity, unit, available_quantity,
                                   min_quantity, max_quantity, quality_status, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)
        RETURNING id, tenant_id,
                  material_code as sku, material_name as name, specification, unit, quantity::float8,
                  location_id, warehouse_id, min_quantity::float8, max_quantity::float8, quality_status as status,
                  created_at, updated_at
        "#),
    )

    .bind(id)
    .bind(organization_id)
    .bind(warehouse_id)
    .bind(req.location_id)
    .bind(&sku)
    .bind(&name)
    .bind(&req.specification)
    .bind(quantity)
    .bind(&req.unit)
    .bind(req.quantity)
    .bind(req.min_quantity)
    .bind(req.max_quantity)
    .bind(InventoryQualityStatus::DEFAULT.as_db_str())
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status, error_msg) = match &result {
        Ok(item) => (
            ApiResponse::success(item.clone(), "库存创建成功"),
            "success",
            None,
        ),
        Err(e) => {
            tracing::error!("创建库存失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("库存创建失败".to_string())),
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

    // 期初库存同样要有流水：只写主表会让周转/流水报表缺期初，账实无法对账
    // （update_inventory 已在 V19.7 补过同一处断链，这里补齐创建路径）。
    if result.is_ok() && quantity > 0.0 {
        let movement_id = Uuid::new_v4();
        let movement_no_value = movement_no(now);
        let operator_id = Uuid::parse_str(&claims.sub).ok();
        if let Err(e) = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            INSERT INTO wms.inventory_movements (
                id, movement_no, tenant_id, movement_type, reference_id, reference_type,
                material_id, material_code, material_name, quantity,
                from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
                status, performed_by, performed_at, notes, created_at, updated_at
            ) VALUES (
                $1, $2, $3, 'adjustment_in', $4, 'inventory_initial',
                $5, $6, $7, $8,
                NULL, $9, NULL, $10,
                'completed', $11, $12, $13, $14, $14
            )
            "#
        ))
        .bind(movement_id)
        .bind(&movement_no_value)
        .bind(tenant_id)
        .bind(id.to_string())
        .bind(id)
        .bind(&sku)
        .bind(&name)
        .bind(quantity)
        .bind(req.location_id)
        .bind(req.warehouse_id)
        .bind(operator_id)
        .bind(now)
        .bind(format!("期初建账：{}", quantity))
        .bind(now)
        .execute(&mut **txn)
        .await
        {
            tracing::error!("写入期初库存流水失败: {}", e);
            return ApiResponse::server_error("期初库存流水写入失败");
        }
    }

    log_audit_event(
        &state.db,
        "create".to_string(),
        "inventory".to_string(),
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

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/inventory/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "查询成功", body = Inventory, content_type = "application/json"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "WMS/inventory"
)]
pub async fn get_inventory(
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryRead).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let canonical_statuses: Vec<String> = InventoryQualityStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, material_code as sku, material_name as name, specification, unit, quantity,
               available_quantity, reserved_quantity, location_id, warehouse_id,
               min_quantity, max_quantity, reorder_point, quality_status as status,
               batch_number, lot_number, expiry_date, supplier_name, supplier_code,
               purchase_price, total_value, last_movement_date, last_movement_type,
               created_at, updated_at
        FROM wms.inventory WHERE id = $1 AND tenant_id = $3 AND quality_status = ANY($2::text[]) AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(&canonical_statuses)
    .bind(tenant_id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(item)) => {
            let item_json = inventory_row_to_json(&item);
            ApiResponse::success(item_json, "获取库存成功")
        }
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("库存不存在".to_string())),
        Err(e) => {
            tracing::error!("获取库存失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取库存失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/inventory/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "更新成功"),
        (status = 400, description = "请求参数错误"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "WMS/inventory"
)]
pub async fn update_inventory(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateInventoryItemRequest>,
) -> ApiResponse<serde_json::Value> {
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let request_data = serde_json::to_value(&req).ok();

    // D2：绝对值覆盖 + 行锁。锁住目标行后读旧值算差额，并发 PUT 不会出现
    // 「读旧值 → 互相覆盖 → movement 差分失真」。
    //
    // B 路线（DEC-WMS-B-01 窗口已开）：写路径复用请求事务，不再 release + 另起短事务。
    // 代价是行锁持有期延长到请求收尾，实测与门禁见 docs/database/wms-b-route-bench-2026-11-30.md
    // 与 pre-push 50（wms-lock-budget）。
    let txn_timer = ShortTxnTimer::start("inventory.update");
    let db = wms_db(&state.db);
    let mut txn_guard = txn_arc.lock().await;
    let Some(txn) = txn_guard.as_mut() else {
        return ApiResponse::server_error("请求事务不可用");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启库存调整作用域失败: {}", e);
            return ApiResponse::server_error("开启事务失败");
        }
    };
    if let Err(e) = arm_short_txn(&mut scope).await {
        tracing::error!("设置短事务 lock_timeout 失败: {}", e);
        let _ = scope.rollback().await;
        return ApiResponse::server_error("开启事务失败");
    }
    let canonical_statuses: Vec<String> = InventoryQualityStatus::DB_VALUES
        .iter()
        .map(|value| (*value).to_string())
        .collect();

    let existing_result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, material_code, material_name, specification, unit, quantity::float8,
               available_quantity::float8, reserved_quantity::float8, location_id, warehouse_id,
               min_quantity::float8, max_quantity::float8, quality_status
        FROM wms.inventory WHERE id = $1 AND tenant_id = $2
          AND quality_status = ANY($3::text[]) AND deleted_at IS NULL
        FOR UPDATE
        "#
    ))
    .bind(id)
    .bind(tenant)
    .bind(&canonical_statuses)
    .fetch_optional(&mut scope)
    .await;

    let existing = match existing_result {
        Ok(Some(r)) => r,
        Ok(None) => {
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::ResourceNotFound("库存不存在".to_string()));
        }
        Err(e) => {
            tracing::error!("锁定库存行失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::from(TopemsError::internal("查询库存失败", e));
        }
    };

    let sku = req.sku.unwrap_or_else(|| {
        existing
            .try_get::<String, _>("material_code")
            .unwrap_or_default()
    });
    let name = req.name.unwrap_or_else(|| {
        existing
            .try_get::<String, _>("material_name")
            .unwrap_or_default()
    });
    let specification = req.specification.or_else(|| {
        existing
            .try_get::<Option<String>, _>("specification")
            .ok()
            .flatten()
    });
    let unit = req
        .unit
        .or_else(|| existing.try_get::<Option<String>, _>("unit").ok().flatten());
    // 数量类字段统一校验：NaN/负数写进 NUMERIC 列会污染后续所有汇总口径。
    for (label, value) in [
        ("库存数量", req.quantity),
        ("最低库存", req.min_quantity),
        ("最高库存", req.max_quantity),
    ] {
        if let Some(value) = value {
            if let Err(msg) = validate_amount(label, value) {
                let _ = scope.rollback().await;
                return ApiResponse::bad_request(&msg);
            }
        }
    }
    let quantity = req
        .quantity
        .unwrap_or_else(|| existing.try_get::<f64, _>("quantity").unwrap_or(0.0));
    // 绝对值覆盖语义下，负数会让库存直接变负；库存为负只能用差异/盘点调整解释，
    // 不走这条手工接口。
    if quantity < 0.0 {
        let _ = scope.rollback().await;
        return ApiResponse::bad_request("库存数量不能为负");
    }
    // 可用量 = 总量 - 已预留。旧实现直接把 available 写成新的总量，
    // 把已预留给待出库单的量重复计成可用，拣货时会超发。
    let reserved_quantity = existing
        .try_get::<Option<f64>, _>("reserved_quantity")
        .ok()
        .flatten()
        .unwrap_or(0.0);
    let available_quantity = available_after_reserve(quantity, reserved_quantity);
    let location_id = req.location_id.or_else(|| {
        existing
            .try_get::<Option<Uuid>, _>("location_id")
            .ok()
            .flatten()
    });
    let warehouse_id = req.warehouse_id.or_else(|| {
        existing
            .try_get::<Option<Uuid>, _>("warehouse_id")
            .ok()
            .flatten()
    });
    let min_quantity = req.min_quantity.or_else(|| {
        existing
            .try_get::<Option<f64>, _>("min_quantity")
            .ok()
            .flatten()
    });
    let max_quantity = req.max_quantity.or_else(|| {
        existing
            .try_get::<Option<f64>, _>("max_quantity")
            .ok()
            .flatten()
    });
    if let (Some(min), Some(max)) = (min_quantity, max_quantity) {
        if min > max {
            let _ = scope.rollback().await;
            return ApiResponse::bad_request("最低库存不能高于最高库存");
        }
    }
    let current_quality = match existing.try_get::<String, _>("quality_status") {
        Ok(raw) => match InventoryQualityStatus::from_db_str(&raw) {
            Ok(status) => status,
            Err(msg) => {
                let _ = scope.rollback().await;
                return ApiResponse::bad_request(&msg);
            }
        },
        Err(e) => {
            tracing::error!("读取库存质量状态失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("读取库存质量状态失败");
        }
    };
    let requested_quality = match req.status.as_deref() {
        Some(raw) => match InventoryQualityStatus::from_db_str(raw) {
            Ok(status) => status,
            Err(msg) => {
                let _ = scope.rollback().await;
                return ApiResponse::bad_request(&msg);
            }
        },
        None => current_quality,
    };
    // 属性型状态，不做终态限制；只允许在规范集合内改判。
    let status = requested_quality.as_db_str().to_string();
    let previous_status = current_quality.as_db_str().to_string();
    let now = Utc::now();

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.inventory SET
            material_code = $2, material_name = $3, specification = $4, unit = $5,
            quantity = $6, available_quantity = $7, location_id = $8, warehouse_id = $9,
            min_quantity = $10, max_quantity = $11, quality_status = $12, updated_at = $13
        WHERE id = $1 AND tenant_id = $14 AND quality_status = $15 AND deleted_at IS NULL
        RETURNING id, material_code as sku, material_name as name, specification, unit, quantity,
                  available_quantity, location_id, warehouse_id, min_quantity, max_quantity,
                  quality_status as status, created_at, updated_at, quantity::float8 AS quantity_f8
        "#
    ))
    .bind(id)
    .bind(&sku)
    .bind(&name)
    .bind(&specification)
    .bind(&unit)
    .bind(quantity)
    .bind(available_quantity)
    .bind(location_id)
    .bind(warehouse_id)
    .bind(min_quantity)
    .bind(max_quantity)
    .bind(&status)
    .bind(now)
    .bind(tenant)
    .bind(&previous_status)
    .fetch_one(&mut scope)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(item) => {
            let item_json = inventory_row_to_json(item);

            // V19.7: 库存变更时同步写入 inventory_movements 记录
            // 解决"写入断链"问题：之前 update_inventory 只更新主表，下游 smart_replenishment 读空表
            let old_quantity: f64 = existing.try_get::<f64, _>("quantity").unwrap_or(0.0);
            let quantity_diff = quantity - old_quantity;
            if quantity_diff.abs() > f64::EPSILON {
                let movement_no = movement_no(now);
                let movement_id = Uuid::new_v4();
                let operator_id = Uuid::parse_str(&claims.sub).ok();
                let movement_type = if quantity_diff > 0.0 {
                    "adjustment_in"
                } else {
                    "adjustment_out"
                };
                let abs_qty = quantity_diff.abs();

                if let Err(e) = sqlx::query(only_own_schema_query!(
                    "wms",
                    r#"
                    INSERT INTO wms.inventory_movements (
                        id, movement_no, tenant_id, movement_type, reference_id, reference_type,
                        material_id, material_code, material_name, quantity,
                        from_location_id, to_location_id, from_warehouse_id, to_warehouse_id,
                        status, performed_by, performed_at, notes, created_at, updated_at
                    ) VALUES (
                        $1, $2, $3, $4, $5, 'inventory_adjustment',
                        $6, $7, $8, $9,
                        NULL, $10, NULL, $11,
                        'completed', $12, $13, $14, $15, $15
                    )
                    "#
                ))
                .bind(movement_id)
                .bind(&movement_no)
                .bind(tenant)
                .bind(movement_type)
                .bind(id.to_string())
                .bind(id)
                .bind(&sku)
                .bind(&name)
                .bind(abs_qty)
                .bind(location_id)
                .bind(warehouse_id)
                .bind(operator_id)
                .bind(now)
                .bind(format!("库存调整：{} → {}", old_quantity, quantity))
                .bind(now)
                .execute(&mut scope)
                .await
                {
                    tracing::error!("写入 inventory_movements 失败: {}", e);
                    let _ = scope.rollback().await;
                    return ApiResponse::server_error("库存调整流水写入失败");
                }
            }

            // B 路线：提交归请求中间件（2xx 才落库，非 2xx 统一回滚），这里只结束作用域借用。
            drop(scope);
            txn_timer.finish();
            (
                ApiResponse::success(item_json.clone(), "库存更新成功"),
                "success",
                None,
                Some(item_json),
            )
        }
        Err(sqlx::Error::RowNotFound) => {
            let _ = scope.rollback().await;
            return ApiResponse::conflict("库存质量状态已被并发修改，请刷新后重试");
        }
        Err(e) => {
            tracing::error!("更新库存失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("库存更新失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "inventory".to_string(),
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
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/inventory/{id}",
    params(
        ("id" = Uuid, Path, description = "id")
    ),
    responses(
        (status = 200, description = "删除成功"),
        (status = 401, description = "未授权"),
        (status = 404, description = "资源不存在"),
        (status = 500, description = "服务内部错误")
    ),
    tag = "WMS/inventory"
)]
pub async fn delete_inventory(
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
    let tenant = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"UPDATE wms.inventory SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
           AND COALESCE(quantity, 0) = 0"#
    ))
    .bind(id)
    .bind(tenant)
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
                ApiResponse::success("".to_string(), "库存删除成功"),
                "success",
                None,
            )
        }
        Ok(_) => {
            // 有结存的库存行不能删：删掉等于凭空销毁库存，流水里没有任何出库记录。
            let remaining = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                "SELECT COUNT(*) FROM wms.inventory WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
            ))
            .bind(id)
            .bind(tenant)
            .fetch_one(&mut **txn)
            .await;
            match remaining {
                Ok(0) => (
                    ApiResponse::from(TopemsError::ResourceNotFound("库存不存在".to_string())),
                    "error",
                    Some("库存不存在".to_string()),
                ),
                Ok(_) => (
                    ApiResponse::conflict("库存数量不为 0，不能删除；请先出清或调整到 0"),
                    "error",
                    Some("库存数量不为 0".to_string()),
                ),
                Err(e) => {
                    tracing::error!("校验库存结存失败: {}", e);
                    (
                        ApiResponse::from(TopemsError::Internal("库存删除失败".to_string())),
                        "error",
                        Some(e.to_string()),
                    )
                }
            }
        }
        Err(e) => {
            tracing::error!("删除库存失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("库存删除失败".to_string())),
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
        "inventory".to_string(),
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
    get,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/inventory/low-stock",
    responses(
        (status = 200, description = "list_low_stock_inventory OK")
    ),
    tag = "WMS/inventory"
)]
pub async fn list_low_stock_inventory(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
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
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, material_code as sku, material_name as name, specification, unit, quantity,
               available_quantity, min_quantity, max_quantity, reorder_point, warehouse_id, location_id,
               quality_status as status, created_at, updated_at
        FROM wms.inventory
        WHERE tenant_id = $1::uuid
          AND deleted_at IS NULL
          AND (
                (min_quantity IS NOT NULL AND quantity <= min_quantity)
             OR (reorder_point IS NOT NULL AND available_quantity <= reorder_point)
          )
        ORDER BY quantity ASC, id ASC
        "#
    ))
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let items_json: Vec<serde_json::Value> =
                items.iter().map(inventory_row_to_json).collect();
            ApiResponse::success(
                serde_json::json!({
                    "items": items_json,
                    "total": items.len()
                }),
                "获取低库存列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取低库存列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取低库存列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/inventory/warehouse/{warehouse_id}",
    params(
        ("warehouse_id" = Uuid, Path, description = "warehouse_id")
    ),
    responses(
        (status = 200, description = "list_inventory_by_warehouse OK")
    ),
    tag = "WMS/inventory"
)]
pub async fn list_inventory_by_warehouse(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(warehouse_id): Path<Uuid>,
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
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, material_code as sku, material_name as name, specification, unit, quantity,
               available_quantity, reserved_quantity, location_id, min_quantity, max_quantity,
               quality_status as status, warehouse_id, batch_number, lot_number, expiry_date,
               supplier_name, supplier_code, purchase_price, total_value,
               quantity::float8 AS quantity_f8, total_value::float8 AS total_value_f8
        FROM wms.inventory
        WHERE tenant_id = $2::uuid AND warehouse_id = $1 AND deleted_at IS NULL
        ORDER BY material_code ASC
        "#
    ))
    .bind(warehouse_id)
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let items_json: Vec<serde_json::Value> =
                items.iter().map(inventory_row_to_json).collect();
            let total_quantity: f64 = items
                .iter()
                .filter_map(|r| r.try_get::<f64, _>("quantity_f8").ok())
                .sum();
            let total_value: f64 = items
                .iter()
                .filter_map(|r| r.try_get::<Option<f64>, _>("total_value_f8").ok().flatten())
                .sum();

            ApiResponse::success(
                serde_json::json!({
                    "items": items_json,
                    "total": items.len(),
                    "total_quantity": total_quantity,
                    "total_value": total_value
                }),
                "获取仓库库存列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取仓库库存列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取仓库库存列表失败".to_string()))
        }
    }
}

/// 年化库存周转：出库量 ÷ 期间平均库存量。
///
/// 平均库存取「期初 + 期末」均值，期初由当前库存回推：
/// `opening = current - (inbound - outbound)`。回推结果为负说明期间外调整或历史清理
/// 导致流水不完整，此时退化为用期末库存作平均，不产出负库存也不放大周转次数。
/// 返回 `(周转次数/年, 平均周转天数)`；平均库存或出库量为 0 时两者均为 0，
/// 避免除零和编造数值。
fn annualized_turnover(outbound: f64, inbound: f64, current_stock: f64) -> (f64, f64) {
    let opening = current_stock - (inbound - outbound);
    let average_stock = if opening < 0.0 {
        current_stock
    } else {
        (opening + current_stock) / 2.0
    };
    if average_stock <= 0.0 || outbound <= 0.0 {
        return (0.0, 0.0);
    }
    let rate = round2(outbound / average_stock);
    if rate <= 0.0 {
        return (0.0, 0.0);
    }
    (rate, round2(365.0 / rate))
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:inventory:read"])),
    path = "/api/wms/inventory/statistics",
    responses(
        (status = 200, description = "get_inventory_statistics OK")
    ),
    tag = "WMS/inventory"
)]
pub async fn get_inventory_statistics(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Query(params): Query<InventoryPaginationParams>,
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

    let warehouse_id = params.warehouse_id;
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    // 口径说明（与 wms 报表页字段一一对应，避免前端读不到键而永远显示 0）：
    // - total_items      库存行数；total_sku_count 物料去重数；warehouse_count / location_count 覆盖范围
    // - low_stock_count  有 min_quantity 且 0 < quantity <= min_quantity（不含缺货，避免与 out_of_stock 重复计）
    // - out_of_stock_count quantity <= 0；over_stock_count 有 max_quantity 且 quantity > max_quantity
    // - turnover_rate    近 12 个月出库量 / 期间平均库存量（期初由当前库存回推：期初 = 当前 - 净流入，
    //                    净流入仅计 inbound/return/outbound，手工 adjustment 不改周转口径），年化次数
    // - average_turnover_days = 365 / turnover_rate
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        WITH stock AS (
            SELECT
                COUNT(*)::bigint AS total_items,
                COUNT(DISTINCT material_code)::bigint AS total_sku_count,
                COUNT(DISTINCT warehouse_id)::bigint AS warehouse_count,
                COUNT(DISTINCT location_id)::bigint AS location_count,
                COALESCE(SUM(quantity), 0) AS total_quantity,
                COALESCE(SUM(available_quantity), 0) AS total_available,
                COALESCE(SUM(reserved_quantity), 0) AS total_reserved,
                COALESCE(SUM(total_value), 0) AS total_value,
                COUNT(*) FILTER (
                    WHERE quantity > 0 AND min_quantity IS NOT NULL AND quantity <= min_quantity
                )::bigint AS low_stock_count,
                COUNT(*) FILTER (WHERE quantity <= 0)::bigint AS out_of_stock_count,
                COUNT(*) FILTER (
                    WHERE max_quantity IS NOT NULL AND quantity > max_quantity
                )::bigint AS over_stock_count
            FROM wms.inventory
            WHERE tenant_id = $2::uuid
              AND ($1::uuid IS NULL OR warehouse_id = $1)
              AND deleted_at IS NULL
        ),
        flow AS (
            SELECT
                COALESCE(SUM(quantity) FILTER (WHERE movement_type IN ('inbound', 'return')), 0)::float8
                    AS inbound_quantity,
                COALESCE(SUM(quantity) FILTER (WHERE movement_type = 'outbound'), 0)::float8
                    AS outbound_quantity
            FROM wms.inventory_movements
            WHERE tenant_id = $2::uuid
              AND status = 'completed'
              AND performed_at >= NOW() - INTERVAL '12 months'
              AND ($1::uuid IS NULL OR from_warehouse_id = $1 OR to_warehouse_id = $1)
        )
        SELECT s.*, f.inbound_quantity, f.outbound_quantity
        FROM stock s CROSS JOIN flow f
        "#
    ))
    .bind(warehouse_id)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(row) => {
            let total_items = row.try_get::<i64, _>("total_items").unwrap_or(0);
            let total_sku_count = row.try_get::<i64, _>("total_sku_count").unwrap_or(0);
            let warehouse_count = row.try_get::<i64, _>("warehouse_count").unwrap_or(0);
            let location_count = row.try_get::<i64, _>("location_count").unwrap_or(0);
            let over_stock_count = row.try_get::<i64, _>("over_stock_count").unwrap_or(0);
            let inbound_quantity = row
                .try_get::<Option<f64>, _>("inbound_quantity")
                .ok()
                .flatten()
                .unwrap_or(0.0);
            let outbound_quantity = row
                .try_get::<Option<f64>, _>("outbound_quantity")
                .ok()
                .flatten()
                .unwrap_or(0.0);
            let total_quantity: f64 = big_decimal_to_f64(
                row.try_get::<Option<bigdecimal::BigDecimal>, _>("total_quantity")
                    .ok()
                    .flatten(),
            );
            let total_available: f64 = big_decimal_to_f64(
                row.try_get::<Option<bigdecimal::BigDecimal>, _>("total_available")
                    .ok()
                    .flatten(),
            );
            let total_reserved: f64 = big_decimal_to_f64(
                row.try_get::<Option<bigdecimal::BigDecimal>, _>("total_reserved")
                    .ok()
                    .flatten(),
            );
            let total_value: f64 = big_decimal_to_f64(
                row.try_get::<Option<bigdecimal::BigDecimal>, _>("total_value")
                    .ok()
                    .flatten(),
            );
            let low_stock_count = row.try_get::<i64, _>("low_stock_count").unwrap_or(0);
            let out_of_stock_count = row.try_get::<i64, _>("out_of_stock_count").unwrap_or(0);
            let (turnover_rate, average_turnover_days) =
                annualized_turnover(outbound_quantity, inbound_quantity, total_quantity);

            ApiResponse::success(
                serde_json::json!({
                    "total_items": total_items,
                    "total_sku_count": total_sku_count,
                    "warehouse_count": warehouse_count,
                    "location_count": location_count,
                    "total_quantity": total_quantity,
                    "total_available": total_available,
                    "total_reserved": total_reserved,
                    "total_value": total_value,
                    "low_stock_count": low_stock_count,
                    "out_of_stock_count": out_of_stock_count,
                    "over_stock_count": over_stock_count,
                    "turnover_rate": turnover_rate,
                    "average_turnover_days": average_turnover_days,
                    "warehouse_id": warehouse_id
                }),
                "获取库存统计成功",
            )
        }
        Err(e) => {
            tracing::error!("获取库存统计失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取库存统计失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/inventory/abc-analysis",
    responses(
        (status = 200, description = "get_abc_analysis OK")
    ),
    tag = "WMS/inventory"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_wrap)]
pub async fn get_abc_analysis(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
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
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT
            material_code,
            material_name,
            SUM(total_value) as value
        FROM wms.inventory
        WHERE tenant_id = $1::uuid
          AND deleted_at IS NULL
        GROUP BY material_code, material_name
        ORDER BY value DESC
        "#
    ))
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(rows) => {
            let total_value: f64 = rows
                .iter()
                .filter_map(|r| {
                    r.try_get::<Option<bigdecimal::BigDecimal>, _>("value")
                        .ok()
                        .flatten()
                })
                .filter_map(|v| v.to_f64())
                .sum();

            let mut items: Vec<serde_json::Value> = Vec::new();
            let mut cumulative_value = 0.0;

            for row in rows.iter() {
                let value: f64 = big_decimal_to_f64(
                    row.try_get::<Option<bigdecimal::BigDecimal>, _>("value")
                        .ok()
                        .flatten(),
                );
                cumulative_value += value;
                let percentage = if total_value > 0.0 {
                    cumulative_value / total_value * 100.0
                } else {
                    0.0
                };

                let category = if percentage <= 80.0 {
                    "A"
                } else if percentage <= 95.0 {
                    "B"
                } else {
                    "C"
                };

                items.push(serde_json::json!({
                    "material_code": row.try_get::<String, _>("material_code").unwrap_or_default(),
                    "material_name": row.try_get::<String, _>("material_name").unwrap_or_default(),
                    "value": value,
                    "percentage": percentage,
                    "category": category
                }));
            }

            let a_count = items.iter().filter(|i| i["category"] == "A").count() as i64;
            let b_count = items.iter().filter(|i| i["category"] == "B").count() as i64;
            let c_count = items.iter().filter(|i| i["category"] == "C").count() as i64;

            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total_sku": rows.len() as i64,
                    "total_value": total_value,
                    "a_count": a_count,
                    "b_count": b_count,
                    "c_count": c_count
                }),
                "获取ABC分析成功",
            )
        }
        Err(e) => {
            tracing::error!("获取ABC分析失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取ABC分析失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/inventory/turnover",
    responses(
        (status = 200, description = "get_turnover OK")
    ),
    tag = "WMS/inventory"
)]
pub async fn get_turnover(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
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
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT
            DATE_TRUNC('month', performed_at) as period,
            COUNT(*) as transaction_count,
            SUM(quantity) as total_quantity
        FROM wms.inventory_movements
        WHERE status = 'completed'
          AND tenant_id = $1::uuid
          AND performed_at >= NOW() - INTERVAL '6 months'
        GROUP BY DATE_TRUNC('month', performed_at)
        ORDER BY period ASC
        "#
    ))
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(rows) => {
            let items: Vec<serde_json::Value> = rows
                .iter()
                .map(|row| {
                    let period: Option<String> = row
                        .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("period")
                        .ok()
                        .flatten()
                        .map(|dt| dt.format("%Y-%m").to_string());
                    let transaction_count = row.try_get::<i64, _>("transaction_count").unwrap_or(0);
                    let total_quantity: f64 = big_decimal_to_f64(
                        row.try_get::<Option<bigdecimal::BigDecimal>, _>("total_quantity")
                            .ok()
                            .flatten(),
                    );

                    serde_json::json!({
                        "period": period,
                        "transaction_count": transaction_count,
                        "total_quantity": total_quantity
                    })
                })
                .collect();

            ApiResponse::success(
                serde_json::json!({ "items": items }),
                "获取库存周转数据成功",
            )
        }
        Err(e) => {
            tracing::error!("获取库存周转数据失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取库存周转数据失败".to_string()))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/inventory/value-by-warehouse",
    responses(
        (status = 200, description = "get_value_by_warehouse OK")
    ),
    tag = "WMS/inventory"
)]
pub async fn get_value_by_warehouse(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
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
    let tenant_id = match tenant_of(&claims, &headers) {
        Ok(t) => t,
        Err((_, msg)) => return ApiResponse::bad_request(&msg),
    };

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT
            i.warehouse_id,
            w.name as warehouse_name,
            SUM(i.total_value) as total_value,
            COUNT(*) as item_count
        FROM wms.inventory i
        LEFT JOIN wms.warehouses w ON i.warehouse_id = w.id
        WHERE i.tenant_id = $1::uuid
          AND i.deleted_at IS NULL
        GROUP BY i.warehouse_id, w.name
        ORDER BY total_value DESC
        "#
    ))
    .bind(tenant_id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(rows) => {
            let total_value: f64 = rows
                .iter()
                .filter_map(|r| {
                    r.try_get::<Option<bigdecimal::BigDecimal>, _>("total_value")
                        .ok()
                        .flatten()
                })
                .filter_map(|v| v.to_f64())
                .sum();

            let items: Vec<serde_json::Value> = rows
                .iter()
                .map(|row| {
                    let warehouse_id: Option<Uuid> = row
                        .try_get::<Option<Uuid>, _>("warehouse_id")
                        .ok()
                        .flatten();
                    let warehouse_name: Option<String> = row
                        .try_get::<Option<String>, _>("warehouse_name")
                        .ok()
                        .flatten();
                    let value: f64 = big_decimal_to_f64(
                        row.try_get::<Option<bigdecimal::BigDecimal>, _>("total_value")
                            .ok()
                            .flatten(),
                    );
                    let item_count = row.try_get::<i64, _>("item_count").unwrap_or(0);

                    serde_json::json!({
                        "warehouse_id": warehouse_id,
                        "warehouse_name": warehouse_name,
                        "total_value": value,
                        "item_count": item_count
                    })
                })
                .collect();

            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total_value": total_value
                }),
                "获取按仓库统计库存价值成功",
            )
        }
        Err(e) => {
            tracing::error!("获取按仓库统计库存价值失败: {}", e);
            ApiResponse::from(TopemsError::Internal(
                "获取按仓库统计库存价值失败".to_string(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inventory_pagination_params_deserialize() {
        let query = "search=MAT001&status=active";
        let params: InventoryPaginationParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.search.as_deref(), Some("MAT001"));
        assert_eq!(params.status.as_deref(), Some("active"));
    }

    #[test]
    fn test_inventory_pagination_params_default() {
        let query = "";
        let params: InventoryPaginationParams = serde_urlencoded::from_str(query).unwrap();
        assert!(params.search.is_none());
        assert!(params.status.is_none());
        assert!(params.page.is_none());
        assert!(params.page_size.is_none());
        assert!(params.warehouse_id.is_none());
    }

    #[test]
    fn test_inventory_pagination_params_only_status() {
        let query = "status=low_stock";
        let params: InventoryPaginationParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.status.as_deref(), Some("low_stock"));
        assert!(params.search.is_none());
    }

    #[test]
    fn test_inventory_pagination_params_with_pagination() {
        let query = "page=1&page_size=20&search=test";
        let params: InventoryPaginationParams = serde_urlencoded::from_str(query).unwrap();
        assert_eq!(params.page, Some(1));
        assert_eq!(params.page_size, Some(20));
        assert_eq!(params.search.as_deref(), Some("test"));
    }

    #[test]
    fn test_validate_amount_rejects_negative_and_non_finite() {
        assert!(validate_amount("库存数量", 0.0).is_ok());
        assert!(validate_amount("库存数量", 12.5).is_ok());
        assert!(validate_amount("库存数量", -0.01).is_err());
        assert!(validate_amount("库存数量", f64::NAN).is_err());
        assert!(validate_amount("库存数量", f64::INFINITY).is_err());
    }

    #[test]
    fn test_available_after_reserve() {
        assert_eq!(available_after_reserve(100.0, 30.0), 70.0);
        assert_eq!(available_after_reserve(100.0, 0.0), 100.0);
        // 预留大于总量（账实不一致）时不产出负可用量
        assert_eq!(available_after_reserve(10.0, 30.0), 0.0);
    }

    #[test]
    fn test_like_pattern_trims_and_escapes_wildcards() {
        assert_eq!(like_pattern("   "), None);
        assert_eq!(like_pattern("abc"), Some("%abc%".to_string()));
        // trim 后 \ % _ 三个元字符都要转义，顺序是先转义反斜杠再转义通配符
        assert_eq!(
            like_pattern(" a%b_c\\d "),
            Some("%a\\%b\\_c\\\\d%".to_string())
        );
    }

    #[test]
    fn test_normalize_pagination_bounds() {
        assert_eq!(normalize_page(None), 1);
        assert_eq!(normalize_page(Some(0)), 1);
        assert_eq!(normalize_page(Some(-5)), 1);
        assert_eq!(normalize_page(Some(3)), 3);
        assert_eq!(normalize_page_size(None), 20);
        assert_eq!(normalize_page_size(Some(0)), 1);
        assert_eq!(normalize_page_size(Some(-3)), 1);
        assert_eq!(normalize_page_size(Some(1000)), 100);
    }

    #[test]
    fn test_annualized_turnover_uses_opening_closing_average() {
        // 当前库存 100、近 12 个月入 400 出 300 → 期初 = 100 - (400 - 300) = 0
        // 平均库存 = (0 + 100) / 2 = 50 → 周转 300 / 50 = 6 次/年，周期 365 / 6 ≈ 60.83 天
        let (rate, days) = annualized_turnover(300.0, 400.0, 100.0);
        assert_eq!(rate, 6.0);
        assert_eq!(days, 60.83);
    }

    #[test]
    fn test_annualized_turnover_falls_back_to_closing_when_opening_negative() {
        // 回推期初为负（净流入大于期末库存）时退化为期末库存作平均，不放大周转次数
        let (rate, days) = annualized_turnover(10.0, 1000.0, 100.0);
        assert_eq!(rate, 0.1);
        assert_eq!(days, 3650.0);
    }

    #[test]
    fn test_annualized_turnover_zero_guards() {
        // 无出库：不产出周转率
        assert_eq!(annualized_turnover(0.0, 100.0, 50.0), (0.0, 0.0));
        // 平均库存为 0：避免除零
        assert_eq!(annualized_turnover(10.0, 10.0, 0.0), (0.0, 0.0));
        // 期初 10、期末 0（卖光）：平均 5 → 2 次/年
        assert_eq!(annualized_turnover(10.0, 0.0, 0.0), (2.0, 182.5));
    }
}
