//! Occupational disease prevention - Hazard factors, detection records, cases, protection, and training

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
use topems_shared_core::locale::Locale;
use topems_shared_core::response::ApiResponse;
use utoipa::ToSchema;

use uuid::Uuid;

use crate::shared::permission::{dual_scope, open_read_scope, open_write_scope};
use crate::shared::AppState;
pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/occupational-disease/statistics",
            get(get_disease_statistics),
        )
        .route(
            "/occupational-diseases/factors",
            get(list_hazard_factors).post(create_hazard_factor),
        )
        .route(
            "/occupational-diseases/factors/{id}",
            get(get_hazard_factor)
                .put(update_hazard_factor)
                .delete(delete_hazard_factor),
        )
        .route(
            "/occupational-diseases/detection-records",
            get(list_detection_records).post(create_detection_record),
        )
        .route(
            "/occupational-diseases/detection-records/{id}",
            get(get_detection_record)
                .put(update_detection_record)
                .delete(delete_detection_record),
        )
        .route(
            "/occupational-diseases/cases",
            get(list_disease_cases).post(create_disease_case),
        )
        .route(
            "/occupational-diseases/cases/{id}",
            get(get_disease_case)
                .put(update_disease_case)
                .delete(delete_disease_case),
        )
        .route(
            "/occupational-diseases/protection-measures",
            get(list_protection_measures).post(create_protection_measure),
        )
        .route(
            "/occupational-diseases/protection-measures/{id}",
            get(get_protection_measure)
                .put(update_protection_measure)
                .delete(delete_protection_measure),
        )
}

#[derive(Debug, Deserialize)]
pub struct DiseaseQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub status: Option<String>,
    pub factor_type: Option<String>,
    pub year: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct HazardFactor {
    pub id: String,
    pub factor_no: String,
    pub name: String,
    pub factor_type: String,
    pub category: Option<String>,
    pub description: Option<String>,
    pub hazard_level: Option<String>,
    pub exposure_limit: Option<String>,
    pub unit: Option<String>,
    pub sources: Option<Vec<String>>,
    pub affected_positions: Option<Vec<String>>,
    pub affected_count: Option<i32>,
    pub status: String,
    pub remarks: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct DetectionRecord {
    pub id: String,
    pub record_no: String,
    pub factor_id: Option<String>,
    pub factor_name: String,
    pub factor_type: String,
    pub detect_point: String,
    pub detect_date: Option<String>,
    pub detect_agency: Option<String>,
    pub detect_method: Option<String>,
    pub concentration: Option<String>,
    pub unit: Option<String>,
    pub standard_value: Option<String>,
    pub result: String,
    pub detector: Option<String>,
    pub status: String,
    pub remarks: Option<String>,
    pub attachments: Option<Vec<String>>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct DiseaseCase {
    pub id: String,
    pub case_no: String,
    pub employee_id: String,
    pub employee_name: String,
    pub gender: Option<String>,
    pub age: Option<i64>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub disease_type: String,
    pub disease_name: String,
    pub hazard_factor: Option<String>,
    pub diagnosis_date: Option<String>,
    pub diagnosis_hospital: Option<String>,
    pub diagnosis_basis: Option<String>,
    pub work_related: bool,
    pub severity: Option<String>,
    pub status: String,
    pub treatment: Option<String>,
    pub compensation: Option<String>,
    pub attachments: Option<Vec<String>>,
    pub reported_at: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct ProtectionMeasure {
    pub id: String,
    pub measure_no: String,
    pub title: String,
    pub measure_type: String,
    pub description: Option<String>,
    pub related_factors: Option<Vec<String>>,
    pub related_positions: Option<Vec<String>>,
    pub implementation_date: Option<String>,
    pub status: String,
    pub responsible_person: Option<String>,
    pub effectiveness: Option<String>,
    pub inspection_date: Option<String>,
    pub remarks: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct HealthTraining {
    pub id: String,
    pub training_no: String,
    pub title: String,
    pub training_type: String,
    pub content: Option<String>,
    pub trainer: Option<String>,
    pub training_date: Option<String>,
    pub location: Option<String>,
    pub participants_count: Option<i32>,
    pub duration_hours: Option<i32>,
    pub status: String,
    pub pass_rate: Option<f64>,
    pub attachments: Option<Vec<String>>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Serialize)]
pub struct DiseaseStatistics {
    pub total_factors: i32,
    pub controlled_factors: i32,
    pub total_detections: i32,
    pub qualified_detections: i32,
    pub total_cases: i32,
    pub active_cases: i32,
    pub total_trainings: i32,
    pub total_participants: i32,
    pub by_factor_type: Vec<serde_json::Value>,
    pub by_department: Vec<serde_json::Value>,

    pub tenant_id: Uuid,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateHazardFactorRequest {
    pub name: String,
    pub factor_type: String,
    pub category: Option<String>,
    pub description: Option<String>,
    pub hazard_level: Option<String>,
    pub exposure_limit: Option<String>,
    pub unit: Option<String>,
    pub sources: Option<Vec<String>>,
    pub affected_positions: Option<Vec<String>>,
    pub affected_count: Option<i32>,
    pub remarks: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateHazardFactorRequest {
    pub name: Option<String>,
    pub factor_type: Option<String>,
    pub category: Option<String>,
    pub description: Option<String>,
    pub hazard_level: Option<String>,
    pub exposure_limit: Option<String>,
    pub unit: Option<String>,
    pub sources: Option<Vec<String>>,
    pub affected_positions: Option<Vec<String>>,
    pub affected_count: Option<i32>,
    pub status: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateDetectionRecordRequest {
    pub factor_id: Option<String>,
    #[serde(default)]
    pub factor_name: String,
    #[serde(default)]
    pub factor_type: String,
    pub detect_point: String,
    pub detect_date: Option<String>,
    pub detect_agency: Option<String>,
    pub detect_method: Option<String>,
    pub concentration: Option<String>,
    pub unit: Option<String>,
    pub standard_value: Option<String>,
    #[serde(default = "ods_default_result")]
    pub result: String,
    pub detector: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateDiseaseCaseRequest {
    pub employee_id: String,
    pub employee_name: String,
    pub gender: Option<String>,
    pub age: Option<i64>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub disease_type: String,
    pub disease_name: String,
    pub hazard_factor: Option<String>,
    pub diagnosis_date: Option<String>,
    pub diagnosis_hospital: Option<String>,
    pub diagnosis_basis: Option<String>,
    pub work_related: Option<bool>,
    pub severity: Option<String>,
    pub status: Option<String>,
    pub treatment: Option<String>,
    pub compensation: Option<String>,
    pub attachments: Option<Vec<String>>,
    pub reported_at: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateDiseaseCaseRequest {
    pub employee_name: Option<String>,
    pub gender: Option<String>,
    pub age: Option<i64>,
    pub department: Option<String>,
    pub position: Option<String>,
    pub disease_type: Option<String>,
    pub disease_name: Option<String>,
    pub hazard_factor: Option<String>,
    pub diagnosis_date: Option<String>,
    pub diagnosis_hospital: Option<String>,
    pub diagnosis_basis: Option<String>,
    pub work_related: Option<bool>,
    pub severity: Option<String>,
    pub status: Option<String>,
    pub treatment: Option<String>,
    pub compensation: Option<String>,
    pub attachments: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateProtectionMeasureRequest {
    pub title: String,
    pub measure_type: String,
    pub description: Option<String>,
    pub related_factors: Option<Vec<String>>,
    pub related_positions: Option<Vec<String>>,
    pub implementation_date: Option<String>,
    pub responsible_person: Option<String>,
    pub effectiveness: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateHealthTrainingRequest {
    pub title: String,
    pub training_type: String,
    pub content: Option<String>,
    pub trainer: Option<String>,
    pub training_date: Option<String>,
    pub location: Option<String>,
    pub participants_count: Option<i32>,
    pub duration_hours: Option<i32>,
    pub pass_rate: Option<f64>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:hazard:read"])),
    path = "/api/ehs/occupational-diseases/factors",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_hazard_factors(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Query(q): Query<FactorQuery>,
) -> ApiResponse<Vec<HazardFactor>> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational.list_hazard_factors",
        "ehs.qa_ehs_hazard_factors",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open occupational disease scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let mut conds: Vec<String> = vec!["deleted_at IS NULL".to_string()];
    let mut params: Vec<String> = Vec::new();
    if let Some(v) = q.keyword.as_deref().filter(|v| !v.trim().is_empty()) {
        params.push(format!("%{}%", v.trim()));
        let i = params.len();
        conds.push(format!(
            "(factor_no ILIKE ${i} OR name ILIKE ${i} OR category ILIKE ${i})"
        ));
    }
    if let Some(v) = q.factor_type.as_deref().filter(|v| !v.trim().is_empty()) {
        params.push(v.to_string());
        conds.push(format!("factor_type = ${}", params.len()));
    }
    if let Some(v) = q.status.as_deref().filter(|v| !v.trim().is_empty()) {
        params.push(v.to_string());
        conds.push(format!("status = ${}", params.len()));
    }
    if let Some(tenant) = tenant_scope.tenant_id() {
        params.push(tenant.to_string());
        conds.push(format!("tenant_id = ${}::uuid", params.len()));
    }
    let sql = format!(
        "SELECT {FACTOR_COLS} FROM ehs.qa_ehs_hazard_factors WHERE {} ORDER BY created_at DESC LIMIT 500",
        conds.join(" AND ")
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    for p in &params {
        query = query.bind(p);
    }
    let rows = match query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to list hazard factors: {}", e);
            return ApiResponse::server_error("获取危害因素列表失败");
        }
    };
    let factors: Vec<HazardFactor> = rows.iter().map(hazard_factor_from_row).collect();
    ApiResponse::success(factors, "获取危害因素列表成功")
}

// gate: admin-only
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:hazard:admin"])),
    path = "/api/ehs/occupational-diseases/factors",
    request_body = CreateHazardFactorRequest,
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn create_hazard_factor(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateHazardFactorRequest>,
) -> ApiResponse<HazardFactor> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    if req.name.trim().is_empty() {
        return ApiResponse::bad_request("危害因素名称不能为空");
    }
    if req.factor_type.trim().is_empty() {
        return ApiResponse::bad_request("危害因素类型不能为空");
    }
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let factor_no = match ods_next_serial(
        &mut scope,
        "ehs.qa_ehs_hazard_factors",
        "factor_no",
        "HF",
        tenant,
    )
    .await
    {
        Some(v) => v,
        None => return ApiResponse::server_error("危害因素编号生成失败，请重试"),
    };
    let sources = req
        .sources
        .as_ref()
        .map(|v| serde_json::to_value(v).unwrap_or(serde_json::Value::Null))
        .unwrap_or(serde_json::Value::Null);
    let positions = req
        .affected_positions
        .as_ref()
        .map(|v| serde_json::to_value(v).unwrap_or(serde_json::Value::Null))
        .unwrap_or(serde_json::Value::Null);
    let sql = format!(
        r#"
        INSERT INTO ehs.qa_ehs_hazard_factors
            (factor_no, name, factor_type, category, description, hazard_level,
             exposure_limit, unit, sources, affected_positions, affected_count, remarks, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::jsonb, $10::jsonb, $11, $12, $13)
        RETURNING {FACTOR_COLS}
        "#
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&factor_no)
        .bind(&req.name)
        .bind(&req.factor_type)
        .bind(&req.category)
        .bind(&req.description)
        .bind(&req.hazard_level)
        .bind(&req.exposure_limit)
        .bind(&req.unit)
        .bind(sources)
        .bind(positions)
        .bind(req.affected_count)
        .bind(&req.remarks)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create hazard factor: {}", e);
            return ApiResponse::server_error("危害因素创建失败");
        }
    };
    let factor = hazard_factor_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(factor, "危害因素创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:hazard:read"])),
    path = "/api/ehs/occupational-diseases/factors/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn get_hazard_factor(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<HazardFactor> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational.get_hazard_factor",
        "ehs.qa_ehs_hazard_factors",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open occupational disease scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let locale = Locale::from_headers(&headers).as_sql();
    let result = match tenant_scope.tenant_id() {
        Some(tenant) => {
            sqlx::query(
                r#"
                SELECT
                    id::text AS id, factor_no,
                    CASE WHEN $2 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name,
                    factor_type, category, description, hazard_level, exposure_limit, unit,
                    sources::text AS sources, affected_positions::text AS affected_positions,
                    affected_count, status, remarks,
                    created_at AS created_at, updated_at AS updated_at
                FROM ehs.qa_ehs_hazard_factors
                WHERE id = $1::uuid AND tenant_id = $3::uuid AND deleted_at IS NULL
                "#,
            )
            .bind(&id)
            .bind(locale)
            .bind(tenant)
            .fetch_optional(&mut scope)
            .await
        }
        // 系统通道（超管跨租户）：SQL 里显式不含任何 tenant_id 谓词。
        None => {
            sqlx::query(
                r#"
                SELECT
                    id::text AS id, factor_no,
                    CASE WHEN $2 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name,
                    factor_type, category, description, hazard_level, exposure_limit, unit,
                    sources::text AS sources, affected_positions::text AS affected_positions,
                    affected_count, status, remarks,
                    created_at AS created_at, updated_at AS updated_at
                FROM ehs.qa_ehs_hazard_factors
                WHERE id = $1::uuid AND deleted_at IS NULL
                "#,
            )
            .bind(&id)
            .bind(locale)
            .fetch_optional(&mut scope)
            .await
        }
    };

    let row = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to get hazard factor: {}", e);
            return ApiResponse::server_error("获取危害因素详情失败");
        }
    };
    let row = match row {
        Some(r) => r,
        None => return ApiResponse::not_found("危害因素不存在"),
    };

    let sources = row
        .try_get::<Option<String>, _>("sources")
        .ok()
        .flatten()
        .and_then(|t| serde_json::from_str(&t).ok());
    let positions = row
        .try_get::<Option<String>, _>("affected_positions")
        .ok()
        .flatten()
        .and_then(|t| serde_json::from_str(&t).ok());
    let factor = HazardFactor {
        id: row.try_get::<String, _>("id").unwrap_or_default(),
        factor_no: row
            .try_get::<Option<String>, _>("factor_no")
            .ok()
            .flatten()
            .unwrap_or_default(),
        name: row.try_get::<String, _>("name").unwrap_or_default(),
        factor_type: row
            .try_get::<Option<String>, _>("factor_type")
            .ok()
            .flatten()
            .unwrap_or_default(),
        category: row.try_get::<Option<String>, _>("category").ok().flatten(),
        description: row
            .try_get::<Option<String>, _>("description")
            .ok()
            .flatten(),
        hazard_level: row
            .try_get::<Option<String>, _>("hazard_level")
            .ok()
            .flatten(),
        exposure_limit: row
            .try_get::<Option<String>, _>("exposure_limit")
            .ok()
            .flatten(),
        unit: row.try_get::<Option<String>, _>("unit").ok().flatten(),
        sources,
        affected_positions: positions,
        affected_count: row
            .try_get::<Option<i32>, _>("affected_count")
            .ok()
            .flatten(),
        status: row
            .try_get::<Option<String>, _>("status")
            .ok()
            .flatten()
            .unwrap_or_else(|| "active".to_string()),
        remarks: row.try_get::<Option<String>, _>("remarks").ok().flatten(),
        created_at: row
            .try_get::<Option<DateTime<Utc>>, _>("created_at")
            .ok()
            .flatten(),
        updated_at: row
            .try_get::<Option<DateTime<Utc>>, _>("updated_at")
            .ok()
            .flatten(),
        tenant_id: uuid::Uuid::nil(),
    };

    ApiResponse::success(factor, "获取危害因素详情成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:hazard:admin"])),
    path = "/api/ehs/occupational-diseases/factors/{id}",
    request_body = UpdateHazardFactorRequest,
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn update_hazard_factor(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateHazardFactorRequest>,
) -> ApiResponse<HazardFactor> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    if let Some(v) = &req.status {
        if !FACTOR_STATUSES.contains(&v.as_str()) {
            return ApiResponse::bad_request("危害因素状态不合法");
        }
    }
    let id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("危害因素 ID 不合法"),
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    // sources / affected_positions 在 ehs.qa_ehs_hazard_factors 上是 text 列（存 JSON 文本），
    // 之前按 jsonb 绑定 + "COALESCE($9::jsonb, sources)" 会直接报
    // "COALESCE types jsonb and text cannot be matched" → 500。改为写文本。
    let sources = req
        .sources
        .as_ref()
        .map(|v| serde_json::to_string(v).unwrap_or_else(|_| "[]".to_string()));
    let positions = req
        .affected_positions
        .as_ref()
        .map(|v| serde_json::to_string(v).unwrap_or_else(|_| "[]".to_string()));
    let sql = format!(
        r#"
        UPDATE ehs.qa_ehs_hazard_factors
        SET name = COALESCE($2, name),
            factor_type = COALESCE($3, factor_type),
            category = COALESCE($4, category),
            description = COALESCE($5, description),
            hazard_level = COALESCE($6, hazard_level),
            exposure_limit = COALESCE($7, exposure_limit),
            unit = COALESCE($8, unit),
            sources = COALESCE($9, sources),
            affected_positions = COALESCE($10, affected_positions),
            affected_count = COALESCE($11, affected_count),
            status = COALESCE($12, status),
            remarks = COALESCE($13, remarks),
            updated_at = now()
        WHERE id = $1::uuid AND tenant_id = $14 AND deleted_at IS NULL
        RETURNING {FACTOR_COLS}
        "#
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&req.name)
        .bind(&req.factor_type)
        .bind(&req.category)
        .bind(&req.description)
        .bind(&req.hazard_level)
        .bind(&req.exposure_limit)
        .bind(&req.unit)
        .bind(sources)
        .bind(positions)
        .bind(req.affected_count)
        .bind(&req.status)
        .bind(&req.remarks)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("危害因素不存在"),
        Err(e) => {
            tracing::error!("Failed to update hazard factor: {}", e);
            return ApiResponse::server_error("危害因素更新失败");
        }
    };
    let factor = hazard_factor_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(factor, "危害因素更新成功")
}

// gate: admin-only
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:hazard:admin"])),
    path = "/api/ehs/occupational-diseases/factors/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn delete_hazard_factor(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("危害因素 ID 不合法"),
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let used: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*) FROM ehs.qa_ehs_detection_records \
         WHERE factor_id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant)
    .fetch_one(&mut scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("统计危害因素引用记录失败: {}", e);
            return ApiResponse::server_error("读取危害因素引用记录失败");
        }
    };
    if used > 0 {
        return ApiResponse::bad_request("该危害因素已有检测记录，请先删除相关检测记录");
    }
    let res = sqlx::query(
        "UPDATE ehs.qa_ehs_hazard_factors SET deleted_at = now(), updated_at = now() \
         WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant)
    .execute(&mut scope)
    .await;
    let res = match res {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to delete hazard factor: {}", e);
            return ApiResponse::server_error("危害因素删除失败");
        }
    };
    if res.rows_affected() == 0 {
        return ApiResponse::not_found("危害因素不存在");
    }
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success((), "危害因素删除成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/occupational-diseases/detection-records",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_detection_records(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Query(q): Query<DetectionQuery>,
) -> ApiResponse<Vec<DetectionRecord>> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational.list_detection_records",
        "ehs.qa_ehs_detection_records",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open occupational disease scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let mut conds: Vec<String> = vec!["deleted_at IS NULL".to_string()];
    let mut params: Vec<String> = Vec::new();
    if let Some(v) = q.keyword.as_deref().filter(|v| !v.trim().is_empty()) {
        params.push(format!("%{}%", v.trim()));
        let i = params.len();
        conds.push(format!(
            "(record_no ILIKE ${i} OR factor_name ILIKE ${i} OR detect_point ILIKE ${i})"
        ));
    }
    if let Some(v) = q.factor_id.as_deref().filter(|v| !v.trim().is_empty()) {
        if Uuid::parse_str(v).is_err() {
            return ApiResponse::bad_request("危害因素 ID 不合法");
        }
        params.push(v.to_string());
        conds.push(format!("factor_id = ${}::uuid", params.len()));
    }
    if let Some(v) = q.result.as_deref().filter(|v| !v.trim().is_empty()) {
        params.push(v.to_string());
        conds.push(format!("result = ${}", params.len()));
    }
    if let Some(v) = q.start_date.as_deref().filter(|v| !v.trim().is_empty()) {
        params.push(v.to_string());
        conds.push(format!("detect_date >= ${}::date", params.len()));
    }
    if let Some(v) = q.end_date.as_deref().filter(|v| !v.trim().is_empty()) {
        params.push(v.to_string());
        conds.push(format!("detect_date <= ${}::date", params.len()));
    }
    if let Some(tenant) = tenant_scope.tenant_id() {
        params.push(tenant.to_string());
        conds.push(format!("tenant_id = ${}::uuid", params.len()));
    }
    let sql = format!(
        "SELECT {DETECTION_COLS} FROM ehs.qa_ehs_detection_records WHERE {} ORDER BY created_at DESC LIMIT 500",
        conds.join(" AND ")
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    for p in &params {
        query = query.bind(p);
    }
    let rows = match query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to list detection records: {}", e);
            return ApiResponse::server_error("获取检测记录列表失败");
        }
    };
    let records: Vec<DetectionRecord> = rows.iter().map(detection_record_from_row).collect();
    ApiResponse::success(records, "获取检测记录列表成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/occupational-diseases/detection-records",
    request_body = CreateDetectionRecordRequest,
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn create_detection_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateDetectionRecordRequest>,
) -> ApiResponse<DetectionRecord> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    if req.detect_point.trim().is_empty() {
        return ApiResponse::bad_request("检测点位不能为空");
    }
    if !DETECTION_RESULTS.contains(&req.result.as_str()) {
        return ApiResponse::bad_request("检测结论不合法");
    }
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    // 关联危害因素时，名称与类型以危害因素档案为准，避免同一因素在不同记录中写法不一致
    let mut factor_name = req.factor_name.trim().to_string();
    let mut factor_type = req.factor_type.trim().to_string();
    let factor_id = match req
        .factor_id
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .map(Uuid::parse_str)
    {
        None => None,
        Some(Ok(v)) => {
            let factor: Option<(String, String)> = match sqlx::query_as(
                "SELECT name, factor_type FROM ehs.qa_ehs_hazard_factors \
                 WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
            )
            .bind(v)
            .bind(tenant)
            .fetch_optional(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "关联危害因素名称查询失败");
                    return ApiResponse::server_error("关联危害因素校验失败，请重试");
                }
            };
            match factor {
                Some((name, ftype)) => {
                    factor_name = name;
                    factor_type = ftype;
                    Some(v)
                }
                None => return ApiResponse::bad_request("关联的危害因素不存在"),
            }
        }
        Some(Err(_)) => return ApiResponse::bad_request("危害因素 ID 不合法"),
    };
    if factor_id.is_none() && factor_name.is_empty() {
        return ApiResponse::bad_request("危害因素名称不能为空");
    }
    let record_no = match ods_next_serial(
        &mut scope,
        "ehs.qa_ehs_detection_records",
        "record_no",
        "DR",
        tenant,
    )
    .await
    {
        Some(v) => v,
        None => return ApiResponse::server_error("检测记录编号生成失败，请重试"),
    };
    let detect_date = req.detect_date.as_deref().and_then(ods_date);
    let sql = format!(
        r#"
        INSERT INTO ehs.qa_ehs_detection_records
            (record_no, factor_id, factor_name, factor_type, detect_point, detect_date,
             detect_agency, detect_method, concentration, unit, standard_value, result,
             detector, remarks, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6::date, $7, $8, $9, $10, $11, $12, $13, $14, $15)
        RETURNING {DETECTION_COLS}
        "#
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&record_no)
        .bind(factor_id)
        .bind(&factor_name)
        .bind(&factor_type)
        .bind(&req.detect_point)
        .bind(detect_date)
        .bind(&req.detect_agency)
        .bind(&req.detect_method)
        .bind(&req.concentration)
        .bind(&req.unit)
        .bind(&req.standard_value)
        .bind(req.result.as_str())
        .bind(&req.detector)
        .bind(&req.remarks)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create detection record: {}", e);
            return ApiResponse::server_error("检测记录创建失败");
        }
    };
    let record = detection_record_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "检测记录创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/occupational-diseases/detection-records/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn get_detection_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<DetectionRecord> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational.get_detection_record",
        "ehs.qa_ehs_detection_records",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open occupational disease scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    // 租户通道带 tenant_id 谓词；系统通道（超管）不带，避免 uuid/text 隐式比较报错
    let sql = match tenant_scope.tenant_id() {
        Some(_) => format!(
            "SELECT {DETECTION_COLS} FROM ehs.qa_ehs_detection_records \
             WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL"
        ),
        None => format!(
            "SELECT {DETECTION_COLS} FROM ehs.qa_ehs_detection_records \
             WHERE id = $1::uuid AND deleted_at IS NULL"
        ),
    };
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(&id);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant.to_string());
    }
    let row = match query.fetch_optional(&mut scope).await {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("检测记录不存在"),
        Err(e) => {
            tracing::error!("Failed to get detection record: {}", e);
            return ApiResponse::server_error("获取检测记录详情失败");
        }
    };
    ApiResponse::success(detection_record_from_row(&row), "获取检测记录详情成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:delete"])),
    path = "/api/ehs/occupational-diseases/detection-records/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn delete_detection_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("检测记录 ID 不合法"),
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let res = sqlx::query(
        "UPDATE ehs.qa_ehs_detection_records SET deleted_at = now(), updated_at = now() \
         WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant)
    .execute(&mut scope)
    .await;
    let res = match res {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to delete detection record: {}", e);
            return ApiResponse::server_error("检测记录删除失败");
        }
    };
    if res.rows_affected() == 0 {
        return ApiResponse::not_found("检测记录不存在");
    }
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success((), "检测记录删除成功")
}

#[derive(Debug, Deserialize)]
pub struct DiseaseCaseQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub disease_type: Option<String>,
    pub severity: Option<String>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:disease:read"])),
    path = "/api/ehs/occupational-diseases/cases",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_disease_cases(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Query(q): Query<DiseaseCaseQuery>,
) -> ApiResponse<Vec<DiseaseCase>> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational.list_disease_cases",
        "ehs.qa_ehs_disease_cases",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open occupational disease scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let page = q.page.unwrap_or(1).max(1);
    let page_size = q.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;

    // 租户通道显式绑定 tenant_id；系统通道（超管跨租户）SQL 里显式不含任何 tenant_id 谓词。
    let query = match tenant_scope.tenant_id() {
        Some(tenant) => {
            let mut params: Vec<String> = Vec::new();
            let mut where_clause =
                String::from(" WHERE tenant_id = $1::uuid AND deleted_at IS NULL");
            if let Some(s) = &q.status {
                where_clause.push_str(&format!(" AND status = ${}", params.len() + 2));
                params.push(s.clone());
            }
            if let Some(d) = &q.disease_type {
                where_clause.push_str(&format!(" AND disease_type = ${}", params.len() + 2));
                params.push(d.clone());
            }
            if let Some(v) = &q.severity {
                where_clause.push_str(&format!(" AND severity = ${}", params.len() + 2));
                params.push(v.clone());
            }
            if let Some(search) = &q.search {
                where_clause.push_str(&format!(
                    " AND (employee_name ILIKE ${} OR employee_id ILIKE ${} OR case_no ILIKE ${})",
                    params.len() + 2,
                    params.len() + 3,
                    params.len() + 4
                ));
                let like = format!("%{search}%");
                params.push(like.clone());
                params.push(like.clone());
                params.push(like);
            }
            let sql = format!(
                r#"
                SELECT id::text AS id, case_no, employee_id, employee_name, gender, age,
                       department, position, disease_type, disease_name, hazard_factor,
                       diagnosed_at::text AS diagnosis_date, diagnosing_hospital AS diagnosis_hospital,
                       diagnosis_basis, work_related, severity, status, treatment_plan AS treatment,
                       compensation_status AS compensation, attachments,
                       reported_at AS reported_at, created_at AS created_at,
                       updated_at AS updated_at, tenant_id::text AS tenant_id
                FROM ehs.qa_ehs_disease_cases
                {where_clause}
                ORDER BY created_at DESC
                LIMIT {page_size} OFFSET {offset}
                "#
            );
            let mut q = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(tenant);
            for p in &params {
                q = q.bind(p);
            }
            q
        }
        None => {
            let mut params: Vec<String> = Vec::new();
            let mut where_clause = String::from(" WHERE deleted_at IS NULL");
            if let Some(s) = &q.status {
                where_clause.push_str(&format!(" AND status = ${}", params.len() + 1));
                params.push(s.clone());
            }
            if let Some(d) = &q.disease_type {
                where_clause.push_str(&format!(" AND disease_type = ${}", params.len() + 1));
                params.push(d.clone());
            }
            if let Some(v) = &q.severity {
                where_clause.push_str(&format!(" AND severity = ${}", params.len() + 1));
                params.push(v.clone());
            }
            if let Some(search) = &q.search {
                where_clause.push_str(&format!(
                    " AND (employee_name ILIKE ${} OR employee_id ILIKE ${} OR case_no ILIKE ${})",
                    params.len() + 1,
                    params.len() + 2,
                    params.len() + 3
                ));
                let like = format!("%{search}%");
                params.push(like.clone());
                params.push(like.clone());
                params.push(like);
            }
            let sql = format!(
                r#"
                SELECT id::text AS id, case_no, employee_id, employee_name, gender, age,
                       department, position, disease_type, disease_name, hazard_factor,
                       diagnosed_at::text AS diagnosis_date, diagnosing_hospital AS diagnosis_hospital,
                       diagnosis_basis, work_related, severity, status, treatment_plan AS treatment,
                       compensation_status AS compensation, attachments,
                       reported_at AS reported_at, created_at AS created_at,
                       updated_at AS updated_at, tenant_id::text AS tenant_id
                FROM ehs.qa_ehs_disease_cases
                {where_clause}
                ORDER BY created_at DESC
                LIMIT {page_size} OFFSET {offset}
                "#
            );
            let mut q = sqlx::query(sqlx::AssertSqlSafe(sql));
            for p in &params {
                q = q.bind(p);
            }
            q
        }
    };
    let rows = match query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to list disease cases: {}", e);
            return ApiResponse::server_error("获取职业病案例列表失败");
        }
    };
    let list: Vec<DiseaseCase> = rows.iter().map(disease_case_from_row).collect();
    ApiResponse::success(list, "获取职业病案例列表成功")
}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:disease:write"])),
    path = "/api/ehs/occupational-diseases/cases",
    request_body = CreateDiseaseCaseRequest,
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn create_disease_case(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateDiseaseCaseRequest>,
) -> ApiResponse<DiseaseCase> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let tenant_id = tenant;
    let case_no = format!("DC-{}", Uuid::new_v4().to_string()[..8].to_uppercase());
    let status = req
        .status
        .clone()
        .unwrap_or_else(|| "suspected".to_string());
    let attachments: serde_json::Value = req
        .attachments
        .clone()
        .map(|v| serde_json::to_value(v).unwrap_or_else(|_| serde_json::json!([])))
        .unwrap_or_else(|| serde_json::json!([]));
    let diagnosis_date = req
        .diagnosis_date
        .clone()
        .map(|d| d.split('T').next().unwrap_or(&d).to_string());
    let sql = r#"
        INSERT INTO ehs.qa_ehs_disease_cases
            (case_no, employee_id, employee_name, gender, age, department, position,
             disease_type, disease_name, hazard_factor, diagnosed_at, diagnosing_hospital,
             diagnosis_basis, work_related, severity, status, treatment_plan,
             compensation_status, attachments, reported_at, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11::date, $12, $13, $14, $15, $16,
                $17, $18, $19, $20::timestamptz, $21)
        RETURNING id::text AS id, case_no, employee_id, employee_name, gender, age,
                  department, position, disease_type, disease_name, hazard_factor,
                  diagnosed_at::text AS diagnosis_date, diagnosing_hospital AS diagnosis_hospital,
                  diagnosis_basis, work_related, severity, status, treatment_plan AS treatment,
                  compensation_status AS compensation, attachments,
                  reported_at AS reported_at, created_at AS created_at,
                  updated_at AS updated_at, tenant_id::text AS tenant_id
    "#;
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&case_no)
        .bind(&req.employee_id)
        .bind(&req.employee_name)
        .bind(&req.gender)
        .bind(req.age)
        .bind(&req.department)
        .bind(&req.position)
        .bind(&req.disease_type)
        .bind(&req.disease_name)
        .bind(&req.hazard_factor)
        .bind(&diagnosis_date)
        .bind(&req.diagnosis_hospital)
        .bind(&req.diagnosis_basis)
        .bind(req.work_related.unwrap_or(false))
        .bind(&req.severity)
        .bind(&status)
        .bind(&req.treatment)
        .bind(&req.compensation)
        .bind(attachments)
        .bind(&req.reported_at)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create disease case: {}", e);
            return ApiResponse::server_error("职业病案例创建失败");
        }
    };
    let record = disease_case_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "职业病案例创建成功")
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:disease:read"])),
    path = "/api/ehs/occupational-diseases/cases/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn get_disease_case(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<DiseaseCase> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational.get_disease_case",
        "ehs.qa_ehs_disease_cases",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open occupational disease scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let row = match tenant_scope.tenant_id() {
        Some(tenant) => {
            let sql = r#"
                SELECT id::text AS id, case_no, employee_id, employee_name, gender, age,
                       department, position, disease_type, disease_name, hazard_factor,
                       diagnosed_at::text AS diagnosis_date, diagnosing_hospital AS diagnosis_hospital,
                       diagnosis_basis, work_related, severity, status, treatment_plan AS treatment,
                       compensation_status AS compensation, attachments,
                       reported_at AS reported_at, created_at AS created_at,
                       updated_at AS updated_at, tenant_id::text AS tenant_id
                FROM ehs.qa_ehs_disease_cases
                WHERE id::text = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
            "#;
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(&id)
                .bind(tenant)
                .fetch_optional(&mut scope)
                .await
        }
        // 系统通道（超管跨租户）：SQL 里显式不含任何 tenant_id 谓词。
        None => {
            let sql = r#"
                SELECT id::text AS id, case_no, employee_id, employee_name, gender, age,
                       department, position, disease_type, disease_name, hazard_factor,
                       diagnosed_at::text AS diagnosis_date, diagnosing_hospital AS diagnosis_hospital,
                       diagnosis_basis, work_related, severity, status, treatment_plan AS treatment,
                       compensation_status AS compensation, attachments,
                       reported_at AS reported_at, created_at AS created_at,
                       updated_at AS updated_at, tenant_id::text AS tenant_id
                FROM ehs.qa_ehs_disease_cases
                WHERE id::text = $1 AND deleted_at IS NULL
            "#;
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(&id)
                .fetch_optional(&mut scope)
                .await
        }
    };
    let row = match row {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("职业病案例不存在"),
        Err(e) => {
            tracing::error!("Failed to get disease case: {}", e);
            return ApiResponse::server_error("获取职业病案例详情失败");
        }
    };
    let record = disease_case_from_row(&row);
    ApiResponse::success(record, "获取职业病案例详情成功")
}
#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:disease:write"])),
    path = "/api/ehs/occupational-diseases/cases/{id}",
    request_body = UpdateDiseaseCaseRequest,
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn update_disease_case(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateDiseaseCaseRequest>,
) -> ApiResponse<DiseaseCase> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational.update_disease_case",
        "ehs.qa_ehs_disease_cases",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_write_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to begin occupational disease txn: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let mut sets: Vec<String> = Vec::new();
    let mut params: Vec<String> = Vec::new();
    if let Some(v) = &req.employee_name {
        sets.push(format!("employee_name = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.gender {
        sets.push(format!("gender = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = req.age {
        sets.push(format!("age = ${}", params.len() + 1));
        params.push(v.to_string());
    }
    if let Some(v) = &req.department {
        sets.push(format!("department = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.position {
        sets.push(format!("position = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.disease_type {
        sets.push(format!("disease_type = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.disease_name {
        sets.push(format!("disease_name = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.hazard_factor {
        sets.push(format!("hazard_factor = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.diagnosis_date {
        let d = v.split('T').next().unwrap_or(v).to_string();
        sets.push(format!("diagnosed_at = ${}", params.len() + 1));
        params.push(d);
    }
    if let Some(v) = &req.diagnosis_hospital {
        sets.push(format!("diagnosing_hospital = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.diagnosis_basis {
        sets.push(format!("diagnosis_basis = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = req.work_related {
        sets.push(format!("work_related = ${}", params.len() + 1));
        params.push(v.to_string());
    }
    if let Some(v) = &req.severity {
        sets.push(format!("severity = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.status {
        sets.push(format!("status = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.treatment {
        sets.push(format!("treatment_plan = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.compensation {
        sets.push(format!("compensation_status = ${}", params.len() + 1));
        params.push(v.clone());
    }
    if let Some(v) = &req.attachments {
        sets.push(format!("attachments = ${}", params.len() + 1));
        params.push(serde_json::to_string(v).unwrap_or_else(|_| "[]".to_string()));
    }
    sets.push("updated_at = now()".to_string());
    let set_clause = sets.join(", ");
    let row = match tenant_scope.tenant_id() {
        // 租户通道：tenant_id = $N::uuid
        Some(tenant) => {
            let id_idx = params.len() + 1;
            let tenant_idx = params.len() + 2;
            let sql = format!(
                r#"
                UPDATE ehs.qa_ehs_disease_cases
                SET {set_clause}
                WHERE id::text = ${id_idx}
                  AND tenant_id = ${tenant_idx}::uuid
                  AND deleted_at IS NULL
                RETURNING id::text AS id, case_no, employee_id, employee_name, gender, age,
                          department, position, disease_type, disease_name, hazard_factor,
                          diagnosed_at::text AS diagnosis_date, diagnosing_hospital AS diagnosis_hospital,
                          diagnosis_basis, work_related, severity, status, treatment_plan AS treatment,
                          compensation_status AS compensation, attachments,
                          reported_at AS reported_at, created_at AS created_at,
                          updated_at AS updated_at, tenant_id::text AS tenant_id
                "#
            );
            let mut q = sqlx::query(sqlx::AssertSqlSafe(sql));
            for p in &params {
                q = q.bind(p);
            }
            q.bind(&id).bind(tenant).fetch_optional(&mut scope).await
        }
        // 系统通道（超管跨租户）：SQL 里显式不含任何 tenant_id 谓词。
        None => {
            let id_idx = params.len() + 1;
            let sql = format!(
                r#"
                UPDATE ehs.qa_ehs_disease_cases
                SET {set_clause}
                WHERE id::text = ${id_idx}
                  AND deleted_at IS NULL
                RETURNING id::text AS id, case_no, employee_id, employee_name, gender, age,
                          department, position, disease_type, disease_name, hazard_factor,
                          diagnosed_at::text AS diagnosis_date, diagnosing_hospital AS diagnosis_hospital,
                          diagnosis_basis, work_related, severity, status, treatment_plan AS treatment,
                          compensation_status AS compensation, attachments,
                          reported_at AS reported_at, created_at AS created_at,
                          updated_at AS updated_at, tenant_id::text AS tenant_id
                "#
            );
            let mut q = sqlx::query(sqlx::AssertSqlSafe(sql));
            for p in &params {
                q = q.bind(p);
            }
            q.bind(&id).fetch_optional(&mut scope).await
        }
    };
    let row = match row {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("职业病案例不存在"),
        Err(e) => {
            tracing::error!("Failed to update disease case: {}", e);
            return ApiResponse::server_error("职业病案例更新失败");
        }
    };
    let record = disease_case_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "职业病案例更新成功")
}
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:disease:write"])),
    path = "/api/ehs/occupational-diseases/cases/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn delete_disease_case(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational.delete_disease_case",
        "ehs.qa_ehs_disease_cases",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_write_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to begin occupational disease txn: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let result = match tenant_scope.tenant_id() {
        Some(tenant) => {
            let sql = r#"
                UPDATE ehs.qa_ehs_disease_cases
                SET deleted_at = now()
                WHERE id::text = $1 AND tenant_id = $2::uuid AND deleted_at IS NULL
            "#;
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(&id)
                .bind(tenant)
                .execute(&mut scope)
                .await
        }
        // 系统通道（超管跨租户）：SQL 里显式不含任何 tenant_id 谓词。
        None => {
            let sql = r#"
                UPDATE ehs.qa_ehs_disease_cases
                SET deleted_at = now()
                WHERE id::text = $1 AND deleted_at IS NULL
            "#;
            sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(&id)
                .execute(&mut scope)
                .await
        }
    };
    let result = match result {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to delete disease case: {}", e);
            return ApiResponse::server_error("职业病案例删除失败");
        }
    };
    if result.rows_affected() == 0 {
        return ApiResponse::not_found("职业病案例不存在");
    }
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success((), "职业病案例删除成功")
}
#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/occupational-diseases/protection-measures",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn list_protection_measures(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Query(q): Query<ProtectionQuery>,
) -> ApiResponse<Vec<ProtectionMeasure>> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational.list_protection_measures",
        "ehs.qa_ehs_protection_measures",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open occupational disease scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let mut conds: Vec<String> = vec!["deleted_at IS NULL".to_string()];
    let mut params: Vec<String> = Vec::new();
    if let Some(v) = q.keyword.as_deref().filter(|v| !v.trim().is_empty()) {
        params.push(format!("%{}%", v.trim()));
        let i = params.len();
        conds.push(format!(
            "(measure_no ILIKE ${i} OR title ILIKE ${i} OR responsible_person ILIKE ${i})"
        ));
    }
    if let Some(v) = q.measure_type.as_deref().filter(|v| !v.trim().is_empty()) {
        params.push(v.to_string());
        conds.push(format!("measure_type = ${}", params.len()));
    }
    if let Some(v) = q.status.as_deref().filter(|v| !v.trim().is_empty()) {
        params.push(v.to_string());
        conds.push(format!("status = ${}", params.len()));
    }
    if let Some(tenant) = tenant_scope.tenant_id() {
        params.push(tenant.to_string());
        conds.push(format!("tenant_id = ${}::uuid", params.len()));
    }
    let sql = format!(
        "SELECT {PROTECTION_COLS} FROM ehs.qa_ehs_protection_measures WHERE {} ORDER BY created_at DESC LIMIT 500",
        conds.join(" AND ")
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
    for p in &params {
        query = query.bind(p);
    }
    let rows = match query.fetch_all(&mut scope).await {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to list protection measures: {}", e);
            return ApiResponse::server_error("获取防护措施列表失败");
        }
    };
    let items: Vec<ProtectionMeasure> = rows.iter().map(protection_measure_from_row).collect();
    ApiResponse::success(items, "获取防护措施列表成功")
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["ehs:write"])),
    path = "/api/ehs/occupational-diseases/protection-measures",
    request_body = CreateProtectionMeasureRequest,
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn create_protection_measure(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    Json(req): Json<CreateProtectionMeasureRequest>,
) -> ApiResponse<ProtectionMeasure> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    if req.title.trim().is_empty() {
        return ApiResponse::bad_request("防护措施名称不能为空");
    }
    if req.measure_type.trim().is_empty() {
        return ApiResponse::bad_request("防护措施类型不能为空");
    }
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let measure_no = match ods_next_serial(
        &mut scope,
        "ehs.qa_ehs_protection_measures",
        "measure_no",
        "PM",
        tenant,
    )
    .await
    {
        Some(v) => v,
        None => return ApiResponse::server_error("防护措施编号生成失败，请重试"),
    };
    let related_factors = req
        .related_factors
        .as_ref()
        .map(|v| serde_json::to_value(v).unwrap_or(serde_json::Value::Null))
        .unwrap_or(serde_json::Value::Null);
    let related_positions = req
        .related_positions
        .as_ref()
        .map(|v| serde_json::to_value(v).unwrap_or(serde_json::Value::Null))
        .unwrap_or(serde_json::Value::Null);
    let implementation_date = req.implementation_date.as_deref().and_then(ods_date);
    let sql = format!(
        r#"
        INSERT INTO ehs.qa_ehs_protection_measures
            (measure_no, title, measure_type, description, related_factors, related_positions,
             implementation_date, responsible_person, effectiveness, remarks, tenant_id)
        VALUES ($1, $2, $3, $4, $5::jsonb, $6::jsonb, $7::date, $8, $9, $10, $11)
        RETURNING {PROTECTION_COLS}
        "#
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&measure_no)
        .bind(&req.title)
        .bind(&req.measure_type)
        .bind(&req.description)
        .bind(related_factors)
        .bind(related_positions)
        .bind(implementation_date)
        .bind(&req.responsible_person)
        .bind(&req.effectiveness)
        .bind(&req.remarks)
        .bind(tenant)
        .fetch_one(&mut scope)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to create protection measure: {}", e);
            return ApiResponse::server_error("防护措施创建失败");
        }
    };
    let item = protection_measure_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(item, "防护措施创建成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:read"])),
    path = "/api/ehs/occupational-diseases/protection-measures/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn get_protection_measure(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<ProtectionMeasure> {
    let tenant_scope = match dual_scope(
        &claims,
        "ehs.occupational.get_protection_measure",
        "ehs.qa_ehs_protection_measures",
    ) {
        Ok(s) => s,
        Err(resp) => return resp,
    };
    let mut scope = match open_read_scope(&state.db, &tenant_scope).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open occupational disease scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let sql = match tenant_scope.tenant_id() {
        Some(_) => format!(
            "SELECT {PROTECTION_COLS} FROM ehs.qa_ehs_protection_measures \
             WHERE id = $1::uuid AND tenant_id = $2::uuid AND deleted_at IS NULL"
        ),
        None => format!(
            "SELECT {PROTECTION_COLS} FROM ehs.qa_ehs_protection_measures \
             WHERE id = $1::uuid AND deleted_at IS NULL"
        ),
    };
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(&id);
    if let Some(tenant) = tenant_scope.tenant_id() {
        query = query.bind(tenant.to_string());
    }
    let row = match query.fetch_optional(&mut scope).await {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("防护措施不存在"),
        Err(e) => {
            tracing::error!("Failed to get protection measure: {}", e);
            return ApiResponse::server_error("获取防护措施详情失败");
        }
    };
    ApiResponse::success(protection_measure_from_row(&row), "获取防护措施详情成功")
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["ehs:update"])),
    path = "/api/ehs/occupational-diseases/protection-measures/{id}",
    request_body = serde_json::Value,
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn update_protection_measure(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateProtectionMeasureRequest>,
) -> ApiResponse<ProtectionMeasure> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    if let Some(v) = &req.status {
        if !FACTOR_STATUSES.contains(&v.as_str()) {
            return ApiResponse::bad_request("防护措施状态不合法");
        }
    }
    let id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("防护措施 ID 不合法"),
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let related_factors = req
        .related_factors
        .as_ref()
        .map(|v| serde_json::to_value(v).unwrap_or(serde_json::Value::Null));
    let related_positions = req
        .related_positions
        .as_ref()
        .map(|v| serde_json::to_value(v).unwrap_or(serde_json::Value::Null));
    let implementation_date = req.implementation_date.as_deref().and_then(ods_date);
    let inspection_date = req.inspection_date.as_deref().and_then(ods_date);
    let sql = format!(
        r#"
        UPDATE ehs.qa_ehs_protection_measures
        SET title = COALESCE($2, title),
            measure_type = COALESCE($3, measure_type),
            description = COALESCE($4, description),
            related_factors = COALESCE($5::jsonb, related_factors),
            related_positions = COALESCE($6::jsonb, related_positions),
            implementation_date = COALESCE($7::date, implementation_date),
            status = COALESCE($8, status),
            responsible_person = COALESCE($9, responsible_person),
            effectiveness = COALESCE($10, effectiveness),
            inspection_date = COALESCE($11::date, inspection_date),
            remarks = COALESCE($12, remarks),
            updated_at = now()
        WHERE id = $1::uuid AND tenant_id = $13 AND deleted_at IS NULL
        RETURNING {PROTECTION_COLS}
        "#
    );
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(&req.title)
        .bind(&req.measure_type)
        .bind(&req.description)
        .bind(related_factors)
        .bind(related_positions)
        .bind(implementation_date)
        .bind(&req.status)
        .bind(&req.responsible_person)
        .bind(&req.effectiveness)
        .bind(inspection_date)
        .bind(&req.remarks)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("防护措施不存在"),
        Err(e) => {
            tracing::error!("Failed to update protection measure: {}", e);
            return ApiResponse::server_error("防护措施更新失败");
        }
    };
    let item = protection_measure_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(item, "防护措施更新成功")
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["ehs:delete"])),
    path = "/api/ehs/occupational-diseases/protection-measures/{id}",
    tag = "ehs",
    params(
        ("id" = String, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn delete_protection_measure(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResponse<()> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    let id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("防护措施 ID 不合法"),
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let res = sqlx::query(
        "UPDATE ehs.qa_ehs_protection_measures SET deleted_at = now(), updated_at = now() \
         WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
    )
    .bind(id)
    .bind(tenant)
    .execute(&mut scope)
    .await;
    let res = match res {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Failed to delete protection measure: {}", e);
            return ApiResponse::server_error("防护措施删除失败");
        }
    };
    if res.rows_affected() == 0 {
        return ApiResponse::not_found("防护措施不存在");
    }
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success((), "防护措施删除成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["ehs:disease:read"])),
    path = "/api/ehs/occupational-disease/statistics",
    tag = "ehs",
    responses((status = 200, description = "OK")),
)]
pub async fn get_disease_statistics(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
) -> ApiResponse<DiseaseStatistics> {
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
    let count_sql = |table: &'static str| {
        format!("SELECT COUNT(*) FROM {table} WHERE tenant_id = $1 AND deleted_at IS NULL")
    };
    let total_factors: i64 =
        sqlx::query_scalar(sqlx::AssertSqlSafe(count_sql("ehs.qa_ehs_hazard_factors")))
            .bind(tenant)
            .fetch_one(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "职业病看板计数查询失败，按 0 计");
                0
            });
    let total_detections: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(count_sql(
        "ehs.qa_ehs_detection_records",
    )))
    .bind(tenant)
    .fetch_one(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "职业病看板计数查询失败，按 0 计");
        0
    });
    let qualified_detections: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ehs.qa_ehs_detection_records \
         WHERE tenant_id = $1 AND deleted_at IS NULL AND result = 'qualified'",
    )
    .bind(tenant)
    .fetch_one(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "职业病看板计数查询失败，按 0 计");
        0
    });
    let total_cases: i64 =
        sqlx::query_scalar(sqlx::AssertSqlSafe(count_sql("ehs.qa_ehs_disease_cases")))
            .bind(tenant)
            .fetch_one(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "职业病看板计数查询失败，按 0 计");
                0
            });
    let active_cases: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ehs.qa_ehs_disease_cases \
         WHERE tenant_id = $1 AND deleted_at IS NULL AND status IN ('suspected','confirmed','chronic')",
    )
    .bind(tenant)
    .fetch_one(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "职业病看板计数查询失败，按 0 计");
        0
    });
    let by_factor_type_rows = sqlx::query(
        "SELECT factor_type AS k, COUNT(*)::int AS c FROM ehs.qa_ehs_hazard_factors \
         WHERE tenant_id = $1 AND deleted_at IS NULL GROUP BY factor_type ORDER BY c DESC LIMIT 20",
    )
    .bind(tenant)
    .fetch_all(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "职业病看板分组统计失败，按空计");
        Vec::new()
    });
    let by_department_rows = sqlx::query(
        "SELECT COALESCE(department, '未填写') AS k, COUNT(*)::int AS c \
         FROM ehs.qa_ehs_disease_cases WHERE tenant_id = $1 AND deleted_at IS NULL \
         GROUP BY department ORDER BY c DESC LIMIT 20",
    )
    .bind(tenant)
    .fetch_all(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, "职业病看板分组统计失败，按空计");
        Vec::new()
    });
    let to_values = |rows: Vec<sqlx::postgres::PgRow>| -> Vec<serde_json::Value> {
        rows.iter()
            .map(|r| {
                serde_json::json!({
                    "name": r.try_get::<Option<String>, _>("k").ok().flatten().unwrap_or_default(),
                    "count": r.try_get::<i32, _>("c").unwrap_or(0),
                })
            })
            .collect()
    };
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit read scope: {}", e);
    }
    ApiResponse::success(
        DiseaseStatistics {
            total_factors: i32::try_from(total_factors).unwrap_or(i32::MAX),
            controlled_factors: 0,
            total_detections: i32::try_from(total_detections).unwrap_or(i32::MAX),
            qualified_detections: i32::try_from(qualified_detections).unwrap_or(i32::MAX),
            total_cases: i32::try_from(total_cases).unwrap_or(i32::MAX),
            active_cases: i32::try_from(active_cases).unwrap_or(i32::MAX),
            total_trainings: 0,
            total_participants: 0,
            by_factor_type: to_values(by_factor_type_rows),
            by_department: to_values(by_department_rows),
            tenant_id: tenant,
        },
        "获取职业病防治统计成功",
    )
}

// admin-only: gate 显式标注（Perm-Gate R3）
#[utoipa::path(
    security(("BearerAuth" = ["ehs:admin"])),
    put,
    path = "/occupational-diseases/detection-records/{id}",
    tag = "ehs",
    responses((status = 200, description = "OK"))
)]
pub async fn update_detection_record(
    State(state): State<crate::shared::AppState>,
    Extension(claims): Extension<Claims>,
    _headers: HeaderMap,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(req): Json<UpdateDetectionRecordRequest>,
) -> ApiResponse<DetectionRecord> {
    let tenant = match crate::shared::permission::require_tenant(&claims) {
        Ok(t) => t,
        Err(resp) => return resp,
    };
    if let Some(v) = &req.result {
        if !DETECTION_RESULTS.contains(&v.as_str()) {
            return ApiResponse::bad_request("检测结论不合法");
        }
    }
    let id = match Uuid::parse_str(&id) {
        Ok(v) => v,
        Err(_) => return ApiResponse::bad_request("检测记录 ID 不合法"),
    };
    let mut scope = match state.db.scope_for_tenant(tenant).await {
        // scope-exempt: no-request-txn
        Ok(s) => s,
        Err(e) => {
            tracing::error!("Failed to open tenant scope: {}", e);
            return ApiResponse::server_error("数据库事务不可用");
        }
    };
    let detect_date = req.detect_date.as_deref().and_then(ods_date);
    let sql = format!(
        r#"
        UPDATE ehs.qa_ehs_detection_records
        SET factor_id = COALESCE($2::uuid, factor_id),
            factor_name = COALESCE($3, factor_name),
            factor_type = COALESCE($4, factor_type),
            detect_point = COALESCE($5, detect_point),
            detect_date = COALESCE($6::date, detect_date),
            detect_agency = COALESCE($7, detect_agency),
            detect_method = COALESCE($8, detect_method),
            concentration = COALESCE($9, concentration),
            unit = COALESCE($10, unit),
            standard_value = COALESCE($11, standard_value),
            result = COALESCE($12, result),
            detector = COALESCE($13, detector),
            status = COALESCE($14, status),
            remarks = COALESCE($15, remarks),
            updated_at = now()
        WHERE id = $1::uuid AND tenant_id = $16 AND deleted_at IS NULL
        RETURNING {DETECTION_COLS}
        "#
    );
    // 关联危害因素变更时，名称与类型以危害因素档案为准
    let mut factor_name = req.factor_name.clone();
    let mut factor_type = req.factor_type.clone();
    let factor_id = match req
        .factor_id
        .as_deref()
        .filter(|v| !v.trim().is_empty())
        .map(Uuid::parse_str)
    {
        None => None,
        Some(Ok(v)) => {
            let factor: Option<(String, String)> = match sqlx::query_as(
                "SELECT name, factor_type FROM ehs.qa_ehs_hazard_factors \
                 WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
            )
            .bind(v)
            .bind(tenant)
            .fetch_optional(&mut scope)
            .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::error!(error = %e, "关联危害因素名称查询失败");
                    return ApiResponse::server_error("关联危害因素校验失败，请重试");
                }
            };
            match factor {
                Some((name, ftype)) => {
                    factor_name = Some(name);
                    factor_type = Some(ftype);
                    Some(v)
                }
                None => return ApiResponse::bad_request("关联的危害因素不存在"),
            }
        }
        Some(Err(_)) => return ApiResponse::bad_request("危害因素 ID 不合法"),
    };
    // 记录已关联危害因素时，名称与类型以档案为准，忽略客户端手写值
    if factor_id.is_none() && (factor_name.is_some() || factor_type.is_some()) {
        let existing: Option<Option<Uuid>> = match sqlx::query_scalar(
            "SELECT factor_id FROM ehs.qa_ehs_detection_records \
             WHERE id = $1::uuid AND tenant_id = $2 AND deleted_at IS NULL",
        )
        .bind(id)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
        {
            Ok(v) => v,
            Err(e) => {
                tracing::error!(error = %e, "记录已关联危害因素查询失败");
                return ApiResponse::server_error("记录关联危害因素校验失败，请重试");
            }
        };
        if existing.flatten().is_some() {
            factor_name = None;
            factor_type = None;
        }
    }
    let row = match sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(factor_id)
        .bind(&factor_name)
        .bind(&factor_type)
        .bind(&req.detect_point)
        .bind(detect_date)
        .bind(&req.detect_agency)
        .bind(&req.detect_method)
        .bind(&req.concentration)
        .bind(&req.unit)
        .bind(&req.standard_value)
        .bind(&req.result)
        .bind(&req.detector)
        .bind(&req.status)
        .bind(&req.remarks)
        .bind(tenant)
        .fetch_optional(&mut scope)
        .await
    {
        Ok(Some(r)) => r,
        Ok(None) => return ApiResponse::not_found("检测记录不存在"),
        Err(e) => {
            tracing::error!("Failed to update detection record: {}", e);
            return ApiResponse::server_error("检测记录更新失败");
        }
    };
    let record = detection_record_from_row(&row);
    if let Err(e) = scope.commit().await {
        tracing::error!("Failed to commit tenant write: {}", e);
        return ApiResponse::server_error("提交事务失败");
    }
    ApiResponse::success(record, "检测记录更新成功")
}

/// qa_ehs_disease_cases 行 → DiseaseCase（表列名 → 前端字段名）
fn disease_case_from_row(r: &sqlx::postgres::PgRow) -> DiseaseCase {
    let tenant_id: String = r
        .try_get::<Option<String>, _>("tenant_id")
        .ok()
        .flatten()
        .unwrap_or_default();
    let attachments: Option<serde_json::Value> = r.try_get("attachments").ok().flatten();
    let attachments = attachments.and_then(|v| {
        v.as_array().map(|arr| {
            arr.iter()
                .filter_map(|e| e.as_str().map(|x| x.to_string()))
                .collect::<Vec<String>>()
        })
    });
    DiseaseCase {
        id: r.try_get("id").unwrap_or_default(),
        case_no: r.try_get("case_no").unwrap_or_default(),
        employee_id: r.try_get("employee_id").unwrap_or_default(),
        employee_name: r.try_get("employee_name").unwrap_or_default(),
        gender: r.try_get("gender").ok().flatten(),
        age: r.try_get("age").ok().flatten(),
        department: r.try_get("department").ok().flatten(),
        position: r.try_get("position").ok().flatten(),
        disease_type: r.try_get("disease_type").unwrap_or_default(),
        disease_name: r.try_get("disease_name").unwrap_or_default(),
        hazard_factor: r.try_get("hazard_factor").ok().flatten(),
        diagnosis_date: r.try_get("diagnosis_date").ok().flatten(),
        diagnosis_hospital: r.try_get("diagnosis_hospital").ok().flatten(),
        diagnosis_basis: r.try_get("diagnosis_basis").ok().flatten(),
        work_related: r.try_get("work_related").unwrap_or(false),
        severity: r.try_get("severity").ok().flatten(),
        status: r
            .try_get("status")
            .unwrap_or_else(|_| "suspected".to_string()),
        treatment: r.try_get("treatment").ok().flatten(),
        compensation: r.try_get("compensation").ok().flatten(),
        attachments,
        reported_at: r.try_get("reported_at").ok().flatten(),
        created_at: r.try_get::<DateTime<Utc>, _>("created_at").ok(),
        updated_at: r.try_get::<DateTime<Utc>, _>("updated_at").ok(),
        tenant_id: Uuid::parse_str(&tenant_id).unwrap_or_default(),
    }
}
// @@HELPERS@@

// ===== 职业病防治（危害因素 / 检测记录 / 防护措施）公共定义 =====

const FACTOR_COLS: &str = "id::text AS id, factor_no, name, factor_type, category, description, \
     hazard_level, exposure_limit, unit, sources, affected_positions, affected_count, status, \
     remarks, created_at, updated_at";

const DETECTION_COLS: &str =
    "id::text AS id, record_no, factor_id::text AS factor_id, factor_name, \
     factor_type, detect_point, detect_date::text AS detect_date, detect_agency, detect_method, \
     concentration, unit, standard_value, result, detector, status, remarks, attachments, \
     created_at, updated_at";

const PROTECTION_COLS: &str = "id::text AS id, measure_no, title, measure_type, description, \
     related_factors, related_positions, implementation_date::text AS implementation_date, status, \
     responsible_person, effectiveness, inspection_date::text AS inspection_date, remarks, \
     created_at, updated_at";

const FACTOR_STATUSES: &[&str] = &["active", "inactive", "archived"];
const DETECTION_RESULTS: &[&str] = &["qualified", "unqualified"];

#[derive(Debug, Deserialize)]
pub struct FactorQuery {
    pub keyword: Option<String>,
    pub factor_type: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DetectionQuery {
    pub keyword: Option<String>,
    pub factor_id: Option<String>,
    pub result: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ProtectionQuery {
    pub keyword: Option<String>,
    pub measure_type: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateDetectionRecordRequest {
    pub factor_id: Option<String>,
    pub factor_name: Option<String>,
    pub factor_type: Option<String>,
    pub detect_point: Option<String>,
    pub detect_date: Option<String>,
    pub detect_agency: Option<String>,
    pub detect_method: Option<String>,
    pub concentration: Option<String>,
    pub unit: Option<String>,
    pub standard_value: Option<String>,
    pub result: Option<String>,
    pub detector: Option<String>,
    pub status: Option<String>,
    pub remarks: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateProtectionMeasureRequest {
    pub title: Option<String>,
    pub measure_type: Option<String>,
    pub description: Option<String>,
    pub related_factors: Option<Vec<String>>,
    pub related_positions: Option<Vec<String>>,
    pub implementation_date: Option<String>,
    pub status: Option<String>,
    pub responsible_person: Option<String>,
    pub effectiveness: Option<String>,
    pub inspection_date: Option<String>,
    pub remarks: Option<String>,
}

fn ods_default_result() -> String {
    "qualified".to_string()
}

fn ods_today() -> String {
    (Utc::now() + chrono::Duration::hours(8))
        .format("%Y%m%d")
        .to_string()
}

/// 生成 `<前缀>-<日期>-<当天序号>`，序号取当天最大已有号 +1，避免与历史数据撞号。
async fn ods_next_serial(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    table: &str,
    column: &str,
    prefix: &str,
    tenant: Uuid,
) -> Option<String> {
    let like = format!("{}-{}-%", prefix, ods_today());
    let sql = format!(
        "SELECT COALESCE(MAX(NULLIF(regexp_replace({column}, '^.*-', ''), '')::int), 0) \
         FROM {table} WHERE tenant_id = $1 AND {column} LIKE $2"
    );
    match sqlx::query_scalar::<_, i32>(sqlx::AssertSqlSafe(sql))
        .bind(tenant)
        .bind(&like)
        .fetch_one(&mut *scope)
        .await
    {
        Ok(max) => Some(format!("{}-{}-{:03}", prefix, ods_today(), max + 1)),
        Err(e) => {
            tracing::error!(error = %e, table = %table, column = %column, "职业病流水号查询失败，拒绝生成单号");
            None
        }
    }
}

/// 日期字符串归一化：空串与非法值返回 None，`2026-01-02T00:00:00` 截成 `2026-01-02`。
fn ods_date(v: &str) -> Option<String> {
    let v = v.trim();
    if v.is_empty() {
        return None;
    }
    let d = v.split('T').next().unwrap_or(v);
    if d.len() < 10 {
        return None;
    }
    Some(d.chars().take(10).collect())
}

fn json_to_strings(v: Option<serde_json::Value>) -> Option<Vec<String>> {
    v.and_then(|v| {
        v.as_array().map(|arr| {
            arr.iter()
                .filter_map(|e| e.as_str().map(|s| s.to_string()))
                .collect::<Vec<String>>()
        })
    })
}

fn hazard_factor_from_row(r: &sqlx::postgres::PgRow) -> HazardFactor {
    HazardFactor {
        id: r.try_get("id").unwrap_or_default(),
        factor_no: r
            .try_get::<Option<String>, _>("factor_no")
            .ok()
            .flatten()
            .unwrap_or_default(),
        name: r.try_get("name").unwrap_or_default(),
        factor_type: r
            .try_get::<Option<String>, _>("factor_type")
            .ok()
            .flatten()
            .unwrap_or_default(),
        category: r.try_get("category").ok().flatten(),
        description: r.try_get("description").ok().flatten(),
        hazard_level: r.try_get("hazard_level").ok().flatten(),
        exposure_limit: r.try_get("exposure_limit").ok().flatten(),
        unit: r.try_get("unit").ok().flatten(),
        sources: json_to_strings(r.try_get("sources").ok().flatten()),
        affected_positions: json_to_strings(r.try_get("affected_positions").ok().flatten()),
        affected_count: r.try_get("affected_count").ok().flatten(),
        status: r
            .try_get::<Option<String>, _>("status")
            .ok()
            .flatten()
            .unwrap_or_else(|| "active".to_string()),
        remarks: r.try_get("remarks").ok().flatten(),
        created_at: r.try_get("created_at").ok().flatten(),
        updated_at: r.try_get("updated_at").ok().flatten(),
        tenant_id: Uuid::nil(),
    }
}

fn detection_record_from_row(r: &sqlx::postgres::PgRow) -> DetectionRecord {
    DetectionRecord {
        id: r.try_get("id").unwrap_or_default(),
        record_no: r.try_get("record_no").unwrap_or_default(),
        factor_id: r.try_get("factor_id").ok().flatten(),
        factor_name: r.try_get("factor_name").unwrap_or_default(),
        factor_type: r
            .try_get::<Option<String>, _>("factor_type")
            .ok()
            .flatten()
            .unwrap_or_default(),
        detect_point: r.try_get("detect_point").unwrap_or_default(),
        detect_date: r.try_get("detect_date").ok().flatten(),
        detect_agency: r.try_get("detect_agency").ok().flatten(),
        detect_method: r.try_get("detect_method").ok().flatten(),
        concentration: r.try_get("concentration").ok().flatten(),
        unit: r.try_get("unit").ok().flatten(),
        standard_value: r.try_get("standard_value").ok().flatten(),
        result: r
            .try_get::<Option<String>, _>("result")
            .ok()
            .flatten()
            .unwrap_or_else(|| "qualified".to_string()),
        detector: r.try_get("detector").ok().flatten(),
        status: r
            .try_get::<Option<String>, _>("status")
            .ok()
            .flatten()
            .unwrap_or_else(|| "completed".to_string()),
        remarks: r.try_get("remarks").ok().flatten(),
        attachments: json_to_strings(r.try_get("attachments").ok().flatten()),
        created_at: r.try_get("created_at").ok().flatten(),
        updated_at: r.try_get("updated_at").ok().flatten(),
        tenant_id: Uuid::nil(),
    }
}

fn protection_measure_from_row(r: &sqlx::postgres::PgRow) -> ProtectionMeasure {
    ProtectionMeasure {
        id: r.try_get("id").unwrap_or_default(),
        measure_no: r.try_get("measure_no").unwrap_or_default(),
        title: r.try_get("title").unwrap_or_default(),
        measure_type: r.try_get("measure_type").unwrap_or_default(),
        description: r.try_get("description").ok().flatten(),
        related_factors: json_to_strings(r.try_get("related_factors").ok().flatten()),
        related_positions: json_to_strings(r.try_get("related_positions").ok().flatten()),
        implementation_date: r.try_get("implementation_date").ok().flatten(),
        status: r
            .try_get::<Option<String>, _>("status")
            .ok()
            .flatten()
            .unwrap_or_else(|| "active".to_string()),
        responsible_person: r.try_get("responsible_person").ok().flatten(),
        effectiveness: r.try_get("effectiveness").ok().flatten(),
        inspection_date: r.try_get("inspection_date").ok().flatten(),
        remarks: r.try_get("remarks").ok().flatten(),
        created_at: r.try_get("created_at").ok().flatten(),
        updated_at: r.try_get("updated_at").ok().flatten(),
        tenant_id: Uuid::nil(),
    }
}
