use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    Json,
};
use chrono::Utc;
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use uuid::Uuid;

use crate::modules::smart_replenishment::status::{
    ReplenishmentOrderItemStatus, ReplenishmentOrderStatus,
};
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::scope::tenant_of;
use topems_shared_auth::auth::Claims;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::response::ApiResponse;
use topems_shared_core::TopemsError;

use super::models::{CreateOrderRequest, OrderListQuery, UpdateOrderRequest};

/// 读路径需要接受的历史状态：B37 之前的订单写的是 `active`，语义等于 `pending`。
///
/// 原实现把 `ARRAY['pending','confirmed','completed']` 与 `status = 'active'` 硬编码在 4 条 SQL 里，
/// `status.rs` 号称唯一值源却管不到这些位置。
const LEGACY_ORDER_READ_STATUSES: [&str; 1] = ["active"];

/// 订单行数量是库里的 `bigint` 正整数，换成金额用的 `f64` 时只有超过 2^53 才失精，
/// 业务上进不了这个量级；这里集中一处显式允许，避免散落裸 `as` 被 lint 逐个挑出来。
#[allow(clippy::cast_precision_loss, clippy::as_conversions)]
fn qty_as_f64(quantity: i64) -> f64 {
    quantity as f64
}

fn order_read_statuses() -> Vec<String> {
    ReplenishmentOrderStatus::DB_VALUES
        .iter()
        .chain(LEGACY_ORDER_READ_STATUSES.iter())
        .map(|s| (*s).to_string())
        .collect()
}

fn order_item_statuses() -> Vec<String> {
    ReplenishmentOrderItemStatus::DB_VALUES
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

fn order_row_to_json(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.try_get::<Option<Uuid>, _>("id").ok().flatten(),
        "order_number": row.try_get::<Option<String>, _>("order_number").ok().flatten(),
        "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok().flatten(),
        "warehouse_name": row.try_get::<Option<String>, _>("warehouse_name").ok().flatten(),
        "status": row.try_get::<Option<String>, _>("status").ok().flatten(),
        "total_quantity": row.try_get::<Option<i64>, _>("total_quantity").ok().flatten(),
        "total_amount": row.try_get::<Option<f64>, _>("total_amount").ok().flatten(),
        "created_at": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at").ok().flatten(),
        "updated_at": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("updated_at").ok().flatten(),
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/smart-replenishment/orders",
    tag = "smart_replenishment",
    operation_id = "list_orders",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_orders(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Query(params): Query<OrderListQuery>,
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
    // .min(100) 会把 0 变成 LIMIT 0、负数交给 PG 报错。
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;

    let status_filter = match params
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(raw) => match ReplenishmentOrderStatus::from_read_str(raw) {
            Some(status) => Some(status.as_db_str().to_string()),
            None => {
                return ApiResponse::bad_request(&format!(
                    "无效的补货订单状态：{raw}（可选：{}）",
                    ReplenishmentOrderStatus::DB_VALUES.join(" / ")
                ))
            }
        },
    };
    // 空串会格式化成 '%%'（匹配全部），等于绕过 NULL 分支。
    let search_filter = params
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));
    let read_statuses = order_read_statuses();

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, order_number, warehouse_id, warehouse_name,
               CASE WHEN status = 'active' THEN 'pending' ELSE status END AS status,
               total_quantity, total_amount::float8, created_at, updated_at
        FROM wms.replenishment_orders
        WHERE deleted_at IS NULL
          AND tenant_id = $3
          AND ($4::text IS NULL
               OR (CASE WHEN status = 'active' THEN 'pending' ELSE status END) = $4)
          AND status = ANY($6::text[])
          AND ($5::text IS NULL OR order_number ILIKE $5)
          AND ($7::uuid IS NULL OR warehouse_id = $7)
        ORDER BY created_at DESC
        LIMIT $1 OFFSET $2
        "#
    ))
    .bind(page_size)
    .bind(offset)
    .bind(tenant)
    .bind(&status_filter)
    .bind(&search_filter)
    .bind(&read_statuses)
    .bind(params.warehouse_id)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            // 原来 count 失败 unwrap_or_else(warn→0)，total 静默变 0，分页直接错乱。
            let total = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.replenishment_orders
                WHERE deleted_at IS NULL
                  AND tenant_id = $1
                  AND ($2::text IS NULL
                       OR (CASE WHEN status = 'active' THEN 'pending' ELSE status END) = $2)
                  AND status = ANY($4::text[])
                  AND ($3::text IS NULL OR order_number ILIKE $3)
                  AND ($5::uuid IS NULL OR warehouse_id = $5)
                "#
            ))
            .bind(tenant)
            .bind(&status_filter)
            .bind(&search_filter)
            .bind(&read_statuses)
            .bind(params.warehouse_id)
            .fetch_one(&mut **txn)
            .await;

            let total = match total {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("统计补货订单总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "统计补货订单总数失败".to_string(),
                    ));
                }
            };

            let items_json: Vec<serde_json::Value> = items.iter().map(order_row_to_json).collect();

            ApiResponse::success(
                serde_json::json!({
                    "items": items_json,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取补货订单列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取补货订单列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取补货订单列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:write"])),
    path = "/api/wms/smart-replenishment/orders",
    tag = "smart_replenishment",
    operation_id = "create_order",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn create_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateOrderRequest>,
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

    // 原来完全不校验：items 可为空（建出没有明细的空单）、quantity 默认 0、可为负数、
    // unit_price 可为负、sku/material_name/unit 缺失时用空串兜底（列是 NOT NULL 但接受 ''）。
    if req.items.is_empty() {
        return ApiResponse::bad_request("补货订单至少需要一条明细");
    }
    if req.items.len() > 200 {
        return ApiResponse::bad_request("补货订单明细不能超过 200 条");
    }
    for (idx, item) in req.items.iter().enumerate() {
        let no = idx + 1;
        if item.sku.trim().is_empty() {
            return ApiResponse::bad_request(&format!("第 {no} 行物料编码不能为空"));
        }
        if item.material_name.trim().is_empty() {
            return ApiResponse::bad_request(&format!("第 {no} 行物料名称不能为空"));
        }
        if item.unit.trim().is_empty() {
            return ApiResponse::bad_request(&format!("第 {no} 行单位不能为空"));
        }
        if item.quantity <= 0 {
            return ApiResponse::bad_request(&format!("第 {no} 行数量必须大于 0"));
        }
        if let Some(price) = item.unit_price {
            if !price.is_finite() || price < 0.0 {
                return ApiResponse::bad_request(&format!(
                    "第 {no} 行单价必须是不小于 0 的有限数值"
                ));
            }
        }
    }

    // 合计由服务端按明细算，不再采信请求体里的 total_quantity / total_amount
    // （原来两者都由客户端直接传、可任意伪造成 0 或负数）。
    let total_quantity: i64 = req.items.iter().map(|i| i.quantity).sum();
    let total_amount: f64 = req
        .items
        .iter()
        .map(|i| qty_as_f64(i.quantity) * i.unit_price.unwrap_or(0.0))
        .sum();

    let id = Uuid::new_v4();
    let now = Utc::now();
    // 原来 RO%Y%m%d%H%M%S 用 chrono::Local 且只到秒：本机时区随部署变化，同秒并发生成撞号，
    // 而 order_number 没有唯一约束。
    let order_number = format!(
        "RO{}{:03}{}",
        now.format("%Y%m%d%H%M%S"),
        now.timestamp_subsec_millis(),
        &Uuid::new_v4().simple().to_string()[..6]
    );

    // warehouse_id 原来直接 bind 到 $3::uuid：传非 UUID 字符串是 500 而不是 400；
    // 现在由 serde 解析成 Uuid，并显式校验该仓库确实属于本租户（否则可挂他租户仓库 id）。
    if let Some(warehouse_id) = req.warehouse_id {
        let exists = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "wms",
            "SELECT COUNT(*) FROM wms.warehouses
             WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(warehouse_id)
        .bind(tenant)
        .fetch_one(&mut **txn)
        .await;
        match exists {
            Ok(n) if n > 0 => {}
            Ok(_) => return ApiResponse::bad_request("指定的仓库不存在或已删除"),
            Err(e) => {
                tracing::error!("校验补货订单仓库失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("创建补货订单失败".to_string()));
            }
        }
    }

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.replenishment_orders (
            id, order_number, warehouse_id, warehouse_name, status,
            total_quantity, total_amount, created_at, updated_at, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $8, $9)
        RETURNING id, order_number, warehouse_id, warehouse_name, status,
                  total_quantity, total_amount::float8, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(&order_number)
    .bind(req.warehouse_id)
    .bind(req.warehouse_name.as_deref())
    .bind(ReplenishmentOrderStatus::DEFAULT.as_db_str())
    .bind(total_quantity)
    .bind(total_amount)
    .bind(now)
    .bind(tenant)
    .fetch_one(&mut **txn)
    .await;

    let order_row = match result {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("创建补货订单失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("创建补货订单失败".to_string()));
        }
    };

    let mut line_number = 1_i32;
    for item in &req.items {
        let line_total = qty_as_f64(item.quantity) * item.unit_price.unwrap_or(0.0);
        let inserted = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            INSERT INTO wms.replenishment_order_items (
                id, order_id, line_number, sku, material_name, specification,
                unit, quantity, unit_price, total_amount, status,
                created_at, updated_at, tenant_id
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $12, $13)
            "#
        ))
        .bind(Uuid::new_v4())
        .bind(id)
        .bind(line_number)
        .bind(item.sku.trim())
        .bind(item.material_name.trim())
        .bind(item.specification.as_deref())
        .bind(item.unit.trim())
        .bind(item.quantity)
        .bind(item.unit_price)
        .bind(line_total)
        .bind(ReplenishmentOrderItemStatus::DEFAULT.as_db_str())
        .bind(now)
        .bind(tenant)
        .execute(&mut **txn)
        .await;
        if let Err(e) = inserted {
            tracing::error!("写入补货明细失败: {}", e);
            // 不提交即回滚（请求事务由中间件在非 2xx 时回滚）。
            return ApiResponse::from(TopemsError::Internal(
                "创建补货单失败：明细写入失败".to_string(),
            ));
        }
        line_number += 1;
    }

    let payload = order_row_to_json(&order_row);
    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(payload, "创建补货订单成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/smart-replenishment/orders/{id}",
    tag = "smart_replenishment",
    operation_id = "get_order",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_order(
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

    let read_statuses = order_read_statuses();
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, order_number, warehouse_id, warehouse_name,
               CASE WHEN status = 'active' THEN 'pending' ELSE status END AS status,
               total_quantity, total_amount::float8, created_at, updated_at
        FROM wms.replenishment_orders
        WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
          AND status = ANY($3::text[])
        "#
    ))
    .bind(id)
    .bind(tenant)
    .bind(&read_statuses)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(row)) => ApiResponse::success(order_row_to_json(&row), "获取补货订单详情成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("补货订单不存在".to_string())),
        Err(e) => {
            tracing::error!("获取补货订单详情失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取补货订单详情失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:update"])),
    path = "/api/wms/smart-replenishment/orders/{id}",
    tag = "smart_replenishment",
    operation_id = "update_order",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn update_order(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateOrderRequest>,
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let now = Utc::now();

    // 通用编辑只允许改待确认订单的资料；状态只能走 confirm / complete 动作端点。
    if let Some(raw) = req.status.as_deref() {
        match ReplenishmentOrderStatus::from_read_str(raw) {
            Some(ReplenishmentOrderStatus::Pending) => {}
            _ => return ApiResponse::bad_request("补货订单状态只能通过确认/完成接口流转"),
        }
    }

    // 仓库 id 由 serde 解析成 Uuid（原来 as_str() 直接 bind $2::uuid，非法值 → 500），
    // 但要防止挂到别的租户的仓库上。
    if let Some(warehouse_id) = req.warehouse_id {
        let exists = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "wms",
            "SELECT COUNT(*) FROM wms.warehouses
             WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(warehouse_id)
        .bind(tenant)
        .fetch_one(&mut **txn)
        .await;
        match exists {
            Ok(n) if n > 0 => {}
            Ok(_) => return ApiResponse::bad_request("指定的仓库不存在或已删除"),
            Err(e) => {
                tracing::error!("校验补货订单仓库失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("更新补货订单失败".to_string()));
            }
        }
    }

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.replenishment_orders SET
            warehouse_id = COALESCE($2, warehouse_id),
            warehouse_name = COALESCE($3, warehouse_name),
            status = CASE WHEN status = 'active' THEN 'pending' ELSE status END,
            updated_at = $4
        WHERE id = $1 AND tenant_id = $5 AND deleted_at IS NULL
          AND status = ANY($6::text[])
        RETURNING id, order_number, warehouse_id, warehouse_name, status,
                  total_quantity, total_amount::float8, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(req.warehouse_id)
    .bind(
        req.warehouse_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    )
    .bind(now)
    .bind(tenant)
    .bind(ReplenishmentOrderStatus::confirm_from())
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(row) => {
            let payload = order_row_to_json(&row);
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(payload, "更新补货订单成功")
        }

        Err(sqlx::Error::RowNotFound) => {
            ApiResponse::conflict("补货订单不存在、已删除或当前状态不允许编辑")
        }
        Err(e) => {
            tracing::error!("更新补货订单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("更新补货订单失败".to_string()))
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["wms:delete"])),
    path = "/api/wms/smart-replenishment/orders/{id}",
    tag = "smart_replenishment",
    operation_id = "delete_order",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn delete_order(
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

    // 先软删主表并校验命中行：只允许待确认订单，0 行 → 409，且不再处理明细。
    let deleted = sqlx::query(only_own_schema_query!(
        "wms",
        "UPDATE wms.replenishment_orders SET deleted_at = NOW()
         WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL
           AND status = ANY($3::text[])"
    ))
    .bind(id)
    .bind(tenant)
    .bind(ReplenishmentOrderStatus::confirm_from())
    .execute(&mut **txn)
    .await;

    match deleted {
        Ok(r) if r.rows_affected() > 0 => {}
        Ok(_) => return ApiResponse::conflict("补货订单不存在、已删除或当前状态不允许删除"),
        Err(e) => {
            tracing::error!("删除补货订单失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("删除补货订单失败".to_string()));
        }
    }

    let items_deleted = sqlx::query(only_own_schema_query!(
        "wms",
        "UPDATE wms.replenishment_order_items SET deleted_at = NOW()
         WHERE order_id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant)
    .execute(&mut **txn)
    .await;
    if let Err(e) = items_deleted {
        tracing::error!("删除补货明细失败: {}", e);
        return ApiResponse::from(TopemsError::Internal("删除补货订单失败".to_string()));
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success("".to_string(), "删除补货订单成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/smart-replenishment/orders/{id}/items",
    tag = "smart_replenishment",
    operation_id = "list_order_items",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_order_items(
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

    // 明细状态只有 pending/confirmed/completed 三种，过滤本身不会吞行；但集合要绑常量，
    // 否则 status.rs 增删值时这里查不到也不报错。
    let item_statuses = order_item_statuses();
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, order_id, line_number, sku, material_name, specification,
               unit, quantity, unit_price::float8, total_amount::float8, status,
               created_at, updated_at
        FROM wms.replenishment_order_items
        WHERE order_id = $1 AND tenant_id = $2 AND deleted_at IS NULL
          AND status = ANY($3::text[])
        ORDER BY line_number
        "#
    ))
    .bind(id)
    .bind(tenant)
    .bind(&item_statuses)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let items_json: Vec<serde_json::Value> = items
                .iter()
                .map(|row| {
                    serde_json::json!({
                        "id": row.try_get::<Option<Uuid>, _>("id").ok().flatten(),
                        "order_id": row.try_get::<Option<Uuid>, _>("order_id").ok().flatten(),
                        "line_number": row.try_get::<Option<i32>, _>("line_number").ok().flatten(),
                        "sku": row.try_get::<Option<String>, _>("sku").ok().flatten(),
                        "material_name": row.try_get::<Option<String>, _>("material_name").ok().flatten(),
                        "specification": row.try_get::<Option<String>, _>("specification").ok().flatten(),
                        "unit": row.try_get::<Option<String>, _>("unit").ok().flatten(),
                        "quantity": row.try_get::<Option<i64>, _>("quantity").ok().flatten(),
                        "unit_price": row.try_get::<Option<f64>, _>("unit_price").ok().flatten(),
                        "total_amount": row.try_get::<Option<f64>, _>("total_amount").ok().flatten(),
                        "status": row.try_get::<Option<String>, _>("status").ok().flatten(),
                        "created_at": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at").ok().flatten(),
                        "updated_at": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("updated_at").ok().flatten(),
                    })
                })
                .collect();

            ApiResponse::success(
                serde_json::json!({
                    "items": items_json,
                    "total": items.len()
                }),
                "获取补货订单明细成功",
            )
        }
        Err(e) => {
            tracing::error!("获取补货订单明细失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取补货订单明细失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:write"])),
    path = "/api/wms/smart-replenishment/orders/{id}/confirm",
    tag = "smart_replenishment",
    operation_id = "confirm_order",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn confirm_order(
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let now = Utc::now();

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        WITH updated_order AS (
            UPDATE wms.replenishment_orders SET
                status = $3,
                updated_at = $2
            WHERE id = $1 AND tenant_id = $5 AND deleted_at IS NULL
              AND status = ANY($4::text[])
            RETURNING id, order_number, status, updated_at
        ),
        updated_items AS (
            UPDATE wms.replenishment_order_items i SET
                status = $6,
                updated_at = $2
            FROM updated_order o
            WHERE i.order_id = o.id
              AND i.tenant_id = $5 AND i.deleted_at IS NULL
              AND i.status = ANY($7::text[])
        )
        SELECT id, order_number, status, updated_at FROM updated_order
        "#
    ))
    .bind(id)
    .bind(now)
    .bind(ReplenishmentOrderStatus::Confirmed.as_db_str())
    .bind(ReplenishmentOrderStatus::confirm_from())
    .bind(tenant)
    .bind(ReplenishmentOrderItemStatus::Confirmed.as_db_str())
    .bind(ReplenishmentOrderItemStatus::confirm_from())
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(row) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(
                serde_json::json!({
                    "id": row.try_get::<Option<Uuid>, _>("id").ok().flatten(),
                    "order_number": row.try_get::<Option<String>, _>("order_number").ok().flatten(),
                    "status": row
                        .try_get::<Option<String>, _>("status")
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| ReplenishmentOrderStatus::Confirmed.as_db_str().to_string()),
                    "updated_at": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("updated_at").ok().flatten(),
                }),
                "确认补货订单成功",
            )
        }

        Err(sqlx::Error::RowNotFound) => {
            ApiResponse::conflict("补货订单不存在、已删除或当前状态不允许该操作")
        }
        Err(e) => {
            tracing::error!("确认补货订单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("确认补货订单失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:write"])),
    path = "/api/wms/smart-replenishment/orders/{id}/complete",
    tag = "smart_replenishment",
    operation_id = "complete_order",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn complete_order(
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
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    let now = Utc::now();

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        WITH updated_order AS (
            UPDATE wms.replenishment_orders SET
                status = $3,
                updated_at = $2
            WHERE id = $1 AND tenant_id = $5 AND deleted_at IS NULL
              AND status = ANY($4::text[])
            RETURNING id, order_number, status, updated_at
        ),
        updated_items AS (
            UPDATE wms.replenishment_order_items i SET
                status = $6,
                updated_at = $2
            FROM updated_order o
            WHERE i.order_id = o.id
              AND i.tenant_id = $5 AND i.deleted_at IS NULL
              AND i.status = ANY($7::text[])
        )
        SELECT id, order_number, status, updated_at FROM updated_order
        "#
    ))
    .bind(id)
    .bind(now)
    .bind(ReplenishmentOrderStatus::Completed.as_db_str())
    .bind(ReplenishmentOrderStatus::complete_from())
    .bind(tenant)
    .bind(ReplenishmentOrderItemStatus::Completed.as_db_str())
    .bind(ReplenishmentOrderItemStatus::complete_from())
    .fetch_one(&mut **txn)
    .await;

    match result {
        Ok(row) => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            ApiResponse::success(
                serde_json::json!({
                    "id": row.try_get::<Option<Uuid>, _>("id").ok().flatten(),
                    "order_number": row.try_get::<Option<String>, _>("order_number").ok().flatten(),
                    "status": row
                        .try_get::<Option<String>, _>("status")
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| ReplenishmentOrderStatus::Completed.as_db_str().to_string()),
                    "updated_at": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("updated_at").ok().flatten(),
                }),
                "完成补货订单成功",
            )
        }

        Err(sqlx::Error::RowNotFound) => {
            ApiResponse::conflict("补货订单不存在、已删除或当前状态不允许该操作")
        }
        Err(e) => {
            tracing::error!("完成补货订单失败: {}", e);
            ApiResponse::from(TopemsError::Internal("完成补货订单失败".to_string()))
        }
    }
}
