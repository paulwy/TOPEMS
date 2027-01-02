//! 公共主数据域（P2-11）：物料目录 / UOM / 样品 —— master-data 承接
//! 租户模式与 dict 模块一致：写操作按 current_setting('app.tenant_id') 落库。

use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    Extension, Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::middleware::try_tenant_id_from_claims;
use topems_shared_auth::middleware::BindTenantScope;
use topems_shared_core::locale::Locale;
use topems_shared_core::response::{api_success, ApiResponse};
use topems_shared_core::TopemsError;
use topems_shared_event::event::MasterDataAction;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::shared::{tenant_read_scope, tenant_write_scope, AppState};

/// 判定 SQLSTATE 是否为唯一约束冲突（23505）；抽成纯函数便于离线单测。
fn is_unique_violation_code(code: Option<&str>) -> bool {
    code == Some("23505")
}

/// 判断数据库错误是否为唯一约束冲突（SQLSTATE 23505）。
///
/// 主数据编码在 `(tenant_id, <code>)` 上有唯一约束；当前为全量约束（无
/// `deleted_at IS NULL` 谓词），软删行仍占用编码，因此重复创建、或删除后以同编码重建
/// 都会触发 23505。该冲突应映射为 409 业务冲突，而不是落到通用 500。
fn is_unique_violation(error: &sqlx::Error) -> bool {
    let db_code = error.as_database_error().and_then(|db| db.code());
    let code = db_code.as_deref();
    is_unique_violation_code(code)
}

fn material_columns(locale: &str) -> String {
    format!(
        "id::text, material_code, CASE WHEN '{}' = 'en' THEN COALESCE(name_en, material_name) ELSE material_name END AS material_name, material_type, specification, unit, uom_id::text, status, description, created_at, updated_at",
        locale
    )
}

fn uom_columns(locale: &str) -> String {
    format!(
        "id::text, uom_code, CASE WHEN '{}' = 'en' THEN COALESCE(name_en, uom_name) ELSE uom_name END AS uom_name, uom_type, category, status, description, created_at, updated_at",
        locale
    )
}

fn sample_columns(locale: &str) -> String {
    format!(
        "id::text, sample_code, CASE WHEN '{}' = 'en' THEN COALESCE(name_en, sample_name) ELSE sample_name END AS sample_name, sample_type, source, status, description, created_at, updated_at",
        locale
    )
}

// ==================== 物料目录 ====================

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Material {
    pub id: String,
    pub material_code: String,
    pub material_name: String,
    pub material_type: Option<String>,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub uom_id: Option<String>,
    pub status: Option<String>,
    pub description: Option<String>,
    #[serde(deserialize_with = "topems_shared_db::datetime_text::option::deserialize")]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(deserialize_with = "topems_shared_db::datetime_text::option::deserialize")]
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct MaterialQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub material_type: Option<String>,
    pub status: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateMaterialRequest {
    pub material_code: String,
    pub material_name: String,
    pub name_en: Option<String>,
    pub material_type: Option<String>,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub uom_id: Option<Uuid>,
    pub status: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateMaterialRequest {
    pub material_name: Option<String>,
    pub name_en: Option<String>,
    pub material_type: Option<String>,
    pub specification: Option<String>,
    pub unit: Option<String>,
    pub uom_id: Option<Uuid>,
    pub status: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MaterialListResponse {
    pub items: Vec<Material>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/master-data/materials",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn list_materials(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Query(query): Query<MaterialQuery>,
) -> ApiResponse<MaterialListResponse> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    let locale = Locale::from_headers(&headers).as_sql();

    // B 类读路径：普通用户必须有租户；服务令牌/超管走显式系统通道（落日志 + 计数）。
    let scope = match tenant_read_scope(
        &claims,
        "master-data.materials.list",
        "master_data.materials",
    ) {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let total: i64 = match sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        r#"SELECT COUNT(*) FROM master_data.materials
           WHERE deleted_at IS NULL
             AND ($1::text IS NULL OR material_type = $1)
             AND ($2::text IS NULL OR status = $2)
             AND ($3::text IS NULL OR material_code ILIKE '%' || $3 || '%' OR material_name ILIKE '%' || $3 || '%')
             AND {}"#,
        scope.sql_predicate("tenant_id", "$4")
    )))
    .bind(query.material_type.clone())
    .bind(query.status.clone())
    .bind(query.search.clone())
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询物料总数失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "查询物料总数失败".to_string(),
            ));
        }
    };

    let sql = format!(
        r#"SELECT {} FROM master_data.materials
           WHERE deleted_at IS NULL
             AND ($1::text IS NULL OR material_type = $1)
             AND ($2::text IS NULL OR status = $2)
             AND ($3::text IS NULL OR material_code ILIKE '%' || $3 || '%' OR material_name ILIKE '%' || $3 || '%')
             AND {}
           ORDER BY created_at DESC
           LIMIT $4 OFFSET $5"#,
        material_columns(&locale),
        scope.sql_predicate("tenant_id", "$6")
    );

    let items: Vec<Material> = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(query.material_type)
        .bind(query.status)
        .bind(query.search)
        .bind(page_size)
        .bind(offset)
        .bind_tenant_scope(&scope)
        .fetch_all(&mut db_scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询物料列表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询物料列表失败".to_string()));
        }
    };

    api_success(MaterialListResponse {
        items,
        total,
        page,
        page_size,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/master-data/materials/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn get_material(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Material> {
    let locale = Locale::from_headers(&headers).as_sql();

    // B 类读路径：普通用户必须有租户；服务令牌/超管走显式系统通道（落日志 + 计数）。
    let scope = match tenant_read_scope(
        &claims,
        "master-data.materials.get",
        "master_data.materials",
    ) {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let sql = format!(
        r#"SELECT {} FROM master_data.materials WHERE deleted_at IS NULL AND id = $1 AND {}"#,
        material_columns(&locale),
        scope.sql_predicate("tenant_id", "$2")
    );
    let row: Option<Material> = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind_tenant_scope(&scope)
        .fetch_optional(&mut db_scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询物料详情失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询物料详情失败".to_string()));
        }
    };
    match row {
        Some(m) => api_success(m),
        None => ApiResponse::from(TopemsError::NotFound("物料不存在".to_string())),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:write"])),
    request_body = CreateMaterialRequest,
    path = "/api/master-data/master-data/materials",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn create_material(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateMaterialRequest>,
) -> ApiResponse<Material> {
    let status = req.status.unwrap_or_else(|| "active".to_string());

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let row: Option<Material> = match sqlx::query_as(
        r#"INSERT INTO master_data.materials
            (material_code, material_name, name_en, material_type, specification, unit, uom_id, status, description, tenant_id, created_by)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, COALESCE($10, '00000000-0000-0000-0000-000000000000'::uuid), $11)
           RETURNING id::text, material_code, material_name, material_type, specification, unit, uom_id::text, status, description, created_at, updated_at"#,
    )
    .bind(&req.material_code)
    .bind(&req.material_name)
    .bind(&req.name_en)
    .bind(&req.material_type)
    .bind(&req.specification)
    .bind(&req.unit)
    .bind(req.uom_id)
    .bind(&status)
    .bind(&req.description)
    .bind(claims.tenant_id.as_deref().and_then(|s| s.parse::<Uuid>().ok()))
    .bind(claims.sub.parse::<Uuid>().ok())
    .fetch_optional(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) if is_unique_violation(&e) => {
            tracing::warn!("创建物料编码唯一冲突: {}", e);
            return ApiResponse::conflict("物料编码已存在（含已删除记录），请更换编码后重试");
        }
        Err(e) => {
            tracing::error!("创建物料失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "创建物料失败".to_string(),
            ));
        }
    };

    match row {
        Some(m) => {
            let tenant = claims
                .tenant_id
                .as_deref()
                .and_then(|v| Uuid::parse_str(v).ok());
            crate::modules::mdm_event_publish::defer_material_event(
                MasterDataAction::Created,
                &m.id,
                &m.material_code,
                &m.material_name,
                m.status.as_deref().unwrap_or("active"),
                tenant,
                vec!["material_code".to_string(), "material_name".to_string()],
            );
            api_success(m)
        }
        None => ApiResponse::from(TopemsError::Internal("创建物料失败".to_string())),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["master-data:write"])),
    path = "/api/master-data/master-data/materials/{id}",
    request_body = UpdateMaterialRequest,
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn update_material(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateMaterialRequest>,
) -> ApiResponse<Material> {
    // D 类写路径：只允许租户通道，缺租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let row: Option<Material> = match sqlx::query_as(
        r#"UPDATE master_data.materials SET
             material_name = COALESCE($2, material_name),
             name_en = COALESCE($3, name_en),
             material_type = COALESCE($4, material_type),
             specification = COALESCE($5, specification),
             unit = COALESCE($6, unit),
             uom_id = COALESCE($7, uom_id),
             status = COALESCE($8, status),
             description = COALESCE($9, description),
             updated_at = NOW()
           WHERE id = $1 AND deleted_at IS NULL
             AND tenant_id = $10::uuid
           RETURNING id::text, material_code, material_name, material_type, specification, unit, uom_id::text, status, description, created_at, updated_at"#,
    )
    .bind(id)
    .bind(&req.material_name)
    .bind(&req.name_en)
    .bind(&req.material_type)
    .bind(&req.specification)
    .bind(&req.unit)
    .bind(req.uom_id)
    .bind(&req.status)
    .bind(&req.description)
    .bind_tenant_scope(&scope)
    .fetch_optional(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("更新物料失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "更新物料失败".to_string(),
            ));
        }
    };

    match row {
        Some(m) => {
            let tenant = claims
                .tenant_id
                .as_deref()
                .and_then(|v| Uuid::parse_str(v).ok());
            crate::modules::mdm_event_publish::defer_material_event(
                MasterDataAction::Updated,
                &m.id,
                &m.material_code,
                &m.material_name,
                m.status.as_deref().unwrap_or("active"),
                tenant,
                Vec::new(),
            );
            api_success(m)
        }
        None => ApiResponse::from(TopemsError::NotFound("物料不存在".to_string())),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["master-data:write"])),
    path = "/api/master-data/master-data/materials/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn delete_material(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    // D 类写路径：只允许租户通道，缺租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    // RETURNING 拿到 code/name：删除后仍要发一条 Deleted 事件，下游据此把本地引用置 deleted
    match sqlx::query_as::<_, (String, String)>(
        r#"UPDATE master_data.materials
           SET deleted_at = NOW(), updated_at = NOW()
           WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid
           RETURNING material_code, material_name"#,
    )
    .bind(id)
    .bind_tenant_scope(&scope)
    .fetch_optional(&mut db_scope)
    .await
    {
        Ok(Some((code, name))) => {
            let tenant = claims
                .tenant_id
                .as_deref()
                .and_then(|v| Uuid::parse_str(v).ok());
            crate::modules::mdm_event_publish::defer_material_event(
                MasterDataAction::Deleted,
                &id.to_string(),
                &code,
                &name,
                "deleted",
                tenant,
                Vec::new(),
            );
            api_success("删除成功".to_string())
        }
        Ok(None) => ApiResponse::from(TopemsError::NotFound("物料不存在".to_string())),
        Err(e) => {
            tracing::error!("删除物料失败: {}", e);
            ApiResponse::from(TopemsError::Internal("删除物料失败".to_string()))
        }
    }
}

// ==================== 计量单位（UOM） ====================

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Uom {
    pub id: String,
    pub uom_code: String,
    pub uom_name: String,
    pub uom_type: Option<String>,
    pub category: Option<String>,
    pub status: Option<String>,
    pub description: Option<String>,
    #[serde(deserialize_with = "topems_shared_db::datetime_text::option::deserialize")]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(deserialize_with = "topems_shared_db::datetime_text::option::deserialize")]
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct UomQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub uom_type: Option<String>,
    pub status: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateUomRequest {
    pub uom_code: String,
    pub uom_name: String,
    pub name_en: Option<String>,
    pub uom_type: Option<String>,
    pub category: Option<String>,
    pub status: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateUomRequest {
    pub uom_name: Option<String>,
    pub name_en: Option<String>,
    pub uom_type: Option<String>,
    pub category: Option<String>,
    pub status: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UomListResponse {
    pub items: Vec<Uom>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:master_data:read"])),
    path = "/api/master-data/uoms",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn list_uoms(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Query(query): Query<UomQuery>,
) -> ApiResponse<UomListResponse> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    let locale = Locale::from_headers(&headers).as_sql();

    // B 类读路径：普通用户必须有租户；服务令牌/超管走显式系统通道（落日志 + 计数）。
    let scope = match tenant_read_scope(&claims, "master-data.uoms.list", "master_data.uoms") {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let total: i64 = match sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        r#"SELECT COUNT(*) FROM master_data.uoms
           WHERE deleted_at IS NULL
             AND ($1::text IS NULL OR uom_type = $1)
             AND ($2::text IS NULL OR status = $2)
             AND ($3::text IS NULL OR uom_code ILIKE '%' || $3 || '%' OR uom_name ILIKE '%' || $3 || '%')
             AND {}"#,
        scope.sql_predicate("tenant_id", "$4")
    )))
    .bind(query.uom_type.clone())
    .bind(query.status.clone())
    .bind(query.search.clone())
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询计量单位总数失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "查询计量单位总数失败".to_string(),
            ));
        }
    };

    let sql = format!(
        r#"SELECT {} FROM master_data.uoms
           WHERE deleted_at IS NULL
             AND ($1::text IS NULL OR uom_type = $1)
             AND ($2::text IS NULL OR status = $2)
             AND ($3::text IS NULL OR uom_code ILIKE '%' || $3 || '%' OR uom_name ILIKE '%' || $3 || '%')
             AND {}
           ORDER BY created_at DESC
           LIMIT $4 OFFSET $5"#,
        uom_columns(&locale),
        scope.sql_predicate("tenant_id", "$6")
    );

    let items: Vec<Uom> = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(query.uom_type)
        .bind(query.status)
        .bind(query.search)
        .bind(page_size)
        .bind(offset)
        .bind_tenant_scope(&scope)
        .fetch_all(&mut db_scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询计量单位列表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询计量单位列表失败".to_string()));
        }
    };

    api_success(UomListResponse {
        items,
        total,
        page,
        page_size,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:master_data:read"])),
    path = "/api/master-data/uoms/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn get_uom(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Uom> {
    let locale = Locale::from_headers(&headers).as_sql();

    // B 类读路径：普通用户必须有租户；服务令牌/超管走显式系统通道（落日志 + 计数）。
    let scope = match tenant_read_scope(&claims, "master-data.uoms.get", "master_data.uoms") {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let sql = format!(
        r#"SELECT {} FROM master_data.uoms WHERE deleted_at IS NULL AND id = $1 AND {}"#,
        uom_columns(&locale),
        scope.sql_predicate("tenant_id", "$2")
    );
    let row: Option<Uom> = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind_tenant_scope(&scope)
        .fetch_optional(&mut db_scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询计量单位详情失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询计量单位详情失败".to_string()));
        }
    };
    match row {
        Some(m) => api_success(m),
        None => ApiResponse::from(TopemsError::NotFound("计量单位不存在".to_string())),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:master_data:write"])),
    request_body = CreateUomRequest,
    path = "/api/master-data/uoms",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn create_uom(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateUomRequest>,
) -> ApiResponse<Uom> {
    let status = req.status.unwrap_or_else(|| "active".to_string());
    // 写入必须绑定真实租户：取不到即 400，禁止静默落全零 UUID 共享行。
    let tenant_id = match try_tenant_id_from_claims(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let row: Option<Uom> = match sqlx::query_as(
        r#"INSERT INTO master_data.uoms
            (uom_code, uom_name, name_en, uom_type, category, status, description, tenant_id, created_by)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, '00000000-0000-0000-0000-000000000000')
           RETURNING id::text, uom_code, uom_name, uom_type, category, status, description, created_at, updated_at"#,
    )
    .bind(&req.uom_code)
    .bind(&req.uom_name)
    .bind(&req.name_en)
    .bind(&req.uom_type)
    .bind(&req.category)
    .bind(&status)
    .bind(&req.description)
    .bind(tenant_id)
    .fetch_optional(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) if is_unique_violation(&e) => {
            tracing::warn!("创建计量单位编码唯一冲突: {}", e);
            return ApiResponse::conflict("计量单位编码已存在（含已删除记录），请更换编码后重试");
        }
        Err(e) => {
            tracing::error!("创建计量单位失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "创建计量单位失败".to_string(),
            ));
        }
    };

    match row {
        Some(m) => api_success(m),
        None => ApiResponse::from(TopemsError::Internal("创建计量单位失败".to_string())),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["master-data:master_data:write"])),
    request_body = UpdateUomRequest,
    path = "/api/master-data/uoms/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn update_uom(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateUomRequest>,
) -> ApiResponse<Uom> {
    // D 类写路径：只允许租户通道，缺租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let row: Option<Uom> = match sqlx::query_as(
        r#"UPDATE master_data.uoms SET
             uom_name = COALESCE($2, uom_name),
             name_en = COALESCE($3, name_en),
             uom_type = COALESCE($4, uom_type),
             category = COALESCE($5, category),
             status = COALESCE($6, status),
             description = COALESCE($7, description),
             updated_at = NOW()
           WHERE id = $1 AND deleted_at IS NULL
             AND tenant_id = $8::uuid
           RETURNING id::text, uom_code, uom_name, uom_type, category, status, description, created_at, updated_at"#,
    )
    .bind(id)
    .bind(&req.uom_name)
    .bind(&req.name_en)
    .bind(&req.uom_type)
    .bind(&req.category)
    .bind(&req.status)
    .bind(&req.description)
    .bind_tenant_scope(&scope)
    .fetch_optional(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("更新计量单位失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "更新计量单位失败".to_string(),
            ));
        }
    };

    match row {
        Some(m) => api_success(m),
        None => ApiResponse::from(TopemsError::NotFound("计量单位不存在".to_string())),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["master-data:master_data:write"])),
    path = "/api/master-data/uoms/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn delete_uom(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    // D 类写路径：只允许租户通道，缺租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    match sqlx::query(
        "UPDATE master_data.uoms SET deleted_at = NOW(), updated_at = NOW() WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid",
    )
    .bind(id)
    .bind_tenant_scope(&scope)
    .execute(&mut db_scope)
    .await
    {
        Ok(r) => {
            if r.rows_affected() == 0 {
                ApiResponse::from(TopemsError::NotFound(
                    "计量单位不存在".to_string(),
                ))
            } else {
                api_success("删除成功".to_string())
            }
        }
        Err(e) => {
            tracing::error!("删除计量单位失败: {}", e);
            ApiResponse::from(TopemsError::Internal(
                "删除计量单位失败".to_string(),
            ))
        }
    }
}

// ==================== 样品主数据 ====================

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Sample {
    pub id: String,
    pub sample_code: String,
    pub sample_name: String,
    pub sample_type: Option<String>,
    pub source: Option<String>,
    pub status: Option<String>,
    pub description: Option<String>,
    #[serde(deserialize_with = "topems_shared_db::datetime_text::option::deserialize")]
    pub created_at: Option<DateTime<Utc>>,
    #[serde(deserialize_with = "topems_shared_db::datetime_text::option::deserialize")]
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
pub struct SampleQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub sample_type: Option<String>,
    pub status: Option<String>,
    pub search: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateSampleRequest {
    pub sample_code: String,
    pub sample_name: String,
    pub name_en: Option<String>,
    pub sample_type: Option<String>,
    pub source: Option<String>,
    pub status: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSampleRequest {
    pub sample_name: Option<String>,
    pub name_en: Option<String>,
    pub sample_type: Option<String>,
    pub source: Option<String>,
    pub status: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SampleListResponse {
    pub items: Vec<Sample>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:read"])),
    path = "/api/master-data/master-data/samples",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn list_samples(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Query(query): Query<SampleQuery>,
) -> ApiResponse<SampleListResponse> {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).min(100);
    let offset = (page - 1) * page_size;
    let locale = Locale::from_headers(&headers).as_sql();

    // B 类读路径：普通用户必须有租户；服务令牌/超管走显式系统通道（落日志 + 计数）。
    let scope = match tenant_read_scope(&claims, "master-data.samples.list", "master_data.samples")
    {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let total: i64 = match sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        r#"SELECT COUNT(*) FROM master_data.samples
           WHERE deleted_at IS NULL
             AND ($1::text IS NULL OR sample_type = $1)
             AND ($2::text IS NULL OR status = $2)
             AND ($3::text IS NULL OR sample_code ILIKE '%' || $3 || '%' OR sample_name ILIKE '%' || $3 || '%')
             AND {}"#,
        scope.sql_predicate("tenant_id", "$4")
    )))
    .bind(query.sample_type.clone())
    .bind(query.status.clone())
    .bind(query.search.clone())
    .bind_tenant_scope(&scope)
    .fetch_one(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询样品总数失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "查询样品总数失败".to_string(),
            ));
        }
    };

    let sql = format!(
        r#"SELECT {} FROM master_data.samples
           WHERE deleted_at IS NULL
             AND ($1::text IS NULL OR sample_type = $1)
             AND ($2::text IS NULL OR status = $2)
             AND ($3::text IS NULL OR sample_code ILIKE '%' || $3 || '%' OR sample_name ILIKE '%' || $3 || '%')
             AND {}
           ORDER BY created_at DESC
           LIMIT $4 OFFSET $5"#,
        sample_columns(&locale),
        scope.sql_predicate("tenant_id", "$6")
    );

    let items: Vec<Sample> = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(query.sample_type)
        .bind(query.status)
        .bind(query.search)
        .bind(page_size)
        .bind(offset)
        .bind_tenant_scope(&scope)
        .fetch_all(&mut db_scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询样品列表失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询样品列表失败".to_string()));
        }
    };

    api_success(SampleListResponse {
        items,
        total,
        page,
        page_size,
    })
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:master_data:read"])),
    path = "/api/master-data/master-data/samples/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn get_sample(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Sample> {
    let locale = Locale::from_headers(&headers).as_sql();

    // B 类读路径：普通用户必须有租户；服务令牌/超管走显式系统通道（落日志 + 计数）。
    let scope = match tenant_read_scope(&claims, "master-data.samples.get", "master_data.samples") {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let sql = format!(
        r#"SELECT {} FROM master_data.samples WHERE deleted_at IS NULL AND id = $1 AND {}"#,
        sample_columns(&locale),
        scope.sql_predicate("tenant_id", "$2")
    );
    let row: Option<Sample> = match sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind_tenant_scope(&scope)
        .fetch_optional(&mut db_scope)
        .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("查询样品详情失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("查询样品详情失败".to_string()));
        }
    };
    match row {
        Some(m) => api_success(m),
        None => ApiResponse::from(TopemsError::NotFound("样品不存在".to_string())),
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:write"])),
    request_body = CreateSampleRequest,
    path = "/api/master-data/master-data/samples",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn create_sample(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateSampleRequest>,
) -> ApiResponse<Sample> {
    let status = req.status.unwrap_or_else(|| "active".to_string());
    // 写入必须绑定真实租户：取不到即 400，禁止静默落全零 UUID 共享行。
    let tenant_id = match try_tenant_id_from_claims(&claims) {
        Ok(t) => t,
        Err((code, msg)) => return ApiResponse::error(code, &msg),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let row: Option<Sample> = match sqlx::query_as(
        r#"INSERT INTO master_data.samples
            (sample_code, sample_name, name_en, sample_type, source, status, description, tenant_id, created_by)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, '00000000-0000-0000-0000-000000000000')
           RETURNING id::text, sample_code, sample_name, sample_type, source, status, description, created_at, updated_at"#,
    )
    .bind(&req.sample_code)
    .bind(&req.sample_name)
    .bind(&req.name_en)
    .bind(&req.sample_type)
    .bind(&req.source)
    .bind(&status)
    .bind(&req.description)
    .bind(tenant_id)
    .fetch_optional(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) if is_unique_violation(&e) => {
            tracing::warn!("创建样品编码唯一冲突: {}", e);
            return ApiResponse::conflict("样品编码已存在（含已删除记录），请更换编码后重试");
        }
        Err(e) => {
            tracing::error!("创建样品失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "创建样品失败".to_string(),
            ));
        }
    };

    match row {
        Some(m) => api_success(m),
        None => ApiResponse::from(TopemsError::Internal("创建样品失败".to_string())),
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["master-data:write"])),
    request_body = UpdateSampleRequest,
    path = "/api/master-data/master-data/samples/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn update_sample(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateSampleRequest>,
) -> ApiResponse<Sample> {
    // D 类写路径：只允许租户通道，缺租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    let row: Option<Sample> = match sqlx::query_as(
        r#"UPDATE master_data.samples SET
             sample_name = COALESCE($2, sample_name),
             name_en = COALESCE($3, name_en),
             sample_type = COALESCE($4, sample_type),
             source = COALESCE($5, source),
             status = COALESCE($6, status),
             description = COALESCE($7, description),
             updated_at = NOW()
           WHERE id = $1 AND deleted_at IS NULL
             AND tenant_id = $8::uuid
           RETURNING id::text, sample_code, sample_name, sample_type, source, status, description, created_at, updated_at"#,
    )
    .bind(id)
    .bind(&req.sample_name)
    .bind(&req.name_en)
    .bind(&req.sample_type)
    .bind(&req.source)
    .bind(&req.status)
    .bind(&req.description)
    .bind_tenant_scope(&scope)
    .fetch_optional(&mut db_scope)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("更新样品失败: {}", e);
            return ApiResponse::from(TopemsError::Internal(
                "更新样品失败".to_string(),
            ));
        }
    };

    match row {
        Some(m) => api_success(m),
        None => ApiResponse::from(TopemsError::NotFound("样品不存在".to_string())),
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["master-data:write"])),
    path = "/api/master-data/master-data/samples/{id}",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 500, description = "Internal server error")
    ),
    tag = "master-data"
)]
pub async fn delete_sample(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    // D 类写路径：只允许租户通道，缺租户即 400。
    let scope = match tenant_write_scope(&claims) {
        Ok(scope) => scope,
        Err(e) => return ApiResponse::from(e),
    };

    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        return ApiResponse::from(TopemsError::Internal("缺少请求事务上下文".to_string()));
    };
    let mut db_scope = match state.rls_db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("开启租户作用域失败: {}", e);
            return ApiResponse::from(TopemsError::Internal("数据库上下文初始化失败".to_string()));
        }
    };

    match sqlx::query(
        "UPDATE master_data.samples SET deleted_at = NOW(), updated_at = NOW() WHERE id = $1 AND deleted_at IS NULL AND tenant_id = $2::uuid",
    )
    .bind(id)
    .bind_tenant_scope(&scope)
    .execute(&mut db_scope)
    .await
    {
        Ok(r) => {
            if r.rows_affected() == 0 {
                ApiResponse::from(TopemsError::NotFound(
                    "样品不存在".to_string(),
                ))
            } else {
                api_success("删除成功".to_string())
            }
        }
        Err(e) => {
            tracing::error!("删除样品失败: {}", e);
            ApiResponse::from(TopemsError::Internal(
                "删除样品失败".to_string(),
            ))
        }
    }
}

/// 契约别名：GET `/api/master-data/master-data/uoms`（与 `list_uoms` 同 handler，仅补文档路径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:master_data:read"])),
    description = "嵌套 `/master-data` 前缀别名，同源 `list_uoms`。",
    path = "/api/master-data/master-data/uoms",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn list_uoms_nested_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Query(query): Query<UomQuery>,
) -> ApiResponse<UomListResponse> {
    list_uoms(
        State(state),
        Extension(txn_arc),
        headers,
        Extension(claims),
        Query(query),
    )
    .await
}

/// 契约别名：POST `/api/master-data/master-data/uoms`（与 `create_uom` 同 handler，仅补文档路径）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["master-data:master_data:write"])),
    request_body = CreateUomRequest,
    description = "嵌套 `/master-data` 前缀别名，同源 `create_uom`。",
    path = "/api/master-data/master-data/uoms",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn create_uom_nested_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Json(req): Json<CreateUomRequest>,
) -> ApiResponse<Uom> {
    create_uom(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Json(req),
    )
    .await
}

/// 契约别名：GET `/api/master-data/master-data/uoms/{id}`（与 `get_uom` 同 handler，仅补文档路径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:master_data:read"])),
    description = "嵌套 `/master-data` 前缀别名，同源 `get_uom`。",
    path = "/api/master-data/master-data/uoms/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn get_uom_nested_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Uom> {
    get_uom(
        State(state),
        Extension(txn_arc),
        headers,
        Extension(claims),
        Path(id),
    )
    .await
}

/// 契约别名：PUT `/api/master-data/master-data/uoms/{id}`（与 `update_uom` 同 handler，仅补文档路径）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["master-data:master_data:write"])),
    request_body = UpdateUomRequest,
    description = "嵌套 `/master-data` 前缀别名，同源 `update_uom`。",
    path = "/api/master-data/master-data/uoms/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn update_uom_nested_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateUomRequest>,
) -> ApiResponse<Uom> {
    update_uom(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Path(id),
        Json(req),
    )
    .await
}

/// 契约别名：DELETE `/api/master-data/master-data/uoms/{id}`（与 `delete_uom` 同 handler，仅补文档路径）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["master-data:master_data:write"])),
    description = "嵌套 `/master-data` 前缀别名，同源 `delete_uom`。",
    path = "/api/master-data/master-data/uoms/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn delete_uom_nested_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<String> {
    delete_uom(
        State(state),
        Extension(txn_arc),
        Extension(claims),
        Path(id),
    )
    .await
}

/// 契约别名：GET `/api/master-data/samples/{id}`（与 `get_sample` 同 handler，仅补文档路径）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["master-data:master_data:read"])),
    description = "v74 扁平根契约别名，同源 `get_sample`。",
    path = "/api/master-data/samples/{id}",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"))
)]
pub async fn get_sample_flat_alias(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<RlsTxnCell>,
    headers: HeaderMap,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Sample> {
    get_sample(
        State(state),
        Extension(txn_arc),
        headers,
        Extension(claims),
        Path(id),
    )
    .await
}

#[cfg(test)]
mod unique_violation_tests {
    use super::{is_unique_violation, is_unique_violation_code};

    #[test]
    fn recognizes_postgres_unique_violation_sqlstate() {
        assert!(is_unique_violation_code(Some("23505")));
    }

    #[test]
    fn ignores_other_sqlstates_and_missing_code() {
        assert!(!is_unique_violation_code(Some("23503")));
        assert!(!is_unique_violation_code(Some("40P01")));
        assert!(!is_unique_violation_code(None));
    }

    #[test]
    fn non_database_error_is_not_unique_violation() {
        // RowNotFound 等非数据库错误没有 SQLSTATE，不得误判为唯一冲突。
        assert!(!is_unique_violation(&sqlx::Error::RowNotFound));
    }
}
