//! Work Station handlers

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
use sqlx::{types::Uuid, Row};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::get_tenant_id_from_claims as get_tenant_id;
use topems_shared_auth::middleware::tenant::RlsTxnCell;

use crate::modules::work_station_status::WorkStationStatus;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_core::response::ApiResponse;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/workstations",
            get(list_work_stations).post(create_work_station),
        )
        .route(
            "/workstations/{id}",
            get(get_work_station)
                .put(update_work_station)
                .delete(delete_work_station),
        )
        .route("/workstations/{id}/activate", put(activate_work_station))
        .route(
            "/workstations/{id}/deactivate",
            put(deactivate_work_station),
        )
}

// ==================== Data Types ====================

#[derive(Debug, Clone, Deserialize)]
pub struct ListWorkStationsQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    status: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateWorkStationRequest {
    pub station_no: Option<String>,
    pub name: String,
    /// 初始状态；缺省走 `WorkStationStatus::DEFAULT`，非白名单值 400
    pub status: Option<String>,
    pub workshop_id: Option<String>,
    pub location: Option<String>,
    pub capacity: Option<i32>,
    pub equipment_id: Option<String>,
    pub process_id: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateWorkStationRequest {
    pub name: Option<String>,
    pub workshop_id: Option<String>,
    pub location: Option<String>,
    pub status: Option<String>,
    pub capacity: Option<i32>,
    pub equipment_id: Option<String>,
    pub process_id: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkStationResponse {
    pub id: String,
    pub station_no: String,
    pub name: String,
    pub workshop_id: Option<String>,
    pub workshop_name: Option<String>,
    pub location: Option<String>,
    pub status: String,
    pub capacity: i32,
    pub equipment_id: Option<String>,
    pub equipment_name: Option<String>,
    pub process_id: Option<String>,
    pub process_name: Option<String>,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListWorkStationsResponse {
    pub workstations: Vec<WorkStationResponse>,
    pub total: i64,
    pub page: i32,
    pub page_size: i32,
}

/// 解析创建请求的初始状态：缺省取 `WorkStationStatus::DEFAULT`，非白名单值返回错误文案。
///
/// 与 `update_work_station` 共用同一份值域（`WorkStationStatus::DB_VALUES`），
/// 避免「表单能选、后端不接」或「后端接了、库上 CHECK 拒」的两头错位。
fn resolve_create_status(raw: Option<&str>) -> Result<WorkStationStatus, &'static str> {
    match raw {
        Some(s) => WorkStationStatus::from_db_str(s)
            .ok_or("无效的工位状态（仅支持 available / active / inactive）"),
        None => Ok(WorkStationStatus::DEFAULT),
    }
}

/// 生成缺省工位号：`WS` + `yyyymmdd` + 4 位随机数。
///
/// 唯一性由 `mes.work_stations.station_no` 的 UNIQUE 约束兜底；
/// 这里只保证格式稳定、可读、按天可分段。
fn generate_station_no(now: DateTime<Utc>) -> String {
    format!(
        "WS{}{:04}",
        now.format("%Y%m%d"),
        rand::random::<u16>() % 10000
    )
}

fn naive_to_utc(dt: Option<DateTime<Utc>>) -> DateTime<Utc> {
    dt.unwrap_or_else(Utc::now)
}

fn datetime_to_string(dt: Option<DateTime<Utc>>) -> String {
    dt.map(|d| d.to_rfc3339()).unwrap_or_default()
}

fn row_to_workstation_response(r: &sqlx::postgres::PgRow) -> WorkStationResponse {
    WorkStationResponse {
        id: r.try_get::<Uuid, _>("id").unwrap_or_default().to_string(),
        station_no: r
            .try_get::<Option<String>, _>("station_no")
            .ok()
            .flatten()
            .unwrap_or_default(),
        name: r.try_get::<String, _>("name").unwrap_or_default(),
        workshop_id: r
            .try_get::<Option<Uuid>, _>("workshop_id")
            .ok()
            .flatten()
            .map(|u| u.to_string()),
        workshop_name: {
            let name: Option<String> = r
                .try_get::<Option<String>, _>("workshop_name")
                .ok()
                .flatten();
            name.filter(|n| !n.is_empty())
        },
        location: r.try_get::<Option<String>, _>("location").ok().flatten(),
        status: r
            .try_get::<Option<String>, _>("status")
            .ok()
            .flatten()
            .unwrap_or_else(|| "active".to_string()),
        capacity: r
            .try_get::<Option<i32>, _>("capacity")
            .ok()
            .flatten()
            .unwrap_or(1),
        equipment_id: r
            .try_get::<Option<Uuid>, _>("equipment_id")
            .ok()
            .flatten()
            .map(|u| u.to_string()),
        equipment_name: {
            let name: Option<String> = r
                .try_get::<Option<String>, _>("equipment_name")
                .ok()
                .flatten();
            name.filter(|n| !n.is_empty())
        },
        process_id: r
            .try_get::<Option<Uuid>, _>("process_id")
            .ok()
            .flatten()
            .map(|u| u.to_string()),
        process_name: {
            let name: Option<String> = r
                .try_get::<Option<String>, _>("process_name")
                .ok()
                .flatten();
            name.filter(|n| !n.is_empty())
        },
        description: r.try_get::<Option<String>, _>("description").ok().flatten(),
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
    }
}

// ==================== Work Station Handlers ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:equipment:read"])),
    path = "/workstations",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Equipment"
)]
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub async fn list_work_stations(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListWorkStationsQuery>,
) -> ApiResponse<ListWorkStationsResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

    let page = query.page.unwrap_or(1) as i64;
    let page_size = query.page_size.unwrap_or(10) as i64;
    let offset = (page - 1) * page_size;
    // 租户作用域读：work_stations 受 RLS 保护，裸 pool 无 app.tenant_id GUC 会返回 0 行。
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
            return ApiResponse::server_error("获取工位列表失败");
        }
    };

    // 固定占位符：$1 tenant、$2 status、$3 search（多列共用）、$4/$5 LIMIT/OFFSET。
    let tenant_uuid = get_tenant_id(&claims);
    let status: Option<String> = match query.status.as_deref() {
        Some(raw) => match WorkStationStatus::from_db_str(raw) {
            Some(v) => Some(v.as_db_str().to_string()),
            None => return ApiResponse::bad_request("无效的工位状态"),
        },
        None => None,
    };
    let search: Option<String> = query.search.map(|s| format!("%{}%", s));

    macro_rules! ws_where {
        () => {
            " WHERE ws.deleted_at IS NULL \
             AND ws.status IN ('available','active','inactive') \
             AND ws.tenant_id = $1::uuid \
             AND ($2::text IS NULL OR ws.status = $2::text) \
             AND ($3::text IS NULL OR ws.station_no ILIKE $3::text OR ws.station_name ILIKE $3::text)"
        };
    }

    let count_sql = concat!(
        "SELECT COUNT(*) as total FROM mes.work_stations ws",
        ws_where!()
    );

    let count_result = sqlx::query_scalar::<_, i64>(count_sql)
        .bind(tenant_uuid)
        .bind(status.as_deref())
        .bind(search.as_deref())
        .fetch_one(&mut scope)
        .await;
    let total: i64 = match count_result {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count work stations: {}", e);
            return ApiResponse::server_error("获取工位列表失败");
        }
    };

    let fetch_sql = concat!(
        r#"
        SELECT 
            ws.id,
            COALESCE(NULLIF(ws.station_no, ''), ws.station_code) AS station_no,
            ws.station_name AS name,
            ws.workshop_id, ws.location,
            ws.status, ws.capacity, ws.equipment_id, ws.process_id,
            ws.description, ws.created_at, ws.updated_at,
            e.equipment_name as equipment_name,
            pp.process_name as process_name,
            '' as workshop_name
        FROM mes.work_stations ws
        LEFT JOIN mes.equipment e ON ws.equipment_id = e.id
        LEFT JOIN mes.production_processes pp ON ws.process_id = pp.id"#,
        ws_where!(),
        r#"
        ORDER BY ws.created_at DESC
        LIMIT $4 OFFSET $5
        "#
    );

    let fetch_query = sqlx::query(fetch_sql)
        .bind(tenant_uuid)
        .bind(status.as_deref())
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset);

    let workstations = match fetch_query.fetch_all(&mut scope).await {
        Ok(w) => w,
        Err(e) => {
            tracing::error!("Failed to fetch work stations: {}", e);
            return ApiResponse::server_error("获取工位列表失败");
        }
    };

    let workstation_list: Vec<WorkStationResponse> = workstations
        .iter()
        .map(row_to_workstation_response)
        .collect();

    ApiResponse::success(
        ListWorkStationsResponse {
            workstations: workstation_list,
            total,
            page: page as i32,
            page_size: page_size as i32,
        },
        "获取工位列表成功",
    )
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:work_station:create"])),
    post,
    path = "/workstations",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn create_work_station(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateWorkStationRequest>,
) -> ApiResponse<WorkStationResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    let now = Utc::now();
    let station_no = req
        .station_no
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| generate_station_no(now));

    let workshop_id = req
        .workshop_id
        .as_ref()
        .and_then(|s| Uuid::parse_str(s).ok());
    let equipment_id = req
        .equipment_id
        .as_ref()
        .and_then(|s| Uuid::parse_str(s).ok());
    let process_id = req
        .process_id
        .as_ref()
        .and_then(|s| Uuid::parse_str(s).ok());
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let status = match resolve_create_status(req.status.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(msg),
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
            return ApiResponse::server_error("创建工位失败");
        }
    };

    let result = sqlx::query(
        r#"
        INSERT INTO mes.work_stations (
            station_no, station_name, workshop_id, location, status,
            capacity, equipment_id, process_id, description,
            created_at, updated_at, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $10, $11)
        RETURNING
            id, station_no, station_name, workshop_id, location,
            status, capacity, equipment_id, process_id,
            description, created_at, updated_at
        "#,
    )
    .bind(&station_no)
    .bind(&req.name)
    .bind(workshop_id)
    .bind(&req.location)
    .bind(status.as_db_str())
    .bind(req.capacity.unwrap_or(1))
    .bind(equipment_id)
    .bind(process_id)
    .bind(&req.description)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let row = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create work station: {}", e);
            return ApiResponse::server_error("创建工位失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交工位事务失败: {}", e);
        return ApiResponse::server_error("创建工位失败");
    }

    ApiResponse::success(row_to_workstation_response(&row), "工位创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:equipment:read"])),
    path = "/workstations/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Equipment"
)]
pub async fn get_work_station(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkStationResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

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
            return ApiResponse::server_error("获取工位失败");
        }
    };

    let result = sqlx::query(
        r#"
        SELECT 
            ws.id,
            COALESCE(NULLIF(ws.station_no, ''), ws.station_code) AS station_no,
            ws.station_name AS name,
            ws.workshop_id, ws.location,
            ws.status, ws.capacity, ws.equipment_id, ws.process_id,
            ws.description, ws.created_at, ws.updated_at,
            e.equipment_name as equipment_name,
            pp.process_name as process_name,
            '' as workshop_name
        FROM mes.work_stations ws
        LEFT JOIN mes.equipment e ON ws.equipment_id = e.id
        LEFT JOIN mes.production_processes pp ON ws.process_id = pp.id
        WHERE ws.id = $1 AND ws.status IN ('available','active','inactive')
        "#,
    )
    .bind(id)
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch work station: {}", e);
            return ApiResponse::server_error("获取工位失败");
        }
    };

    match result {
        Some(row) => ApiResponse::success(row_to_workstation_response(&row), "获取工位成功"),
        None => ApiResponse::not_found("工位不存在"),
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:work_station:update"])),
    put,
    path = "/workstations/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn update_work_station(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateWorkStationRequest>,
) -> ApiResponse<WorkStationResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let workshop_id = req
        .workshop_id
        .as_ref()
        .and_then(|s| Uuid::parse_str(s).ok());
    let equipment_id = req
        .equipment_id
        .as_ref()
        .and_then(|s| Uuid::parse_str(s).ok());
    let process_id = req
        .process_id
        .as_ref()
        .and_then(|s| Uuid::parse_str(s).ok());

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
            return ApiResponse::server_error("更新工位失败");
        }
    };

    let status_value = match req.status.as_deref() {
        Some(raw) => match WorkStationStatus::from_db_str(raw) {
            Some(v) => Some(v),
            None => return ApiResponse::bad_request("无效的工位状态"),
        },
        None => None,
    };

    // 先读未删除当前态，用于并发认领
    let current: Option<(String,)> = match sqlx::query_as(
        "SELECT status FROM mes.work_stations WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("查询工位当前状态失败: {}", e);
            return ApiResponse::server_error("更新工位失败");
        }
    };
    let Some((current_raw,)) = current else {
        return ApiResponse::not_found("工位不存在");
    };
    let Some(current_status) = WorkStationStatus::from_db_str(&current_raw) else {
        return ApiResponse::conflict("工位当前状态非法，需人工处理");
    };
    if let Some(target) = status_value {
        if !current_status.can_update_status_to(target) {
            return ApiResponse::conflict(
                "工位启停请走 activate/deactivate 接口，通用更新不能跨启停族切换状态",
            );
        }
    }

    let result = sqlx::query(
        r#"
        UPDATE mes.work_stations SET
            station_name = COALESCE($2, station_name),
            workshop_id = COALESCE($3, workshop_id),
            location = COALESCE($4, location),
            status = COALESCE($5, status),
            capacity = COALESCE($6, capacity),
            equipment_id = COALESCE($7, equipment_id),
            process_id = COALESCE($8, process_id),
            description = COALESCE($9, description),
            updated_at = $10
        WHERE id = $1
          AND tenant_id = $11::uuid
          AND status = $12
          AND deleted_at IS NULL
        RETURNING 
            id, station_no, station_name AS name, workshop_id, location,
            status, capacity, equipment_id, process_id,
            description, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(&req.name)
    .bind(workshop_id)
    .bind(&req.location)
    .bind(status_value.map(|v| v.as_db_str()))
    .bind(req.capacity)
    .bind(equipment_id)
    .bind(process_id)
    .bind(&req.description)
    .bind(Utc::now())
    .bind(tenant_id)
    .bind(current_raw)
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to update work station: {}", e);
            return ApiResponse::server_error("更新工位失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交工位事务失败: {}", e);
        return ApiResponse::server_error("更新工位失败");
    }

    match result {
        Some(row) => ApiResponse::success(row_to_workstation_response(&row), "工位更新成功"),
        None => ApiResponse::conflict("工位状态已被并发修改，更新失败"),
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:work_station:delete"])),
    delete,
    path = "/workstations/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_work_station(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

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
            return ApiResponse::server_error("删除工位失败");
        }
    };

    let result = sqlx::query(
        r#"
        UPDATE mes.work_stations SET deleted_at = NOW()
        WHERE id = $1
          AND tenant_id = $2::uuid
          AND status = ANY($3)
          AND deleted_at IS NULL
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .bind(WorkStationStatus::deletable_from())
    .execute(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to delete work station: {}", e);
            return ApiResponse::server_error("删除工位失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交工位事务失败: {}", e);
        return ApiResponse::server_error("删除工位失败");
    }

    if result.rows_affected() > 0 {
        ApiResponse::success(String::new(), "工位删除成功")
    } else {
        ApiResponse::conflict("工位不存在、已删除或未停用，启用中的工位需先停用")
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:equipment:write"])),
    path = "/workstations/{id}/activate",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Equipment"
)]
pub async fn activate_work_station(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkStationResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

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
            return ApiResponse::server_error("激活工位失败");
        }
    };

    let result = sqlx::query(
        r#"
        UPDATE mes.work_stations SET
            status = $4,
            updated_at = $2
        WHERE id = $1
          AND tenant_id = $3::uuid
          AND status = ANY($5)
          AND deleted_at IS NULL
        RETURNING 
            id, station_no, station_name AS name, workshop_id, location,
            status, capacity, equipment_id, process_id,
            description, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(Utc::now())
    .bind(tenant_id)
    .bind(WorkStationStatus::Active.as_db_str())
    .bind(WorkStationStatus::activate_from())
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to activate work station: {}", e);
            return ApiResponse::server_error("激活工位失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交工位事务失败: {}", e);
        return ApiResponse::server_error("激活工位失败");
    }

    match result {
        Some(row) => ApiResponse::success(row_to_workstation_response(&row), "工位激活成功"),
        None => ApiResponse::conflict("工位不存在、已删除或状态不允许激活"),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:equipment:write"])),
    path = "/workstations/{id}/deactivate",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Equipment"
)]
pub async fn deactivate_work_station(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<WorkStationResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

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
            return ApiResponse::server_error("停用工位失败");
        }
    };

    let result = sqlx::query(
        r#"
        UPDATE mes.work_stations SET
            status = $4,
            updated_at = $2
        WHERE id = $1 AND status = ANY($5)
          AND tenant_id = $3::uuid
          AND deleted_at IS NULL
        RETURNING 
            id, station_no, station_name AS name, workshop_id, location,
            status, capacity, equipment_id, process_id,
            description, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(Utc::now())
    .bind(tenant_id)
    .bind(WorkStationStatus::Inactive.as_db_str())
    .bind(WorkStationStatus::deactivate_from())
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to deactivate work station: {}", e);
            return ApiResponse::server_error("停用工位失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("提交工位事务失败: {}", e);
        return ApiResponse::server_error("停用工位失败");
    }

    match result {
        Some(row) => ApiResponse::success(row_to_workstation_response(&row), "工位停用成功"),
        None => ApiResponse::conflict("工位不存在或状态不允许停用"),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn naive_to_utc_some_keeps_value() {
        let dt = Utc.with_ymd_and_hms(2024, 7, 1, 9, 45, 0).unwrap();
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
        let dt = Utc.with_ymd_and_hms(2024, 3, 1, 0, 0, 0).unwrap();
        let s = datetime_to_string(Some(dt));
        assert!(s.starts_with("2024-03-01T00:00:00"), "got {}", s);
    }

    #[test]
    fn datetime_to_string_none_valid() {
        let s = datetime_to_string(None);
        assert!(s.is_empty());
    }

    #[test]
    fn resolve_create_status_defaults_to_active() {
        assert_eq!(resolve_create_status(None), Ok(WorkStationStatus::Active));
    }

    #[test]
    fn resolve_create_status_accepts_whitelist_case_insensitive() {
        for (raw, want) in [
            ("available", WorkStationStatus::Available),
            ("ACTIVE", WorkStationStatus::Active),
            (" Inactive ", WorkStationStatus::Inactive),
        ] {
            assert_eq!(resolve_create_status(Some(raw)), Ok(want), "raw={raw}");
        }
    }

    #[test]
    fn resolve_create_status_rejects_unknown_like_idle_offline_maintenance() {
        // 前端旧表单曾提交这四个值，库上 CHECK 会拒；必须在入口 400 而不是 500
        for raw in ["idle", "offline", "maintenance", "", "enabled"] {
            assert!(
                resolve_create_status(Some(raw)).is_err(),
                "raw={raw:?} 不应被接受"
            );
        }
    }

    #[test]
    fn generate_station_no_matches_documented_format() {
        let now = Utc.with_ymd_and_hms(2026, 12, 18, 8, 0, 0).unwrap();
        let no = generate_station_no(now);
        assert!(no.starts_with("WS20261218"), "got {no}");
        assert_eq!(no.len(), 2 + 8 + 4, "got {no}");
        assert!(no[10..].chars().all(|c| c.is_ascii_digit()), "got {no}");
    }

    #[test]
    fn generate_station_no_is_randomized_within_day() {
        let now = Utc.with_ymd_and_hms(2026, 12, 18, 8, 0, 0).unwrap();
        let set: std::collections::BTreeSet<String> =
            (0..64).map(|_| generate_station_no(now)).collect();
        assert!(set.len() > 1, "64 次生成只得到 1 个值，随机源异常");
    }
}
