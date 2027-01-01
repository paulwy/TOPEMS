//! Equipment handlers

use axum::{
    extract::Extension,
    extract::Path,
    extract::Query,
    extract::State,
    http::HeaderMap,
    routing::{get, post, put},
    Json, Router,
};
use chrono::{DateTime, Datelike, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::BigDecimal;
use sqlx::{types::Uuid, Row};
use std::str::FromStr;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::get_tenant_id_from_claims as get_tenant_id;
use topems_shared_auth::middleware::require_tenant;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_db::decimal::big_decimal_to_f64_opt;

use crate::modules::equipment_inspection_status::EquipmentInspectionStatus;
use crate::modules::equipment_maintenance_status::EquipmentMaintenanceStatus;
use crate::modules::equipment_status::EquipmentStatus;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/equipment", get(list_equipment).post(create_equipment))
        .route("/equipment/statistics", get(get_equipment_statistics))
        .route(
            "/equipment/{id}",
            get(get_equipment)
                .put(update_equipment)
                .delete(delete_equipment),
        )
        .route("/equipment/{id}/maintenance", post(maintenance_equipment))
        .route(
            "/inspections",
            get(list_inspections).post(create_inspection),
        )
        .route(
            "/maintenances",
            get(list_maintenances).post(create_maintenance),
        )
        .route("/maintenances/{id}/status", put(update_maintenance_status))
        // 前端契约兜底：模板带可选路径段 — 待上游支持
        .route("/inspections/{_id}", get(list_inspections_alias))
        .route("/maintenances/{_id}", get(list_maintenances_alias))
}

// ==================== Data Types ====================

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ListEquipmentQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    status: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateEquipmentRequest {
    pub equipment_no: Option<String>,
    pub name: String,
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub location: Option<String>,
    pub purchase_date: Option<chrono::NaiveDate>,
    pub warranty_expiry_date: Option<chrono::NaiveDate>,
    pub maintenance_frequency_days: Option<i32>,
    pub status: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateEquipmentRequest {
    pub name: Option<String>,
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub location: Option<String>,
    pub status: Option<String>,
    pub purchase_date: Option<chrono::NaiveDate>,
    pub warranty_expiry_date: Option<chrono::NaiveDate>,
    pub maintenance_frequency_days: Option<i32>,
    pub last_maintenance_date: Option<chrono::NaiveDate>,
    pub next_maintenance_date: Option<chrono::NaiveDate>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EquipmentResponse {
    pub id: String,
    pub equipment_no: String,
    pub code: String,
    pub name: String,
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub status: String,
    pub location: Option<String>,
    pub purchase_date: Option<String>,
    pub warranty_expiry_date: Option<String>,
    pub maintenance_frequency_days: i32,
    pub last_maintenance_date: Option<String>,
    pub next_maintenance_date: Option<String>,
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ListEquipmentResponse {
    pub equipments: Vec<EquipmentResponse>,
    pub total: i64,
    pub page: i32,
    pub page_size: i32,
}

fn naive_to_utc(dt: Option<DateTime<Utc>>) -> DateTime<Utc> {
    dt.unwrap_or_else(Utc::now)
}

/// 分页归一：page 落在 1..=100000，page_size 落在 1..=200，offset 用 i64 计算，
/// 避免 `page=-1` / `page_size=10000000` 让 `(page-1)*page_size` 溢出或全表扫描。
fn normalize_page(page: Option<i64>) -> i64 {
    page.unwrap_or(1).clamp(1, 100_000)
}

fn normalize_page_size(page_size: Option<i64>) -> i64 {
    page_size.unwrap_or(10).clamp(1, 200)
}

fn page_offset(page: i64, page_size: i64) -> i64 {
    page.saturating_sub(1).saturating_mul(page_size)
}

/// 必填文本：去空白后必须非空，超长拒绝（避免 varchar 截断报错打成 500）。
fn require_text<'a>(value: &'a str, field: &str, max_chars: usize) -> Result<&'a str, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(format!("{field}不能为空"));
    }
    if trimmed.chars().count() > max_chars {
        return Err(format!("{field}长度不能超过 {max_chars} 个字符"));
    }
    Ok(trimmed)
}

/// 可选文本：去空白后为空则视为未提供，超长拒绝。
fn optional_text(
    value: Option<&str>,
    field: &str,
    max_chars: usize,
) -> Result<Option<String>, String> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > max_chars {
        return Err(format!("{field}长度不能超过 {max_chars} 个字符"));
    }
    Ok(Some(trimmed.to_string()))
}

/// 唯一键冲突（23505）识别：撞号返回 409 而不是 500。
fn is_unique_violation(err: &sqlx::Error) -> bool {
    matches!(
        err,
        sqlx::Error::Database(db) if db.code().as_deref() == Some("23505")
    )
}

fn f64_to_big_decimal(f: Option<f64>) -> Option<BigDecimal> {
    f.and_then(|v| BigDecimal::from_str(&v.to_string()).ok())
}

fn naive_date_to_string(d: Option<chrono::NaiveDate>) -> Option<String> {
    d.map(|date| date.to_string())
}

fn datetime_to_string(dt: Option<DateTime<Utc>>) -> String {
    dt.map(|d| d.to_rfc3339()).unwrap_or_default()
}

fn row_to_equipment_response(r: &sqlx::postgres::PgRow) -> EquipmentResponse {
    EquipmentResponse {
        id: r.try_get::<Uuid, _>("id").unwrap_or_default().to_string(),
        equipment_no: r.try_get::<String, _>("equipment_no").unwrap_or_default(),
        code: r.try_get::<String, _>("equipment_no").unwrap_or_default(),
        name: r.try_get::<String, _>("name").unwrap_or_default(),
        model: r.try_get::<Option<String>, _>("model").ok().flatten(),
        manufacturer: r
            .try_get::<Option<String>, _>("manufacturer")
            .ok()
            .flatten(),
        status: r
            .try_get::<Option<String>, _>("status")
            .ok()
            .flatten()
            // 历史行可能是建表默认值 `available`，归一为 `idle` 后再下发，
            // 否则前端按枚举渲染会落到未知状态。
            .and_then(|raw| EquipmentStatus::normalize_db_str(&raw))
            .unwrap_or(EquipmentStatus::DEFAULT)
            .as_db_str()
            .to_string(),
        location: r.try_get::<Option<String>, _>("location").ok().flatten(),
        purchase_date: naive_date_to_string(
            r.try_get::<Option<chrono::NaiveDate>, _>("purchase_date")
                .ok()
                .flatten(),
        ),
        warranty_expiry_date: naive_date_to_string(
            r.try_get::<Option<chrono::NaiveDate>, _>("warranty_expiry_date")
                .ok()
                .flatten(),
        ),
        maintenance_frequency_days: r
            .try_get::<Option<i32>, _>("maintenance_frequency_days")
            .ok()
            .flatten()
            .unwrap_or(30),
        last_maintenance_date: naive_date_to_string(
            r.try_get::<Option<chrono::NaiveDate>, _>("last_maintenance_date")
                .ok()
                .flatten(),
        ),
        next_maintenance_date: naive_date_to_string(
            r.try_get::<Option<chrono::NaiveDate>, _>("next_maintenance_date")
                .ok()
                .flatten(),
        ),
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

// ==================== Equipment Handlers ====================

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/equipment",
    tag = "Equipment",
    params(
        ("page" = Option<i32>, Query, description = "页码"),
        ("page_size" = Option<i32>, Query, description = "每页数量"),
        ("search" = Option<String>, Query, description = "搜索关键词"),
        ("status" = Option<String>, Query, description = "状态过滤"),
    ),
    responses(
        (status = 200, description = "设备列表", body = ApiResponse<ListEquipmentResponse>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub async fn list_equipment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListEquipmentQuery>,
) -> ApiResponse<ListEquipmentResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentRead).await {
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
            return ApiResponse::server_error("获取设备列表失败");
        }
    };

    let page = normalize_page(query.page.map(i64::from));
    let page_size = normalize_page_size(query.page_size.map(i64::from));
    let offset = page_offset(page, page_size);

    // 固定占位符：$1 tenant、$2 status 取值集合、$3 search（三列共用）、$4/$5 LIMIT/OFFSET。
    let tenant_uuid = get_tenant_id(&claims);
    // 按状态过滤要命中该状态的库内全部取值（idle 还包含遗留值 available）
    let status: Option<Vec<String>> = match query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
    {
        Some(raw) => match EquipmentStatus::normalize_db_str(raw) {
            Some(status) => Some(
                status
                    .db_filter_values()
                    .iter()
                    .map(|v| (*v).to_string())
                    .collect(),
            ),
            None => {
                return ApiResponse::bad_request(
                    "设备状态非法，允许值: idle/running/maintenance/fault/scrapped",
                )
            }
        },
        None => None,
    };
    let search: Option<String> = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s));

    macro_rules! eq_where {
        () => {
            " WHERE tenant_id = $1::uuid \
             AND deleted_at IS NULL \
             AND ($2::text[] IS NULL OR status = ANY($2::text[])) \
             AND ($3::text IS NULL OR equipment_code ILIKE $3::text \
                             OR equipment_name ILIKE $3::text \
                             OR model ILIKE $3::text)"
        };
    }

    let count_sql = concat!("SELECT COUNT(*) as total FROM mes.equipment", eq_where!());

    let count_query = sqlx::query_scalar::<_, i64>(count_sql)
        .bind(tenant_uuid)
        .bind(status.as_ref())
        .bind(search.as_deref());

    let total: i64 = match count_query.fetch_one(&mut scope).await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count equipment: {}", e);
            return ApiResponse::server_error("获取设备列表失败");
        }
    };

    let fetch_sql = concat!(
        r#"
        SELECT 
            id, equipment_code AS equipment_no, equipment_name AS name, model, manufacturer,
            status, location, purchase_date, warranty_expiry_date,
            maintenance_frequency_days, last_maintenance_date, next_maintenance_date,
            description, created_at, updated_at
        FROM mes.equipment"#,
        eq_where!(),
        r#"
        ORDER BY created_at DESC, id DESC
        LIMIT $4 OFFSET $5
        "#
    );

    let fetch_query = sqlx::query(fetch_sql)
        .bind(tenant_uuid)
        .bind(status.as_ref())
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset);

    let equipment = match fetch_query.fetch_all(&mut scope).await {
        Ok(e) => e,
        Err(e) => {
            tracing::error!("Failed to fetch equipment: {}", e);
            return ApiResponse::server_error("获取设备列表失败");
        }
    };

    let equipment_list: Vec<EquipmentResponse> =
        equipment.iter().map(row_to_equipment_response).collect();

    ApiResponse::success(
        ListEquipmentResponse {
            equipments: equipment_list,
            total,
            page: page as i32,
            page_size: page_size as i32,
        },
        "获取设备列表成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/equipment",
    tag = "Equipment",
    request_body = CreateEquipmentRequest,
    responses(
        (status = 200, description = "设备创建成功", body = ApiResponse<EquipmentResponse>),
        (status = 400, description = "参数错误"),
        (status = 500, description = "服务器内部错误"),
    ),
)]
#[allow(clippy::as_conversions)]
pub async fn create_equipment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateEquipmentRequest>,
) -> ApiResponse<EquipmentResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentWrite).await {
        return e;
    }

    // mes.equipment.description 在生产库为 NOT NULL，缺少描述直接拒绝，避免落库时 23502 打成 500
    let Some(description) = req
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return ApiResponse::bad_request("设备描述不能为空");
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
            return ApiResponse::server_error("创建设备失败");
        }
    };

    let now = Utc::now();
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    // equipment_code 是 NOT NULL varchar(100)，空串会让「设备编号」这一业务主键形同虚设
    let name = match require_text(&req.name, "设备名称", 255) {
        Ok(v) => v.to_string(),
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let equipment_no = match req.equipment_no.as_deref() {
        Some(raw) => match require_text(raw, "设备编号", 100) {
            Ok(v) => v.to_string(),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => format!(
            "EQ{}{:06}",
            now.format("%Y%m%d"),
            rand::random::<u32>() % 1_000_000
        ),
    };
    let model = match optional_text(req.model.as_deref(), "规格型号", 100) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let manufacturer = match optional_text(req.manufacturer.as_deref(), "制造商", 255) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let location = match optional_text(req.location.as_deref(), "存放位置", 255) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

    let status = match req
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => EquipmentStatus::DEFAULT,
        Some(value) => match EquipmentStatus::from_db_str(value) {
            Some(status) => status,
            None => {
                return ApiResponse::bad_request(
                    "设备状态非法，允许值: idle/running/maintenance/fault/scrapped",
                )
            }
        },
    };

    // 维保周期必须为正：0/负数会让 next_maintenance_date 落在过去或当天，巡检队列恒为红
    let maintenance_frequency_days = req.maintenance_frequency_days.unwrap_or(30);
    if !(1..=3650).contains(&maintenance_frequency_days) {
        return ApiResponse::bad_request("维保周期天数需在 1 到 3650 之间");
    }
    // 以「今天」与「购买日」的较晚者为基准：几年前买的设备按购买日推进会把下次保养日算到过去
    let today = now.date_naive();
    let next_maintenance_base = req.purchase_date.filter(|d| *d > today).unwrap_or(today);
    let next_maintenance_date =
        next_maintenance_base + chrono::Duration::days(i64::from(maintenance_frequency_days));

    let result = sqlx::query(
        r#"
        INSERT INTO mes.equipment (
            equipment_code, equipment_no, equipment_name, model, manufacturer, status,
            location, purchase_date, warranty_expiry_date,
            maintenance_frequency_days, last_maintenance_date, next_maintenance_date,
            description, created_at, updated_at, tenant_id
        ) VALUES ($1::text, $1::text, $2, $3, $4, $5, $6, $7, $8, $9, NULL, $10, $11, $12, $12, $13)
        RETURNING
            id, equipment_code AS equipment_no, equipment_name AS name, model, manufacturer,
            status, location, purchase_date, warranty_expiry_date,
            maintenance_frequency_days, last_maintenance_date, next_maintenance_date,
            description, created_at, updated_at
        "#,
    )
    .bind(&equipment_no)
    .bind(&name)
    .bind(&model)
    .bind(&manufacturer)
    .bind(status.as_db_str())
    .bind(&location)
    .bind(req.purchase_date)
    .bind(req.warranty_expiry_date)
    .bind(maintenance_frequency_days)
    .bind(next_maintenance_date)
    .bind(description)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let row = match result {
        Ok(r) => r,
        Err(e) => {
            let _ = scope.rollback().await;
            // 设备编号在库内有唯一约束，撞号要给 409 让用户换号，而不是 500
            if is_unique_violation(&e) {
                return ApiResponse::conflict("设备编号已存在，请更换编号后重试");
            }
            tracing::error!("Failed to create equipment: {}", e);
            return ApiResponse::server_error("创建设备失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit equipment: {}", e);
        return ApiResponse::server_error("创建设备失败");
    }

    ApiResponse::success(row_to_equipment_response(&row), "设备创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/equipment/{id}",
    tag = "Equipment",
    params(
        ("id" = Uuid, Path, description = "设备ID"),
    ),
    responses(
        (status = 200, description = "设备详情", body = ApiResponse<EquipmentResponse>),
        (status = 404, description = "设备不存在"),
    ),
)]
pub async fn get_equipment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<EquipmentResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentRead).await {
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
            return ApiResponse::server_error("获取设备失败");
        }
    };

    let result = sqlx::query(
        r#"
        SELECT 
            id, equipment_code AS equipment_no, equipment_name AS name, model, manufacturer,
            status, location, purchase_date, warranty_expiry_date,
            maintenance_frequency_days, last_maintenance_date, next_maintenance_date,
            description, created_at, updated_at
        FROM mes.equipment
        WHERE id = $1
          AND tenant_id = $2::uuid
          AND deleted_at IS NULL
        "#,
    )
    .bind(id)
    .bind(get_tenant_id(&claims))
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch equipment: {}", e);
            return ApiResponse::server_error("获取设备失败");
        }
    };

    match result {
        Some(row) => ApiResponse::success(row_to_equipment_response(&row), "获取设备成功"),
        None => ApiResponse::not_found("设备不存在"),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:update"])),
    path = "/api/mes/equipment/{id}",
    tag = "Equipment",
    params(
        ("id" = Uuid, Path, description = "设备ID"),
    ),
    request_body = UpdateEquipmentRequest,
    responses(
        (status = 200, description = "设备更新成功", body = ApiResponse<EquipmentResponse>),
        (status = 404, description = "设备不存在"),
    ),
)]
pub async fn update_equipment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateEquipmentRequest>,
) -> ApiResponse<EquipmentResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentWrite).await {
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
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("更新设备失败");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let status = match req
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(value) => match EquipmentStatus::from_db_str(value) {
            Some(status) => Some(status),
            None => {
                return ApiResponse::bad_request(
                    "设备状态非法，允许值: idle/running/maintenance/fault/scrapped",
                )
            }
        },
    };
    let name = match req.name.as_deref() {
        Some(raw) => match require_text(raw, "设备名称", 255) {
            Ok(v) => Some(v.to_string()),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    // description 在库内 NOT NULL：传空串会被 COALESCE 静默忽略，改为明确拒绝
    let description = match req.description.as_deref() {
        Some(raw) => match require_text(raw, "设备描述", 2000) {
            Ok(v) => Some(v.to_string()),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => None,
    };
    // 型号/制造商与 create 同口径：trim 后空视为未提供，超列宽（model 100 / manufacturer 255，
    // 见 fixtures/full_schema_contract.sql:12121/12125）在入参处拒掉，避免 22001 打成 500。
    let model = match optional_text(req.model.as_deref(), "规格型号", 100) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let manufacturer = match optional_text(req.manufacturer.as_deref(), "制造商", 255) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if let Some(days) = req.maintenance_frequency_days {
        if !(1..=3650).contains(&days) {
            return ApiResponse::bad_request("维保周期天数需在 1 到 3650 之间");
        }
    }

    // 无论是否改状态都读当前态，限定未删除；报废为终态
    let current: Option<(Option<String>,)> = match sqlx::query_as(
        "SELECT status FROM mes.equipment WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::error!("查询设备当前状态失败: {}", e);
            return ApiResponse::server_error("更新设备失败");
        }
    };
    let Some((current_raw,)) = current else {
        return ApiResponse::not_found("设备不存在");
    };
    let Some(current_raw) = current_raw else {
        return ApiResponse::conflict("设备状态为空，需人工处理");
    };
    let Some(current_status) = EquipmentStatus::normalize_db_str(&current_raw) else {
        return ApiResponse::conflict("设备当前状态非法，需人工处理");
    };
    if let Some(target) = status {
        if !current_status.can_transition_to(target) {
            return ApiResponse::conflict("设备已报废，不允许恢复其它状态");
        }
    }

    let result = sqlx::query(
        r#"
        UPDATE mes.equipment SET
            equipment_name = COALESCE($2, equipment_name),
            model = COALESCE($3, model),
            manufacturer = COALESCE($4, manufacturer),
            status = COALESCE($5, status),
            location = COALESCE($6, location),
            purchase_date = COALESCE($7, purchase_date),
            warranty_expiry_date = COALESCE($8, warranty_expiry_date),
            maintenance_frequency_days = COALESCE($9, maintenance_frequency_days),
            last_maintenance_date = COALESCE($10, last_maintenance_date),
            next_maintenance_date = COALESCE($11, next_maintenance_date),
            description = COALESCE($12, description),
            updated_at = $13
        WHERE id = $1 AND tenant_id = $14::uuid AND status = $15 AND deleted_at IS NULL
        RETURNING 
            id, equipment_code AS equipment_no, equipment_name AS name, model, manufacturer,
            status, location, purchase_date, warranty_expiry_date,
            maintenance_frequency_days, last_maintenance_date, next_maintenance_date,
            description, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(&name)
    .bind(&model)
    .bind(&manufacturer)
    .bind(status.map(EquipmentStatus::as_db_str))
    .bind(&req.location)
    .bind(req.purchase_date)
    .bind(req.warranty_expiry_date)
    .bind(req.maintenance_frequency_days)
    .bind(req.last_maintenance_date)
    .bind(req.next_maintenance_date)
    .bind(&description)
    .bind(Utc::now())
    .bind(tenant_id)
    .bind(current_raw)
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to update equipment: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("更新设备失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit equipment update: {}", e);
        return ApiResponse::server_error("更新设备失败");
    }

    match result {
        Some(row) => ApiResponse::success(row_to_equipment_response(&row), "设备更新成功"),
        None => ApiResponse::conflict("设备状态已被并发修改，更新失败"),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["mes:delete"])),
    path = "/api/mes/equipment/{id}",
    tag = "Equipment",
    params(
        ("id" = Uuid, Path, description = "设备ID"),
    ),
    responses(
        (status = 200, description = "设备删除成功"),
        (status = 404, description = "设备不存在"),
    ),
)]
pub async fn delete_equipment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentWrite).await {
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
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("删除设备失败");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let result = sqlx::query(
        r#"
        UPDATE mes.equipment SET deleted_at = NOW()
        WHERE id = $1 AND tenant_id = $2::uuid
          AND status = ANY($3)
          AND deleted_at IS NULL
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .bind(EquipmentStatus::DELETABLE)
    .execute(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to delete equipment: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("删除设备失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit equipment delete: {}", e);
        return ApiResponse::server_error("删除设备失败");
    }

    if result.rows_affected() > 0 {
        ApiResponse::success(id.to_string(), "设备删除成功")
    } else {
        ApiResponse::conflict("设备不存在、已删除或非空闲状态；运行/保养/故障设备需先回到空闲")
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/equipment/{id}/maintenance",
    tag = "Equipment",
    params(
        ("id" = Uuid, Path, description = "设备ID"),
    ),
    responses(
        (status = 200, description = "设备维护成功", body = ApiResponse<EquipmentResponse>),
        (status = 404, description = "设备不存在"),
    ),
)]
pub async fn maintenance_equipment(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<EquipmentResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentWrite).await {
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
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("设备维护失败");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    let now = Utc::now();
    let today =
        chrono::NaiveDate::from_ymd_opt(now.year(), now.month(), now.day()).unwrap_or_default();
    // 维保周期取「设备阈值」设置（未配置时回落 30 天）
    let thresholds =
        crate::modules::module_settings::load(&mut scope, tenant_id, "equipment_threshold").await;
    let maintenance_interval_days =
        crate::modules::module_settings::get_i64(&thresholds, "maintenance_interval_days")
            .filter(|d| (1..=3650).contains(d))
            .unwrap_or(30);
    let next_maintenance_date = today + chrono::Duration::days(maintenance_interval_days);

    let result = sqlx::query(
        r#"
        UPDATE mes.equipment SET
            status = $5,
            last_maintenance_date = $2,
            next_maintenance_date = $3,
            updated_at = $4
        WHERE id = $1 AND tenant_id = $6::uuid AND status <> 'scrapped' AND deleted_at IS NULL
        RETURNING 
            id, equipment_code AS equipment_no, equipment_name AS name, model, manufacturer,
            status, location, purchase_date, warranty_expiry_date,
            maintenance_frequency_days, last_maintenance_date, next_maintenance_date,
            description, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(today)
    .bind(next_maintenance_date)
    .bind(now)
    .bind(EquipmentStatus::Maintenance.as_db_str())
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to maintain equipment: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("设备维护失败");
        }
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit equipment maintenance: {}", e);
        return ApiResponse::server_error("设备维护失败");
    }

    match result {
        Some(row) => ApiResponse::success(row_to_equipment_response(&row), "设备维护成功"),
        None => ApiResponse::conflict("设备不存在或已报废，不允许登记维护"),
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/equipment/statistics",
    tag = "Equipment",
    responses(
        (status = 200, description = "设备统计", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn get_equipment_statistics(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentRead).await {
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
            return ApiResponse::server_error("获取设备统计失败");
        }
    };

    let tenant_uuid = get_tenant_id(&claims);

    let stats = sqlx::query(
        r#"
        SELECT
            COUNT(*) as total_count,
            COUNT(*) FILTER (WHERE status = ANY($1::text[])) as idle_count,
            COUNT(*) FILTER (WHERE status = $2) as running_count,
            COUNT(*) FILTER (WHERE status = $3) as maintenance_count,
            COUNT(*) FILTER (WHERE status = $4) as fault_count,
            COUNT(*) FILTER (WHERE status = $5) as scrapped_count,
            COUNT(*) FILTER (WHERE next_maintenance_date IS NOT NULL AND next_maintenance_date <= CURRENT_DATE) as pending_maintenance_count
        FROM mes.equipment
        WHERE tenant_id = $6::uuid
          AND deleted_at IS NULL
        "#,
    )
    // 空闲项要同时统计遗留值 available，否则分项之和永远小于 total
    .bind(EquipmentStatus::Idle.db_filter_values())
    .bind(EquipmentStatus::Running.as_db_str())
    .bind(EquipmentStatus::Maintenance.as_db_str())
    .bind(EquipmentStatus::Fault.as_db_str())
    .bind(EquipmentStatus::Scrapped.as_db_str())
    .bind(tenant_uuid)
    .fetch_one(&mut scope)
    .await;

    let stats = match stats {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to get equipment statistics: {}", e);
            return ApiResponse::server_error("获取设备统计失败");
        }
    };

    ApiResponse::success(
        serde_json::json!({
            "total": stats.try_get::<i64, _>("total_count").unwrap_or(0),
            "in_use": stats.try_get::<i64, _>("running_count").unwrap_or(0),
            "idle": stats.try_get::<i64, _>("idle_count").unwrap_or(0),
            "maintenance": stats.try_get::<i64, _>("maintenance_count").unwrap_or(0),
            "fault": stats.try_get::<i64, _>("fault_count").unwrap_or(0),
            "scrapped": stats.try_get::<i64, _>("scrapped_count").unwrap_or(0),
            "total_value": 0,
            "monthly_inspections": 0,
            "monthly_maintenances": 0,
            "pending_repairs": stats.try_get::<i64, _>("pending_maintenance_count").unwrap_or(0),
        }),
        "获取设备统计成功",
    )
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ListMaintenancesParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub equipment_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateMaintenanceRecord {
    pub equipment_id: Uuid,
    pub maintenance_type: String,
    pub description: Option<String>,
    pub maintainer: String,
    pub start_time: String,
    pub end_time: Option<String>,
    pub cost: Option<f64>,
    pub result: Option<String>,
    pub status: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct UpdateMaintenanceStatus {
    pub status: String,
    pub result: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MaintenanceRecord {
    pub id: Uuid,
    pub equipment_id: Uuid,
    pub equipment_name: Option<String>,
    pub equipment_no: Option<String>,
    pub maintenance_type: String,
    pub description: Option<String>,
    pub maintainer: String,
    pub start_time: DateTime<Utc>,
    pub end_time: Option<DateTime<Utc>>,
    pub cost: Option<f64>,
    pub result: Option<String>,
    pub status: String,
    pub remarks: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/maintenances",
    tag = "Equipment",
    params(
        ("page" = Option<i64>, Query, description = "页码"),
        ("page_size" = Option<i64>, Query, description = "每页数量"),
        ("equipment_id" = Option<Uuid>, Query, description = "设备ID"),
    ),
    responses(
        (status = 200, description = "维护记录列表", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn list_maintenances(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ListMaintenancesParams>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentRead).await {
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
            return ApiResponse::server_error("获取维护记录列表失败");
        }
    };

    let tenant_id = get_tenant_id(&claims);
    let page = normalize_page(params.page);
    let page_size = normalize_page_size(params.page_size);
    let offset = page_offset(page, page_size);

    // 维护记录与设备都是租户数据：m 按自身 tenant_id/软删过滤，
    // 关联设备同样限定租户与软删，避免跨租户读设备名、或 LEFT JOIN 命中已删设备。
    let result = sqlx::query(
        r#"
        SELECT
            m.id, m.equipment_id, e.equipment_name as equipment_name, e.equipment_code as equipment_no,
            m.maintenance_type, m.description, m.maintainer,
            m.start_time, m.end_time, m.cost, m.result, m.status, m.remarks,
            m.created_at, m.updated_at
        FROM mes.equipment_maintenance_records m
        LEFT JOIN mes.equipment e
            ON m.equipment_id = e.id
           AND e.tenant_id = $4::uuid
           AND e.deleted_at IS NULL
        WHERE m.tenant_id = $4::uuid
          AND m.deleted_at IS NULL
          AND ($1::uuid IS NULL OR m.equipment_id = $1)
        ORDER BY m.created_at DESC, m.id DESC
        LIMIT $2 OFFSET $3
        "#,
    )
    .bind(params.equipment_id)
    .bind(page_size)
    .bind(offset)
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let records = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch maintenances: {}", e);
            return ApiResponse::server_error("获取维护记录列表失败");
        }
    };

    // LEFT JOIN 的设备列在设备不存在/已删/跨租户时为 NULL，必须按 Option 解码，
    // 否则整页列表因单行解码失败直接 500。
    let decoded: Result<Vec<MaintenanceRecord>, sqlx::Error> = records
        .into_iter()
        .map(|r| {
            Ok(MaintenanceRecord {
                id: r.try_get::<Uuid, _>("id")?,
                equipment_id: r.try_get::<Uuid, _>("equipment_id")?,
                equipment_name: r.try_get::<Option<String>, _>("equipment_name")?,
                equipment_no: r.try_get::<Option<String>, _>("equipment_no")?,
                maintenance_type: r.try_get::<String, _>("maintenance_type")?,
                description: r.try_get::<Option<String>, _>("description")?,
                maintainer: r.try_get::<String, _>("maintainer")?,
                start_time: r.try_get::<DateTime<Utc>, _>("start_time")?,
                end_time: r.try_get::<Option<DateTime<Utc>>, _>("end_time")?,
                cost: big_decimal_to_f64_opt(r.try_get::<Option<BigDecimal>, _>("cost")?),
                result: r.try_get::<Option<String>, _>("result")?,
                status: r.try_get::<String, _>("status")?,
                remarks: r.try_get::<Option<String>, _>("remarks")?,
                created_at: r.try_get::<DateTime<Utc>, _>("created_at")?,
                updated_at: r.try_get::<DateTime<Utc>, _>("updated_at")?,
            })
        })
        .collect();

    let maintenance_records = match decoded {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("Failed to decode maintenances: {}", e);
            return ApiResponse::server_error("获取维护记录列表失败");
        }
    };

    let total_result = sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*) FROM mes.equipment_maintenance_records
        WHERE tenant_id = $2::uuid
          AND deleted_at IS NULL
          AND ($1::uuid IS NULL OR equipment_id = $1)
        "#,
    )
    .bind(params.equipment_id)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    // 计数失败不能回落 0：前端会据此判断「无记录」并隐藏分页
    let total = match total_result {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count maintenances: {}", e);
            return ApiResponse::server_error("获取维护记录列表失败");
        }
    };

    ApiResponse::success(
        serde_json::json!({
            "items": maintenance_records,
            "total": total,
            "page": page,
            "page_size": page_size,
        }),
        "获取维护记录列表成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/maintenances",
    tag = "Equipment",
    request_body = CreateMaintenanceRecord,
    responses(
        (status = 200, description = "维护记录创建成功", body = ApiResponse<MaintenanceRecord>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn create_maintenance(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateMaintenanceRecord>,
) -> ApiResponse<MaintenanceRecord> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentWrite).await {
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
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("创建维护记录失败");
        }
    };

    let now = Utc::now();
    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let maintenance_type = match require_text(&req.maintenance_type, "维护类型", 50) {
        Ok(v) => v.to_string(),
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let maintainer = match require_text(&req.maintainer, "维护人", 255) {
        Ok(v) => v.to_string(),
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if let Some(cost) = req.cost {
        if !cost.is_finite() || cost < 0.0 {
            return ApiResponse::bad_request("维护费用必须为不小于 0 的数值");
        }
    }
    // 时间字段解析失败必须报错：静默回落到 now 会把记录时间写错，且无法被用户发现
    let start_time = match DateTime::parse_from_rfc3339(req.start_time.trim()) {
        Ok(dt) => dt.with_timezone(&Utc),
        Err(_) => return ApiResponse::bad_request("开始时间格式非法，需为 RFC3339 时间"),
    };
    let end_time = match req
        .end_time
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => None,
        Some(raw) => match DateTime::parse_from_rfc3339(raw) {
            Ok(dt) => Some(dt.with_timezone(&Utc)),
            Err(_) => return ApiResponse::bad_request("结束时间格式非法，需为 RFC3339 时间"),
        },
    };
    if let Some(end) = end_time {
        if end < start_time {
            return ApiResponse::bad_request("结束时间不能早于开始时间");
        }
    }
    let status = match req
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => EquipmentMaintenanceStatus::DEFAULT,
        Some(raw) => match EquipmentMaintenanceStatus::from_db_str(raw) {
            Some(status) => status,
            None => return ApiResponse::bad_request("无效的维护记录状态"),
        },
    };
    // description 在库内 NOT NULL：未填时落空串，避免 23502 打成 500
    let description = req
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_default();

    // 设备必须属于当前租户且未删除，否则记录会挂到不存在/他租户的设备上
    let equipment_snapshot = sqlx::query(
        r#"
        SELECT equipment_name, equipment_code
        FROM mes.equipment
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#,
    )
    .bind(req.equipment_id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let (equipment_name, equipment_code) = match equipment_snapshot {
        Ok(Some(row)) => (
            row.try_get::<String, _>("equipment_name").ok(),
            row.try_get::<String, _>("equipment_code").ok(),
        ),
        Ok(None) => return ApiResponse::not_found("设备不存在或不属于当前租户"),
        Err(e) => {
            tracing::error!("Failed to load equipment for maintenance: {}", e);
            return ApiResponse::server_error("创建维护记录失败");
        }
    };

    let insert_result = sqlx::query(
        r#"
        INSERT INTO mes.equipment_maintenance_records (
            equipment_id, equipment_code, equipment_name, maintenance_type, description, maintainer,
            start_time, end_time, cost, result, status, remarks, created_at, updated_at, tenant_id
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $13, $14)
        RETURNING
            id, equipment_id, maintenance_type, description, maintainer,
            start_time, end_time, cost, result, status, remarks, created_at, updated_at
        "#,
    )
    .bind(req.equipment_id)
    .bind(&equipment_code)
    .bind(&equipment_name)
    .bind(&maintenance_type)
    .bind(description)
    .bind(&maintainer)
    .bind(start_time)
    .bind(end_time)
    .bind(f64_to_big_decimal(req.cost))
    .bind(&req.result)
    .bind(status.as_db_str())
    .bind(&req.remarks)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let row = match insert_result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create maintenance: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("创建维护记录失败");
        }
    };

    // 逐列运行时解码：解码失败直接报错，不用空值兜出一个残缺对象
    macro_rules! decode {
        ($col:literal, $ty:ty) => {
            match row.try_get::<$ty, _>($col) {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("decode {} failed: {}", $col, e);
                    return ApiResponse::server_error("创建维护记录失败");
                }
            }
        };
    }
    let id: Uuid = decode!("id", Uuid);
    let equipment_id: Uuid = decode!("equipment_id", Uuid);
    let maintenance_type: String = decode!("maintenance_type", String);
    let description: String = decode!("description", String);
    let maintainer: String = decode!("maintainer", String);
    let start_time: DateTime<Utc> = decode!("start_time", DateTime<Utc>);
    let end_time: Option<DateTime<Utc>> = decode!("end_time", Option<DateTime<Utc>>);
    let cost: Option<BigDecimal> = decode!("cost", Option<BigDecimal>);
    let result_text: Option<String> = decode!("result", Option<String>);
    let status: String = decode!("status", String);
    let remarks: Option<String> = decode!("remarks", Option<String>);
    let created_at: DateTime<Utc> = decode!("created_at", DateTime<Utc>);
    let updated_at: DateTime<Utc> = decode!("updated_at", DateTime<Utc>);

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit maintenance record: {}", e);
        return ApiResponse::server_error("创建维护记录失败");
    }

    ApiResponse::success(
        MaintenanceRecord {
            id,
            equipment_id,
            equipment_name,
            equipment_no: equipment_code,
            maintenance_type,
            description: Some(description),
            maintainer,
            start_time,
            end_time,
            cost: big_decimal_to_f64_opt(cost),
            result: result_text,
            status,
            remarks,
            created_at,
            updated_at,
        },
        "维护记录创建成功",
    )
}

#[derive(sqlx::FromRow)]
struct MaintenanceStatusRow {
    id: Uuid,
    equipment_id: Uuid,
    maintenance_type: String,
    description: String,
    maintainer: String,
    start_time: DateTime<Utc>,
    end_time: Option<DateTime<Utc>>,
    cost: Option<BigDecimal>,
    result: Option<String>,
    status: String,
    remarks: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:update"])),
    path = "/api/mes/maintenances/{id}/status",
    tag = "Equipment",
    params(
        ("id" = Uuid, Path, description = "维护记录ID"),
    ),
    request_body = UpdateMaintenanceStatus,
    responses(
        (status = 200, description = "维护状态更新成功", body = ApiResponse<MaintenanceRecord>),
        (status = 404, description = "维护记录不存在"),
    ),
)]
pub async fn update_maintenance_status(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateMaintenanceStatus>,
) -> ApiResponse<MaintenanceRecord> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentWrite).await {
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
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("更新维护状态失败");
        }
    };

    let tenant_id = match crate::shared::permission::require_write_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let now = Utc::now();
    let target_status = match EquipmentMaintenanceStatus::from_db_str(&req.status) {
        Some(status) => status,
        None => return ApiResponse::bad_request("无效的维护记录状态"),
    };

    let current_status = sqlx::query_scalar::<_, String>(
        "SELECT status FROM mes.equipment_maintenance_records WHERE id = $1 AND tenant_id = $2::uuid",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    let current_status = match current_status {
        Ok(Some(raw)) => match EquipmentMaintenanceStatus::from_db_str(&raw) {
            Some(status) => status,
            None => return ApiResponse::conflict("维护记录状态不在规范集合内"),
        },
        Ok(None) => return ApiResponse::not_found("维护记录不存在"),
        Err(e) => {
            tracing::warn!("Failed to read maintenance status: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("更新维护状态失败");
        }
    };
    if let Err(msg) = current_status.can_transition_to(target_status) {
        return ApiResponse::bad_request(&msg);
    }

    let result = sqlx::query_as::<_, MaintenanceStatusRow>(
        r#"
        UPDATE mes.equipment_maintenance_records SET
            status = $2,
            result = COALESCE($3, result),
            updated_at = $4
        WHERE id = $1 AND tenant_id = $5::uuid AND status = $6
        RETURNING 
            id, equipment_id, maintenance_type, description, maintainer,
            start_time, end_time, cost, result, status, remarks, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(target_status.as_db_str())
    .bind(req.result)
    .bind(now)
    .bind(tenant_id)
    .bind(current_status.as_db_str())
    .fetch_optional(&mut scope)
    .await;

    let result = match result {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::conflict("维护记录状态已变化，请刷新后重试"),
        Err(e) => {
            tracing::warn!("Failed to update maintenance status: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("更新维护状态失败");
        }
    };

    // sqlx INSERT/UPDATE..RETURNING 列推断为 Option（离线缓存此前掩盖），值必在——解构归一
    let id = result.id;
    let equipment_id = result.equipment_id;
    let maintenance_type = result.maintenance_type;
    let description = result.description;
    let maintainer = result.maintainer;
    let start_time = result.start_time;
    let end_time = result.end_time;
    let status = result.status;
    let created_at = result.created_at;
    let updated_at = result.updated_at;

    // 关联设备同样限定租户：与 create_maintenance 保持同一口径，避免跨租户读出他租户设备名
    let equipment_name = sqlx::query_scalar!(
        "SELECT equipment_name FROM mes.equipment WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2::uuid",
        equipment_id,
        tenant_id,
    )
    .fetch_optional(&mut scope)
    .await
    .ok()
    .flatten();

    let equipment_no = sqlx::query_scalar!(
        "SELECT equipment_code FROM mes.equipment WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2::uuid",
        equipment_id,
        tenant_id,
    )
    .fetch_optional(&mut scope)
    .await
    .ok()
    .flatten();

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit maintenance status: {}", e);
        return ApiResponse::server_error("更新维护状态失败");
    }

    ApiResponse::success(
        MaintenanceRecord {
            id,
            equipment_id,
            equipment_name,
            equipment_no,
            maintenance_type,
            description: Some(description),
            maintainer,
            start_time,
            end_time,
            cost: big_decimal_to_f64_opt(result.cost),
            result: result.result,
            status,
            remarks: result.remarks,
            created_at,
            updated_at,
        },
        "维护状态更新成功",
    )
}

// ==================== Equipment Inspection Handlers ====================

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct ListInspectionsQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    equipment_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct CreateInspectionRequest {
    equipment_id: String,
    inspector: String,
    inspection_date: String,
    location: Option<String>,
    temperature: Option<f64>,
    vibration: Option<f64>,
    noiselevel: Option<f64>,
    status: Option<String>,
    items: Option<serde_json::Value>,
    abnormalities: Option<String>,
    remarks: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InspectionResponse {
    id: String,
    equipment_id: String,
    equipment_code: String,
    equipment_name: String,
    inspector: String,
    inspection_date: String,
    location: Option<String>,
    temperature: Option<f64>,
    vibration: Option<f64>,
    noiselevel: Option<f64>,
    status: String,
    items: Option<serde_json::Value>,
    abnormalities: Option<String>,
    remarks: Option<String>,
    created_at: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/inspections",
    tag = "Equipment",
    params(
        ("page" = Option<i32>, Query, description = "页码"),
        ("page_size" = Option<i32>, Query, description = "每页数量"),
        ("equipment_id" = Option<String>, Query, description = "设备ID"),
    ),
    responses(
        (status = 200, description = "点检记录列表", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
#[allow(clippy::as_conversions)]
pub async fn list_inspections(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListInspectionsQuery>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentRead).await {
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
            return ApiResponse::server_error("获取点检记录列表失败");
        }
    };

    let tenant_id = get_tenant_id(&claims);

    let page = normalize_page(query.page.map(i64::from));
    let page_size = normalize_page_size(query.page_size.map(i64::from));
    let offset = page_offset(page, page_size);

    let equipment_uuid = query
        .equipment_id
        .as_ref()
        .and_then(|id| Uuid::parse_str(id).ok());

    // 点检记录自身带 tenant_id 与 deleted_at：直接按自身列过滤。
    // 此前用 EXISTS 关联设备，导致设备一旦软删，其历史点检记录整体从列表消失。
    let count_result = sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*) FROM mes.equipment_inspections
        WHERE tenant_id = $2::uuid
          AND deleted_at IS NULL
          AND ($1::uuid IS NULL OR equipment_id = $1)
        "#,
    )
    .bind(equipment_uuid)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    let total: i64 = match count_result {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count inspections: {}", e);
            return ApiResponse::server_error("获取点检记录列表失败");
        }
    };

    let result = sqlx::query(
        r#"
        SELECT 
            ei.id, ei.equipment_id, ei.equipment_code, ei.equipment_name,
            ei.inspector, ei.inspection_date, ei.location,
            ei.temperature, ei.vibration, ei.noiselevel,
            ei.status, ei.items, ei.abnormalities, ei.remarks,
            ei.created_at
        FROM mes.equipment_inspections ei
        WHERE ei.tenant_id = $2::uuid
          AND ei.deleted_at IS NULL
          AND ($1::uuid IS NULL OR ei.equipment_id = $1)
        ORDER BY ei.created_at DESC, ei.id DESC
        LIMIT $3 OFFSET $4
        "#,
    )
    .bind(equipment_uuid)
    .bind(tenant_id)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    match result {
        Ok(rows) => {
            // 动态查询按运行时列类型解码：可空列（equipment_code/name、items、created_at）必须按 Option 取，
            // 否则设备被软删或历史行缺快照时整页报 500
            let decoded: Result<Vec<InspectionResponse>, sqlx::Error> = rows
                .into_iter()
                .map(|r| {
                    Ok(InspectionResponse {
                        id: r.try_get::<Uuid, _>("id")?.to_string(),
                        equipment_id: r.try_get::<Uuid, _>("equipment_id")?.to_string(),
                        equipment_code: r
                            .try_get::<Option<String>, _>("equipment_code")?
                            .unwrap_or_default(),
                        equipment_name: r
                            .try_get::<Option<String>, _>("equipment_name")?
                            .unwrap_or_default(),
                        inspector: r.try_get::<String, _>("inspector")?,
                        inspection_date: r.try_get::<String, _>("inspection_date")?,
                        location: r.try_get::<Option<String>, _>("location")?,
                        temperature: big_decimal_to_f64_opt(
                            r.try_get::<Option<BigDecimal>, _>("temperature")?,
                        ),
                        vibration: big_decimal_to_f64_opt(
                            r.try_get::<Option<BigDecimal>, _>("vibration")?,
                        ),
                        noiselevel: big_decimal_to_f64_opt(
                            r.try_get::<Option<BigDecimal>, _>("noiselevel")?,
                        ),
                        status: r
                            .try_get::<Option<String>, _>("status")?
                            .as_deref()
                            .and_then(EquipmentInspectionStatus::from_db_str)
                            .unwrap_or(EquipmentInspectionStatus::DEFAULT)
                            .as_db_str()
                            .to_string(),
                        items: r.try_get::<Option<serde_json::Value>, _>("items")?,
                        abnormalities: r.try_get::<Option<String>, _>("abnormalities")?,
                        remarks: r.try_get::<Option<String>, _>("remarks")?,
                        created_at: r
                            .try_get::<Option<DateTime<Utc>>, _>("created_at")?
                            .map(|d| d.to_rfc3339())
                            .unwrap_or_default(),
                    })
                })
                .collect();

            let inspections = match decoded {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("Failed to decode inspections: {}", e);
                    return ApiResponse::server_error("获取点检记录列表失败");
                }
            };

            ApiResponse::success(
                serde_json::json!({
                    "records": inspections,
                    "total": total,
                    "page": page,
                    "page_size": page_size,
                }),
                "获取点检记录列表成功",
            )
        }
        Err(e) => {
            tracing::error!("Failed to fetch inspections: {}", e);
            ApiResponse::server_error("获取点检记录列表失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/inspections",
    tag = "Equipment",
    request_body = CreateInspectionRequest,
    responses(
        (status = 200, description = "创建点检记录成功", body = ApiResponse<serde_json::Value>),
        (status = 500, description = "服务器内部错误"),
    ),
)]
pub async fn create_inspection(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(body): Json<CreateInspectionRequest>,
) -> ApiResponse<InspectionResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::EquipmentWrite).await {
        return e;
    }

    // equipment_inspections 是业务表：服务身份缺租户头同样 400，写路径必须有确定租户。
    let tenant_id = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match state.db.scope_with(txn).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("Failed to begin scope for create_inspection: {}", e);
            return ApiResponse::server_error("创建设备点检记录失败");
        }
    };

    let equipment_uuid = match Uuid::parse_str(&body.equipment_id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的设备ID");
        }
    };

    let inspector = match require_text(&body.inspector, "点检人", 128) {
        Ok(v) => v.to_string(),
        Err(msg) => return ApiResponse::bad_request(&msg),
    };

    // 设备必须存在且属于当前租户：此前查不到就静默落 NULL，点检记录会挂在不存在/他租户设备上
    let equipment_info = sqlx::query!(
        r#"SELECT equipment_code AS equipment_no, equipment_name AS name FROM mes.equipment WHERE deleted_at IS NULL AND id = $1 AND tenant_id = $2::uuid"#,
        equipment_uuid,
        tenant_id,
    )
    .fetch_optional(&mut scope)
    .await;

    let (equipment_code, equipment_name) = match equipment_info {
        Ok(Some(e)) => (e.equipment_no, e.name),
        Ok(None) => return ApiResponse::not_found("设备不存在或不属于当前租户"),
        Err(e) => {
            tracing::error!("Failed to load equipment for inspection: {}", e);
            return ApiResponse::server_error("创建设备点检记录失败");
        }
    };

    let temperature = body
        .temperature
        .and_then(|v| BigDecimal::from_str(&v.to_string()).ok());
    let vibration = body
        .vibration
        .and_then(|v| BigDecimal::from_str(&v.to_string()).ok());
    let noiselevel = body
        .noiselevel
        .and_then(|v| BigDecimal::from_str(&v.to_string()).ok());
    // 点检日期解析失败必须报错：静默改成 now 会让历史点检全部落在今天
    let inspection_date = match DateTime::parse_from_rfc3339(body.inspection_date.trim()) {
        Ok(dt) => dt.with_timezone(&Utc),
        Err(_) => return ApiResponse::bad_request("点检时间格式非法，需为 RFC3339 时间"),
    };
    let status = match body
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => EquipmentInspectionStatus::DEFAULT,
        Some(value) => match EquipmentInspectionStatus::from_db_str(value) {
            Some(status) => status,
            None => {
                return ApiResponse::bad_request("点检状态非法，允许值: normal/abnormal");
            }
        },
    };

    let result = sqlx::query_unchecked!(
        r#"
        INSERT INTO mes.equipment_inspections (
            equipment_id, equipment_code, equipment_name,
            inspector, inspection_date, location,
            temperature, vibration, noiselevel,
            status, items, abnormalities, remarks, tenant_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
        RETURNING *
        "#,
        equipment_uuid,
        equipment_code,
        equipment_name,
        inspector,
        inspection_date,
        body.location,
        temperature,
        vibration,
        noiselevel,
        status.as_db_str(),
        // items 是 jsonb 列：直接写 JSON 值，不能再 to_string() 包一层，否则库里存的是字符串字面量
        body.items,
        body.abnormalities,
        body.remarks,
        tenant_id,
    )
    .fetch_one(&mut scope)
    .await;

    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit inspection: {}", e);
            return ApiResponse::server_error("创建设备点检记录失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    match result {
        Ok(r) => ApiResponse::success(
            InspectionResponse {
                id: r.id.to_string(),
                equipment_id: r.equipment_id.to_string(),
                equipment_code: r.equipment_code.clone().unwrap_or_else(String::new),
                equipment_name: r.equipment_name.unwrap_or_default(),
                inspector: r.inspector,
                inspection_date: r.inspection_date,
                location: r.location,
                temperature: big_decimal_to_f64_opt(r.temperature),
                vibration: big_decimal_to_f64_opt(r.vibration),
                noiselevel: big_decimal_to_f64_opt(r.noiselevel),
                status: r
                    .status
                    .as_deref()
                    .and_then(EquipmentInspectionStatus::from_db_str)
                    .unwrap_or(EquipmentInspectionStatus::DEFAULT)
                    .as_db_str()
                    .to_string(),
                items: r.items,
                abnormalities: r.abnormalities,
                remarks: r.remarks,
                created_at: r.created_at.map(|d| d.to_rfc3339()).unwrap_or_default(),
            },
            "创建点检记录成功",
        ),
        Err(e) => {
            tracing::error!("Failed to create inspection: {}", e);
            ApiResponse::server_error("创建点检记录失败")
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use chrono::{NaiveDate, TimeZone};

    // ---- normalize_page / normalize_page_size / page_offset ----
    #[test]
    fn normalize_page_defaults_and_clamps() {
        assert_eq!(normalize_page(None), 1);
        assert_eq!(normalize_page(Some(0)), 1);
        assert_eq!(normalize_page(Some(-5)), 1);
        assert_eq!(normalize_page(Some(3)), 3);
        assert_eq!(normalize_page(Some(i64::MAX)), 100_000);
    }

    #[test]
    fn normalize_page_size_defaults_and_clamps() {
        assert_eq!(normalize_page_size(None), 10);
        assert_eq!(normalize_page_size(Some(0)), 1);
        assert_eq!(normalize_page_size(Some(-1)), 1);
        assert_eq!(normalize_page_size(Some(200)), 200);
        assert_eq!(normalize_page_size(Some(201)), 200);
        assert_eq!(normalize_page_size(Some(i64::MAX)), 200);
    }

    #[test]
    fn page_offset_does_not_overflow() {
        // 巨大页码不再溢出成负数 offset
        assert_eq!(page_offset(1, 10), 0);
        assert_eq!(page_offset(3, 20), 40);
        assert_eq!(page_offset(100_000, 200), 19_999_800);
        assert!(page_offset(i64::MAX, i64::MAX) >= 0);
    }

    // ---- require_text / optional_text ----
    #[test]
    fn require_text_trims_and_accepts() {
        assert_eq!(require_text("  空压机  ", "设备名称", 255), Ok("空压机"));
    }

    #[test]
    fn require_text_rejects_blank_and_long() {
        assert!(require_text("   ", "设备名称", 255).is_err());
        assert!(require_text("", "设备名称", 255).is_err());
        assert!(require_text(&"机".repeat(3), "设备名称", 2).is_err());
        // 按字符数计长，中文不应按字节数误判
        assert!(require_text(&"机".repeat(255), "设备名称", 255).is_ok());
    }

    #[test]
    fn optional_text_blank_becomes_none() {
        assert_eq!(optional_text(None, "位置", 255), Ok(None));
        assert_eq!(optional_text(Some("  "), "位置", 255), Ok(None));
        assert_eq!(
            optional_text(Some(" 车间A "), "位置", 255),
            Ok(Some("车间A".to_string()))
        );
    }

    // ---- naive_to_utc ----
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

    // ---- big_decimal_to_f64 ----
    #[test]
    fn big_decimal_to_f64_some() {
        let bd: BigDecimal = "12.5".parse().unwrap();
        assert_eq!(big_decimal_to_f64_opt(Some(bd)), Some(12.5));
    }

    #[test]
    fn big_decimal_to_f64_none() {
        assert_eq!(big_decimal_to_f64_opt(None), None);
    }

    #[test]
    fn big_decimal_to_f64_zero() {
        let bd: BigDecimal = "0".parse().unwrap();
        assert_eq!(big_decimal_to_f64_opt(Some(bd)), Some(0.0));
    }

    // ---- f64_to_big_decimal ----
    #[test]
    fn f64_to_big_decimal_roundtrip() {
        let f = Some(3.5);
        let bd = f64_to_big_decimal(f).unwrap();
        assert_eq!(big_decimal_to_f64_opt(Some(bd)), Some(3.5));
    }

    #[test]
    fn f64_to_big_decimal_none() {
        assert!(f64_to_big_decimal(None).is_none());
    }

    #[test]
    fn f64_to_big_decimal_zero() {
        let bd = f64_to_big_decimal(Some(0.0)).unwrap();
        assert_eq!(big_decimal_to_f64_opt(Some(bd)), Some(0.0));
    }

    #[test]
    fn f64_to_big_decimal_integer_value() {
        let bd = f64_to_big_decimal(Some(100.0)).unwrap();
        assert_eq!(big_decimal_to_f64_opt(Some(bd)), Some(100.0));
    }

    // ---- naive_date_to_string ----
    #[test]
    fn naive_date_to_string_some() {
        let d = NaiveDate::from_ymd_opt(2024, 12, 25).unwrap();
        assert_eq!(naive_date_to_string(Some(d)).unwrap(), "2024-12-25");
    }

    #[test]
    fn naive_date_to_string_none() {
        assert!(naive_date_to_string(None).is_none());
    }

    #[test]
    fn naive_date_to_string_single_digit_padding() {
        let d = NaiveDate::from_ymd_opt(2024, 1, 5).unwrap();
        assert_eq!(naive_date_to_string(Some(d)).unwrap(), "2024-01-05");
    }

    // ---- datetime_to_string ----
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
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:equipment:read"])),
    path = "/api/mes/inspections/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/inspections/{_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_inspections_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ListInspectionsQuery>,
) -> ApiResponse<serde_json::Value> {
    list_inspections(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(query),
    )
    .await
}

// 兼容/别名挂载：路由指向本包装，注解挂此处（原 handler 注解保持权威路径口径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:equipment:read"])),
    path = "/api/mes/maintenances/{_id}",
    tag = "MES",
    responses((status = 200, description = "get /api/mes/maintenances/{_id}"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_maintenances_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<ListMaintenancesParams>,
) -> ApiResponse<serde_json::Value> {
    list_maintenances(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Query(params),
    )
    .await
}
