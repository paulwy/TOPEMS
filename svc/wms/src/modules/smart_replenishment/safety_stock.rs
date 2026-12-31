use axum::{
    extract::{Extension, Path, Query, State},
    Json,
};
use chrono::Utc;
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use uuid::Uuid;

use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::{ApiResponse, PaginationParams};
use topems_shared_core::TopemsError;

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
    let page_size = params.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    let result = sqlx::query(
        r#"
        SELECT id, warehouse_id, warehouse_name, material_code, material_name,
               specification, safety_stock::float8, reorder_point::float8, max_stock::float8,
               safety_factor::float8, lead_time_days, consumption_days,
               updated_at
        FROM wms.safety_stock_settings
        ORDER BY warehouse_id, material_code
        LIMIT $1 OFFSET $2
        "#,
    )
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            let total =
                sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM wms.safety_stock_settings")
                    .fetch_one(&mut **txn)
                    .await
                    .unwrap_or_else(|e| {
                        tracing::warn!(error = %e, "total 统计失败，按 0 展示");
                        0
                    });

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

    let result = sqlx::query(
        r#"
        SELECT id, warehouse_id, warehouse_name, material_code, material_name,
               specification, safety_stock::float8, reorder_point::float8, max_stock::float8,
               safety_factor::float8, lead_time_days, consumption_days,
               created_at, updated_at
        FROM wms.safety_stock_settings WHERE id = $1
        "#,
    )
    .bind(id)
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
    ),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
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

    let now = Utc::now().naive_utc();

    let result = sqlx::query(
        r#"
        UPDATE wms.safety_stock_settings SET
            safety_stock = COALESCE($2, safety_stock),
            reorder_point = COALESCE($3, reorder_point),
            max_stock = COALESCE($4, max_stock),
            safety_factor = COALESCE($5, safety_factor),
            lead_time_days = COALESCE($6, lead_time_days),
            consumption_days = COALESCE($7, consumption_days),
            updated_at = $8
        WHERE id = $1
        RETURNING id, warehouse_id, warehouse_name, material_code, material_name,
                  specification, safety_stock::float8, reorder_point::float8, max_stock::float8,
                  safety_factor::float8, lead_time_days, consumption_days, updated_at
        "#,
    )
    .bind(id)
    .bind(req.get("safety_stock").and_then(|v| v.as_f64()))
    .bind(req.get("reorder_point").and_then(|v| v.as_f64()))
    .bind(req.get("max_stock").and_then(|v| v.as_f64()))
    .bind(req.get("safety_factor").and_then(|v| v.as_f64()))
    .bind(
        req.get("lead_time_days")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
    )
    .bind(
        req.get("consumption_days")
            .and_then(|v| v.as_i64())
            .map(|v| v as i32),
    )
    .bind(now)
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
                    "updated_at": now.to_string(),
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
    ),
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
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

    let now = Utc::now().naive_utc();
    let mut updated_count = 0;

    if let Some(ids) = req.get("ids").and_then(|v| v.as_array()) {
        for id_val in ids {
            if let Some(id_str) = id_val.as_str() {
                if let Ok(id) = Uuid::parse_str(id_str) {
                    let result = sqlx::query(
                        r#"
                        UPDATE wms.safety_stock_settings SET
                            safety_stock = COALESCE($2, safety_stock),
                            reorder_point = COALESCE($3, reorder_point),
                            max_stock = COALESCE($4, max_stock),
                            safety_factor = COALESCE($5, safety_factor),
                            lead_time_days = COALESCE($6, lead_time_days),
                            consumption_days = COALESCE($7, consumption_days),
                            updated_at = $8
                        WHERE id = $1
                        "#,
                    )
                    .bind(id)
                    .bind(req.get("safety_stock").and_then(|v| v.as_f64()))
                    .bind(req.get("reorder_point").and_then(|v| v.as_f64()))
                    .bind(req.get("max_stock").and_then(|v| v.as_f64()))
                    .bind(req.get("safety_factor").and_then(|v| v.as_f64()))
                    .bind(
                        req.get("lead_time_days")
                            .and_then(|v| v.as_i64())
                            .map(|v| v as i32),
                    )
                    .bind(
                        req.get("consumption_days")
                            .and_then(|v| v.as_i64())
                            .map(|v| v as i32),
                    )
                    .bind(now)
                    .execute(&mut **txn)
                    .await;

                    if let Ok(r) = result {
                        updated_count += r.rows_affected() as i64;
                    }
                }
            }
        }
    }

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::server_error("事务提交失败");
        }
    }
    ApiResponse::success(
        serde_json::json!({ "updated_count": updated_count }),
        &format!("批量更新安全库存设置成功，共更新{}条", updated_count),
    )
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
}
