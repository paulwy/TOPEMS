//! MRP 计划（/api/scm/mrp-plans）
//!
//! 计划是「一次 MRP 运算的归档单元」：期间 + 参数快照 + 结果计数。
//! 运算过程复用 [`super::mrp::compute_into`]，生成的建议落 `scm.mrp_suggestions`
//! 并打上 `plan_id`，因此「计划 → 建议 → 采购申请」是一条连续的链路，
//! 而不是另起一套重复的建议表。

use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Extension, Json, Router,
};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgRow;
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::error::TopemsError;
use topems_shared_core::locale::Locale;
use topems_shared_core::response::{ApiResponse, PaginationParams};
use uuid::Uuid;

use super::mrp::{compute_into, MrpComputeRequest};
use super::ApiState;
use crate::modules::audit::log_audit_event;
use crate::shared::permission::{check_scm_code, require_tenant_bind, ModulePermission};
use topems_shared_db::ScopedTxn;

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/mrp-plans", get(list_plans).post(create_plan))
        .route(
            "/mrp-plans/{id}",
            get(get_plan).put(update_plan).delete(delete_plan),
        )
        .route("/mrp-plans/{id}/calculate", post(calculate_plan))
        .route("/mrp-plans/{id}/cancel", post(cancel_plan))
}

#[derive(Debug, Clone, Serialize)]
pub struct MrpPlan {
    pub id: Uuid,
    pub plan_no: String,
    pub plan_name: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub status: String,
    pub parameters: Option<serde_json::Value>,
    pub suggestion_count: i64,
    pub calculated_at: Option<DateTime<Utc>>,
    pub description: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

fn row_to_plan(row: &PgRow) -> MrpPlan {
    MrpPlan {
        id: row.get("id"),
        plan_no: row.get("plan_no"),
        plan_name: row.get("plan_name"),
        start_date: row.get("start_date"),
        end_date: row.get("end_date"),
        status: row.get("status"),
        parameters: row.try_get("parameters").ok().flatten(),
        suggestion_count: i64::from(row.try_get::<i32, _>("suggestion_count").unwrap_or(0)),
        calculated_at: row.try_get("calculated_at").ok().flatten(),
        description: row.get("description"),
        created_by: row.try_get("created_by").ok().flatten(),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct CreateMrpPlanRequest {
    pub plan_name: String,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub forecast_days: Option<i32>,
    pub safety_stock_factor: Option<f64>,
    pub include_sales_orders: Option<bool>,
    pub include_forecast: Option<bool>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct UpdateMrpPlanRequest {
    pub plan_name: Option<String>,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub description: Option<String>,
    pub forecast_days: Option<i32>,
    pub safety_stock_factor: Option<f64>,
    pub include_sales_orders: Option<bool>,
    pub include_forecast: Option<bool>,
}

/// 计划运行参数 → MRP 运算入参
fn plan_compute_request(plan: &MrpPlan) -> MrpComputeRequest {
    let params = plan.parameters.as_ref();
    let pick_i32 = |k: &str| {
        params
            .and_then(|p| p.get(k))
            .and_then(|v| v.as_i64())
            .map(|v| i32::try_from(v).unwrap_or(i32::MAX))
    };
    let pick_f64 = |k: &str| params.and_then(|p| p.get(k)).and_then(|v| v.as_f64());
    let pick_bool = |k: &str| params.and_then(|p| p.get(k)).and_then(|v| v.as_bool());

    // 期间落在计划窗口上：forecast_days 以计划结束日与今天的天数为准，
    // 避免用户改了期间却仍在用旧的 30 天默认值。
    let span_days = (plan.end_date - Utc::now().date_naive()).num_days();
    let forecast_days = pick_i32("forecast_days").unwrap_or_else(|| {
        if span_days > 0 {
            i32::try_from(span_days.min(365)).unwrap_or(365)
        } else {
            30
        }
    });

    MrpComputeRequest {
        forecast_days: Some(forecast_days),
        include_sales_orders: pick_bool("include_sales_orders"),
        include_forecast: pick_bool("include_forecast"),
        safety_stock_factor: pick_f64("safety_stock_factor"),
    }
}

fn parameters_json(req: &CreateMrpPlanRequest) -> serde_json::Value {
    serde_json::json!({
        "forecast_days": req.forecast_days,
        "safety_stock_factor": req.safety_stock_factor,
        "include_sales_orders": req.include_sales_orders.unwrap_or(true),
        "include_forecast": req.include_forecast.unwrap_or(true),
    })
}

fn is_unique_violation(e: &sqlx::Error) -> bool {
    e.as_database_error()
        .and_then(|d| d.code())
        .map(|c| c == "23505")
        .unwrap_or(false)
}

async fn next_plan_no(txn: &mut ScopedTxn<'_>, tenant: Uuid) -> Result<String, TopemsError> {
    let prefix = format!("MP-{}", Utc::now().format("%Y%m%d"));
    let used: i64 = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.mrp_plans WHERE tenant_id = $1::uuid AND plan_no LIKE $2"
    ))
    .bind(tenant)
    .bind(format!("{prefix}-%"))
    .fetch_one(&mut *txn)
    .await
    .map_err(|e| {
        tracing::error!("生成计划号失败: {}", e);
        TopemsError::Internal("生成计划号失败".to_string())
    })?;
    Ok(format!("{prefix}-{:04}", used + 1))
}

async fn load_plan(
    txn: &mut ScopedTxn<'_>,
    tenant: Uuid,
    id: Uuid,
) -> Result<MrpPlan, TopemsError> {
    let row = sqlx::query(only_own_schema_query!(
        "scm",
        r#"SELECT id, plan_no, plan_name, start_date, end_date, status, parameters,
                  suggestion_count, calculated_at, description, created_by, created_at, updated_at
           FROM scm.mrp_plans
           WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut *txn)
    .await
    .map_err(|e| {
        tracing::error!("查询 MRP 计划失败: {}", e);
        TopemsError::Internal("查询 MRP 计划失败".to_string())
    })?;
    match row {
        Some(row) => Ok(row_to_plan(&row)),
        None => Err(TopemsError::NotFound("MRP 计划不存在".to_string())),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:mrp:read"])),
    path = "/mrp-plans",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页条数"),
        ("status" = Option<String>, Query, description = "状态"),
        ("search" = Option<String>, Query, description = "计划号或名称")
    ),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "SCM/mrp"
)]
pub async fn list_plans(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<PaginationParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    // §17.2：请求路径复用请求事务，scope_with 只叠加 search_path + 租户 GUC，不接管提交。

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:mrp:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let search_pattern = params.search.as_deref().map(|s| format!("%{}%", s));
    let status_filter = match params.status.as_deref() {
        None | Some("") | Some("all") => None,
        Some(raw) => {
            if !["draft", "calculated", "cancelled"].contains(&raw) {
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "无效的 MRP 计划状态".to_string(),
                ));
            }
            Some(raw.to_string())
        }
    };

    let rows = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"SELECT id, plan_no, plan_name, start_date, end_date, status, parameters,
                  suggestion_count, calculated_at, description, created_by, created_at, updated_at
           FROM scm.mrp_plans
           WHERE deleted_at IS NULL
             AND ($1::text IS NULL OR plan_name ILIKE $1 OR plan_no ILIKE $1)
             AND ($2::text IS NULL OR status = $2)
             AND tenant_id = $5::uuid
           ORDER BY created_at DESC
           LIMIT $3 OFFSET $4"#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(page_size)
    .bind(offset)
    .bind(tenant)
    .fetch_all(&mut scope)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::error!("获取 MRP 计划列表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("获取 MRP 计划列表失败".to_string()));
        }
    };

    let total: i64 = sqlx::query_scalar(only_own_schema_query!(
        "scm",
        "SELECT COUNT(*) FROM scm.mrp_plans
         WHERE deleted_at IS NULL
           AND ($1::text IS NULL OR plan_name ILIKE $1 OR plan_no ILIKE $1)
           AND ($2::text IS NULL OR status = $2)
           AND tenant_id = $3::uuid"
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(tenant)
    .fetch_one(&mut scope)
    .await
    .unwrap_or(0);

    let items: Vec<MrpPlan> = rows.iter().map(row_to_plan).collect();
    ApiResponse::success(
        serde_json::json!({
            "items": items,
            "plans": items,
            "total": total,
            "page": page,
            "page_size": page_size
        }),
        "获取MRP计划列表成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:mrp:write"])),
    path = "/mrp-plans",
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "SCM/mrp"
)]
pub async fn create_plan(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateMrpPlanRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    // §17.2：请求路径复用请求事务，scope_with 只叠加 search_path + 租户 GUC，不接管提交。

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:mrp:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let name = req.plan_name.trim().to_string();
    if name.is_empty() {
        return ApiResponse::from(TopemsError::ValidationFailed("请填写计划名称".to_string()));
    }
    let today = Utc::now().date_naive();
    let start_date = req.start_date.unwrap_or(today);
    let end_date = req.end_date.unwrap_or_else(|| today + Duration::days(30));
    if end_date < start_date {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "计划结束日期不能早于开始日期".to_string(),
        ));
    }
    if let Some(days) = req.forecast_days {
        if days <= 0 || days > 365 {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "预测天数需在 1–365 之间".to_string(),
            ));
        }
    }

    let params = parameters_json(&req);
    let user_id = Uuid::parse_str(&claims.sub).ok();
    let mut last_err: Option<sqlx::Error> = None;
    let mut created: Option<MrpPlan> = None;

    // 计划号按当日流水生成，并发下可能撞唯一索引：撞了取下一个号重试
    for _ in 0..3 {
        let plan_no = match next_plan_no(&mut scope, tenant).await {
            Ok(no) => no,
            Err(e) => return ApiResponse::from(e),
        };
        match sqlx::query(only_own_schema_query!(
            "scm",
            r#"INSERT INTO scm.mrp_plans
                   (plan_no, plan_name, start_date, end_date, parameters, description, tenant_id, created_by)
               VALUES ($1, $2, $3, $4, $5, $6, $7::uuid, $8)
               RETURNING id, plan_no, plan_name, start_date, end_date, status, parameters,
                         suggestion_count, calculated_at, description, created_by, created_at, updated_at"#
        ))
            .bind(&plan_no)
            .bind(&name)
            .bind(start_date)
            .bind(end_date)
            .bind(&params)
            .bind(&req.description)
            .bind(tenant)
            .bind(user_id)
            .fetch_one(&mut scope)
            .await
        {
            Ok(row) => {
                created = Some(row_to_plan(&row));
                break;
            }
            Err(e) if is_unique_violation(&e) => {
                last_err = Some(e);
                continue;
            }
            Err(e) => {
                tracing::error!("创建 MRP 计划失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("创建 MRP 计划失败".to_string()));
            }
        }
    }

    let plan = match created {
        Some(plan) => plan,
        None => {
            tracing::error!("创建 MRP 计划失败（计划号冲突重试耗尽）: {:?}", last_err);
            return ApiResponse::from(TopemsError::Internal(
                "创建 MRP 计划失败：计划号冲突，请重试".to_string(),
            ));
        }
    };

    log_audit_event(
        &state.system_pool,
        "create".to_string(),
        "mrp_plan".to_string(),
        Some(plan.id),
        Some(serde_json::json!([plan.plan_no.clone()])),
        None,
        None,
        Some(serde_json::to_value(&req).unwrap_or(serde_json::Value::Null)),
        Some(serde_json::to_value(&plan).unwrap_or(serde_json::Value::Null)),
        "success".to_string(),
        None,
        &headers,
    )
    .await;

    ApiResponse::success(
        serde_json::to_value(&plan).unwrap_or(serde_json::Value::Null),
        "创建MRP计划成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:mrp:read"])),
    path = "/mrp-plans/{id}",
    params(("id" = String, Path, description = "计划 id")),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "SCM/mrp"
)]
pub async fn get_plan(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    // §17.2：请求路径复用请求事务，scope_with 只叠加 search_path + 租户 GUC，不接管提交。

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:mrp:read",
        &ModulePermission::PurchaseOrderRead,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let plan = match load_plan(&mut scope, tenant, id).await {
        Ok(plan) => plan,
        Err(e) => return ApiResponse::from(e),
    };

    // 计划详情里的建议：按计划归属取，状态分布用于前端展示"待确认/已确认"
    let rows = sqlx::query(only_own_schema_query!(
        "scm",
        "SELECT id, suggestion_number, material_code, material_name, specification, unit,
                current_stock::float8, required_quantity::float8, suggested_quantity::float8,
                supplier_id, supplier_name, lead_time_days, suggested_order_date,
                suggested_delivery_date, status, source_type, remarks, created_at, updated_at
         FROM scm.mrp_suggestions
         WHERE plan_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
         ORDER BY suggested_quantity DESC
         LIMIT 200"
    ))
    .bind(id)
    .bind(tenant)
    .fetch_all(&mut scope)
    .await
    .unwrap_or_default();

    let items: Vec<serde_json::Value> = rows
        .iter()
        .map(super::mrp::mrp_suggestion_row_to_json)
        .collect();
    let pending = items
        .iter()
        .filter(|v| v.get("status").and_then(|s| s.as_str()) == Some("pending"))
        .count();
    let confirmed = items
        .iter()
        .filter(|v| {
            matches!(
                v.get("status").and_then(|s| s.as_str()),
                Some("confirmed") | Some("converted")
            )
        })
        .count();

    ApiResponse::success(
        serde_json::json!({
            "plan": plan,
            "suggestions": items,
            "items": items,
            "total": items.len(),
            "stats": {
                "total": items.len(),
                "pending": pending,
                "confirmed": confirmed
            }
        }),
        "获取MRP计划详情成功",
    )
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["scm:mrp:write"])),
    path = "/mrp-plans/{id}",
    params(("id" = String, Path, description = "计划 id")),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "SCM/mrp"
)]
pub async fn update_plan(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateMrpPlanRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    // §17.2：请求路径复用请求事务，scope_with 只叠加 search_path + 租户 GUC，不接管提交。

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:mrp:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let existing = match load_plan(&mut scope, tenant, id).await {
        Ok(plan) => plan,
        Err(e) => return ApiResponse::from(e),
    };
    if existing.status == "cancelled" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "已取消的计划不能再修改".to_string(),
        ));
    }
    if existing.status == "calculated"
        && (req.start_date.is_some() || req.end_date.is_some() || req.forecast_days.is_some())
    {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "已运算的计划不能修改期间与运算参数，请新建计划".to_string(),
        ));
    }

    let name = req.plan_name.as_ref().map(|n| n.trim().to_string());
    if let Some(n) = &name {
        if n.is_empty() {
            return ApiResponse::from(TopemsError::ValidationFailed("请填写计划名称".to_string()));
        }
    }
    let start_date = req.start_date.unwrap_or(existing.start_date);
    let end_date = req.end_date.unwrap_or(existing.end_date);
    if end_date < start_date {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "计划结束日期不能早于开始日期".to_string(),
        ));
    }

    let mut params = existing
        .parameters
        .clone()
        .unwrap_or_else(|| serde_json::json!({}));
    if let Some(v) = req.forecast_days {
        params["forecast_days"] = serde_json::json!(v);
    }
    if let Some(v) = req.safety_stock_factor {
        params["safety_stock_factor"] = serde_json::json!(v);
    }
    if let Some(v) = req.include_sales_orders {
        params["include_sales_orders"] = serde_json::json!(v);
    }
    if let Some(v) = req.include_forecast {
        params["include_forecast"] = serde_json::json!(v);
    }

    let row = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"UPDATE scm.mrp_plans
           SET plan_name = COALESCE($1, plan_name),
               start_date = $2,
               end_date = $3,
               description = COALESCE($4, description),
               parameters = $5,
               updated_at = NOW()
           WHERE id = $6 AND tenant_id = $7::uuid AND deleted_at IS NULL
           RETURNING id, plan_no, plan_name, start_date, end_date, status, parameters,
                     suggestion_count, calculated_at, description, created_by, created_at, updated_at"#
    ))
        .bind(&name)
        .bind(start_date)
        .bind(end_date)
        .bind(&req.description)
        .bind(&params)
        .bind(id)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::from(TopemsError::NotFound("MRP 计划不存在".to_string())),
        Err(e) => {
            tracing::error!("更新 MRP 计划失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("更新 MRP 计划失败".to_string()));
        }
    };

    ApiResponse::success(
        serde_json::to_value(row_to_plan(&row)).unwrap_or(serde_json::Value::Null),
        "更新MRP计划成功",
    )
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["scm:mrp:write"])),
    path = "/mrp-plans/{id}",
    params(("id" = String, Path, description = "计划 id")),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "SCM/mrp"
)]
pub async fn delete_plan(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    // §17.2：请求路径复用请求事务，scope_with 只叠加 search_path + 租户 GUC，不接管提交。

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:mrp:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let existing = match load_plan(&mut scope, tenant, id).await {
        Ok(plan) => plan,
        Err(e) => return ApiResponse::from(e),
    };
    if existing.status == "calculated" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "已运算的计划不能删除，请先取消".to_string(),
        ));
    }

    let result = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.mrp_plans SET deleted_at = NOW(), updated_at = NOW()
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL"
    ))
    .bind(id)
    .bind(tenant)
    .execute(&mut scope)
    .await;

    match result {
        Ok(_) => ApiResponse::success(serde_json::json!(id.to_string()), "删除MRP计划成功"),
        Err(e) => {
            tracing::error!("删除 MRP 计划失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除 MRP 计划失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:mrp:write"])),
    path = "/mrp-plans/{id}/calculate",
    params(("id" = String, Path, description = "计划 id")),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "SCM/mrp"
)]
pub async fn calculate_plan(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    // §17.2：请求路径复用请求事务，scope_with 只叠加 search_path + 租户 GUC，不接管提交。

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };

    if let Err(e) = check_scm_code(
        &claims,
        "scm:mrp:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };
    let locale = Locale::from_headers(&headers).as_sql();

    let plan = match load_plan(&mut scope, tenant, id).await {
        Ok(plan) => plan,
        Err(e) => return ApiResponse::from(e),
    };
    if plan.status == "cancelled" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "已取消的计划不能运算".to_string(),
        ));
    }

    // 重算：先清掉本计划名下还没被处理的建议，避免同一计划越算越多；
    // 已被确认/已转申请的建议属于既有业务事实，不动。
    if let Err(e) = sqlx::query(only_own_schema_query!(
        "scm",
        "UPDATE scm.mrp_suggestions SET deleted_at = NOW()
         WHERE plan_id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
           AND status IN ('draft', 'pending')"
    ))
    .bind(id)
    .bind(tenant)
    .execute(&mut scope)
    .await
    {
        tracing::error!("清理计划旧建议失败: {}", e);
        // 语句本身失败（未产生写入）：显式回滚收尾，让中止路径可读。
        drop(scope);
        if let Some(t) = guard.take() {
            let _ = t.rollback().await;
        }
        return ApiResponse::from(TopemsError::Internal("清理计划旧建议失败".to_string()));
    }

    let req = plan_compute_request(&plan);
    let forecast_days = req.forecast_days.unwrap_or(30);
    let (items_json, batch_no) =
        match compute_into(&mut scope, tenant, locale, &req, Some(id)).await {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("MRP 计划运算失败: {}", e);
                // 本计划名下待处理建议已被软删，运算失败必须整批丢弃；显式回滚让
                // 「主动中止」在代码与日志里可读，而不是依赖中间件按非 2xx 隐式回滚。
                drop(scope);
                if let Some(t) = guard.take() {
                    if let Err(re) = t.rollback().await {
                        tracing::error!("MRP 计划运算失败后回滚事务失败: {}", re);
                    }
                }
                return ApiResponse::from(TopemsError::Internal(
                    "MRP 计划运算失败，请检查物料与需求数据".to_string(),
                ));
            }
        };
    let count = i64::try_from(items_json.len()).unwrap_or(i64::MAX);

    let row = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"UPDATE scm.mrp_plans
           SET status = 'calculated', suggestion_count = $1, calculated_at = NOW(), updated_at = NOW()
           WHERE id = $2 AND tenant_id = $3::uuid AND deleted_at IS NULL
           RETURNING id, plan_no, plan_name, start_date, end_date, status, parameters,
                     suggestion_count, calculated_at, description, created_by, created_at, updated_at"#
    ))
    .bind(i32::try_from(count).unwrap_or(i32::MAX))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::from(TopemsError::NotFound("MRP 计划不存在".to_string())),
        Err(e) => {
            tracing::error!("更新计划状态失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("更新计划状态失败".to_string()));
        }
    };

    let message = if count > 0 {
        format!("运算完成，生成了 {count} 条采购建议")
    } else {
        "运算完成，但没有生成建议：当前物料的需求都被现有库存覆盖了".to_string()
    };

    log_audit_event(
        &state.system_pool,
        "calculate".to_string(),
        "mrp_plan".to_string(),
        Some(id),
        Some(serde_json::json!([plan.plan_no.clone()])),
        None,
        None,
        Some(serde_json::json!({ "forecast_days": forecast_days })),
        Some(serde_json::json!({ "generated": count, "batch": batch_no })),
        "success".to_string(),
        None,
        &headers,
    )
    .await;

    ApiResponse::success(
        serde_json::json!({
            "plan": row_to_plan(&row),
            "generated_count": count,
            "suggestions": items_json,
            "items": items_json,
            "batch_no": batch_no,
            "message": message
        }),
        "MRP计划运算完成",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:mrp:write"])),
    path = "/mrp-plans/{id}/cancel",
    params(("id" = String, Path, description = "计划 id")),
    responses((status = 200, description = "OK", body = serde_json::Value)),
    tag = "SCM/mrp"
)]
pub async fn cancel_plan(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::server_error("rls transaction unavailable");
    };
    // §17.2：请求路径复用请求事务，scope_with 只叠加 search_path + 租户 GUC，不接管提交。

    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 SCM 请求事务作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("请求事务作用域创建失败".to_string()));
        }
    };
    if let Err(e) = check_scm_code(
        &claims,
        "scm:mrp:write",
        &ModulePermission::PurchaseOrderWrite,
    ) {
        return e.0;
    }
    let tenant = match require_tenant_bind(&claims) {
        Ok(v) => v,
        Err(e) => return e.0,
    };

    let existing = match load_plan(&mut scope, tenant, id).await {
        Ok(plan) => plan,
        Err(e) => return ApiResponse::from(e),
    };
    if existing.status == "cancelled" {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "计划已是取消状态".to_string(),
        ));
    }

    let row = match sqlx::query(only_own_schema_query!(
        "scm",
        r#"UPDATE scm.mrp_plans SET status = 'cancelled', updated_at = NOW()
           WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
           RETURNING id, plan_no, plan_name, start_date, end_date, status, parameters,
                     suggestion_count, calculated_at, description, created_by, created_at, updated_at"#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::from(TopemsError::NotFound("MRP 计划不存在".to_string())),
        Err(e) => {
            tracing::error!("取消 MRP 计划失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("取消 MRP 计划失败".to_string()));
        }
    };

    ApiResponse::success(
        serde_json::to_value(row_to_plan(&row)).unwrap_or(serde_json::Value::Null),
        "已取消该MRP计划",
    )
}
