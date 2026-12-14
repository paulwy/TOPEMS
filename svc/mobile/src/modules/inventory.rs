use axum::{
    extract::{Query, State},
    http::HeaderMap,
    Json,
};
use serde::{Deserialize, Serialize};

use crate::modules::contract_util::{downstream_error, unwrap_data};
use topems_shared_core::error::TopemsError;
use topems_shared_core::response::ApiResponse;
use topems_shared_service_client::service_client::{api::wms_api::WmsApi, TypedServiceClient};

/// 上游 WMS/MES 按租户 + 权限鉴权，service token 不带租户会被 400「缺少租户上下文」拒掉。
/// 代理类写操作必须透传当前用户 access token，才能落到正确租户并保留权限判定。
fn with_user_token(
    client: &TypedServiceClient<WmsApi>,
    headers: &HeaderMap,
) -> TypedServiceClient<WmsApi> {
    crate::modules::service_proxy::user_scoped_client(client, headers)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateStocktakeRecordRequest {
    pub item_id: String,
    pub actual_quantity: i32,
}

#[derive(Debug, Clone, Deserialize, utoipa::ToSchema)]
pub struct CreateStocktakeTaskRequest {
    /// 盘点任务标题（前端 "title"，落到 WMS 盘点单 remarks）
    pub title: String,
    /// 仓库名称（前端传名称而非 UUID；按 name 精确匹配 WMS 仓库）
    pub warehouse: String,
    /// 可选：参与盘点的库存明细 ID 列表
    #[serde(default)]
    pub item_ids: Option<Vec<String>>,
    /// 可选：截止日期（YYYY-MM-DD，拼入 remarks）
    pub due_date: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ScanInventoryParams {
    pub barcode: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:inventory:read"])),
    path = "/inventory/items",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "inventory"
)]
pub async fn list_inventory_items(
    State(client): State<TypedServiceClient<WmsApi>>,
) -> ApiResponse<serde_json::Value> {
    match client.list_inventory_items(1, 100).await {
        Ok(data) => ApiResponse::success(unwrap_data(data), "获取库存列表成功"),
        Err(e) => {
            // WMS 上游未启动时优雅降级：返回空列表，与同文件 stocktake/inbound/outbound 兜底口径一致。
            tracing::warn!("调用WMS服务获取库存列表失败（降级空列表）: {}", e);
            ApiResponse::success(
                serde_json::json!({ "items": [], "total": 0, "degraded": true }),
                "获取库存列表成功（WMS 服务未接入，返回空态）",
            )
        }
    }
}

/// 创建库存明细项（前端 POST /inventory，透传 WMS 上游）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:inventory:write"])),
    path = "/inventory",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "inventory"
)]
pub async fn create_inventory_item(
    State(client): State<TypedServiceClient<WmsApi>>,
    Json(payload): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    match client.create_inventory(&payload).await {
        Ok(data) => ApiResponse::success(unwrap_data(data), "创建库存成功"),
        Err(e) => {
            // 4xx 业务错误透传；连接失败/5xx 降级为 503 未接入
            if let TopemsError::ServiceError { status_code, .. } = &e {
                if (400..500).contains(status_code) {
                    return downstream_error(&e, "创建库存失败");
                }
            }
            tracing::warn!("调用WMS服务创建库存失败（降级503未接入）: {}", e);
            ApiResponse::unavailable("上游服务未接入：WMS，创建库存未执行")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:inventory:read"])),
    path = "/inventory/items/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "inventory"
)]
pub async fn get_inventory_item(
    State(client): State<TypedServiceClient<WmsApi>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<serde_json::Value> {
    match client.get_inventory_item(&id).await {
        Ok(data) => ApiResponse::success(unwrap_data(data), "获取库存详情成功"),
        Err(e) => {
            // WMS 上游未启动时优雅降级：返回 null 数据（与 contract_fallback detail_missing 口径一致）。
            tracing::warn!("调用WMS服务获取库存详情失败（降级 null）: {}", e);
            ApiResponse::success(
                serde_json::Value::Null,
                "获取库存详情成功（WMS 服务未接入，返回空态）",
            )
        }
    }
}

/// 更新库存（前端 PUT /inventory/{id} → WmsApi.update_inventory）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/inventory/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn update_inventory_item(
    State(client): State<TypedServiceClient<WmsApi>>,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(payload): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    match client.update_inventory(&id, &payload).await {
        Ok(data) => ApiResponse::success(unwrap_data(data), "更新库存成功"),
        Err(e) => {
            // 4xx 业务错误透传；连接失败/5xx 降级为 503 未接入
            if let TopemsError::ServiceError { status_code, .. } = &e {
                if (400..500).contains(status_code) {
                    return downstream_error(&e, "更新库存失败");
                }
            }
            tracing::warn!("调用WMS服务更新库存失败（降级503未接入）: {}", e);
            ApiResponse::unavailable("上游服务未接入：WMS，更新库存未执行")
        }
    }
}

/// 删除库存（前端 DELETE /inventory/{id} → WmsApi.delete_inventory）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mobile:write"])),
    path = "/api/mobile/inventory/{id}",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn delete_inventory_item(
    State(client): State<TypedServiceClient<WmsApi>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<serde_json::Value> {
    match client.delete_inventory(&id).await {
        Ok(data) => ApiResponse::success(unwrap_data(data), "删除库存成功"),
        Err(e) => {
            // 4xx 业务错误透传；连接失败/5xx 降级为 503 未接入
            if let TopemsError::ServiceError { status_code, .. } = &e {
                if (400..500).contains(status_code) {
                    return downstream_error(&e, "删除库存失败");
                }
            }
            tracing::warn!("调用WMS服务删除库存失败（降级503未接入）: {}", e);
            ApiResponse::unavailable("上游服务未接入：WMS，删除库存未执行")
        }
    }
}

/// 低库存列表（前端 GET /inventory/low-stock → WMS /inventory/low-stock）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/inventory/low-stock",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn list_low_stock_items(
    State(client): State<TypedServiceClient<WmsApi>>,
) -> ApiResponse<serde_json::Value> {
    match client.list_low_stock_inventory().await {
        Ok(data) => ApiResponse::success(unwrap_data(data), "获取低库存列表成功"),
        Err(e) => {
            tracing::warn!("调用WMS服务获取低库存列表失败（降级空列表）: {}", e);
            ApiResponse::success(
                serde_json::json!({ "items": [], "total": 0, "degraded": true }),
                "获取低库存列表成功（WMS 服务未接入，返回空态）",
            )
        }
    }
}

/// 扫码查库存（前端 GET /inventory/scan?barcode= → 列表内按条码/编码过滤）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:read"])),
    path = "/api/mobile/inventory/scan",
    tag = "mobile",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found")
    )
)]
pub async fn scan_inventory(
    State(client): State<TypedServiceClient<WmsApi>>,
    Query(params): Query<ScanInventoryParams>,
) -> ApiResponse<serde_json::Value> {
    let barcode = params.barcode.unwrap_or_default();
    if barcode.is_empty() {
        return ApiResponse::bad_request("缺少条码参数");
    }

    match client.list_inventory_items(1, 100).await {
        Ok(data) => {
            // WMS 返回可能是 { items: [...] } 或纯数组，兼容两种结构
            let items = if let Some(arr) = data.get("items").and_then(|v| v.as_array()) {
                arr.clone()
            } else if let Some(arr) = data.as_array() {
                arr.clone()
            } else {
                Vec::new()
            };
            let found = items.iter().find(|item| {
                ["barcode", "code", "material_code", "sku"].iter().any(|k| {
                    item.get(*k)
                        .and_then(|v| v.as_str())
                        .map(|v| v.eq_ignore_ascii_case(&barcode))
                        .unwrap_or(false)
                })
            });
            match found {
                Some(item) => ApiResponse::success(item.clone(), "扫码查询成功"),
                None => ApiResponse::success(serde_json::Value::Null, "未找到对应库存"),
            }
        }
        Err(e) => {
            tracing::warn!("调用WMS服务扫码查询失败（降级 null）: {}", e);
            ApiResponse::success(
                serde_json::Value::Null,
                "扫码查询成功（WMS 服务未接入，返回空态）",
            )
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:inventory:read"])),
    path = "/inventory/stocktake",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "inventory"
)]
pub async fn list_stocktake_tasks(
    State(client): State<TypedServiceClient<WmsApi>>,
) -> ApiResponse<serde_json::Value> {
    match client.list_stocktake_tasks(1, 100).await {
        Ok(data) => ApiResponse::success(
            serde_json::json!({ "items": data, "total": data.len() }),
            "获取盘点任务列表成功",
        ),
        Err(e) => {
            // WMS 上游暂未实现盘点任务端点（探测 404），轻量兜底返回空列表，待上游支持。
            tracing::error!("调用WMS服务获取盘点任务失败（兜底空列表）: {}", e);
            ApiResponse::success(
                serde_json::json!({ "items": [], "total": 0, "degraded": true }),
                "获取盘点任务列表成功（WMS 服务未接入，返回空态）",
            )
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:inventory:write"])),
    path = "/inventory/stocktake",
    request_body = CreateStocktakeTaskRequest,
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "仓库不存在或参数非法"),
        (status = 503, description = "上游 WMS 未接入，盘点任务未创建")
    ),
    tag = "inventory"
)]
pub async fn create_stocktake_task(
    State(client): State<TypedServiceClient<WmsApi>>,
    headers: HeaderMap,
    Json(payload): Json<CreateStocktakeTaskRequest>,
) -> ApiResponse<serde_json::Value> {
    let client = with_user_token(&client, &headers);
    let warehouse_name = payload.warehouse.trim().to_string();
    if warehouse_name.is_empty() || payload.title.trim().is_empty() {
        return ApiResponse::bad_request("盘点任务标题与仓库不能为空");
    }

    // 1) 前端传仓库名称，WMS 要 warehouse_id：先按名称解析真实仓库
    let warehouses = match client.list_warehouses(1, 200).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("调用WMS服务查询仓库失败（盘点任务未创建）: {}", e);
            return ApiResponse::unavailable("上游服务未接入：WMS，盘点任务未创建");
        }
    };
    let matched = warehouses.iter().find(|w| {
        w.get("name")
            .and_then(|v| v.as_str())
            .map(|n| n.eq_ignore_ascii_case(&warehouse_name))
            .unwrap_or(false)
    });
    let Some(warehouse) = matched else {
        return ApiResponse::bad_request("仓库不存在或已停用");
    };
    let warehouse_id = warehouse
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    if warehouse_id.is_empty() {
        return ApiResponse::bad_request("仓库记录缺少 id");
    }

    // 2) 生成盘点单号 + 组装备注（标题 / 截止日期）
    let now = chrono::Utc::now();
    let stock_take_number = format!(
        "ST-{}-{}",
        now.format("%Y%m%d%H%M%S"),
        &uuid::Uuid::new_v4().to_string()[..6]
    );
    let mut remarks = format!("{}（移动端创建）", payload.title.trim());
    if let Some(due) = payload
        .due_date
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
    {
        remarks.push_str(&format!("；截止 {due}"));
    }

    let created = match client
        .create_stock_take(&serde_json::json!({
            "warehouse_id": warehouse_id,
            "stock_take_number": stock_take_number,
            "remarks": remarks,
        }))
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("调用WMS服务创建盘点任务失败（未执行）: {}", e);
            return ApiResponse::unavailable("上游服务未接入：WMS，盘点任务未创建");
        }
    };
    let created = unwrap_data(created);
    let task_id = created
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_default();
    if task_id.is_empty() {
        return ApiResponse::server_error("WMS 未返回盘点任务 id");
    }

    // 3) 指定了明细就逐条挂到盘点单（expected_quantity 取系统现存量，不编造）
    let mut attached = 0usize;
    let mut failed: Vec<String> = Vec::new();
    if let Some(ids) = payload.item_ids.as_ref() {
        for item_id in ids {
            let expected = match client.get_inventory_item(item_id).await {
                Ok(v) => {
                    let item = unwrap_data(v);
                    item.get("quantity")
                        .and_then(|q| {
                            q.as_f64()
                                .or_else(|| q.as_str().and_then(|s| s.parse().ok()))
                        })
                        .unwrap_or(0.0)
                }
                Err(e) => {
                    tracing::warn!("盘点明细 {item_id} 查询库存失败: {}", e);
                    failed.push(item_id.clone());
                    continue;
                }
            };
            let body = serde_json::json!({
                "inventory_item_id": item_id,
                "expected_quantity": expected,
            });
            match client.create_stocktake_record(&task_id, &body).await {
                Ok(_) => attached += 1,
                Err(e) => {
                    tracing::warn!("盘点明细 {item_id} 挂载失败: {}", e);
                    failed.push(item_id.clone());
                }
            }
        }
    }

    let status = match created.get("status").and_then(|v| v.as_str()) {
        Some("in_progress") => "in_progress",
        Some("completed") => "completed",
        Some("cancelled") => "cancelled",
        _ => "pending",
    };
    ApiResponse::success(
        serde_json::json!({
            "id": task_id,
            "title": payload.title,
            "warehouse": warehouse_name,
            "warehouse_id": warehouse_id,
            "stock_take_number": stock_take_number,
            "status": status,
            "total_items": payload.item_ids.as_ref().map(|v| v.len()).unwrap_or(0),
            "counted_items": 0,
            "attached_items": attached,
            "failed_items": failed,
            "due_date": payload.due_date,
            "created_at": now.to_rfc3339(),
        }),
        "创建盘点任务成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mobile:inventory:write"])),
    path = "/inventory/stocktake/{task_id}/records",
    params(
("task_id" = String, Path, description = "task_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "inventory"
)]
pub async fn create_stocktake_record(
    State(client): State<TypedServiceClient<WmsApi>>,
    headers: HeaderMap,
    axum::extract::Path(task_id): axum::extract::Path<String>,
    Json(payload): Json<CreateStocktakeRecordRequest>,
) -> ApiResponse<serde_json::Value> {
    let client = with_user_token(&client, &headers);
    // WMS 的盘点明细入参是 inventory_item_id + expected_quantity（系统数），
    // 前端只给 item_id + actual_quantity：先查库存拿到系统数，再落实际数，避免字段名不匹配 400。
    let expected = match client.get_inventory_item(&payload.item_id).await {
        Ok(v) => {
            let item = unwrap_data(v);
            item.get("quantity")
                .and_then(|q| {
                    q.as_f64()
                        .or_else(|| q.as_str().and_then(|s| s.parse().ok()))
                })
                .unwrap_or(0.0)
        }
        Err(e) => {
            tracing::warn!(
                "查询库存明细 {} 失败（盘点记录未创建）: {}",
                payload.item_id,
                e
            );
            return ApiResponse::unavailable("上游服务未接入：WMS，创建盘点记录未执行");
        }
    };
    let data = serde_json::json!({
        "inventory_item_id": payload.item_id,
        "expected_quantity": expected,
        "actual_quantity": payload.actual_quantity,
    });

    match client.create_stocktake_record(&task_id, &data).await {
        Ok(data) => ApiResponse::success(unwrap_data(data), "创建盘点记录成功"),
        Err(e) => {
            tracing::warn!("调用WMS服务创建盘点记录失败（降级503未接入）: {}", e);
            ApiResponse::unavailable("上游服务未接入：WMS，创建盘点记录未执行")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:inventory:read"])),
    path = "/inventory/inbound",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "inventory"
)]
pub async fn list_inbound_orders(
    State(client): State<TypedServiceClient<WmsApi>>,
) -> ApiResponse<serde_json::Value> {
    match client.list_inbound_orders(1, 100).await {
        Ok(items) => ApiResponse::success(
            serde_json::json!({ "items": items, "total": items.len() }),
            "获取入库单列表成功",
        ),
        Err(e) => {
            // WMS 上游入库单响应暂无法解码，轻量兜底返回空列表，待上游支持。
            tracing::error!("调用WMS服务获取入库单列表失败（兜底空列表）: {}", e);
            ApiResponse::success(
                serde_json::json!({ "items": [], "total": 0, "degraded": true }),
                "获取入库单列表成功（WMS 服务未接入，返回空态）",
            )
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:inventory:read"])),
    path = "/inventory/outbound",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "inventory"
)]
pub async fn list_outbound_orders(
    State(client): State<TypedServiceClient<WmsApi>>,
    headers: axum::http::HeaderMap,
) -> ApiResponse<serde_json::Value> {
    // 用户身份客户端：服务身份在 WMS 侧缺租户上下文会 400，且出库单本身要按
    // 请求用户可见范围过滤，不能走跨租户通道。
    let client = super::service_proxy::user_scoped_client(&client, &headers);
    match client.list_outbound_orders(1, 100).await {
        Ok(items) => ApiResponse::success(
            serde_json::json!({ "items": items, "total": items.len() }),
            "获取出库单列表成功",
        ),
        Err(e) => {
            // WMS 上游出库单响应暂无法解码，轻量兜底返回空列表，待上游支持。
            tracing::error!("调用WMS服务获取出库单列表失败（兜底空列表）: {}", e);
            ApiResponse::success(
                serde_json::json!({ "items": [], "total": 0, "degraded": true }),
                "获取出库单列表成功（WMS 服务未接入，返回空态）",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip<T: Serialize + for<'de> Deserialize<'de>>(item: &T) {
        let json = serde_json::to_string(item).unwrap();
        let v1: serde_json::Value = serde_json::from_str(&json).unwrap();
        let back: T = serde_json::from_str(&json).unwrap();
        // roundtrip verified by JSON comparison
        let json2 = serde_json::to_string(&back).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&json2).unwrap();
        assert_eq!(v1, v2);
    }

    #[test]
    fn create_stocktake_record_request_roundtrip() {
        roundtrip(&CreateStocktakeRecordRequest {
            item_id: "item001".into(),
            actual_quantity: 50,
        });
    }
}

/// 前端裸路径别名：`GET /api/mobile/inventory/{id}`（与 `/inventory/items/{id}` 同 handler）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mobile:inventory:read"])),
    path = "/api/mobile/inventory/{id}",
    params(("id" = String, Path, description = "库存 ID")),
    tag = "Mobile",
    responses((status = 200, description = "库存详情"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_inventory_item_route_alias(
    State(client): State<TypedServiceClient<WmsApi>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<serde_json::Value> {
    get_inventory_item(State(client), axum::extract::Path(id)).await
}
