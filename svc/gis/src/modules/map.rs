#![allow(clippy::needless_borrows_for_generic_args)]
#![allow(dead_code)]

use crate::models::{Map, MapLayer};
use crate::shared::permission::{check_permission, GisPermission};
use axum::{
    extract::{Extension, Path, State},
    Json,
};
use serde::{Deserialize, Serialize};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_core::{response::ApiResponse, TopemsError};
use topems_shared_db::scope::Db;
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateMap {
    pub name: String,
    pub code: String,
    pub description: Option<String>,
    pub map_type: String,
    pub projection: Option<String>,
    pub bounds: Option<serde_json::Value>,
    pub center: Option<serde_json::Value>,
    pub zoom_level: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateMap {
    pub name: String,
    pub description: Option<String>,
    pub map_type: String,
    pub projection: Option<String>,
    pub bounds: Option<serde_json::Value>,
    pub center: Option<serde_json::Value>,
    pub zoom_level: Option<i32>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateMapLayer {
    pub name: String,
    pub layer_type: String,
    pub source_type: String,
    pub source_url: Option<String>,
    pub source_data: Option<serde_json::Value>,
    pub style_config: Option<serde_json::Value>,
    pub opacity: Option<f64>,
    pub visible: Option<bool>,
    pub z_index: Option<i32>,
    pub min_zoom: Option<i32>,
    pub max_zoom: Option<i32>,
    pub properties: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateMapLayer {
    pub name: String,
    pub layer_type: String,
    pub source_type: String,
    pub source_url: Option<String>,
    pub source_data: Option<serde_json::Value>,
    pub style_config: Option<serde_json::Value>,
    pub opacity: Option<f64>,
    pub visible: Option<bool>,
    pub z_index: Option<i32>,
    pub min_zoom: Option<i32>,
    pub max_zoom: Option<i32>,
    pub properties: Option<serde_json::Value>,
}

/// 创建地图
#[utoipa::path(
    post,
    security(("BearerAuth" = ["gis:map:write"])),
    path = "/maps/create",
    tag = "project",
    request_body = CreateMap,
    responses(
        (status = 200, description = "创建地图成功", body = serde_json::Value),
        (status = 500, description = "创建地图失败")
    )
)]
pub async fn create_map(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Json(payload): Json<CreateMap>,
) -> ApiResponse<Map> {
    if let Err(e) = check_permission(&db, &claims, &GisPermission::FactoryMapWrite).await {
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
    let result = sqlx::query_as::<_, Map>(
        only_own_schema_query!("gis", r#"
        INSERT INTO gis.maps (name, code, description, map_type, projection, bounds, center, zoom_level, created_by, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
        RETURNING *
        "#),
    )
    .bind(&payload.name)
    .bind(&payload.code)
    .bind(&payload.description)
    .bind(&payload.map_type)
    .bind(&payload.projection)
    .bind(&payload.bounds)
    .bind(&payload.center)
    .bind(&payload.zoom_level)
    .bind(claims.sub.parse::<Uuid>().ok())
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;
    match result {
        Ok(map) => match scope.commit().await {
            Ok(()) => ApiResponse::success(map, "创建地图成功"),
            Err(e) => ApiResponse::from(TopemsError::internal("提交事务失败", e)),
        },
        Err(e) => ApiResponse::from(TopemsError::internal("创建地图失败", e)),
    }
}

/// 获取地图列表
#[utoipa::path(
    get,
    security(("BearerAuth" = ["gis:map:read"])),
    path = "/maps",
    tag = "project",
    responses(
        (status = 200, description = "获取地图列表成功", body = serde_json::Value),
        (status = 500, description = "查询地图失败")
    )
)]
pub async fn list_maps(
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
    let result = sqlx::query_as::<_, Map>(only_own_schema_query!("gis", "SELECT id, tenant_id, name, code, description, map_type, projection, bounds, center, zoom_level, status, created_by, created_at, updated_at FROM gis.maps WHERE deleted_at IS NULL ORDER BY created_at DESC"))
        .fetch_all(&mut scope)
        .await;
    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("查询地图失败", e));
    }
    match result {
        Ok(maps) => ApiResponse::success(
            serde_json::json!({
                "maps": maps,
                "total": maps.len()
            }),
            "获取地图列表成功",
        ),
        Err(e) => ApiResponse::from(TopemsError::internal("查询地图失败", e)),
    }
}

/// 获取地图详情
#[utoipa::path(
    get,
    security(("BearerAuth" = ["gis:map:read"])),
    path = "/maps/{id}",
    tag = "project",
    params(
        ("id" = Uuid, Path, description = "地图ID")
    ),
    responses(
        (status = 200, description = "获取地图成功", body = serde_json::Value),
        (status = 404, description = "地图未找到"),
        (status = 500, description = "查询地图失败")
    )
)]
pub async fn get_map(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(_claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<Map> {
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
    let result = sqlx::query_as::<_, Map>(only_own_schema_query!("gis", "SELECT id, tenant_id, name, code, description, map_type, projection, bounds, center, zoom_level, status, created_by, created_at, updated_at FROM gis.maps WHERE deleted_at IS NULL AND id = $1"))
        .bind(id)
        .fetch_one(&mut scope)
        .await;
    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("查询地图失败", e));
    }
    match result {
        Ok(map) => ApiResponse::success(map, "获取地图成功"),
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("地图未找到"),
        Err(e) => ApiResponse::from(TopemsError::internal("查询地图失败", e)),
    }
}

/// 更新地图
#[utoipa::path(
    put,
    security(("BearerAuth" = ["gis:map:read"])),
    path = "/maps/{id}",
    tag = "project",
    params(
        ("id" = Uuid, Path, description = "地图ID")
    ),
    request_body = UpdateMap,
    responses(
        (status = 200, description = "更新地图成功", body = serde_json::Value),
        (status = 404, description = "地图未找到"),
        (status = 500, description = "更新地图失败")
    )
)]
pub async fn update_map(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    Json(payload): Json<UpdateMap>,
) -> ApiResponse<Map> {
    if let Err(e) = check_permission(&db, &claims, &GisPermission::FactoryMapWrite).await {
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

    let result = sqlx::query_as::<_, Map>(
        only_own_schema_query!("gis", r#"
        UPDATE gis.maps 
        SET name = $1, description = $2, map_type = $3, projection = $4, 
            bounds = $5, center = $6, zoom_level = $7, status = COALESCE($8, status), updated_at = NOW()
        WHERE id = $9 
        RETURNING *
        "#),
    )
    .bind(&payload.name)
    .bind(&payload.description)
    .bind(&payload.map_type)
    .bind(&payload.projection)
    .bind(&payload.bounds)
    .bind(&payload.center)
    .bind(&payload.zoom_level)
    .bind(&payload.status)
    .bind(id)
    .fetch_one(&mut scope)
    .await;
    match result {
        Ok(map) => match scope.commit().await {
            Ok(()) => ApiResponse::success(map, "更新地图成功"),
            Err(e) => ApiResponse::from(TopemsError::internal("提交事务失败", e)),
        },
        Err(sqlx::Error::RowNotFound) => ApiResponse::not_found("地图未找到"),
        Err(e) => ApiResponse::from(TopemsError::internal("更新地图失败", e)),
    }
}

/// 删除地图
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["gis:map:read"])),
    path = "/maps/{id}",
    tag = "project",
    params(
        ("id" = Uuid, Path, description = "地图ID")
    ),
    responses(
        (status = 200, description = "删除地图成功", body = bool),
        (status = 404, description = "地图未找到"),
        (status = 500, description = "删除地图失败")
    )
)]
pub async fn delete_map(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
) -> ApiResponse<bool> {
    if let Err(e) = check_permission(&db, &claims, &GisPermission::FactoryMapWrite).await {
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
        "UPDATE gis.maps SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2"
    ))
    .bind(id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    match result {
        Ok(result) => match scope.commit().await {
            Ok(()) => {
                if result.rows_affected() > 0 {
                    ApiResponse::success(true, "删除地图成功")
                } else {
                    ApiResponse::not_found("地图未找到")
                }
            }
            Err(e) => ApiResponse::from(TopemsError::internal("提交事务失败", e)),
        },
        Err(e) => ApiResponse::from(TopemsError::internal("删除地图失败", e)),
    }
}

/// 获取地图图层列表
#[utoipa::path(
    get,
    path = "/maps/{id}/layers",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:map:read"]))
)]
#[allow(dead_code)]
pub async fn list_map_layers(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(_claims): Extension<Claims>,
    Path(map_id): Path<Uuid>,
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
    let result = sqlx::query_as::<_, MapLayer>(
        only_own_schema_query!("gis", "SELECT id, tenant_id, map_id, name, layer_type, source_type, source_url, source_data, style_config, opacity, visible, z_index, min_zoom, max_zoom, properties, created_at, updated_at FROM gis.map_layers WHERE map_id = $1 ORDER BY z_index DESC, created_at DESC"),
    )
    .bind(map_id)
    .fetch_all(&mut scope)
    .await;
    if let Err(e) = scope.commit().await {
        return ApiResponse::from(TopemsError::internal("查询图层失败", e));
    }
    match result {
        Ok(layers) => ApiResponse::success(
            serde_json::json!({
                "layers": layers,
                "total": layers.len()
            }),
            "获取图层列表成功",
        ),
        Err(e) => ApiResponse::from(TopemsError::internal("查询图层失败", e)),
    }
}

/// 添加地图图层
#[utoipa::path(
    post,
    path = "/maps/{id}/layers",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:map:write"]))
)]
#[allow(dead_code)]
pub async fn add_map_layer(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Path(map_id): Path<Uuid>,
    Json(payload): Json<CreateMapLayer>,
) -> ApiResponse<MapLayer> {
    if let Err(e) = check_permission(&db, &claims, &GisPermission::FactoryMapWrite).await {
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
    let result = sqlx::query_as::<_, MapLayer>(only_own_schema_query!(
        "gis",
        r#"
        INSERT INTO gis.map_layers (map_id, name, layer_type, source_type, source_url, source_data,
            style_config, opacity, visible, z_index, min_zoom, max_zoom, properties, tenant_id)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
        RETURNING *
        "#
    ))
    .bind(map_id)
    .bind(&payload.name)
    .bind(&payload.layer_type)
    .bind(&payload.source_type)
    .bind(&payload.source_url)
    .bind(&payload.source_data)
    .bind(&payload.style_config)
    .bind(&payload.opacity)
    .bind(&payload.visible.unwrap_or(true))
    .bind(&payload.z_index.unwrap_or(0))
    .bind(&payload.min_zoom)
    .bind(&payload.max_zoom)
    .bind(&payload.properties)
    .bind(tenant_id)
    .fetch_one(&mut scope)
    .await;
    match result {
        Ok(layer) => match scope.commit().await {
            Ok(()) => ApiResponse::success(layer, "添加图层成功"),
            Err(e) => ApiResponse::from(TopemsError::internal("提交事务失败", e)),
        },
        Err(e) => ApiResponse::from(TopemsError::internal("添加图层失败", e)),
    }
}

/// 删除地图图层
#[utoipa::path(
    delete,
    path = "/maps/{id}/layers/{layer_id}",
    tag = "GIS",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = ["gis:map:write"]))
)]
#[allow(dead_code)]
pub async fn delete_map_layer(
    Extension(txn_arc): Extension<RlsTxnCell>,
    State(db): State<Db>,
    Extension(claims): Extension<Claims>,
    Path((_map_id, layer_id)): Path<(Uuid, Uuid)>,
) -> ApiResponse<bool> {
    if let Err(e) = check_permission(&db, &claims, &GisPermission::FactoryMapWrite).await {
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
        "DELETE FROM gis.map_layers WHERE id = $1 AND tenant_id = $2"
    ))
    .bind(layer_id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;
    match result {
        Ok(result) => match scope.commit().await {
            Ok(()) => {
                if result.rows_affected() > 0 {
                    ApiResponse::success(true, "删除图层成功")
                } else {
                    ApiResponse::not_found("图层未找到")
                }
            }
            Err(e) => ApiResponse::from(TopemsError::internal("提交事务失败", e)),
        },
        Err(e) => ApiResponse::from(TopemsError::internal("删除图层失败", e)),
    }
}
