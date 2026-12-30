use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    routing::*,
    Json, Router,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::resolve_create_tenant;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::ApiState;
use crate::modules::audit::{log_audit_event, AuditEventParams};
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::PaginatedResponse;
use topems_shared_core::{response::ApiResponse, TopemsError};

/// 资产状态合法值。
///
/// 前端 `schemas/finance/fixedAsset.ts` 维护 4 个业务值（active/idle/depreciated/retired），
/// 历史契约（`20261202000007_status_check_batch1.sql` 曾加的 CHECK，后于
/// `20261202000009_revert_borrowed_status_checks.sql` DROP）另有 7 个值。两者取并集，
/// 保证历史数据仍可按原状态检索，同时拦住乱传值导致的「筛选静默退化为全量」。
const FIXED_ASSET_STATUSES: [&str; 11] = [
    "active",
    "idle",
    "depreciated",
    "retired",
    "accepted",
    "archived",
    "destroyed",
    "inactive",
    "pending",
    "pending_destruction",
    "rejected",
];

/// 参与折旧计提的状态：未报废、未提足的资产都应继续计提。
///
/// 原实现只取 `status = 'active'`，一旦资产被标记为「闲置」就永久停止折旧，
/// 与会计口径（闲置固定资产照提折旧）相反。
const DEPRECIABLE_STATUSES: [&str; 2] = ["active", "idle"];

/// 折旧方法合法值，与前端 `depreciation_method` 下拉一致。
const DEPRECIATION_METHODS: [&str; 3] = ["straight_line", "declining_balance", "sum_of_years"];

/// 直线法：唯一已实现的自动计提算法。
const DEPRECIATION_METHOD_STRAIGHT_LINE: &str = "straight_line";

/// 使用月数缺省值（表列 `useful_life_months` DEFAULT 0 会让折旧恒失败，故应用层兜底）。
const DEFAULT_USEFUL_LIFE_MONTHS: i32 = 36;

/// `asset_type` 缺省值：前端表单未提供该字段时的兜底，避免 NOT NULL 列写入失败。
const DEFAULT_ASSET_TYPE: &str = "general";

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct FixedAsset {
    pub id: Uuid,
    pub asset_code: String,
    pub asset_name: String,
    pub asset_type: String,
    pub asset_category: Option<String>,
    pub purchase_date: Option<NaiveDate>,
    pub original_value: f64,
    pub accumulated_depreciation: Option<f64>,
    pub net_value: Option<f64>,
    pub salvage_value: f64,
    pub expected_life: i32,
    pub monthly_depreciation: f64,
    pub depreciation_method: String,
    pub useful_life_months: i32,
    pub depreciation_period: String,
    pub department_id: Option<Uuid>,
    pub location: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CreateFixedAssetRequest {
    pub asset_code: String,
    pub asset_name: String,
    /// 资产类型；缺省时回落到 `asset_category`，再缺省为 `general`。
    pub asset_type: Option<String>,
    pub asset_category: Option<String>,
    /// 购置日期（表列 NOT NULL，缺省返回 400 而非落库 500）。
    pub purchase_date: Option<NaiveDate>,
    pub original_value: f64,
    /// 残值，取值区间 `[0, original_value)`。
    pub salvage_value: Option<f64>,
    pub depreciation_method: Option<String>,
    /// 使用月数；缺省时按 `expected_life`（年）×12 换算，再缺省 36。
    pub useful_life_months: Option<i32>,
    /// 预计使用年限（年），与前端表单字段同名。
    pub expected_life: Option<i32>,
    pub department_id: Option<Uuid>,
    pub location: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UpdateFixedAssetRequest {
    pub asset_name: Option<String>,
    pub asset_type: Option<String>,
    pub asset_category: Option<String>,
    pub purchase_date: Option<NaiveDate>,
    pub original_value: Option<f64>,
    /// 仅用于会计纠错；正常由折旧计提流程维护，取值 `[0, original_value]`。
    pub accumulated_depreciation: Option<f64>,
    pub salvage_value: Option<f64>,
    pub expected_life: Option<i32>,
    pub depreciation_method: Option<String>,
    pub useful_life_months: Option<i32>,
    pub department_id: Option<Uuid>,
    pub location: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct FixedAssetParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub asset_type: Option<String>,
    pub department_id: Option<String>,
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route(
            "/fixed-assets",
            get(list_fixed_assets).post(create_fixed_asset),
        )
        .route(
            "/fixed-assets/{id}",
            get(get_fixed_asset)
                .put(update_fixed_asset)
                .delete(delete_fixed_asset),
        )
        .route("/fixed-assets/depreciate", post(depreciate_assets))
}

// ============ 输入规整与校验（纯函数，便于单测） ============

/// 去除首尾空白；空串按「未提供」处理，避免 `" "` 绕过 `is_empty` 校验。
pub fn normalize_non_empty(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// 校验并规整资产状态。
pub fn validate_status(raw: &str) -> Result<String, String> {
    let value = raw.trim().to_ascii_lowercase();
    if value.is_empty() {
        return Err("资产状态不能为空".to_string());
    }
    if FIXED_ASSET_STATUSES.contains(&value.as_str()) {
        Ok(value)
    } else {
        Err(format!(
            "非法资产状态 \"{}\"，可选值: {}",
            raw,
            FIXED_ASSET_STATUSES.join("/")
        ))
    }
}

/// 校验并规整折旧方法。
pub fn normalize_depreciation_method(raw: Option<&str>) -> Result<String, String> {
    match normalize_non_empty(raw) {
        None => Ok(DEPRECIATION_METHOD_STRAIGHT_LINE.to_string()),
        Some(value) => {
            let lower = value.to_ascii_lowercase();
            if DEPRECIATION_METHODS.contains(&lower.as_str()) {
                Ok(lower)
            } else {
                Err(format!(
                    "非法折旧方法 \"{}\"，可选值: {}",
                    value,
                    DEPRECIATION_METHODS.join("/")
                ))
            }
        }
    }
}

/// 解析使用月数：显式月数优先，其次年限（年）×12，最后取缺省 36。
pub fn resolve_useful_life_months(
    useful_life_months: Option<i32>,
    expected_life_years: Option<i32>,
) -> Result<i32, String> {
    if let Some(months) = useful_life_months {
        if months <= 0 {
            return Err("使用月数必须大于 0".to_string());
        }
        return Ok(months);
    }
    if let Some(years) = expected_life_years {
        if years <= 0 {
            return Err("预计使用年限必须大于 0".to_string());
        }
        return Ok(years.saturating_mul(12));
    }
    Ok(DEFAULT_USEFUL_LIFE_MONTHS)
}

/// 由月数反推年限，保证 `expected_life`（生成列除数）恒为正。
pub fn months_to_years(useful_life_months: i32) -> i32 {
    if useful_life_months <= 0 {
        return 1;
    }
    ((useful_life_months + 11) / 12).max(1)
}

/// 校验折旧期间格式 `YYYY-MM`。
pub fn validate_period(raw: &str) -> Result<String, String> {
    let period = raw.trim();
    let bytes = period.as_bytes();
    if bytes.len() != 7 || bytes.get(4) != Some(&b'-') {
        return Err(format!("折旧期间格式应为 YYYY-MM，收到 \"{}\"", raw));
    }
    let (year_part, month_part) = match (period.get(0..4), period.get(5..7)) {
        (Some(year), Some(month)) => (year, month),
        _ => return Err(format!("折旧期间格式应为 YYYY-MM，收到 \"{}\"", raw)),
    };
    if !year_part.chars().all(|c| c.is_ascii_digit())
        || !month_part.chars().all(|c| c.is_ascii_digit())
    {
        return Err(format!("折旧期间格式应为 YYYY-MM，收到 \"{}\"", raw));
    }
    let month: u32 = month_part.parse().unwrap_or(0);
    if !(1..=12).contains(&month) {
        return Err(format!("折旧期间月份应在 01-12，收到 \"{}\"", raw));
    }
    let year: i32 = year_part.parse().unwrap_or(0);
    if !(1900..=2999).contains(&year) {
        return Err(format!("折旧期间年份非法，收到 \"{}\"", raw));
    }
    Ok(period.to_string())
}

/// 字符数上限校验（表列均为 varchar(n)，超长应在应用层拦成 400）。
pub fn validate_max_chars(field: &str, value: &str, max: usize) -> Result<(), String> {
    if value.chars().count() > max {
        return Err(format!("{} 长度不能超过 {} 个字符", field, max));
    }
    Ok(())
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:asset:read"])),
    path = "/erp/fixed-assets",
    tag = "Assets",
    responses((status = 200, description = "获取固定资产列表成功"))
)]
pub async fn list_fixed_assets(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<FixedAssetParams>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<PaginatedResponse<FixedAsset>> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::FixedAssetRead).await {
        return e.0;
    }

    let page = params.page.unwrap_or(1).max(1);
    let page_size = params.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1).saturating_mul(page_size);

    let search_pattern = normalize_non_empty(params.search.as_deref()).map(|s| format!("%{}%", s));

    let status_filter = match normalize_non_empty(params.status.as_deref()) {
        None => None,
        Some(raw) => match validate_status(&raw) {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
        },
    };
    let asset_type_filter = normalize_non_empty(params.asset_type.as_deref());
    // 非法 uuid 不再静默退化为「全量列表」，按 400 明确回绝
    let department_filter = match normalize_non_empty(params.department_id.as_deref()) {
        None => None,
        Some(raw) => match Uuid::parse_str(&raw) {
            Ok(v) => Some(v),
            Err(_) => {
                return ApiResponse::from(TopemsError::ValidationFailed(format!(
                    "部门ID格式非法: {}",
                    raw
                )))
            }
        },
    };

    let result = sqlx::query_as::<_, FixedAsset>(only_own_schema_query!(
        "erp",
        r#"
        SELECT id, asset_code, asset_name, asset_type, asset_category, purchase_date,
               original_value,
               accumulated_depreciation::float8 AS accumulated_depreciation, net_value::float8 AS net_value,
               COALESCE(salvage_value, 0)::float8 AS salvage_value, expected_life,
               CASE WHEN useful_life_months > 0
                    THEN ((original_value - COALESCE(salvage_value, 0)) / useful_life_months::double precision)
                    ELSE 0::double precision END AS monthly_depreciation,
               depreciation_method, useful_life_months, depreciation_period, department_id,
               location, status, created_at, updated_at
        FROM erp.fixed_assets
        WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR asset_code ILIKE $1 OR asset_name ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::text IS NULL OR asset_type = $3)
          AND ($4::uuid IS NULL OR department_id = $4)
        ORDER BY asset_code ASC, id DESC
        LIMIT $5 OFFSET $6
        "#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(&asset_type_filter)
    .bind(department_filter)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    let assets = match result {
        Ok(assets) => assets,
        Err(e) => {
            tracing::error!("获取固定资产列表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("获取固定资产列表失败".to_string()));
        }
    };

    // 计数失败不再当成 0 条（会伪装成「无数据」掩盖真实故障）
    let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
        "erp",
        r#"
        SELECT COUNT(*) FROM erp.fixed_assets
        WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR asset_code ILIKE $1 OR asset_name ILIKE $1)
          AND ($2::text IS NULL OR status = $2)
          AND ($3::text IS NULL OR asset_type = $3)
          AND ($4::uuid IS NULL OR department_id = $4)
        "#
    ))
    .bind(&search_pattern)
    .bind(&status_filter)
    .bind(&asset_type_filter)
    .bind(department_filter)
    .fetch_one(&mut **txn)
    .await;

    let total = match count_result {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("统计固定资产总数失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("统计固定资产总数失败".to_string()));
        }
    };

    ApiResponse::success(
        PaginatedResponse::new(assets, total, page, page_size),
        "获取固定资产列表成功",
    )
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:asset:write"])),
    path = "/erp/fixed-assets",
    tag = "Assets",
    responses((status = 200, description = "固定资产创建成功"))
)]
pub async fn create_fixed_asset(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateFixedAssetRequest>,
) -> ApiResponse<FixedAsset> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::FixedAssetWrite).await {
        return e.0;
    }

    // ---- 入参规整与校验（全部在落库前拦成 400）----
    let asset_code = match normalize_non_empty(Some(req.asset_code.as_str())) {
        Some(v) => v,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "资产编码不能为空".to_string(),
            ))
        }
    };
    if let Err(msg) = validate_max_chars("资产编码", &asset_code, 50) {
        return ApiResponse::from(TopemsError::ValidationFailed(msg));
    }

    let asset_name = match normalize_non_empty(Some(req.asset_name.as_str())) {
        Some(v) => v,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "资产名称不能为空".to_string(),
            ))
        }
    };
    if let Err(msg) = validate_max_chars("资产名称", &asset_name, 200) {
        return ApiResponse::from(TopemsError::ValidationFailed(msg));
    }

    let asset_category = normalize_non_empty(req.asset_category.as_deref());
    if let Some(category) = asset_category.as_deref() {
        if let Err(msg) = validate_max_chars("资产类别", category, 100) {
            return ApiResponse::from(TopemsError::ValidationFailed(msg));
        }
    }

    let asset_type = match normalize_non_empty(req.asset_type.as_deref()) {
        Some(v) => v,
        None => asset_category
            .clone()
            .unwrap_or_else(|| DEFAULT_ASSET_TYPE.to_string()),
    };
    if let Err(msg) = validate_max_chars("资产类型", &asset_type, 50) {
        return ApiResponse::from(TopemsError::ValidationFailed(msg));
    }

    let location = normalize_non_empty(req.location.as_deref());
    if let Some(loc) = location.as_deref() {
        if let Err(msg) = validate_max_chars("存放位置", loc, 200) {
            return ApiResponse::from(TopemsError::ValidationFailed(msg));
        }
    }

    // 表列 purchase_date 为 NOT NULL：缺省必须 400，不能落成 500「创建失败」
    let purchase_date = match req.purchase_date {
        Some(d) => d,
        None => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "购置日期不能为空".to_string(),
            ))
        }
    };

    if !req.original_value.is_finite() || req.original_value <= 0.0 {
        return ApiResponse::from(TopemsError::ValidationFailed("原值必须大于0".to_string()));
    }

    let salvage_value = req.salvage_value.unwrap_or(0.0);
    if !salvage_value.is_finite() || salvage_value < 0.0 {
        return ApiResponse::from(TopemsError::ValidationFailed("残值不能为负".to_string()));
    }
    if salvage_value >= req.original_value {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "残值必须小于原值".to_string(),
        ));
    }

    let useful_life_months =
        match resolve_useful_life_months(req.useful_life_months, req.expected_life) {
            Ok(v) => v,
            Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
        };
    // expected_life 是 DB 生成列 monthly_depreciation 的除数，必须 > 0
    let expected_life = match req.expected_life {
        Some(years) if years > 0 => years,
        Some(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "预计使用年限必须大于 0".to_string(),
            ))
        }
        None => months_to_years(useful_life_months),
    };

    let depreciation_method =
        match normalize_depreciation_method(req.depreciation_method.as_deref()) {
            Ok(v) => v,
            Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
        };

    // 超管落公共行（NULL）；普通用户绑定 claims.tenant_id，缺失/非法直接 400
    let tenant_id = match resolve_create_tenant(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let id = Uuid::new_v4();
    let now = Utc::now();
    let accumulated_depreciation = 0.0;
    let depreciation_period = String::new();
    let status = "active".to_string();

    let result = sqlx::query_as::<_, FixedAsset>(only_own_schema_query!(
        "erp",
        r#"
        INSERT INTO erp.fixed_assets (id, asset_code, asset_name, asset_type, asset_category,
               purchase_date, original_value, accumulated_depreciation, salvage_value, expected_life,
               depreciation_method, useful_life_months, depreciation_period,
               department_id, location, status, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19)
        RETURNING id, asset_code, asset_name, asset_type, asset_category, purchase_date,
                  original_value,
                  accumulated_depreciation::float8 AS accumulated_depreciation, net_value::float8 AS net_value,
                  COALESCE(salvage_value, 0)::float8 AS salvage_value, expected_life,
                  CASE WHEN useful_life_months > 0
                       THEN ((original_value - COALESCE(salvage_value, 0)) / useful_life_months::double precision)
                       ELSE 0::double precision END AS monthly_depreciation,
                  depreciation_method, useful_life_months, depreciation_period, department_id,
                  location, status, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(&asset_code)
    .bind(&asset_name)
    .bind(&asset_type)
    .bind(&asset_category)
    .bind(purchase_date)
    .bind(req.original_value)
    .bind(accumulated_depreciation)
    .bind(salvage_value)
    .bind(expected_life)
    .bind(&depreciation_method)
    .bind(useful_life_months)
    .bind(&depreciation_period)
    .bind(req.department_id)
    .bind(&location)
    .bind(&status)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(asset) => (
            ApiResponse::success(asset.clone(), "固定资产创建成功"),
            "success".to_string(),
            None,
        ),
        Err(e) => {
            tracing::error!("创建固定资产失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("固定资产创建失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let request_data = serde_json::to_value(&req).ok();
    let response_data = if let Ok(asset) = &result {
        serde_json::to_value(asset).ok()
    } else {
        None
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "create".to_string(),
            entity_type: "fixed_asset".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id.clone(),
            user_id: Some(claims.sub.clone()),
            user_name: Some(claims.username.clone()),
            request_details: request_data,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:asset:read"])),
    path = "/erp/fixed-assets/{id}",
    tag = "Assets",
    params(("id" = Uuid, Path, description = "固定资产ID")),
    responses((status = 200, description = "获取固定资产成功"))
)]
pub async fn get_fixed_asset(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<FixedAsset> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::FixedAssetRead).await {
        return e.0;
    }

    let result = sqlx::query_as::<_, FixedAsset>(only_own_schema_query!(
        "erp",
        r#"
        SELECT id, asset_code, asset_name, asset_type, asset_category, purchase_date,
               original_value,
               accumulated_depreciation::float8 AS accumulated_depreciation, net_value::float8 AS net_value,
               COALESCE(salvage_value, 0)::float8 AS salvage_value, expected_life,
               CASE WHEN useful_life_months > 0
                    THEN ((original_value - COALESCE(salvage_value, 0)) / useful_life_months::double precision)
                    ELSE 0::double precision END AS monthly_depreciation,
               depreciation_method, useful_life_months, depreciation_period, department_id,
               location, status, created_at, updated_at
        FROM erp.fixed_assets WHERE id = $1 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(asset)) => ApiResponse::success(asset, "获取固定资产成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("固定资产不存在".to_string())),
        Err(e) => {
            tracing::error!("获取固定资产失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取固定资产失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:asset:write"])),
    path = "/erp/fixed-assets/{id}",
    tag = "Assets",
    params(("id" = Uuid, Path, description = "固定资产ID")),
    responses((status = 200, description = "固定资产更新成功"))
)]
pub async fn update_fixed_asset(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<UpdateFixedAssetRequest>,
) -> ApiResponse<FixedAsset> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::FixedAssetWrite).await {
        return e.0;
    }

    let existing = sqlx::query_as::<_, FixedAsset>(only_own_schema_query!(
        "erp",
        r#"
        SELECT id, asset_code, asset_name, asset_type, asset_category, purchase_date,
               original_value,
               accumulated_depreciation::float8 AS accumulated_depreciation, net_value::float8 AS net_value,
               COALESCE(salvage_value, 0)::float8 AS salvage_value, expected_life,
               CASE WHEN useful_life_months > 0
                    THEN ((original_value - COALESCE(salvage_value, 0)) / useful_life_months::double precision)
                    ELSE 0::double precision END AS monthly_depreciation,
               depreciation_method, useful_life_months, depreciation_period, department_id,
               location, status, created_at, updated_at
        FROM erp.fixed_assets WHERE id = $1 AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .fetch_optional(&mut **txn)
    .await;

    let existing = match existing {
        Ok(Some(a)) => a,
        Ok(None) => {
            return ApiResponse::from(TopemsError::ResourceNotFound("固定资产不存在".to_string()))
        }
        Err(e) => {
            tracing::error!("查询固定资产失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询固定资产失败".to_string()));
        }
    };

    let request_data = serde_json::to_value(&req).ok();

    // 传空串视为「不修改」，避免把必填字段清空
    let asset_name = match normalize_non_empty(req.asset_name.as_deref()) {
        Some(v) => {
            if let Err(msg) = validate_max_chars("资产名称", &v, 200) {
                return ApiResponse::from(TopemsError::ValidationFailed(msg));
            }
            v
        }
        None => existing.asset_name.clone(),
    };
    let asset_type = match normalize_non_empty(req.asset_type.as_deref()) {
        Some(v) => {
            if let Err(msg) = validate_max_chars("资产类型", &v, 50) {
                return ApiResponse::from(TopemsError::ValidationFailed(msg));
            }
            v
        }
        None => existing.asset_type.clone(),
    };
    // 类别可空：显式传空串表示清空，未传表示保持
    let asset_category = match req.asset_category.as_deref() {
        None => existing.asset_category.clone(),
        Some(raw) => match normalize_non_empty(Some(raw)) {
            Some(v) => {
                if let Err(msg) = validate_max_chars("资产类别", &v, 100) {
                    return ApiResponse::from(TopemsError::ValidationFailed(msg));
                }
                Some(v)
            }
            None => None,
        },
    };
    let purchase_date = req.purchase_date.or(existing.purchase_date);
    let location = match req.location.as_deref() {
        None => existing.location.clone(),
        Some(raw) => normalize_non_empty(Some(raw)),
    };
    if let Some(loc) = location.as_deref() {
        if let Err(msg) = validate_max_chars("存放位置", loc, 200) {
            return ApiResponse::from(TopemsError::ValidationFailed(msg));
        }
    }

    let original_value = req.original_value.unwrap_or(existing.original_value);
    if !original_value.is_finite() || original_value <= 0.0 {
        return ApiResponse::from(TopemsError::ValidationFailed("原值必须大于0".to_string()));
    }

    let salvage_value = req.salvage_value.unwrap_or(existing.salvage_value);
    if !salvage_value.is_finite() || salvage_value < 0.0 {
        return ApiResponse::from(TopemsError::ValidationFailed("残值不能为负".to_string()));
    }
    if salvage_value >= original_value {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "残值必须小于原值".to_string(),
        ));
    }

    let accumulated_depreciation = req
        .accumulated_depreciation
        .or(existing.accumulated_depreciation)
        .unwrap_or(0.0);
    if !accumulated_depreciation.is_finite() || accumulated_depreciation < 0.0 {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "累计折旧不能为负".to_string(),
        ));
    }
    if accumulated_depreciation > original_value {
        return ApiResponse::from(TopemsError::ValidationFailed(
            "累计折旧不能大于原值".to_string(),
        ));
    }

    let useful_life_months = match req.useful_life_months {
        Some(months) if months > 0 => months,
        Some(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "使用月数必须大于 0".to_string(),
            ))
        }
        None => existing.useful_life_months,
    };
    let expected_life = match req.expected_life {
        Some(years) if years > 0 => years,
        Some(_) => {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "预计使用年限必须大于 0".to_string(),
            ))
        }
        None => {
            if existing.expected_life > 0 {
                existing.expected_life
            } else {
                months_to_years(useful_life_months)
            }
        }
    };

    let depreciation_method = match req.depreciation_method.as_deref() {
        None => existing.depreciation_method.clone(),
        Some(raw) => match normalize_depreciation_method(Some(raw)) {
            Ok(v) => v,
            Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
        },
    };

    let status = match normalize_non_empty(req.status.as_deref()) {
        None => existing.status.clone(),
        Some(raw) => match validate_status(&raw) {
            Ok(v) => v,
            Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
        },
    };
    let department_id = req.department_id.or(existing.department_id);
    let now = Utc::now();

    // 租户隔离全部交给 RLS：原实现显式写 `tenant_id = current_setting(...)`，
    // 超管（租户上下文为空）访问公共资产时恒 0 行 → RowNotFound → 500。
    let result = sqlx::query_as::<_, FixedAsset>(only_own_schema_query!(
        "erp",
        r#"
        UPDATE erp.fixed_assets SET
            asset_name = $2, asset_type = $3, asset_category = $4, purchase_date = $5,
            original_value = $6, accumulated_depreciation = $7, salvage_value = $8,
            expected_life = $9, depreciation_method = $10, useful_life_months = $11,
            department_id = $12, location = $13, status = $14,
            updated_at = $15
        WHERE id = $1 AND deleted_at IS NULL
        RETURNING id, asset_code, asset_name, asset_type, asset_category, purchase_date,
                  original_value, accumulated_depreciation, net_value::float8 AS net_value,
                  COALESCE(salvage_value, 0)::float8 AS salvage_value, expected_life,
                  CASE WHEN useful_life_months > 0
                       THEN ((original_value - COALESCE(salvage_value, 0)) / useful_life_months::double precision)
                       ELSE 0::double precision END AS monthly_depreciation,
                  depreciation_method, useful_life_months, depreciation_period, department_id,
                  location, status, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(&asset_name)
    .bind(&asset_type)
    .bind(&asset_category)
    .bind(purchase_date)
    .bind(original_value)
    .bind(accumulated_depreciation)
    .bind(salvage_value)
    .bind(expected_life)
    .bind(&depreciation_method)
    .bind(useful_life_months)
    .bind(department_id)
    .bind(&location)
    .bind(&status)
    .bind(now)
    .fetch_optional(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(Some(asset)) => (
            ApiResponse::success(asset.clone(), "固定资产更新成功"),
            "success".to_string(),
            None,
        ),
        Ok(None) => (
            ApiResponse::from(TopemsError::ResourceNotFound("固定资产不存在".to_string())),
            "error".to_string(),
            Some("固定资产不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("更新固定资产失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("固定资产更新失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if matches!(result, Ok(Some(_))) {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let response_data = match &result {
        Ok(Some(asset)) => serde_json::to_value(asset).ok(),
        _ => None,
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "update".to_string(),
            entity_type: "fixed_asset".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id.clone(),
            user_id: Some(claims.sub.clone()),
            user_name: Some(claims.username.clone()),
            request_details: request_data,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:asset:write"])),
    path = "/erp/fixed-assets/{id}",
    tag = "Assets",
    params(("id" = Uuid, Path, description = "固定资产ID")),
    responses((status = 200, description = "固定资产删除成功"))
)]
pub async fn delete_fixed_asset(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) = check_permission(&state.db, &claims, &ModulePermission::FixedAssetWrite).await {
        return e.0;
    }

    // 补 deleted_at IS NULL：重复删除不再返回「删除成功」
    let result = sqlx::query(only_own_schema_query!(
        "erp",
        "UPDATE erp.fixed_assets SET deleted_at = NOW() WHERE id = $1 AND deleted_at IS NULL"
    ))
    .bind(id)
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg) = match &result {
        Ok(r) if r.rows_affected() > 0 => (
            ApiResponse::success(String::new(), "固定资产删除成功"),
            "success".to_string(),
            None,
        ),
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("固定资产不存在".to_string())),
            "error".to_string(),
            Some("固定资产不存在".to_string()),
        ),
        Err(e) => {
            tracing::error!("删除固定资产失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("固定资产删除失败".to_string())),
                "error".to_string(),
                Some(e.to_string()),
            )
        }
    };
    if matches!(&result, Ok(r) if r.rows_affected() > 0) {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
            }
        }
    }

    let response_data = match &result {
        Ok(r) => Some(serde_json::json!({ "rows_affected": r.rows_affected() })),
        Err(_) => None,
    };

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "delete".to_string(),
            entity_type: "fixed_asset".to_string(),
            entity_id: Some(id),
            entity_ids: None,
            tenant_id: claims.tenant_id.clone(),
            user_id: Some(claims.sub.clone()),
            user_name: Some(claims.username.clone()),
            request_details: None,
            response_details: response_data,
            status: status_str,
            error_message: error_msg,
        },
        &headers,
    )
    .await;

    response
}

// ============ 折旧计算纯函数 ============

/// 单次月度折旧计算结果
#[derive(Debug, Clone, PartialEq)]
pub struct DepreciationCalculation {
    /// 本月应计提折旧额（直线法：应计折旧额 原值-残值 / 使用月数）
    pub monthly_depreciation: f64,
    /// 本次折旧后的累计折旧额（足额时钳制为应计折旧额 = 原值 - 残值）
    pub new_accumulated_depreciation: f64,
    /// 本次折旧后的净值（原值 - 累计折旧；足额时钳为残值）
    pub new_net_value: f64,
    /// 是否足额折旧完毕（累计折旧 ≥ 应计折旧额）
    pub is_fully_depreciated: bool,
}

/// 残值取值：负数或非有限值按 0 处理（入库前已校验，这里只做纯函数兜底）
fn normalized_salvage_value(salvage_value: f64) -> f64 {
    if salvage_value.is_finite() && salvage_value > 0.0 {
        salvage_value
    } else {
        0.0
    }
}

#[allow(clippy::as_conversions)]
/// 直线法月度折旧额计算
///
/// 应计折旧额 = 原值 - 残值；残值不参与摊销，提足后净值停在残值。
///
/// # 返回
/// - `Some(monthly)`：`original_value > 0`、`useful_life_months > 0` 且 `salvage_value < original_value`
/// - `None`：输入无效（原值非正、寿命非正、残值 ≥ 原值）
pub fn calculate_monthly_depreciation(
    original_value: f64,
    salvage_value: f64,
    useful_life_months: i32,
) -> Option<f64> {
    if original_value <= 0.0 || useful_life_months <= 0 {
        return None;
    }
    let salvage = normalized_salvage_value(salvage_value);
    if salvage >= original_value {
        return None;
    }
    Some((original_value - salvage) / useful_life_months as f64)
}

/// 单次计提前一步纯计算
///
/// # 规则（直线法）
/// 1. 若 `useful_life_months <= 0`、`original_value <= 0` 或 `salvage_value >= original_value`，返回 `None`
/// 2. 应计折旧额 = `original_value - salvage_value`；本月折旧 = 应计折旧额 / `useful_life_months`
/// 3. 新累计折旧 = 原累计 + 本月折旧
/// 4. 若新累计 ≥ 应计折旧额：标记「已足额」，钳制累计=应计折旧额、净值=残值
/// 5. 否则：新净值 = 原值 - 新累计
pub fn compute_depreciation_step(
    original_value: f64,
    salvage_value: f64,
    accumulated_depreciation: f64,
    useful_life_months: i32,
) -> Option<DepreciationCalculation> {
    let monthly =
        calculate_monthly_depreciation(original_value, salvage_value, useful_life_months)?;
    let salvage = normalized_salvage_value(salvage_value);
    let depreciable_base = original_value - salvage;
    let new_accumulated = accumulated_depreciation + monthly;

    let (final_accumulated, final_net, fully) = if new_accumulated >= depreciable_base {
        // 足额折旧：钳制累计=应计折旧额、净值=残值，不再继续计提
        (depreciable_base, salvage, true)
    } else {
        (new_accumulated, original_value - new_accumulated, false)
    };

    Some(DepreciationCalculation {
        monthly_depreciation: monthly,
        new_accumulated_depreciation: final_accumulated,
        new_net_value: final_net,
        is_fully_depreciated: fully,
    })
}

/// 是否属于可自动计提的状态
pub fn is_depreciable_status(status: &str) -> bool {
    DEPRECIABLE_STATUSES.contains(&status.trim().to_ascii_lowercase().as_str())
}

/// 是否已提足（累计 ≥ 应计折旧额 = 原值 - 残值）
pub fn is_fully_depreciated(
    original_value: f64,
    salvage_value: f64,
    accumulated_depreciation: f64,
) -> bool {
    original_value > 0.0
        && accumulated_depreciation >= original_value - normalized_salvage_value(salvage_value)
}

#[derive(Debug, Deserialize, Serialize)]
pub struct DepreciateRequest {
    /// 折旧期间，格式 `YYYY-MM`
    pub period: String,
    /// 指定资产；缺省表示全部可计提资产
    pub asset_ids: Option<Vec<Uuid>>,
}

// 权限口径：计提折旧与其余固定资产写操作同为写权限（`FixedAssetDepreciate => Write`），
// 注解、`scripts/ci/perm-code-mapping.json` 的 `*depreciate*` 与运行时判定三者一致为
// `erp:asset:write`；是否另立独立 admin 码属产品口径，不在本 PR 收窄。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:asset:write"])),
    path = "/erp/fixed-assets/depreciate",
    tag = "Assets",
    responses((status = 200, description = "固定资产折旧完成"))
)]
pub async fn depreciate_assets(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<DepreciateRequest>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => unreachable!("rls txn missing"),
    };
    if let Err(e) =
        check_permission(&state.db, &claims, &ModulePermission::FixedAssetDepreciate).await
    {
        return e.0;
    }

    // 期间格式校验：非法期间会污染 depreciation_period 并破坏期间幂等判断
    let period = match validate_period(&req.period) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::from(TopemsError::ValidationFailed(msg)),
    };

    // 显式传空数组应视为参数错误，而不是「成功折旧 0 条」
    if let Some(ids) = req.asset_ids.as_ref() {
        if ids.is_empty() {
            return ApiResponse::from(TopemsError::ValidationFailed(
                "asset_ids 不能为空数组；不传该参数表示全量计提".to_string(),
            ));
        }
    }

    let mut depreciated_count = 0_i64;
    let mut skipped_count = 0_i64;
    let mut skipped_fully_depreciated = 0_i64;
    let mut errors: Vec<String> = Vec::new();
    let now = Utc::now();

    let request_data = serde_json::to_value(&req).ok();

    // 原 asset_ids 分支用 `SELECT *`，把 numeric 生成列 net_value 直接喂给 f64 解码会
    // ColumnDecode 失败（该分支必然 500），且绕过了 schema 边界宏。此处统一列清单。
    let assets = match req.asset_ids.as_deref() {
        Some(ids) => {
            sqlx::query_as::<_, FixedAsset>(only_own_schema_query!(
                "erp",
                r#"
                SELECT id, asset_code, asset_name, asset_type, asset_category, purchase_date,
                       original_value, accumulated_depreciation, net_value::float8 AS net_value,
                       COALESCE(salvage_value, 0)::float8 AS salvage_value, expected_life,
                       CASE WHEN useful_life_months > 0
                            THEN ((original_value - COALESCE(salvage_value, 0)) / useful_life_months::double precision)
                            ELSE 0::double precision END AS monthly_depreciation,
                       depreciation_method, useful_life_months, depreciation_period, department_id,
                       location, status, created_at, updated_at
                FROM erp.fixed_assets
                WHERE deleted_at IS NULL AND id = ANY($1) AND status = ANY($2)
                "#
            ))
            .bind(ids)
            .bind(&DEPRECIABLE_STATUSES[..])
            .fetch_all(&mut **txn)
            .await
        }
        None => {
            sqlx::query_as::<_, FixedAsset>(only_own_schema_query!(
                "erp",
                r#"
                SELECT id, asset_code, asset_name, asset_type, asset_category, purchase_date,
                       original_value, accumulated_depreciation, net_value::float8 AS net_value,
                       COALESCE(salvage_value, 0)::float8 AS salvage_value, expected_life,
                       CASE WHEN useful_life_months > 0
                            THEN ((original_value - COALESCE(salvage_value, 0)) / useful_life_months::double precision)
                            ELSE 0::double precision END AS monthly_depreciation,
                       depreciation_method, useful_life_months, depreciation_period, department_id,
                       location, status, created_at, updated_at
                FROM erp.fixed_assets
                WHERE deleted_at IS NULL AND status = ANY($1)
                "#
            ))
            .bind(&DEPRECIABLE_STATUSES[..])
            .fetch_all(&mut **txn)
            .await
        }
    };

    let assets = match assets {
        Ok(assets) => assets,
        Err(e) => {
            tracing::error!("查询待折旧资产失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询待折旧资产失败".to_string()));
        }
    };

    for asset in assets {
        // 同一期间重复调用会重复计提，必须先按期间幂等拦掉
        if asset.depreciation_period == period {
            skipped_count += 1;
            continue;
        }
        if is_fully_depreciated(
            asset.original_value,
            asset.salvage_value,
            asset.accumulated_depreciation.unwrap_or(0.0),
        ) {
            skipped_fully_depreciated += 1;
            continue;
        }
        // 非直线法没有实现自动计提，静默按直线法算会产出错误账
        if asset.depreciation_method != DEPRECIATION_METHOD_STRAIGHT_LINE {
            errors.push(format!(
                "资产{}折旧方法为 {}，暂不支持自动计提",
                asset.asset_code, asset.depreciation_method
            ));
            continue;
        }

        let calc = match compute_depreciation_step(
            asset.original_value,
            asset.salvage_value,
            asset.accumulated_depreciation.unwrap_or(0.0),
            asset.useful_life_months,
        ) {
            Some(c) => c,
            None => {
                errors.push(format!(
                    "资产{}使用寿命({})或原值({})无效",
                    asset.asset_code, asset.useful_life_months, asset.original_value
                ));
                continue;
            }
        };

        let query_result = if calc.is_fully_depreciated {
            // 足额折旧：累计=应计折旧额（原值-残值）、净值=残值（生成列自动跟随），状态切换为 'depreciated'
            sqlx::query(only_own_schema_query!(
                "erp",
                "UPDATE erp.fixed_assets SET accumulated_depreciation = $2, status = 'depreciated', \
                 depreciation_period = $3, updated_at = $4 \
                 WHERE id = $1 AND deleted_at IS NULL"
            ))
            .bind(asset.id)
            .bind(calc.new_accumulated_depreciation)
            .bind(&period)
            .bind(now)
            .execute(&mut **txn)
            .await
        } else {
            sqlx::query(only_own_schema_query!(
                "erp",
                "UPDATE erp.fixed_assets SET accumulated_depreciation = $2, \
                 depreciation_period = $3, updated_at = $4 \
                 WHERE id = $1 AND deleted_at IS NULL"
            ))
            .bind(asset.id)
            .bind(calc.new_accumulated_depreciation)
            .bind(&period)
            .bind(now)
            .execute(&mut **txn)
            .await
        };

        match query_result {
            Ok(r) if r.rows_affected() > 0 => depreciated_count += 1,
            Ok(_) => errors.push(format!("资产{}已删除或不可更新，跳过", asset.asset_code)),
            Err(e) => errors.push(format!("资产{}折旧失败: {}", asset.asset_code, e)),
        }
    }

    let result = serde_json::json!({
        "depreciated_count": depreciated_count,
        "skipped_count": skipped_count,
        "skipped_fully_depreciated": skipped_fully_depreciated,
        "errors": errors,
        "period": period,
    });

    let response_data = Some(result.clone());

    log_audit_event(
        &state.system_pool,
        AuditEventParams {
            action: "depreciate".to_string(),
            entity_type: "fixed_asset".to_string(),
            entity_id: None,
            entity_ids: None,
            tenant_id: claims.tenant_id.clone(),
            user_id: Some(claims.sub.clone()),
            user_name: Some(claims.username.clone()),
            request_details: request_data,
            response_details: response_data,
            status: if errors.is_empty() {
                "success".to_string()
            } else {
                "partial".to_string()
            },
            error_message: if !errors.is_empty() {
                Some(errors.join("; "))
            } else {
                None
            },
        },
        &headers,
    )
    .await;

    if let Some(t) = guard.take() {
        if let Err(e) = t.commit().await {
            tracing::error!("事务提交失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("事务提交失败".to_string()));
        }
    }
    ApiResponse::success(result, "固定资产折旧完成")
}

// ============ 单元测试 ============

#[cfg(test)]
#[allow(clippy::as_conversions)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn approx_eq(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() < eps
    }

    // ===== calculate_monthly_depreciation 基础 =====

    #[test]
    fn test_monthly_basic_straight_line() {
        // 原值 12000，寿命 12 个月 → 每月 1000
        let m = calculate_monthly_depreciation(12000.0, 0.0, 12).unwrap();
        assert!(approx_eq(m, 1000.0, 1e-9), "m={}", m);
    }

    #[test]
    fn test_monthly_float_value() {
        // 原值 100000，寿命 36 个月 → ≈ 2777.777...
        let m = calculate_monthly_depreciation(100000.0, 0.0, 36).unwrap();
        assert!(approx_eq(m, 2_777.777_777_777_778, 1e-6), "m={}", m);
    }

    #[test]
    fn test_monthly_invalid_original_value_zero() {
        assert_eq!(calculate_monthly_depreciation(0.0, 0.0, 12), None);
    }

    #[test]
    fn test_monthly_invalid_original_value_negative() {
        assert_eq!(calculate_monthly_depreciation(-5000.0, 0.0, 12), None);
    }

    #[test]
    fn test_monthly_invalid_life_zero() {
        assert_eq!(calculate_monthly_depreciation(1000.0, 0.0, 0), None);
    }

    #[test]
    fn test_monthly_invalid_life_negative() {
        assert_eq!(calculate_monthly_depreciation(1000.0, 0.0, -3), None);
    }

    #[test]
    fn test_monthly_one_month_life() {
        // 1 个月寿命：当月折旧 = 全额
        let m = calculate_monthly_depreciation(5000.0, 0.0, 1).unwrap();
        assert!(approx_eq(m, 5000.0, 1e-9));
    }

    // ===== compute_depreciation_step 正常路径 =====

    #[test]
    fn test_step_first_month_normal() {
        // 原值 12000，寿命 12 个月，累计 0 → first month
        let calc = compute_depreciation_step(12000.0, 0.0, 0.0, 12).unwrap();
        assert!(approx_eq(calc.monthly_depreciation, 1000.0, 1e-9));
        assert!(approx_eq(calc.new_accumulated_depreciation, 1000.0, 1e-9));
        assert!(approx_eq(calc.new_net_value, 11000.0, 1e-9));
        assert!(!calc.is_fully_depreciated);
    }

    #[test]
    fn test_step_mid_cycle_normal() {
        // 原值 12000，寿命 12，累计 5000 → 第 6 个月：累计 6000，净值 6000
        let calc = compute_depreciation_step(12000.0, 0.0, 5000.0, 12).unwrap();
        assert!(approx_eq(calc.new_accumulated_depreciation, 6000.0, 1e-9));
        assert!(approx_eq(calc.new_net_value, 6000.0, 1e-9));
        assert!(!calc.is_fully_depreciated);
    }

    #[test]
    fn test_step_penultimate_month_before_full() {
        // 累计 11000（已提 11 个月）+ 本月 1000 → 累计 = 12000，足额
        let calc = compute_depreciation_step(12000.0, 0.0, 11000.0, 12).unwrap();
        assert!(approx_eq(calc.new_accumulated_depreciation, 12000.0, 1e-9));
        assert!(approx_eq(calc.new_net_value, 0.0, 1e-9));
        assert!(calc.is_fully_depreciated);
    }

    #[test]
    fn test_step_clamps_on_exact_fully_depreciated() {
        // 累计刚好还差 monthly 就满额：足额分支
        // 原值 2400，寿命 24 → monthly = 100
        // 累计 = 2300，本次后 = 2400，足额
        let calc = compute_depreciation_step(2400.0, 0.0, 2300.0, 24).unwrap();
        assert!(approx_eq(calc.new_accumulated_depreciation, 2400.0, 1e-9));
        assert!(approx_eq(calc.new_net_value, 0.0, 1e-9));
        assert!(calc.is_fully_depreciated);
    }

    #[test]
    fn test_step_overflow_beyond_original_is_clamped() {
        // 累计折旧 + 本月折旧 超过原值（浮点精度/边界），仍应钳制到原值
        // 原值 1000，寿命 3 → monthly ≈ 333.3333
        // 假设已累计 900（超过 2 个月 666.66，可能是之前的会计修正）
        // 新累计 = 900 + 333.333 = 1233.333，应钳制为 1000 / 净值 0
        let calc = compute_depreciation_step(1000.0, 0.0, 900.0, 3).unwrap();
        assert!(calc.is_fully_depreciated);
        assert!(approx_eq(calc.new_accumulated_depreciation, 1000.0, 1e-9));
        assert!(approx_eq(calc.new_net_value, 0.0, 1e-9));
    }

    #[test]
    fn test_step_invalid_life_zero_returns_none() {
        assert_eq!(compute_depreciation_step(1000.0, 0.0, 0.0, 0), None);
    }

    #[test]
    fn test_step_invalid_original_value_returns_none() {
        assert_eq!(compute_depreciation_step(-100.0, 0.0, 0.0, 12), None);
    }

    #[test]
    fn test_step_one_month_life_immediately_full() {
        // 原值 5000，寿命 1 个月 → first month = 足额
        let calc = compute_depreciation_step(5000.0, 0.0, 0.0, 1).unwrap();
        assert!(calc.is_fully_depreciated);
        assert!(approx_eq(calc.new_accumulated_depreciation, 5000.0, 1e-9));
        assert!(approx_eq(calc.new_net_value, 0.0, 1e-9));
    }

    #[test]
    fn test_step_already_fully_depreciated_still_reports_full() {
        // 累计已等于原值（资产已足额，但 handler 又被调用）
        // 此时 accumulated=12000，加 monthly 1000=13000>12000 → 足额分支
        let calc = compute_depreciation_step(12000.0, 0.0, 12000.0, 12).unwrap();
        assert!(calc.is_fully_depreciated);
        assert!(approx_eq(calc.new_accumulated_depreciation, 12000.0, 1e-9));
        assert!(approx_eq(calc.new_net_value, 0.0, 1e-9));
    }

    #[test]
    fn test_step_cumulative_correctness_over_6_months() {
        // 模拟连续 6 个月计提，验证累计折旧与净值递减的单调性
        let original = 24000.0;
        let life = 24; // 每月 1000
        let mut acc = 0.0;
        for month in 1..=6 {
            let calc = compute_depreciation_step(original, 0.0, acc, life).unwrap();
            assert!(!calc.is_fully_depreciated, "month {}", month);
            assert!(approx_eq(calc.monthly_depreciation, 1000.0, 1e-9));
            assert!(approx_eq(
                calc.new_accumulated_depreciation,
                1000.0 * month as f64,
                1e-9
            ));
            assert!(
                approx_eq(calc.new_net_value, original - 1000.0 * month as f64, 1e-9),
                "month {} net wrong: {}",
                month,
                calc.new_net_value
            );
            acc = calc.new_accumulated_depreciation;
        }
    }

    #[test]
    fn test_step_net_value_never_negative() {
        // 在足额边界附近反复测试，确保 new_net_value >= 0
        for i in (900..=1100).step_by(1) {
            let acc = i as f64;
            let calc = compute_depreciation_step(1000.0, 0.0, acc, 10).unwrap();
            assert!(
                calc.new_net_value >= -1e-9,
                "net_value({} acc={}) = {} 不应为负",
                i,
                acc,
                calc.new_net_value
            );
        }
    }

    #[test]
    fn test_depreciation_calculation_struct_derive_debug_clone_partialeq() {
        let a = DepreciationCalculation {
            monthly_depreciation: 100.0,
            new_accumulated_depreciation: 200.0,
            new_net_value: 800.0,
            is_fully_depreciated: false,
        };
        let b = a.clone();
        assert_eq!(a, b);
        let _s = format!("{:?}", a);
    }

    // ===== 输入规整 / 校验 =====

    #[test]
    fn test_normalize_non_empty_trims_and_drops_blank() {
        assert_eq!(
            normalize_non_empty(Some("  A-001  ")).as_deref(),
            Some("A-001")
        );
        assert_eq!(normalize_non_empty(Some("   ")), None);
        assert_eq!(normalize_non_empty(Some("")), None);
        assert_eq!(normalize_non_empty(None), None);
    }

    #[test]
    fn test_validate_status_accepts_frontend_and_legacy_values() {
        for value in [
            "active",
            "idle",
            "depreciated",
            "retired",
            "archived",
            "rejected",
        ] {
            assert!(validate_status(value).is_ok(), "{} 应合法", value);
        }
        // 大小写与首尾空白归一
        assert_eq!(validate_status(" ACTIVE ").unwrap(), "active");
    }

    #[test]
    fn test_validate_status_rejects_unknown_and_blank() {
        assert!(validate_status("bogus").is_err());
        assert!(validate_status("   ").is_err());
        // 已报废不在折旧方法白名单，但归属状态：scrapped 非本表词表
        assert!(validate_status("scrapped").is_err());
    }

    #[test]
    fn test_normalize_depreciation_method_defaults_to_straight_line() {
        assert_eq!(
            normalize_depreciation_method(None).unwrap(),
            DEPRECIATION_METHOD_STRAIGHT_LINE
        );
        assert_eq!(
            normalize_depreciation_method(Some("  ")).unwrap(),
            DEPRECIATION_METHOD_STRAIGHT_LINE
        );
        assert_eq!(
            normalize_depreciation_method(Some("Declining_Balance")).unwrap(),
            "declining_balance"
        );
        assert!(normalize_depreciation_method(Some("units_of_production")).is_err());
    }

    #[test]
    fn test_resolve_useful_life_months_prefers_explicit_months() {
        assert_eq!(resolve_useful_life_months(Some(60), Some(10)).unwrap(), 60);
        assert_eq!(resolve_useful_life_months(None, Some(5)).unwrap(), 60);
        assert_eq!(
            resolve_useful_life_months(None, None).unwrap(),
            DEFAULT_USEFUL_LIFE_MONTHS
        );
    }

    #[test]
    fn test_resolve_useful_life_months_rejects_non_positive() {
        assert!(resolve_useful_life_months(Some(0), None).is_err());
        assert!(resolve_useful_life_months(Some(-1), None).is_err());
        assert!(resolve_useful_life_months(None, Some(0)).is_err());
    }

    #[test]
    fn test_resolve_useful_life_months_saturates_on_huge_years() {
        // 极端年限不得溢出成负数（否则会落到「使用月数无效」分支）
        let months = resolve_useful_life_months(None, Some(i32::MAX)).unwrap();
        assert!(months > 0);
    }

    #[test]
    fn test_months_to_years_rounds_up_and_never_zero() {
        assert_eq!(months_to_years(12), 1);
        assert_eq!(months_to_years(13), 2);
        assert_eq!(months_to_years(0), 1);
        assert_eq!(months_to_years(-5), 1);
    }

    #[test]
    fn test_validate_period_accepts_yyyy_mm() {
        assert_eq!(validate_period("2026-12").unwrap(), "2026-12");
        assert_eq!(validate_period(" 2026-01 ").unwrap(), "2026-01");
    }

    #[test]
    fn test_validate_period_rejects_bad_shapes() {
        for bad in [
            "",
            "2026-1",
            "2026-13",
            "2026-00",
            "26-12",
            "2026/12",
            "abcd-ef",
            "2026-12-01",
        ] {
            assert!(validate_period(bad).is_err(), "{} 应被拒", bad);
        }
    }

    #[test]
    fn test_validate_period_rejects_out_of_range_year() {
        assert!(validate_period("1899-12").is_err());
        assert!(validate_period("3000-01").is_err());
    }

    #[test]
    fn test_validate_max_chars_counts_chars_not_bytes() {
        assert!(validate_max_chars("名称", "固定资产", 4).is_ok());
        assert!(validate_max_chars("名称", "固定资产A", 4).is_err());
    }

    #[test]
    fn test_is_depreciable_status_includes_idle() {
        assert!(is_depreciable_status("active"));
        assert!(is_depreciable_status(" IDLE "));
        assert!(!is_depreciable_status("retired"));
        assert!(!is_depreciable_status("depreciated"));
        assert!(!is_depreciable_status("scrapped"));
    }

    #[test]
    fn test_is_fully_depreciated_boundaries() {
        assert!(!is_fully_depreciated(1000.0, 0.0, 999.99));
        assert!(is_fully_depreciated(1000.0, 0.0, 1000.0));
        assert!(is_fully_depreciated(1000.0, 0.0, 1200.0));
        // 原值异常时不判为提足，交给 compute_depreciation_step 报错
        assert!(!is_fully_depreciated(0.0, 0.0, 0.0));
        // 有残值时按应计折旧额（原值 - 残值）判足额：累计到 800 即提足，净值停在 200
        assert!(!is_fully_depreciated(1000.0, 200.0, 799.99));
        assert!(is_fully_depreciated(1000.0, 200.0, 800.0));
        assert!(is_fully_depreciated(1000.0, 200.0, 1000.0));
    }

    // ===== 残值参与计提（原值 - 残值 才摊销） =====

    #[test]
    fn test_monthly_with_salvage_depreciates_base_only() {
        // 原值 12000、残值 2000、寿命 12 → 每月摊 (12000-2000)/12 ≈ 833.3333
        let m = calculate_monthly_depreciation(12000.0, 2000.0, 12).unwrap();
        assert!(approx_eq(m, 10_000.0 / 12.0, 1e-9), "m={}", m);
    }

    #[test]
    fn test_monthly_salvage_not_less_than_original_returns_none() {
        assert_eq!(calculate_monthly_depreciation(1000.0, 1000.0, 12), None);
        assert_eq!(calculate_monthly_depreciation(1000.0, 1500.0, 12), None);
    }

    #[test]
    fn test_monthly_negative_salvage_treated_as_zero() {
        // 负数残值不应放大折旧额（入库前已拦，纯函数兜底按 0）
        let m = calculate_monthly_depreciation(1200.0, -200.0, 12).unwrap();
        assert!(approx_eq(m, 100.0, 1e-9), "m={}", m);
    }

    #[test]
    fn test_step_with_salvage_stops_at_salvage() {
        // 原值 1200、残值 200、寿命 10 → 每月 100、应计 1000
        // 累计 950 + 100 = 1050 ≥ 1000 → 足额分支：累计钳 1000、净值 = 200
        let calc = compute_depreciation_step(1200.0, 200.0, 950.0, 10).unwrap();
        assert!(calc.is_fully_depreciated);
        assert!(
            approx_eq(calc.new_accumulated_depreciation, 1000.0, 1e-9),
            "acc={}",
            calc.new_accumulated_depreciation
        );
        assert!(approx_eq(calc.new_net_value, 200.0, 1e-9));
    }

    #[test]
    fn test_step_with_salvage_mid_cycle_net_value() {
        // 原值 1200、残值 200、寿命 10、累计 300 + 本月 100 = 400 → 净值 800
        let calc = compute_depreciation_step(1200.0, 200.0, 300.0, 10).unwrap();
        assert!(!calc.is_fully_depreciated);
        assert!(approx_eq(calc.new_accumulated_depreciation, 400.0, 1e-9));
        assert!(approx_eq(calc.new_net_value, 800.0, 1e-9));
    }
}
