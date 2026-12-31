use axum::{
    extract::{Extension, Path, Query, State},
    Json,
};
use chrono::Utc;
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::{ApiResponse, PaginationParams};
use topems_shared_core::TopemsError;

/// 当前租户：本模块的写操作必须带有效租户，缺失时拒绝（与 sync_records 的 require_tenant_write 同口径）。
fn tenant_of_claims(claims: &Claims) -> Option<Uuid> {
    claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
        .filter(|t| !t.is_nil())
}

/// 批量上限：原来对 `ids` 没有任何条数限制，几千条会串行发几千条 UPDATE 占住事务。
const BATCH_UPDATE_LIMIT: usize = 500;

/// 安全库存设置的部分更新补丁。
///
/// `None` = 请求未带该字段（保持不变），`Some(None)` = 显式传 null（清空该列），
/// `Some(Some(v))` = 赋新值。原实现统一 `COALESCE($n, col)`，语义是「传 null 也无视」，
/// 于是 `max_stock` 这类可空列一旦设过值就再也清不掉。
#[derive(Debug, Default, Clone)]
struct SafetyStockPatch {
    safety_stock: Option<Option<f64>>,
    reorder_point: Option<Option<f64>>,
    max_stock: Option<Option<f64>>,
    safety_factor: Option<Option<f64>>,
    lead_time_days: Option<Option<i32>>,
    consumption_days: Option<Option<i32>>,
}

impl SafetyStockPatch {
    fn from_json(req: &serde_json::Value) -> Result<Self, String> {
        Ok(Self {
            safety_stock: pick_nullable_f64(req, "safety_stock")?,
            reorder_point: pick_nullable_f64(req, "reorder_point")?,
            max_stock: pick_nullable_f64(req, "max_stock")?,
            safety_factor: pick_nullable_f64(req, "safety_factor")?,
            lead_time_days: pick_nullable_i32(req, "lead_time_days")?,
            consumption_days: pick_nullable_i32(req, "consumption_days")?,
        })
    }

    fn is_empty(&self) -> bool {
        self.safety_stock.is_none()
            && self.reorder_point.is_none()
            && self.max_stock.is_none()
            && self.safety_factor.is_none()
            && self.lead_time_days.is_none()
            && self.consumption_days.is_none()
    }
}

/// 取可空数字字段：缺省 → None；显式 null → Some(None)；数字 → Some(Some(v))；负数/非数字 → Err。
fn pick_nullable_f64(req: &serde_json::Value, key: &str) -> Result<Option<Option<f64>>, String> {
    match req.get(key) {
        None => Ok(None),
        Some(serde_json::Value::Null) => Ok(Some(None)),
        Some(v) => match v.as_f64() {
            Some(n) if n.is_finite() && n >= 0.0 => Ok(Some(Some(n))),
            Some(_) => Err(format!("{key} 不能为负数")),
            None => Err(format!("{key} 必须是数字或 null")),
        },
    }
}

fn pick_nullable_i32(req: &serde_json::Value, key: &str) -> Result<Option<Option<i32>>, String> {
    match req.get(key) {
        None => Ok(None),
        Some(serde_json::Value::Null) => Ok(Some(None)),
        Some(v) => match v.as_i64() {
            Some(n) if (0..=i64::from(i32::MAX)).contains(&n) => Ok(Some(i32::try_from(n).ok())),
            Some(_) => Err(format!("{key} 必须是 0 以上的整数")),
            None => Err(format!("{key} 必须是整数或 null")),
        },
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/smart-replenishment/safety-stock",
    tag = "smart_replenishment",
    operation_id = "list_safety_stock",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_safety_stock(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PaginationParams>,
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
    let page = params.page.unwrap_or(1).max(1);
    // page_size 原来只 .min(100)：0 会退化成 LIMIT 0，负数被 PG 拒绝成 500。
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let tenant = match tenant_of_claims(&claims) {
        Some(t) => t,
        None => return ApiResponse::bad_request("缺少租户上下文：无法查询安全库存设置"),
    };

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, warehouse_id, warehouse_name, material_code, material_name,
               specification, safety_stock::float8, reorder_point::float8, max_stock::float8,
               safety_factor::float8, lead_time_days, consumption_days,
               updated_at
        FROM wms.safety_stock_settings
        WHERE tenant_id = $3::uuid AND deleted_at IS NULL
        ORDER BY warehouse_id, material_code
        LIMIT $1 OFFSET $2
        "#
    ))
    .bind(page_size)
    .bind(offset)
    .bind(tenant)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            // 原来 unwrap_or_else(warn→0)：统计失败被吞成 total=0，前端分页静默错乱。
            let total = match sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.safety_stock_settings
                WHERE tenant_id = $1::uuid AND deleted_at IS NULL
                "#
            ))
            .bind(tenant)
            .fetch_one(&mut **txn)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("统计安全库存设置总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "统计安全库存设置总数失败".to_string(),
                    ));
                }
            };

            let items_json: Vec<serde_json::Value> = items.iter().map(|row| serde_json::json!({
                "id": row.try_get::<Option<Uuid>, _>("id").ok().flatten(),
                "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok(),
                "warehouse_name": row.try_get::<Option<String>, _>("warehouse_name").ok(),
                "material_code": row.try_get::<Option<String>, _>("material_code").ok().flatten(),
                "material_name": row.try_get::<Option<String>, _>("material_name").ok().flatten(),
                "specification": row.try_get::<Option<String>, _>("specification").ok(),
                "safety_stock": row.try_get::<Option<f64>, _>("safety_stock").ok().flatten(),
                "reorder_point": row.try_get::<Option<f64>, _>("reorder_point").ok().flatten(),
                "max_stock": row.try_get::<Option<f64>, _>("max_stock").ok(),
                "safety_factor": row.try_get::<Option<f64>, _>("safety_factor").ok(),
                "lead_time_days": row.try_get::<Option<i32>, _>("lead_time_days").ok(),
                "consumption_days": row.try_get::<Option<i32>, _>("consumption_days").ok(),
                "updated_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("updated_at").ok(),
            })).collect();

            ApiResponse::success(
                serde_json::json!({
                    "items": items_json,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取安全库存设置列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取安全库存设置列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal(
                "获取安全库存设置列表失败".to_string(),
            ))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/smart-replenishment/safety-stock/{id}",
    tag = "smart_replenishment",
    operation_id = "get_safety_stock",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_safety_stock(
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

    let tenant = match tenant_of_claims(&claims) {
        Some(t) => t,
        None => return ApiResponse::bad_request("缺少租户上下文：无法查询安全库存设置"),
    };
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, warehouse_id, warehouse_name, material_code, material_name,
               specification, safety_stock::float8, reorder_point::float8, max_stock::float8,
               safety_factor::float8, lead_time_days, consumption_days,
               created_at, updated_at
        FROM wms.safety_stock_settings
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(row)) => ApiResponse::success(
            serde_json::json!({
                "id": row.try_get::<Option<Uuid>, _>("id").ok().flatten(),
                "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok(),
                "warehouse_name": row.try_get::<Option<String>, _>("warehouse_name").ok(),
                "material_code": row.try_get::<Option<String>, _>("material_code").ok().flatten(),
                "material_name": row.try_get::<Option<String>, _>("material_name").ok().flatten(),
                "specification": row.try_get::<Option<String>, _>("specification").ok(),
                "safety_stock": row.try_get::<Option<f64>, _>("safety_stock").ok().flatten(),
                "reorder_point": row.try_get::<Option<f64>, _>("reorder_point").ok().flatten(),
                "max_stock": row.try_get::<Option<f64>, _>("max_stock").ok(),
                "safety_factor": row.try_get::<Option<f64>, _>("safety_factor").ok(),
                "lead_time_days": row.try_get::<Option<i32>, _>("lead_time_days").ok(),
                "consumption_days": row.try_get::<Option<i32>, _>("consumption_days").ok(),
                "created_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok(),
                "updated_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("updated_at").ok(),
            }),
            "获取安全库存设置详情成功",
        ),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound(
            "安全库存设置不存在".to_string(),
        )),
        Err(e) => {
            tracing::error!("获取安全库存设置详情失败: {}", e);
            ApiResponse::from(TopemsError::Internal(
                "获取安全库存设置详情失败".to_string(),
            ))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:update"])),
    path = "/api/wms/smart-replenishment/safety-stock/{id}",
    tag = "smart_replenishment",
    operation_id = "update_safety_stock",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "参数非法（负数、非数字、无有效字段）"),
        (status = 404, description = "安全库存设置不存在")
    ),
)]
pub async fn update_safety_stock(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<serde_json::Value>,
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
    let tenant = match tenant_of_claims(&claims) {
        Some(t) => t,
        None => return ApiResponse::bad_request("缺少租户上下文：无法更新安全库存设置"),
    };
    let patch = match SafetyStockPatch::from_json(&req) {
        Ok(p) => p,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if patch.is_empty() {
        return ApiResponse::bad_request(
            "请求未包含任何可更新字段（safety_stock / reorder_point / max_stock / safety_factor / lead_time_days / consumption_days）",
        );
    }

    let now = Utc::now();

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.safety_stock_settings SET
            safety_stock = CASE WHEN $2::bool THEN $3 ELSE safety_stock END,
            reorder_point = CASE WHEN $4::bool THEN $5 ELSE reorder_point END,
            max_stock = CASE WHEN $6::bool THEN $7 ELSE max_stock END,
            safety_factor = CASE WHEN $8::bool THEN $9 ELSE safety_factor END,
            lead_time_days = CASE WHEN $10::bool THEN $11 ELSE lead_time_days END,
            consumption_days = CASE WHEN $12::bool THEN $13 ELSE consumption_days END,
            updated_at = $14
        WHERE id = $1 AND tenant_id = $15::uuid AND deleted_at IS NULL
        RETURNING id, warehouse_id, warehouse_name, material_code, material_name,
                  specification, safety_stock::float8, reorder_point::float8, max_stock::float8,
                  safety_factor::float8, lead_time_days, consumption_days, updated_at
        "#
    ))
    .bind(id)
    .bind(patch.safety_stock.is_some())
    .bind(patch.safety_stock.flatten())
    .bind(patch.reorder_point.is_some())
    .bind(patch.reorder_point.flatten())
    .bind(patch.max_stock.is_some())
    .bind(patch.max_stock.flatten())
    .bind(patch.safety_factor.is_some())
    .bind(patch.safety_factor.flatten())
    .bind(patch.lead_time_days.is_some())
    .bind(patch.lead_time_days.flatten())
    .bind(patch.consumption_days.is_some())
    .bind(patch.consumption_days.flatten())
    .bind(now)
    .bind(tenant)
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
                    "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok(),
                    "warehouse_name": row.try_get::<Option<String>, _>("warehouse_name").ok(),
                    "material_code": row.try_get::<Option<String>, _>("material_code").ok().flatten(),
                    "material_name": row.try_get::<Option<String>, _>("material_name").ok().flatten(),
                    "specification": row.try_get::<Option<String>, _>("specification").ok(),
                    "safety_stock": row.try_get::<Option<f64>, _>("safety_stock").ok().flatten(),
                    "reorder_point": row.try_get::<Option<f64>, _>("reorder_point").ok().flatten(),
                    "max_stock": row.try_get::<Option<f64>, _>("max_stock").ok(),
                    "safety_factor": row.try_get::<Option<f64>, _>("safety_factor").ok(),
                    "lead_time_days": row.try_get::<Option<i32>, _>("lead_time_days").ok(),
                    "consumption_days": row.try_get::<Option<i32>, _>("consumption_days").ok(),
                    // 原来回 now.to_string()（裸 NaiveDateTime 文本，与 GET 的 RFC3339 不一致），
                    // 现在回库里的真实 updated_at。
                    "updated_at": row.try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("updated_at").ok().flatten(),
                }),
                "更新安全库存设置成功",
            )
        }

        Err(sqlx::Error::RowNotFound) => ApiResponse::from(TopemsError::ResourceNotFound(
            "安全库存设置不存在".to_string(),
        )),
        Err(e) => {
            tracing::error!("更新安全库存设置失败: {}", e);
            ApiResponse::from(TopemsError::Internal("更新安全库存设置失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:write"])),
    path = "/api/wms/smart-replenishment/safety-stock/batch-update",
    tag = "smart_replenishment",
    operation_id = "batch_update_safety_stock",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "ids 缺失/为空/超上限或字段非法"),
        (status = 500, description = "批量更新失败（整体回滚）")
    ),
)]
pub async fn batch_update_safety_stock(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<serde_json::Value>,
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
    let tenant = match tenant_of_claims(&claims) {
        Some(t) => t,
        None => return ApiResponse::bad_request("缺少租户上下文：无法批量更新安全库存设置"),
    };

    // 原来对 ids 没有任何校验：非数组/空数组/非法 UUID 都静默返回 updated_count=0，
    // 条数也不设上限，几千个 id 会在一个事务里串行跑几千条 UPDATE。
    // 另外前端 advancedReplenishmentApi.batchUpdateSafetyStock 发的是
    // `{updates:[{id, safety_stock, reorder_point, max_stock}]}`，后端只认 `ids` + 顶层字段，
    // `updates` 被 serde 丢弃 → 批量更新永远「成功更新 0 条」。现在两种形状都收。
    let targets = match batch_targets(&req) {
        Ok(t) => t,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

    let now = Utc::now();
    let mut updated_count: i64 = 0;
    let mut missing_ids: Vec<Uuid> = Vec::new();
    for (id, patch) in targets {
        let result = sqlx::query(only_own_schema_query!(
            "wms",
            r#"
            UPDATE wms.safety_stock_settings SET
                safety_stock = CASE WHEN $2::bool THEN $3 ELSE safety_stock END,
                reorder_point = CASE WHEN $4::bool THEN $5 ELSE reorder_point END,
                max_stock = CASE WHEN $6::bool THEN $7 ELSE max_stock END,
                safety_factor = CASE WHEN $8::bool THEN $9 ELSE safety_factor END,
                lead_time_days = CASE WHEN $10::bool THEN $11 ELSE lead_time_days END,
                consumption_days = CASE WHEN $12::bool THEN $13 ELSE consumption_days END,
                updated_at = $14
            WHERE id = $1 AND tenant_id = $15::uuid AND deleted_at IS NULL
            "#
        ))
        .bind(id)
        .bind(patch.safety_stock.is_some())
        .bind(patch.safety_stock.flatten())
        .bind(patch.reorder_point.is_some())
        .bind(patch.reorder_point.flatten())
        .bind(patch.max_stock.is_some())
        .bind(patch.max_stock.flatten())
        .bind(patch.safety_factor.is_some())
        .bind(patch.safety_factor.flatten())
        .bind(patch.lead_time_days.is_some())
        .bind(patch.lead_time_days.flatten())
        .bind(patch.consumption_days.is_some())
        .bind(patch.consumption_days.flatten())
        .bind(now)
        .bind(tenant)
        .execute(&mut **txn)
        .await;

        // 原来 `if let Ok(r)`：单条失败被静默跳过，接口仍然回「成功，共更新 N 条」。
        match result {
            Ok(r) if r.rows_affected() == 0 => missing_ids.push(id),
            Ok(r) => updated_count += r.rows_affected().cast_signed(),
            Err(e) => {
                tracing::error!("批量更新安全库存设置失败 id={}: {}", id, e);
                return ApiResponse::from(TopemsError::Internal(format!(
                    "批量更新安全库存设置失败（id: {id}），本次全部回滚"
                )));
            }
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    // 命中的 id 被并发删除/软删时明确回 missing_ids，不再混在「更新 N 条」里。
    ApiResponse::success(
        serde_json::json!({
            "updated_count": updated_count,
            "missing_ids": missing_ids,
        }),
        &format!("批量更新安全库存设置成功，共更新{updated_count}条"),
    )
}

/// 解析批量更新的两种请求形状，统一成 (id, patch) 列表。
fn batch_targets(req: &serde_json::Value) -> Result<Vec<(Uuid, SafetyStockPatch)>, String> {
    let has_updates = req.get("updates").is_some();
    let has_ids = req.get("ids").is_some();
    if has_updates && has_ids {
        return Err("updates 与 ids 不能同时传".to_string());
    }

    if has_updates {
        let updates = match req.get("updates").and_then(|v| v.as_array()) {
            Some(list) => list,
            None => return Err("updates 必须是数组".to_string()),
        };
        if updates.is_empty() {
            return Err("updates 不能为空".to_string());
        }
        if updates.len() > BATCH_UPDATE_LIMIT {
            return Err(format!(
                "单次批量更新最多 {BATCH_UPDATE_LIMIT} 条，本次 {} 条",
                updates.len()
            ));
        }
        let mut targets = Vec::with_capacity(updates.len());
        for (idx, row) in updates.iter().enumerate() {
            let id = match row.get("id").and_then(|v| v.as_str()) {
                Some(s) => match Uuid::parse_str(s) {
                    Ok(id) => id,
                    Err(_) => return Err(format!("updates[{idx}].id 不是合法的 UUID")),
                },
                None => return Err(format!("updates[{idx}].id 缺失")),
            };
            let patch =
                SafetyStockPatch::from_json(row).map_err(|msg| format!("updates[{idx}].{msg}"))?;
            if patch.is_empty() {
                return Err(format!("updates[{idx}] 未包含任何可更新字段"));
            }
            targets.push((id, patch));
        }
        return Ok(targets);
    }

    let raw_ids = match req.get("ids").and_then(|v| v.as_array()) {
        Some(ids) => ids,
        None => return Err("ids 或 updates 至少传一个".to_string()),
    };
    if raw_ids.is_empty() {
        return Err("ids 不能为空".to_string());
    }
    if raw_ids.len() > BATCH_UPDATE_LIMIT {
        return Err(format!(
            "单次批量更新最多 {BATCH_UPDATE_LIMIT} 条，本次 {} 条",
            raw_ids.len()
        ));
    }
    let patch = SafetyStockPatch::from_json(req)?;
    if patch.is_empty() {
        return Err("请求未包含任何可更新字段".to_string());
    }
    let mut targets = Vec::with_capacity(raw_ids.len());
    for (idx, value) in raw_ids.iter().enumerate() {
        match value.as_str().and_then(|s| Uuid::parse_str(s).ok()) {
            Some(id) => targets.push((id, patch.clone())),
            None => return Err(format!("ids[{idx}] 不是合法的 UUID")),
        }
    }
    Ok(targets)
}

/// 服务水平 → z 值。只认这几个常用档位，避免自己发明逆正态分布近似。
const SERVICE_LEVEL_Z: &[(f64, f64)] = &[
    (0.90, 1.2816),
    (0.95, 1.6449),
    (0.975, 1.96),
    (0.99, 2.3263),
    (0.995, 2.5758),
];

fn service_level_to_z(level: f64) -> Option<f64> {
    SERVICE_LEVEL_Z
        .iter()
        .find(|(p, _)| (p - level).abs() < 1e-6)
        .map(|(_, z)| *z)
}

fn clamp_non_negative(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

/// 请求里取数字（接受多个别名：前端 `smartReplenishment.ts` 与 `replenishment.ts` 字段名不一致）。
fn pick_f64(value: &serde_json::Value, names: &[&str]) -> Option<f64> {
    names
        .iter()
        .find_map(|name| value.get(*name).and_then(serde_json::Value::as_f64))
}

// 取值先 round 再 clamp 到 [0, i32::MAX]，溢出与截断都不可能发生，故允许此处 as 转换。
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
fn pick_i32(value: &serde_json::Value, names: &[&str]) -> Option<i32> {
    pick_f64(value, names).map(|v| v.round().clamp(0.0, f64::from(i32::MAX)) as i32)
}

/// 从请求体解析试算入参；关键项缺失返回可直接回给前端的错误文案。
fn safety_stock_inputs(
    req: &serde_json::Value,
) -> Result<crate::modules::replenishment_logic::SafetyStockInputs, String> {
    let avg_daily = pick_f64(req, &["avg_daily_consumption", "avg_demand"]);
    let lead_time = pick_i32(req, &["lead_time_days"]);
    let safety_factor = match pick_f64(req, &["safety_factor", "z_value"]) {
        Some(z) => Some(z),
        None => match pick_f64(req, &["service_level"]) {
            Some(level) => match service_level_to_z(level) {
                Some(z) => Some(z),
                None => {
                    return Err(format!(
                        "不支持的服务水平 {level}，可用档位：0.90 / 0.95 / 0.975 / 0.99 / 0.995，\
                         或直接传 safety_factor"
                    ));
                }
            },
            None => None,
        },
    };

    let mut missing: Vec<&str> = Vec::new();
    if avg_daily.is_none() {
        missing.push("avg_daily_consumption（或 avg_demand）");
    }
    if lead_time.is_none() {
        missing.push("lead_time_days");
    }
    if safety_factor.is_none() {
        missing.push("safety_factor（或 service_level）");
    }
    if !missing.is_empty() {
        return Err(format!(
            "缺少计算参数：{}。本接口只做试算、不落库，补齐参数后重试",
            missing.join(" / ")
        ));
    }

    Ok(crate::modules::replenishment_logic::SafetyStockInputs {
        available_stock: clamp_non_negative(
            pick_f64(req, &["available_stock", "current_stock"]).unwrap_or(0.0),
        ),
        avg_daily_consumption: clamp_non_negative(avg_daily.unwrap_or(0.0)),
        lead_time_days: lead_time.unwrap_or(0),
        safety_factor: clamp_non_negative(safety_factor.unwrap_or(0.0)),
        days_of_stock: pick_i32(req, &["days_of_stock", "coverage_days", "consumption_days"])
            .unwrap_or(0),
        max_stock: clamp_non_negative(pick_f64(req, &["max_stock"]).unwrap_or(0.0)),
    })
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:write"])),
    path = "/api/wms/smart-replenishment/safety-stock/calculate",
    tag = "smart_replenishment",
    operation_id = "calculate_safety_stock",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "缺少计算参数或服务水平档位不支持"),
    ),
)]
pub async fn calculate_safety_stock(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<serde_json::Value>,
) -> ApiResponse<serde_json::Value> {
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }

    // 原实现把请求体丢进 `Json(_req)` 后直接返回 `{"updated_count": 0}`，无论传什么都报
    // 「安全库存计算完成」，而前端两套绑定（smartReplenishment.ts / replenishment.ts）
    // 都在调它 —— 用户点一下只会看到「更新 0 条」。现在按入参用 replenishment_logic 真算，
    // 明确回 `persisted: false`，不再假装写库。
    let inputs = match safety_stock_inputs(&req) {
        Ok(value) => value,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let preview = crate::modules::replenishment_logic::preview_safety_stock(&inputs);
    let priority = crate::modules::replenishment_logic::calculate_priority(
        inputs.available_stock,
        preview.safety_stock,
        preview.reorder_point,
    );
    let needed = crate::modules::replenishment_logic::determine_replenishment_needed(
        inputs.available_stock,
        preview.reorder_point,
        preview.suggested_quantity,
        false,
        false,
    );

    ApiResponse::success(
        serde_json::json!({
            "updated_count": 0,
            "persisted": false,
            "computed": {
                "available_stock": inputs.available_stock,
                "avg_daily_consumption": inputs.avg_daily_consumption,
                "lead_time_days": inputs.lead_time_days,
                "safety_factor": inputs.safety_factor,
                "days_of_stock": inputs.days_of_stock,
                "safety_stock": preview.safety_stock,
                "reorder_point": preview.reorder_point,
                "min_stock": preview.min_stock,
                "max_stock": preview.max_stock,
                "suggested_quantity": preview.suggested_quantity,
                "priority": priority,
                "replenishment_needed": needed,
            }
        }),
        "安全库存试算完成（未落库）",
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn inputs_require_core_parameters() {
        let err = safety_stock_inputs(&json!({ "warehouse_id": "w1" })).unwrap_err();
        assert!(err.contains("avg_daily_consumption"));
        assert!(err.contains("lead_time_days"));
        assert!(err.contains("safety_factor"));
        assert!(err.contains("不落库"));
    }

    #[test]
    fn inputs_accept_frontend_aliases() {
        // smartReplenishment.ts: avg_demand / service_level / lead_time_days
        let inputs = safety_stock_inputs(&json!({
            "avg_demand": 20.0,
            "lead_time_days": 5,
            "service_level": 0.95,
            "current_stock": 80.0,
            "days_of_stock": 30
        }))
        .unwrap();
        assert!((inputs.avg_daily_consumption - 20.0).abs() < 1e-9);
        assert_eq!(inputs.lead_time_days, 5);
        assert!((inputs.safety_factor - 1.6449).abs() < 1e-9);
        assert!((inputs.available_stock - 80.0).abs() < 1e-9);
        assert_eq!(inputs.days_of_stock, 30);
    }

    #[test]
    fn inputs_reject_unknown_service_level_with_choices() {
        let err = safety_stock_inputs(&json!({
            "avg_demand": 20.0,
            "lead_time_days": 5,
            "service_level": 0.93
        }))
        .unwrap_err();
        assert!(err.contains("0.93"));
        assert!(err.contains("0.95"));
        assert!(err.contains("safety_factor"));
    }

    #[test]
    fn inputs_clamp_negative_and_non_finite() {
        let inputs = safety_stock_inputs(&json!({
            "avg_daily_consumption": -20.0,
            "lead_time_days": -5.0,
            "safety_factor": -1.5,
            "available_stock": -30.0,
            "max_stock": -100.0
        }))
        .unwrap();
        assert_eq!(inputs.avg_daily_consumption, 0.0);
        assert_eq!(inputs.lead_time_days, 0);
        assert_eq!(inputs.safety_factor, 0.0);
        assert_eq!(inputs.available_stock, 0.0);
        assert_eq!(inputs.max_stock, 0.0);
    }

    #[test]
    fn inputs_prefer_explicit_safety_factor_over_service_level() {
        let inputs = safety_stock_inputs(&json!({
            "avg_daily_consumption": 10.0,
            "lead_time_days": 7,
            "safety_factor": 2.0,
            "service_level": 0.95
        }))
        .unwrap();
        assert!((inputs.safety_factor - 2.0).abs() < 1e-9);
    }

    #[test]
    fn patch_distinguishes_absent_and_explicit_null() {
        // 只传 max_stock=null：语义是「清空 max_stock」，其它列保持不变。
        let patch = SafetyStockPatch::from_json(&json!({ "max_stock": null })).unwrap();
        assert_eq!(patch.max_stock, Some(None));
        assert!(patch.safety_stock.is_none());
        assert!(!patch.is_empty());

        // 完全不传：空补丁，handler 应当直接 400。
        assert!(SafetyStockPatch::from_json(&json!({})).unwrap().is_empty());
    }

    #[test]
    fn patch_rejects_negative_and_non_numeric() {
        assert!(SafetyStockPatch::from_json(&json!({ "safety_stock": -1.0 })).is_err());
        assert!(SafetyStockPatch::from_json(&json!({ "lead_time_days": -3 })).is_err());
        assert!(SafetyStockPatch::from_json(&json!({ "reorder_point": "abc" })).is_err());
        assert!(SafetyStockPatch::from_json(&json!({ "consumption_days": 1.5 })).is_err());
    }

    #[test]
    fn batch_targets_accept_frontend_updates_shape() {
        let id = Uuid::new_v4();
        let targets = batch_targets(&json!({
            "updates": [{ "id": id.to_string(), "safety_stock": 12.0, "max_stock": 30.0 }]
        }))
        .unwrap();
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].0, id);
        assert_eq!(targets[0].1.safety_stock, Some(Some(12.0)));
        assert_eq!(targets[0].1.max_stock, Some(Some(30.0)));
    }

    #[test]
    fn batch_targets_rejects_mixed_or_empty_shapes() {
        let id = Uuid::new_v4().to_string();
        // updates 与 ids 同时传 → 400
        assert!(batch_targets(&json!({ "ids": [id], "updates": [] })).is_err());
        // 两种都不传 → 400
        assert!(batch_targets(&json!({ "safety_stock": 1.0 })).is_err());
        // 空数组 → 400
        assert!(batch_targets(&json!({ "ids": [], "safety_stock": 1.0 })).is_err());
        // 非法 UUID → 400，不再静默跳过
        assert!(batch_targets(&json!({ "ids": ["not-a-uuid"], "safety_stock": 1.0 })).is_err());
        // 带 ids 但没有可更新字段 → 400
        assert!(batch_targets(&json!({ "ids": [id] })).is_err());
    }

    #[test]
    fn batch_targets_enforces_limit() {
        let ids: Vec<String> = (0..BATCH_UPDATE_LIMIT + 1)
            .map(|_| Uuid::new_v4().to_string())
            .collect();
        let err = batch_targets(&json!({ "ids": ids, "safety_stock": 1.0 })).unwrap_err();
        assert!(err.contains("最多"));
    }
}
