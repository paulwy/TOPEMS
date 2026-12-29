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
use topems_shared_db::scope::ScopedTxn;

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

/// 可选 UUID 入参：空 / 全空白视为「不设置」，非法字符串必须报错。
/// 原实现用 `.and_then(|id| Uuid::parse_str(id).ok())`，非法值被静默当成 NULL。
fn parse_optional_uuid(raw: Option<&str>) -> std::result::Result<Option<Uuid>, &'static str> {
    match raw.map(str::trim) {
        None => Ok(None),
        Some(v) if v.is_empty() => Ok(None),
        Some(v) => match Uuid::parse_str(v) {
            Ok(u) => Ok(Some(u)),
            Err(_) => Err("ID 格式非法，需为 UUID"),
        },
    }
}

/// 可选 UUID 列表：逐个解析，任何一项非法即整体拒绝。
/// 原实现用 `filter_map(...ok())` 把坏 ID 悄悄丢掉，用户看到的设备集合会少几项。
fn parse_uuid_list(
    raw: Option<&Vec<String>>,
    field: &'static str,
) -> std::result::Result<Option<Vec<Uuid>>, String> {
    let Some(items) = raw else { return Ok(None) };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let v = item.trim();
        if v.is_empty() {
            continue;
        }
        match Uuid::parse_str(v) {
            Ok(u) => out.push(u),
            Err(_) => return Err(format!("{} 中存在非法 UUID: {}", field, item)),
        }
    }
    Ok(Some(out))
}

/// `mes.process_flows.capacity` 是 double precision 的产能值，负数 / NaN / ∞ 都不成立。
fn validate_capacity(raw: Option<f64>) -> std::result::Result<Option<f64>, &'static str> {
    match raw {
        None => Ok(None),
        Some(v) if !v.is_finite() => Err("产能必须是有限数值"),
        Some(v) if v < 0.0 => Err("产能不能为负数"),
        Some(v) => Ok(Some(v)),
    }
}

/// 步骤时长（float8）：标准工时与等待时间都不该是负数或 NaN。
fn validate_duration(
    raw: Option<f64>,
    field: &'static str,
) -> std::result::Result<Option<f64>, String> {
    match raw {
        None => Ok(None),
        Some(v) if !v.is_finite() => Err(format!("{} 必须是有限数值", field)),
        Some(v) if v < 0.0 => Err(format!("{} 不能为负数", field)),
        Some(v) => Ok(Some(v)),
    }
}

/// 读取某工艺流程下的步骤（含工序名与工位名）。详情、重排序回显、产能分析三处共用。
///
/// 原实现三份重复 SQL 都有两个问题：
/// 1. 只用 `pfs.flow_id = $1`，没有租户与父流程归属谓词 —— 而 RLS 策略对
///    `tenant_id IS NULL` 的行是放行的，这类历史行任何租户都能读到；
/// 2. `pp.process_name` / `ws.station_name` 直接解到 `String`（宏按底层列 NOT NULL 判定），
///    但 LEFT JOIN 没匹配到时会给出 NULL —— 未指派工位或工序的步骤整页 500。
///    这里改用运行时查询，缺失一律按 Option 处理。
async fn load_flow_steps(
    scope: &mut ScopedTxn<'_>,
    flow_id: Uuid,
    tenant_id: Uuid,
) -> sqlx::Result<Vec<ProcessFlowStepResponse>> {
    let rows = sqlx::query(
        r#"
        SELECT
            pfs.id, pfs.flow_id, pfs.process_id, pfs.sequence,
            pfs.work_station_id, pfs.equipment_ids,
            pfs.standard_time, pfs.wait_time, pfs.transfer_time,
            pfs.quality_check_required, pfs.description, pfs.created_at,
            pp.process_name, pp.process_code,
            ws.station_name
        FROM mes.process_flow_steps pfs
        JOIN mes.process_flows pf ON pf.id = pfs.flow_id
            AND pf.tenant_id = $2::uuid AND pf.deleted_at IS NULL
        LEFT JOIN mes.production_processes pp ON pfs.process_id = pp.id
            AND pp.tenant_id = $2::uuid AND pp.deleted_at IS NULL
        LEFT JOIN mes.work_stations ws ON pfs.work_station_id = ws.id
            AND ws.tenant_id = $2::uuid AND ws.deleted_at IS NULL
        WHERE pfs.flow_id = $1 AND pfs.deleted_at IS NULL
        ORDER BY pfs.sequence ASC, pfs.id ASC
        "#,
    )
    .bind(flow_id)
    .bind(tenant_id)
    .fetch_all(&mut *scope)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let id: Uuid = row.try_get("id")?;
        let flow_id: Uuid = row.try_get("flow_id")?;
        let sequence: i32 = row.try_get("sequence")?;
        let process_id: Option<Uuid> = row.try_get("process_id")?;
        let work_station_id: Option<Uuid> = row.try_get("work_station_id")?;
        let equipment_ids: Option<Vec<Uuid>> = row.try_get("equipment_ids")?;
        let standard_time: Option<f64> = row.try_get("standard_time")?;
        let wait_time: Option<f64> = row.try_get("wait_time")?;
        let transfer_time: Option<String> = row.try_get("transfer_time")?;
        let quality_check_required: Option<bool> = row.try_get("quality_check_required")?;
        let description: Option<String> = row.try_get("description")?;
        let created_at: Option<DateTime<Utc>> = row.try_get("created_at")?;
        let process_name: Option<String> = row.try_get("process_name")?;
        let process_code: Option<String> = row.try_get("process_code")?;
        let station_name: Option<String> = row.try_get("station_name")?;

        out.push(ProcessFlowStepResponse {
            id: id.to_string(),
            flow_id: flow_id.to_string(),
            process_id: process_id.map(|u| u.to_string()).unwrap_or_default(),
            process_name: process_name.unwrap_or_default(),
            process_code: process_code.unwrap_or_default(),
            sequence,
            work_station_id: work_station_id.map(|u| u.to_string()),
            work_station_name: station_name,
            equipment_ids: Some(
                serde_json::to_string(&equipment_ids.unwrap_or_default()).unwrap_or_default(),
            ),
            standard_time,
            wait_time,
            transfer_time,
            quality_check_required,
            description,
            created_at: created_at.unwrap_or_else(Utc::now),
        });
    }
    Ok(out)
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
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/process-flows",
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
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
        return e;
    }

    // page=0 / 负数会让 offset 变负，PostgreSQL 直接抛 "OFFSET must not be negative"；
    // page_size 无上限则可被拉成全表扫描。
    let page = query.page.unwrap_or(1).max(1) as i64;
    let page_size = query.page_size.unwrap_or(10).clamp(1, 200) as i64;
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
    // status 原来原样下传：传 "bogus" 只会得到空列表，看不出是参数非法
    let status: Option<String> = match query.status.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() => match normalize_process_flow_status(raw) {
            Some(v) => Some(v.to_string()),
            None => {
                return ApiResponse::bad_request(
                    "无效的工艺流程状态，允许值: active/inactive/archived",
                )
            }
        },
        _ => None,
    };
    let search: Option<String> = query
        .search
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s));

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
        LEFT JOIN mes.process_routes pr ON pf.route_id = pr.id
            AND pr.tenant_id = $1::uuid AND pr.deleted_at IS NULL"#,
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
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/process-flows/{id}",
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
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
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

    // 原来只按 id 查、只有 deleted_at 谓词，没有 tenant_id：RLS 策略里对 tenant_id IS NULL
    // 的历史行是放行的，所以这类行任何租户都能读到。改用运行时查询补租户谓词，
    // 顺带把 route 的 join 也限定到本租户与未删除。
    let tenant_id = get_tenant_id(&claims);
    let result = sqlx::query(
        r#"
        SELECT
            pf.id, pf.code, pf.name, pf.description, pf.version, pf.status,
            pf.route_id, pf.production_line, pf.capacity, pf.unit,
            pf.created_at, pf.updated_at,
            pr.route_name
        FROM mes.process_flows pf
        LEFT JOIN mes.process_routes pr ON pf.route_id = pr.id
            AND pr.tenant_id = $2::uuid AND pr.deleted_at IS NULL
        WHERE pf.id = $1 AND pf.tenant_id = $2::uuid AND pf.deleted_at IS NULL
        "#,
    )
    .bind(uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let row = match result {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("工艺流程不存在"),
        Err(e) => {
            tracing::error!("Failed to get process flow: {}", e);
            return ApiResponse::server_error("获取工艺流程失败");
        }
    };

    let id: Uuid = match row.try_get("id") {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("解析工艺流程 ID 失败: {}", e);
            return ApiResponse::server_error("获取工艺流程失败");
        }
    };
    let code: String = row.try_get("code").unwrap_or_default();
    let name: String = row.try_get("name").unwrap_or_default();
    let status: Option<String> = row.try_get("status").ok().flatten();
    let route_id: Option<Uuid> = row.try_get("route_id").ok().flatten();

    ApiResponse::success(
        ProcessFlowResponse {
            id: id.to_string(),
            code,
            name,
            description: row
                .try_get::<Option<String>, _>("description")
                .ok()
                .flatten(),
            version: row.try_get::<Option<i32>, _>("version").ok().flatten(),
            status: status.unwrap_or_else(|| "active".to_string()),
            route_id: route_id.map(|u| u.to_string()),
            route_name: row
                .try_get::<Option<String>, _>("route_name")
                .ok()
                .flatten(),
            production_line: row
                .try_get::<Option<String>, _>("production_line")
                .ok()
                .flatten(),
            capacity: row.try_get::<Option<f64>, _>("capacity").ok().flatten(),
            unit: row.try_get::<Option<String>, _>("unit").ok().flatten(),
            created_at: row
                .try_get::<Option<DateTime<Utc>>, _>("created_at")
                .ok()
                .flatten()
                .unwrap_or_else(Utc::now),
            updated_at: row
                .try_get::<Option<DateTime<Utc>>, _>("updated_at")
                .ok()
                .flatten()
                .unwrap_or_else(Utc::now),
        },
        "获取工艺流程成功",
    )
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    post,
    path = "/api/mes/process-flows",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn create_process_flow(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(body): Json<CreateProcessFlowRequest>,
) -> ApiResponse<ProcessFlowResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    // route_id 原先是 `and_then(|id| Uuid::parse_str(id).ok())`：传一个非 UUID 的字符串
    // 会被静默当成「不关联路线」写进 NULL，用户看到的却是保存成功。
    let route_id = match parse_optional_uuid(body.route_id.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(msg),
    };
    let capacity = match validate_capacity(body.capacity) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(msg),
    };
    let unit = match normalize_process_flow_unit(body.unit.as_deref()) {
        Ok(v) => v,
        Err(hint) => return ApiResponse::bad_request(&hint),
    };
    let code = body.code.trim();
    let name = body.name.trim();
    if code.is_empty() {
        return ApiResponse::bad_request("工艺流程编码不能为空");
    }
    if name.is_empty() {
        return ApiResponse::bad_request("工艺流程名称不能为空");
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
            return ApiResponse::server_error("创建工艺流程失败");
        }
    };

    // code 上是 ux_process_flows_53e554_active（UNIQUE，条件 deleted_at IS NULL），
    // 原来直接 INSERT，撞码由数据库抛错后统一变成 500。这里先查一次给出明确原因。
    match sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM mes.process_flows WHERE code = $1 AND deleted_at IS NULL",
    )
    .bind(code)
    .fetch_one(&mut scope)
    .await
    {
        Ok(0) => {}
        Ok(_) => {
            return ApiResponse::conflict(&format!("工艺流程编码 {} 已被占用", code));
        }
        Err(e) => {
            tracing::error!("校验工艺流程编码唯一性失败: {}", e);
            return ApiResponse::server_error("创建工艺流程失败");
        }
    }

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
        code,
        name,
        body.description,
        body.version,
        route_id,
        body.production_line,
        capacity,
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
                    capacity: r.capacity,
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
    security(("BearerAuth" = ["mes:write"])),
    put,
    path = "/api/mes/process-flows/{id}",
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
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺流程ID");
        }
    };

    let route_id = match parse_optional_uuid(body.route_id.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(msg),
    };
    // 关键：这里必须是 Option<f64>。原实现把 None 折成 0.0 再 bind，
    // COALESCE($6, capacity) 永远命中 0.0 —— 每次保存只要没带 capacity，产能就被清零。
    let capacity = match validate_capacity(body.capacity) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(msg),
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
    .bind(
        body.name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    )
    .bind(body.description)
    .bind(body.version)
    .bind(route_id)
    .bind(body.production_line)
    .bind(capacity)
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
                    capacity: r.capacity,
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
    security(("BearerAuth" = ["mes:write"])),
    delete,
    path = "/api/mes/process-flows/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_process_flow(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<String>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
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

    // 先软删步骤再软删主表：原来只删主表，步骤成孤儿，
    // 且同 code 重建流程时旧步骤仍挂在新流程 id 下（id 变了所以看不到，但行一直留着）。
    let steps_result = sqlx::query(
        r#"
        UPDATE mes.process_flow_steps SET deleted_at = NOW()
        WHERE flow_id = $1 AND deleted_at IS NULL
        "#,
    )
    .bind(uuid)
    .execute(&mut scope)
    .await;
    if let Err(e) = steps_result {
        tracing::error!("软删工艺流程步骤失败: {}", e);
        return ApiResponse::server_error("删除工艺流程失败");
    }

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
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/process-flows/{id}/steps",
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
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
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

    let result = load_flow_steps(&mut scope, flow_uuid, get_tenant_id(&claims)).await;

    match result {
        Ok(step_responses) => ApiResponse::success(
            serde_json::json!({ "steps": step_responses }),
            "获取工艺步骤成功",
        ),
        Err(e) => {
            tracing::error!("Failed to get flow steps: {}", e);
            ApiResponse::server_error("获取工艺步骤失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    post,
    path = "/api/mes/process-flows/{id}/steps",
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
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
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

    // 非法的工作站 ID 原来被 filter_map 静默丢掉（写进去等于没指派），这里直接拒绝
    let work_station_uuid = match parse_optional_uuid(body.work_station_id.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(msg),
    };
    let equipment_ids = match parse_uuid_list(body.equipment_ids.as_ref(), "设备 ID") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    // standard_time / wait_time 列为 float8
    let standard_time = match validate_duration(body.standard_time, "标准工时") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let wait_time = match validate_duration(body.wait_time, "等待时间") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if body.sequence <= 0 {
        return ApiResponse::bad_request("工序序号必须大于 0");
    }
    // transfer_time 列为 text，原样绑定
    let transfer_time = body.transfer_time.as_deref();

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

    // 三个外键先校验归属：原来一个都不校验，传别的租户的 flow_id / process_id /
    // work_station_id 都能写进去，步骤于是挂到了别人的流程与主数据上。
    let flow_ok = match sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM mes.process_flows \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(flow_uuid)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await
    {
        Ok(c) => c > 0,
        Err(e) => {
            tracing::error!("校验工艺流程归属失败: {}", e);
            return ApiResponse::server_error("添加工艺步骤失败");
        }
    };
    if !flow_ok {
        return ApiResponse::not_found("工艺流程不存在或不属于当前租户");
    }

    // 工序名/编码在这里一次取回，既做归属校验，也用于回显，
    // 原来是在 INSERT 之后查、查不到就静默返回空名字。
    let process_info = match sqlx::query_as::<_, (String, String)>(
        "SELECT process_name, process_code FROM mes.production_processes \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(process_uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(Some(v)) => v,
        Ok(None) => return ApiResponse::bad_request("工序不存在或不属于当前租户"),
        Err(e) => {
            tracing::error!("校验工序归属失败: {}", e);
            return ApiResponse::server_error("添加工艺步骤失败");
        }
    };

    if let Some(station_id) = work_station_uuid {
        let station_ok = match sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM mes.work_stations \
             WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
        )
        .bind(station_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        {
            Ok(c) => c > 0,
            Err(e) => {
                tracing::error!("校验工位归属失败: {}", e);
                return ApiResponse::server_error("添加工艺步骤失败");
            }
        };
        if !station_ok {
            return ApiResponse::bad_request("工位不存在或不属于当前租户");
        }
    }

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
            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺步骤事务失败: {}", e);
                return ApiResponse::server_error("添加工艺步骤失败");
            }

            let (process_name, process_code) = process_info;
            ApiResponse::success(
                ProcessFlowStepResponse {
                    id: s.id.to_string(),
                    flow_id: s.flow_id.to_string(),
                    process_id: s.process_id.map(|u| u.to_string()).unwrap_or_default(),
                    process_name,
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
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/process-flows/{id}/steps/{step_id}",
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
    Path((id, step_id)): Path<(String, String)>,
    Json(body): Json<UpdateProcessFlowStepRequest>,
) -> ApiResponse<ProcessFlowStepResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    // 路径里的流程 id 必须解析并参与校验，原来直接丢弃（`_id`）
    let flow_uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺流程ID");
        }
    };
    let step_uuid = match Uuid::parse_str(&step_id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的步骤ID");
        }
    };

    let work_station_uuid = match parse_optional_uuid(body.work_station_id.as_deref()) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(msg),
    };
    let equipment_ids = match parse_uuid_list(body.equipment_ids.as_ref(), "设备 ID") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let standard_time = match validate_duration(body.standard_time, "标准工时") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let wait_time = match validate_duration(body.wait_time, "等待时间") {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if let Some(sequence) = body.sequence {
        if sequence <= 0 {
            return ApiResponse::bad_request("工序序号必须大于 0");
        }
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
            return ApiResponse::server_error("更新工艺步骤失败");
        }
    };

    // 关键：路径里的流程 id 原来被忽略（`Path((_id, step_id))`），UPDATE 只按 step_id 定位，
    // 也没有租户谓词 —— 拿到任意一个步骤 id 就能跨流程、跨租户改它。
    // 这里要求「步骤属于该流程 + 流程属于本租户」，两者同时成立才允许更新。
    let result = sqlx::query_as::<_, FlowStepRow>(
        r#"
        UPDATE mes.process_flow_steps AS pfs
        SET
            sequence = COALESCE($1::int4, sequence),
            work_station_id = COALESCE($2::uuid, work_station_id),
            equipment_ids = COALESCE($3::uuid[], equipment_ids),
            standard_time = COALESCE($4::float8, standard_time),
            wait_time = COALESCE($5::float8, wait_time),
            transfer_time = COALESCE(NULLIF($6, ''), transfer_time),
            quality_check_required = COALESCE($7, quality_check_required),
            description = COALESCE($8, pfs.description)
        FROM mes.process_flows pf
        WHERE pfs.id = $9
          AND pfs.flow_id = $10
          AND pf.id = pfs.flow_id
          AND pf.tenant_id = $11::uuid
          AND pf.deleted_at IS NULL
          AND pfs.deleted_at IS NULL
        RETURNING pfs.id, pfs.flow_id, pfs.process_id, pfs.sequence,
            pfs.work_station_id, pfs.equipment_ids,
            pfs.standard_time, pfs.wait_time, pfs.transfer_time::text AS transfer_time,
            pfs.quality_check_required, pfs.description, pfs.created_at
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
    .bind(flow_uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(s)) => {
            // 工序名按租户 + 未删除取；取不到只影响回显，不阻断保存
            let process_info = match s.process_id {
                Some(pid) => {
                    match sqlx::query_as::<_, (String, String)>(
                        "SELECT process_name, process_code FROM mes.production_processes \
                         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
                    )
                    .bind(pid)
                    .bind(tenant_id)
                    .fetch_optional(&mut scope)
                    .await
                    {
                        Ok(v) => v,
                        Err(e) => {
                            tracing::error!("回填工序信息失败: {}", e);
                            None
                        }
                    }
                }
                None => None,
            };
            let (process_name, process_code) = process_info.unwrap_or_default();

            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺步骤事务失败: {}", e);
                return ApiResponse::server_error("更新工艺步骤失败");
            }

            ApiResponse::success(
                ProcessFlowStepResponse {
                    id: s.id.to_string(),
                    flow_id: s.flow_id.to_string(),
                    process_id: s.process_id.map(|u| u.to_string()).unwrap_or_default(),
                    process_name,
                    process_code,
                    sequence: s.sequence,
                    work_station_id: s.work_station_id.map(|u| u.to_string()),
                    work_station_name: None,
                    equipment_ids: Some(
                        serde_json::to_string(&s.equipment_ids.unwrap_or_default())
                            .unwrap_or_default(),
                    ),
                    standard_time: s.standard_time,
                    wait_time: s.wait_time,
                    transfer_time: s.transfer_time,
                    quality_check_required: s.quality_check_required,
                    description: s.description,
                    created_at: s.created_at.unwrap_or_else(Utc::now),
                },
                "更新工艺步骤成功",
            )
        }
        Ok(None) => ApiResponse::not_found("工艺步骤不存在或不属于该工艺流程"),
        Err(e) => {
            tracing::error!("Failed to update flow step: {}", e);
            ApiResponse::server_error("更新工艺步骤失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    delete,
    path = "/api/mes/process-flows/{id}/steps/{step_id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn remove_flow_step(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path((id, step_id)): Path<(String, String)>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    let flow_uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的工艺流程ID");
        }
    };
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

    // 原来是 `DELETE ... WHERE id = $1`：没有租户、没有 flow_id，拿到任意 uuid 就能硬删别人的步骤；
    // 而且不判断影响行数，删不存在的也返回成功。改为软删（表已有 deleted_at），
    // 并要求步骤属于该流程、流程属于当前租户。
    let result = sqlx::query(
        r#"
        UPDATE mes.process_flow_steps AS pfs
        SET deleted_at = NOW(), updated_at = NOW()
        FROM mes.process_flows pf
        WHERE pfs.id = $1
          AND pfs.flow_id = $2
          AND pf.id = pfs.flow_id
          AND pf.tenant_id = $3::uuid
          AND pf.deleted_at IS NULL
          AND pfs.deleted_at IS NULL
        "#,
    )
    .bind(step_uuid)
    .bind(flow_uuid)
    .bind(get_tenant_id(&claims))
    .execute(&mut scope)
    .await;

    match result {
        Ok(done) if done.rows_affected() > 0 => {
            if let Err(e) = scope.commit().await {
                tracing::error!("提交工艺步骤事务失败: {}", e);
                return ApiResponse::server_error("删除工艺步骤失败");
            }
            ApiResponse::success(step_id, "删除工艺步骤成功")
        }
        Ok(_) => ApiResponse::not_found("工艺步骤不存在或不属于该工艺流程"),
        Err(e) => {
            tracing::error!("Failed to remove flow step: {}", e);
            ApiResponse::server_error("删除工艺步骤失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/process-flows/{id}/steps/reorder",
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
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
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

    if body.step_ids.is_empty() {
        return ApiResponse::bad_request("步骤列表不能为空");
    }

    let tenant_id = get_tenant_id(&claims);

    // 该流程当前的有效步骤集合（JOIN 父流程承载租户归属，历史 tenant_id 为 NULL 的步骤也覆盖到）
    let existing: Vec<Uuid> = match sqlx::query_scalar(
        r#"
        SELECT pfs.id
        FROM mes.process_flow_steps pfs
        JOIN mes.process_flows pf ON pf.id = pfs.flow_id
            AND pf.tenant_id = $2::uuid AND pf.deleted_at IS NULL
        WHERE pfs.flow_id = $1 AND pfs.deleted_at IS NULL
        "#,
    )
    .bind(flow_uuid)
    .bind(tenant_id)
    .fetch_all(&mut tx)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("读取流程步骤集合失败: {}", e);
            return ApiResponse::server_error("重排序工艺流程步骤失败");
        }
    };
    if existing.is_empty() {
        return ApiResponse::not_found("工艺流程不存在或没有可排序的步骤");
    }

    // 请求里的 step_ids 必须与该流程现有步骤集合完全一致：
    // 少了会留下重复 sequence（表上没有 (flow_id, sequence) 唯一约束），
    // 多了会把别的流程的步骤写进来。
    let mut want = body.step_ids.clone();
    if want.iter().collect::<std::collections::HashSet<_>>().len() != want.len() {
        return ApiResponse::bad_request("步骤列表存在重复项");
    }
    let mut have = existing.clone();
    want.sort_unstable();
    have.sort_unstable();
    if want != have {
        return ApiResponse::bad_request("步骤列表与当前工艺流程的步骤不一致，请刷新后重试");
    }

    let mut write_error: Option<sqlx::Error> = None;
    for (idx, step_uuid) in body.step_ids.iter().enumerate() {
        match sqlx::query(
            r#"
            UPDATE mes.process_flow_steps
            SET sequence = $1, updated_at = NOW()
            WHERE id = $2 AND flow_id = $3 AND deleted_at IS NULL
            "#,
        )
        .bind((idx + 1) as i32)
        .bind(step_uuid)
        .bind(flow_uuid)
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

    match load_flow_steps(&mut scope, flow_uuid, tenant_id).await {
        Ok(step_responses) => ApiResponse::success(
            serde_json::json!({ "steps": step_responses }),
            "重排序工艺流程步骤成功",
        ),
        Err(e) => {
            tracing::error!("Failed to fetch reordered steps: {}", e);
            ApiResponse::server_error("获取重排序后的步骤失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/process-flows/{id}/capacity",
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
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationRead).await {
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

    // 单班可用工时与有效作业系数（口径见 PR 说明，当前未做成参数）
    const SHIFT_MINUTES: f64 = 480.0;
    const EFFECTIVE_FACTOR: f64 = 0.85;

    let steps_result = sqlx::query(
        r#"
        SELECT
            pfs.id, pfs.sequence, pfs.standard_time,
            pp.process_name
        FROM mes.process_flow_steps pfs
        JOIN mes.process_flows pf ON pf.id = pfs.flow_id
            AND pf.tenant_id = $2::uuid AND pf.deleted_at IS NULL
        LEFT JOIN mes.production_processes pp ON pfs.process_id = pp.id
            AND pp.tenant_id = $2::uuid AND pp.deleted_at IS NULL
        WHERE pfs.flow_id = $1 AND pfs.deleted_at IS NULL
        ORDER BY pfs.sequence ASC
        "#,
    )
    .bind(flow_uuid)
    .bind(get_tenant_id(&claims))
    .fetch_all(&mut scope)
    .await;

    let step_rows = match steps_result {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to get flow steps: {}", e);
            return ApiResponse::server_error("产能分析失败");
        }
    };

    // 逐列取，缺工序名时给占位名而不是整页 500
    let mut step_times: Vec<(String, Option<f64>)> = Vec::with_capacity(step_rows.len());
    for row in &step_rows {
        let name: Option<String> = match row.try_get("process_name") {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("解码工序名失败: {}", e);
                return ApiResponse::server_error("产能分析失败");
            }
        };
        let standard_time: Option<f64> = match row.try_get("standard_time") {
            Ok(v) => v,
            Err(e) => {
                tracing::error!("解码标准工时失败: {}", e);
                return ApiResponse::server_error("产能分析失败");
            }
        };
        step_times.push((
            name.filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| "未命名工序".to_string()),
            standard_time,
        ));
    }

    // 未设置标准工时的步骤按「缺失」跳过求和，不再当 0 计入 —— 那会把产能算高。
    let total_time: f64 = step_times
        .iter()
        .filter_map(|(_, t)| *t)
        .filter(|t| *t > 0.0)
        .sum();

    // capacity 列是 double precision，直接取，不再走 String 往返
    let flow_capacity = flow.capacity.unwrap_or(0.0);
    let theoretical_capacity = if total_time > 0.0 {
        SHIFT_MINUTES / total_time
    } else {
        0.0
    };

    let effective_capacity = theoretical_capacity * EFFECTIVE_FACTOR;
    let utilization_rate = if theoretical_capacity > 0.0 && flow_capacity > 0.0 {
        (flow_capacity / theoretical_capacity) * 100.0
    } else {
        0.0
    };

    let mut by_step: Vec<StepCapacity> = Vec::with_capacity(step_times.len());
    let mut bottleneck: Option<BottleneckStep> = None;
    let mut max_utilization = 0.0;

    for (step_name, standard_time) in &step_times {
        // 工时缺失或非正数：该步骤产能未知，给 0 且不参与瓶颈判定
        let step_capacity = match standard_time {
            Some(t) if *t > 0.0 => SHIFT_MINUTES / *t,
            _ => 0.0,
        };
        let step_utilization = if step_capacity > 0.0 && flow_capacity > 0.0 {
            (flow_capacity / step_capacity) * 100.0
        } else {
            0.0
        };

        if step_utilization > max_utilization {
            max_utilization = step_utilization;
            bottleneck = Some(BottleneckStep {
                step_name: step_name.clone(),
                utilization_rate: step_utilization,
            });
        }

        by_step.push(StepCapacity {
            step_name: step_name.clone(),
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
mod parse_tests {
    use super::{parse_optional_uuid, parse_uuid_list, validate_capacity, validate_duration};

    const VALID: &str = "3f2504e0-4f89-11d3-9a0c-0305e82c3301";

    #[test]
    fn optional_uuid_rejects_invalid_instead_of_nulling() {
        // 空串与空白按「不设置」处理
        assert_eq!(parse_optional_uuid(None), Ok(None));
        assert_eq!(parse_optional_uuid(Some("   ")), Ok(None));
        // 合法值正常解析
        assert!(parse_optional_uuid(Some(VALID))
            .unwrap_or_else(|e| panic!("{e}"))
            .is_some());
        // 非法值必须报错，不能像原来那样静默变成 NULL
        assert!(parse_optional_uuid(Some("not-a-uuid")).is_err());
    }

    #[test]
    fn uuid_list_keeps_all_or_fails() {
        let ok = vec![VALID.to_string(), "  ".to_string()];
        let parsed = parse_uuid_list(Some(&ok), "设备 ID").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(parsed.map(|v| v.len()), Some(1));

        // 混入一个非法值：整体拒绝，不静默丢项
        let bad = vec![VALID.to_string(), "oops".to_string()];
        assert!(parse_uuid_list(Some(&bad), "设备 ID").is_err());
        assert_eq!(parse_uuid_list(None, "设备 ID"), Ok(None));
    }

    #[test]
    fn capacity_rejects_negative_and_non_finite() {
        assert_eq!(validate_capacity(None), Ok(None));
        assert_eq!(validate_capacity(Some(0.0)), Ok(Some(0.0)));
        assert!(validate_capacity(Some(-1.0)).is_err());
        assert!(validate_capacity(Some(f64::NAN)).is_err());
        assert!(validate_capacity(Some(f64::INFINITY)).is_err());
    }

    #[test]
    fn duration_rejects_negative_and_nan() {
        assert_eq!(validate_duration(None, "标准工时"), Ok(None));
        assert_eq!(validate_duration(Some(1.5), "标准工时"), Ok(Some(1.5)));
        assert!(validate_duration(Some(-0.1), "标准工时").is_err());
        assert!(validate_duration(Some(f64::NAN), "等待时间").is_err());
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
