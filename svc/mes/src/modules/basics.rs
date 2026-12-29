//! MES 主数据：车间 / 产线 / 班次 / 工作日历（批2 P1-6）
//!
//! 对齐 MES 现有惯例：public 表（无 schema 前缀）、无 tenant_id、
//! deleted_at 软删、COALESCE 局部更新、ModulePermission 读写校验。

use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::get,
    Json, Router,
};
use chrono::NaiveTime;
use serde::{Deserialize, Serialize};
use sqlx::{types::Uuid, Row};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::require_tenant;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_core::response::ApiResponse;

use crate::modules::basics_status::BasicsStatus;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::shared::shift_ref::shift_exists_in_tenant;
use crate::AppState;

// ==================== 公共校验/归一化 ====================
//
// 四条资源（车间/产线/班次/工作日历）的 create/update 有完全相同的入参口径，
// 之前每个 handler 各写一份、口径互不相同（有的 clamp、有的不 clamp；
// 有的不带 tenant 谓词、有的带）。这里收敛成一份。

/// 租户解析：`claims.tenant_id` 优先，缺失时回落 `x-tenant-id` 头。
///
/// **读与写必须走同一个函数。** 此前 4 个 create 用
/// `require_tenant(claims, headers)`（认头），其余 28 个 handler 用
/// `require_write_tenant(claims)`（只认 claims）——平台管理员/服务身份
/// 的 claims 没有租户时，能创建车间却看不到、改不了、删不掉，
/// 创建返回 200 而列表恒空，数据写进去就"消失"了。
fn resolve_tenant<T>(claims: &Claims, headers: &HeaderMap) -> Result<Uuid, ApiResponse<T>> {
    require_tenant(claims, headers).map_err(|(_code, msg)| ApiResponse::error(400, &msg))
}

/// 分页归一化：`page` 夹到 `1..=100_000`，`page_size` 夹到 `1..=100`。
///
/// offset 用 i64 算——`(page - 1) * page_size` 在 i32 下会溢出：
/// `page=2147483647, page_size=100` 在 debug 构建直接 panic，
/// release 构建回绕成负数，PostgreSQL 收到负数 OFFSET 报 500。
fn normalize_page(page: Option<i32>, page_size: Option<i32>) -> (i32, i32, i64) {
    let page = page.unwrap_or(1).clamp(1, 100_000);
    let page_size = page_size.unwrap_or(20).clamp(1, 100);
    let offset = i64::from(page - 1) * i64::from(page_size);
    (page, page_size, offset)
}

/// 必填文本字段校验：trim 后非空且不超过列宽。
///
/// 返回 trim 后的值供调用方直接落库——此前 `code: "   "` 能写进 `varchar(64)`
/// 的非空列（DB 只拦 NULL 不拦空白），超长则因为 `varchar` 截断报错变成 500 而不是 400。
fn require_text<'a, T>(
    value: &'a str,
    label: &str,
    max_len: usize,
) -> Result<&'a str, ApiResponse<T>> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(ApiResponse::bad_request(&format!("{label}不能为空")));
    }
    if trimmed.chars().count() > max_len {
        return Err(ApiResponse::bad_request(&format!(
            "{label}长度不能超过 {max_len} 个字符"
        )));
    }
    Ok(trimmed)
}

/// 选填文本字段：`None` 保持 `None`（COALESCE 不动原值），
/// `Some("")` 视为「显式清空」→ 转成 `None`，交由调用方的 COALESCE 语义决定。
fn optional_text(value: Option<&String>) -> Option<&str> {
    value.map(|s| s.trim()).filter(|s| !s.is_empty())
}

/// 选填状态字段：`None` 不动，`Some("")` 视为未传，其余必须命中 [`BasicsStatus::DB_VALUES`]。
fn parse_opt_status<T>(value: Option<&String>) -> Result<Option<&'static str>, ApiResponse<T>> {
    match optional_text(value) {
        None => Ok(None),
        Some(raw) => match BasicsStatus::from_str_strict(raw) {
            Some(s) => Ok(Some(s.as_db_str())),
            None => Err(ApiResponse::bad_request(&format!(
                "状态取值非法：{raw}（允许：{}）",
                BasicsStatus::DB_VALUES.join(" / ")
            ))),
        },
    }
}

/// `mes.work_calendars.calendar_type` 的允许集合。
/// 建表注释 `20261021000006_mes_basics.sql:53` 写明 `workday / holiday` 两值，无 CHECK。
const CALENDAR_TYPES: [&str; 2] = ["workday", "holiday"];

fn parse_opt_calendar_type<T>(
    value: Option<&String>,
) -> Result<Option<&'static str>, ApiResponse<T>> {
    match optional_text(value) {
        None => Ok(None),
        Some(raw) => {
            let lower = raw.to_ascii_lowercase();
            match CALENDAR_TYPES.iter().find(|v| **v == lower) {
                Some(v) => Ok(Some(v)),
                None => Err(ApiResponse::bad_request(&format!(
                    "日历类型非法：{raw}（允许：{}）",
                    CALENDAR_TYPES.join(" / ")
                ))),
            }
        }
    }
}

/// 班次时长校验：起止时间不能相同（零长度班次），并由此推导是否跨夜。
///
/// `is_overnight` 是**派生列**：前端表单根本没有这个字段（`MesMasterDataPage.tsx`
/// 的班次表单只有 code/name/start_time/end_time/status），所以创建时
/// 旧实现用 COALESCE 兜底 FALSE，等于恒为 false——22:00→06:00 的夜班照样标「否」，
/// 列表里那一列永远是「否」，排产按此算时长也会错。改为由时间自己算，
/// 请求体里的 `is_overnight` 不再入库（保留字段只为不破坏既有契约）。
fn derive_overnight<T>(start: NaiveTime, end: NaiveTime) -> Result<bool, ApiResponse<T>> {
    if start == end {
        return Err(ApiResponse::bad_request("班次开始时间与结束时间不能相同"));
    }
    Ok(end < start)
}

// ==================== 路由 ====================

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/workshops", get(list_workshops).post(create_workshop))
        .route(
            "/workshops/{id}",
            get(get_workshop)
                .put(update_workshop)
                .delete(delete_workshop),
        )
        .route(
            "/production-lines",
            get(list_production_lines).post(create_production_line),
        )
        .route(
            "/production-lines/{id}",
            get(get_production_line)
                .put(update_production_line)
                .delete(delete_production_line),
        )
        .route("/shifts", get(list_shifts).post(create_shift))
        .route(
            "/shifts/{id}",
            get(get_shift).put(update_shift).delete(delete_shift),
        )
        .route(
            "/work-calendars",
            get(list_work_calendars).post(create_work_calendar),
        )
        .route(
            "/work-calendars/{id}",
            get(get_work_calendar)
                .put(update_work_calendar)
                .delete(delete_work_calendar),
        )
}

// ==================== 请求/响应类型 ====================

#[derive(Debug, Clone, Deserialize)]
pub struct ListQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    status: Option<String>,
    /// 工作日历专用：按 `calendar_type` 过滤。
    ///
    /// 前端 `workCalendarApi.list` 的入参类型写的是 `calendarType`（驼峰），
    /// 而这里此前只有 `status`——前端按类型声明传参会整个被 serde 丢掉，
    /// 筛选静默失效、永远返回全量。别名兼容两种写法。
    #[serde(alias = "calendarType")]
    calendar_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateWorkshopRequest {
    pub code: String,
    pub name: String,
    pub location: Option<String>,
    pub manager: Option<String>,
    pub status: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateWorkshopRequest {
    pub name: Option<String>,
    pub location: Option<String>,
    pub manager: Option<String>,
    pub status: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkshopResponse {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub location: Option<String>,
    pub manager: Option<String>,
    pub status: String,
    pub description: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateProductionLineRequest {
    pub code: String,
    pub name: String,
    pub workshop_id: Option<Uuid>,
    pub description: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateProductionLineRequest {
    pub name: Option<String>,
    pub workshop_id: Option<Uuid>,
    pub description: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProductionLineResponse {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub workshop_id: Option<Uuid>,
    pub description: Option<String>,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateShiftRequest {
    pub code: String,
    pub name: String,
    pub start_time: NaiveTime,
    pub end_time: NaiveTime,
    pub is_overnight: Option<bool>,
    pub status: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateShiftRequest {
    pub name: Option<String>,
    pub start_time: Option<NaiveTime>,
    pub end_time: Option<NaiveTime>,
    pub is_overnight: Option<bool>,
    pub status: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShiftResponse {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub start_time: NaiveTime,
    pub end_time: NaiveTime,
    pub is_overnight: bool,
    pub status: String,
    pub description: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateWorkCalendarRequest {
    pub code: String,
    pub name: String,
    pub calendar_type: Option<String>,
    pub work_date: chrono::NaiveDate,
    pub shift_id: Option<Uuid>,
    pub is_working: Option<bool>,
    pub remark: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateWorkCalendarRequest {
    pub name: Option<String>,
    pub calendar_type: Option<String>,
    pub work_date: Option<chrono::NaiveDate>,
    pub shift_id: Option<Uuid>,
    pub is_working: Option<bool>,
    pub remark: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkCalendarResponse {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub calendar_type: String,
    pub work_date: chrono::NaiveDate,
    pub shift_id: Option<Uuid>,
    pub is_working: bool,
    pub remark: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

// ==================== 车间 ====================

#[utoipa::path(
    security(("BearerAuth" = ["mes:workshop:read"])),
    get,
    path = "/workshops",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn list_workshops(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(q): Query<ListQuery>,
    headers: HeaderMap,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkshopRead).await {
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
            return ApiResponse::server_error("查询车间失败");
        }
    };
    // B352：列表也带显式租户谓词（此前只靠 RLS）。租户与写路径同源解析。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    // 固定占位符：$1 tenant、$2 status、$3 search（name/code 共用）、$4/$5 LIMIT/OFFSET（此前 LIMIT/OFFSET 是被内插的常量）。
    let (page, page_size, offset) = normalize_page(q.page, q.page_size);
    let status: Option<String> = q.status.clone().filter(|s| !s.is_empty());
    let search: Option<String> = q
        .search
        .clone()
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));

    macro_rules! ws_l_where {
        () => {
            " WHERE deleted_at IS NULL \
             AND tenant_id = $1::uuid \
             AND ($2::text IS NULL OR status = $2::text) \
             AND ($3::text IS NULL OR name ILIKE $3::text OR code ILIKE $3::text)"
        };
    }

    let count_sql = concat!("SELECT COUNT(*) FROM mes.workshops", ws_l_where!());
    let count_query = sqlx::query_scalar::<_, i64>(count_sql)
        .bind(tenant_id)
        .bind(status.as_deref())
        .bind(search.as_deref());
    let total = match count_query.fetch_one(&mut scope).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("[mes] 车间计数失败: {}", e);
            return ApiResponse::server_error("查询车间失败");
        }
    };
    let fetch_sql = concat!(
        "SELECT id, code, name, location, manager, status, description, created_at, updated_at \
         FROM mes.workshops",
        ws_l_where!(),
        // 分页稳定性：`created_at` 同秒的多行（批量导入、种子数据）在
        // 只按它排序时顺序不定，翻页会重复/漏行，补 `id` 做 tie-breaker。
        " ORDER BY created_at DESC, id DESC LIMIT $4 OFFSET $5"
    );
    let fetch_query = sqlx::query(fetch_sql)
        .bind(tenant_id)
        .bind(status.as_deref())
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset);
    let rows = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("[mes] 车间查询失败: {}", e);
            return ApiResponse::server_error("查询车间失败");
        }
    };
    let items: Vec<WorkshopResponse> = rows
        .iter()
        .map(|r| WorkshopResponse {
            id: r.get("id"),
            code: r.get("code"),
            name: r.get("name"),
            location: r.get("location"),
            manager: r.get("manager"),
            status: r.get("status"),
            description: r.get("description"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        })
        .collect();
    ApiResponse::success(
        serde_json::json!({ "items": items, "total": total, "page": page, "page_size": page_size }),
        "查询成功",
    )
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:workshop:read"])),
    get,
    path = "/workshops/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn get_workshop(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkshopRead).await {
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
            return ApiResponse::server_error("查询车间失败");
        }
    };
    // B352：单条读也带租户，跨租户 ID 一律 404。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let row = sqlx::query(
        "SELECT id, code, name, location, manager, status, description, created_at, updated_at \
         FROM mes.workshops WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    match row {
        Ok(Some(r)) => ApiResponse::success(
            serde_json::json!({
                "id": r.try_get::<Option<Uuid>, _>("id").ok().flatten(),
                "code": r.try_get::<Option<String>, _>("code").ok().flatten(),
                "name": r.try_get::<Option<String>, _>("name").ok().flatten(),
                "location": r.get::<Option<String>, _>("location"),
                "manager": r.get::<Option<String>, _>("manager"),
                "status": r.try_get::<Option<String>, _>("status").ok().flatten(),
                "description": r.get::<Option<String>, _>("description"),
                // 详情此前不返回时间戳，而列表接口返回——前端 `Workshop.created_at`
                // 声明为非可选 string，详情/编辑页拿到的却是 undefined。
                "created_at": r
                    .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at")
                    .ok()
                    .flatten(),
                "updated_at": r
                    .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("updated_at")
                    .ok()
                    .flatten(),
            }),
            "查询成功",
        ),
        Ok(None) => ApiResponse::not_found("车间不存在"),
        Err(e) => {
            tracing::error!("[mes] 车间查询失败: {}", e);
            ApiResponse::server_error("查询车间失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:workshop:create"])),
    post,
    path = "/workshops",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn create_workshop(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(req): Json<CreateWorkshopRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkshopWrite).await {
        return e;
    }
    // workshops 写路径必须有确定租户：服务身份缺租户头一律 400（例外清单 #7 已收回）。
    let tenant_id = match resolve_tenant(&claims, &headers) {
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
        Ok(t) => t,
        Err(e) => {
            tracing::error!("[mes] 车间创建开启事务失败: {}", e);
            return ApiResponse::server_error("车间创建失败");
        }
    };
    // 入参校验：code/name 必填（trim 后非空、不超列宽），status 必须是标准态。
    // 此前 `code: "   "` 能进 varchar 非空列，超长则 PG 报错变成 500；status 任意字符串入库后
    // 按 `status = 'active'` 过滤永远查不到（三列都没有 CHECK）。
    let code = match require_text(&req.code, "车间编码", 64) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let name = match require_text(&req.name, "车间名称", 128) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let status = match parse_opt_status(req.status.as_ref()) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let location = optional_text(req.location.as_ref());
    let manager = optional_text(req.manager.as_ref());
    let description = optional_text(req.description.as_ref());
    let result = sqlx::query(
        "INSERT INTO mes.workshops (code, name, location, manager, status, description, tenant_id) \
         VALUES ($1, $2, $3, $4, COALESCE($5, 'active'), $6, $7) RETURNING id",
    )
    .bind(code)
    .bind(name)
    .bind(location)
    .bind(manager)
    .bind(status)
    .bind(description)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("[mes] 车间创建提交失败: {}", e);
            return ApiResponse::server_error("车间创建失败");
        }
    } else {
        let _ = scope.rollback().await;
    }
    match result {
        Ok(Some(r)) => {
            let id: Uuid = r.get("id");
            ApiResponse::success(serde_json::json!({ "id": id }), "车间创建成功")
        }
        Ok(None) => ApiResponse::server_error("车间创建失败"),
        Err(e) => {
            tracing::error!("[mes] 车间创建失败: {}", e);
            if e.to_string().contains("duplicate") {
                return ApiResponse::conflict("车间编码已存在");
            }
            ApiResponse::server_error("车间创建失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:workshop:update"])),
    put,
    path = "/workshops/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn update_workshop(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<UpdateWorkshopRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkshopWrite).await {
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
            tracing::error!("[mes] 车间更新开启事务失败: {}", e);
            return ApiResponse::server_error("车间更新失败");
        }
    };
    // B352：显式租户谓词，避免只靠 RLS 时跨租户读写。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    // 入参校验：name 必填，status 必须是标准态。
    // 此前 update 可把 name 改成空串（create 拦了、update 没拦），status 也任意写。
    let name = match req.name.as_ref() {
        Some(v) => match require_text(v, "车间名称", 128) {
            Ok(v) => Some(v),
            Err(r) => return r,
        },
        None => None,
    };
    let status = match parse_opt_status(req.status.as_ref()) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let location = optional_text(req.location.as_ref());
    let manager = optional_text(req.manager.as_ref());
    let description = optional_text(req.description.as_ref());
    let result = sqlx::query(
        "UPDATE mes.workshops SET \
         name = COALESCE($2, name), location = COALESCE($3, location), \
         manager = COALESCE($4, manager), status = COALESCE($5, status), \
         description = COALESCE($6, description), updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $7::uuid AND deleted_at IS NULL RETURNING id",
    )
    .bind(id)
    .bind(name)
    .bind(location)
    .bind(manager)
    .bind(status)
    .bind(description)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("[mes] 车间更新提交失败: {}", e);
            return ApiResponse::server_error("车间更新失败");
        }
    } else {
        let _ = scope.rollback().await;
    }
    match result {
        Ok(Some(_)) => ApiResponse::success(serde_json::json!({ "id": id }), "车间更新成功"),
        Ok(None) => ApiResponse::not_found("车间不存在"),
        Err(e) => {
            tracing::error!("[mes] 车间更新失败: {}", e);
            ApiResponse::server_error("车间更新失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:workshop:delete"])),
    delete,
    path = "/workshops/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn delete_workshop(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkshopWrite).await {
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
            tracing::error!("[mes] 车间删除开启事务失败: {}", e);
            return ApiResponse::server_error("车间删除失败");
        }
    };
    // B352：显式租户谓词，避免只靠 RLS 时跨租户读写。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let result = sqlx::query(
        "UPDATE mes.workshops SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("[mes] 车间删除提交失败: {}", e);
            return ApiResponse::server_error("车间删除失败");
        }
    } else {
        let _ = scope.rollback().await;
    }
    match result {
        Ok(r) if r.rows_affected() > 0 => ApiResponse::success(id.to_string(), "车间删除成功"),
        Ok(_) => ApiResponse::not_found("车间不存在"),
        Err(e) => {
            tracing::error!("[mes] 车间删除失败: {}", e);
            ApiResponse::server_error("车间删除失败")
        }
    }
}

// ==================== 产线 ====================

#[utoipa::path(
    security(("BearerAuth" = ["mes:production_line:read"])),
    get,
    path = "/production-lines",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn list_production_lines(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(q): Query<ListQuery>,
    headers: HeaderMap,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::ProductionLineRead).await {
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
            return ApiResponse::server_error("查询产线失败");
        }
    };
    // B352：列表也带显式租户谓词（此前只靠 RLS）。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    // 固定占位符：$1 tenant、$2 status、$3 search（name/code 共用）、$4/$5 LIMIT/OFFSET。
    let (page, page_size, offset) = normalize_page(q.page, q.page_size);
    let status: Option<String> = q.status.clone().filter(|s| !s.is_empty());
    let search: Option<String> = q
        .search
        .clone()
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));

    macro_rules! pl_where {
        () => {
            " WHERE deleted_at IS NULL \
             AND tenant_id = $1::uuid \
             AND ($2::text IS NULL OR status = $2::text) \
             AND ($3::text IS NULL OR name ILIKE $3::text OR code ILIKE $3::text)"
        };
    }

    let count_sql = concat!("SELECT COUNT(*) FROM mes.production_lines", pl_where!());
    let count_query = sqlx::query_scalar::<_, i64>(count_sql)
        .bind(tenant_id)
        .bind(status.as_deref())
        .bind(search.as_deref());
    let total = match count_query.fetch_one(&mut scope).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("[mes] 产线计数失败: {}", e);
            return ApiResponse::server_error("查询产线失败");
        }
    };
    let fetch_sql = concat!(
        "SELECT id, code, name, workshop_id, description, status, created_at, updated_at \
         FROM mes.production_lines",
        pl_where!(),
        // 分页稳定性：`created_at` 同秒的多行（批量导入、种子数据）在
        // 只按它排序时顺序不定，翻页会重复/漏行，补 `id` 做 tie-breaker。
        " ORDER BY created_at DESC, id DESC LIMIT $4 OFFSET $5"
    );
    let fetch_query = sqlx::query(fetch_sql)
        .bind(tenant_id)
        .bind(status.as_deref())
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset);
    let rows = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("[mes] 产线查询失败: {}", e);
            return ApiResponse::server_error("查询产线失败");
        }
    };
    let items: Vec<ProductionLineResponse> = rows
        .iter()
        .map(|r| ProductionLineResponse {
            id: r.get("id"),
            code: r.get("code"),
            name: r.get("name"),
            workshop_id: r.get("workshop_id"),
            description: r.get("description"),
            status: r.get("status"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        })
        .collect();
    ApiResponse::success(
        serde_json::json!({ "items": items, "total": total, "page": page, "page_size": page_size }),
        "查询成功",
    )
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:production_line:read"])),
    get,
    path = "/production-lines/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn get_production_line(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::ProductionLineRead).await {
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
            return ApiResponse::server_error("查询产线失败");
        }
    };
    // B352：单条读也带租户，跨租户 ID 一律 404。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let row = sqlx::query(
        "SELECT id, code, name, workshop_id, description, status, created_at, updated_at \
         FROM mes.production_lines WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    match row {
        Ok(Some(r)) => ApiResponse::success(
            serde_json::json!({
                "id": r.try_get::<Option<Uuid>, _>("id").ok().flatten(),
                "code": r.try_get::<Option<String>, _>("code").ok().flatten(),
                "name": r.try_get::<Option<String>, _>("name").ok().flatten(),
                "workshop_id": r.get::<Option<Uuid>, _>("workshop_id"),
                "description": r.get::<Option<String>, _>("description"),
                "status": r.try_get::<Option<String>, _>("status").ok().flatten(),
                // 与列表接口对齐：`ProductionLine.created_at` 在前端是非可选 string。
                "created_at": r
                    .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at")
                    .ok()
                    .flatten(),
                "updated_at": r
                    .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("updated_at")
                    .ok()
                    .flatten(),
            }),
            "查询成功",
        ),
        Ok(None) => ApiResponse::not_found("产线不存在"),
        Err(e) => {
            tracing::error!("[mes] 产线查询失败: {}", e);
            ApiResponse::server_error("查询产线失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:production_line:create"])),
    post,
    path = "/production-lines",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn create_production_line(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(req): Json<CreateProductionLineRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::ProductionLineWrite).await {
        return e;
    }
    // production_lines 写路径必须有确定租户：服务身份缺租户头一律 400（例外清单 #7 已收回）。
    let tenant_id = match resolve_tenant(&claims, &headers) {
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
        Ok(t) => t,
        Err(e) => {
            tracing::error!("[mes] 产线创建开启事务失败: {}", e);
            return ApiResponse::server_error("产线创建失败");
        }
    };

    // B356：产线挂车间必须同租户且未软删（不存在/跨租户一律 400，不再把 23503 抛成 500）。
    if let Some(workshop_id) = req.workshop_id {
        match crate::shared::workshop_ref::workshop_exists_in_tenant(
            &mut scope,
            workshop_id,
            tenant_id,
        )
        .await
        {
            Ok(true) => {}
            Ok(false) => return ApiResponse::bad_request("车间不存在或不属于当前租户"),
            Err(e) => {
                tracing::error!("[mes] 产线创建前校验车间失败: {}", e);
                return ApiResponse::server_error("产线创建失败");
            }
        }
    }
    // 入参校验：code/name 必填，status 必须是标准态。
    let code = match require_text(&req.code, "产线编码", 64) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let name = match require_text(&req.name, "产线名称", 128) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let status = match parse_opt_status(req.status.as_ref()) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let description = optional_text(req.description.as_ref());
    let result = sqlx::query(
        "INSERT INTO mes.production_lines (code, name, workshop_id, description, status, tenant_id) \
         VALUES ($1, $2, $3, $4, COALESCE($5, 'active'), $6) RETURNING id",
    )
    .bind(code)
    .bind(name)
    .bind(req.workshop_id)
    .bind(description)
    .bind(status)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("[mes] 产线创建提交失败: {}", e);
            return ApiResponse::server_error("产线创建失败");
        }
    } else {
        let _ = scope.rollback().await;
    }
    match result {
        Ok(Some(r)) => {
            let id: Uuid = r.get("id");
            ApiResponse::success(serde_json::json!({ "id": id }), "产线创建成功")
        }
        Ok(None) => ApiResponse::server_error("产线创建失败"),
        Err(e) => {
            tracing::error!("[mes] 产线创建失败: {}", e);
            if e.to_string().contains("duplicate") {
                return ApiResponse::conflict("产线编码已存在");
            }
            ApiResponse::server_error("产线创建失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:production_line:update"])),
    put,
    path = "/production-lines/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn update_production_line(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<UpdateProductionLineRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::ProductionLineWrite).await {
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
            tracing::error!("[mes] 产线更新开启事务失败: {}", e);
            return ApiResponse::server_error("产线更新失败");
        }
    };
    // B352：显式租户谓词，避免只靠 RLS 时跨租户读写。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };

    // B356：更新时改挂车间同样要求同租户且未软删。
    if let Some(workshop_id) = req.workshop_id {
        match crate::shared::workshop_ref::workshop_exists_in_tenant(
            &mut scope,
            workshop_id,
            tenant_id,
        )
        .await
        {
            Ok(true) => {}
            Ok(false) => return ApiResponse::bad_request("车间不存在或不属于当前租户"),
            Err(e) => {
                tracing::error!("[mes] 产线更新前校验车间失败: {}", e);
                return ApiResponse::server_error("产线更新失败");
            }
        }
    }
    // 入参校验：name 必填，status 必须是标准态（与 create 口径一致）。
    let name = match req.name.as_ref() {
        Some(v) => match require_text(v, "产线名称", 128) {
            Ok(v) => Some(v),
            Err(r) => return r,
        },
        None => None,
    };
    let status = match parse_opt_status(req.status.as_ref()) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let description = optional_text(req.description.as_ref());
    let result = sqlx::query(
        "UPDATE mes.production_lines SET \
         name = COALESCE($2, name), workshop_id = COALESCE($3, workshop_id), \
         description = COALESCE($4, description), status = COALESCE($5, status), \
         updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $6::uuid AND deleted_at IS NULL RETURNING id",
    )
    .bind(id)
    .bind(name)
    .bind(req.workshop_id)
    .bind(description)
    .bind(status)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("[mes] 产线更新提交失败: {}", e);
            return ApiResponse::server_error("产线更新失败");
        }
    } else {
        let _ = scope.rollback().await;
    }
    match result {
        Ok(Some(_)) => ApiResponse::success(serde_json::json!({ "id": id }), "产线更新成功"),
        Ok(None) => ApiResponse::not_found("产线不存在"),
        Err(e) => {
            tracing::error!("[mes] 产线更新失败: {}", e);
            ApiResponse::server_error("产线更新失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:production_line:delete"])),
    delete,
    path = "/production-lines/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn delete_production_line(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::ProductionLineWrite).await {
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
            tracing::error!("[mes] 产线删除开启事务失败: {}", e);
            return ApiResponse::server_error("产线删除失败");
        }
    };
    // B352：显式租户谓词，避免只靠 RLS 时跨租户读写。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let result = sqlx::query(
        "UPDATE mes.production_lines SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("[mes] 产线删除提交失败: {}", e);
            return ApiResponse::server_error("产线删除失败");
        }
    } else {
        let _ = scope.rollback().await;
    }
    match result {
        Ok(r) if r.rows_affected() > 0 => ApiResponse::success(id.to_string(), "产线删除成功"),
        Ok(_) => ApiResponse::not_found("产线不存在"),
        Err(e) => {
            tracing::error!("[mes] 产线删除失败: {}", e);
            ApiResponse::server_error("产线删除失败")
        }
    }
}

// ==================== 班次 ====================

#[utoipa::path(
    security(("BearerAuth" = ["mes:shift:read"])),
    get,
    path = "/shifts",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn list_shifts(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(q): Query<ListQuery>,
    headers: HeaderMap,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::ShiftRead).await {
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
            return ApiResponse::server_error("查询班次失败");
        }
    };
    // B352：列表也带显式租户谓词（此前只靠 RLS）。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    // 固定占位符：$1 tenant、$2 status、$3 search（name/code 共用）、$4/$5 LIMIT/OFFSET。
    let (page, page_size, offset) = normalize_page(q.page, q.page_size);
    let status: Option<String> = q.status.clone().filter(|s| !s.is_empty());
    let search: Option<String> = q
        .search
        .clone()
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));

    macro_rules! sh_where {
        () => {
            " WHERE deleted_at IS NULL \
             AND tenant_id = $1::uuid \
             AND ($2::text IS NULL OR status = $2::text) \
             AND ($3::text IS NULL OR name ILIKE $3::text OR code ILIKE $3::text)"
        };
    }

    let count_sql = concat!("SELECT COUNT(*) FROM mes.shifts", sh_where!());
    let count_query = sqlx::query_scalar::<_, i64>(count_sql)
        .bind(tenant_id)
        .bind(status.as_deref())
        .bind(search.as_deref());
    let total = match count_query.fetch_one(&mut scope).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("[mes] 班次计数失败: {}", e);
            return ApiResponse::server_error("查询班次失败");
        }
    };
    let fetch_sql = concat!(
        "SELECT id, code, name, start_time, end_time, is_overnight, status, description, created_at, updated_at \
         FROM mes.shifts",
        sh_where!(),
        // 分页稳定性：`created_at` 同秒的多行（批量导入、种子数据）在
// 只按它排序时顺序不定，翻页会重复/漏行，补 `id` 做 tie-breaker。
" ORDER BY created_at DESC, id DESC LIMIT $4 OFFSET $5"
    );
    let fetch_query = sqlx::query(fetch_sql)
        .bind(tenant_id)
        .bind(status.as_deref())
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset);
    let rows = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("[mes] 班次查询失败: {}", e);
            return ApiResponse::server_error("查询班次失败");
        }
    };
    let items: Vec<ShiftResponse> = rows
        .iter()
        .map(|r| ShiftResponse {
            id: r.get("id"),
            code: r.get("code"),
            name: r.get("name"),
            start_time: r.get("start_time"),
            end_time: r.get("end_time"),
            is_overnight: r.get("is_overnight"),
            status: r.get("status"),
            description: r.get("description"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        })
        .collect();
    ApiResponse::success(
        serde_json::json!({ "items": items, "total": total, "page": page, "page_size": page_size }),
        "查询成功",
    )
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:shift:read"])),
    get,
    path = "/shifts/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn get_shift(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::ShiftRead).await {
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
            return ApiResponse::server_error("查询班次失败");
        }
    };
    // B352：单条读也带租户，跨租户 ID 一律 404。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let row = sqlx::query(
        "SELECT id, code, name, start_time, end_time, is_overnight, status, description, created_at, updated_at \
         FROM mes.shifts WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    match row {
        Ok(Some(r)) => ApiResponse::success(
            serde_json::json!({
                "id": r.try_get::<Option<Uuid>, _>("id").ok().flatten(),
                "code": r.try_get::<Option<String>, _>("code").ok().flatten(),
                "name": r.try_get::<Option<String>, _>("name").ok().flatten(),
                "start_time": r.try_get::<Option<NaiveTime>, _>("start_time").ok().flatten().map(|t| t.format("%H:%M:%S").to_string()).unwrap_or_default(),
                "end_time": r.try_get::<Option<NaiveTime>, _>("end_time").ok().flatten().map(|t| t.format("%H:%M:%S").to_string()).unwrap_or_default(),
                "is_overnight": r.try_get::<Option<bool>, _>("is_overnight").ok().flatten(),
                "status": r.try_get::<Option<String>, _>("status").ok().flatten(),
                "description": r.get::<Option<String>, _>("description"),
                // 与列表接口对齐：`Shift.created_at` 在前端是非可选 string。
                "created_at": r
                    .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at")
                    .ok()
                    .flatten(),
                "updated_at": r
                    .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("updated_at")
                    .ok()
                    .flatten(),
            }),
            "查询成功",
        ),
        Ok(None) => ApiResponse::not_found("班次不存在"),
        Err(e) => {
            tracing::error!("[mes] 班次查询失败: {}", e);
            ApiResponse::server_error("查询班次失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:shift:create"])),
    post,
    path = "/shifts",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn create_shift(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(req): Json<CreateShiftRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::ShiftWrite).await {
        return e;
    }
    // 写路径必须有确定租户：服务身份缺租户头一律 400（例外清单 #7 已收回）。
    let tenant_id = match resolve_tenant(&claims, &headers) {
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
        Ok(t) => t,
        Err(e) => {
            tracing::error!("[mes] 班次创建开启事务失败: {}", e);
            return ApiResponse::server_error("班次创建失败");
        }
    };
    // 入参校验：code/name 必填，status 必须是标准态，起止时间不能相同。
    let code = match require_text(&req.code, "班次编码", 64) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let name = match require_text(&req.name, "班次名称", 128) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let status = match parse_opt_status(req.status.as_ref()) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let description = optional_text(req.description.as_ref());
    // is_overnight 由起止时间推导，不再取请求体（前端表单没有这个字段，恒 FALSE）。
    let is_overnight = match derive_overnight(req.start_time, req.end_time) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let result = sqlx::query(
        "INSERT INTO mes.shifts (code, name, start_time, end_time, is_overnight, status, description, tenant_id) \
         VALUES ($1, $2, $3, $4, $5, COALESCE($6, 'active'), $7, $8) RETURNING id",
    )
    .bind(code)
    .bind(name)
    .bind(req.start_time)
    .bind(req.end_time)
    .bind(is_overnight)
    .bind(status)
    .bind(description)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("[mes] 班次创建提交失败: {}", e);
            return ApiResponse::server_error("班次创建失败");
        }
    } else {
        let _ = scope.rollback().await;
    }
    match result {
        Ok(Some(r)) => {
            let id: Uuid = r.get("id");
            ApiResponse::success(serde_json::json!({ "id": id }), "班次创建成功")
        }
        Ok(None) => ApiResponse::server_error("班次创建失败"),
        Err(e) => {
            tracing::error!("[mes] 班次创建失败: {}", e);
            if e.to_string().contains("duplicate") {
                return ApiResponse::conflict("班次编码已存在");
            }
            ApiResponse::server_error("班次创建失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:shift:update"])),
    put,
    path = "/shifts/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn update_shift(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<UpdateShiftRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::ShiftWrite).await {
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
            tracing::error!("[mes] 班次更新开启事务失败: {}", e);
            return ApiResponse::server_error("班次更新失败");
        }
    };
    // B352：显式租户谓词，避免只靠 RLS 时跨租户读写。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    // 入参校验：name 必填，status 必须是标准态（与 create 口径一致）。
    let name = match req.name.as_ref() {
        Some(v) => match require_text(v, "班次名称", 128) {
            Ok(v) => Some(v),
            Err(r) => return r,
        },
        None => None,
    };
    let status = match parse_opt_status(req.status.as_ref()) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let description = optional_text(req.description.as_ref());
    // is_overnight 是派生列：只改其中一个时间也必须重算。
    // 先把当前起止时间取出来合并成目标值，再校验/推导——否则
    // 「22:00→06:00 只把 end 改成 23:00」会留下 is_overnight=true 的脏值。
    let current = sqlx::query(
        "SELECT start_time, end_time FROM mes.shifts \
         WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    let (cur_start, cur_end) = match current {
        Ok(Some(r)) => (
            r.get::<NaiveTime, _>("start_time"),
            r.get::<NaiveTime, _>("end_time"),
        ),
        Ok(None) => {
            let _ = scope.rollback().await;
            return ApiResponse::not_found("班次不存在");
        }
        Err(e) => {
            tracing::error!("[mes] 班次更新前读取起止时间失败: {}", e);
            let _ = scope.rollback().await;
            return ApiResponse::server_error("班次更新失败");
        }
    };
    let start_time = req.start_time.unwrap_or(cur_start);
    let end_time = req.end_time.unwrap_or(cur_end);
    let is_overnight = match derive_overnight(start_time, end_time) {
        Ok(v) => v,
        Err(r) => {
            let _ = scope.rollback().await;
            return r;
        }
    };
    let result = sqlx::query(
        "UPDATE mes.shifts SET \
         name = COALESCE($2, name), start_time = $3, \
         end_time = $4, is_overnight = $5, \
         status = COALESCE($6, status), description = COALESCE($7, description), \
         updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $8::uuid AND deleted_at IS NULL RETURNING id",
    )
    .bind(id)
    .bind(name)
    .bind(start_time)
    .bind(end_time)
    .bind(is_overnight)
    .bind(status)
    .bind(description)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("[mes] 班次更新提交失败: {}", e);
            return ApiResponse::server_error("班次更新失败");
        }
    } else {
        let _ = scope.rollback().await;
    }
    match result {
        Ok(Some(_)) => ApiResponse::success(serde_json::json!({ "id": id }), "班次更新成功"),
        Ok(None) => ApiResponse::not_found("班次不存在"),
        Err(e) => {
            tracing::error!("[mes] 班次更新失败: {}", e);
            ApiResponse::server_error("班次更新失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:shift:delete"])),
    delete,
    path = "/shifts/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn delete_shift(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::ShiftWrite).await {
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
            tracing::error!("[mes] 班次删除开启事务失败: {}", e);
            return ApiResponse::server_error("班次删除失败");
        }
    };
    // B352：显式租户谓词，避免只靠 RLS 时跨租户读写。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let result = sqlx::query(
        "UPDATE mes.shifts SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("[mes] 班次删除提交失败: {}", e);
            return ApiResponse::server_error("班次删除失败");
        }
    } else {
        let _ = scope.rollback().await;
    }
    match result {
        Ok(r) if r.rows_affected() > 0 => ApiResponse::success(id.to_string(), "班次删除成功"),
        Ok(_) => ApiResponse::not_found("班次不存在"),
        Err(e) => {
            tracing::error!("[mes] 班次删除失败: {}", e);
            ApiResponse::server_error("班次删除失败")
        }
    }
}

// ==================== 工作日历 ====================

#[utoipa::path(
    security(("BearerAuth" = ["mes:work_calendar:read"])),
    get,
    path = "/work-calendars",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn list_work_calendars(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(q): Query<ListQuery>,
    headers: HeaderMap,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkCalendarRead).await {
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
            return ApiResponse::server_error("查询日历失败");
        }
    };
    // B352：列表也带显式租户谓词（此前只靠 RLS）。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    // 固定占位符：$1 tenant、$2 calendar_type、$3 search（name/code 共用）、$4/$5 LIMIT/OFFSET。
    let (page, page_size, offset) = normalize_page(q.page, q.page_size);
    // 前端传的是 `calendarType`，历史调用传的是 `status`——两者都接，后者保留兼容。
    // 此前列表只读 `status`，前端按类型声明传 `calendarType` 会被 serde 整个丢掉。
    let calendar_type: Option<String> = q
        .calendar_type
        .clone()
        .or_else(|| q.status.clone())
        .filter(|s| !s.is_empty());
    let search: Option<String> = q
        .search
        .clone()
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));

    macro_rules! wc_where {
        () => {
            " WHERE deleted_at IS NULL \
             AND tenant_id = $1::uuid \
             AND ($2::text IS NULL OR calendar_type = $2::text) \
             AND ($3::text IS NULL OR name ILIKE $3::text OR code ILIKE $3::text)"
        };
    }

    let count_sql = concat!("SELECT COUNT(*) FROM mes.work_calendars", wc_where!());
    let count_query = sqlx::query_scalar::<_, i64>(count_sql)
        .bind(tenant_id)
        .bind(calendar_type.as_deref())
        .bind(search.as_deref());
    let total = match count_query.fetch_one(&mut scope).await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("[mes] 日历计数失败: {}", e);
            return ApiResponse::server_error("查询日历失败");
        }
    };
    let fetch_sql = concat!(
        "SELECT id, code, name, calendar_type, work_date, shift_id, is_working, remark, created_at, updated_at \
         FROM mes.work_calendars",
        wc_where!(),
        " ORDER BY work_date DESC, id DESC LIMIT $4 OFFSET $5"
    );
    let fetch_query = sqlx::query(fetch_sql)
        .bind(tenant_id)
        .bind(calendar_type.as_deref())
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset);
    let rows = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("[mes] 日历查询失败: {}", e);
            return ApiResponse::server_error("查询日历失败");
        }
    };
    let items: Vec<WorkCalendarResponse> = rows
        .iter()
        .map(|r| WorkCalendarResponse {
            id: r.get("id"),
            code: r.get("code"),
            name: r.get("name"),
            calendar_type: r.get("calendar_type"),
            work_date: r.get("work_date"),
            shift_id: r.get("shift_id"),
            is_working: r.get("is_working"),
            remark: r.get("remark"),
            created_at: r.get("created_at"),
            updated_at: r.get("updated_at"),
        })
        .collect();
    ApiResponse::success(
        serde_json::json!({ "items": items, "total": total, "page": page, "page_size": page_size }),
        "查询成功",
    )
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:work_calendar:read"])),
    get,
    path = "/work-calendars/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn get_work_calendar(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkCalendarRead).await {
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
            return ApiResponse::server_error("查询日历失败");
        }
    };
    // B352：单条读也带租户，跨租户 ID 一律 404。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let row = sqlx::query(
        "SELECT id, code, name, calendar_type, work_date, shift_id, is_working, remark, created_at, updated_at \
         FROM mes.work_calendars WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    match row {
        Ok(Some(r)) => ApiResponse::success(
            serde_json::json!({
                "id": r.try_get::<Option<Uuid>, _>("id").ok().flatten(),
                "code": r.try_get::<Option<String>, _>("code").ok().flatten(),
                "name": r.try_get::<Option<String>, _>("name").ok().flatten(),
                "calendar_type": r.try_get::<Option<String>, _>("calendar_type").ok().flatten(),
                "work_date": r.get::<chrono::NaiveDate, _>("work_date").to_string(),
                "shift_id": r.get::<Option<Uuid>, _>("shift_id"),
                "is_working": r.try_get::<Option<bool>, _>("is_working").ok().flatten(),
                "remark": r.get::<Option<String>, _>("remark"),
                // 与列表接口对齐：`WorkCalendar.created_at` 在前端是非可选 string。
                "created_at": r
                    .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("created_at")
                    .ok()
                    .flatten(),
                "updated_at": r
                    .try_get::<Option<chrono::DateTime<chrono::Utc>>, _>("updated_at")
                    .ok()
                    .flatten(),
            }),
            "查询成功",
        ),
        Ok(None) => ApiResponse::not_found("日历不存在"),
        Err(e) => {
            tracing::error!("[mes] 日历查询失败: {}", e);
            ApiResponse::server_error("查询日历失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:work_calendar:create"])),
    post,
    path = "/work-calendars",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn create_work_calendar(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(req): Json<CreateWorkCalendarRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkCalendarWrite).await {
        return e;
    }
    // 写路径必须有确定租户：服务身份缺租户头一律 400（例外清单 #7 已收回）。
    let tenant_id = match resolve_tenant(&claims, &headers) {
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
        Ok(t) => t,
        Err(e) => {
            tracing::error!("[mes] 日历创建开启事务失败: {}", e);
            return ApiResponse::server_error("日历创建失败");
        }
    };
    // 入参校验：code/name 必填，calendar_type 必须命中建表注释里的两值。
    let code = match require_text(&req.code, "日历编码", 64) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let name = match require_text(&req.name, "日历名称", 128) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let calendar_type = match parse_opt_calendar_type(req.calendar_type.as_ref()) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let remark = optional_text(req.remark.as_ref());
    // shift_id 必须同租户且未软删。`work_calendars_shift_id_fkey` 只有单列外键，
    // 不参与租户校验（产线/工位/工单有 (workshop_id, tenant_id) 复合外键，日历没有），
    // 于是前端手输任意 UUID 就能把本租户日历挂到他租户班次上。
    if let Some(shift_id) = req.shift_id {
        match shift_exists_in_tenant(&mut scope, shift_id, tenant_id).await {
            Ok(true) => {}
            Ok(false) => return ApiResponse::bad_request("班次不存在或不属于当前租户"),
            Err(e) => {
                tracing::error!("[mes] 日历创建前校验班次失败: {}", e);
                return ApiResponse::server_error("日历创建失败");
            }
        }
    }
    let result = sqlx::query(
        "INSERT INTO mes.work_calendars (code, name, calendar_type, work_date, shift_id, is_working, remark, tenant_id) \
         VALUES ($1, $2, COALESCE($3, 'workday'), $4, $5, COALESCE($6, TRUE), $7, $8) RETURNING id",
    )
    .bind(code)
    .bind(name)
    .bind(calendar_type)
    .bind(req.work_date)
    .bind(req.shift_id)
    .bind(req.is_working)
    .bind(remark)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("[mes] 日历创建提交失败: {}", e);
            return ApiResponse::server_error("日历创建失败");
        }
    } else {
        let _ = scope.rollback().await;
    }
    match result {
        Ok(Some(r)) => {
            let id: Uuid = r.get("id");
            ApiResponse::success(serde_json::json!({ "id": id }), "日历创建成功")
        }
        Ok(None) => ApiResponse::server_error("日历创建失败"),
        Err(e) => {
            tracing::error!("[mes] 日历创建失败: {}", e);
            if e.to_string().contains("duplicate") {
                return ApiResponse::conflict("日历编码已存在");
            }
            ApiResponse::server_error("日历创建失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:work_calendar:update"])),
    put,
    path = "/work-calendars/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn update_work_calendar(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<UpdateWorkCalendarRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkCalendarWrite).await {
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
            tracing::error!("[mes] 日历更新开启事务失败: {}", e);
            return ApiResponse::server_error("日历更新失败");
        }
    };
    // B352：显式租户谓词，避免只靠 RLS 时跨租户读写。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    // 入参校验：name 必填，calendar_type 必须命中两值（与 create 口径一致）。
    let name = match req.name.as_ref() {
        Some(v) => match require_text(v, "日历名称", 128) {
            Ok(v) => Some(v),
            Err(r) => return r,
        },
        None => None,
    };
    let calendar_type = match parse_opt_calendar_type(req.calendar_type.as_ref()) {
        Ok(v) => v,
        Err(r) => return r,
    };
    let remark = optional_text(req.remark.as_ref());
    // 改挂班次同样要求同租户且未软删。
    if let Some(shift_id) = req.shift_id {
        match shift_exists_in_tenant(&mut scope, shift_id, tenant_id).await {
            Ok(true) => {}
            Ok(false) => return ApiResponse::bad_request("班次不存在或不属于当前租户"),
            Err(e) => {
                tracing::error!("[mes] 日历更新前校验班次失败: {}", e);
                return ApiResponse::server_error("日历更新失败");
            }
        }
    }
    let result = sqlx::query(
        "UPDATE mes.work_calendars SET \
         name = COALESCE($2, name), calendar_type = COALESCE($3, calendar_type), \
         work_date = COALESCE($4, work_date), shift_id = COALESCE($5, shift_id), \
         is_working = COALESCE($6, is_working), remark = COALESCE($7, remark), \
         updated_at = NOW() \
         WHERE id = $1 AND tenant_id = $8::uuid AND deleted_at IS NULL RETURNING id",
    )
    .bind(id)
    .bind(name)
    .bind(calendar_type)
    .bind(req.work_date)
    .bind(req.shift_id)
    .bind(req.is_working)
    .bind(remark)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;
    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("[mes] 日历更新提交失败: {}", e);
            return ApiResponse::server_error("日历更新失败");
        }
    } else {
        let _ = scope.rollback().await;
    }
    match result {
        Ok(Some(_)) => ApiResponse::success(serde_json::json!({ "id": id }), "日历更新成功"),
        Ok(None) => ApiResponse::not_found("日历不存在"),
        Err(e) => {
            tracing::error!("[mes] 日历更新失败: {}", e);
            ApiResponse::server_error("日历更新失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:work_calendar:delete"])),
    delete,
    path = "/work-calendars/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
async fn delete_work_calendar(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkCalendarWrite).await {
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
            tracing::error!("[mes] 日历删除开启事务失败: {}", e);
            return ApiResponse::server_error("日历删除失败");
        }
    };
    // B352：显式租户谓词，避免只靠 RLS 时跨租户读写。
    let tenant_id = match resolve_tenant(&claims, &headers) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let result = sqlx::query(
        "UPDATE mes.work_calendars SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    if result.is_ok() {
        if let Err(e) = scope.commit().await {
            tracing::error!("[mes] 日历删除提交失败: {}", e);
            return ApiResponse::server_error("日历删除失败");
        }
    } else {
        let _ = scope.rollback().await;
    }
    match result {
        Ok(r) if r.rows_affected() > 0 => ApiResponse::success(id.to_string(), "日历删除成功"),
        Ok(_) => ApiResponse::not_found("日历不存在"),
        Err(e) => {
            tracing::error!("[mes] 日历删除失败: {}", e);
            ApiResponse::server_error("日历删除失败")
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// 只取 `#[cfg(test)]` 之前的生产代码，避免断言串自己命中自己
    /// （第 48 项踩过：`include_str!` 把断言文本也扫进去了）。
    fn production_source() -> &'static str {
        let full = include_str!("basics.rs");
        match full.find("#[cfg(test)]") {
            Some(idx) => &full[..idx],
            None => full,
        }
    }

    fn code_lines(src: &str) -> impl Iterator<Item = &str> {
        src.lines().filter(|line| {
            let t = line.trim_start();
            !(t.starts_with("//") || t.starts_with("/*") || t.starts_with("*"))
        })
    }

    fn t() -> chrono::NaiveTime {
        chrono::NaiveTime::from_hms_opt(0, 0, 0).unwrap()
    }

    // ==================== 分页归一化 ====================

    #[test]
    fn normalize_page_defaults() {
        assert_eq!(normalize_page(None, None), (1, 20, 0));
    }

    #[test]
    fn normalize_page_clamps_lower_bound() {
        assert_eq!(normalize_page(Some(0), Some(0)), (1, 1, 0));
        assert_eq!(normalize_page(Some(-5), Some(-100)), (1, 1, 0));
    }

    #[test]
    fn normalize_page_clamps_page_size_upper_bound() {
        assert_eq!(normalize_page(Some(1), Some(5000)).1, 100);
    }

    #[test]
    fn normalize_page_offset_does_not_overflow_i32() {
        // i32 下 (2147483647 - 1) * 100 会 panic（debug）或回绕成负数（release）。
        let (page, page_size, offset) = normalize_page(Some(i32::MAX), Some(100));
        assert_eq!(page, 100_000);
        assert_eq!(page_size, 100);
        assert_eq!(offset, 99_999 * 100);
        assert!(offset > 0);
    }

    #[test]
    fn normalize_page_computes_offset() {
        assert_eq!(normalize_page(Some(3), Some(25)), (3, 25, 50));
    }

    // ==================== 班次跨夜推导 ====================

    #[test]
    fn derive_overnight_night_shift() {
        let start = chrono::NaiveTime::from_hms_opt(22, 0, 0).unwrap();
        let end = chrono::NaiveTime::from_hms_opt(6, 0, 0).unwrap();
        assert_eq!(
            derive_overnight::<serde_json::Value>(start, end).unwrap(),
            true
        );
    }

    #[test]
    fn derive_overnight_day_shift() {
        let start = chrono::NaiveTime::from_hms_opt(8, 0, 0).unwrap();
        let end = chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap();
        assert_eq!(
            derive_overnight::<serde_json::Value>(start, end).unwrap(),
            false
        );
    }

    #[test]
    fn derive_overnight_rejects_zero_length() {
        let start = chrono::NaiveTime::from_hms_opt(8, 0, 0).unwrap();
        assert!(derive_overnight::<serde_json::Value>(start, start).is_err());
    }

    #[test]
    fn shift_request_ignores_client_is_overnight() {
        // 前端表单没有 is_overnight 字段；请求体里即使传 false，也必须按时间推导成 true。
        let src = production_source();
        assert!(
            !src.contains("COALESCE($5, FALSE)"),
            "班次 is_overnight 不得再用 COALESCE 兜底默认值"
        );
        assert!(
            src.contains("is_overnight = $5"),
            "update 必须写入推导出的 is_overnight"
        );
    }

    // ==================== 文本/枚举校验 ====================

    #[test]
    fn require_text_trims_and_accepts() {
        assert_eq!(
            require_text::<serde_json::Value>("  A-01  ", "编码", 64).unwrap(),
            "A-01"
        );
    }

    #[test]
    fn require_text_rejects_blank() {
        assert!(require_text::<serde_json::Value>("", "编码", 64).is_err());
        assert!(require_text::<serde_json::Value>("   \t ", "编码", 64).is_err());
    }

    #[test]
    fn require_text_rejects_too_long() {
        let long = "x".repeat(65);
        assert!(require_text::<serde_json::Value>(&long, "编码", 64).is_err());
        let ok = "x".repeat(64);
        assert!(require_text::<serde_json::Value>(&ok, "编码", 64).is_ok());
    }

    #[test]
    fn optional_text_treats_blank_as_absent() {
        assert_eq!(optional_text(None), None);
        let blank = String::from("   ");
        assert_eq!(optional_text(Some(&blank)), None);
        let val = String::from(" x ");
        assert_eq!(optional_text(Some(&val)), Some("x"));
    }

    #[test]
    fn parse_opt_status_normalizes_case() {
        let v = String::from("  ACTIVE ");
        assert_eq!(
            parse_opt_status::<serde_json::Value>(Some(&v)).unwrap(),
            Some("active")
        );
        let i = String::from("Inactive");
        assert_eq!(
            parse_opt_status::<serde_json::Value>(Some(&i)).unwrap(),
            Some("inactive")
        );
    }

    #[test]
    fn parse_opt_status_rejects_unknown() {
        let bad = String::from("enabled");
        assert!(parse_opt_status::<serde_json::Value>(Some(&bad)).is_err());
        let avail = String::from("available");
        assert!(parse_opt_status::<serde_json::Value>(Some(&avail)).is_err());
    }

    #[test]
    fn parse_opt_calendar_type_only_allows_two_values() {
        let wd = String::from("workday");
        assert_eq!(
            parse_opt_calendar_type::<serde_json::Value>(Some(&wd)).unwrap(),
            Some("workday")
        );
        let h = String::from("Holiday");
        assert_eq!(
            parse_opt_calendar_type::<serde_json::Value>(Some(&h)).unwrap(),
            Some("holiday")
        );
        let weekend = String::from("weekend");
        assert!(parse_opt_calendar_type::<serde_json::Value>(Some(&weekend)).is_err());
    }

    // ==================== 棘轮：租户/软删/排序口径 ====================

    #[test]
    fn every_basics_query_filters_by_tenant() {
        let src = production_source();
        let tables = [
            "mes.workshops",
            "mes.production_lines",
            "mes.shifts",
            "mes.work_calendars",
        ];
        let mut checked = 0usize;
        for table in tables {
            let needle = format!("FROM {table}");
            let mut cursor = 0usize;
            while let Some(rel) = src[cursor..].find(&needle) {
                let abs = cursor + rel;
                let end = (abs + 600).min(src.len());
                let block = &src[abs..end];
                assert!(
                    block.contains("tenant_id"),
                    "`{needle}` 起的查询块缺少 tenant_id 谓词：\n{}",
                    &block[..block.len().min(240)]
                );
                checked += 1;
                cursor = abs + needle.len();
            }
        }
        assert!(
            checked >= 12,
            "只扫到 {checked} 个查询块（预期 ≥12），扫描逻辑可能已失效"
        );
    }

    #[test]
    fn no_handler_reads_tenant_from_claims_only() {
        let src = production_source();
        for line in code_lines(src) {
            assert!(
                !line.contains("require_write_tenant"),
                "读/写租户必须走同一个 resolve_tenant（认 x-tenant-id 头），\
                 不得回退到只看 claims 的 require_write_tenant：{line}"
            );
        }
    }

    #[test]
    fn every_list_order_has_id_tie_breaker() {
        let src = production_source();
        let orders = [
            "ORDER BY created_at DESC, id DESC",
            "ORDER BY work_date DESC, id DESC",
        ];
        let created = src.matches(orders[0]).count();
        let work_date = src.matches(orders[1]).count();
        assert_eq!(created, 3, "车间/产线/班次三个列表都要有 id tie-breaker");
        assert_eq!(work_date, 1, "工作日历列表要有 id tie-breaker");
        assert!(
            !src.contains("ORDER BY created_at DESC LIMIT")
                && !src.contains("ORDER BY work_date DESC LIMIT"),
            "不得留下没有 tie-breaker 的 ORDER BY"
        );
    }

    #[test]
    fn soft_delete_guards_already_deleted_rows() {
        let src = production_source();
        let guarded = src
            .matches("SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL")
            .count();
        assert_eq!(guarded, 4, "四条资源的软删都必须带 deleted_at IS NULL");
    }

    #[test]
    fn delete_returns_deleted_id() {
        let src = production_source();
        assert!(
            !src.contains(r#"ApiResponse::success("".to_string(), "车间删除成功")"#),
            "删除成功不应回传空串"
        );
        assert_eq!(
            src.matches("ApiResponse::success(id.to_string(), ").count(),
            4,
            "四条资源删除都应回传被删 id"
        );
    }

    #[test]
    fn calendar_list_accepts_camel_case_param() {
        let src = production_source();
        assert!(
            src.contains("calendarType"),
            "ListQuery 必须接前端的 calendarType（否则筛选被 serde 静默丢弃）"
        );
        assert!(
            src.contains("q.calendar_type") && src.contains(".or_else(|| q.status.clone())"),
            "日历列表要同时兼容 calendarType 与历史 status 参数"
        );
    }

    #[test]
    fn calendar_shift_is_tenant_scoped() {
        let src = production_source();
        assert_eq!(
            src.matches("shift_exists_in_tenant(&mut scope, shift_id, tenant_id)")
                .count(),
            2,
            "日历 create 与 update 都必须校验班次归属"
        );
    }

    #[test]
    fn detail_queries_return_timestamps() {
        let src = production_source();
        assert_eq!(
            src.matches(r#""created_at": r"#).count(),
            4,
            "四个详情接口都要返回 created_at（前端类型是非可选 string）"
        );
    }

    #[test]
    fn unused_basics_status_helper_is_not_dead() {
        // BasicsStatus 只在写入校验里用，确保没被删掉又没接上。
        let src = production_source();
        assert!(src.contains("BasicsStatus::from_str_strict"));
        assert!(src.contains("BasicsStatus::DB_VALUES"));
        let _ = t();
    }
}
