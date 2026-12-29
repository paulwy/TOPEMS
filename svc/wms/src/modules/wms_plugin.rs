use axum::{extract::State, routing::get, Router};
use serde::{Deserialize, Serialize};
use topems_shared_boundary::only_own_schema_query;

use crate::modules::ApiState;
use topems_shared_core::{response::ApiResponse, TopemsError};

/// 插件信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginInfo {
    pub code: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub runtime_url: String,
    pub permissions: Vec<PermissionDef>,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub navigation_config: Option<serde_json::Value>,
    #[serde(default)]
    pub category: Option<String>,
}

/// 权限定义
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionDef {
    pub code: String,
    pub name: String,
    pub resource_type: String,
    pub action: String,
}

/// `core_permissions` 里 wms 真实存在的码域：资源 → 中文名 → 该资源实际有的动作。
///
/// 原实现手写 17 条，多数码在库里根本不存在（`wms:warehouse:write`、
/// `wms:stocktake:approve`、`wms:inbound_order:read`…），真码是 `wms:warehouse:create`、
/// `wms:inbound:read` 这类四段式；而且这段只出现在 `/api/plugins/info`，
/// `auto_register_to_core` 注册时带的是 `permissions: vec![]` —— 两边各说一套。
const WMS_PERMISSION_MATRIX: &[(&str, &str, &[&str])] = &[
    ("warehouse", "仓库", &["read", "create", "update", "delete"]),
    ("location", "库位", &["read", "create", "update", "delete"]),
    ("inventory", "库存", &["read", "create", "update", "delete"]),
    ("inventory_threshold", "库存阈值", &["read", "write"]),
    ("inbound", "入库单", &["read", "create", "update", "delete"]),
    (
        "outbound",
        "出库单",
        &["read", "create", "update", "delete"],
    ),
    ("stocktake", "盘点", &["read", "create", "update", "delete"]),
    ("transfer", "调拨", &["read", "create", "update", "delete"]),
    (
        "replenishment",
        "智能补货",
        &["read", "create", "update", "delete"],
    ),
    ("batch", "批次", &["read", "create", "update", "delete"]),
    (
        "serial_number",
        "序列号",
        &["read", "create", "update", "delete"],
    ),
    ("alert", "库存预警", &["read", "write"]),
    ("sync", "数据同步", &["read", "write"]),
];

fn action_label(action: &str) -> &'static str {
    match action {
        "read" => "查看",
        "create" => "新增",
        "update" => "编辑",
        "delete" => "删除",
        "write" => "管理",
        _ => "操作",
    }
}

/// 插件对外声明的权限清单（`/api/plugins/info` 与自动注册共用一份，避免两处漂移）。
fn plugin_permissions() -> Vec<PermissionDef> {
    WMS_PERMISSION_MATRIX
        .iter()
        .flat_map(|(resource, label, actions)| {
            actions.iter().map(move |action| PermissionDef {
                code: format!("wms:{resource}:{action}"),
                name: format!("{}{}", action_label(action), label),
                resource_type: (*resource).to_string(),
                action: (*action).to_string(),
            })
        })
        .collect()
}

/// 获取插件信息
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/plugins/info",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "wms_plugin"
)]
pub async fn get_plugin_info() -> ApiResponse<PluginInfo> {
    let runtime_url =
        std::env::var("RUNTIME_URL").unwrap_or_else(|_| "http://localhost:8041".to_string());
    let info = PluginInfo {
        code: "wms".to_string(),
        name: "仓储管理".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        description: "WMS 仓储管理系统，包含仓库管理、库存管理、入库管理、出库管理、库位管理、库存盘点、库存调拨等模块".to_string(),
        runtime_url,
        permissions: plugin_permissions(),
        dependencies: vec!["scm".to_string()],
        navigation_config: Some(serde_json::json!([
            {"code": "wms-inventory", "label": "库存管理", "path": "/wms/inventory", "icon": "Warehouse", "order": 10, "group": "business"},
            {"code": "wms-inbound", "label": "入库管理", "path": "/wms/inbound", "icon": "ArrowDownCircle", "order": 20, "group": "business"},
            {"code": "wms-outbound", "label": "出库管理", "path": "/wms/outbound", "icon": "ArrowUpCircle", "order": 30, "group": "business"}
        ])),
        category: Some("manufacturing".to_string()),
    };
    ApiResponse::success(info, "Plugin info")
}

/// 插件健康检查
///
/// 注意：本端点挂在 **public 路由**（`main.rs` 的 `public_routes`），该路由不挂
/// `tenant_middleware`，因此**拿不到 `RlsTxnCell`**。原实现声明了
/// `Extension(txn_arc): Extension<RlsTxnCell>`，public 链路上这个 extension 永远不存在，
/// axum 直接 500（Missing request extension）—— 健康检查恒失败。
/// 这里改用 `Db::scope_system()` 自开系统作用域（不依赖租户上下文）。
#[utoipa::path(
    get,
    security(("BearerAuth" = ["wms:read"])),
    path = "/api/plugins/health",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "wms_plugin"
)]
pub async fn plugin_health_check(State(state): State<ApiState>) -> ApiResponse<()> {
    let db = crate::shared::scope::wms_db(&state.db);
    let mut scope = match db.scope_system().await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::warn!("Database scope error: {}", e);
            return ApiResponse::from(TopemsError::ServiceUnavailable(
                "Database error".to_string(),
            ));
        }
    };
    match sqlx::query(only_own_schema_query!("wms", "SELECT 1"))
        .execute(&mut scope)
        .await
    {
        Ok(_) => ApiResponse::success((), "Healthy"),
        Err(e) => ApiResponse::from({
            tracing::warn!("Database error: {}", e);
            TopemsError::ServiceUnavailable("Database error".to_string())
        }),
    }
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .route("/api/plugins/info", get(get_plugin_info))
        .route("/api/plugins/health", get(plugin_health_check))
}

/// 启动时自动注册到统一核心。
///
/// 入参是 `main.rs` 读到的 `CORE_URL`。原实现把它命名为 `_core_url` 直接丢弃，
/// 改读 `PLUGIN_REGISTRY_URL`（默认 `http://localhost:8096`）—— 部署时只配了
/// `CORE_URL` 的服务会静默往一个不存在的地址注册。现在以入参优先、env 兜底。
pub async fn auto_register_to_core(core_url: Option<&str>) {
    let core_url = core_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var("PLUGIN_REGISTRY_URL")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "http://localhost:8096".to_string());
    let runtime_url =
        std::env::var("RUNTIME_URL").unwrap_or_else(|_| "http://localhost:8041".to_string());

    let info = PluginInfo {
        code: "wms".to_string(),
        name: "仓储管理".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        description: "WMS 仓储管理系统".to_string(),
        runtime_url,
        permissions: plugin_permissions(),
        dependencies: vec!["scm".to_string()],
        navigation_config: Some(serde_json::json!([
            {"code": "wms-inventory", "label": "库存管理", "path": "/wms/inventory", "icon": "Warehouse", "order": 10, "group": "business"},
            {"code": "wms-inbound", "label": "入库管理", "path": "/wms/inbound", "icon": "ArrowDownCircle", "order": 20, "group": "business"},
            {"code": "wms-outbound", "label": "出库管理", "path": "/wms/outbound", "icon": "ArrowUpCircle", "order": 30, "group": "business"}
        ])),
        category: Some("manufacturing".to_string()),
    };

    let client = topems_shared_core::shared_http_client();
    let url = format!("{}/dev/runtime/wms/register", core_url);

    let token = std::env::var("PLUGIN_REGISTRATION_TOKEN").unwrap_or_default();
    let mut request = client.post(&url).json(&info);
    if !token.is_empty() {
        request = request.header("X-Plugin-Token", &token);
    }
    match request.send().await {
        Ok(response) => {
            if response.status().is_success() {
                tracing::info!(
                    "[WMS Plugin] Successfully registered to core at {}",
                    core_url
                );
            } else {
                tracing::warn!(
                    "[WMS Plugin] Failed to register to core: {}",
                    response.status()
                );
            }
        }
        Err(e) => {
            tracing::warn!(
                "[WMS Plugin] Failed to connect to core at {}: {}",
                core_url,
                e
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 棘轮：对外声明的权限码必须是「wms:资源:动作」四段式、动作在白名单内，
    /// 且每个资源都得有 read（否则前端菜单/角色配置拿不到可选项）。
    #[test]
    fn plugin_permissions_codes_are_well_formed() {
        let perms = plugin_permissions();
        assert!(!perms.is_empty(), "权限清单不能为空");
        const ALLOWED_ACTIONS: &[&str] = &["read", "create", "update", "delete", "write"];
        for p in &perms {
            let parts: Vec<&str> = p.code.split(':').collect();
            assert_eq!(parts.len(), 3, "权限码格式错误：{}", p.code);
            assert_eq!(parts[0], "wms", "权限码模块名错误：{}", p.code);
            assert_eq!(parts[1], p.resource_type, "资源与码不一致：{}", p.code);
            assert_eq!(parts[2], p.action, "动作与码不一致：{}", p.code);
            assert!(
                ALLOWED_ACTIONS.contains(&p.action.as_str()),
                "动作不在白名单：{}",
                p.code
            );
        }
        for (resource, _, actions) in WMS_PERMISSION_MATRIX {
            assert!(
                perms
                    .iter()
                    .any(|p| p.resource_type == *resource && p.action == "read"),
                "{resource} 缺少 read 权限"
            );
            assert!(!actions.is_empty(), "{resource} 未声明任何动作");
        }
    }

    #[test]
    fn plugin_permissions_have_no_duplicates() {
        let perms = plugin_permissions();
        let mut codes: Vec<&str> = perms.iter().map(|p| p.code.as_str()).collect();
        codes.sort_unstable();
        let before = codes.len();
        codes.dedup();
        assert_eq!(before, codes.len(), "权限清单存在重复码");
    }

    #[test]
    fn test_plugin_info_serialization() {
        let info = PluginInfo {
            code: "wms".to_string(),
            name: "仓储管理".to_string(),
            version: "1.0.0".to_string(),
            description: "WMS 仓储管理系统".to_string(),
            runtime_url: "http://localhost:8041".to_string(),
            permissions: vec![PermissionDef {
                code: "wms:warehouse:read".to_string(),
                name: "查看仓库".to_string(),
                resource_type: "warehouse".to_string(),
                action: "read".to_string(),
            }],
            dependencies: vec!["core".to_string()],
            navigation_config: Some(serde_json::json!({"menu": "wms"})),
            category: Some("warehouse".to_string()),
        };
        let json = serde_json::to_value(&info).unwrap();
        assert_eq!(json["code"], "wms");
        assert_eq!(json["name"], "仓储管理");
        assert_eq!(json["version"], "1.0.0");
        assert_eq!(json["description"], "WMS 仓储管理系统");
        assert_eq!(json["runtime_url"], "http://localhost:8041");
        assert_eq!(json["permissions"][0]["code"], "wms:warehouse:read");
        assert_eq!(json["dependencies"][0], "core");
        assert_eq!(json["category"], "warehouse");
    }

    #[test]
    fn test_plugin_info_minimal() {
        let info = PluginInfo {
            code: "wms".to_string(),
            name: "仓储管理".to_string(),
            version: "1.0.0".to_string(),
            description: "WMS 仓储管理系统".to_string(),
            runtime_url: "http://localhost:8041".to_string(),
            permissions: vec![],
            dependencies: vec![],
            navigation_config: None,
            category: None,
        };
        let json = serde_json::to_value(&info).unwrap();
        assert_eq!(json["code"], "wms");
        assert!(json["permissions"].as_array().unwrap().is_empty());
        assert!(json["dependencies"].as_array().unwrap().is_empty());
        assert!(json["navigation_config"].is_null());
        assert!(json["category"].is_null());
    }

    #[test]
    fn test_plugin_info_clone() {
        let info = PluginInfo {
            code: "wms".to_string(),
            name: "仓储管理".to_string(),
            version: "1.0.0".to_string(),
            description: "WMS 仓储管理系统".to_string(),
            runtime_url: "http://localhost:8041".to_string(),
            permissions: vec![],
            dependencies: vec![],
            navigation_config: None,
            category: None,
        };
        let cloned = info.clone();
        assert_eq!(info.code, cloned.code);
        assert_eq!(info.name, cloned.name);
        assert_eq!(info.version, cloned.version);
    }

    #[test]
    fn test_plugin_info_deserialize() {
        let json = r#"{
            "code": "wms",
            "name": "仓储管理",
            "version": "2.0.0",
            "description": "WMS 系统",
            "runtime_url": "http://localhost:8041",
            "permissions": [
                {
                    "code": "wms:inventory:read",
                    "name": "查看库存",
                    "resource_type": "inventory",
                    "action": "read"
                }
            ],
            "dependencies": ["core", "iam"],
            "category": "warehouse"
        }"#;
        let info: PluginInfo = serde_json::from_str(json).unwrap();
        assert_eq!(info.code, "wms");
        assert_eq!(info.name, "仓储管理");
        assert_eq!(info.version, "2.0.0");
        assert_eq!(info.permissions.len(), 1);
        assert_eq!(info.permissions[0].code, "wms:inventory:read");
        assert_eq!(info.dependencies.len(), 2);
        assert_eq!(info.dependencies[0], "core");
        assert_eq!(info.dependencies[1], "iam");
        assert_eq!(info.category.as_deref(), Some("warehouse"));
    }

    #[test]
    fn test_permission_def_serialization() {
        let perm = PermissionDef {
            code: "wms:warehouse:write".to_string(),
            name: "管理仓库".to_string(),
            resource_type: "warehouse".to_string(),
            action: "write".to_string(),
        };
        let json = serde_json::to_value(&perm).unwrap();
        assert_eq!(json["code"], "wms:warehouse:write");
        assert_eq!(json["name"], "管理仓库");
        assert_eq!(json["resource_type"], "warehouse");
        assert_eq!(json["action"], "write");
    }

    #[test]
    fn test_permission_def_clone() {
        let perm = PermissionDef {
            code: "wms:inventory:write".to_string(),
            name: "管理库存".to_string(),
            resource_type: "inventory".to_string(),
            action: "write".to_string(),
        };
        let cloned = perm.clone();
        assert_eq!(perm.code, cloned.code);
        assert_eq!(perm.name, cloned.name);
        assert_eq!(perm.resource_type, cloned.resource_type);
        assert_eq!(perm.action, cloned.action);
    }

    #[test]
    fn test_permission_def_deserialize() {
        let json = r#"{
            "code": "wms:order:read",
            "name": "查看订单",
            "resource_type": "order",
            "action": "read"
        }"#;
        let perm: PermissionDef = serde_json::from_str(json).unwrap();
        assert_eq!(perm.code, "wms:order:read");
        assert_eq!(perm.name, "查看订单");
        assert_eq!(perm.resource_type, "order");
        assert_eq!(perm.action, "read");
    }
}
