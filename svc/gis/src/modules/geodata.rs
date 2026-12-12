#![allow(dead_code)]

use crate::models::{GeoData, GeoFeature};
use crate::shared::permission::{check_permission, GisPermission};
use axum::{
    extract::{Extension, Multipart, Path, State},
    Json,
};
use serde::{Deserialize, Serialize};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::{response::ApiResponse, TopemsError};
use topems_shared_db::scope::Db;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateGeoData {
    pub name: String,
    pub data_type: String,
    pub format: String,
    pub geojson_data: Option<serde_json::Value>,
    pub metadata: Option<serde_json::Value>,
}

/// 统计 GeoJSON 的要素数量（非对象/无 features 时返回 None）
fn count_geojson_features(geojson: Option<&serde_json::Value>) -> Option<i32> {
    geojson
        .and_then(|data| data.get("features"))
        .and_then(|features| features.as_array())
        .map(|arr| i32::try_from(arr.len()).unwrap_or(i32::MAX))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateGeoData {
    pub name: String,
    pub data_type: String,
    pub metadata: Option<serde_json::Value>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConvertRequest {
    pub target_format: String,
    pub options: Option<serde_json::Value>,
}

/// 创建地理数据（JSON 直写，支持内联 GeoJSON）
///
/// 前端 `geoDataApi.create` 走 `POST /api/gis/geodata`，与 multipart 的
/// `/geodata/upload` 并存：小体量 GeoJSON 或纯元数据记录用 JSON，文件上传用 multipart。
#[utoipa::path(
    post,
    path = "/geodata",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 500, description = "Internal server error")
    ),
    security(("BearerAuth" = ["gis:geodata:write"]))
)]
pub async fn create_geodata(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<CreateGeoData>,
) -> ApiResponse<GeoData> {
    if let Err(e) = check_permission(&db, &claims, &GisPermission::All).await {
        return e.0;
    }
    let name = payload.name.trim().to_string();
    if name.is_empty() {
        return ApiResponse::bad_request("名称不能为空");
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("数据库连接失败", e)),
    };

    let feature_count = count_geojson_features(payload.geojson_data.as_ref());
    let tenant_id = topems_shared_auth::get_tenant_id_from_claims(&claims);
    let result = sqlx::query_as::<_, GeoData>(only_own_schema_query!(
        "gis",
        r#"
        INSERT INTO gis.geodata
            (name, data_type, format, geojson_data, feature_count, metadata, uploaded_by, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING *
        "#
    ))
    .bind(&name)
    .bind(&payload.data_type)
    .bind(&payload.format)
    .bind(&payload.geojson_data)
    .bind(feature_count)
    .bind(&payload.metadata)
    .bind(claims.sub.parse::<Uuid>().ok())
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(geodata) => {
            if let Some(geojson) = payload.geojson_data {
                if let Some(features) = geojson.get("features").and_then(|f| f.as_array()) {
                    for feature in features {
                        if let Err(e) =
                            insert_feature(&mut scope, &geodata.id, feature, tenant_id).await
                        {
                            tracing::error!("插入要素失败: {}", e);
                        }
                    }
                }
            }
            if let Err(e) = scope.commit().await {
                return ApiResponse::from(TopemsError::internal("事务提交失败", e));
            }
            ApiResponse::success(geodata, "创建地理数据成功")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("创建失败", e)),
    }
}

#[allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
/// 上传地理数据
#[utoipa::path(
    post,
    path = "/geodata/upload",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:geodata:write"]))
)]
#[allow(dead_code)]
pub async fn upload_geodata(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    mut multipart: Multipart,
) -> ApiResponse<GeoData> {
    if let Err(e) = check_permission(&db, &claims, &GisPermission::All).await {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("数据库连接失败", e)),
    };

    let mut file_data: Vec<u8> = Vec::new();
    let mut name = String::new();
    let mut format = String::new();
    let mut data_type = String::new();
    let mut metadata: Option<serde_json::Value> = None;

    loop {
        match multipart.next_field().await {
            Ok(Some(field)) => {
                let field_name = field.name().unwrap_or("").to_string();
                if field_name == "file" {
                    match field.bytes().await {
                        Ok(bytes) => file_data = bytes.to_vec(),
                        Err(e) => {
                            tracing::warn!("读取文件失败: {}", e);
                            return ApiResponse::from(TopemsError::ValidationFailed(
                                "读取文件失败".to_string(),
                            ));
                        }
                    }
                } else if field_name == "name" {
                    if let Ok(text) = field.text().await {
                        name = text;
                    }
                } else if field_name == "format" {
                    if let Ok(text) = field.text().await {
                        format = text;
                    }
                } else if field_name == "data_type" {
                    if let Ok(text) = field.text().await {
                        data_type = text;
                    }
                } else if field_name == "metadata" {
                    if let Ok(text) = field.text().await {
                        if !text.trim().is_empty() {
                            match serde_json::from_str::<serde_json::Value>(&text) {
                                Ok(value) => metadata = Some(value),
                                Err(e) => {
                                    tracing::warn!("metadata 不是合法 JSON: {}", e);
                                    return ApiResponse::from(TopemsError::ValidationFailed(
                                        "metadata 不是合法 JSON".to_string(),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
            Ok(None) => break,
            Err(e) => {
                tracing::warn!("解析上传数据失败: {}", e);
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "解析上传数据失败".to_string(),
                ));
            }
        }
    }

    if file_data.is_empty() {
        return ApiResponse::bad_request("请上传文件");
    }

    // Parse GeoJSON if format is geojson
    let geojson_data = if format == "geojson" {
        match serde_json::from_slice::<serde_json::Value>(&file_data) {
            Ok(data) => Some(data),
            Err(e) => {
                tracing::warn!("GeoJSON解析失败: {}", e);
                return ApiResponse::from(TopemsError::ValidationFailed(
                    "GeoJSON解析失败".to_string(),
                ));
            }
        }
    } else {
        None
    };

    // Calculate feature count if GeoJSON
    let feature_count = count_geojson_features(geojson_data.as_ref());

    let tenant_id = topems_shared_auth::get_tenant_id_from_claims(&claims);
    let result = sqlx::query_as::<_, GeoData>(only_own_schema_query!(
        "gis",
        r#"
        INSERT INTO gis.geodata (name, data_type, format, geojson_data, feature_count, metadata, uploaded_by, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING *
        "#
    ))
    .bind(&name)
    .bind(&data_type)
    .bind(&format)
    .bind(&geojson_data)
    .bind(feature_count)
    .bind(&metadata)
    .bind(claims.sub.parse::<Uuid>().ok())
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;
    match result {
        Ok(geodata) => {
            // Parse and store features if GeoJSON
            if let Some(geojson) = geojson_data {
                if let Some(features) = geojson.get("features").and_then(|f| f.as_array()) {
                    for feature in features {
                        if let Err(e) =
                            insert_feature(&mut scope, &geodata.id, feature, tenant_id).await
                        {
                            tracing::error!("插入要素失败: {}", e);
                        }
                    }
                }
            }
            if let Err(e) = scope.commit().await {
                return ApiResponse::from(TopemsError::internal("事务提交失败", e));
            }
            ApiResponse::success(geodata, "上传地理数据成功")
        }
        Err(e) => ApiResponse::from(TopemsError::internal("上传失败", e)),
    }
}

async fn insert_feature(
    scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
    geodata_id: &Uuid,
    feature: &serde_json::Value,
    tenant_id: Uuid,
) -> Result<(), sqlx::Error> {
    let empty_geometry = serde_json::json!({});
    let geometry = feature.get("geometry").unwrap_or(&empty_geometry);
    let properties = feature.get("properties");

    let feature_type = geometry
        .get("type")
        .and_then(|t| t.as_str())
        .unwrap_or("Unknown")
        .to_string();

    sqlx::query(only_own_schema_query!(
        "gis",
        r#"
        INSERT INTO gis.geofeatures (geodata_id, feature_type, geometry, properties, tenant_id)
        VALUES ($1, $2, $3, $4, $5)
        "#
    ))
    .bind(geodata_id)
    .bind(&feature_type)
    .bind(geometry)
    .bind(properties)
    .bind(tenant_id)
    .execute(scope)
    .await?;

    Ok(())
}

/// 获取地理数据列表
#[utoipa::path(
    get,
    path = "/geodata",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:geodata:read"]))
)]
#[allow(dead_code)]
pub async fn list_geodata(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(_claims): Extension<Claims>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("数据库连接失败", e)),
    };
    let result = sqlx::query_as::<_, GeoData>(only_own_schema_query!("gis", "SELECT id, tenant_id, name, data_type, format, file_path, geojson_data, feature_count, extent, properties_schema, metadata, status, uploaded_by, created_at, updated_at FROM gis.geodata WHERE deleted_at IS NULL ORDER BY created_at DESC"))
        .fetch_all(&mut scope)
        .await;
    let commit_res = match &result {
        Ok(_) => scope.commit().await,
        Err(_) => Ok(()),
    };
    if let Err(e) = commit_res {
        return ApiResponse::from(TopemsError::internal("事务提交失败", e));
    }
    match result {
        Ok(data) => ApiResponse::success(
            serde_json::json!({
                "geodata": data,
                "total": data.len()
            }),
            "获取地理数据列表成功",
        ),
        Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
    }
}

/// 获取地理数据详情
#[utoipa::path(
    get,
    path = "/geodata/{id}",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:geodata:read"]))
)]
#[allow(dead_code)]
pub async fn get_geodata(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<GeoData> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("数据库连接失败", e)),
    };
    let result = sqlx::query_as::<_, GeoData>(
        only_own_schema_query!("gis", "SELECT id, tenant_id, name, data_type, format, file_path, geojson_data, feature_count, extent, properties_schema, metadata, status, uploaded_by, created_at, updated_at FROM gis.geodata WHERE deleted_at IS NULL AND id = $1"),
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await;
    let commit_res = match &result {
        Ok(_) => scope.commit().await,
        Err(_) => Ok(()),
    };
    if let Err(e) = commit_res {
        return ApiResponse::from(TopemsError::internal("事务提交失败", e));
    }
    match result {
        Ok(data) => ApiResponse::success(data, "获取地理数据成功"),
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("地理数据未找到"),
        Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
    }
}

/// 更新地理数据
#[utoipa::path(
    put,
    path = "/geodata/{id}",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:geodata:write"]))
)]
#[allow(dead_code)]
pub async fn update_geodata(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateGeoData>,
) -> ApiResponse<GeoData> {
    if let Err(e) = check_permission(&db, &claims, &GisPermission::All).await {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("数据库连接失败", e)),
    };

    let result = sqlx::query_as::<_, GeoData>(
        only_own_schema_query!("gis", r#"
        UPDATE gis.geodata 
        SET name = $1, data_type = $2, metadata = $3, status = COALESCE($4, status), updated_at = NOW()
        WHERE id = $5
        RETURNING *
        "#),
    )
    .bind(&payload.name)
    .bind(&payload.data_type)
    .bind(&payload.metadata)
    .bind(&payload.status)
    .bind(id)
    .fetch_one(&mut scope)
    .await;
    let commit_res = match &result {
        Ok(_) => scope.commit().await,
        Err(_) => Ok(()),
    };
    if let Err(e) = commit_res {
        return ApiResponse::from(TopemsError::internal("事务提交失败", e));
    }
    match result {
        Ok(data) => ApiResponse::success(data, "更新地理数据成功"),
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("地理数据未找到"),
        Err(e) => ApiResponse::from(TopemsError::internal("更新失败", e)),
    }
}

/// 删除地理数据
#[utoipa::path(
    delete,
    path = "/geodata/{id}",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:geodata:write"]))
)]
#[allow(dead_code)]
pub async fn delete_geodata(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<bool> {
    if let Err(e) = check_permission(&db, &claims, &GisPermission::All).await {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("数据库连接失败", e)),
    };
    let tenant_id = topems_shared_auth::get_tenant_id_from_claims(&claims);

    let result = sqlx::query(only_own_schema_query!(
        "gis",
        "UPDATE gis.geodata SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2"
    ))
    .bind(id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    let commit_res = match &result {
        Ok(_) => scope.commit().await,
        Err(_) => Ok(()),
    };
    if let Err(e) = commit_res {
        return ApiResponse::from(TopemsError::internal("事务提交失败", e));
    }
    match result {
        Ok(result) => {
            if result.rows_affected() > 0 {
                ApiResponse::success(true, "删除地理数据成功")
            } else {
                ApiResponse::not_found("地理数据未找到")
            }
        }
        Err(e) => ApiResponse::from(TopemsError::internal("删除失败", e)),
    }
}

/// 数据格式转换
#[utoipa::path(
    post,
    path = "/geodata/{id}/convert",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:geodata:write"]))
)]
#[allow(dead_code)]
pub async fn convert_geodata(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(payload): Json<ConvertRequest>,
) -> ApiResponse<serde_json::Value> {
    if let Err(e) = check_permission(&db, &claims, &GisPermission::All).await {
        return e.0;
    }
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("数据库连接失败", e)),
    };

    // Get source data
    let result = sqlx::query_as::<_, GeoData>(
        only_own_schema_query!("gis", "SELECT id, tenant_id, name, data_type, format, file_path, geojson_data, feature_count, extent, properties_schema, metadata, status, uploaded_by, created_at, updated_at FROM gis.geodata WHERE deleted_at IS NULL AND id = $1"),
    )
    .bind(id)
    .fetch_one(&mut scope)
    .await;
    let commit_res = match &result {
        Ok(_) => scope.commit().await,
        Err(_) => Ok(()),
    };
    if let Err(e) = commit_res {
        return ApiResponse::from(TopemsError::internal("事务提交失败", e));
    }
    match result {
        Ok(geodata) => {
            // Perform conversion (simplified - just return GeoJSON for now)
            match payload.target_format.as_str() {
                "geojson" => {
                    if let Some(geojson) = geodata.geojson_data {
                        ApiResponse::success(
                            serde_json::json!({
                                "format": "geojson",
                                "data": geojson
                            }),
                            "转换成功",
                        )
                    } else {
                        ApiResponse::bad_request("源数据不是GeoJSON格式")
                    }
                }
                "csv" => {
                    // Simplified CSV conversion
                    if let Some(geojson) = geodata.geojson_data {
                        let csv_data = convert_geojson_to_csv(&geojson);
                        ApiResponse::success(
                            serde_json::json!({
                                "format": "csv",
                                "data": csv_data
                            }),
                            "转换成功",
                        )
                    } else {
                        ApiResponse::bad_request("源数据不是GeoJSON格式")
                    }
                }
                _ => ApiResponse::bad_request("不支持的目标格式"),
            }
        }
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("地理数据未找到"),
        Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
    }
}

fn convert_geojson_to_csv(geojson: &serde_json::Value) -> String {
    let mut csv_lines: Vec<String> = Vec::new();

    if let Some(features) = geojson.get("features").and_then(|f| f.as_array()) {
        // Header
        if let Some(first_feature) = features.first() {
            if let Some(props) = first_feature.get("properties").and_then(|p| p.as_object()) {
                let headers: Vec<String> = props.keys().cloned().collect();
                csv_lines.push(headers.join(","));
            }
        }

        // Data rows
        for feature in features {
            if let Some(props) = feature.get("properties").and_then(|p| p.as_object()) {
                let values: Vec<String> = props
                    .values()
                    .map(|v| match v {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Number(n) => n.to_string(),
                        serde_json::Value::Bool(b) => b.to_string(),
                        _ => String::new(),
                    })
                    .collect();
                csv_lines.push(values.join(","));
            }
        }
    }

    csv_lines.join("\n")
}

/// 获取地理要素列表
#[utoipa::path(
    get,
    path = "/geodata/{id}/features",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:geodata:read"]))
)]
#[allow(dead_code)]
pub async fn list_geofeatures(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::server_error("数据库事务上下文缺失");
    };
    // 复用请求级 RLS 事务并叠加事务级 search_path（提交/回滚由 tenant_middleware 负责）
    let mut scope = match db.scope_with(txn).await {
        Ok(s) => s,
        Err(e) => return ApiResponse::from(TopemsError::internal("数据库连接失败", e)),
    };
    let result = sqlx::query_as::<_, GeoFeature>(
        only_own_schema_query!("gis", "SELECT id, tenant_id, geodata_id, feature_type, geometry, properties, centroid, area, length, created_at, updated_at FROM gis.geofeatures WHERE geodata_id = $1 ORDER BY created_at DESC"),
    )
    .bind(id)
    .fetch_all(&mut scope)
    .await;
    let commit_res = match &result {
        Ok(_) => scope.commit().await,
        Err(_) => Ok(()),
    };
    if let Err(e) = commit_res {
        return ApiResponse::from(TopemsError::internal("事务提交失败", e));
    }
    match result {
        Ok(features) => ApiResponse::success(
            serde_json::json!({
                "features": features,
                "total": features.len()
            }),
            "获取地理要素列表成功",
        ),
        Err(e) => ApiResponse::from(TopemsError::internal("查询失败", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::count_geojson_features;

    #[test]
    fn feature_count_counts_features_array() {
        let geojson = serde_json::json!({
            "type": "FeatureCollection",
            "features": [
                { "type": "Feature", "geometry": { "type": "Point", "coordinates": [1.0, 2.0] } },
                { "type": "Feature", "geometry": { "type": "Point", "coordinates": [3.0, 4.0] } }
            ]
        });
        assert_eq!(count_geojson_features(Some(&geojson)), Some(2));
    }

    #[test]
    fn feature_count_is_none_without_features_array() {
        assert_eq!(count_geojson_features(None), None);
        let plain = serde_json::json!({ "type": "Feature", "geometry": null });
        assert_eq!(count_geojson_features(Some(&plain)), None);
        let not_array = serde_json::json!({ "features": "nope" });
        assert_eq!(count_geojson_features(Some(&not_array)), None);
    }
}
