use axum::{routing::get, Json, Router};
use serde::{Deserialize, Serialize};
use std::env;

use topems_shared_core::health::ServiceHealth;
use topems_shared_core::response::ApiResponse;

use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginInfo {
    pub code: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub deployment: DeploymentInfo,
    pub permissions: Vec<PermissionDef>,
    pub runtime_url: String,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub navigation_config: Option<serde_json::Value>,
    #[serde(default)]
    pub category: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeploymentInfo {
    pub port: u16,
    pub base_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionDef {
    pub code: String,
    pub name: String,
    pub resource_type: String,
    pub action: String,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:read"])),
    path = "/api/plugins/info",
    tag = "plugin",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn get_plugin_info() -> ApiResponse<PluginInfo> {
    let runtime_url = get_runtime_url();
    let plugin_info = PluginInfo {
        code: "monitor".to_string(),
        name: "监控告警".to_string(),
        version: "1.0.0".to_string(),
        description: "Monitor 监控系统 - 告警管理、指标采集".to_string(),
        deployment: DeploymentInfo {
            port: 8095,
            base_path: "/api/monitor".to_string(),
        },
        permissions: vec![
            PermissionDef {
                code: "alerts".to_string(),
                name: "告警管理".to_string(),
                resource_type: "monitor".to_string(),
                action: "read".to_string(),
            },
            PermissionDef {
                code: "metrics".to_string(),
                name: "指标采集".to_string(),
                resource_type: "monitor".to_string(),
                action: "read".to_string(),
            },
            PermissionDef {
                code: "health".to_string(),
                name: "健康检查".to_string(),
                resource_type: "monitor".to_string(),
                action: "read".to_string(),
            },
        ],
        runtime_url,
        dependencies: vec![],
        navigation_config: Some(serde_json::json!([
            {"code": "monitor-system", "label": "系统监控", "path": "/monitor/system", "icon": "Activity", "order": 10, "group": "business"},
            {"code": "monitor-services", "label": "服务监控", "path": "/monitor/services", "icon": "Server", "order": 20, "group": "business"},
            {"code": "monitor-alerts", "label": "告警管理", "path": "/monitor/alerts", "icon": "Bell", "order": 30, "group": "business"}
        ])),
        category: Some("other".to_string()),
    };

    ApiResponse::success(plugin_info, "获取插件信息成功")
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:read"])),
    path = "/api/plugins/health",
    tag = "health",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn plugin_health_check() -> Json<ServiceHealth> {
    Json(topems_shared_core::health::build_health_response(
        "topems-monitor",
        true,
    ))
}

/// GET /plugins/health（校 /api/monitor/plugins/health）—— 模块内挂载点，与插件注册中心 /api/plugins/health 同源。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:metric:read"])),
    path = "/api/monitor/plugins/health",
    tag = "health",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn monitor_plugin_health() -> Json<ServiceHealth> {
    plugin_health_check().await
}

/// GET /plugins/info（校 /api/monitor/plugins/info）—— 模块内挂载点。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["monitor:metric:read"])),
    path = "/api/monitor/plugins/info",
    tag = "monitor_plugin",
    responses(
        (status = 200, description = "OK"),
    ),
)]
pub async fn monitor_plugin_info() -> ApiResponse<PluginInfo> {
    get_plugin_info().await
}

pub fn create_routes() -> Router<AppState> {
    Router::new()
        .route("/plugins/info", get(monitor_plugin_info))
        .route("/plugins/health", get(monitor_plugin_health))
}

/// 获取运行时 URL
fn get_runtime_url() -> String {
    std::env::var("RUNTIME_URL").unwrap_or_else(|_| "http://localhost:8000".to_string())
}

/// 启动时自动注册到统一核心
pub async fn auto_register_to_core(_core_url: Option<&str>) {
    let core_url = std::env::var("PLUGIN_REGISTRY_URL")
        .unwrap_or_else(|_| "http://localhost:8096".to_string());
    let runtime_url = get_runtime_url();

    let info = PluginInfo {
        code: "monitor".to_string(),
        name: "监控告警".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        description: "Monitor 监控系统 - 告警管理、指标采集".to_string(),
        deployment: DeploymentInfo {
            port: 8095,
            base_path: "/api/monitor".to_string(),
        },
        permissions: vec![
            PermissionDef {
                code: "alerts".to_string(),
                name: "告警管理".to_string(),
                resource_type: "monitor".to_string(),
                action: "read".to_string(),
            },
            PermissionDef {
                code: "metrics".to_string(),
                name: "指标采集".to_string(),
                resource_type: "monitor".to_string(),
                action: "read".to_string(),
            },
            PermissionDef {
                code: "health".to_string(),
                name: "健康检查".to_string(),
                resource_type: "monitor".to_string(),
                action: "read".to_string(),
            },
        ],
        runtime_url,
        dependencies: vec![],
        navigation_config: Some(serde_json::json!([
            {"code": "monitor-system", "label": "系统监控", "path": "/monitor/system", "icon": "Activity", "order": 10, "group": "business"},
            {"code": "monitor-services", "label": "服务监控", "path": "/monitor/services", "icon": "Server", "order": 20, "group": "business"},
            {"code": "monitor-alerts", "label": "告警管理", "path": "/monitor/alerts", "icon": "Bell", "order": 30, "group": "business"}
        ])),
        category: Some("other".to_string()),
    };

    let client = topems_shared_core::shared_http_client();
    let url = format!("{}/dev/runtime/monitor/register", core_url);

    let token = std::env::var("PLUGIN_REGISTRATION_TOKEN").unwrap_or_default();
    let mut request = client.post(&url).json(&info);
    if !token.is_empty() {
        request = request.header("X-Plugin-Token", &token);
    }
    match request.send().await {
        Ok(response) => {
            if response.status().is_success() {
                tracing::info!(
                    "[Monitor Plugin] Successfully registered to core at {}",
                    core_url
                );
            } else {
                tracing::warn!(
                    "[Monitor Plugin] Failed to register to core: {}",
                    response.status()
                );
            }
        }
        Err(e) => {
            tracing::warn!(
                "[Monitor Plugin] Failed to connect to core at {}: {}",
                core_url,
                e
            );
        }
    }
}
