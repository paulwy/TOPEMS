use axum::{
    extract::Extension,
    extract::Path,
    extract::Query,
    extract::State,
    routing::{get, put},
    Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::BigDecimal;
use sqlx::{types::Uuid, Row};

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::get_tenant_id_from_claims as get_tenant_id;
use topems_shared_auth::middleware::tenant::RlsTxnCell;

use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_core::response::ApiResponse;

/// `mes.process_flows.status` 的唯一取值集合。
const PROCESS_FLOW_STATUSES: [&str; 3] = ["active", "inactive", "archived"];

/// `mes.process_flows.unit` 的唯一取值集合（产能单位码值）。
const PROCESS_FLOW_UNIT_CODES: [&str; 3] = ["pcs_per_hour", "units_per_hour", "sets_per_hour"];

fn normalize_process_flow_unit(raw: Option<&str>) -> std::result::Result<Option<String>, String> {
    let Some(value) = raw else { return Ok(None) };
    let v = value.trim();
    if v.is_empty() {
        return Ok(None);
    }
    if PROCESS_FLOW_UNIT_CODES.contains(&v) {
        Ok(Some(v.to_string()))
    } else {
        Err(format!(
            "无效的产能单位 \"{}\", 允许: {}",
            v,
            PROCESS_FLOW_UNIT_CODES.join("/")
        ))
    }
}

fn normalize_process_flow_status(raw: &str) -> Option<&'static str> {
    let normalized = raw.trim().to_ascii_lowercase();
    PROCESS_FLOW_STATUSES
        .iter()
        .copied()
        .find(|value| *value == normalized)
}

#[derive(Debug, sqlx::FromRow)]
struct FlowStepRow {
    id: Uuid,
    flow_id: Uuid,
    process_id: Option<Uuid>,
    sequence: i32,
    work_station_id: Option<Uuid>,
    equipment_ids: Option<Vec<Uuid>>,
    standard_time: Option<f64>,
    wait_time: Option<f64>,
    // date-type-convention: exempt —— transfer_time 是时长语义（DB 列为 text），不是时间点。
    transfer_time: Option<String>,
    quality_check_required: Option<bool>,
    description: Option<String>,
    created_at: Option<DateTime<Utc>>,
}
use topems_shared_db::decimal::big_decimal_to_f64_opt;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/process-flows",
            get(list_process_flows).post(create_process_flow),
        )
        .route(
            "/process-flows/{id}",
            get(get_process_flow)
                .put(update_process_flow)
                .delete(delete_process_flow),
        )
        .route(
            "/process-flows/{id}/steps",
            get(get_flow_steps).post(add_flow_step),
        )
        .route("/process-flows/{id}/steps/reorder", put(reorder_flow_steps))
        .route(
            "/process-flows/{id}/steps/{step_id}",
            put(update_flow_step).delete(remove_flow_step),
        )
        .route("/process-flows/{id}/capacity", get(analyze_capacity))
}

#[derive(Debug, Clone, Deserialize)]
pub struct ListProcessFlowsQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    status: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateProcessFlowRequest {
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub version: Option<i32>,
    pub route_id: Option<String>,
    pub production_line: Option<String>,
    pub capacity: Option<f64>,
    pub unit: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateProcessFlowRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub version: Option<i32>,
    pub route_id: Option<String>,
    pub production_line: Option<String>,
    pub capacity: Option<f64>,
    pub unit: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessFlowResponse {
    pub id: String,
    pub code: String,
    pub name: String,
    pub description: Option<String>,
    pub version: Option<i32>,
    pub status: String,
    pub route_id: Option<String>,
    pub route_name: Option<String>,
    pub production_line: Option<String>,
    pub capacity: Option<f64>,
    pub unit: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AddProcessFlowStepRequest {
    pub process_id: String,
    pub sequence: i32,
    pub work_station_id: Option<String>,
    pub equipment_ids: Option<Vec<String>>,
    pub standard_time: Option<f64>,
    pub wait_time: Option<f64>,
    pub transfer_time: Option<String>,
    pub quality_check_required: Option<bool>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateProcessFlowStepRequest {
    pub sequence: Option<i32>,
    pub work_station_id: Option<String>,
    pub equipment_ids: Option<Vec<String>>,
    pub standard_time: Option<f64>,
    pub wait_time: Option<f64>,
    pub transfer_time: Option<String>,
    pub quality_check_required: Option<bool>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReorderFlowStepsRequest {
    pub step_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessFlowStepResponse {
    pub id: String,
    pub flow_id: String,
    pub process_id: String,
    pub process_name: String,
    pub process_code: String,
    pub sequence: i32,
    pub work_station_id: Option<String>,
    pub work_station_name: Option<String>,
    pub equipment_ids: Option<String>,
    pub standard_time: Option<f64>,
    pub wait_time: Option<f64>,
    pub transfer_time: Option<String>,
    pub quality_check_required: Option<bool>,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CapacityAnalysisResponse {
    pub flow_id: String,
    pub flow_name: String,
    pub theoretical_capacity: f64,
    pub effective_capacity: f64,
    pub utilization_rate: f64,
    pub bottleneck_step: Option<BottleneckStep>,
    pub by_step: Vec<StepCapacity>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BottleneckStep {
    pub step_name: String,
    pub utilization_rate: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StepCapacity {
    pub step_name: String,
    pub capacity: f64,
    pub utilization_rate: f64,
}

fn naive_to_utc<T: Into<Option<DateTime<Utc>>>>(dt: T) -> DateTime<Utc> {
    match dt.into() {
        Some(d) => d,
        None => Utc::now(),
    }
}

fn datetime_to_string(dt: Option<DateTime<Utc>>) -> String {
    dt.map(|d| d.to_rfc3339()).unwrap_or_default()
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:process:read"])),
    path = "/process-flows",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Process"
)]
#[allow(clippy::as_conversions)]
pub async fn list_process_flows(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListProcessFlowsQuery>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }

    let page = query.page.unwrap_or(1) as i64;
    let page_size = query.page_size.unwrap_or(10) as i64;
    let offset = (page - 1) * page_size;

    // 租户作用域读：process_flows 受 RLS 保护，裸 pool 无 app.tenant_id GUC 会返回 0 行。
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取工艺流程列表失败");
        }
    };

    // 固定占位符：$1 tenant、$2 status、$3 search（两列共用）、$4/$5 LIMIT/OFFSET。
    let tenant_uuid = get_tenant_id(&claims);
    let status: Option<String> = query.status;
    let search: Option<String> = query.search.map(|s| format!("%{}%", s));

    macro_rules! pf_where {
        () => {
            " WHERE pf.tenant_id = $1::uuid \
             AND pf.deleted_at IS NULL \
             AND ($2::text IS NULL OR pf.status = $2::text) \
             AND ($3::text IS NULL OR pf.code ILIKE $3::text OR pf.name ILIKE $3::text)"
        };
    }

    let count_sql = concat!(
        "SELECT COUNT(*) as total FROM mes.process_flows pf",
        pf_where!()
    );

    let count_query = sqlx::query_scalar::<_, i64>(count_sql)
        .bind(tenant_uuid)
        .bind(status.as_deref())
        .bind(search.as_deref());

    let total: i64 = match count_query.fetch_one(&mut scope).await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count process flows: {}", e);
            return ApiResponse::server_error("获取工艺流程列表失败");
        }
    };

    let fetch_sql = concat!(
        r#"
        SELECT 
            pf.id, pf.code, pf.name, pf.description, pf.version, pf.status,
            pf.route_id, pf.production_line, pf.capacity::numeric, pf.unit,
            pf.created_at, pf.updated_at,
            pr.route_name as route_name
        FROM mes.process_flows pf
        LEFT JOIN mes.process_routes pr ON pf.route_id = pr.id"#,
        pf_where!(),
        r#"
        ORDER BY pf.created_at DESC
        LIMIT $4 OFFSET $5
        "#
    );

    let fetch_query = sqlx::query(fetch_sql)
        .bind(tenant_uuid)
        .bind(status.as_deref())
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset);

    let flows = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch process flows: {}", e);
            return ApiResponse::server_error("获取工艺流程列表失败");
        }
    };

    let flows: Vec<ProcessFlowResponse> = flows
        .into_iter()
        .map(|r| ProcessFlowResponse {
            id: r.try_get::<Uuid, _>("id").unwrap_or_default().to_string(),
            code: r.try_get::<String, _>("code").unwrap_or_default(),
            name: r.try_get::<String, _>("name").unwrap_or_default(),
            description: r.try_get::<Option<String>, _>("description").ok().flatten(),
            version: r.try_get::<Option<i32>, _>("version").ok().flatten(),
            status: r
                .try_get::<Option<String>, _>("status")
                .ok()
                .flatten()
                .unwrap_or_else(|| "active".to_string()),
            route_id: r
                .try_get::<Option<Uuid>, _>("route_id")
                .ok()
                .flatten()
                .map(|u| u.to_string()),
            route_name: r.try_get::<Option<String>, _>("route_name").ok().flatten(),
            production_line: r
                .try_get::<Option<String>, _>("production_line")
                .ok()
                .flatten(),
            capacity: big_decimal_to_f64_opt(
                r.try_get::<Option<BigDecimal>, _>("capacity")
                    .ok()
                    .flatten(),
            ),
            unit: r.try_get::<Option<String>, _>("unit").ok().flatten(),
            created_at: (r
                .try_get::<Option<DateTime<Utc>>, _>("created_at")
                .ok()
                .flatten())
            .unwrap_or_default(),
            updated_at: (r
                .try_get::<Option<DateTime<Utc>>, _>("updated_at")
                .ok()
                .flatten())
            .unwrap_or_default(),
        })
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "flows": flows,
            "total": total,
            "page": page,
            "page_size": page_size,
        }),
        "获取工艺流程列表成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:process:read"])),
    path = "/process-flows/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Process"
)]
pub async fn get_process_flow(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<ProcessFlowResponse> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺流程ID");
        }
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取工艺流程失败");
        }
    };

    let result = sqlx::query!(
        r#"
        SELECT 
            pf.id, pf.code, pf.name, pf.description, pf.version, pf.status,
            pf.route_id, pf.production_line, pf.capacity, pf.unit,
            pf.created_at, pf.updated_at,
            pr.route_name as route_name
        FROM mes.process_flows pf
        LEFT JOIN mes.process_routes pr ON pf.route_id = pr.id
        WHERE pf.id = $1 AND pf.deleted_at IS NULL
        "#,
        uuid,
    )
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(r) => ApiResponse::success(
            ProcessFlowResponse {
                id: r.id.to_string(),
                code: r.code,
                name: r.name,
                description: r.description,
                version: r.version,
                status: r.status.unwrap_or_else(|| "active".to_string()),
                route_id: r.route_id.map(|u| u.to_string()),
                route_name: r.route_name,
                production_line: r.production_line,
                capacity: r
                    .capacity
                    .map(|d| d.to_string().parse().unwrap_or_default()),
                unit: r.unit,
                created_at: r.created_at.unwrap_or_else(Utc::now),
                updated_at: r.updated_at.unwrap_or_else(Utc::now),
            },
            "获取工艺流程成功",
        ),
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("工艺流程不存在"),
        Err(e) => {
            tracing::error!("Failed to get process flow: {}", e);
            ApiResponse::server_error("获取工艺流程失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:process_flow:create"])),
    post,
    path = "/process-flows",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn create_process_flow(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateProcessFlowRequest>,
) -> ApiResponse<ProcessFlowResponse> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }

    let route_id = body
        .route_id
        .as_ref()
        .and_then(|id| Uuid::parse_str(id).ok());
    let capacity = body.capacity;

    let capacity_value = capacity
        .map(|v| v.to_string().parse::<f64>().unwrap_or_default())
        .unwrap_or_default();
    let unit = match normalize_process_flow_unit(body.unit.as_deref()) {
        Ok(v) => v,
        Err(hint) => return ApiResponse::bad_request(&hint),
    };
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("创建工艺流程失败");
        }
    };

    let result = sqlx::query!(
        r#"
        INSERT INTO mes.process_flows (
            code, name, description, version, route_id,
            production_line, capacity, unit, tenant_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        RETURNING id, code, name, description, version, status,
            route_id, production_line, capacity, unit,
            created_at, updated_at
        "#,
        body.code,
        body.name,
        body.description,
        body.version,
        route_id,
        body.production_line,
        capacity_value,
        unit,
        tenant_id,
    )
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(r) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺流程事务失败: {}", e);
                return ApiResponse::server_error("创建工艺流程失败");
            }
            ApiResponse::success(
                ProcessFlowResponse {
                    id: r.id.to_string(),
                    code: r.code,
                    name: r.name,
                    description: r.description,
                    version: r.version,
                    status: r.status.unwrap_or_else(|| "active".to_string()),
                    route_id: r.route_id.map(|u| u.to_string()),
                    route_name: None,
                    production_line: r.production_line,
                    capacity: r
                        .capacity
                        .map(|d| d.to_string().parse().unwrap_or_default()),
                    unit: r.unit,
                    created_at: r.created_at.unwrap_or_else(Utc::now),
                    updated_at: r.updated_at.unwrap_or_else(Utc::now),
                },
                "创建工艺流程成功",
            )
        }
        Err(e) => {
            tracing::error!("Failed to create process flow: {}", e);
            ApiResponse::server_error("创建工艺流程失败")
        }
    }
}

#[derive(sqlx::FromRow)]
struct ProcessFlowUpdateRow {
    id: Uuid,
    code: String,
    name: String,
    description: Option<String>,
    version: Option<i32>,
    status: Option<String>,
    route_id: Option<Uuid>,
    production_line: Option<String>,
    capacity: Option<f64>,
    unit: Option<String>,
    created_at: Option<DateTime<Utc>>,
    updated_at: Option<DateTime<Utc>>,
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:process_flow:update"])),
    put,
    path = "/process-flows/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn update_process_flow(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<UpdateProcessFlowRequest>,
) -> ApiResponse<ProcessFlowResponse> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺流程ID");
        }
    };

    let route_id = body
        .route_id
        .as_ref()
        .and_then(|id| Uuid::parse_str(id).ok());
    let capacity = body.capacity;

    let capacity_value = capacity
        .map(|v| v.to_string().parse::<f64>().unwrap_or_default())
        .unwrap_or_default();
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("更新工艺流程失败");
        }
    };

    let unit_value = match normalize_process_flow_unit(body.unit.as_deref()) {
        Ok(v) => v,
        Err(hint) => return ApiResponse::bad_request(&hint),
    };

    let requested_status = match body.status.as_deref() {
        Some(raw) => match normalize_process_flow_status(raw) {
            Some(status) => Some(status.to_string()),
            None => {
                return ApiResponse::bad_request(
                    "无效的工艺流程状态，允许值: active/inactive/archived",
                )
            }
        },
        None => None,
    };

    let current: Option<(Option<String>,)> = match sqlx::query_as(
        "SELECT status FROM mes.process_flows WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("查询工艺流程当前状态失败: {}", e);
            return ApiResponse::server_error("更新工艺流程失败");
        }
    };
    let Some((current_raw,)) = current else {
        return ApiResponse::not_found("工艺流程不存在");
    };
    let current_status = current_raw.as_deref().unwrap_or("active");
    if current_status == "archived" {
        return ApiResponse::conflict("工艺流程已归档，不允许编辑");
    }

    let result = sqlx::query_as::<_, ProcessFlowUpdateRow>(
        r#"
        UPDATE mes.process_flows
        SET 
            name = COALESCE($1, name),
            description = COALESCE($2, description),
            version = COALESCE($3, version),
            route_id = COALESCE($4, route_id),
            production_line = COALESCE($5, production_line),
            capacity = COALESCE($6, capacity),
            unit = COALESCE($7, unit),
            status = COALESCE($8, status),
            updated_at = NOW()
        WHERE id = $9 AND tenant_id = $10::uuid
          AND status IS NOT DISTINCT FROM $11
          AND deleted_at IS NULL
        RETURNING id, code, name, description, version, status,
            route_id, production_line, capacity, unit,
            created_at, updated_at
        "#,
    )
    .bind(body.name)
    .bind(body.description)
    .bind(body.version)
    .bind(route_id)
    .bind(body.production_line)
    .bind(capacity_value)
    .bind(unit_value)
    .bind(requested_status)
    .bind(uuid)
    .bind(tenant_id)
    .bind(current_raw)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(r) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺流程事务失败: {}", e);
                return ApiResponse::server_error("更新工艺流程失败");
            }
            ApiResponse::success(
                ProcessFlowResponse {
                    id: r.id.to_string(),
                    code: r.code,
                    name: r.name,
                    description: r.description,
                    version: r.version,
                    status: r.status.unwrap_or_else(|| "active".to_string()),
                    route_id: r.route_id.map(|u| u.to_string()),
                    route_name: None,
                    production_line: r.production_line,
                    capacity: r
                        .capacity
                        .map(|d| d.to_string().parse().unwrap_or_default()),
                    unit: r.unit,
                    created_at: r.created_at.unwrap_or_else(Utc::now),
                    updated_at: r.updated_at.unwrap_or_else(Utc::now),
                },
                "更新工艺流程成功",
            )
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("工艺流程不存在"),
        Err(e) => {
            tracing::error!("Failed to update process flow: {}", e);
            ApiResponse::server_error("更新工艺流程失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:process_flow:delete"])),
    delete,
    path = "/process-flows/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_process_flow(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<String> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺流程ID");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("删除工艺流程失败");
        }
    };

    let result = sqlx::query(
        r#"
        UPDATE mes.process_flows SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#,
    )
    .bind(uuid)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    match result {
        Ok(result) if result.rows_affected() > 0 => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺流程事务失败: {}", e);
                return ApiResponse::server_error("删除工艺流程失败");
            }
            ApiResponse::success(id, "删除工艺流程成功")
        }
        Ok(_) => ApiResponse::not_found("工艺流程不存在或已删除"),
        Err(e) => {
            tracing::error!("Failed to delete process flow: {}", e);
            ApiResponse::server_error("删除工艺流程失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:process:read"])),
    path = "/process-flows/{id}/steps",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Process"
)]
pub async fn get_flow_steps(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }

    let flow_uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺流程ID");
        }
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取工艺步骤失败");
        }
    };

    let result = sqlx::query!(
        r#"
        SELECT 
            pfs.id, pfs.flow_id, pfs.process_id, pfs.sequence,
            pfs.work_station_id, pfs.equipment_ids,
            pfs.standard_time, pfs.wait_time, pfs.transfer_time,
            pfs.quality_check_required, pfs.description, pfs.created_at,
            pp.process_name as process_name, pp.process_code as process_code,
            ws.station_name as work_station_name
        FROM mes.process_flow_steps pfs
        LEFT JOIN mes.production_processes pp ON pfs.process_id = pp.id
        LEFT JOIN mes.work_stations ws ON pfs.work_station_id = ws.id
        WHERE pfs.flow_id = $1
        ORDER BY pfs.sequence ASC
        "#,
        flow_uuid,
    )
    .fetch_all(&mut scope)
    .await;

    match result {
        Ok(steps) => {
            let step_responses: Vec<ProcessFlowStepResponse> = steps
                .into_iter()
                .map(|s| ProcessFlowStepResponse {
                    id: s.id.to_string(),
                    flow_id: s.flow_id.to_string(),
                    process_id: s.process_id.map(|u| u.to_string()).unwrap_or_default(),
                    process_name: s.process_name,
                    process_code: s.process_code,
                    sequence: s.sequence,
                    work_station_id: s.work_station_id.map(|u| u.to_string()),
                    work_station_name: Some(s.work_station_name),
                    equipment_ids: Some(
                        serde_json::to_string(&s.equipment_ids).unwrap_or_default(),
                    ),
                    standard_time: s
                        .standard_time
                        .map(|d| d.to_string().parse().unwrap_or_default()),
                    wait_time: s
                        .wait_time
                        .map(|d| d.to_string().parse().unwrap_or_default()),
                    transfer_time: s.transfer_time.map(|t| t.to_string()),
                    quality_check_required: s.quality_check_required,
                    description: s.description,
                    created_at: s.created_at.unwrap_or_else(Utc::now),
                })
                .collect();

            ApiResponse::success(
                serde_json::json!({ "steps": step_responses }),
                "获取工艺步骤成功",
            )
        }
        Err(e) => {
            tracing::error!("Failed to get flow steps: {}", e);
            ApiResponse::server_error("获取工艺步骤失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:process_flow:create"])),
    post,
    path = "/process-flows/{id}/steps",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn add_flow_step(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<AddProcessFlowStepRequest>,
) -> ApiResponse<ProcessFlowStepResponse> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }

    let flow_uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺流程ID");
        }
    };

    let process_uuid = match Uuid::parse_str(&body.process_id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工序ID");
        }
    };

    let work_station_uuid = body
        .work_station_id
        .as_ref()
        .and_then(|id| Uuid::parse_str(id).ok());
    // standard_time / wait_time 列为 float8，直接绑 f64
    let standard_time = body.standard_time;
    let wait_time = body.wait_time;
    // transfer_time 列为 text，原样绑定
    let transfer_time = body.transfer_time.as_deref();
    let equipment_ids: Option<Vec<Uuid>> = body.equipment_ids.map(|ids| {
        ids.into_iter()
            .filter_map(|id| Uuid::parse_str(&id).ok())
            .collect()
    });

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("添加工艺步骤失败");
        }
    };

    let result = sqlx::query_unchecked!(
        r#"
        INSERT INTO mes.process_flow_steps (
            flow_id, process_id, sequence, work_station_id,
            equipment_ids, standard_time, wait_time, transfer_time,
            quality_check_required, description, tenant_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        RETURNING id, flow_id, process_id, sequence,
            work_station_id, equipment_ids,
            standard_time, wait_time, transfer_time::text AS transfer_time,
            quality_check_required, description, created_at
        "#,
        flow_uuid,
        process_uuid,
        body.sequence,
        work_station_uuid,
        equipment_ids.as_deref(),
        standard_time,
        wait_time,
        transfer_time,
        body.quality_check_required,
        body.description,
        tenant_id,
    )
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(s) => {
            let process_info = sqlx::query!(
                r#"
                SELECT process_name AS name, process_code AS process_no FROM mes.production_processes WHERE id = $1 AND tenant_id = $2::uuid
                "#,
                process_uuid,
                tenant_id,
            )
            .fetch_one(&mut scope)
            .await;

            let (process_name, process_code) = match process_info {
                Ok(p) => (Some(p.name), p.process_no),
                Err(_) => (None, String::new()),
            };

            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺步骤事务失败: {}", e);
                return ApiResponse::server_error("添加工艺步骤失败");
            }

            ApiResponse::success(
                ProcessFlowStepResponse {
                    id: s.id.to_string(),
                    flow_id: s.flow_id.to_string(),
                    process_id: s.process_id.map(|u| u.to_string()).unwrap_or_default(),
                    process_name: process_name.unwrap_or_default(),
                    process_code,
                    sequence: s.sequence,
                    work_station_id: s.work_station_id.map(|u| u.to_string()),
                    work_station_name: None,
                    equipment_ids: Some(
                        serde_json::to_string(&s.equipment_ids).unwrap_or_default(),
                    ),
                    standard_time: s
                        .standard_time
                        .map(|d| d.to_string().parse().unwrap_or_default()),
                    wait_time: s
                        .wait_time
                        .map(|d| d.to_string().parse().unwrap_or_default()),
                    transfer_time: s.transfer_time.map(|t| t.to_string()),
                    quality_check_required: s.quality_check_required,
                    description: s.description,
                    created_at: s.created_at.unwrap_or_else(Utc::now),
                },
                "添加工艺步骤成功",
            )
        }
        Err(e) => {
            tracing::error!("Failed to add flow step: {}", e);
            ApiResponse::server_error("添加工艺步骤失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:process:write"])),
    path = "/process-flows/{id}/steps/{step_id}",
    params(
("id" = String, Path, description = "id"),
("step_id" = String, Path, description = "step_id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Process"
)]
pub async fn update_flow_step(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((_id, step_id)): Path<(String, String)>,
    Json(body): Json<UpdateProcessFlowStepRequest>,
) -> ApiResponse<ProcessFlowStepResponse> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }

    let step_uuid = match Uuid::parse_str(&step_id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的步骤ID");
        }
    };

    let work_station_uuid = body
        .work_station_id
        .as_ref()
        .and_then(|id| Uuid::parse_str(id).ok());
    // standard_time / wait_time 列为 float8，直接绑 f64
    let standard_time = body.standard_time;
    let wait_time = body.wait_time;
    // transfer_time 列为 text，直接绑字符串
    let equipment_ids: Option<Vec<Uuid>> = body.equipment_ids.map(|ids| {
        ids.into_iter()
            .filter_map(|id| Uuid::parse_str(&id).ok())
            .collect()
    });

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("更新工艺步骤失败");
        }
    };

    let result = sqlx::query_as::<_, FlowStepRow>(
        r#"
        UPDATE mes.process_flow_steps
        SET
            sequence = COALESCE($1::int4, sequence),
            work_station_id = COALESCE($2::uuid, work_station_id),
            equipment_ids = COALESCE($3::uuid[], equipment_ids),
            standard_time = COALESCE($4::float8, standard_time),
            wait_time = COALESCE($5::float8, wait_time),
            transfer_time = COALESCE(NULLIF($6, ''), transfer_time),
            quality_check_required = COALESCE($7, quality_check_required),
            description = COALESCE($8, description)
        WHERE id = $9
        RETURNING id, flow_id, process_id, sequence,
            work_station_id, equipment_ids,
            standard_time, wait_time, transfer_time::text AS transfer_time,
            quality_check_required, description, created_at
        "#,
    )
    .bind(body.sequence)
    .bind(work_station_uuid)
    .bind(equipment_ids.as_deref())
    .bind(standard_time)
    .bind(wait_time)
    .bind(body.transfer_time.as_deref())
    .bind(body.quality_check_required)
    .bind(body.description)
    .bind(step_uuid)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(s)) => {
            let process_info = sqlx::query!(
                r#"
                SELECT process_name AS name, process_code AS process_no FROM mes.production_processes WHERE id = $1
                "#,
                s.process_id,
            )
            .fetch_one(&mut scope)
            .await;

            let (process_name, process_code) = match process_info {
                Ok(p) => (Some(p.name), p.process_no),
                Err(_) => (None, String::new()),
            };

            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺步骤事务失败: {}", e);
                return ApiResponse::server_error("更新工艺步骤失败");
            }

            ApiResponse::success(
                ProcessFlowStepResponse {
                    id: s.id.to_string(),
                    flow_id: s.flow_id.to_string(),
                    process_id: s.process_id.map(|u| u.to_string()).unwrap_or_default(),
                    process_name: process_name.unwrap_or_default(),
                    process_code,
                    sequence: s.sequence,
                    work_station_id: s.work_station_id.map(|u| u.to_string()),
                    work_station_name: None,
                    equipment_ids: Some(
                        serde_json::to_string(&s.equipment_ids).unwrap_or_default(),
                    ),
                    standard_time: s
                        .standard_time
                        .map(|d| d.to_string().parse().unwrap_or_default()),
                    wait_time: s
                        .wait_time
                        .map(|d| d.to_string().parse().unwrap_or_default()),
                    transfer_time: s.transfer_time.map(|t| t.to_string()),
                    quality_check_required: s.quality_check_required,
                    description: s.description,
                    created_at: s.created_at.unwrap_or_else(Utc::now),
                },
                "更新工艺步骤成功",
            )
        }
        Ok(None) => ApiResponse::not_found("工艺步骤不存在"),
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("工艺步骤不存在"),
        Err(e) => {
            tracing::error!("Failed to update flow step: {}", e);
            ApiResponse::server_error("更新工艺步骤失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:process_flow:delete"])),
    delete,
    path = "/process-flows/{id}/steps/{step_id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn remove_flow_step(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((_id, step_id)): Path<(String, String)>,
) -> ApiResponse<String> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }

    let step_uuid = match Uuid::parse_str(&step_id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的步骤ID");
        }
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("删除工艺步骤失败");
        }
    };

    let result = sqlx::query!(
        r#"
        DELETE FROM mes.process_flow_steps WHERE id = $1
        "#,
        step_uuid,
    )
    .execute(&mut scope)
    .await;

    match result {
        Ok(_) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺步骤事务失败: {}", e);
                return ApiResponse::server_error("删除工艺步骤失败");
            }
            ApiResponse::success(step_id, "删除工艺步骤成功")
        }
        Err(e) => {
            tracing::error!("Failed to remove flow step: {}", e);
            ApiResponse::server_error("删除工艺步骤失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:process:write"])),
    path = "/process-flows/{id}/steps/reorder",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Process"
)]
#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
pub async fn reorder_flow_steps(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
    Json(body): Json<ReorderFlowStepsRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) =
        check_permission(&state.pool, &claims, &ModulePermission::WorkStationWrite).await
    {
        return e;
    }

    let flow_uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺流程ID");
        }
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut tx = match state.db.scope_with(txn).await {
        Ok(tx) => tx,
        Err(e) => {
            tracing::error!("Failed to begin transaction: {}", e);
            return ApiResponse::server_error("重排序工艺流程步骤失败");
        }
    };

    let mut write_error: Option<sqlx::Error> = None;
    for (idx, step_uuid) in body.step_ids.iter().enumerate() {
        match sqlx::query!(
            r#"
            UPDATE mes.process_flow_steps
            SET sequence = $1
            WHERE id = $2 AND flow_id = $3
            "#,
            (idx + 1) as i32,
            step_uuid,
            flow_uuid,
        )
        .execute(&mut tx)
        .await
        {
            Ok(_) => {}
            Err(e) => {
                write_error = Some(e);
                break;
            }
        }
    }
    if let Some(e) = write_error {
        // 写入失败返回 500：事务归属 tenant_middleware，非 2xx 由其 finalizer 统一回滚，
        // 已写入的步骤不会落库（handler 持有的 ScopedTxn 无法自行回滚）。
        // step_ids 为 Vec<Uuid>，反序列化阶段即完成校验，进入本循环时不存在「部分写入后才发现的非法入参」。
        tracing::error!("Failed to reorder step: {}", e);
        return ApiResponse::server_error("重排序工艺流程步骤失败");
    }

    if let Err(e) = tx.commit().await {
        tracing::error!("Failed to commit transaction: {}", e);
        return ApiResponse::server_error("重排序工艺流程步骤失败");
    }

    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("获取重排序后的步骤失败");
        }
    };

    let result = sqlx::query!(
        r#"
        SELECT
            pfs.id, pfs.flow_id, pfs.process_id, pfs.sequence,
            pfs.work_station_id, pfs.equipment_ids,
            pfs.standard_time, pfs.wait_time, pfs.transfer_time,
            pfs.quality_check_required, pfs.description, pfs.created_at,
            pp.process_name as process_name, pp.process_code as process_code,
            ws.station_name as work_station_name
        FROM mes.process_flow_steps pfs
        LEFT JOIN mes.production_processes pp ON pfs.process_id = pp.id
        LEFT JOIN mes.work_stations ws ON pfs.work_station_id = ws.id
        WHERE pfs.flow_id = $1
        ORDER BY pfs.sequence ASC
        "#,
        flow_uuid,
    )
    .fetch_all(&mut scope)
    .await;

    match result {
        Ok(steps) => {
            let step_responses: Vec<ProcessFlowStepResponse> = steps
                .into_iter()
                .map(|s| ProcessFlowStepResponse {
                    id: s.id.to_string(),
                    flow_id: s.flow_id.to_string(),
                    process_id: s.process_id.map(|u| u.to_string()).unwrap_or_default(),
                    process_name: s.process_name,
                    process_code: s.process_code,
                    sequence: s.sequence,
                    work_station_id: s.work_station_id.map(|u| u.to_string()),
                    work_station_name: Some(s.work_station_name),
                    equipment_ids: Some(
                        serde_json::to_string(&s.equipment_ids).unwrap_or_default(),
                    ),
                    standard_time: s
                        .standard_time
                        .map(|d| d.to_string().parse().unwrap_or_default()),
                    wait_time: s
                        .wait_time
                        .map(|d| d.to_string().parse().unwrap_or_default()),
                    transfer_time: s.transfer_time.map(|t| t.to_string()),
                    quality_check_required: s.quality_check_required,
                    description: s.description,
                    created_at: s.created_at.unwrap_or_else(Utc::now),
                })
                .collect();

            ApiResponse::success(
                serde_json::json!({ "steps": step_responses }),
                "重排序工艺流程步骤成功",
            )
        }
        Err(e) => {
            tracing::error!("Failed to fetch reordered steps: {}", e);
            ApiResponse::server_error("获取重排序后的步骤失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:process:read"])),
    path = "/process-flows/{id}/capacity",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Process"
)]
pub async fn analyze_capacity(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<CapacityAnalysisResponse> {
    if let Err(e) = check_permission(&state.pool, &claims, &ModulePermission::WorkStationRead).await
    {
        return e;
    }

    let flow_uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺流程ID");
        }
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("建立只读作用域失败: {}", e);
            return ApiResponse::server_error("产能分析失败");
        }
    };

    let flow_result = sqlx::query!(
        r#"
        SELECT id, name, capacity FROM mes.process_flows WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2::uuid
        "#,
        flow_uuid,
        get_tenant_id(&claims),
    )
    .fetch_one(&mut scope)
    .await;

    let flow = match flow_result {
        Ok(f) => f,
        Err(sqlx::Error::RowNotFound) => {
            return ApiResponse::not_found("工艺流程不存在");
        }
        Err(e) => {
            tracing::error!("Failed to get process flow: {}", e);
            return ApiResponse::server_error("产能分析失败");
        }
    };

    let steps_result = sqlx::query!(
        r#"
        SELECT 
            pfs.id, pfs.sequence, pfs.standard_time,
            pp.process_name as process_name
        FROM mes.process_flow_steps pfs
        LEFT JOIN mes.production_processes pp ON pfs.process_id = pp.id
        WHERE pfs.flow_id = $1
        ORDER BY pfs.sequence ASC
        "#,
        flow_uuid,
    )
    .fetch_all(&mut scope)
    .await;

    let steps = match steps_result {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to get flow steps: {}", e);
            return ApiResponse::server_error("产能分析失败");
        }
    };

    let total_time: f64 = steps.iter().map(|s| s.standard_time.unwrap_or(0.0)).sum();

    let flow_capacity = flow.capacity.unwrap_or_default();
    let theoretical_capacity = if total_time > 0.0 {
        480.0 / total_time
    } else {
        0.0
    };

    let effective_capacity = theoretical_capacity * 0.85;
    let utilization_rate = if theoretical_capacity > 0.0
        && flow_capacity.to_string().parse::<f64>().unwrap_or_default() > 0.0
    {
        (flow_capacity.to_string().parse::<f64>().unwrap_or_default() / theoretical_capacity)
            * 100.0
    } else {
        0.0
    };

    let mut by_step: Vec<StepCapacity> = Vec::new();
    let mut bottleneck: Option<BottleneckStep> = None;
    let mut max_utilization = 0.0;

    for step in &steps {
        let step_time = step.standard_time.unwrap_or(0.0);
        let step_capacity = if step_time > 0.0 {
            480.0 / step_time
        } else {
            0.0
        };
        let step_utilization = if step_capacity > 0.0
            && flow_capacity.to_string().parse::<f64>().unwrap_or_default() > 0.0
        {
            (flow_capacity.to_string().parse::<f64>().unwrap_or_default() / step_capacity) * 100.0
        } else {
            0.0
        };

        if step_utilization > max_utilization {
            max_utilization = step_utilization;
            bottleneck = Some(BottleneckStep {
                step_name: step.process_name.clone(),
                utilization_rate: step_utilization,
            });
        }

        by_step.push(StepCapacity {
            step_name: step.process_name.clone(),
            capacity: step_capacity,
            utilization_rate: step_utilization,
        });
    }

    ApiResponse::success(
        CapacityAnalysisResponse {
            flow_id: flow.id.to_string(),
            flow_name: flow.name,
            theoretical_capacity,
            effective_capacity,
            utilization_rate,
            bottleneck_step: bottleneck,
            by_step,
        },
        "产能分析成功",
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeZone};

    #[test]
    fn naive_to_utc_some_keeps_value() {
        let dt = Utc.from_utc_datetime(
            &NaiveDate::from_ymd_opt(2024, 7, 1)
                .unwrap()
                .and_hms_opt(9, 45, 0)
                .unwrap(),
        );
        let utc = naive_to_utc(Some(dt));
        assert_eq!(utc.date_naive(), dt.date_naive());
        assert_eq!(utc.time(), dt.time());
    }

    #[test]
    fn naive_to_utc_none_uses_now() {
        let before = Utc::now();
        let out = naive_to_utc(None);
        let after = Utc::now();
        assert!(out >= before && out <= after);
    }

    #[test]
    fn datetime_to_string_some_rfc3339() {
        let dt = Utc.from_utc_datetime(
            &NaiveDate::from_ymd_opt(2024, 3, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
        );
        let s = datetime_to_string(Some(dt));
        assert!(s.starts_with("2024-03-01T00:00:00"), "got {}", s);
    }

    #[test]
    fn datetime_to_string_none_valid() {
        let s = datetime_to_string(None);
        assert!(s.is_empty());
    }

    #[test]
    fn big_decimal_to_f64_some() {
        let bd: BigDecimal = "12.5".parse().unwrap();
        assert_eq!(big_decimal_to_f64_opt(Some(bd)), Some(12.5));
    }

    #[test]
    fn big_decimal_to_f64_none() {
        assert_eq!(big_decimal_to_f64_opt(None), None);
    }
}
#[cfg(test)]
mod lifecycle_tests {
    use super::{normalize_process_flow_status, normalize_process_flow_unit};

    #[test]
    fn process_flow_status_is_strict() {
        assert_eq!(normalize_process_flow_status("active"), Some("active"));
        assert_eq!(normalize_process_flow_status("ACTIVE"), Some("active"));
        assert_eq!(normalize_process_flow_status("archived"), Some("archived"));
        assert_eq!(normalize_process_flow_status("bogus"), None);
    }

    #[test]
    fn unit_codes_default_and_reject_chinese() {
        assert_eq!(
            normalize_process_flow_unit(None).unwrap_or_else(|e| panic!("{e}")),
            None
        );
        assert_eq!(
            normalize_process_flow_unit(Some(" ")).unwrap_or_else(|e| panic!("{e}")),
            None
        );
        assert_eq!(
            normalize_process_flow_unit(Some("pcs_per_hour")).unwrap_or_else(|e| panic!("{e}")),
            Some("pcs_per_hour".to_string())
        );
        assert!(normalize_process_flow_unit(Some("件/小时")).is_err());
    }
}
