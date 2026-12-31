use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    Json,
};
use chrono::Utc;
use serde::Deserialize;
use sqlx::Row;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use crate::modules::audit::log_audit_event;
use crate::modules::ApiState;
use crate::shared::permission::{check_permission, ModulePermission};
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::{ApiResponse, PaginationParams};
use topems_shared_core::TopemsError;

use super::models::CreateReplenishmentRuleRequest;

/// `wms.replenishment_rules.rule_type` 的合法取值。列是 varchar(50) 无 CHECK，
/// 原来 handler 也完全不校验，任何字符串都能落库，前端按 rule_type 分支渲染时就悬空。
const RULE_TYPES: &[&str] = &["reorder_point", "safety_stock", "eoq", "periodic", "custom"];

/// 各字符列的上限，与 `wms.replenishment_rules` 的 DDL 一致（rule_name 200 / rule_type 50 /
/// warehouse_name 200 / material_category 100 / material_code 100），超长会在 PG 里报 500。
const RULE_NAME_MAX: usize = 200;
const WAREHOUSE_NAME_MAX: usize = 200;
const MATERIAL_CATEGORY_MAX: usize = 100;
const MATERIAL_CODE_MAX: usize = 100;

fn tenant_of_claims(claims: &Claims) -> Option<Uuid> {
    claims
        .tenant_id
        .as_deref()
        .and_then(|s| Uuid::parse_str(s).ok())
        .filter(|t| !t.is_nil())
}

/// 文本入参归一：去首尾空白，空串当没传。
fn normalize_text(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn validate_text_len(key: &str, value: &str, max: usize) -> Result<(), String> {
    if value.chars().count() > max {
        return Err(format!("{key} 超过 {max} 个字符"));
    }
    Ok(())
}

fn validate_rule_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("rule_name 不能为空".to_string());
    }
    validate_text_len("rule_name", name, RULE_NAME_MAX)?;
    Ok(name.to_string())
}

fn validate_rule_type(raw: &str) -> Result<String, String> {
    let t = raw.trim();
    if !RULE_TYPES.contains(&t) {
        return Err(format!(
            "rule_type 不支持：{t}（可选：{}）",
            RULE_TYPES.join(" / ")
        ));
    }
    Ok(t.to_string())
}

fn validate_non_negative(key: &str, value: f64) -> Result<f64, String> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!("{key} 必须是不小于 0 的有限数值"));
    }
    Ok(value)
}

fn validate_non_negative_i32(key: &str, value: i32) -> Result<i32, String> {
    if value < 0 {
        return Err(format!("{key} 不能为负数"));
    }
    Ok(value)
}

/// PUT 的部分更新补丁。`None` = 未传（保持），`Some(None)` = 传 null（清空该列），
/// `Some(Some(v))` = 赋新值。原实现全部 `COALESCE($n, col)` 且不含仓库/物料范围列，
/// 于是可空列永远清不掉、规则建好以后连仓库和物料范围都改不了。
#[derive(Debug, Default)]
struct RulePatch {
    rule_name: Option<String>,
    rule_type: Option<String>,
    warehouse_id: Option<Option<Uuid>>,
    warehouse_name: Option<Option<String>>,
    material_category: Option<Option<String>>,
    material_code: Option<Option<String>>,
    safety_stock: Option<f64>,
    reorder_point: Option<f64>,
    max_stock: Option<Option<f64>>,
    safety_factor: Option<Option<f64>>,
    lead_time_days: Option<Option<i32>>,
    consumption_days: Option<Option<i32>>,
    enabled: Option<bool>,
    priority_order: Option<i32>,
    remarks: Option<Option<String>>,
}

impl RulePatch {
    fn from_json(req: &serde_json::Value) -> Result<Self, String> {
        let rule_name = match req.get("rule_name").or_else(|| req.get("name")) {
            None => None,
            Some(serde_json::Value::Null) => return Err("rule_name 不能为 null".to_string()),
            Some(v) => Some(validate_rule_name(
                v.as_str().ok_or("rule_name 必须是字符串")?,
            )?),
        };

        let rule_type = match req.get("rule_type") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => Some(validate_rule_type(
                v.as_str().ok_or("rule_type 必须是字符串")?,
            )?),
        };

        let warehouse_text = pick_nullable_text(req, "warehouse_name")?;
        if let Some(Some(ref name)) = warehouse_text {
            validate_text_len("warehouse_name", name, WAREHOUSE_NAME_MAX)?;
        }
        let material_category = pick_nullable_text(req, "material_category")?;
        if let Some(Some(ref v)) = material_category {
            validate_text_len("material_category", v, MATERIAL_CATEGORY_MAX)?;
        }
        let material_code = pick_nullable_text(req, "material_code")?;
        if let Some(Some(ref v)) = material_code {
            validate_text_len("material_code", v, MATERIAL_CODE_MAX)?;
        }

        let warehouse_id = match req.get("warehouse_id") {
            None => None,
            Some(serde_json::Value::Null) => Some(None),
            Some(v) => {
                let raw = v.as_str().ok_or("warehouse_id 必须是 UUID 字符串")?;
                match Uuid::parse_str(raw) {
                    Ok(id) => Some(Some(id)),
                    Err(_) => return Err("warehouse_id 不是合法的 UUID".to_string()),
                }
            }
        };

        let enabled = match req.get("enabled") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => Some(v.as_bool().ok_or("enabled 必须是布尔值")?),
        };

        let priority_order = match req.get("priority_order") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => {
                let n = v.as_i64().ok_or("priority_order 必须是整数")?;
                let n = i32::try_from(n).map_err(|_| "priority_order 超出范围".to_string())?;
                Some(validate_non_negative_i32("priority_order", n)?)
            }
        };

        let safety_stock = pick_required_f64(req, "safety_stock")?;
        let reorder_point = pick_required_f64(req, "reorder_point")?;

        let max_stock = pick_nullable_f64(req, "max_stock")?;
        let safety_factor = pick_nullable_f64(req, "safety_factor")?;
        let lead_time_days = pick_nullable_i32(req, "lead_time_days")?;
        let consumption_days = pick_nullable_i32(req, "consumption_days")?;
        let remarks = pick_nullable_text(req, "remarks")?;

        Ok(Self {
            rule_name,
            rule_type,
            warehouse_id,
            warehouse_name: warehouse_text,
            material_category,
            material_code,
            safety_stock,
            reorder_point,
            max_stock,
            safety_factor,
            lead_time_days,
            consumption_days,
            enabled,
            priority_order,
            remarks,
        })
    }

    fn is_empty(&self) -> bool {
        self.rule_name.is_none()
            && self.rule_type.is_none()
            && self.warehouse_id.is_none()
            && self.warehouse_name.is_none()
            && self.material_category.is_none()
            && self.material_code.is_none()
            && self.safety_stock.is_none()
            && self.reorder_point.is_none()
            && self.max_stock.is_none()
            && self.safety_factor.is_none()
            && self.lead_time_days.is_none()
            && self.consumption_days.is_none()
            && self.enabled.is_none()
            && self.priority_order.is_none()
            && self.remarks.is_none()
    }
}

/// 可空数值列：null 表示清空；非数值或负数直接拒绝（原来负数照收）。
fn pick_nullable_f64(req: &serde_json::Value, key: &str) -> Result<Option<Option<f64>>, String> {
    match req.get(key) {
        None => Ok(None),
        Some(serde_json::Value::Null) => Ok(Some(None)),
        Some(v) => match v.as_f64() {
            Some(n) => Ok(Some(Some(validate_non_negative(key, n)?))),
            None => Err(format!("{key} 必须是数字或 null")),
        },
    }
}

fn pick_nullable_i32(req: &serde_json::Value, key: &str) -> Result<Option<Option<i32>>, String> {
    match req.get(key) {
        None => Ok(None),
        Some(serde_json::Value::Null) => Ok(Some(None)),
        Some(v) => match v.as_i64() {
            Some(n) => {
                let n = i32::try_from(n).map_err(|_| format!("{key} 超出范围"))?;
                Ok(Some(Some(validate_non_negative_i32(key, n)?)))
            }
            None => Err(format!("{key} 必须是整数或 null")),
        },
    }
}

/// 可空文本列：null 表示清空，空串归一为 null。
fn pick_nullable_text(
    req: &serde_json::Value,
    key: &str,
) -> Result<Option<Option<String>>, String> {
    match req.get(key) {
        None => Ok(None),
        Some(serde_json::Value::Null) => Ok(Some(None)),
        Some(v) => match v.as_str() {
            Some(s) => Ok(Some(normalize_text(Some(s)))),
            None => Err(format!("{key} 必须是字符串或 null")),
        },
    }
}

/// 非空数值列：null 视为不传（保持原值）。
fn pick_required_f64(req: &serde_json::Value, key: &str) -> Result<Option<f64>, String> {
    match req.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(v) => match v.as_f64() {
            Some(n) => Ok(Some(validate_non_negative(key, n)?)),
            None => Err(format!("{key} 必须是数字")),
        },
    }
}

pub(crate) fn rule_row_to_json(row: &sqlx::postgres::PgRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.try_get::<Uuid, _>("id").ok(),
        "rule_name": row.try_get::<String, _>("rule_name").ok(),
        "rule_type": row.try_get::<String, _>("rule_type").ok(),
        "warehouse_id": row.try_get::<Option<Uuid>, _>("warehouse_id").ok(),
        "warehouse_name": row.try_get::<Option<String>, _>("warehouse_name").ok(),
        "material_category": row.try_get::<Option<String>, _>("material_category").ok(),
        "material_code": row.try_get::<Option<String>, _>("material_code").ok(),
        "safety_stock": row.try_get::<Option<f64>, _>("safety_stock").ok(),
        "reorder_point": row.try_get::<Option<f64>, _>("reorder_point").ok(),
        "max_stock": row.try_get::<Option<f64>, _>("max_stock").ok(),
        "safety_factor": row.try_get::<Option<f64>, _>("safety_factor").ok(),
        "lead_time_days": row.try_get::<Option<i32>, _>("lead_time_days").ok(),
        "consumption_days": row.try_get::<Option<i32>, _>("consumption_days").ok(),
        "enabled": row.try_get::<bool, _>("enabled").ok(),
        "priority_order": row.try_get::<i32, _>("priority_order").ok(),
        "remarks": row.try_get::<Option<String>, _>("remarks").ok(),
        "created_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("created_at").ok(),
        "updated_at": row.try_get::<chrono::DateTime<chrono::Utc>, _>("updated_at").ok(),
    })
}

/// 列表查询：前端 `smartReplenishmentApi.listRules` 已经在传 `rule_type` / `enabled` /
/// `warehouse_id`，但 handler 只接了 `PaginationParams`，三个筛选被 serde 静默丢弃。
#[derive(Debug, Deserialize)]
pub struct RuleListQuery {
    #[serde(flatten)]
    pub paging: PaginationParams,
    pub rule_type: Option<String>,
    pub enabled: Option<bool>,
    pub warehouse_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/smart-replenishment/rules",
    tag = "smart_replenishment",
    operation_id = "list_rules",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn list_rules(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Query(params): Query<RuleListQuery>,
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
        None => return ApiResponse::bad_request("缺少租户上下文：无法查询补货规则"),
    };
    let page = params.paging.page.unwrap_or(1).max(1);
    // .min(100) 让 0 变成 LIMIT 0、负数变 500，改 clamp。
    let page_size = params.paging.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;

    let rule_type = match params.rule_type.as_deref() {
        Some(t) if !t.trim().is_empty() => match validate_rule_type(t) {
            Ok(v) => Some(v),
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        _ => None,
    };
    let search_pattern = normalize_text(params.paging.search.as_deref()).map(|s| format!("%{s}%"));

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, rule_name, rule_type, warehouse_id, warehouse_name,
               material_category, material_code, safety_stock::float8, reorder_point::float8,
               max_stock::float8, safety_factor::float8, lead_time_days, consumption_days,
               enabled, priority_order, remarks, created_at, updated_at
        FROM wms.replenishment_rules
        WHERE deleted_at IS NULL
          AND tenant_id = $1::uuid
          AND ($2::text IS NULL OR rule_type = $2)
          AND ($3::bool IS NULL OR enabled = $3)
          AND ($4::uuid IS NULL OR warehouse_id = $4)
          AND ($5::text IS NULL OR rule_name ILIKE $5 OR material_code ILIKE $5)
        ORDER BY priority_order ASC, created_at DESC
        LIMIT $6 OFFSET $7
        "#
    ))
    .bind(tenant)
    .bind(&rule_type)
    .bind(params.enabled)
    .bind(params.warehouse_id)
    .bind(&search_pattern)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut **txn)
    .await;

    match result {
        Ok(items) => {
            // 原来 count 失败被 unwrap_or(0) 吞成 total=0，前端分页静默错乱。
            let count_result = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
                "wms",
                r#"
                SELECT COUNT(*) FROM wms.replenishment_rules
                WHERE deleted_at IS NULL
                  AND tenant_id = $1::uuid
                  AND ($2::text IS NULL OR rule_type = $2)
                  AND ($3::bool IS NULL OR enabled = $3)
                  AND ($4::uuid IS NULL OR warehouse_id = $4)
                  AND ($5::text IS NULL OR rule_name ILIKE $5 OR material_code ILIKE $5)
                "#
            ))
            .bind(tenant)
            .bind(&rule_type)
            .bind(params.enabled)
            .bind(params.warehouse_id)
            .bind(&search_pattern)
            .fetch_one(&mut **txn)
            .await;

            let total = match count_result {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!("统计补货规则总数失败: {}", e);
                    return ApiResponse::from(TopemsError::Internal(
                        "统计补货规则总数失败".to_string(),
                    ));
                }
            };
            let items_json: Vec<serde_json::Value> = items.iter().map(rule_row_to_json).collect();

            ApiResponse::success(
                serde_json::json!({
                    "rules": items_json,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取补货规则列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取补货规则列表失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取补货规则列表失败".to_string()))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["wms:write"])),
    path = "/api/wms/smart-replenishment/rules",
    tag = "smart_replenishment",
    operation_id = "create_rule",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "参数非法"),
    ),
)]
pub async fn create_rule(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Json(req): Json<CreateReplenishmentRuleRequest>,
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
    let request_data = serde_json::to_value(&req).ok();
    // 写操作必须携带有效租户：缺失或为零租户时返回 400，禁止落零 UUID。
    let tenant_id = match tenant_of_claims(&claims) {
        Some(t) => t,
        _ => return ApiResponse::error(400, "缺少租户上下文：拒绝创建补货规则"),
    };

    // 原来 rule_name 不做任何校验（空串、全空白、超 200 字符都照收，超长在 PG 里报 500），
    // rule_type 也不校验，任何字符串都能落库。
    let rule_name = match validate_rule_name(&req.rule_name) {
        Ok(v) => v,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    let rule_type = match req.rule_type.as_deref() {
        Some(t) if !t.trim().is_empty() => match validate_rule_type(t) {
            Ok(v) => v,
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        _ => "custom".to_string(),
    };
    let warehouse_name = normalize_text(req.warehouse_name.as_deref());
    if let Some(ref v) = warehouse_name {
        if let Err(msg) = validate_text_len("warehouse_name", v, WAREHOUSE_NAME_MAX) {
            return ApiResponse::bad_request(&msg);
        }
    }
    let material_category = normalize_text(req.material_category.as_deref());
    if let Some(ref v) = material_category {
        if let Err(msg) = validate_text_len("material_category", v, MATERIAL_CATEGORY_MAX) {
            return ApiResponse::bad_request(&msg);
        }
    }
    let material_code = normalize_text(req.material_code.as_deref());
    if let Some(ref v) = material_code {
        if let Err(msg) = validate_text_len("material_code", v, MATERIAL_CODE_MAX) {
            return ApiResponse::bad_request(&msg);
        }
    }

    for (key, value) in [
        ("safety_stock", req.safety_stock),
        ("reorder_point", req.reorder_point),
        ("max_stock", req.max_stock),
        ("safety_factor", req.safety_factor),
    ] {
        if let Some(v) = value {
            if let Err(msg) = validate_non_negative(key, v) {
                return ApiResponse::bad_request(&msg);
            }
        }
    }
    for (key, value) in [
        ("lead_time_days", req.lead_time_days),
        ("consumption_days", req.consumption_days),
    ] {
        if let Some(v) = value {
            if let Err(msg) = validate_non_negative_i32(key, v) {
                return ApiResponse::bad_request(&msg);
            }
        }
    }

    let id = Uuid::new_v4();
    let now = Utc::now();
    let enabled = req.enabled.unwrap_or(true);
    let priority_order = match req.priority_order {
        Some(v) => match validate_non_negative_i32("priority_order", v) {
            Ok(v) => v,
            Err(msg) => return ApiResponse::bad_request(&msg),
        },
        None => 0,
    };

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        INSERT INTO wms.replenishment_rules
        (id, rule_name, rule_type, warehouse_id, warehouse_name,
         material_category, material_code, safety_stock, reorder_point,
         max_stock, safety_factor, lead_time_days, consumption_days,
         enabled, priority_order, remarks, created_at, updated_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19)
        RETURNING id, rule_name, rule_type, warehouse_id, warehouse_name,
                  material_category, material_code, safety_stock::float8, reorder_point::float8,
                  max_stock::float8, safety_factor::float8, lead_time_days, consumption_days,
                  enabled, priority_order, remarks, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(&rule_name)
    .bind(&rule_type)
    .bind(req.warehouse_id)
    .bind(&warehouse_name)
    .bind(&material_category)
    .bind(&material_code)
    .bind(req.safety_stock)
    .bind(req.reorder_point)
    .bind(req.max_stock)
    .bind(req.safety_factor)
    .bind(req.lead_time_days)
    .bind(req.consumption_days)
    .bind(enabled)
    .bind(priority_order)
    .bind(&req.remarks)
    .bind(now)
    .bind(now)
    .bind(tenant_id)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(row) => (
            ApiResponse::success(rule_row_to_json(row), "补货规则创建成功"),
            "success",
            None,
            Some(rule_row_to_json(row)),
        ),
        Err(e) => {
            tracing::error!("创建补货规则失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("创建补货规则失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "create".to_string(),
        "replenishment_rule".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/wms/smart-replenishment/rules/{id}",
    tag = "smart_replenishment",
    operation_id = "get_rule",
    responses(
        (status = 200, description = "OK"),
        (status = 404, description = "补货规则不存在"),
    ),
)]
pub async fn get_rule(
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
        None => return ApiResponse::bad_request("缺少租户上下文：无法查询补货规则"),
    };
    // 原来没有 deleted_at 条件：规则被「删除」后详情接口仍然返回它（列表里已经消失）。
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        SELECT id, rule_name, rule_type, warehouse_id, warehouse_name,
               material_category, material_code, safety_stock::float8, reorder_point::float8,
               max_stock::float8, safety_factor::float8, lead_time_days, consumption_days,
               enabled, priority_order, remarks, created_at, updated_at
        FROM wms.replenishment_rules
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut **txn)
    .await;

    match result {
        Ok(Some(row)) => ApiResponse::success(rule_row_to_json(&row), "获取补货规则详情成功"),
        Ok(None) => ApiResponse::from(TopemsError::ResourceNotFound("补货规则不存在".to_string())),
        Err(e) => {
            tracing::error!("获取补货规则详情失败: {}", e);
            ApiResponse::from(TopemsError::Internal("获取补货规则详情失败".to_string()))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["wms:update"])),
    path = "/api/wms/smart-replenishment/rules/{id}",
    tag = "smart_replenishment",
    operation_id = "update_rule",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "参数非法"),
        (status = 404, description = "补货规则不存在"),
    ),
)]
pub async fn update_rule(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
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
    let request_data = Some(req.clone());
    let tenant = match tenant_of_claims(&claims) {
        Some(t) => t,
        None => return ApiResponse::bad_request("缺少租户上下文：无法更新补货规则"),
    };
    let patch = match RulePatch::from_json(&req) {
        Ok(p) => p,
        Err(msg) => return ApiResponse::bad_request(&msg),
    };
    if patch.is_empty() {
        return ApiResponse::bad_request("请求未包含任何可更新字段");
    }

    let now = Utc::now();

    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.replenishment_rules SET
            rule_name = COALESCE($3, rule_name),
            rule_type = COALESCE($4, rule_type),
            warehouse_id = CASE WHEN $5::bool THEN $6 ELSE warehouse_id END,
            warehouse_name = CASE WHEN $7::bool THEN $8 ELSE warehouse_name END,
            material_category = CASE WHEN $9::bool THEN $10 ELSE material_category END,
            material_code = CASE WHEN $11::bool THEN $12 ELSE material_code END,
            safety_stock = COALESCE($13, safety_stock),
            reorder_point = COALESCE($14, reorder_point),
            max_stock = CASE WHEN $15::bool THEN $16 ELSE max_stock END,
            safety_factor = CASE WHEN $17::bool THEN $18 ELSE safety_factor END,
            lead_time_days = CASE WHEN $19::bool THEN $20 ELSE lead_time_days END,
            consumption_days = CASE WHEN $21::bool THEN $22 ELSE consumption_days END,
            enabled = COALESCE($23, enabled),
            priority_order = COALESCE($24, priority_order),
            remarks = CASE WHEN $25::bool THEN $26 ELSE remarks END,
            updated_at = $27
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        RETURNING id, rule_name, rule_type, warehouse_id, warehouse_name,
                  material_category, material_code, safety_stock::float8, reorder_point::float8,
                  max_stock::float8, safety_factor::float8, lead_time_days, consumption_days,
                  enabled, priority_order, remarks, created_at, updated_at
        "#
    ))
    .bind(id)
    .bind(tenant)
    .bind(&patch.rule_name)
    .bind(&patch.rule_type)
    .bind(patch.warehouse_id.is_some())
    .bind(patch.warehouse_id.flatten())
    .bind(patch.warehouse_name.is_some())
    .bind(patch.warehouse_name.as_ref().and_then(|v| v.as_deref()))
    .bind(patch.material_category.is_some())
    .bind(patch.material_category.as_ref().and_then(|v| v.as_deref()))
    .bind(patch.material_code.is_some())
    .bind(patch.material_code.as_ref().and_then(|v| v.as_deref()))
    .bind(patch.safety_stock)
    .bind(patch.reorder_point)
    .bind(patch.max_stock.is_some())
    .bind(patch.max_stock.flatten())
    .bind(patch.safety_factor.is_some())
    .bind(patch.safety_factor.flatten())
    .bind(patch.lead_time_days.is_some())
    .bind(patch.lead_time_days.flatten())
    .bind(patch.consumption_days.is_some())
    .bind(patch.consumption_days.flatten())
    .bind(patch.enabled)
    .bind(patch.priority_order)
    .bind(patch.remarks.is_some())
    .bind(patch.remarks.as_ref().and_then(|v| v.as_deref()))
    .bind(now)
    .fetch_one(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(row) => (
            ApiResponse::success(rule_row_to_json(row), "补货规则更新成功"),
            "success",
            None,
            Some(rule_row_to_json(row)),
        ),
        Err(sqlx::Error::RowNotFound) => (
            ApiResponse::from(TopemsError::ResourceNotFound("补货规则不存在".to_string())),
            "error",
            Some("补货规则不存在".to_string()),
            None,
        ),
        Err(e) => {
            tracing::error!("更新补货规则失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("更新补货规则失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "update".to_string(),
        "replenishment_rule".to_string(),
        Some(id),
        None,
        None,
        None,
        request_data,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    if result.is_ok() {
        if let Some(t) = guard.take() {
            if let Err(e) = t.commit().await {
                tracing::error!("事务提交失败: {}", e);
                return ApiResponse::server_error("事务提交失败");
            }
        }
    }

    response
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["wms:delete"])),
    path = "/api/wms/smart-replenishment/rules/{id}",
    tag = "smart_replenishment",
    operation_id = "delete_rule",
    responses(
        (status = 200, description = "OK"),
        (status = 404, description = "补货规则不存在"),
    ),
)]
pub async fn delete_rule(
    State(state): State<ApiState>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
    Extension(txn_arc): Extension<RlsTxnCell>,
) -> ApiResponse<String> {
    let mut guard = txn_arc.lock().await;
    let txn = match guard.as_mut() {
        Some(txn) => txn,
        None => return ApiResponse::server_error("rls transaction unavailable"),
    };
    match check_permission(&state.db, &claims, &ModulePermission::InventoryWrite).await {
        Ok(_) => {}
        Err(e) => return e.0,
    }
    // 软删必须带 deleted_at IS NULL（重复删除不再谎报成功）；tenant_id 收窄到本租户；
    // 并走 only_own_schema_query! 固定 schema，别依赖会话 search_path。
    let tenant = match tenant_of_claims(&claims) {
        Some(t) => t,
        None => return ApiResponse::bad_request("缺少租户上下文：无法删除补货规则"),
    };
    // 原来没有 `deleted_at IS NULL`：重复删除同一条规则每次都回「删除成功」
    // （UPDATE 仍命中 1 行，只是把 deleted_at 又刷了一遍）。
    let result = sqlx::query(only_own_schema_query!(
        "wms",
        r#"
        UPDATE wms.replenishment_rules SET deleted_at = NOW()
        WHERE id = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
        "#
    ))
    .bind(id)
    .bind(tenant)
    .execute(&mut **txn)
    .await;

    let (response, status_str, error_msg, response_data) = match &result {
        Ok(r) if r.rows_affected() > 0 => {
            if let Some(t) = guard.take() {
                if let Err(e) = t.commit().await {
                    tracing::error!("事务提交失败: {}", e);
                    return ApiResponse::server_error("事务提交失败");
                }
            }
            (
                ApiResponse::success("".to_string(), "补货规则删除成功"),
                "success",
                None,
                Some(serde_json::json!({ "rows_affected": r.rows_affected() })),
            )
        }
        Ok(_) => (
            ApiResponse::from(TopemsError::ResourceNotFound("补货规则不存在".to_string())),
            "error",
            Some("补货规则不存在".to_string()),
            None,
        ),
        Err(e) => {
            tracing::error!("删除补货规则失败: {}", e);
            (
                ApiResponse::from(TopemsError::Internal("删除补货规则失败".to_string())),
                "error",
                Some(e.to_string()),
                None,
            )
        }
    };

    log_audit_event(
        &state.db,
        "delete".to_string(),
        "replenishment_rule".to_string(),
        Some(id),
        None,
        None,
        None,
        None,
        response_data,
        status_str.to_string(),
        error_msg,
        &headers,
    )
    .await;

    response
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rule_name_is_trimmed_and_rejected_when_blank() {
        assert_eq!(validate_rule_name("  补货规则A  ").unwrap(), "补货规则A");
        assert!(validate_rule_name("   ").is_err());
        assert!(validate_rule_name(&"名".repeat(RULE_NAME_MAX + 1)).is_err());
    }

    #[test]
    fn rule_type_whitelist_is_enforced() {
        assert_eq!(validate_rule_type("eoq").unwrap(), "eoq");
        // 原来任何字符串都能落库
        let err = validate_rule_type("whatever").unwrap_err();
        assert!(err.contains("rule_type"));
        assert!(err.contains("eoq"));
    }

    #[test]
    fn patch_distinguishes_absent_and_explicit_null() {
        // 只传 max_stock=null：清空该列，其余保持
        let patch = RulePatch::from_json(&json!({ "max_stock": null })).unwrap();
        assert_eq!(patch.max_stock, Some(None));
        assert!(patch.rule_name.is_none());
        assert!(!patch.is_empty());
        // 空对象 → 空补丁，handler 应 400
        assert!(RulePatch::from_json(&json!({})).unwrap().is_empty());
    }

    #[test]
    fn patch_accepts_scope_columns_and_name_alias() {
        let wid = Uuid::new_v4();
        let patch = RulePatch::from_json(&json!({
            "name": "新名字",
            "warehouse_id": wid,
            "material_category": "  电子  ",
            "material_code": ""
        }))
        .unwrap();
        assert_eq!(patch.rule_name.as_deref(), Some("新名字"));
        assert_eq!(patch.warehouse_id, Some(Some(wid)));
        assert_eq!(patch.material_category, Some(Some("电子".to_string())));
        // 空串归一为 null（清空），不是空字符串
        assert_eq!(patch.material_code, Some(None));
    }

    #[test]
    fn patch_rejects_negative_and_non_numeric() {
        assert!(RulePatch::from_json(&json!({ "safety_stock": -1.0 })).is_err());
        assert!(RulePatch::from_json(&json!({ "lead_time_days": -2 })).is_err());
        assert!(RulePatch::from_json(&json!({ "priority_order": -1 })).is_err());
        assert!(RulePatch::from_json(&json!({ "reorder_point": "abc" })).is_err());
        assert!(RulePatch::from_json(&json!({ "rule_name": null })).is_err());
        assert!(RulePatch::from_json(&json!({ "warehouse_id": "not-uuid" })).is_err());
    }

    #[test]
    fn patch_rejects_overlong_text() {
        let long_code = "X".repeat(MATERIAL_CODE_MAX + 1);
        assert!(RulePatch::from_json(&json!({ "material_code": long_code })).is_err());
    }
}
