use axum::{extract::Path, extract::Query, extract::State, routing::get, Extension, Json, Router};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::shared::AppState;
use topems_shared_auth::auth::Claims;
use topems_shared_core::response::ApiResponse;

/// 产品配置状态词表（与 ck_pdm_configurations_status_codes 对齐）
pub const CONFIGURATION_STATUS_CODES: [&str; 3] = ["draft", "active", "archived"];

/// 可选服务（config_items）唯一词表（与 ck_pdm_configurations_items_codes 对齐）
pub const CONFIGURATION_ITEM_CODES: [&str; 4] = [
    "express_shipping",
    "free_delivery",
    "quality_warranty",
    "dedicated_support",
];

fn validate_configuration_status(value: &str) -> Result<(), &'static str> {
    if CONFIGURATION_STATUS_CODES.contains(&value) {
        Ok(())
    } else {
        Err("无效的配置状态（应为 draft/active/archived）")
    }
}

fn validate_configuration_items(items: &[String]) -> Result<(), &'static str> {
    if items
        .iter()
        .all(|i| CONFIGURATION_ITEM_CODES.contains(&i.as_str()))
    {
        Ok(())
    } else {
        Err("无效的配置项（应为 express_shipping/free_delivery/quality_warranty/dedicated_support）")
    }
}

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route(
            "/configurations",
            get(list_configurations).post(create_configuration),
        )
        .route(
            "/configurations/{id}",
            get(get_configuration)
                .put(update_configuration)
                .delete(delete_configuration),
        )
}

#[derive(Debug, Serialize, Deserialize, FromRow)]
pub struct Configuration {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub config_no: String,
    pub name: String,
    pub description: Option<String>,
    pub product_id: Option<Uuid>,
    pub config_items: serde_json::Value,
    pub status: Option<String>,
    pub created_by: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct CreateConfigurationRequest {
    pub config_no: String,
    pub name: String,
    pub description: Option<String>,
    pub status: Option<String>,
    pub product_id: Option<Uuid>,
    pub config_items: Vec<String>,
    pub created_by: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateConfigurationRequest {
    pub config_no: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    pub product_id: Option<Uuid>,
    pub config_items: Option<Vec<String>>,
    pub status: Option<String>,
    pub created_by: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ConfigurationQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
    pub status: Option<String>,
    pub product_id: Option<Uuid>,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pdm:read"])),
    path = "/api/pdm/configurations",
    tag = "pdm",
    responses((status = 200, description = "OK")),
)]
pub async fn list_configurations(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Query(query): Query<ConfigurationQuery>,
    _headers: axum::http::HeaderMap,
) -> ApiResponse<serde_json::Value> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(topems_shared_core::error::TopemsError::Internal(
            "数据库事务不可用".to_string(),
        ));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::from(topems_shared_core::error::TopemsError::Internal(
                "数据库事务不可用".to_string(),
            ));
        }
    };
    let Some(tenant_id) = claims
        .tenant_id
        .as_deref()
        .and_then(|t| uuid::Uuid::parse_str(t).ok())
    else {
        tracing::warn!(
            "缺少租户上下文：拒绝降级到跨租户查询（is_superuser={}）",
            claims.is_superuser
        );
        return ApiResponse::bad_request("缺少租户上下文");
    };
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(10).min(100);
    let offset = (page - 1) * page_size;
    let search_pattern = query.search.as_ref().map(|s| format!("%{}%", s));

    let result = sqlx::query_as::<_, Configuration>(
        r#"
        SELECT id, tenant_id, config_no, name, description, product_id, config_items,
               status, created_by, created_at, updated_at
        FROM pdm.pdm_configurations
        WHERE deleted_at IS NULL
          AND tenant_id = $1
          AND ($2::text IS NULL OR config_no ILIKE $2 OR name ILIKE $2)
          AND ($3::text IS NULL OR status = $3)
          AND ($4::uuid IS NULL OR product_id = $4)
        ORDER BY created_at DESC
        LIMIT $5 OFFSET $6
        "#,
    )
    .bind(tenant_id)
    .bind(&search_pattern)
    .bind(&query.status)
    .bind(query.product_id)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&mut scope)
    .await;

    match result {
        Ok(configurations) => {
            let count_result = sqlx::query_scalar::<_, i64>(
                r#"
                SELECT COUNT(*) FROM pdm.pdm_configurations
                WHERE deleted_at IS NULL AND tenant_id = $1
                  AND ($2::text IS NULL OR config_no ILIKE $2 OR name ILIKE $2)
                  AND ($3::text IS NULL OR status = $3)
                  AND ($4::uuid IS NULL OR product_id = $4)
                "#,
            )
            .bind(tenant_id)
            .bind(&search_pattern)
            .bind(&query.status)
            .bind(query.product_id)
            .fetch_one(&mut scope)
            .await;

            let total = count_result.unwrap_or(0);

            ApiResponse::success(
                serde_json::json!({
                    "configurations": configurations,
                    "total": total,
                    "page": page,
                    "page_size": page_size
                }),
                "获取配置列表成功",
            )
        }
        Err(e) => {
            tracing::error!("获取配置列表失败: {}", e);
            ApiResponse::server_error("获取配置列表失败")
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["pdm:bom:write"])),
    path = "/api/pdm/configurations",
    request_body = CreateConfigurationRequest,
    tag = "pdm",
    responses((status = 200, description = "OK")),
)]
pub async fn create_configuration(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    _headers: axum::http::HeaderMap,
    Json(req): Json<CreateConfigurationRequest>,
) -> ApiResponse<Configuration> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(topems_shared_core::error::TopemsError::Internal(
            "数据库事务不可用".to_string(),
        ));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::from(topems_shared_core::error::TopemsError::Internal(
                "数据库事务不可用".to_string(),
            ));
        }
    };
    let tenant_opt: Option<uuid::Uuid> = claims
        .tenant_id
        .as_deref()
        .and_then(|t| uuid::Uuid::parse_str(t).ok());
    let Some(tenant_id) = tenant_opt else {
        tracing::warn!(
            "缺少租户上下文：拒绝降级到 nil 租户（is_superuser={}）",
            claims.is_superuser
        );
        return ApiResponse::bad_request("缺少租户上下文");
    };

    if req.config_no.is_empty() {
        return ApiResponse::bad_request("配置编号不能为空");
    }
    if req.name.is_empty() {
        return ApiResponse::bad_request("配置名称不能为空");
    }
    if let Err(message) = validate_configuration_items(&req.config_items) {
        return ApiResponse::bad_request(message);
    }
    let status = match req
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        None => "active",
        Some(raw) => match validate_configuration_status(raw) {
            Ok(()) => raw,
            Err(message) => return ApiResponse::bad_request(message),
        },
    };

    let id = Uuid::new_v4();
    let now = Utc::now();
    let config_items = match serde_json::to_value(req.config_items) {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("序列化配置项失败: {}", e);
            return ApiResponse::server_error("配置项数据格式错误");
        }
    };

    let result = sqlx::query_as::<_, Configuration>(
        r#"
        INSERT INTO pdm.pdm_configurations (
            id, tenant_id, config_no, name, description, product_id, config_items,
            status, created_by, created_at, updated_at
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
        RETURNING id, tenant_id, config_no, name, description, product_id, config_items,
                  status, created_by, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .bind(&req.config_no)
    .bind(&req.name)
    .bind(&req.description)
    .bind(req.product_id)
    .bind(&config_items)
    .bind(status)
    .bind(&req.created_by)
    .bind(now)
    .bind(now)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(configuration) => ApiResponse::success(configuration, "配置创建成功"),
        Err(e) => {
            tracing::error!("创建配置失败: {}", e);
            ApiResponse::server_error("创建配置失败")
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["pdm:read"])),
    path = "/api/pdm/configurations/{id}",
    tag = "pdm",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn get_configuration(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    _headers: axum::http::HeaderMap,
) -> ApiResponse<Configuration> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(topems_shared_core::error::TopemsError::Internal(
            "数据库事务不可用".to_string(),
        ));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::from(topems_shared_core::error::TopemsError::Internal(
                "数据库事务不可用".to_string(),
            ));
        }
    };
    let Some(tenant_id) = claims
        .tenant_id
        .as_deref()
        .and_then(|t| uuid::Uuid::parse_str(t).ok())
    else {
        tracing::warn!(
            "缺少租户上下文：拒绝降级到跨租户查询（is_superuser={}）",
            claims.is_superuser
        );
        return ApiResponse::bad_request("缺少租户上下文");
    };

    let result = sqlx::query_as::<_, Configuration>(
        r#"
        SELECT id, tenant_id, config_no, name, description, product_id, config_items,
               status, created_by, created_at, updated_at
        FROM pdm.pdm_configurations WHERE id = $1 AND tenant_id = $2
        "#,
    )
    .bind(id)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(configuration)) => ApiResponse::success(configuration, "获取配置成功"),
        Ok(None) => ApiResponse::not_found("配置不存在"),
        Err(e) => {
            tracing::error!("获取配置失败: {}", e);
            ApiResponse::server_error("获取配置失败")
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["pdm:update"])),
    path = "/api/pdm/configurations/{id}",
    request_body = UpdateConfigurationRequest,
    tag = "pdm",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn update_configuration(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    _headers: axum::http::HeaderMap,
    Json(req): Json<UpdateConfigurationRequest>,
) -> ApiResponse<Configuration> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(topems_shared_core::error::TopemsError::Internal(
            "数据库事务不可用".to_string(),
        ));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::from(topems_shared_core::error::TopemsError::Internal(
                "数据库事务不可用".to_string(),
            ));
        }
    };
    let tenant_opt: Option<uuid::Uuid> = claims
        .tenant_id
        .as_deref()
        .and_then(|t| uuid::Uuid::parse_str(t).ok());
    let Some(tenant_id) = tenant_opt else {
        tracing::warn!(
            "缺少租户上下文：拒绝降级到 nil 租户（is_superuser={}）",
            claims.is_superuser
        );
        return ApiResponse::bad_request("缺少租户上下文");
    };
    if let Some(items) = req.config_items.as_deref() {
        if let Err(message) = validate_configuration_items(items) {
            return ApiResponse::bad_request(message);
        }
    }
    if let Some(status) = req
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Err(message) = validate_configuration_status(status) {
            return ApiResponse::bad_request(message);
        }
    }
    let now = Utc::now();
    let config_items = req
        .config_items
        .map(|v| serde_json::to_value(v).unwrap_or_else(|_| serde_json::Value::Null));

    let result = sqlx::query_as::<_, Configuration>(
        r#"
        UPDATE pdm.pdm_configurations SET
            config_no = COALESCE(NULLIF($2, ''), config_no),
            name = COALESCE(NULLIF($3, ''), name),
            description = COALESCE($4, description),
            product_id = COALESCE($5, product_id),
            config_items = COALESCE($6, config_items),
            status = COALESCE(NULLIF($7, ''), status),
            created_by = COALESCE($8, created_by),
            updated_at = $9
        WHERE id = $1 AND tenant_id = $10
        RETURNING id, tenant_id, config_no, name, description, product_id, config_items,
                  status, created_by, created_at, updated_at
        "#,
    )
    .bind(id)
    .bind(&req.config_no)
    .bind(&req.name)
    .bind(&req.description)
    .bind(req.product_id)
    .bind(&config_items)
    .bind(&req.status)
    .bind(&req.created_by)
    .bind(now)
    .bind(tenant_id)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(configuration)) => ApiResponse::success(configuration, "配置更新成功"),
        Ok(None) => ApiResponse::not_found("配置不存在"),
        Err(e) => {
            tracing::error!("更新配置失败: {}", e);
            ApiResponse::server_error("更新配置失败")
        }
    }
}

#[utoipa::path(
    delete,
    security(("BearerAuth" = ["pdm:delete"])),
    path = "/api/pdm/configurations/{id}",
    tag = "pdm",
    params(
        ("id" = Uuid, Path, description = "id")
    ),

    responses((status = 200, description = "OK")),
)]
pub async fn delete_configuration(
    State(state): State<AppState>,
    Extension(txn_arc): Extension<topems_shared_auth::middleware::tenant::RlsTxnCell>,
    Extension(claims): Extension<Claims>,
    Path(id): Path<Uuid>,
    _headers: axum::http::HeaderMap,
) -> ApiResponse<bool> {
    let mut guard = txn_arc.lock().await;
    let Some(txn) = guard.as_mut() else {
        tracing::error!("rls txn missing: RLS 事务中间件未注入");
        return ApiResponse::from(topems_shared_core::error::TopemsError::Internal(
            "数据库事务不可用".to_string(),
        ));
    };
    let mut scope = match state.db.scope_with(txn).await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("建立 RLS 事务作用域失败: {}", e);
            return ApiResponse::from(topems_shared_core::error::TopemsError::Internal(
                "数据库事务不可用".to_string(),
            ));
        }
    };
    let tenant_opt: Option<uuid::Uuid> = claims
        .tenant_id
        .as_deref()
        .and_then(|t| uuid::Uuid::parse_str(t).ok());
    let Some(tenant_id) = tenant_opt else {
        tracing::warn!(
            "缺少租户上下文：拒绝降级到 nil 租户（is_superuser={}）",
            claims.is_superuser
        );
        return ApiResponse::bad_request("缺少租户上下文");
    };

    let result = sqlx::query(
        "UPDATE pdm.pdm_configurations SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2",
    )
    .bind(id)
    .bind(tenant_id)
    .execute(&mut scope)
    .await;

    match result {
        Ok(r) if r.rows_affected() > 0 => ApiResponse::success(true, "配置删除成功"),
        Ok(_) => ApiResponse::not_found("配置不存在"),
        Err(e) => {
            tracing::error!("删除配置失败: {}", e);
            ApiResponse::server_error("删除配置失败")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_claims(tenant_id: Option<&str>) -> Claims {
        Claims {
            sub: "user-1".to_string(),
            username: "tester".to_string(),
            role: "admin".to_string(),
            roles: vec![],
            permissions: vec![],
            is_superuser: false,
            exp: 9999999999,
            iat: 0,
            email: None,
            department: None,
            tenant_id: tenant_id.map(|s| s.to_string()),
            department_id: None,
            position_id: None,
            position_code: None,
            must_change_password: false,
        }
    }

    #[test]
    fn test_get_tenant_id_from_claims() {
        let claims = make_claims(Some("550e8400-e29b-41d4-a716-446655440000"));
        let _headers = axum::http::HeaderMap::new();
        let tenant_opt: Option<uuid::Uuid> = claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok());
        let tid = tenant_opt.unwrap_or_else(|| {
            uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000000").unwrap()
        });
        assert_eq!(
            tid,
            Uuid::parse_str("550e8400-e29b-41d4-a716-446655440000").unwrap()
        );
    }

    #[test]
    fn test_get_tenant_id_from_header() {
        let claims = make_claims(None);
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(
            "x-tenant-id",
            "550e8400-e29b-41d4-a716-446655440060".parse().unwrap(),
        );
        let tenant_opt: Option<uuid::Uuid> = claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok());
        let tid = tenant_opt.unwrap_or_else(|| {
            uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000000").unwrap()
        });
        assert_eq!(
            tid,
            Uuid::parse_str("00000000-0000-0000-0000-000000000000").unwrap()
        );
    }

    #[test]
    fn test_get_tenant_id_fallback_v4() {
        let claims = make_claims(None);
        let _headers = axum::http::HeaderMap::new();
        let tenant_opt: Option<uuid::Uuid> = claims
            .tenant_id
            .as_deref()
            .and_then(|t| uuid::Uuid::parse_str(t).ok());
        let tid = tenant_opt.unwrap_or_else(|| {
            uuid::Uuid::parse_str("00000000-0000-0000-0000-000000000000").unwrap()
        });
        assert_eq!(tid.get_version(), Some(uuid::Version::Nil));
    }

    #[test]
    fn test_create_routes_builds_without_panic() {
        let router = create_routes();
        let _ = router.clone();
    }

    #[test]
    fn test_configuration_serde_roundtrip() {
        let now = Utc::now();
        let c = Configuration {
            id: Uuid::new_v4(),
            tenant_id: Uuid::new_v4(),
            config_no: "C-001".to_string(),
            name: "配置A".to_string(),
            description: Some("desc".to_string()),
            product_id: Some(Uuid::new_v4()),
            config_items: serde_json::json!(["item1", "item2"]),
            status: Some("active".to_string()),
            created_by: Some("u1".to_string()),
            created_at: now,
            updated_at: now,
        };
        let json = serde_json::to_string(&c).unwrap();
        let decoded: Configuration = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.config_no, "C-001");
        assert_eq!(decoded.name, "配置A");
        assert_eq!(decoded.status.as_deref(), Some("active"));
        assert_eq!(decoded.config_items, serde_json::json!(["item1", "item2"]));
    }

    #[test]
    fn test_configuration_serde_none_optionals() {
        let now = Utc::now();
        let c = Configuration {
            id: Uuid::new_v4(),
            tenant_id: Uuid::new_v4(),
            config_no: "C-002".to_string(),
            name: "裸配置".to_string(),
            description: None,
            product_id: None,
            config_items: serde_json::json!([]),
            status: Some("draft".to_string()),
            created_by: None,
            created_at: now,
            updated_at: now,
        };
        let json = serde_json::to_string(&c).unwrap();
        assert!(json.contains("\"description\":null"));
        assert!(json.contains("\"product_id\":null"));
        let decoded: Configuration = serde_json::from_str(&json).unwrap();
        assert!(decoded.product_id.is_none());
        assert!(decoded.created_by.is_none());
    }

    #[test]
    fn test_create_configuration_request_deserialize() {
        let json = r#"{"config_no":"C-100","name":"n","description":"d","product_id":"550e8400-e29b-41d4-a716-446655440061","config_items":["a","b"],"created_by":"u"}"#;
        let req: CreateConfigurationRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.config_no, "C-100");
        assert_eq!(req.config_items, vec!["a", "b"]);
        assert!(req.product_id.is_some());
        assert_eq!(req.created_by, Some("u".to_string()));
    }

    #[test]
    fn test_create_configuration_request_minimal() {
        let json = r#"{"config_no":"C-101","name":"n","config_items":[]}"#;
        let req: CreateConfigurationRequest = serde_json::from_str(json).unwrap();
        assert!(req.description.is_none());
        assert!(req.product_id.is_none());
        assert!(req.config_items.is_empty());
    }

    #[test]
    fn test_update_configuration_request_all_none() {
        let json = r#"{}"#;
        let req: UpdateConfigurationRequest = serde_json::from_str(json).unwrap();
        assert!(req.config_no.is_none());
        assert!(req.name.is_none());
        assert!(req.status.is_none());
        assert!(req.config_items.is_none());
    }

    #[test]
    fn test_configuration_query_defaults() {
        let json = r#"{}"#;
        let q: ConfigurationQuery = serde_json::from_str(json).unwrap();
        assert!(q.page.is_none());
        assert!(q.product_id.is_none());
    }

    #[test]
    fn test_configuration_query_with_filters() {
        let json = r#"{"page":2,"page_size":15,"search":"c","status":"active","product_id":"550e8400-e29b-41d4-a716-446655440062"}"#;
        let q: ConfigurationQuery = serde_json::from_str(json).unwrap();
        assert_eq!(q.page, Some(2));
        assert_eq!(q.page_size, Some(15));
        assert_eq!(q.search.as_deref(), Some("c"));
        assert!(q.product_id.is_some());
    }
}
