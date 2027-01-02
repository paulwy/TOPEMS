use axum::{
    body::Body,
    extract::{Path, Request, State},
    http::{HeaderName, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::sync::{Arc, RwLock};
use topems_shared_db::ScopedTxn;
use utoipa::ToSchema;

use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiVersion {
    pub version: String,
    pub status: VersionStatus,
    pub deprecated_since: Option<String>,
    pub sunset_date: Option<String>,
    pub message: Option<String>,
    pub migration_guide: Option<String>,
    pub changes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
pub enum VersionStatus {
    Active,
    Deprecated,
    Sunset,
}

impl Display for VersionStatus {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            VersionStatus::Active => f.write_str("active"),
            VersionStatus::Deprecated => f.write_str("deprecated"),
            VersionStatus::Sunset => f.write_str("sunset"),
        }
    }
}

impl From<String> for VersionStatus {
    fn from(s: String) -> Self {
        match s.as_str() {
            "deprecated" => VersionStatus::Deprecated,
            "sunset" => VersionStatus::Sunset,
            _ => VersionStatus::Active,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VersionConfig {
    pub current_version: String,
    pub default_version: String,
    pub versions: HashMap<String, ApiVersion>,
    pub enabled: bool,
}

impl Default for VersionConfig {
    fn default() -> Self {
        let mut versions = HashMap::new();
        versions.insert(
            "v1".to_string(),
            ApiVersion {
                version: "v1".to_string(),
                status: VersionStatus::Active,
                deprecated_since: None,
                sunset_date: None,
                message: None,
                migration_guide: None,
                changes: None,
            },
        );

        Self {
            current_version: "v1".to_string(),
            default_version: "v1".to_string(),
            versions,
            enabled: true,
        }
    }
}

impl VersionConfig {
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn with_current_version(mut self, version: &str) -> Self {
        self.current_version = version.to_string();
        self
    }

    pub fn with_default_version(mut self, version: &str) -> Self {
        self.default_version = version.to_string();
        self
    }

    pub fn add_version(mut self, version: &str, api_version: ApiVersion) -> Self {
        self.versions.insert(version.to_string(), api_version);
        self
    }

    pub fn add_deprecated_version(
        mut self,
        version: &str,
        deprecated_since: &str,
        sunset_date: &str,
        message: &str,
        migration_guide: Option<&str>,
        changes: Option<&str>,
    ) -> Self {
        self.versions.insert(
            version.to_string(),
            ApiVersion {
                version: version.to_string(),
                status: VersionStatus::Deprecated,
                deprecated_since: Some(deprecated_since.to_string()),
                sunset_date: Some(sunset_date.to_string()),
                message: Some(message.to_string()),
                migration_guide: migration_guide.map(|s| s.to_string()),
                changes: changes.map(|s| s.to_string()),
            },
        );
        self
    }

    pub fn get_version(&self, version: &str) -> Option<&ApiVersion> {
        self.versions.get(version)
    }

    pub fn is_version_supported(&self, version: &str) -> bool {
        self.versions.contains_key(version)
    }

    pub fn is_version_deprecated(&self, version: &str) -> bool {
        self.versions
            .get(version)
            .map(|v| v.status == VersionStatus::Deprecated)
            .unwrap_or(false)
    }

    pub fn is_version_sunset(&self, version: &str) -> bool {
        self.versions
            .get(version)
            .map(|v| v.status == VersionStatus::Sunset)
            .unwrap_or(false)
    }

    pub async fn load_from_db(&mut self, scope: &mut ScopedTxn<'_>) -> Result<(), sqlx::Error> {
        let configs: Vec<ApiVersionConfigRecord> =
            sqlx::query_as("SELECT id, version, status, deprecated_since, sunset_date, message, migration_guide, changes, is_current, is_default, created_at, updated_at, deleted_at FROM public.core_api_version_configs WHERE deleted_at IS NULL")
                .fetch_all(&mut *scope)
                .await?;

        self.versions.clear();
        for config in configs {
            self.versions.insert(
                config.version.clone(),
                ApiVersion {
                    version: config.version,
                    status: config.status.into(),
                    deprecated_since: config.deprecated_since,
                    sunset_date: config.sunset_date.map(|d| d.to_string()),
                    message: config.message,
                    migration_guide: config.migration_guide,
                    changes: config.changes,
                },
            );
        }

        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct VersionMiddleware {
    config: Arc<RwLock<VersionConfig>>,
}

impl VersionMiddleware {
    pub fn new(config: VersionConfig) -> Self {
        Self {
            config: Arc::new(RwLock::new(config)),
        }
    }

    pub fn config(&self) -> Option<std::sync::RwLockReadGuard<'_, VersionConfig>> {
        match self.config.read() {
            Ok(guard) => Some(guard),
            Err(e) => {
                tracing::error!("Version config RwLock poisoned: {}", e);
                None
            }
        }
    }

    pub fn update_config(&self, config: VersionConfig) {
        if let Ok(mut guard) = self.config.write() {
            *guard = config;
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ApiVersionConfigRecord {
    pub id: uuid::Uuid,
    pub version: String,
    pub status: String,
    pub deprecated_since: Option<String>,
    pub sunset_date: Option<NaiveDate>,
    pub message: Option<String>,
    pub migration_guide: Option<String>,
    pub changes: Option<String>,
    pub is_current: bool,
    pub is_default: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateVersionRequest {
    pub version: String,
    pub status: VersionStatus,
    pub deprecated_since: Option<String>,
    pub sunset_date: Option<String>,
    pub message: Option<String>,
    pub migration_guide: Option<String>,
    pub changes: Option<String>,
    pub is_current: Option<bool>,
    pub is_default: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateVersionStatusRequest {
    pub status: VersionStatus,
    pub deprecated_since: Option<String>,
    pub sunset_date: Option<String>,
    pub message: Option<String>,
    pub migration_guide: Option<String>,
    pub changes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionStatistics {
    pub total_versions: i64,
    pub active_versions: i64,
    pub deprecated_versions: i64,
    pub sunset_versions: i64,
    pub current_version: String,
    pub default_version: String,
    pub oldest_version: Option<String>,
    pub newest_version: Option<String>,
}

const ACCEPT_VERSION_HEADER: &str = "accept-version";
const API_VERSION_HEADER: &str = "api-version";
const DEPRECATION_HEADER: &str = "deprecation";
const SUNSET_HEADER: &str = "sunset";
const LINK_HEADER: &str = "link";
const WARNING_HEADER: &str = "warning";

fn extract_version_from_header(req: &Request) -> Option<String> {
    req.headers()
        .get(ACCEPT_VERSION_HEADER)
        .and_then(|h| h.to_str().ok())
        .map(|s| s.trim().to_string())
}

fn extract_version_from_query(req: &Request) -> Option<String> {
    req.uri().query().and_then(|query| {
        url::form_urlencoded::parse(query.as_bytes())
            .find(|(k, _)| k == "version")
            .map(|(_, v)| v.to_string())
    })
}

fn extract_version(req: &Request, config: &VersionConfig) -> String {
    extract_version_from_header(req)
        .or_else(|| extract_version_from_query(req))
        .unwrap_or_else(|| config.default_version.clone())
}

fn add_version_headers(response: &mut Response, version: &str, api_version: &ApiVersion) {
    let headers = response.headers_mut();

    if let Ok(value) = HeaderValue::from_str(version) {
        headers.insert(HeaderName::from_static(API_VERSION_HEADER), value);
    }

    if let Ok(value) = HeaderValue::from_str(&api_version.status.to_string()) {
        headers.insert(HeaderName::from_static("api-version-status"), value);
    }

    match api_version.status {
        VersionStatus::Deprecated => {
            if let Some(deprecated_since) = &api_version.deprecated_since {
                if let Ok(value) = HeaderValue::from_str(deprecated_since) {
                    headers.insert(HeaderName::from_static(DEPRECATION_HEADER), value);
                }
            }

            if let Some(sunset_date) = &api_version.sunset_date {
                if let Ok(value) = HeaderValue::from_str(sunset_date) {
                    headers.insert(HeaderName::from_static(SUNSET_HEADER), value);
                }
            }

            let mut warning_parts = vec![
                format!("299 - \"Deprecated API version {}\"", version),
                "Please upgrade to the latest version".to_string(),
            ];

            if let Some(sunset_date) = &api_version.sunset_date {
                warning_parts.push(format!("Sunset date: {}", sunset_date));
            }

            let warning = warning_parts.join(". ");
            if let Ok(value) = HeaderValue::from_str(&warning) {
                headers.insert(HeaderName::from_static(WARNING_HEADER), value);
            }

            if let Some(migration_guide) = &api_version.migration_guide {
                let link_header = format!(
                    "<{}>; rel=\"deprecation\"; type=\"text/html\"; title=\"Migration Guide\"",
                    migration_guide
                );
                if let Ok(value) = HeaderValue::from_str(&link_header) {
                    headers.insert(HeaderName::from_static(LINK_HEADER), value);
                }
            }

            if let Some(message) = &api_version.message {
                if let Ok(value) = HeaderValue::from_str(message) {
                    headers.insert(HeaderName::from_static("api-deprecation-message"), value);
                }
            }

            if let Some(changes) = &api_version.changes {
                if let Ok(value) = HeaderValue::from_str(changes) {
                    headers.insert(HeaderName::from_static("api-changes"), value);
                }
            }
        }
        VersionStatus::Sunset => {
            let warning = format!(
                "410 - \"API version {} has been sunset\". Please upgrade to the latest version.",
                version
            );
            if let Ok(value) = HeaderValue::from_str(&warning) {
                headers.insert(HeaderName::from_static(WARNING_HEADER), value);
            }
        }
        VersionStatus::Active => {}
    }
}

pub async fn versioning_middleware(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let config = match state.versioning_middleware.config() {
        Some(guard) => guard.clone(),
        None => {
            tracing::error!("Version config unavailable, skipping version check");
            return next.run(req).await;
        }
    };

    if !config.enabled {
        return next.run(req).await;
    }

    let requested_version = extract_version(&req, &config);

    if config.is_version_sunset(&requested_version) {
        tracing::warn!(
            "Sunset API version requested: version={}, path={}",
            requested_version,
            req.uri().path()
        );

        let api_version = match config.get_version(&requested_version) {
            Some(v) => v,
            None => {
                tracing::error!(
                    "Version marked as sunset but not found in config: {}",
                    requested_version
                );
                return next.run(req).await;
            }
        };
        let body = serde_json::json!({
            "success": false,
            "message": format!("API版本 {} 已停用，请升级到最新版本 {}", requested_version, config.current_version),
            "code": 410,
            "data": null,
            "deprecated_since": api_version.deprecated_since.as_deref().unwrap_or(""),
            "sunset_date": api_version.sunset_date.as_deref().unwrap_or(""),
            "migration_guide": api_version.migration_guide.as_deref().unwrap_or(""),
            "changes": api_version.changes.as_deref().unwrap_or(""),
            "suggested_version": config.current_version
        });

        let mut response = (
            StatusCode::GONE,
            [(axum::http::header::CONTENT_TYPE, "application/json")],
            match serde_json::to_string(&body) {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!("Failed to serialize sunset response: {}", e);
                    r#"{"success":false,"message":"Internal error","code":500}"#.to_string()
                }
            },
        )
            .into_response();

        add_version_headers(&mut response, &requested_version, api_version);
        return response;
    }

    if !config.is_version_supported(&requested_version) {
        tracing::warn!(
            "Unsupported API version requested: version={}, path={}",
            requested_version,
            req.uri().path()
        );

        let body = serde_json::json!({
            "success": false,
            "message": format!("不支持的API版本 {}", requested_version),
            "code": 400,
            "data": null,
            "supported_versions": config.versions.keys().cloned().collect::<Vec<_>>(),
            "current_version": config.current_version,
            "default_version": config.default_version
        });

        let response = (
            StatusCode::BAD_REQUEST,
            [(axum::http::header::CONTENT_TYPE, "application/json")],
            match serde_json::to_string(&body) {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!("Failed to serialize error response: {}", e);
                    r#"{"success":false,"message":"Internal error","code":500}"#.to_string()
                }
            },
        )
            .into_response();

        return response;
    }

    if config.is_version_deprecated(&requested_version) {
        tracing::warn!(
            "Deprecated API version requested: version={}, path={}",
            requested_version,
            req.uri().path()
        );
    }

    let api_version = match config.get_version(&requested_version) {
        Some(v) => v,
        None => {
            tracing::error!(
                "Version marked as supported but not found in config: {}",
                requested_version
            );
            return next.run(req).await;
        }
    };

    let mut response = next.run(req).await;
    add_version_headers(&mut response, &requested_version, api_version);
    response
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/versions",
    tag = "OpenAPI-Backfill",
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn list_versions(
    State(state): State<AppState>,
) -> Json<crate::CoreResponse<Vec<ApiVersionConfigRecord>>> {
    tracing::info!("[Versioning] Listing all API versions");

    let mut scope = match state.db.scope_read_system().await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Versioning] 打开平台只读作用域失败: {}", e);
            return Json(crate::CoreResponse::error(&format!(
                "Failed to open platform read scope: {}",
                e
            )));
        }
    };

    let result = sqlx::query_as("SELECT id, version, status, deprecated_since, sunset_date, message, migration_guide, changes, is_current, is_default, created_at, updated_at, deleted_at FROM public.core_api_version_configs ORDER BY version")
        .fetch_all(&mut scope)
        .await;

    match result {
        Ok(versions) => Json(crate::CoreResponse::success(versions, "Versions retrieved")),
        Err(e) => {
            tracing::error!("[Versioning] Failed to list versions: {}", e);
            Json(crate::CoreResponse::error(&format!(
                "Failed to list versions: {}",
                e
            )))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["doc:read"])),
    path = "/api/core/versions/{version}",
    tag = "Core",
    params(
        ("version" = String, Path, description = "version"),
    ),
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_version(
    State(state): State<AppState>,
    Path(version): Path<String>,
) -> Json<crate::CoreResponse<Option<ApiVersionConfigRecord>>> {
    tracing::info!("[Versioning] Getting API version: {}", version);

    let mut scope = match state.db.scope_read_system().await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Versioning] 打开平台只读作用域失败: {}", e);
            return Json(crate::CoreResponse::error(&format!(
                "Failed to open platform read scope: {}",
                e
            )));
        }
    };

    let result = sqlx::query_as(
        "SELECT id, version, status, deprecated_since, sunset_date, message, migration_guide, changes, is_current, is_default, created_at, updated_at, deleted_at FROM public.core_api_version_configs WHERE deleted_at IS NULL AND version = $1",
    )
    .bind(&version)
    .fetch_optional(&mut scope)
    .await;

    match result {
        Ok(Some(version)) => Json(crate::CoreResponse::success(Some(version), "Version found")),
        Ok(None) => Json(crate::CoreResponse::success(None, "Version not found")),
        Err(e) => {
            tracing::error!("[Versioning] Failed to get version: {}", e);
            Json(crate::CoreResponse::error(&format!(
                "Failed to get version: {}",
                e
            )))
        }
    }
}

#[utoipa::path(
    post,
    security(("BearerAuth" = ["system:write"])),
    path = "/versions",
    tag = "OpenAPI-Backfill",
    request_body = CreateVersionRequest,
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn create_version(
    State(state): State<AppState>,
    Json(req): Json<CreateVersionRequest>,
) -> Json<crate::CoreResponse<ApiVersionConfigRecord>> {
    tracing::info!("[Versioning] Creating API version: {}", req.version);

    let mut scope = match state.db.scope_system().await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Versioning] 打开平台写作用域失败: {}", e);
            return Json(crate::CoreResponse::error(&format!(
                "Failed to open platform write scope: {}",
                e
            )));
        }
    };

    let is_current = req.is_current.unwrap_or(false);
    let is_default = req.is_default.unwrap_or(false);

    if is_current {
        if let Err(e) = sqlx::query("UPDATE public.core_api_version_configs SET is_current = false")
            .execute(&mut scope)
            .await
        {
            tracing::error!("[Versioning] Failed to update current version: {}", e);
            return Json(crate::CoreResponse::error(&format!(
                "Failed to update current version: {}",
                e
            )));
        }
    }

    if is_default {
        if let Err(e) = sqlx::query("UPDATE public.core_api_version_configs SET is_default = false")
            .execute(&mut scope)
            .await
        {
            tracing::error!("[Versioning] Failed to update default version: {}", e);
            return Json(crate::CoreResponse::error(&format!(
                "Failed to update default version: {}",
                e
            )));
        }
    }

    let result = sqlx::query_as(
        r#"
        INSERT INTO public.core_api_version_configs (version, status, deprecated_since, sunset_date, message, migration_guide, changes, is_current, is_default)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
        RETURNING *;
        "#,
    )
    .bind(&req.version)
    .bind(req.status.to_string())
    .bind(&req.deprecated_since)
    .bind(&req.sunset_date)
    .bind(&req.message)
    .bind(&req.migration_guide)
    .bind(&req.changes)
    .bind(is_current)
    .bind(is_default)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(version) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("[Versioning] 提交平台版本配置失败: {}", e);
                return Json(crate::CoreResponse::error(&format!(
                    "Failed to commit version config: {}",
                    e
                )));
            }
            reload_version_config(&state).await;
            Json(crate::CoreResponse::success(version, "Version created"))
        }
        Err(e) => {
            tracing::error!("[Versioning] Failed to create version: {}", e);
            Json(crate::CoreResponse::error(&format!(
                "Failed to create version: {}",
                e
            )))
        }
    }
}

#[utoipa::path(
    put,
    security(("BearerAuth" = ["doc:write"])),
    request_body = UpdateVersionStatusRequest,
    path = "/api/core/versions/{version}",
    tag = "Core",
    params(
        ("version" = String, Path, description = "version"),
    ),
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn update_version_status(
    State(state): State<AppState>,
    Path(version): Path<String>,
    Json(req): Json<UpdateVersionStatusRequest>,
) -> Json<crate::CoreResponse<ApiVersionConfigRecord>> {
    tracing::info!("[Versioning] Updating API version status: {}", version);

    let mut scope = match state.db.scope_system().await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Versioning] 打开平台写作用域失败: {}", e);
            return Json(crate::CoreResponse::error(&format!(
                "Failed to open platform write scope: {}",
                e
            )));
        }
    };

    let result = sqlx::query_as(
        r#"
        UPDATE public.core_api_version_configs
        SET status = $1, deprecated_since = $2, sunset_date = $3, message = $4, migration_guide = $5, changes = $6, updated_at = CURRENT_TIMESTAMP
        WHERE version = $7
        RETURNING *;
        "#,
    )
    .bind(req.status.to_string())
    .bind(&req.deprecated_since)
    .bind(&req.sunset_date)
    .bind(&req.message)
    .bind(&req.migration_guide)
    .bind(&req.changes)
    .bind(&version)
    .fetch_one(&mut scope)
    .await;

    match result {
        Ok(version) => {
            if let Err(e) = scope.commit().await {
                tracing::error!("[Versioning] 提交平台版本配置失败: {}", e);
                return Json(crate::CoreResponse::error(&format!(
                    "Failed to commit version config: {}",
                    e
                )));
            }
            reload_version_config(&state).await;
            Json(crate::CoreResponse::success(version, "Version updated"))
        }
        Err(e) => {
            tracing::error!("[Versioning] Failed to update version: {}", e);
            Json(crate::CoreResponse::error(&format!(
                "Failed to update version: {}",
                e
            )))
        }
    }
}

// gate: admin-only — 运行时真实门以 routes/mod.rs 对 PUT/DELETE /versions/{version} 的 require_permission("system:write") 为准；本处 utoipa security 的 doc:admin 仅为 OpenAPI 声明，与真实门不一致，契约对齐（改 security 码并重生 spec）另开 PR。
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["doc:admin"])),
    path = "/api/core/versions/{version}",
    tag = "Core",
    params(
        ("version" = String, Path, description = "version"),
    ),
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn delete_version(
    State(state): State<AppState>,
    Path(version): Path<String>,
) -> Json<crate::CoreResponse<bool>> {
    tracing::info!("[Versioning] Deleting API version: {}", version);

    let mut scope = match state.db.scope_system().await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Versioning] 打开平台写作用域失败: {}", e);
            return Json(crate::CoreResponse::error(&format!(
                "Failed to open platform write scope: {}",
                e
            )));
        }
    };

    let result = sqlx::query(
        "UPDATE public.core_api_version_configs SET deleted_at = NOW() WHERE version = $1",
    )
    .bind(&version)
    .execute(&mut scope)
    .await;

    match result {
        Ok(result) => {
            if result.rows_affected() > 0 {
                if let Err(e) = scope.commit().await {
                    tracing::error!("[Versioning] 提交平台版本配置失败: {}", e);
                    return Json(crate::CoreResponse::error(&format!(
                        "Failed to commit version config: {}",
                        e
                    )));
                }
                reload_version_config(&state).await;
                Json(crate::CoreResponse::success(true, "Version deleted"))
            } else {
                Json(crate::CoreResponse::success(false, "Version not found"))
            }
        }
        Err(e) => {
            tracing::error!("[Versioning] Failed to delete version: {}", e);
            Json(crate::CoreResponse::error(&format!(
                "Failed to delete version: {}",
                e
            )))
        }
    }
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["system:read"])),
    path = "/api/core/versions/statistics",
    tag = "Core",
    responses((status = 200, description = "OK"), (status = 500, description = "服务内部错误")),
)]
pub async fn get_version_statistics(
    State(state): State<AppState>,
) -> Json<crate::CoreResponse<VersionStatistics>> {
    tracing::info!("[Versioning] Getting version statistics");

    let mut scope = match state.db.scope_read_system().await {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("[Versioning] 打开平台只读作用域失败: {}", e);
            return Json(crate::CoreResponse::error(&format!(
                "Failed to open platform read scope: {}",
                e
            )));
        }
    };

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM public.core_api_version_configs WHERE deleted_at IS NULL",
    )
    .fetch_one(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "total", "API 版本配置按 0 计");
        0
    });

    let active: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM public.core_api_version_configs WHERE deleted_at IS NULL AND status = 'active'")
            .fetch_one(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, metric = "active", "API 版本配置按 0 计");
                0
            });

    let deprecated: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM public.core_api_version_configs WHERE deleted_at IS NULL AND status = 'deprecated'",
    )
    .fetch_one(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "deprecated", "API 版本配置按 0 计");
        0
    });

    let sunset: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM public.core_api_version_configs WHERE deleted_at IS NULL AND status = 'sunset'")
            .fetch_one(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, metric = "sunset", "API 版本配置按 0 计");
                0
            });

    let current_version: String =
        sqlx::query_scalar("SELECT version FROM public.core_api_version_configs WHERE deleted_at IS NULL AND is_current = true")
            .fetch_one(&mut scope)
            .await
            .unwrap_or_else(|_| "v1".to_string());

    let default_version: String =
        sqlx::query_scalar("SELECT version FROM public.core_api_version_configs WHERE deleted_at IS NULL AND is_default = true")
            .fetch_one(&mut scope)
            .await
            .unwrap_or_else(|_| "v1".to_string());

    let oldest_version: Option<String> = sqlx::query_scalar(
        "SELECT version FROM public.core_api_version_configs WHERE deleted_at IS NULL ORDER BY version ASC LIMIT 1",
    )
    .fetch_optional(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "oldest_version", "API 版本配置按空值返回");
        None
    });

    let newest_version: Option<String> = sqlx::query_scalar(
        "SELECT version FROM public.core_api_version_configs WHERE deleted_at IS NULL ORDER BY version DESC LIMIT 1",
    )
    .fetch_optional(&mut scope)
    .await
    .unwrap_or_else(|e| {
        tracing::warn!(error = %e, metric = "newest_version", "API 版本配置按空值返回");
        None
    });

    let stats = VersionStatistics {
        total_versions: total,
        active_versions: active,
        deprecated_versions: deprecated,
        sunset_versions: sunset,
        current_version,
        default_version,
        oldest_version,
        newest_version,
    };

    Json(crate::CoreResponse::success(stats, "Statistics retrieved"))
}

async fn reload_version_config(state: &AppState) {
    let mut scope = match state.db.scope_read_system().await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::error!("[Versioning] Failed to open platform read scope: {}", e);
            return;
        }
    };
    let mut config = VersionConfig::default();
    if let Err(e) = config.load_from_db(&mut scope).await {
        tracing::error!("[Versioning] Failed to reload version config: {}", e);
        return;
    }

    let current: Option<String> = match sqlx::query_scalar("SELECT version FROM public.core_api_version_configs WHERE deleted_at IS NULL AND is_current = true")
            .fetch_optional(&mut scope)
            .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("[Versioning] 读取当前版本失败，沿用默认配置: {}", e);
            None
        }
    };

    let default: Option<String> =
        sqlx::query_scalar("SELECT version FROM public.core_api_version_configs WHERE deleted_at IS NULL AND is_default = true")
            .fetch_optional(&mut scope)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, metric = "default", "API 版本配置按空值返回");
                None
            });

    if let Some(v) = current {
        config.current_version = v;
    }
    if let Some(v) = default {
        config.default_version = v;
    }
    drop(scope);

    state.versioning_middleware.update_config(config);
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use axum::http::{HeaderValue, Uri};

    fn create_test_request(
        path: &str,
        version_header: Option<&str>,
        version_query: Option<&str>,
    ) -> Request<Body> {
        let uri = if let Some(query) = version_query {
            format!("{}?version={}", path, query)
        } else {
            path.to_string()
        };

        let mut req = Request::builder()
            .uri(Uri::try_from(uri).unwrap_or_else(|e| panic!("invalid uri: {e}")))
            .body(Body::empty())
            .unwrap();

        if let Some(version) = version_header {
            req.headers_mut().insert(
                ACCEPT_VERSION_HEADER,
                HeaderValue::from_str(version).unwrap_or_else(|e| panic!("invalid header: {e}")),
            );
        }

        req
    }

    #[test]
    fn test_version_config_default() {
        let config = VersionConfig::default();
        assert!(config.enabled);
        assert_eq!(config.current_version, "v1");
        assert_eq!(config.default_version, "v1");
        assert!(config.is_version_supported("v1"));
        assert!(!config.is_version_supported("v2"));
    }

    #[test]
    fn test_version_config_add_deprecated() {
        let config = VersionConfig::default().add_deprecated_version(
            "v0",
            "2024-01-01",
            "2024-06-01",
            "Deprecated",
            Some("https://docs.example.com/migration"),
            Some("Removed endpoints"),
        );

        assert!(config.is_version_supported("v0"));
        assert!(config.is_version_deprecated("v0"));
        assert!(!config.is_version_sunset("v0"));
    }

    #[test]
    fn test_extract_version_from_header() {
        let req = create_test_request("/api/test", Some("v2"), None);
        let version = extract_version_from_header(&req);
        assert_eq!(version, Some("v2".to_string()));
    }

    #[test]
    fn test_extract_version_from_query() {
        let req = create_test_request("/api/test", None, Some("v2"));
        let version = extract_version_from_query(&req);
        assert_eq!(version, Some("v2".to_string()));
    }

    #[test]
    fn test_extract_version_header_precedence() {
        let config = VersionConfig::default();
        let req = create_test_request("/api/test", Some("v2"), Some("v1"));
        let version = extract_version(&req, &config);
        assert_eq!(version, "v2");
    }

    #[test]
    fn test_extract_version_default() {
        let config = VersionConfig::default();
        let req = create_test_request("/api/test", None, None);
        let version = extract_version(&req, &config);
        assert_eq!(version, "v1");
    }

    #[test]
    fn test_is_version_supported() {
        let config = VersionConfig::default();
        assert!(config.is_version_supported("v1"));
        assert!(!config.is_version_supported("v2"));
    }

    #[test]
    fn test_is_version_deprecated() {
        let config = VersionConfig::default().add_deprecated_version(
            "v0",
            "2024-01-01",
            "2024-06-01",
            "",
            None,
            None,
        );

        assert!(config.is_version_deprecated("v0"));
        assert!(!config.is_version_deprecated("v1"));
    }

    #[test]
    fn test_version_status_from_string() {
        assert_eq!(
            VersionStatus::from("active".to_string()),
            VersionStatus::Active
        );
        assert_eq!(
            VersionStatus::from("deprecated".to_string()),
            VersionStatus::Deprecated
        );
        assert_eq!(
            VersionStatus::from("sunset".to_string()),
            VersionStatus::Sunset
        );
        assert_eq!(
            VersionStatus::from("unknown".to_string()),
            VersionStatus::Active
        );
    }
}
