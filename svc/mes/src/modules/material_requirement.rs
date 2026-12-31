use axum::{
    extract::Extension,
    extract::Path,
    extract::Query,
    extract::State,
    http::HeaderMap,
    routing::{get, post, put},
    Json, Router,
};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::BigDecimal;
use sqlx::{types::Uuid, Row};
use std::str::FromStr;

use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::require_tenant;
use topems_shared_auth::middleware::tenant::RlsTxnCell;

use crate::modules::material_requirement_status::MaterialRequirementStatus;
use crate::shared::permission::{check_permission, ModulePermission};
use crate::AppState;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::decimal::big_decimal_to_f64;
use topems_shared_db::scope::ScopedTxn;

#[derive(Debug, Clone, Copy)]
enum StatusLookupError {
    NotFound,
    Corrupt,
    Db,
}

/// 读取物料需求当前状态；状态列历史可空，NULL 或非法值都视为数据异常。
async fn load_requirement_status(
    scope: &mut ScopedTxn<'_>,
    id: Uuid,
    tenant_id: Uuid,
) -> Result<MaterialRequirementStatus, StatusLookupError> {
    // 必须带 tenant_id / deleted_at：否则拿到别家或已删除记录的 id 就能读走它的状态，
    // 后续基于脏状态做的流转判定也就跟着错。
    let row = sqlx::query(
        "SELECT status FROM mes.material_requirements \
         WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut *scope)
    .await
    .map_err(|e| {
        tracing::error!("读取物料需求状态失败: {}", e);
        StatusLookupError::Db
    })?;
    let Some(row) = row else {
        return Err(StatusLookupError::NotFound);
    };
    // status 列可空（建表只有 DEFAULT 'draft'），NULL 与空串都按数据异常处理。
    let raw = row
        .try_get::<Option<String>, _>("status")
        .map_err(|e| {
            tracing::error!("读取物料需求状态列失败: {}", e);
            StatusLookupError::Db
        })?
        .unwrap_or_default()
        .trim()
        .to_string();
    if raw.is_empty() {
        return Err(StatusLookupError::Corrupt);
    }
    MaterialRequirementStatus::from_db_str(&raw).ok_or(StatusLookupError::Corrupt)
}

/// status 列 NOT NULL + DEFAULT 'draft'，空串只可能是历史脏数据，回落默认值。
fn normalize_material_requirement_status(raw: String) -> String {
    if raw.trim().is_empty() {
        MaterialRequirementStatus::DEFAULT.as_db_str().to_string()
    } else {
        raw
    }
}

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/material-requirements",
            get(list_material_requirements).post(create_material_requirement),
        )
        .route(
            "/material-requirements/{id}",
            get(get_material_requirement)
                .put(update_material_requirement)
                .delete(delete_material_requirement),
        )
        .route(
            "/material-requirements/calculate",
            post(calculate_requirements),
        )
        .route(
            "/material-requirements/{id}/confirm",
            put(confirm_requirement),
        )
        .route(
            "/material-requirements/{id}/release",
            put(release_requirement),
        )
}

#[derive(Debug, Clone, Deserialize)]
pub struct ListMaterialRequirementsQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    search: Option<String>,
    status: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateMaterialRequirementRequest {
    pub order_id: Option<String>,
    pub product_code: String,
    pub product_name: String,
    pub material_code: String,
    pub material_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub required_quantity: f64,
    pub required_date: String,
    pub priority: Option<String>,
    pub source_type: Option<String>,
    pub remark: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateMaterialRequirementRequest {
    pub required_quantity: Option<f64>,
    pub available_quantity: Option<f64>,
    pub required_date: Option<String>,
    pub priority: Option<String>,
    pub status: Option<String>,
    pub remark: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MaterialRequirementResponse {
    pub id: String,
    pub mrp_no: String,
    pub order_id: Option<String>,
    pub order_number: Option<String>,
    pub product_code: String,
    pub product_name: String,
    pub material_code: String,
    pub material_name: String,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub required_quantity: f64,
    pub available_quantity: Option<f64>,
    pub shortfall_quantity: Option<f64>,
    pub required_date: String,
    pub priority: Option<String>,
    pub status: String,
    pub source_type: Option<String>,
    pub remark: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 把 `mes.material_requirements` 的一行解成响应体。
///
/// 该表的列型在历史上被多次 `ALTER` 过（`required_date` 实际是 `varchar(32)` 而不是
/// `date`，`status` 可空），所以这里逐列 `try_get` 而不是依赖宏生成的强类型行结构：
/// 一处列型漂移只影响单列，不会让整页 500。
fn material_requirement_from_row(row: &sqlx::postgres::PgRow) -> MaterialRequirementResponse {
    let id = row.try_get::<Uuid, _>("id").unwrap_or_default();
    if id.is_nil() {
        tracing::error!("物料需求 id 解码失败，返回空 ID");
    }
    MaterialRequirementResponse {
        id: id.to_string(),
        mrp_no: row.try_get::<String, _>("mrp_no").unwrap_or_default(),
        order_id: row
            .try_get::<Option<Uuid>, _>("order_id")
            .ok()
            .flatten()
            .map(|u| u.to_string()),
        order_number: row
            .try_get::<Option<String>, _>("order_number")
            .ok()
            .flatten(),
        product_code: row.try_get::<String, _>("product_code").unwrap_or_default(),
        product_name: row.try_get::<String, _>("product_name").unwrap_or_default(),
        material_code: row
            .try_get::<String, _>("material_code")
            .unwrap_or_default(),
        material_name: row
            .try_get::<String, _>("material_name")
            .unwrap_or_default(),
        specification: row
            .try_get::<Option<String>, _>("specification")
            .ok()
            .flatten(),
        unit: row.try_get::<Option<String>, _>("unit").ok().flatten(),
        required_quantity: big_decimal_to_f64(
            row.try_get::<Option<BigDecimal>, _>("required_quantity")
                .ok()
                .flatten(),
        ),
        available_quantity: Some(big_decimal_to_f64(
            row.try_get::<Option<BigDecimal>, _>("available_quantity")
                .ok()
                .flatten(),
        )),
        shortfall_quantity: Some(big_decimal_to_f64(
            row.try_get::<Option<BigDecimal>, _>("shortfall_quantity")
                .ok()
                .flatten(),
        )),
        required_date: row
            .try_get::<String, _>("required_date")
            .unwrap_or_default(),
        priority: row.try_get::<Option<String>, _>("priority").ok().flatten(),
        status: normalize_material_requirement_status(
            row.try_get::<Option<String>, _>("status")
                .ok()
                .flatten()
                .unwrap_or_default(),
        ),
        source_type: row
            .try_get::<Option<String>, _>("source_type")
            .ok()
            .flatten(),
        remark: row.try_get::<Option<String>, _>("remark").ok().flatten(),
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
    }
}

const MR_COLUMNS: &str = "id, mrp_no, order_id, order_number, product_code, product_name, \
     material_code, material_name, specification, unit, required_quantity, \
     available_quantity, shortfall_quantity, required_date, priority, status, \
     source_type, remark, created_at, updated_at";

/// 把「当天」格式化成 `required_date` 列（varchar(32)）能接受的样子。
fn today_required_date() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// 校验并规范化 `required_date`：列是 varchar(32)，历史数据有 `YYYY-MM-DD` 与
/// `YYYY-MM-DD HH:MM:SS` 两种写法，统一成前者；空串/格式非法一律 400，不再静默落空。
fn parse_required_date(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("需求日期不能为空".to_string());
    }
    if raw.len() > 32 {
        return Err("需求日期格式不正确".to_string());
    }
    for fmt in [
        "%Y-%m-%d",
        "%Y-%m-%d %H:%M:%S",
        "%Y/%m/%d",
        "%Y-%m-%dT%H:%M:%S",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(raw, fmt) {
            return Ok(dt.date().format("%Y-%m-%d").to_string());
        }
        if let Ok(d) = chrono::NaiveDate::parse_from_str(raw, fmt) {
            return Ok(d.format("%Y-%m-%d").to_string());
        }
    }
    Err("需求日期格式不正确，应为 YYYY-MM-DD".to_string())
}

/// 数量必须有限、非负且在 `numeric(12,4)` 能容纳的范围内。
fn parse_quantity(value: f64, field: &str) -> Result<BigDecimal, String> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!("{}必须是有限非负数", field));
    }
    // numeric(12,4)：整数部分最多 8 位
    if value >= 100_000_000.0 {
        return Err(format!("{}超出允许范围", field));
    }
    BigDecimal::from_str(&value.to_string()).map_err(|_| format!("{}格式不正确", field))
}

/// 去空白后判空：空串/纯空白视为未填。
fn trimmed(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn trimmed_opt(raw: Option<&str>) -> Option<String> {
    raw.and_then(trimmed)
}

/// `mrp_no` 列 varchar(64) 且带 UNIQUE 约束：秒级时间戳 + 6 位随机后缀，撞号概率可忽略。
fn generate_mrp_no() -> String {
    // 用 UUID 前 6 位十六进制做后缀，避免依赖 rand 的版本差异。
    let suffix: String = Uuid::new_v4()
        .simple()
        .to_string()
        .chars()
        .take(6)
        .collect();
    format!("MRP{}{}", Utc::now().format("%Y%m%d%H%M%S"), suffix)
}

fn is_unique_violation(error: &sqlx::Error) -> bool {
    matches!(
        error,
        sqlx::Error::Database(db_err) if db_err.code().as_deref() == Some("23505")
    )
}

fn naive_to_utc(dt: Option<DateTime<Utc>>) -> DateTime<Utc> {
    match dt {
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
    path = "/api/mes/material-requirements",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Material"
)]
#[allow(clippy::as_conversions)]
pub async fn list_material_requirements(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Query(query): Query<ListMaterialRequirementsQuery>,
) -> ApiResponse<serde_json::Value> {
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
            return ApiResponse::server_error("获取物料需求列表失败");
        }
    };

    // page=0 或负数会让 offset 变负，PostgreSQL 直接抛 "OFFSET must not be negative" → 500；
    // page_size 无上限则可被拉成全表扫描。
    let page = query.page.unwrap_or(1).max(1) as i64;
    let page_size = query.page_size.unwrap_or(10).clamp(1, 200) as i64;
    let offset = (page - 1) * page_size;

    // 固定占位符：$1 tenant、$2 status、$3 search（四列共用）、$4/$5 LIMIT/OFFSET。
    // material_requirements 是业务表：服务身份缺租户头同样 400，读路径也不回落到默认租户。
    let tenant_id: Uuid = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };
    let status: Option<String> = match query.status.as_deref().map(str::trim) {
        Some(raw) if !raw.is_empty() && !raw.eq_ignore_ascii_case("all") => {
            let Some(status) = MaterialRequirementStatus::from_db_str(raw) else {
                return ApiResponse::bad_request("无效的物料需求状态");
            };
            Some(status.as_db_str().to_string())
        }
        _ => None,
    };
    let search: Option<String> = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", s));

    // 原 WHERE 只有 status/search，既没有 tenant_id 也没有 deleted_at：
    // 列表接口等于把全库所有租户的物料需求（含已软删的）一次性摊给任何登录用户。
    macro_rules! mr_where {
        () => {
            " WHERE tenant_id = $1::uuid \
             AND deleted_at IS NULL \
             AND ($2::text IS NULL OR status = $2::text) \
             AND ($3::text IS NULL OR material_code ILIKE $3::text \
                             OR material_name ILIKE $3::text \
                             OR product_code ILIKE $3::text \
                             OR product_name ILIKE $3::text)"
        };
    }

    let count_sql = concat!(
        "SELECT COUNT(*) as total FROM mes.material_requirements",
        mr_where!()
    );

    let count_query = sqlx::query_scalar::<_, i64>(count_sql)
        .bind(tenant_id)
        .bind(status.as_deref())
        .bind(search.as_deref());

    let total: i64 = match count_query.fetch_one(&mut scope).await {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Failed to count material requirements: {}", e);
            return ApiResponse::server_error("获取物料需求列表失败");
        }
    };

    let fetch_sql = concat!(
        r#"
        SELECT 
            id, mrp_no, order_id, order_number, product_code, product_name,
            material_code, material_name, specification, unit, required_quantity,
            available_quantity, shortfall_quantity, required_date, priority,
            status, source_type, remark, created_at, updated_at
        FROM mes.material_requirements"#,
        mr_where!(),
        r#"
        ORDER BY created_at DESC
        LIMIT $4 OFFSET $5
        "#
    );

    let fetch_query = sqlx::query(fetch_sql)
        .bind(tenant_id)
        .bind(status.as_deref())
        .bind(search.as_deref())
        .bind(page_size)
        .bind(offset);

    let requirements = match fetch_query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to fetch material requirements: {}", e);
            return ApiResponse::server_error("获取物料需求列表失败");
        }
    };

    let requirements: Vec<MaterialRequirementResponse> = requirements
        .iter()
        .map(material_requirement_from_row)
        .collect();

    ApiResponse::success(
        serde_json::json!({
            "requirements": requirements,
            "total": total,
            "page": page,
            "page_size": page_size,
        }),
        "获取物料需求列表成功",
    )
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["mes:read"])),
    path = "/api/mes/material-requirements/{id}",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Material"
)]
pub async fn get_material_requirement(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResponse<MaterialRequirementResponse> {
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
            return ApiResponse::server_error("获取物料需求失败");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的物料需求ID");
        }
    };

    let tenant_id: Uuid = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    // 原 SQL 只有 `WHERE id = $1`：任何租户拿到别家 UUID 就能读明细，已软删的记录也照读。
    let sql = format!(
        "SELECT {MR_COLUMNS} FROM mes.material_requirements \
         WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL"
    );
    let result = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(uuid)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;

    match result {
        Ok(Some(row)) => {
            ApiResponse::success(material_requirement_from_row(&row), "获取物料需求成功")
        }
        Ok(None) => ApiResponse::not_found("物料需求不存在"),
        Err(e) => {
            tracing::error!("Failed to get material requirement: {}", e);
            ApiResponse::server_error("获取物料需求失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    post,
    path = "/api/mes/material-requirements",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn create_material_requirement(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(body): Json<CreateMaterialRequirementRequest>,
) -> ApiResponse<MaterialRequirementResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    // material_requirements 是业务表：服务身份缺租户头同样 400，写路径必须有确定租户。
    let tenant_id: Uuid = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    // 入参一律先校验再落库：原先 order_id 非法静默变 NULL、required_quantity 非法静默变 0、
    // required_date 解析失败静默丢空，接口都返回 200，调用方拿到的是被悄悄改过的数据。
    let Some(product_code) = trimmed(&body.product_code) else {
        return ApiResponse::bad_request("产品编码不能为空");
    };
    let Some(product_name) = trimmed(&body.product_name) else {
        return ApiResponse::bad_request("产品名称不能为空");
    };
    let Some(material_code) = trimmed(&body.material_code) else {
        return ApiResponse::bad_request("物料编码不能为空");
    };
    let Some(material_name) = trimmed(&body.material_name) else {
        return ApiResponse::bad_request("物料名称不能为空");
    };
    let required_quantity = match parse_quantity(body.required_quantity, "需求数量") {
        Ok(q) => q,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let required_date = match parse_required_date(&body.required_date) {
        Ok(d) => d,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let order_id = match body.order_id.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) => match Uuid::parse_str(raw) {
            Ok(u) => Some(u),
            Err(_) => return ApiResponse::bad_request("无效的生产订单ID"),
        },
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
            tracing::error!(
                "Failed to begin scope for create_material_requirement: {}",
                e
            );
            return ApiResponse::server_error("创建物料需求失败");
        }
    };

    // order_number 原先把 body.order_id（UUID 字符串）直接写进去，等于把主键当订单号落库。
    // 正确做法是回查同租户的生产订单，取真实订单号；订单不存在就直接 404 而不是写脏数据。
    let order_number = match order_id {
        None => None,
        Some(order_uuid) => {
            let lookup = sqlx::query_scalar::<_, Option<String>>(
                "SELECT order_number FROM mes.production_orders \
                 WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL",
            )
            .bind(order_uuid)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await;
            match lookup {
                Ok(Some(number)) => number,
                Ok(None) => {
                    let _ = scope.rollback().await;
                    return ApiResponse::not_found("生产订单不存在");
                }
                Err(e) => {
                    tracing::error!("Failed to load production order: {}", e);
                    let _ = scope.rollback().await;
                    return ApiResponse::server_error("创建物料需求失败");
                }
            }
        }
    };

    let insert_sql = format!(
        "INSERT INTO mes.material_requirements (\
            mrp_no, order_id, order_number, product_code, product_name, \
            material_code, material_name, specification, unit, required_quantity, \
            required_date, priority, source_type, remark, status, tenant_id\
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16) \
         RETURNING {MR_COLUMNS}"
    );

    // mrp_no 上挂了 UNIQUE 约束（material_requirements_mrp_no_key），秒级时间戳同秒必撞；
    // 这里带随机后缀，并在唯一冲突时重试一次，避免并发下 500。
    let mut last_error: Option<sqlx::Error> = None;
    let mut created = None;
    for _ in 0..2 {
        let mrp_no = generate_mrp_no();
        let result = sqlx::query(sqlx::AssertSqlSafe(insert_sql.clone()))
            .bind(&mrp_no)
            .bind(order_id)
            .bind(order_number.as_deref())
            .bind(&product_code)
            .bind(&product_name)
            .bind(&material_code)
            .bind(&material_name)
            .bind(trimmed_opt(body.specification.as_deref()))
            .bind(trimmed_opt(body.unit.as_deref()))
            .bind(&required_quantity)
            .bind(&required_date)
            .bind(trimmed_opt(body.priority.as_deref()))
            .bind(trimmed_opt(body.source_type.as_deref()))
            .bind(trimmed_opt(body.remark.as_deref()))
            .bind(MaterialRequirementStatus::DEFAULT.as_db_str())
            .bind(tenant_id)
            .fetch_one(&mut scope)
            .await;
        match result {
            Ok(row) => {
                created = Some(row);
                break;
            }
            Err(e) if is_unique_violation(&e) => {
                tracing::warn!("mrp_no 冲突，重试一次: {}", e);
                last_error = Some(e);
            }
            Err(e) => {
                tracing::error!("Failed to create material requirement: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("创建物料需求失败");
            }
        }
    }

    let Some(row) = created else {
        if let Some(e) = last_error {
            tracing::error!("Failed to create material requirement after retry: {}", e);
        }
        let _ = scope.rollback().await;
        return ApiResponse::conflict("物料需求单号冲突，请重试");
    };

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit material requirement: {}", e);
        return ApiResponse::server_error("创建物料需求失败");
    }

    ApiResponse::success(material_requirement_from_row(&row), "创建物料需求成功")
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    put,
    path = "/api/mes/material-requirements/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn update_material_requirement(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(body): Json<UpdateMaterialRequirementRequest>,
) -> ApiResponse<MaterialRequirementResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }

    // 入参先校验：原实现把非法数量静默丢弃（不更新也不报错），把非法日期原样 bind 到列上。
    let required_quantity = match body.required_quantity {
        None => None,
        Some(v) => match parse_quantity(v, "需求数量") {
            Ok(q) => Some(q),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
    };
    let available_quantity = match body.available_quantity {
        None => None,
        Some(v) => match parse_quantity(v, "可用数量") {
            Ok(q) => Some(q),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
    };
    let required_date = match body.required_date.as_deref() {
        None => None,
        Some(raw) => match parse_required_date(raw) {
            Ok(d) => Some(d),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
    };
    let status = match body.status.as_deref() {
        None => None,
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => match MaterialRequirementStatus::from_db_str(raw) {
            Some(status) => Some(status),
            None => return ApiResponse::bad_request("无效的物料需求状态"),
        },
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
            return ApiResponse::server_error("更新物料需求失败");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的物料需求ID");
        }
    };

    let tenant_id: Uuid = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    let current_status = match load_requirement_status(&mut scope, uuid, tenant_id).await {
        Ok(status) => status,
        Err(StatusLookupError::NotFound) => return ApiResponse::not_found("物料需求不存在"),
        Err(StatusLookupError::Corrupt) => return ApiResponse::conflict("物料需求状态数据异常"),
        Err(StatusLookupError::Db) => return ApiResponse::server_error("读取物料需求状态失败"),
    };
    if let Some(target) = status {
        if let Err(message) = current_status.can_transition_to(target) {
            return ApiResponse::bad_request(&message);
        }
    }

    // 缺口只写非负值：原式 req - avail 在可用量大于需求量时会写入负数，下游按「缺口」取数会算错。
    // WHERE 补 tenant_id：原实现只按 id + status 匹配，跨租户可用任意 UUID 改别家数据。
    let update_sql = format!(
        "UPDATE mes.material_requirements SET \
            required_quantity = COALESCE($1, required_quantity), \
            available_quantity = COALESCE($2, available_quantity), \
            shortfall_quantity = GREATEST( \
                COALESCE($1, required_quantity) - COALESCE($2, available_quantity), 0), \
            required_date = COALESCE($3, required_date), \
            priority = COALESCE($4, priority), \
            status = COALESCE($5, status), \
            remark = COALESCE($6, remark), \
            updated_at = NOW() \
         WHERE id = $7::uuid AND status = $8 AND tenant_id = $9::uuid AND deleted_at IS NULL \
         RETURNING {MR_COLUMNS}"
    );

    let result = sqlx::query(sqlx::AssertSqlSafe(update_sql))
        .bind(required_quantity)
        .bind(available_quantity)
        .bind(required_date)
        .bind(trimmed_opt(body.priority.as_deref()))
        .bind(status.map(MaterialRequirementStatus::as_db_str))
        .bind(trimmed_opt(body.remark.as_deref()))
        .bind(uuid)
        .bind(current_status.as_db_str())
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;

    let should_commit = matches!(result.as_ref(), Ok(Some(_)));
    if should_commit {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit material requirement update: {}", e);
            return ApiResponse::server_error("更新物料需求失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    match result {
        Ok(Some(row)) => {
            ApiResponse::success(material_requirement_from_row(&row), "更新物料需求成功")
        }
        Ok(None) => ApiResponse::conflict("物料需求状态已被并发修改，请刷新后重试"),
        Err(e) => {
            tracing::error!("Failed to update material requirement: {}", e);
            ApiResponse::server_error("更新物料需求失败")
        }
    }
}

#[utoipa::path(
    security(("BearerAuth" = ["mes:write"])),
    delete,
    path = "/api/mes/material-requirements/{id}",
    tag = "mes",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_material_requirement(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResponse<String> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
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
            return ApiResponse::server_error("删除物料需求失败");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的物料需求ID");
        }
    };

    let tenant_id: Uuid = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    // 原实现是 `DELETE ... WHERE id = $1`：物理删除、无租户、无软删判定，也不看影响行数——
    // 删一条别人的记录、删一条不存在的记录都会返回「删除成功」。表上已有 deleted_at，
    // 统一改软删；对已软删的记录重复删除按幂等处理（仍返回成功但不改动行）。
    let result = sqlx::query(
        "UPDATE mes.material_requirements SET deleted_at = NOW(), updated_at = NOW() \
         WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(uuid)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    match result {
        Ok(done) => {
            if done.rows_affected() == 0 {
                let exists = sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM mes.material_requirements \
                     WHERE id = $1::uuid AND tenant_id = $2::uuid",
                )
                .bind(uuid)
                .bind(tenant_id)
                .fetch_one(&mut scope)
                .await;
                let _ = scope.rollback().await;
                return match exists {
                    Ok(count) if count > 0 => {
                        ApiResponse::success(id, "物料需求已删除，无需重复操作")
                    }
                    Ok(_) => ApiResponse::not_found("物料需求不存在"),
                    Err(e) => {
                        tracing::error!("Failed to check material requirement existence: {}", e);
                        ApiResponse::server_error("删除物料需求失败")
                    }
                };
            }
            if let Err(e) = scope.commit().await {
                tracing::error!("Failed to commit material requirement delete: {}", e);
                return ApiResponse::server_error("删除物料需求失败");
            }
            ApiResponse::success(id, "删除物料需求成功")
        }
        Err(e) => {
            let _ = scope.rollback().await;
            tracing::error!("Failed to delete material requirement: {}", e);
            ApiResponse::server_error("删除物料需求失败")
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CalculateRequirementsRequest {
    pub order_id: String,
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/material-requirements/calculate",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Material"
)]
pub async fn calculate_requirements(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Json(body): Json<CalculateRequirementsRequest>,
) -> ApiResponse<Vec<MaterialRequirementResponse>> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
        return e;
    }
    // 写路径必须有确定租户：先于订单查询判定，服务身份缺租户头一律 400。
    let tenant_id: Uuid = match require_tenant(&claims, &headers) {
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
            tracing::error!("建立写作用域失败: {}", e);
            return ApiResponse::server_error("物料需求计算失败");
        }
    };

    let order_uuid = match Uuid::parse_str(&body.order_id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的订单ID");
        }
    };

    // 原查询只有 `WHERE id = $1`：既没有 tenant 也没有 deleted_at，
    // 拿别家的订单号就能把本租户的物料需求算到别人的订单上（order_id 还会落成外键脏值）。
    let order_result = sqlx::query(
        "SELECT order_number, product_code, product_name, quantity, planned_start_date \
         FROM mes.production_orders \
         WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL",
    )
    .bind(order_uuid)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    let order = match order_result {
        Ok(Some(row)) => row,
        Ok(None) => return ApiResponse::not_found("生产订单不存在"),
        Err(e) => {
            tracing::error!("Failed to get production order: {}", e);
            return ApiResponse::server_error("获取生产订单失败");
        }
    };

    let order_number: Option<String> = order.try_get("order_number").ok().flatten();
    let product_code: String = order.try_get("product_code").unwrap_or_default();
    let product_name: String = order.try_get("product_name").unwrap_or_default();
    let order_quantity: BigDecimal = match order.try_get::<Option<BigDecimal>, _>("quantity") {
        Ok(Some(q)) => q,
        Ok(None) => return ApiResponse::bad_request("生产订单数量缺失，无法计算物料需求"),
        Err(e) => {
            tracing::error!("Failed to decode production order quantity: {}", e);
            return ApiResponse::server_error("生产订单数量异常");
        }
    };
    let planned_start: Option<chrono::NaiveDate> =
        order.try_get("planned_start_date").ok().flatten();
    // 需求日期原先是「现在」的字符串，与订单计划完全脱钩；改为订单计划开工日，缺失才退今天。
    let required_date = planned_start
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_else(today_required_date);

    // BOM 只取 active 版本，且两份 deleted_at 都要判：
    // 原查询不看 tenant/status/软删，会把别家的、已停用甚至已删除的 BOM 当成本产品的用料。
    let bom_items_result = sqlx::query(
        "SELECT bi.material_code, bi.material_name, bi.specification, bi.unit, bi.quantity \
         FROM mes.bom_items bi \
         JOIN mes.material_boms mb ON bi.bom_id = mb.id \
         WHERE mb.product_code = $1 \
           AND mb.tenant_id = $2::uuid \
           AND mb.status = 'active' \
           AND mb.deleted_at IS NULL \
           AND bi.deleted_at IS NULL",
    )
    .bind(&product_code)
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await;

    let bom_items = match bom_items_result {
        Ok(items) => items,
        Err(e) => {
            // 原来只 warn 一句就继续，最终返回 200 + 空数组，调用方以为「没有物料需求」。
            tracing::error!("Failed to get BOM items: {}", e);
            return ApiResponse::server_error("读取 BOM 明细失败");
        }
    };

    if bom_items.is_empty() {
        return ApiResponse::bad_request("该产品没有生效的 BOM，无法计算物料需求");
    }

    // 幂等：同一订单已存在 draft/confirmed 的同类物料需求时跳过，避免重复点击产出多套单据。
    let existing_codes: Vec<String> = match sqlx::query_scalar::<_, String>(
        "SELECT material_code FROM mes.material_requirements \
         WHERE order_id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL \
           AND status IN ('draft', 'confirmed')",
    )
    .bind(order_uuid)
    .bind(tenant_id)
    .fetch_all(&mut scope)
    .await
    {
        Ok(codes) => codes,
        Err(e) => {
            tracing::error!("Failed to load existing requirements: {}", e);
            return ApiResponse::server_error("检查已有物料需求失败");
        }
    };

    let insert_sql = format!(
        "INSERT INTO mes.material_requirements (\
            mrp_no, order_id, order_number, product_code, product_name, \
            material_code, material_name, specification, unit, required_quantity, \
            required_date, priority, source_type, status, tenant_id\
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15) \
         RETURNING {MR_COLUMNS}"
    );

    let mut requirements: Vec<MaterialRequirementResponse> = Vec::new();
    for item in bom_items {
        let material_code: String = item.try_get("material_code").unwrap_or_default();
        if material_code.is_empty() {
            tracing::error!("BOM 明细缺少物料编码，跳过该行");
            continue;
        }
        if existing_codes.contains(&material_code) {
            continue;
        }

        let material_name: String = item.try_get("material_name").unwrap_or_default();
        let specification: Option<String> = item.try_get("specification").ok().flatten();
        let unit: Option<String> = item.try_get("unit").ok().flatten();
        let per_unit: BigDecimal = match item.try_get::<Option<BigDecimal>, _>("quantity") {
            Ok(Some(q)) => q,
            _ => {
                tracing::error!("BOM 明细 {} 的用量缺失，跳过该行", material_code);
                continue;
            }
        };

        // 单条失败一律回滚报错：原先 `if let Ok(r)` 静默跳过，返回的 200 里少的行无人知晓。
        let required_quantity = per_unit * order_quantity.clone();
        if required_quantity >= BigDecimal::from(100_000_000) {
            let _ = scope.rollback().await;
            return ApiResponse::bad_request(&format!(
                "物料 {} 的需求数量超出允许范围",
                material_code
            ));
        }

        let result = sqlx::query(sqlx::AssertSqlSafe(insert_sql.clone()))
            .bind(generate_mrp_no())
            .bind(order_uuid)
            .bind(order_number.as_deref())
            .bind(&product_code)
            .bind(&product_name)
            .bind(&material_code)
            .bind(&material_name)
            .bind(specification)
            .bind(unit)
            .bind(&required_quantity)
            .bind(&required_date)
            .bind("normal")
            .bind("calculated")
            .bind(MaterialRequirementStatus::DEFAULT.as_db_str())
            .bind(tenant_id)
            .fetch_one(&mut scope)
            .await;

        match result {
            Ok(row) => requirements.push(material_requirement_from_row(&row)),
            Err(e) => {
                tracing::error!("Failed to insert material requirement: {}", e);
                let _ = scope.rollback().await;
                return ApiResponse::server_error("写入物料需求失败");
            }
        }
    }

    if requirements.is_empty() {
        // 全部命中幂等跳过：不提交空事务，直接告知调用方。
        let _ = scope.rollback().await;
        return ApiResponse::success(Vec::new(), "该订单的物料需求已生成，无需重复计算");
    }

    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit calculated requirements: {}", e);
        return ApiResponse::server_error("物料需求计算失败");
    }

    ApiResponse::success(requirements, "物料需求计算成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/material-requirements/{id}/confirm",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Material"
)]
pub async fn confirm_requirement(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResponse<MaterialRequirementResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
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
            return ApiResponse::server_error("确认物料需求失败");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的物料需求ID");
        }
    };

    let tenant_id: Uuid = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    let current_status = match load_requirement_status(&mut scope, uuid, tenant_id).await {
        Ok(status) => status,
        Err(StatusLookupError::NotFound) => return ApiResponse::not_found("物料需求不存在"),
        Err(StatusLookupError::Corrupt) => return ApiResponse::conflict("物料需求状态数据异常"),
        Err(StatusLookupError::Db) => return ApiResponse::server_error("读取物料需求状态失败"),
    };
    let target_status = MaterialRequirementStatus::Confirmed;
    if let Err(message) = current_status.can_transition_to(target_status) {
        return ApiResponse::bad_request(&message);
    }
    // WHERE 补 tenant_id：原先只按 id + status 匹配，跨租户可直接推进别人家的单据状态。
    let update_sql = format!(
        "UPDATE mes.material_requirements SET status = $2, updated_at = NOW() \
         WHERE id = $1::uuid AND status = $3 AND tenant_id = $4::uuid AND deleted_at IS NULL \
         RETURNING {MR_COLUMNS}"
    );
    let result = sqlx::query(sqlx::AssertSqlSafe(update_sql))
        .bind(uuid)
        .bind(target_status.as_db_str())
        .bind(current_status.as_db_str())
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;

    let should_commit = matches!(result.as_ref(), Ok(Some(_)));
    if should_commit {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit confirm requirement: {}", e);
            return ApiResponse::server_error("确认物料需求失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    match result {
        Ok(Some(row)) => {
            ApiResponse::success(material_requirement_from_row(&row), "确认物料需求成功")
        }
        Ok(None) => ApiResponse::conflict("物料需求状态已被并发修改，请刷新后重试"),
        Err(e) => {
            tracing::error!("Failed to confirm material requirement: {}", e);
            ApiResponse::server_error("确认物料需求失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["mes:write"])),
    path = "/api/mes/material-requirements/{id}/release",
    params(
("id" = String, Path, description = "id")
    ),
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "Material"
)]
pub async fn release_requirement(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResponse<MaterialRequirementResponse> {
    if let Err(e) = check_permission(&claims, &ModulePermission::WorkStationWrite).await {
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
            return ApiResponse::server_error("下发物料需求失败");
        }
    };

    let uuid = match Uuid::parse_str(&id) {
        Ok(u) => u,
        Err(_) => {
            return ApiResponse::bad_request("无效的物料需求ID");
        }
    };

    let tenant_id: Uuid = match require_tenant(&claims, &headers) {
        Ok(t) => t,
        Err((_code, msg)) => return ApiResponse::bad_request(&msg),
    };

    let current_status = match load_requirement_status(&mut scope, uuid, tenant_id).await {
        Ok(status) => status,
        Err(StatusLookupError::NotFound) => return ApiResponse::not_found("物料需求不存在"),
        Err(StatusLookupError::Corrupt) => return ApiResponse::conflict("物料需求状态数据异常"),
        Err(StatusLookupError::Db) => return ApiResponse::server_error("读取物料需求状态失败"),
    };
    let target_status = MaterialRequirementStatus::Released;
    if let Err(message) = current_status.can_transition_to(target_status) {
        return ApiResponse::bad_request(&message);
    }
    // WHERE 补 tenant_id：同 confirm，原实现缺租户谓词。
    let update_sql = format!(
        "UPDATE mes.material_requirements SET status = $2, updated_at = NOW() \
         WHERE id = $1::uuid AND status = $3 AND tenant_id = $4::uuid AND deleted_at IS NULL \
         RETURNING {MR_COLUMNS}"
    );
    let result = sqlx::query(sqlx::AssertSqlSafe(update_sql))
        .bind(uuid)
        .bind(target_status.as_db_str())
        .bind(current_status.as_db_str())
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await;

    let should_commit = matches!(result.as_ref(), Ok(Some(_)));
    if should_commit {
        if let Err(e) = scope.commit().await {
            tracing::error!("Failed to commit release requirement: {}", e);
            return ApiResponse::server_error("下发物料需求失败");
        }
    } else {
        let _ = scope.rollback().await;
    }

    match result {
        Ok(Some(row)) => {
            ApiResponse::success(material_requirement_from_row(&row), "下发物料需求成功")
        }
        Ok(None) => ApiResponse::conflict("物料需求状态已被并发修改，请刷新后重试"),
        Err(e) => {
            tracing::error!("Failed to release material requirement: {}", e);
            ApiResponse::server_error("下发物料需求失败")
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use topems_shared_db::decimal::big_decimal_to_f64_non_opt;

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
    fn big_decimal_to_f64_some() {
        let bd: BigDecimal = "1.25".parse().unwrap();
        assert_eq!(big_decimal_to_f64(Some(bd)), 1.25);
    }

    #[test]
    fn big_decimal_to_f64_none() {
        assert_eq!(big_decimal_to_f64(None), 0.0);
    }

    #[test]
    fn big_decimal_to_f64_negative() {
        let bd: BigDecimal = "-7.5".parse().unwrap();
        assert_eq!(big_decimal_to_f64(Some(bd)), -7.5);
    }

    #[test]
    fn big_decimal_to_f64_non_opt_some() {
        let bd: BigDecimal = "99.99".parse().unwrap();
        assert_eq!(big_decimal_to_f64_non_opt(bd), 99.99);
    }

    #[test]
    fn big_decimal_to_f64_non_opt_negative() {
        let bd: BigDecimal = "-0.01".parse().unwrap();
        assert_eq!(big_decimal_to_f64_non_opt(bd), -0.01);
    }

    #[test]
    fn required_date_accepts_known_formats() {
        assert_eq!(parse_required_date("2026-03-10").unwrap(), "2026-03-10");
        assert_eq!(
            parse_required_date("2026-03-10 08:30:00").unwrap(),
            "2026-03-10"
        );
        assert_eq!(parse_required_date(" 2026/03/10 ").unwrap(), "2026-03-10");
    }

    #[test]
    fn required_date_rejects_blank_and_garbage() {
        assert!(parse_required_date("").is_err());
        assert!(parse_required_date("   ").is_err());
        assert!(parse_required_date("not-a-date").is_err());
        assert!(parse_required_date("2026-13-40").is_err());
    }

    #[test]
    fn quantity_rejects_negative_nan_and_overflow() {
        assert!(parse_quantity(-1.0, "需求数量").is_err());
        assert!(parse_quantity(f64::NAN, "需求数量").is_err());
        assert!(parse_quantity(f64::INFINITY, "需求数量").is_err());
        // numeric(12,4) 整数部分最多 8 位
        assert!(parse_quantity(100_000_000.0, "需求数量").is_err());
        assert_eq!(parse_quantity(1.5, "需求数量").unwrap().to_string(), "1.5");
        assert_eq!(parse_quantity(0.0, "需求数量").unwrap().to_string(), "0");
    }

    #[test]
    fn mrp_no_stays_within_column_and_is_unique_per_call() {
        let mut seen = std::collections::HashSet::new();
        for _ in 0..64 {
            let no = generate_mrp_no();
            assert!(no.starts_with("MRP"), "got {}", no);
            // mrp_no varchar(64)
            assert!(no.len() <= 64, "got {}", no);
            assert!(seen.insert(no), "mrp_no 重复");
        }
    }

    #[test]
    fn trimmed_treats_blank_as_missing() {
        assert_eq!(trimmed("  a "), Some("a".to_string()));
        assert_eq!(trimmed("   "), None);
        assert_eq!(trimmed(""), None);
        assert_eq!(trimmed_opt(Some("  ")), None);
        assert_eq!(trimmed_opt(None), None);
    }
}
