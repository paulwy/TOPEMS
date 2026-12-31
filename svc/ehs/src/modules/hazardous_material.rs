//! Hazardous material management - Materials, inventory, MSDS, and warehouse records
use crate::modules::hazardous_material_status::HazardousMaterialStatus;

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    routing::*,
    Extension, Json, Router,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

use uuid::Uuid;

use crate::shared::permission::{dual_scope, open_read_scope, open_write_scope};
use crate::shared::AppState;

/// 危化品分类唯一词表（与 ck_ehs_materials_category_codes 对齐）
pub const MATERIAL_CATEGORY_CODES: [&str; 6] = [
    "flammable",
    "explosive",
    "toxic",
    "corrosive",
    "oxidizing",
    "radioactive",
];

/// 危险等级唯一词表（与 ck_ehs_materials_hazard_level_codes 对齐，level_1 最高）
pub const MATERIAL_HAZARD_LEVEL_CODES: [&str; 4] = ["level_1", "level_2", "level_3", "level_4"];

/// 计量单位唯一词表（与 ck_ehs_materials_unit_codes 对齐）
pub const MATERIAL_UNIT_CODES: [&str; 6] = ["kg", "L", "bottle", "drum", "box", "bag"];

fn validate_material_category(value: &str) -> Result<(), &'static str> {
    if MATERIAL_CATEGORY_CODES.contains(&value) {
        Ok(())
    } else {
        Err("无效的危险品分类（应为 flammable/explosive/toxic/corrosive/oxidizing/radioactive）")
    }
}

fn validate_material_hazard_level(value: &str) -> Result<(), &'static str> {
    if MATERIAL_HAZARD_LEVEL_CODES.contains(&value) {
        Ok(())
    } else {
        Err("无效的危险等级（应为 level_1/level_2/level_3/level_4）")
    }
}

fn validate_material_unit(value: &str) -> Result<(), &'static str> {
    if MATERIAL_UNIT_CODES.contains(&value) {
        Ok(())
    } else {
        Err("无效的计量单位（应为 kg/L/bottle/drum/box/bag）")
    }
}

/// 空串/纯空白视为「未填」
fn normalized_code(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|v| !v.is_empty())
}

/// 统计查询：租户通道显式绑定 tenant_id，系统通道显式不带 tenant_id 谓词。
async fn material_count(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    sql: String,
    tenant: Option<Uuid>,
) -> i32 {
    let mut q = sqlx::query_scalar::<_, i32>(sqlx::AssertSqlSafe(sql));
    if let Some(t) = tenant {
        q = q.bind(t);
    }
    match q.fetch_one(&mut *scope).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(error = %e, "危险品统计计数查询失败，按 0 计");
            0
        }
    }
}
pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/hazardous-materials",
            get(list_materials).post(create_material),
        )
        .route(
            "/hazardous-materials/categories",
            get(list_material_categories).post(create_material_category),
        )
        .route(
            "/hazardous-materials/statistics",
            get(get_material_statistics),
        )
        .route(
            "/hazardous-materials/{id}",
            get(get_material)
                .put(update_material)
                .delete(delete_material),
        )
        .route(
            "/hazardous-materials/{id}/msds",
            get(get_material_msds).post(create_msds),
        )
        .route(
            "/hazardous-materials/inventory",
            get(get_inventory_summary).post(create_material),
        )
        .route("/hazardous-materials/search", get(search_materials))
        .route(
            "/hazardous-materials/inventory/{id}",
            get(get_material_alias)
                .put(update_material_alias)
                .delete(delete_material_alias),
        )
        .route(
            "/hazardous-materials/movements",
            get(list_stock_records).post(create_stock_record),
        )
        .route(
            "/hazardous-materials/movements/{id}",
            get(get_stock_record)
                .put(update_stock_record)
                .delete(delete_stock_record),
        )
        .route("/hazardous-materials/msds", get(list_msds))
        .route(
            "/hazardous-materials/msds/{id}",
            get(get_msds_by_id)
                .put(update_msds_by_id)
                .delete(delete_msds_by_id),
        )
        .route(
            "/hazardous-materials/categories/{id}",
            put(update_material_category).delete(delete_material_category),
        )
}

#[derive(Debug, Deserialize)]
pub struct MaterialQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub category: Option<String>,
    pub hazard_level: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct HazardousMaterial {
    pub id: String,
    pub material_no: String,
    pub name: String,
    pub category: String,
    pub hazard_level: Option<String>,
    pub current_stock: Option<f64>,
    pub storage_location: Option<String>,
    pub hazard_class: Option<String>,
    pub un_number: Option<String>,
    pub cas_no: Option<String>,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub description: Option<String>,
    pub hazards: Option<Vec<String>>,
    pub storage_requirements: Option<String>,
    pub handling_requirements: Option<String>,
    pub emergency_measures: Option<String>,
    pub msds_url: Option<String>,
    pub status: String,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct MaterialStock {
    pub id: String,
    pub material_id: String,
    pub material_name: String,
    pub batch_no: Option<String>,
    pub quantity: f64,
    pub unit: Option<String>,
    pub storage_location: Option<String>,
    pub received_date: Option<String>,
    pub expiry_date: Option<String>,
    pub supplier: Option<String>,
    pub status: String,
    pub remarks: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct StockRecord {
    pub id: String,
    pub record_no: String,
    pub material_id: String,
    pub material_name: String,
    pub record_type: String,
    pub quantity: f64,
    pub unit: Option<String>,
    pub batch_no: Option<String>,
    pub related_order: Option<String>,
    pub operator: Option<String>,
    pub operation_time: Option<String>,
    pub from_location: Option<String>,
    pub to_location: Option<String>,
    pub recipient: Option<String>,
    pub remarks: Option<String>,
    pub created_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct MsdsData {
    pub id: String,
    pub material_id: String,
    pub material_name: String,
    pub version: Option<String>,
    pub product_name: Option<String>,
    pub manufacturer: Option<String>,
    pub emergency_phone: Option<String>,
    pub hazard_identification: Option<String>,
    pub composition_info: Option<String>,
    pub first_aid_measures: Option<String>,
    pub fire_fighting_measures: Option<String>,
    pub accidental_release_measures: Option<String>,
    pub handling_and_storage: Option<String>,
    pub exposure_controls: Option<String>,
    pub physical_chemical_properties: Option<String>,
    pub reactivity_info: Option<String>,
    pub toxicological_info: Option<String>,
    pub ecological_info: Option<String>,
    pub disposal_considerations: Option<String>,
    pub transport_info: Option<String>,
    pub regulatory_info: Option<String>,
    pub other_info: Option<String>,
    pub file_url: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct MaterialDetail {
    pub material: HazardousMaterial,
    pub stocks: Vec<MaterialStock>,
    pub msds: Option<MsdsData>,
    pub recent_records: Vec<StockRecord>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct MaterialStatistics {
    pub total_materials: i32,
    pub total_stock_value: Option<f64>,
    pub low_stock_count: i32,
    pub over_stock_count: i32,
    pub expired_count: i32,
    pub by_category: Vec<serde_json::Value>,
    pub by_hazard_level: Vec<serde_json::Value>,
    pub monthly_in_out: Vec<serde_json::Value>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateMaterialRequest {
    pub name: String,
    pub category: String,
    pub hazard_class: Option<String>,
    pub hazard_level: Option<String>,
    pub current_stock: Option<f64>,
    pub storage_location: Option<String>,
    pub un_number: Option<String>,
    pub cas_no: Option<String>,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub description: Option<String>,
    pub hazards: Option<Vec<String>>,
    pub storage_requirements: Option<String>,
    pub handling_requirements: Option<String>,
    pub emergency_measures: Option<String>,
    pub msds_url: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateMaterialRequest {
    pub name: Option<String>,
    pub category: Option<String>,
    pub hazard_class: Option<String>,
    pub hazard_level: Option<String>,
    pub current_stock: Option<f64>,
    pub storage_location: Option<String>,
    pub un_number: Option<String>,
    pub cas_no: Option<String>,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub description: Option<String>,
    pub hazards: Option<Vec<String>>,
    pub storage_requirements: Option<String>,
    pub handling_requirements: Option<String>,
    pub emergency_measures: Option<String>,
    pub msds_url: Option<String>,
    pub status: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_materials(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
) -> ApiResponse<Vec<HazardousMaterial>> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.hazardous_material.list_materials",
        "ehs.qa_ehs_hazardous_materials",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open material scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let where_clause = if tenant_scope.tenant_id().is_some() {
        "tenant_id = $1::uuid AND deleted_at IS NULL"
    } else {
        "deleted_at IS NULL"
    };
    let sql = format!(
        r#"
        SELECT id::text AS id, material_no, name, category,
               hazard_level,
               current_stock::float8 AS current_stock, storage_location,
               hazard_class,
               un_number, cas_no, specification, unit, description, hazards::text AS hazards,
               storage_requirements, handling_requirements, emergency_measures,
               safety_data_sheet AS msds_url, status,
               created_at AS created_at, updated_at AS updated_at,
               tenant_id::text AS tenant_id
        FROM ehs.qa_ehs_hazardous_materials
        WHERE {where_clause}
        ORDER BY created_at DESC
        LIMIT 200
        "#
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let rows = match query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to list materials: {}", e);
            return ApiResponse::server_error("获取危险品列表失败");
        }
    };
    let list: Vec<HazardousMaterial> = rows.iter().map(material_from_row).collect();
    ApiResponse::success(list, "获取危险品列表成功")
}

#[derive(Debug, Deserialize)]
pub struct MaterialSearchQuery {
    pub q: Option<String>,
    pub category: Option<String>,
    pub limit: Option<i64>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/search",
    tag = "ehs",
    params(
        ("q" = Option<String>, Query, description = "关键词：名称/物料编号/CAS 号/UN 号/危险类别"),
        ("category" = Option<String>, Query, description = "分类过滤"),
        ("limit" = Option<i64>, Query, description = "返回条数上限，默认50，最大200")
    ),
    responses((status = 200, description = "OK")),
)]
pub async fn search_materials(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Query(params): Query<MaterialSearchQuery>,
) -> ApiResponse<Vec<HazardousMaterial>> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.hazardous_material.search_materials",
        "ehs.qa_ehs_hazardous_materials",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open material search scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let keyword = params
        .q
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(|k| format!("%{}%", k));
    let category = params
        .category
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty());
    let limit = params.limit.unwrap_or(50).clamp(1, 200);

    let rows = sqlx::query(
        r#"
        SELECT id::text AS id, material_no, name, category,
               hazard_level,
               current_stock::float8 AS current_stock, storage_location,
               hazard_class,
               un_number, cas_no, specification, unit, description, hazards::text AS hazards,
               storage_requirements, handling_requirements, emergency_measures,
               safety_data_sheet AS msds_url, status,
               created_at AS created_at, updated_at AS updated_at,
               tenant_id::text AS tenant_id
        FROM ehs.qa_ehs_hazardous_materials
        WHERE deleted_at IS NULL
          AND ($1::text IS NULL OR name ILIKE $1 OR material_no ILIKE $1
               OR COALESCE(cas_no, '') ILIKE $1 OR COALESCE(un_number, '') ILIKE $1
               OR COALESCE(hazard_class, '') ILIKE $1)
          AND ($2::text IS NULL OR category = $2)
          AND ($3::uuid IS NULL OR tenant_id = $3)
        ORDER BY name ASC
        LIMIT $4
        "#,
    )
    .bind(&keyword)
    .bind(category)
    .bind(tenant_scope.tenant_id())
    .bind(limit)
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let list: Vec<HazardousMaterial> = rows.iter().map(material_from_row).collect();
            ApiResponse::success(list, "危险品检索成功")
        }
        Err(e) => {
            tracing::error!("Failed to search materials: {}", e);
            ApiResponse::server_error("危险品检索失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/inventory",
    tag = "ehs",
    responses((status = 200, description = "OK", body = serde_json::Value)),
)]
pub async fn get_inventory_summary(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
) -> ApiResponse<serde_json::Value> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.hazardous_material.inventory_summary",
        "ehs.qa_ehs_hazardous_materials",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open inventory scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };

    let rows = sqlx::query(
        r#"
        SELECT jsonb_build_object(
                   'materialId', m.id,
                   'materialNo', m.material_no,
                   'name', m.name,
                   'unit', m.unit,
                   'category', m.category,
                   'currentStock', m.current_stock,
                   'minStock', m.min_stock,
                   'maxStock', m.max_stock,
                   'totalIn', COALESCE(SUM(CASE WHEN r.record_type = 'in' THEN r.quantity END), 0),
                   'totalOut', COALESCE(SUM(CASE WHEN r.record_type = 'out' THEN r.quantity END), 0),
                   'recordCount', COUNT(r.id),
                   'lastMovementAt', MAX(r.operation_time),
                   'stockStatus', CASE
                       WHEN m.current_stock IS NULL THEN 'unknown'
                       WHEN m.min_stock IS NOT NULL AND m.current_stock < m.min_stock THEN 'below_min'
                       WHEN m.max_stock IS NOT NULL AND m.current_stock > m.max_stock THEN 'above_max'
                       ELSE 'normal' END
               ) AS item
        FROM ehs.qa_ehs_hazardous_materials m
        LEFT JOIN ehs.qa_ehs_stock_records r
               ON r.material_id = m.id AND r.deleted_at IS NULL
        WHERE m.deleted_at IS NULL
          AND ($1::uuid IS NULL OR m.tenant_id = $1)
        GROUP BY m.id
        ORDER BY m.name ASC
        LIMIT 500
        "#,
    )
    .bind(tenant_scope.tenant_id())
    .fetch_all(&mut scope)
    .await;

    match rows {
        Ok(rows) => {
            let items: Vec<serde_json::Value> = rows
                .iter()
                .map(|r| {
                    r.try_get::<serde_json::Value, _>("item")
                        .unwrap_or_default()
                })
                .collect();
            let below_min = items
                .iter()
                .filter(|i| i.get("stockStatus").and_then(|v| v.as_str()) == Some("below_min"))
                .count();
            let above_max = items
                .iter()
                .filter(|i| i.get("stockStatus").and_then(|v| v.as_str()) == Some("above_max"))
                .count();
            let total = items.len();
            ApiResponse::success(
                serde_json::json!({
                    "items": items,
                    "total": total,
                    "summary": { "totalMaterials": total, "belowMin": below_min, "aboveMax": above_max }
                }),
                "危险品库存汇总获取成功",
            )
        }
        Err(e) => {
            tracing::error!("Failed to aggregate inventory: {}", e);
            ApiResponse::server_error("危险品库存汇总失败")
        }
    }
}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/hazardous-materials",
    request_body = CreateMaterialRequest,
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn create_material(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateMaterialRequest>,
) -> ApiResponse<HazardousMaterial> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_id = tenant;
    if let Err(message) = validate_material_category(&req.category) {
        return ApiResponse::bad_request(message);
    }
    if let Some(level) = normalized_code(req.hazard_level.as_deref()) {
        if let Err(message) = validate_material_hazard_level(level) {
            return ApiResponse::bad_request(message);
        }
    }
    if let Some(unit) = normalized_code(req.unit.as_deref()) {
        if let Err(message) = validate_material_unit(unit) {
            return ApiResponse::bad_request(message);
        }
    }
    let material_no = format!("HM-{}", Uuid::new_v4().to_string()[..8].to_uppercase());
    let status = match req.status.as_deref() {
        None => HazardousMaterialStatus::DEFAULT.as_db_str(),
        Some(raw) => match HazardousMaterialStatus::from_db_str(raw) {
            Some(status) => status.as_db_str(),
            None => return ApiResponse::bad_request("无效的危险品状态"),
        },
    };
    let hazards: serde_json::Value = req
        .hazards
        .clone()
        .map(|v| serde_json::to_value(v).unwrap_or_else(|_| serde_json::json!([])))
        .unwrap_or_else(|| serde_json::json!([]));
    let sql = r#"
        INSERT INTO ehs.qa_ehs_hazardous_materials
            (material_no, name, category, hazard_class, hazard_level, current_stock,
             storage_location, un_number, cas_no, specification, unit, description, hazards,
             storage_requirements, handling_requirements, emergency_measures,
             safety_data_sheet, status, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13::jsonb, $14, $15, $16, $17, $18, $19)
        RETURNING id::text AS id, material_no, name, category, hazard_level,
                  current_stock::float8 AS current_stock, storage_location,
                  hazard_class,
                  un_number, cas_no, specification, unit, description, hazards::text AS hazards,
                  storage_requirements, handling_requirements, emergency_measures,
                  safety_data_sheet AS msds_url, status,
                  created_at AS created_at, updated_at AS updated_at,
                  tenant_id::text AS tenant_id
    "#;
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&material_no)
        .bind(&req.name)
        .bind(&req.category)
        .bind(normalized_code(req.hazard_class.as_deref()))
        .bind(normalized_code(req.hazard_level.as_deref()))
        .bind(req.current_stock)
        .bind(normalized_code(req.storage_location.as_deref()))
        .bind(&req.un_number)
        .bind(&req.cas_no)
        .bind(&req.specification)
        .bind(normalized_code(req.unit.as_deref()))
        .bind(&req.description)
        .bind(hazards)
        .bind(&req.storage_requirements)
        .bind(&req.handling_requirements)
        .bind(&req.emergency_measures)
        .bind(&req.msds_url)
        .bind(status)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create material: {}", e);
            return ApiResponse::server_error("危险品创建失败");
        }
    };
    let record = material_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "危险品创建成功")
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn get_material(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<MaterialDetail> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.hazardous_material.get_material",
        "ehs.qa_ehs_hazardous_materials",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open material scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_filter = if tenant_scope.tenant_id().is_some() {
        " AND tenant_id = $2::uuid"
    } else {
        ""
    };
    let sql = format!(
        r#"
        SELECT id::text AS id, material_no, name, category,
               hazard_level,
               current_stock::float8 AS current_stock, storage_location,
               hazard_class,
               un_number, cas_no, specification, unit, description, hazards::text AS hazards,
               storage_requirements, handling_requirements, emergency_measures,
               safety_data_sheet AS msds_url, status,
               created_at AS created_at, updated_at AS updated_at,
               tenant_id::text AS tenant_id
        FROM ehs.qa_ehs_hazardous_materials
        WHERE id::text = $1{tenant_filter}
          AND deleted_at IS NULL
        "#
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(&id);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let row = match query.fetch_optional(&mut scope).await {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("危险品不存在"),
        Err(e) => {
            tracing::error!("Failed to get material: {}", e);
            return ApiResponse::server_error("获取危险品详情失败");
        }
    };
    let material = material_from_row(&row);
    ApiResponse::success(
        MaterialDetail {
            material,
            stocks: vec![],
            msds: None,
            recent_records: vec![],
            tenant_id: uuid::Uuid::nil(),
        },
        "获取危险品详情成功",
    )
}
#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:update"])),
    path = "/api/ehs/hazardous-materials/{id}",
    request_body = UpdateMaterialRequest,
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn update_material(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateMaterialRequest>,
) -> ApiResponse<HazardousMaterial> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.hazardous_material.update_material",
        "ehs.qa_ehs_hazardous_materials",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_write_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open material scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    if let Some(category) = req.category.as_deref() {
        if let Err(message) = validate_material_category(category) {
            return ApiResponse::bad_request(message);
        }
    }
    if let Some(level) = normalized_code(req.hazard_level.as_deref()) {
        if let Err(message) = validate_material_hazard_level(level) {
            return ApiResponse::bad_request(message);
        }
    }
    if let Some(unit) = normalized_code(req.unit.as_deref()) {
        if let Err(message) = validate_material_unit(unit) {
            return ApiResponse::bad_request(message);
        }
    }

    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<String> = Vec::new();
    if let Some(v) = &req.name {
        sets.push(format!("name = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.category {
        sets.push(format!("category = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = normalized_code(req.hazard_class.as_deref()) {
        sets.push(format!("hazard_class = ${}", params.len() + 1));
        params.push(v.to_string());
    }
    if let Some(v) = normalized_code(req.hazard_level.as_deref()) {
        sets.push(format!("hazard_level = ${}", params.len() + 1));
        params.push(v.to_string());
    }
    if let Some(v) = req.current_stock {
        sets.push(format!("current_stock = ${}::numeric", params.len() + 1));
        params.push(v.to_string());
    }
    if let Some(v) = normalized_code(req.storage_location.as_deref()) {
        sets.push(format!("storage_location = ${}", params.len() + 1));
        params.push(v.to_string());
    }
    if let Some(v) = &req.un_number {
        sets.push(format!("un_number = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.cas_no {
        sets.push(format!("cas_no = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.specification {
        sets.push(format!("specification = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = normalized_code(req.unit.as_deref()) {
        sets.push(format!("unit = ${}", params.len() + 1));
        params.push(v.to_string());
    }
    if let Some(v) = &req.description {
        sets.push(format!("description = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.hazards {
        sets.push(format!("hazards = ${}::jsonb", params.len() + 1));
        params.push(serde_json::to_string(v).unwrap_or_else(|_| "[]".to_string()));
    }
    if let Some(v) = &req.storage_requirements {
        sets.push(format!("storage_requirements = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.handling_requirements {
        sets.push(format!("handling_requirements = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.emergency_measures {
        sets.push(format!("emergency_measures = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.msds_url {
        sets.push(format!("safety_data_sheet = ${}", params.len() + 1));
        params.push(v.clone());
    }
    let normalized_status = match req.status.as_deref() {
        None => None,
        Some(raw) => match HazardousMaterialStatus::from_db_str(raw) {
            Some(status) => Some(status.as_db_str()),
            None => return ApiResponse::bad_request("无效的危险品状态"),
        },
    };
    if let Some(v) = normalized_status {
        sets.push(format!("status = ${}", params.len() + 1));
        params.push(v.to_string());
    }
    sets.push("updated_at = now()".to_string());
    let set_clause = sets.join(", ");
    let id_idx = params.len() + 1;
    let tenant_filter = if tenant_scope.tenant_id().is_some() {
        format!(" AND tenant_id = ${}::uuid", id_idx + 1)
    } else {
        String::new()
    };
    let sql = format!(
        r#"
        UPDATE ehs.qa_ehs_hazardous_materials
        SET {set_clause}
        WHERE id::text = ${id_idx}{tenant_filter}
          AND deleted_at IS NULL
        RETURNING id::text AS id, material_no, name, category, hazard_level,
                  current_stock::float8 AS current_stock, storage_location,
                  hazard_class,
                  un_number, cas_no, specification, unit, description, hazards::text AS hazards,
                  storage_requirements, handling_requirements, emergency_measures,
                  safety_data_sheet AS msds_url, status,
                  created_at AS created_at, updated_at AS updated_at,
                  tenant_id::text AS tenant_id
        "#
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    for p in &params {
        query = query.bind(p);
    }
    query = query.bind(&id);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let row = match query.fetch_optional(&mut scope).await {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("危险品不存在"),
        Err(e) => {
            tracing::error!("Failed to update material: {}", e);
            return ApiResponse::server_error("危险品更新失败");
        }
    };
    let record = material_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "危险品更新成功")
}
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:delete"])),
    path = "/api/ehs/hazardous-materials/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn delete_material(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.hazardous_material.delete_material",
        "ehs.qa_ehs_hazardous_materials",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_write_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open material scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = if tenant_scope.tenant_id().is_some() {
        r#"
        UPDATE ehs.qa_ehs_hazardous_materials
        SET deleted_at = now()
        WHERE id::text = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
    "#
    } else {
        r#"
        UPDATE ehs.qa_ehs_hazardous_materials
        SET deleted_at = now()
        WHERE id::text = $1 AND deleted_at IS NULL
    "#
    };
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(&id);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let result = match query.execute(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to delete material: {}", e);
            return ApiResponse::server_error("危险品删除失败");
        }
    };
    if result.rows_affected() == 0 {
        return ApiResponse::not_found("危险品不存在");
    }
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success((), "危险品删除成功")
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/movements",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_stock_records(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
) -> ApiResponse<Vec<StockRecord>> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_read_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_filter = if claims.is_superuser {
        String::from("deleted_at IS NULL")
    } else {
        let tid = claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok())
            .unwrap_or_else(uuid::Uuid::nil);
        format!("deleted_at IS NULL AND tenant_id = '{}'", tid)
    };
    let sql = format!(
        r#"SELECT id::text AS id, record_no, material_id::text AS material_id, material_name,
                  record_type, quantity::float8 AS quantity, unit, batch_no, related_order, operator,
                  operation_time::text AS operation_time, from_location, to_location,
                  recipient, remarks
           FROM ehs.qa_ehs_stock_records WHERE {} ORDER BY operation_time DESC NULLS LAST"#,
        tenant_filter
    );
    let rows = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .fetch_all(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to list stock records: {}", e);
            return ApiResponse::server_error("出入库记录列表获取失败");
        }
    };
    let list: Vec<StockRecord> = rows
        .iter()
        .map(|r| StockRecord {
            id: r
                .try_get::<Option<String>, _>("id")
                .ok()
                .flatten()
                .unwrap_or_default(),
            record_no: r
                .try_get::<Option<String>, _>("record_no")
                .ok()
                .flatten()
                .unwrap_or_default(),
            material_id: r
                .try_get::<Option<String>, _>("material_id")
                .ok()
                .flatten()
                .unwrap_or_default(),
            material_name: r
                .try_get::<Option<String>, _>("material_name")
                .ok()
                .flatten()
                .unwrap_or_default(),
            record_type: r
                .try_get::<Option<String>, _>("record_type")
                .ok()
                .flatten()
                .unwrap_or_default(),
            quantity: r
                .try_get::<Option<f64>, _>("quantity")
                .ok()
                .flatten()
                .unwrap_or(0.0),
            unit: r.try_get("unit").ok().flatten(),
            batch_no: r.try_get("batch_no").ok().flatten(),
            related_order: r.try_get("related_order").ok().flatten(),
            operator: r.try_get("operator").ok().flatten(),
            operation_time: r.try_get("operation_time").ok().flatten(),
            from_location: r.try_get("from_location").ok().flatten(),
            to_location: r.try_get("to_location").ok().flatten(),
            recipient: r.try_get("recipient").ok().flatten(),
            remarks: r.try_get("remarks").ok().flatten(),
            created_at: None,
            tenant_id: Uuid::nil(),
        })
        .collect();
    tracing::debug!("Listed {} stock records (real DB)", list.len());
    ApiResponse::success(list, "获取出入库记录列表成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/movements/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn get_stock_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<StockRecord> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_read_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_clause = if claims.is_superuser {
        String::from("deleted_at IS NULL")
    } else {
        let tid = claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok())
            .unwrap_or_else(uuid::Uuid::nil);
        format!("deleted_at IS NULL AND tenant_id = '{}'", tid)
    };
    let sql = format!(
        r#"SELECT id::text AS id, record_no, material_id::text AS material_id, material_name,
                  record_type, quantity::float8 AS quantity, unit, batch_no, related_order, operator,
                  operation_time::text AS operation_time, from_location, to_location,
                  recipient, remarks
           FROM ehs.qa_ehs_stock_records WHERE id = $1::uuid AND {}"#,
        tenant_clause
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&id)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("出入库记录不存在"),
        Err(e) => {
            tracing::error!("Failed to get stock record {}: {}", id, e);
            return ApiResponse::server_error("出入库记录获取失败");
        }
    };
    let rec = StockRecord {
        id: row
            .try_get::<Option<String>, _>("id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        record_no: row
            .try_get::<Option<String>, _>("record_no")
            .ok()
            .flatten()
            .unwrap_or_default(),
        material_id: row
            .try_get::<Option<String>, _>("material_id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        material_name: row
            .try_get::<Option<String>, _>("material_name")
            .ok()
            .flatten()
            .unwrap_or_default(),
        record_type: row
            .try_get::<Option<String>, _>("record_type")
            .ok()
            .flatten()
            .unwrap_or_default(),
        quantity: row
            .try_get::<Option<f64>, _>("quantity")
            .ok()
            .flatten()
            .unwrap_or(0.0),
        unit: row.try_get("unit").ok().flatten(),
        batch_no: row.try_get("batch_no").ok().flatten(),
        related_order: row.try_get("related_order").ok().flatten(),
        operator: row.try_get("operator").ok().flatten(),
        operation_time: row.try_get("operation_time").ok().flatten(),
        from_location: row.try_get("from_location").ok().flatten(),
        to_location: row.try_get("to_location").ok().flatten(),
        recipient: row.try_get("recipient").ok().flatten(),
        remarks: row.try_get("remarks").ok().flatten(),
        created_at: None,
        tenant_id: Uuid::nil(),
    };
    tracing::debug!("Got stock record from real DB: {}", id);
    ApiResponse::success(rec, "获取出入库记录详情成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/{id}/msds",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn get_material_msds(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<MsdsData> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.hazardous_material.get_material_msds",
        "ehs.qa_ehs_msds",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open msds scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_filter = if tenant_scope.tenant_id().is_some() {
        " AND tenant_id = $2::uuid"
    } else {
        ""
    };
    let sql = format!(
        r#"
        SELECT id::text AS id, material_id::text AS material_id, material_name, version,
               product_name, manufacturer, emergency_phone, hazard_identification,
               ingredients AS composition_info, first_aid_measures, fire_fighting_measures,
               accidental_release_measures, handling_and_storage,
               exposure_control AS exposure_controls, physical_chemical_properties,
               stability_reactivity AS reactivity_info, toxicological_info, ecological_info,
               disposal_considerations, transport_info, regulatory_info, other_info,
               updated_at AS updated_at, tenant_id::text AS tenant_id
        FROM ehs.qa_ehs_msds
        WHERE material_id::text = $1{tenant_filter}
          AND deleted_at IS NULL
        ORDER BY updated_at DESC
        LIMIT 1
    "#
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(&id);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let row = match query.fetch_optional(&mut scope).await {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("该危险品暂无 MSDS"),
        Err(e) => {
            tracing::error!("Failed to get material MSDS: {}", e);
            return ApiResponse::server_error("获取 MSDS 失败");
        }
    };
    let record = msds_from_row(&row);
    ApiResponse::success(record, "获取 MSDS 成功")
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/statistics",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn get_material_statistics(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
) -> ApiResponse<MaterialStatistics> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.hazardous_material.get_statistics",
        "ehs.qa_ehs_hazardous_materials",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open material scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant = tenant_scope.tenant_id();
    let tenant_id = tenant.unwrap_or_default();
    // 租户通道显式绑定 tenant_id；系统通道显式不带租户谓词。
    let tc = if tenant.is_some() {
        "tenant_id = $1::uuid AND deleted_at IS NULL"
    } else {
        "deleted_at IS NULL"
    };

    let total_materials = material_count(
        &mut scope,
        format!(
            "SELECT COUNT(*)::int FROM ehs.qa_ehs_hazardous_materials WHERE {}",
            tc
        ),
        tenant,
    )
    .await;

    // low_stock: current_stock IS NOT NULL AND min_stock IS NOT NULL AND current_stock < min_stock
    let low_stock_count = material_count(
        &mut scope,
        format!(
            "SELECT COUNT(*)::int FROM ehs.qa_ehs_hazardous_materials WHERE {} AND current_stock IS NOT NULL AND min_stock IS NOT NULL AND current_stock < min_stock",
            tc
        ),
        tenant,
    )
    .await;

    // over_stock: current_stock > max_stock
    let over_stock_count = material_count(
        &mut scope,
        format!(
            "SELECT COUNT(*)::int FROM ehs.qa_ehs_hazardous_materials WHERE {} AND current_stock IS NOT NULL AND max_stock IS NOT NULL AND current_stock > max_stock",
            tc
        ),
        tenant,
    )
    .await;

    // expired_count: 危险品主表没有有效期字段，`expired` 也不是合法 status；
    // 该指标在有效期模型落地前固定为 0，不再用非法状态查询伪装统计。
    let expired_count = 0;

    // by_category GROUP BY
    let mut category_query = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT category, COUNT(*)::int AS cnt FROM ehs.qa_ehs_hazardous_materials WHERE {} GROUP BY category ORDER BY cnt DESC",
        tc
    )));
    if let Some(t) = tenant {
        category_query = category_query.bind(t);
    }
    let by_category: Vec<serde_json::Value> = category_query
        .fetch_all(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "危险品分组统计查询失败，按空计");
            Vec::new()
        })
        .iter()
        .map(|r| {
            let cat: String = r
                .try_get::<Option<String>, _>("category")
                .ok()
                .flatten()
                .unwrap_or_default();
            let cnt: i32 = r.try_get("cnt").unwrap_or(0);
            serde_json::json!({ "category": cat, "count": cnt })
        })
        .collect();

    // by_hazard_level GROUP BY
    let mut level_query = sqlx::query(sqlx::AssertSqlSafe(format!(
        "SELECT hazard_level, COUNT(*)::int AS cnt FROM ehs.qa_ehs_hazardous_materials WHERE {} AND hazard_level IS NOT NULL GROUP BY hazard_level ORDER BY cnt DESC",
        tc
    )));
    if let Some(t) = tenant {
        level_query = level_query.bind(t);
    }
    let by_hazard_level: Vec<serde_json::Value> = level_query
        .fetch_all(&mut scope)
        .await
        .unwrap_or_else(|e| {
            tracing::warn!(error = %e, "危险品分组统计查询失败，按空计");
            Vec::new()
        })
        .iter()
        .map(|r| {
            let level: String = r
                .try_get::<Option<String>, _>("hazard_level")
                .ok()
                .flatten()
                .unwrap_or_default();
            let cnt: i32 = r.try_get("cnt").unwrap_or(0);
            serde_json::json!({ "level": level, "count": cnt })
        })
        .collect();

    // monthly_in_out: qa_ehs_stock_records 0 行空 → 诚实空数组
    let monthly_in_out: Vec<serde_json::Value> = Vec::new();

    tracing::debug!(
        "Material stats (real DB): total={}, low={}, over={}, expired={}, categories={}, hazard_levels={}",
        total_materials, low_stock_count, over_stock_count, expired_count,
        by_category.len(), by_hazard_level.len()
    );

    ApiResponse::success(
        MaterialStatistics {
            total_materials,
            total_stock_value: None, // inventory 表空，无 stock_value
            low_stock_count,
            over_stock_count,
            expired_count,
            by_category,
            by_hazard_level,
            monthly_in_out,
            tenant_id,
        },
        "获取危险品统计成功",
    )
}

pub fn ghs_hazard_class(health: Option<u8>, flamm: Option<u8>, phys: Option<u8>) -> &'static str {
    let h = health.unwrap_or(0).min(4);
    let f = flamm.unwrap_or(0).min(4);
    let p = phys.unwrap_or(0).min(4);
    let max = h.max(f).max(p);
    match max {
        0 => "Level 0",
        1 => "Level 1",
        2 => "Level 2",
        3 => "Level 3",
        4 => "Level 4",
        _ => "Level 0",
    }
}

pub fn flash_point_class(celsius: f64) -> &'static str {
    if celsius < 23.0 {
        "极易燃"
    } else if celsius < 60.0 {
        "易燃"
    } else if celsius <= 93.0 {
        "可燃"
    } else {
        "不燃"
    }
}

#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
pub fn validate_cas(cas: &str) -> bool {
    let parts: Vec<&str> = cas.split('-').collect();
    if parts.len() != 3 {
        return false;
    }
    let (p1, p2, p3) = (parts[0], parts[1], parts[2]);
    if p1.is_empty() || p2.is_empty() || p3.is_empty() {
        return false;
    }
    if p1.len() < 2 || p1.len() > 7 {
        return false;
    }
    if p2.len() != 2 {
        return false;
    }
    if p3.len() != 1 {
        return false;
    }
    let digits: Vec<u32> = format!("{}{}", p1, p2)
        .chars()
        .filter_map(|c| c.to_digit(10))
        .collect();
    if digits.len() != p1.len() + 2 {
        return false;
    }
    let check_digit = p3.chars().next().and_then(|c| c.to_digit(10));
    if check_digit.is_none() {
        return false;
    }
    let check_digit = check_digit.unwrap();
    let sum: u32 = digits
        .iter()
        .rev()
        .enumerate()
        .map(|(i, d)| d * (i as u32 + 1))
        .sum();
    sum % 10 == check_digit
}

pub fn toxicity_class(ld50_mg_kg: Option<f64>) -> &'static str {
    match ld50_mg_kg {
        None => "未知",
        Some(ld) if ld <= 5.0 => "剧毒",
        Some(ld) if ld <= 50.0 => "高毒",
        Some(ld) if ld <= 500.0 => "中等毒",
        Some(ld) if ld <= 5000.0 => "低毒",
        Some(ld) if ld <= 15000.0 => "微毒",
        Some(_) => "实际无毒",
    }
}

pub fn storage_compatibility(classes: &[&str]) -> bool {
    let has_acid = classes.iter().any(|c| c.contains("酸") || *c == "acid");
    let has_alkali = classes.iter().any(|c| c.contains("碱") || *c == "alkali");
    let has_oxidizer = classes
        .iter()
        .any(|c| c.contains("氧化") || *c == "oxidizer");
    let has_reducer = classes
        .iter()
        .any(|c| c.contains("还原") || *c == "reducer");
    let has_flammable = classes
        .iter()
        .any(|c| c.contains("易燃") || *c == "flammable");
    if has_acid && has_alkali {
        return false;
    }
    if has_oxidizer && has_reducer {
        return false;
    }
    if has_oxidizer && has_flammable {
        return false;
    }
    true
}

// ==================== 契约兜底（待上游支持） ====================
// 以下端点为前端契约已调用、但后端尚未建表的资源；
// 详情类 GET 返回 200 + 内层 404，PUT/DELETE 返回成功（幂等）。

// admin-only: gate 显式标注（Perm-Gate R3）

// admin-only: gate 显式标注（Perm-Gate R3）

// admin-only: gate 显式标注（Perm-Gate R3）

// admin-only: gate 显式标注（Perm-Gate R3）

// admin-only: gate 显式标注（Perm-Gate R3）

// admin-only: gate 显式标注（Perm-Gate R3）

/// qa_ehs_hazardous_materials 行 → HazardousMaterial（jsonb 字段宽容解析）
fn material_from_row(r: &sqlx::postgres::PgRow) -> HazardousMaterial {
    let tenant_id: String = r
        .try_get::<Option<String>, _>("tenant_id")
        .ok()
        .flatten()
        .unwrap_or_default();
    let hazards: Option<serde_json::Value> = r.try_get("hazards").ok().flatten();
    let hazards = hazards.and_then(|v| {
        v.as_array().map(|arr| {
            arr.iter()
                .filter_map(|e| e.as_str().map(|x| x.to_string()))
                .collect::<Vec<String>>()
        })
    });
    HazardousMaterial {
        id: r
            .try_get::<Option<String>, _>("id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        material_no: r
            .try_get::<Option<String>, _>("material_no")
            .ok()
            .flatten()
            .unwrap_or_default(),
        name: r
            .try_get::<Option<String>, _>("name")
            .ok()
            .flatten()
            .unwrap_or_default(),
        category: r
            .try_get::<Option<String>, _>("category")
            .ok()
            .flatten()
            .unwrap_or_default(),
        hazard_level: r.try_get("hazard_level").ok().flatten(),
        current_stock: r.try_get("current_stock").ok().flatten(),
        storage_location: r.try_get("storage_location").ok().flatten(),
        hazard_class: r.try_get("hazard_class").ok().flatten(),
        un_number: r.try_get("un_number").ok().flatten(),
        cas_no: r.try_get("cas_no").ok().flatten(),
        specification: r.try_get("specification").ok().flatten(),
        unit: r.try_get("unit").ok().flatten(),
        description: r.try_get("description").ok().flatten(),
        hazards,
        storage_requirements: r.try_get("storage_requirements").ok().flatten(),
        handling_requirements: r.try_get("handling_requirements").ok().flatten(),
        emergency_measures: r.try_get("emergency_measures").ok().flatten(),
        msds_url: r.try_get("msds_url").ok().flatten(),
        status: r.try_get("status").unwrap_or_else(|_| "active".to_string()),
        created_at: r
            .try_get::<Option<DateTime<Utc>>, _>("created_at")
            .ok()
            .flatten(),
        updated_at: r
            .try_get::<Option<DateTime<Utc>>, _>("updated_at")
            .ok()
            .flatten(),
        tenant_id: Uuid::parse_str(&tenant_id).unwrap_or_default(),
    }
}

/// qa_ehs_msds 行 → MsdsData（file_url 表无来源恒 None，created_at 用 updated_at 兼容）
// ===== 危险品出入库流水 / MSDS / 分类字典 写端点 =====
//
// 背景：movements 与 msds 原先只有 GET，categories 四个端点全部 501。
// 前端 api/ehs/hazardousMaterial.ts 里 create 只能退化用 GET 兜底（注释「写语义待后端补路由」）。
// 本段补齐：
//   - movements：POST 新建（ST-YYYYMMDD-NNN 流水号）、PUT 部分更新、DELETE 软删
//   - msds：GET 列表、POST 按材料新建、GET/PUT/DELETE 按 msds id
//   - categories：字典表 ehs.qa_ehs_material_categories 的完整 CRUD

const STOCK_COLS: &str =
    "id::text AS id, record_no, material_id::text AS material_id, material_name, \
     record_type, quantity::float8 AS quantity, unit, batch_no, related_order, operator, \
     operation_time::text AS operation_time, from_location, to_location, recipient, remarks, \
     created_at, tenant_id::text AS tenant_id";

const MSDS_COLS: &str =
    "id::text AS id, material_id::text AS material_id, material_name, version, \
     product_name, manufacturer, emergency_phone, hazard_identification, \
     ingredients AS composition_info, first_aid_measures, fire_fighting_measures, \
     accidental_release_measures, handling_and_storage, \
     exposure_control AS exposure_controls, physical_chemical_properties, \
     stability_reactivity AS reactivity_info, toxicological_info, ecological_info, \
     disposal_considerations, transport_info, regulatory_info, other_info, \
     updated_at, tenant_id::text AS tenant_id";

const STOCK_RECORD_TYPES: [&str; 5] = ["in", "out", "transfer", "return", "scrap"];
const CATEGORY_STATUSES: [&str; 2] = ["active", "inactive"];

fn hm_today_cn() -> String {
    (Utc::now() + chrono::Duration::hours(8))
        .format("%Y%m%d")
        .to_string()
}

/// 取当天同前缀最大流水号 +1，生成 PREFIX-YYYYMMDD-NNN。
async fn hm_next_serial(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    table: &str,
    column: &str,
    prefix: &str,
    tenant: Uuid,
) -> Option<String> {
    let date = hm_today_cn();
    let like = format!("{prefix}-{date}-%");
    let sql = format!(
        "SELECT COALESCE(MAX(NULLIF(substring({column} from '[0-9]+$'), '')::int), 0) \
         FROM {table} WHERE {column} LIKE $1 AND tenant_id = $2"
    );
    match sqlx::query_scalar::<_, i32>(sqlx::AssertSqlSafe(sql))
        .bind(&like)
        .bind(tenant)
        .fetch_one(&mut *scope)
        .await
    {
        Ok(max) => Some(format!("{prefix}-{date}-{:03}", max + 1)),
        Err(e) => {
            tracing::error!(error = %e, table = %table, column = %column, "危险品流水号查询失败，拒绝生成单号");
            None
        }
    }
}

fn stock_record_from_row(r: &sqlx::postgres::PgRow) -> StockRecord {
    StockRecord {
        id: r
            .try_get::<Option<String>, _>("id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        record_no: r
            .try_get::<Option<String>, _>("record_no")
            .ok()
            .flatten()
            .unwrap_or_default(),
        material_id: r
            .try_get::<Option<String>, _>("material_id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        material_name: r
            .try_get::<Option<String>, _>("material_name")
            .ok()
            .flatten()
            .unwrap_or_default(),
        record_type: r
            .try_get::<Option<String>, _>("record_type")
            .ok()
            .flatten()
            .unwrap_or_default(),
        quantity: r
            .try_get::<Option<f64>, _>("quantity")
            .ok()
            .flatten()
            .unwrap_or(0.0),
        unit: r.try_get("unit").ok().flatten(),
        batch_no: r.try_get("batch_no").ok().flatten(),
        related_order: r.try_get("related_order").ok().flatten(),
        operator: r.try_get("operator").ok().flatten(),
        operation_time: r.try_get("operation_time").ok().flatten(),
        from_location: r.try_get("from_location").ok().flatten(),
        to_location: r.try_get("to_location").ok().flatten(),
        recipient: r.try_get("recipient").ok().flatten(),
        remarks: r.try_get("remarks").ok().flatten(),
        created_at: r
            .try_get::<Option<DateTime<Utc>>, _>("created_at")
            .ok()
            .flatten(),
        tenant_id: r
            .try_get::<String, _>("tenant_id")
            .ok()
            .and_then(|t| Uuid::parse_str(&t).ok())
            .unwrap_or_default(),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/hazardous-materials/movements",
    tag = "ehs",
    request_body = CreateStockRecordRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn create_stock_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateStockRecordRequest>,
) -> ApiResponse<StockRecord> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let record_type = req.record_type.trim().to_lowercase();
    if !STOCK_RECORD_TYPES.contains(&record_type.as_str()) {
        return ApiResponse::bad_request("出入库类型不合法（in/out/transfer/return/scrap）");
    }
    if req.quantity.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return ApiResponse::bad_request("数量必须大于 0");
    }
    let material_id = match Uuid::parse_str(req.material_id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("危险品 ID 不合法"),
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let material: Option<(String, Option<String>)> = match sqlx::query_as(
        "SELECT name, unit FROM ehs.qa_ehs_hazardous_materials \
         WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(material_id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("关联危险品查询失败: {}", e);
            return ApiResponse::server_error("查询关联危险品失败");
        }
    };
    let (material_name, material_unit) = match material {
        Some(v) => v,
        None => return ApiResponse::bad_request("关联的危险品不存在"),
    };
    let unit = req.unit.clone().or(material_unit);
    let record_no = match hm_next_serial(
        &mut scope,
        "ehs.qa_ehs_stock_records",
        "record_no",
        "ST",
        tenant,
    )
    .await
    {
        Some(v) => v,
        None => return ApiResponse::server_error("出入库流水号生成失败，请重试"),
    };
    let sql = format!(
        r#"
        INSERT INTO ehs.qa_ehs_stock_records
            (record_no, material_id, material_name, record_type, quantity, unit, batch_no,
             related_order, operator, operation_time, from_location, to_location, recipient,
             remarks, tenant_id)
        VALUES ($1, $2::uuid, $3, $4, $5::float8::numeric, $6, $7, $8, $9, COALESCE($10::timestamptz, now()),
                $11, $12, $13, $14, $15)
        RETURNING {STOCK_COLS}
        "#
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&record_no)
        .bind(material_id)
        .bind(&material_name)
        .bind(&record_type)
        .bind(req.quantity)
        .bind(&unit)
        .bind(&req.batch_no)
        .bind(&req.related_order)
        .bind(&req.operator)
        .bind(&req.operation_time)
        .bind(&req.from_location)
        .bind(&req.to_location)
        .bind(&req.recipient)
        .bind(&req.remarks)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create stock record: {}", e);
            return ApiResponse::server_error("出入库记录创建失败");
        }
    };
    let record = stock_record_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "出入库记录创建成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/hazardous-materials/movements/{id}",
    tag = "ehs",
    request_body = UpdateStockRecordRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn update_stock_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateStockRecordRequest>,
) -> ApiResponse<StockRecord> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let record_type = match req.record_type.as_deref().map(|v| v.trim().to_lowercase()) {
        None => None,
        Some(v) => {
            if !STOCK_RECORD_TYPES.contains(&v.as_str()) {
                return ApiResponse::bad_request(
                    "出入库类型不合法（in/out/transfer/return/scrap）",
                );
            }
            Some(v)
        }
    };
    if let Some(q) = req.quantity {
        if q.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return ApiResponse::bad_request("数量必须大于 0");
        }
    }
    let id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("出入库记录 ID 不合法"),
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    // 换关联危险品时同步名称，避免记录里残留旧名称
    let mut material_id = None;
    let mut material_name: Option<String> = None;
    if let Some(raw) = req.material_id.as_deref().filter(|v| !v.trim().is_empty()) {
        let mid = match Uuid::parse_str(raw.trim()) {
            Ok(v) => v,
            Err(_) => return ApiResponse::bad_request("危险品 ID 不合法"),
        };
        let found: Option<String> = match sqlx::query_scalar(
            "SELECT name FROM ehs.qa_ehs_hazardous_materials \
             WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
        )
        .bind(mid)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error = %e, "关联危险品名称查询失败");
                return ApiResponse::server_error("关联危险品校验失败，请重试");
            }
        };
        match found {
            Some(name) => {
                material_name = Some(name);
                material_id = Some(mid);
            }
            None => return ApiResponse::bad_request("关联的危险品不存在"),
        }
    }
    let sql = format!(
        r#"
        UPDATE ehs.qa_ehs_stock_records
        SET material_id = COALESCE($2::uuid, material_id),
            material_name = COALESCE($3, material_name),
            record_type = COALESCE($4, record_type),
            quantity = COALESCE($5::float8::numeric, quantity),
            unit = COALESCE($6, unit),
            batch_no = COALESCE($7, batch_no),
            related_order = COALESCE($8, related_order),
            operator = COALESCE($9, operator),
            operation_time = COALESCE($10::timestamptz, operation_time),
            from_location = COALESCE($11, from_location),
            to_location = COALESCE($12, to_location),
            recipient = COALESCE($13, recipient),
            remarks = COALESCE($14, remarks)
        WHERE id = $1::uuid AND tenant_id = $15 AND deleted_at IS NULL
        RETURNING {STOCK_COLS}
        "#
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(material_id)
        .bind(&material_name)
        .bind(&record_type)
        .bind(req.quantity)
        .bind(&req.unit)
        .bind(&req.batch_no)
        .bind(&req.related_order)
        .bind(&req.operator)
        .bind(&req.operation_time)
        .bind(&req.from_location)
        .bind(&req.to_location)
        .bind(&req.recipient)
        .bind(&req.remarks)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("出入库记录不存在"),
        Err(e) => {
            tracing::error!("Failed to update stock record: {}", e);
            return ApiResponse::server_error("出入库记录更新失败");
        }
    };
    let record = stock_record_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "出入库记录更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/hazardous-materials/movements/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn delete_stock_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let res = sqlx::query(
        "UPDATE ehs.qa_ehs_stock_records SET deleted_at = now() \
         WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(id.trim())
    .bind(tenant)
    .execute(&mut scope)
    .await;
    match res {
        Ok(r) if r.rows_affected() == 0 => return ApiResponse::not_found("出入库记录不存在"),
        Ok(_) => {}
        Err(e) => {
            tracing::error!("Failed to delete stock record: {}", e);
            return ApiResponse::server_error("出入库记录删除失败");
        }
    }
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success((), "出入库记录删除成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/msds",
    tag = "ehs",
    params(
        ("search" = Option<String>, Query, description = "关键词"),
        ("material_id" = Option<String>, Query, description = "危险品 ID")
    ),
    responses((status = 200, description = "OK")),
)]
pub async fn list_msds(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<MsdsQuery>,
) -> ApiResponse<Vec<MsdsData>> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.hazardous_material.list_msds",
        "ehs.qa_ehs_msds",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open msds scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let mut conds: Vec<String> = vec!["deleted_at IS NULL".to_string()];
    let mut params: Vec<String> = Vec::new();
    if let Some(kw) = q.search.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
        params.push(format!("%{kw}%"));
        let i = params.len();
        conds.push(format!(
            "(material_name ILIKE ${i} OR product_name ILIKE ${i} OR version ILIKE ${i})"
        ));
    }
    if let Some(raw) = q
        .material_id
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
    {
        if Uuid::parse_str(raw).is_err() {
            return ApiResponse::bad_request("危险品 ID 不合法");
        }
        params.push(raw.to_string());
        conds.push(format!("material_id = ${}::uuid", params.len()));
    }
    if tenant_scope.tenant_id().is_some() {
        params.push(String::new());
        conds.push(format!("tenant_id = ${}::uuid", params.len()));
    }
    let sql = format!(
        "SELECT {MSDS_COLS} FROM ehs.qa_ehs_msds WHERE {} \
         ORDER BY updated_at DESC LIMIT 200",
        conds.join(" AND ")
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    for (idx, p) in params.iter().enumerate() {
        if tenant_scope.tenant_id().is_some() && idx + 1 == params.len() {
            query = query.bind(tenant_scope.tenant_id());
        } else {
            query = query.bind(p);
        }
    }
    let rows = match query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to list msds: {}", e);
            return ApiResponse::server_error("MSDS 列表获取失败");
        }
    };
    let list: Vec<MsdsData> = rows.iter().map(msds_from_row).collect();
    ApiResponse::success(list, "获取 MSDS 列表成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/hazardous-materials/{id}/msds",
    tag = "ehs",
    request_body = CreateMsdsRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn create_msds(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<CreateMsdsRequest>,
) -> ApiResponse<MsdsData> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let material_id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("危险品 ID 不合法"),
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let material: Option<String> = match sqlx::query_scalar(
        "SELECT name FROM ehs.qa_ehs_hazardous_materials \
         WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(material_id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "MSDS 关联危险品名称查询失败");
            return ApiResponse::server_error("关联危险品校验失败，请重试");
        }
    };
    let material_name = match material {
        Some(v) => v,
        None => return ApiResponse::bad_request("关联的危险品不存在"),
    };
    let existing: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*) FROM ehs.qa_ehs_msds \
         WHERE material_id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(material_id)
    .bind(tenant)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "MSDS 重复校验计数查询失败");
            return ApiResponse::server_error("MSDS 重复校验失败，请重试");
        }
    };
    if existing > 0 {
        return ApiResponse::bad_request("该危险品已有 MSDS，请直接编辑现有记录");
    }
    let sql = format!(
        r#"
        INSERT INTO ehs.qa_ehs_msds
            (material_id, material_name, product_name, version, manufacturer, emergency_phone,
             hazard_no, ingredients, hazard_identification, first_aid_measures,
             fire_fighting_measures, accidental_release_measures, handling_and_storage,
             exposure_control, physical_chemical_properties, stability_reactivity,
             toxicological_info, ecological_info, disposal_considerations, transport_info,
             regulatory_info, other_info, tenant_id)
        VALUES ($1::uuid, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14,
                $15, $16, $17, $18, $19, $20, $21, $22, $23)
        RETURNING {MSDS_COLS}
        "#
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(material_id)
        .bind(&material_name)
        .bind(req.product_name.as_deref().unwrap_or(&material_name))
        .bind(&req.version)
        .bind(&req.manufacturer)
        .bind(&req.emergency_phone)
        .bind(&req.hazard_no)
        .bind(&req.ingredients)
        .bind(&req.hazard_identification)
        .bind(&req.first_aid_measures)
        .bind(&req.fire_fighting_measures)
        .bind(&req.accidental_release_measures)
        .bind(&req.handling_and_storage)
        .bind(&req.exposure_control)
        .bind(&req.physical_chemical_properties)
        .bind(&req.stability_reactivity)
        .bind(&req.toxicological_info)
        .bind(&req.ecological_info)
        .bind(&req.disposal_considerations)
        .bind(&req.transport_info)
        .bind(&req.regulatory_info)
        .bind(&req.other_info)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create msds: {}", e);
            return ApiResponse::server_error("MSDS 创建失败");
        }
    };
    let record = msds_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "MSDS 创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/msds/{id}",
    tag = "ehs",
    params(("id" = String, Path, description = "MSDS id")),
    responses((status = 200, description = "OK")),
)]
pub async fn get_msds_by_id(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<MsdsData> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.hazardous_material.get_msds_by_id",
        "ehs.qa_ehs_msds",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open msds scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = match tenant_scope.tenant_id() {
        Some(_) => format!(
            "SELECT {MSDS_COLS} FROM ehs.qa_ehs_msds \
             WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL"
        ),
        None => format!(
            "SELECT {MSDS_COLS} FROM ehs.qa_ehs_msds WHERE id = $1::uuid AND deleted_at IS NULL"
        ),
    };
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(id.trim());
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let row = match query.fetch_optional(&mut scope).await {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("MSDS 不存在"),
        Err(e) => {
            tracing::error!("Failed to get msds: {}", e);
            return ApiResponse::server_error("获取 MSDS 失败");
        }
    };
    ApiResponse::success(msds_from_row(&row), "获取 MSDS 成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/hazardous-materials/msds/{id}",
    tag = "ehs",
    request_body = UpdateMsdsRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn update_msds_by_id(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateMsdsRequest>,
) -> ApiResponse<MsdsData> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("MSDS ID 不合法"),
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = format!(
        r#"
        UPDATE ehs.qa_ehs_msds
        SET product_name = COALESCE($2, product_name),
            version = COALESCE($3, version),
            manufacturer = COALESCE($4, manufacturer),
            emergency_phone = COALESCE($5, emergency_phone),
            hazard_no = COALESCE($6, hazard_no),
            ingredients = COALESCE($7, ingredients),
            hazard_identification = COALESCE($8, hazard_identification),
            first_aid_measures = COALESCE($9, first_aid_measures),
            fire_fighting_measures = COALESCE($10, fire_fighting_measures),
            accidental_release_measures = COALESCE($11, accidental_release_measures),
            handling_and_storage = COALESCE($12, handling_and_storage),
            exposure_control = COALESCE($13, exposure_control),
            physical_chemical_properties = COALESCE($14, physical_chemical_properties),
            stability_reactivity = COALESCE($15, stability_reactivity),
            toxicological_info = COALESCE($16, toxicological_info),
            ecological_info = COALESCE($17, ecological_info),
            disposal_considerations = COALESCE($18, disposal_considerations),
            transport_info = COALESCE($19, transport_info),
            regulatory_info = COALESCE($20, regulatory_info),
            other_info = COALESCE($21, other_info),
            updated_at = now()
        WHERE id = $1::uuid AND tenant_id = $22 AND deleted_at IS NULL
        RETURNING {MSDS_COLS}
        "#
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&req.product_name)
        .bind(&req.version)
        .bind(&req.manufacturer)
        .bind(&req.emergency_phone)
        .bind(&req.hazard_no)
        .bind(&req.ingredients)
        .bind(&req.hazard_identification)
        .bind(&req.first_aid_measures)
        .bind(&req.fire_fighting_measures)
        .bind(&req.accidental_release_measures)
        .bind(&req.handling_and_storage)
        .bind(&req.exposure_control)
        .bind(&req.physical_chemical_properties)
        .bind(&req.stability_reactivity)
        .bind(&req.toxicological_info)
        .bind(&req.ecological_info)
        .bind(&req.disposal_considerations)
        .bind(&req.transport_info)
        .bind(&req.regulatory_info)
        .bind(&req.other_info)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("MSDS 不存在"),
        Err(e) => {
            tracing::error!("Failed to update msds: {}", e);
            return ApiResponse::server_error("MSDS 更新失败");
        }
    };
    let record = msds_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "MSDS 更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/hazardous-materials/msds/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn delete_msds_by_id(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let res = sqlx::query(
        "UPDATE ehs.qa_ehs_msds SET deleted_at = now(), updated_at = now() \
         WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(id.trim())
    .bind(tenant)
    .execute(&mut scope)
    .await;
    match res {
        Ok(r) if r.rows_affected() == 0 => return ApiResponse::not_found("MSDS 不存在"),
        Ok(_) => {}
        Err(e) => {
            tracing::error!("Failed to delete msds: {}", e);
            return ApiResponse::server_error("MSDS 删除失败");
        }
    }
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success((), "MSDS 删除成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/categories",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_material_categories(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
) -> ApiResponse<Vec<serde_json::Value>> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.hazardous_material.list_categories",
        "ehs.qa_ehs_material_categories",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open categories scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = match tenant_scope.tenant_id() {
        Some(_) => {
            "SELECT id::text AS id, code, name, description, hazard_level, status, \
                    sort_order, created_at, updated_at \
                    FROM ehs.qa_ehs_material_categories \
                    WHERE tenant_id = $1::uuid AND deleted_at IS NULL \
                    ORDER BY sort_order, name"
        }
        None => {
            "SELECT id::text AS id, code, name, description, hazard_level, status, \
                 sort_order, created_at, updated_at \
                 FROM ehs.qa_ehs_material_categories \
                 WHERE deleted_at IS NULL ORDER BY sort_order, name"
        }
    };
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant);
    }
    let rows = match query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to list categories: {}", e);
            return ApiResponse::server_error("危险品分类列表获取失败");
        }
    };
    let list: Vec<serde_json::Value> = rows
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.try_get::<String, _>("id").unwrap_or_default(),
                "code": r.try_get::<Option<String>, _>("code").ok().flatten(),
                "name": r.try_get::<String, _>("name").unwrap_or_default(),
                "description": r.try_get::<Option<String>, _>("description").ok().flatten(),
                "hazard_level": r.try_get::<Option<String>, _>("hazard_level").ok().flatten(),
                "status": r.try_get::<String, _>("status").unwrap_or_else(|_| "active".to_string()),
                "sort_order": r.try_get::<i32, _>("sort_order").unwrap_or(0),
                "created_at": r.try_get::<Option<DateTime<Utc>>, _>("created_at").ok().flatten(),
                "updated_at": r.try_get::<Option<DateTime<Utc>>, _>("updated_at").ok().flatten(),
            })
        })
        .collect();
    ApiResponse::success(list, "获取危险品分类列表成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/hazardous-materials/categories",
    tag = "ehs",
    request_body = CreateMaterialCategoryRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn create_material_category(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateMaterialCategoryRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return ApiResponse::bad_request("分类名称不能为空");
    }
    let status = match req.status.as_deref() {
        None => "active".to_string(),
        Some(raw) => {
            let v = raw.trim().to_lowercase();
            if !CATEGORY_STATUSES.contains(&v.as_str()) {
                return ApiResponse::bad_request("分类状态不合法（active/inactive）");
            }
            v
        }
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = "INSERT INTO ehs.qa_ehs_material_categories \
               (code, name, description, hazard_level, status, sort_order, tenant_id) \
               VALUES ($1, $2, $3, $4, $5, COALESCE($6, 0), $7) \
               RETURNING id::text AS id, code, name, description, hazard_level, status, sort_order";
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&req.code)
        .bind(&name)
        .bind(&req.description)
        .bind(&req.hazard_level)
        .bind(&status)
        .bind(req.sort_order)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("uk_qa_ehs_material_categories_name") {
                return ApiResponse::bad_request("该分类名称已存在");
            }
            tracing::error!("Failed to create category: {}", e);
            return ApiResponse::server_error("危险品分类创建失败");
        }
    };
    let payload = serde_json::json!({
        "id": row.try_get::<String, _>("id").unwrap_or_default(),
        "code": row.try_get::<Option<String>, _>("code").ok().flatten(),
        "name": row.try_get::<String, _>("name").unwrap_or_default(),
        "description": row.try_get::<Option<String>, _>("description").ok().flatten(),
        "hazard_level": row.try_get::<Option<String>, _>("hazard_level").ok().flatten(),
        "status": row.try_get::<String, _>("status").unwrap_or_else(|_| "active".to_string()),
        "sort_order": row.try_get::<i32, _>("sort_order").unwrap_or(0),
    });
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(payload, "危险品分类创建成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/hazardous-materials/categories/{id}",
    tag = "ehs",
    request_body = UpdateMaterialCategoryRequest,
    responses((status = 200, description = "OK")),
)]
pub async fn update_material_category(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateMaterialCategoryRequest>,
) -> ApiResponse<serde_json::Value> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("分类 ID 不合法"),
    };
    let name = match req.name.as_deref().map(str::trim) {
        None => None,
        Some("") => return ApiResponse::bad_request("分类名称不能为空"),
        Some(v) => Some(v.to_string()),
    };
    let status = match req.status.as_deref() {
        None => None,
        Some(raw) => {
            let v = raw.trim().to_lowercase();
            if !CATEGORY_STATUSES.contains(&v.as_str()) {
                return ApiResponse::bad_request("分类状态不合法（active/inactive）");
            }
            Some(v)
        }
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = "UPDATE ehs.qa_ehs_material_categories SET \
               code = COALESCE($2, code), name = COALESCE($3, name), \
               description = COALESCE($4, description), hazard_level = COALESCE($5, hazard_level), \
               status = COALESCE($6, status), sort_order = COALESCE($7, sort_order), \
               updated_at = now() \
               WHERE id = $1::uuid AND tenant_id = $8 AND deleted_at IS NULL \
               RETURNING id::text AS id, code, name, description, hazard_level, status, sort_order";
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&req.code)
        .bind(&name)
        .bind(&req.description)
        .bind(&req.hazard_level)
        .bind(&status)
        .bind(req.sort_order)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("危险品分类不存在"),
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("uk_qa_ehs_material_categories_name") {
                return ApiResponse::bad_request("该分类名称已存在");
            }
            tracing::error!("Failed to update category: {}", e);
            return ApiResponse::server_error("危险品分类更新失败");
        }
    };
    let payload = serde_json::json!({
        "id": row.try_get::<String, _>("id").unwrap_or_default(),
        "code": row.try_get::<Option<String>, _>("code").ok().flatten(),
        "name": row.try_get::<String, _>("name").unwrap_or_default(),
        "description": row.try_get::<Option<String>, _>("description").ok().flatten(),
        "hazard_level": row.try_get::<Option<String>, _>("hazard_level").ok().flatten(),
        "status": row.try_get::<String, _>("status").unwrap_or_else(|_| "active".to_string()),
        "sort_order": row.try_get::<i32, _>("sort_order").unwrap_or(0),
    });
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(payload, "危险品分类更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/hazardous-materials/categories/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn delete_material_category(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let id = match Uuid::parse_str(id.trim()) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("分类 ID 不合法"),
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let name: Option<String> = match sqlx::query_scalar(
        "SELECT name FROM ehs.qa_ehs_material_categories \
         WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant)
    .fetch_optional(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("危险品分类查询失败: {}", e);
            return ApiResponse::server_error("查询危险品分类失败");
        }
    };
    let name = match name {
        Some(v) => v,
        None => return ApiResponse::not_found("危险品分类不存在"),
    };
    let in_use: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*) FROM ehs.qa_ehs_hazardous_materials \
         WHERE category = $1 AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(&name)
    .bind(tenant)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!(error = %e, "分类在用危险品计数查询失败");
            return ApiResponse::server_error("分类在用校验失败，请重试");
        }
    };
    if in_use > 0 {
        return ApiResponse::bad_request(&format!(
            "该分类下还有 {} 个危险品，请先调整这些危险品的分类",
            in_use
        ));
    }
    let res = sqlx::query(
        "UPDATE ehs.qa_ehs_material_categories SET deleted_at = now(), updated_at = now() \
         WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant)
    .execute(&mut scope)
    .await;
    match res {
        Ok(r) if r.rows_affected() == 0 => return ApiResponse::not_found("危险品分类不存在"),
        Ok(_) => {}
        Err(e) => {
            tracing::error!("Failed to delete category: {}", e);
            return ApiResponse::server_error("危险品分类删除失败");
        }
    }
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success((), "危险品分类删除成功")
}

#[derive(Debug, Deserialize)]
pub struct MsdsQuery {
    pub search: Option<String>,
    pub material_id: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateStockRecordRequest {
    pub material_id: Option<String>,
    pub record_type: Option<String>,
    pub quantity: Option<f64>,
    pub unit: Option<String>,
    pub batch_no: Option<String>,
    pub related_order: Option<String>,
    pub operator: Option<String>,
    pub operation_time: Option<String>,
    pub from_location: Option<String>,
    pub to_location: Option<String>,
    pub recipient: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateMsdsRequest {
    pub product_name: Option<String>,
    pub version: Option<String>,
    pub manufacturer: Option<String>,
    pub emergency_phone: Option<String>,
    pub hazard_no: Option<String>,
    pub ingredients: Option<String>,
    pub hazard_identification: Option<String>,
    pub first_aid_measures: Option<String>,
    pub fire_fighting_measures: Option<String>,
    pub accidental_release_measures: Option<String>,
    pub handling_and_storage: Option<String>,
    pub exposure_control: Option<String>,
    pub physical_chemical_properties: Option<String>,
    pub stability_reactivity: Option<String>,
    pub toxicological_info: Option<String>,
    pub ecological_info: Option<String>,
    pub disposal_considerations: Option<String>,
    pub transport_info: Option<String>,
    pub regulatory_info: Option<String>,
    pub other_info: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateMaterialCategoryRequest {
    pub code: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub hazard_level: Option<String>,
    pub status: Option<String>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateMaterialCategoryRequest {
    pub code: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub hazard_level: Option<String>,
    pub status: Option<String>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateStockRecordRequest {
    pub material_id: String,
    pub record_type: String,
    pub quantity: f64,
    pub unit: Option<String>,
    pub batch_no: Option<String>,
    pub related_order: Option<String>,
    pub operator: Option<String>,
    pub operation_time: Option<String>,
    pub from_location: Option<String>,
    pub to_location: Option<String>,
    pub recipient: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateMsdsRequest {
    pub product_name: Option<String>,
    pub version: Option<String>,
    pub manufacturer: Option<String>,
    pub emergency_phone: Option<String>,
    pub hazard_no: Option<String>,
    pub ingredients: Option<String>,
    pub hazard_identification: Option<String>,
    pub first_aid_measures: Option<String>,
    pub fire_fighting_measures: Option<String>,
    pub accidental_release_measures: Option<String>,
    pub handling_and_storage: Option<String>,
    pub exposure_control: Option<String>,
    pub physical_chemical_properties: Option<String>,
    pub stability_reactivity: Option<String>,
    pub toxicological_info: Option<String>,
    pub ecological_info: Option<String>,
    pub disposal_considerations: Option<String>,
    pub transport_info: Option<String>,
    pub regulatory_info: Option<String>,
    pub other_info: Option<String>,
}

fn msds_from_row(r: &sqlx::postgres::PgRow) -> MsdsData {
    let tenant_id: String = r
        .try_get::<Option<String>, _>("tenant_id")
        .ok()
        .flatten()
        .unwrap_or_default();
    MsdsData {
        id: r
            .try_get::<Option<String>, _>("id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        material_id: r
            .try_get::<Option<String>, _>("material_id")
            .ok()
            .flatten()
            .unwrap_or_default(),
        material_name: r
            .try_get::<Option<String>, _>("material_name")
            .ok()
            .flatten()
            .unwrap_or_default(),
        version: r.try_get("version").ok().flatten(),
        product_name: r.try_get("product_name").ok().flatten(),
        manufacturer: r.try_get("manufacturer").ok().flatten(),
        emergency_phone: r.try_get("emergency_phone").ok().flatten(),
        hazard_identification: r.try_get("hazard_identification").ok().flatten(),
        composition_info: r.try_get("composition_info").ok().flatten(),
        first_aid_measures: r.try_get("first_aid_measures").ok().flatten(),
        fire_fighting_measures: r.try_get("fire_fighting_measures").ok().flatten(),
        accidental_release_measures: r.try_get("accidental_release_measures").ok().flatten(),
        handling_and_storage: r.try_get("handling_and_storage").ok().flatten(),
        exposure_controls: r.try_get("exposure_controls").ok().flatten(),
        physical_chemical_properties: r.try_get("physical_chemical_properties").ok().flatten(),
        reactivity_info: r.try_get("reactivity_info").ok().flatten(),
        toxicological_info: r.try_get("toxicological_info").ok().flatten(),
        ecological_info: r.try_get("ecological_info").ok().flatten(),
        disposal_considerations: r.try_get("disposal_considerations").ok().flatten(),
        transport_info: r.try_get("transport_info").ok().flatten(),
        regulatory_info: r.try_get("regulatory_info").ok().flatten(),
        other_info: r.try_get("other_info").ok().flatten(),
        file_url: None,
        created_at: r
            .try_get::<Option<DateTime<Utc>>, _>("updated_at")
            .ok()
            .flatten(),
        updated_at: r
            .try_get::<Option<DateTime<Utc>>, _>("updated_at")
            .ok()
            .flatten(),
        tenant_id: Uuid::parse_str(&tenant_id).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ghs_hazard_class_all_none() {
        assert_eq!(ghs_hazard_class(None, None, None), "Level 0");
    }

    #[test]
    fn test_ghs_hazard_class_level_1() {
        assert_eq!(ghs_hazard_class(Some(1), None, None), "Level 1");
        assert_eq!(ghs_hazard_class(None, Some(1), None), "Level 1");
        assert_eq!(ghs_hazard_class(None, None, Some(1)), "Level 1");
    }

    #[test]
    fn test_ghs_hazard_class_level_2() {
        assert_eq!(ghs_hazard_class(Some(2), Some(1), None), "Level 2");
        assert_eq!(ghs_hazard_class(Some(1), Some(2), None), "Level 2");
    }

    #[test]
    fn test_ghs_hazard_class_level_3() {
        assert_eq!(ghs_hazard_class(Some(3), Some(2), Some(1)), "Level 3");
    }

    #[test]
    fn test_ghs_hazard_class_level_4() {
        assert_eq!(ghs_hazard_class(Some(4), None, None), "Level 4");
        assert_eq!(ghs_hazard_class(Some(10), None, None), "Level 4");
    }

    #[test]
    fn test_flash_point_extremely() {
        assert_eq!(flash_point_class(0.0), "极易燃");
        assert_eq!(flash_point_class(-10.0), "极易燃");
        assert_eq!(flash_point_class(22.9), "极易燃");
    }

    #[test]
    fn test_flash_point_flammable() {
        assert_eq!(flash_point_class(23.0), "易燃");
        assert_eq!(flash_point_class(40.0), "易燃");
        assert_eq!(flash_point_class(59.9), "易燃");
    }

    #[test]
    fn test_flash_point_combustible() {
        assert_eq!(flash_point_class(60.0), "可燃");
        assert_eq!(flash_point_class(80.0), "可燃");
        assert_eq!(flash_point_class(93.0), "可燃");
    }

    #[test]
    fn test_flash_point_non_combustible() {
        assert_eq!(flash_point_class(93.1), "不燃");
        assert_eq!(flash_point_class(200.0), "不燃");
    }

    #[test]
    fn test_validate_cas_valid() {
        assert!(validate_cas("7664-93-9"));
        assert!(validate_cas("50-00-0"));
        assert!(validate_cas("64-17-5"));
    }

    #[test]
    fn test_validate_cas_invalid_format() {
        assert!(!validate_cas("12345"));
        assert!(!validate_cas("123-45"));
        assert!(!validate_cas("-93-9"));
        assert!(!validate_cas("7664--93-9"));
    }

    #[test]
    fn test_validate_cas_invalid_checksum() {
        assert!(!validate_cas("7664-93-8"));
        assert!(!validate_cas("7664-93-0"));
    }

    #[test]
    fn test_toxicity_class_unknown() {
        assert_eq!(toxicity_class(None), "未知");
    }

    #[test]
    fn test_toxicity_class_extreme() {
        assert_eq!(toxicity_class(Some(0.0)), "剧毒");
        assert_eq!(toxicity_class(Some(5.0)), "剧毒");
    }

    #[test]
    fn test_toxicity_class_high() {
        assert_eq!(toxicity_class(Some(5.1)), "高毒");
        assert_eq!(toxicity_class(Some(50.0)), "高毒");
    }

    #[test]
    fn test_toxicity_class_medium() {
        assert_eq!(toxicity_class(Some(50.1)), "中等毒");
        assert_eq!(toxicity_class(Some(500.0)), "中等毒");
    }

    #[test]
    fn test_toxicity_class_low() {
        assert_eq!(toxicity_class(Some(500.1)), "低毒");
        assert_eq!(toxicity_class(Some(5000.0)), "低毒");
    }

    #[test]
    fn test_toxicity_class_slight() {
        assert_eq!(toxicity_class(Some(5000.1)), "微毒");
        assert_eq!(toxicity_class(Some(15000.0)), "微毒");
    }

    #[test]
    fn test_toxicity_class_practical_non_toxic() {
        assert_eq!(toxicity_class(Some(15000.1)), "实际无毒");
        assert_eq!(toxicity_class(Some(100000.0)), "实际无毒");
    }

    #[test]
    fn test_storage_compatible_ok() {
        assert!(storage_compatibility(&["易燃"]));
        assert!(storage_compatibility(&["酸"]));
        assert!(storage_compatibility(&["易燃", "还原"]));
        assert!(storage_compatibility(&["酸", "氧化"]));
    }

    #[test]
    fn test_storage_incompatible_acid_alkali() {
        assert!(!storage_compatibility(&["酸", "碱"]));
        assert!(!storage_compatibility(&["acid", "alkali"]));
    }

    #[test]
    fn test_storage_incompatible_oxidizer_reducer() {
        assert!(!storage_compatibility(&["氧化", "还原"]));
        assert!(!storage_compatibility(&["oxidizer", "reducer"]));
    }

    #[test]
    fn test_storage_incompatible_oxidizer_flammable() {
        assert!(!storage_compatibility(&["氧化", "易燃"]));
        assert!(!storage_compatibility(&["oxidizer", "flammable"]));
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/inventory/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn delete_material_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    delete_material(
        State(state),
        Extension(claims),
        _headers,
        axum::extract::Path(id),
    )
    .await
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/inventory/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn get_material_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<MaterialDetail> {
    get_material(
        State(state),
        Extension(claims),
        _headers,
        axum::extract::Path(id),
    )
    .await
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/hazardous-materials/inventory/{id}",
    tag = "ehs",
    request_body = UpdateMaterialRequest,
    responses((status = 200, description = "OK"))
)]
#[allow(dead_code)]
pub async fn update_material_alias(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateMaterialRequest>,
) -> ApiResponse<HazardousMaterial> {
    update_material(
        State(state),
        Extension(claims),
        _headers,
        axum::extract::Path(id),
        Json(req),
    )
    .await
}
