use axum::extract::State;
use serde::{Deserialize, Serialize};

use crate::AppState;
use topems_shared_core::{response::ApiResponse, TopemsError};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginInfo {
    pub code: String,
    pub name: String,
    pub version: String,
    pub description: String,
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
pub struct PermissionDef {
    pub code: String,
    pub name: String,
    pub resource_type: String,
    pub action: String,
}

fn get_runtime_url() -> String {
    std::env::var("RUNTIME_URL").unwrap_or_else(|_| "http://localhost:8030".to_string())
}

/// 插件对外声明的权限清单（唯一事实来源）。
///
/// 口径必须与**服务端真实校验**一致：`topems_shared_auth::permission::ModulePermission::parse`
/// 只接受「模块:动作」两段式（`parts.len() != 2` 直接返回 `None`），
/// `require_module_access("mes")` 与各 handler 的 `check_permission` 判定的也正是
/// `mes:read` / `mes:write` / `mes:delete` / `mes:approve` / `mes:admin` 这五个码。
///
/// 三段式资源码（`mes:production_order:read` 之类）本身是合法的、可解析的：
/// `topems_shared_auth::permission::ResourcePermission::parse` 明确支持 3 段（V21.0
/// 向后兼容，scope=All）与 4 段，但它们**由数据库种子与菜单维护**，不由插件运行时声明。
/// 插件运行时只声明模块级码，避免「注册中心的能力清单」与「种子/菜单里的资源码」各维护一套、
/// 出现两份互相漂移的真值。
fn mes_permission_defs() -> Vec<PermissionDef> {
    vec![
        PermissionDef {
            code: "mes:read".to_string(),
            name: "查看制造执行数据".to_string(),
            resource_type: "mes".to_string(),
            action: "read".to_string(),
        },
        PermissionDef {
            code: "mes:write".to_string(),
            name: "维护制造执行数据".to_string(),
            resource_type: "mes".to_string(),
            action: "write".to_string(),
        },
        PermissionDef {
            code: "mes:delete".to_string(),
            name: "删除制造执行数据".to_string(),
            resource_type: "mes".to_string(),
            action: "delete".to_string(),
        },
        PermissionDef {
            code: "mes:approve".to_string(),
            name: "审批制造执行单据".to_string(),
            resource_type: "mes".to_string(),
            action: "approve".to_string(),
        },
        PermissionDef {
            code: "mes:admin".to_string(),
            name: "制造执行模块管理".to_string(),
            resource_type: "mes".to_string(),
            action: "admin".to_string(),
        },
    ]
}

/// 插件元信息（公开探针）：挂载在 `public_routes`，**不经 JWT 中间件**，
/// 由插件注册中心与网关探活直接调用。OpenAPI 里显式写 `security(())`
/// 表示「明确匿名、无认证要求」（缺省是继承全局 security，语义更含糊），
/// 同时该路径登记在 `config/openapi-security-exemptions.json` 的 `public` 段。
#[utoipa::path(
    get,
    path = "/api/plugins/info",
    security(()),
    responses((status = 200, description = "插件元信息（公开探针）")),
    tag = "mes_plugin"
)]
pub async fn get_plugin_info() -> ApiResponse<PluginInfo> {
    let runtime_url = get_runtime_url();
    let info = PluginInfo {
        code: "mes".to_string(),
        name: "制造执行系统".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        description: "MES 生产执行系统，包含生产工单、生产工艺、生产记录、设备管理、工位管理等模块"
            .to_string(),
        permissions: mes_permission_defs(),
        runtime_url,
        dependencies: vec![],
        navigation_config: Some(serde_json::json!([
            {"code": "mes-orders", "label": "生产订单", "path": "/mes/orders", "icon": "ClipboardList", "order": 10, "group": "business"},
            {"code": "mes-workstations", "label": "工位管理", "path": "/mes/workstations", "icon": "Factory", "order": 20, "group": "business"},
            {"code": "mes-equipment", "label": "设备管理", "path": "/mes/equipment", "icon": "Wrench", "order": 30, "group": "business"}
        ])),
        category: Some("manufacturing".to_string()),
    };
    ApiResponse::success(info, "Plugin info")
}

/// 插件健康探针（公开）：同样挂载在 `public_routes`，不经 JWT 中间件，
/// 只校验数据库连通性，不读租户数据。OpenAPI 里显式 `security(())`，
/// 并在 `config/openapi-security-exemptions.json` 的 `public` 段登记。
#[utoipa::path(
    get,
    path = "/api/plugins/health",
    security(()),
    responses(
        (status = 200, description = "插件健康（公开探针）"),
        (status = 503, description = "数据库不可用")
    ),
    tag = "mes_plugin"
)]
pub async fn plugin_health_check(State(state): State<AppState>) -> ApiResponse<()> {
    // 探针只验连通性，不读租户数据；走受守卫句柄的显式系统作用域，不借裸池。
    let mut scope = match state.db.scope_read_system().await {
        Ok(scope) => scope,
        Err(e) => {
            tracing::warn!("Database error: {}", e);
            return ApiResponse::from(TopemsError::ServiceUnavailable(
                "Database error".to_string(),
            ));
        }
    };
    match sqlx::query("SELECT 1").fetch_one(&mut scope).await {
        Ok(_) => ApiResponse::success((), "Healthy"),
        Err(e) => ApiResponse::from({
            tracing::warn!("Database error: {}", e);
            TopemsError::ServiceUnavailable("Database error".to_string())
        }),
    }
}

pub async fn auto_register_to_core(_core_url: Option<&str>) {
    let core_url = std::env::var("PLUGIN_REGISTRY_URL")
        .unwrap_or_else(|_| "http://localhost:8096".to_string());
    let runtime_url = get_runtime_url();

    let info = PluginInfo {
        code: "mes".to_string(),
        name: "制造执行系统".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        // 与 `get_plugin_info()` 保持一致：同一份元信息，只有 permissions 曾在两处各写一套
        description: "MES 生产执行系统，包含生产工单、生产工艺、生产记录、设备管理、工位管理等模块"
            .to_string(),
        // 原来是 `vec![]`：注册中心 `register_plugin` 是逐条 upsert
        // `core.core_plugin_permissions`，报空就等于该插件在权限中心里一条权限都没有。
        permissions: mes_permission_defs(),
        runtime_url,
        dependencies: vec![],
        navigation_config: Some(serde_json::json!([
            {"code": "mes-orders", "label": "生产订单", "path": "/mes/orders", "icon": "ClipboardList", "order": 10, "group": "business"},
            {"code": "mes-workstations", "label": "工位管理", "path": "/mes/workstations", "icon": "Factory", "order": 20, "group": "business"},
            {"code": "mes-equipment", "label": "设备管理", "path": "/mes/equipment", "icon": "Wrench", "order": 30, "group": "business"}
        ])),
        category: Some("manufacturing".to_string()),
    };

    let client = topems_shared_core::shared_http_client();
    let url = format!("{}/dev/runtime/mes/register", core_url);

    let token = std::env::var("PLUGIN_REGISTRATION_TOKEN").unwrap_or_default();
    let mut request = client.post(&url).json(&info);
    if !token.is_empty() {
        request = request.header("X-Plugin-Token", &token);
    }
    match request.send().await {
        Ok(response) => {
            if response.status().is_success() {
                tracing::info!(
                    "[MES Plugin] Successfully registered to core at {}",
                    core_url
                );
            } else {
                tracing::warn!(
                    "[MES Plugin] Failed to register to core: {}",
                    response.status()
                );
            }
        }
        Err(e) => {
            tracing::warn!(
                "[MES Plugin] Failed to connect to core at {}: {}",
                core_url,
                e
            );
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;
    use serde::Serialize;

    fn roundtrip<T: Serialize + DeserializeOwned>(val: &T) {
        let s1 = serde_json::to_string(val).unwrap();
        let v1: serde_json::Value = serde_json::from_str(&s1).unwrap();
        let val2: T = serde_json::from_str(&s1).unwrap();
        let s2 = serde_json::to_string(&val2).unwrap();
        let v2: serde_json::Value = serde_json::from_str(&s2).unwrap();
        assert_eq!(v1, v2);
    }

    #[test]
    fn test_permission_def_roundtrip() {
        let p = PermissionDef {
            code: "mes:order:read".to_string(),
            name: "查看生产订单".to_string(),
            resource_type: "production_order".to_string(),
            action: "read".to_string(),
        };
        roundtrip(&p);
    }

    #[test]
    fn test_plugin_info_roundtrip_some() {
        let info = PluginInfo {
            code: "mes".to_string(),
            name: "制造执行系统".to_string(),
            version: "1.0.0".to_string(),
            description: "MES 模块".to_string(),
            permissions: vec![],
            runtime_url: "http://localhost:8030".to_string(),
            dependencies: vec!["topems-shared".to_string()],
            navigation_config: Some(serde_json::json!({"items": []})),
            category: Some("manufacturing".to_string()),
        };
        roundtrip(&info);
    }

    #[test]
    fn test_plugin_info_roundtrip_none() {
        let info = PluginInfo {
            code: "mes".to_string(),
            name: "制造执行系统".to_string(),
            version: "1.0.0".to_string(),
            description: "MES 模块".to_string(),
            permissions: vec![],
            runtime_url: "http://localhost:8030".to_string(),
            dependencies: vec![],
            navigation_config: None,
            category: None,
        };
        roundtrip(&info);
    }

    /// 权限清单必须能被服务端的 `ModulePermission::parse` 解析，否则注册到权限中心的码
    /// 在 `check_permission` 里一律判为无效（历史上这清单正是 3 段式，9/13 条解析不了）。
    #[test]
    fn permission_defs_are_parseable_module_permissions() {
        use topems_shared_auth::permission::ModulePermission;

        let defs = mes_permission_defs();
        assert!(
            !defs.is_empty(),
            "权限清单不能为空（曾因报空数组导致注册中心无权限记录）"
        );
        assert_eq!(
            defs.len(),
            5,
            "应覆盖 read/write/delete/approve/admin 五个动作"
        );

        let mut codes: Vec<&str> = defs.iter().map(|d| d.code.as_str()).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), defs.len(), "权限码重复：{codes:?}");

        for def in &defs {
            let parsed = ModulePermission::parse(&def.code)
                .unwrap_or_else(|| panic!("权限码无法被 ModulePermission 解析：{}", def.code));
            assert_eq!(
                parsed.to_string(),
                def.code,
                "权限码规范化不一致：{} → {}",
                def.code,
                parsed
            );
            assert_eq!(
                def.resource_type, "mes",
                "resource_type 应为模块码：{}",
                def.code
            );
            assert_eq!(
                def.action,
                parsed.action.as_str(),
                "action 与权限码不一致：{}",
                def.code
            );
        }
    }
}
