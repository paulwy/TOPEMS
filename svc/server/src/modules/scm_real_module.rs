//! 真实 SCM 服务接入模块（ScmRealModule）—— Phase B3 扩展
//!
//! 将真实 `topems-scm` 服务（lib 形态）作为模块接入统一入口。
//! 与 FinanceRealModule / ErpRealModule / QmsRealModule / CrmRealModule / HrmRealModule
//! 相同模式：真实数据库 + 完整业务路由 + 字段加密 + 内存缓存。
//!
//! 由 feature `module-scm` 门控。

#![cfg(feature = "module-scm")]

use crate::module::{Module, ModuleContext, ModuleGroup, ModuleHealth};
use axum::Router;
use std::time::Duration;
use topems_scm::modules::{create_routes, ApiState};
use topems_shared_auth::middleware::{require_module_access, require_scope_write};
use topems_shared_bootstrap::{bootstrap_service_with_search_path, ServiceConfig};
use topems_shared_core::error::Result;
use topems_shared_core::l2_cache::L2CacheConfig;

/// 真实 SCM 模块：持有数据库连接池 + 完整业务路由 + 缓存
pub struct ScmRealModule {
    routes: Router,
    api_state: ApiState,
}

impl ScmRealModule {
    /// 异步构建真实 SCM 模块
    pub async fn build() -> Result<Self> {
        let config = ServiceConfig {
            name: "topems-scm",
            port: 8040,
            port_env_var: Some("SCM_PORT"),
            max_db_connections: 10,
            enable_events: true,
            enable_rls: true,
            enable_request_context: true,
            api_prefix: "/api/scm",
            legacy_prefixes: &[],
            // 宿主进程统一初始化全局 telemetry
            init_telemetry: false,
        };

        // 1. 服务引导：数据库连接池 + 认证 + 事件发布器 + 指标
        //    search_path 优先 scm schema（显式传入，不依赖进程变量）
        let ctx = bootstrap_service_with_search_path(&config, "scm, public, shared").await?;

        // 启动期连通性探测：SELECT 1 后立即归还连接（不跨 await 持有）
        topems_shared_db::database::probe_connection(&ctx.db).await?;

        // 3. 构建业务 ApiState（与独立部署 main.rs 一致）
        let supplier_l2_config = L2CacheConfig {
            instance_prefix: "scm_server_supplier".to_string(),
            l1_ttl: Duration::from_secs(60),
            l2_ttl: Duration::from_secs(300),
            l1_capacity: 10_000,
            ..Default::default()
        };
        let purchase_l2_config = L2CacheConfig {
            instance_prefix: "scm_server_purchase".to_string(),
            l1_ttl: Duration::from_secs(60),
            l2_ttl: Duration::from_secs(120),
            l1_capacity: 10_000,
            ..Default::default()
        };
        let dict_l2_config = L2CacheConfig {
            instance_prefix: "scm_server_dict".to_string(),
            l1_ttl: Duration::from_secs(60),
            l2_ttl: Duration::from_secs(600),
            l1_capacity: 10_000,
            ..Default::default()
        };
        let request_db = crate::modules::request_scope_db(&ctx, "scm, public, shared");
        let state = ApiState {
            db: request_db,
            // 审计落库与健康探针使用原始池（系统通道），不参与请求租户查询。
            system_pool: ctx.db.clone(),
            auth_state: ctx.auth_state.clone(),
            cache: None,
            event_publisher: ctx.event_publisher.clone(),
            supplier_cache: crate::modules::cache_init::build_l2_cache(
                "scm:supplier",
                supplier_l2_config,
            )
            .await,
            purchase_cache: crate::modules::cache_init::build_l2_cache(
                "scm:purchase",
                purchase_l2_config,
            )
            .await,
            dict_cache: crate::modules::cache_init::build_l2_cache("scm:dict", dict_l2_config)
                .await,
        };

        // 4. 业务路由（tenant 中间件 + 权限中间件 + with_state）
        let protected_routes = create_routes()
            .layer(axum::middleware::from_fn_with_state(
                ctx.db.clone(),
                topems_shared_auth::tenant_middleware(),
            ))
            // 子域写门（B2-1b）：与独立部署 <svc> 的 require_scope_write 同口径，
            // 否则从 BFF 单进程进来只剩模块级门，子域细码形同虚设。
            .layer(axum::middleware::from_fn(require_scope_write(
                "scm",
                topems_scm::modules::scopes::WRITE_SCOPES,
            )))
            .layer(axum::middleware::from_fn(require_module_access("scm")))
            .with_state(state.clone());

        // 5. 组装路由：api_prefix + 开发验证模拟认证
        let routes = axum::Router::new()
            .nest(config.api_prefix, protected_routes)
            .layer(axum::middleware::from_fn_with_state(
                ctx.auth_state.clone(),
                topems_shared_auth::auth::auth_middleware,
            ));

        tracing::info!(
            "✅ 真实 scm 模块已接入统一入口（db={}，prefix={}）",
            state.db.stats().size,
            config.api_prefix
        );

        Ok(Self {
            routes,
            api_state: state,
        })
    }
}

#[async_trait::async_trait]
impl Module for ScmRealModule {
    fn name(&self) -> &'static str {
        "scm-real"
    }

    fn group(&self) -> ModuleGroup {
        ModuleGroup::Erp
    }

    fn routes(&self, _state: ModuleContext) -> Router {
        self.routes.clone()
    }

    async fn health_check(&self) -> ModuleHealth {
        let mut health = ModuleHealth::healthy("scm-real", ModuleGroup::Erp);
        let db_ok = self.api_state.db.stats().size > 0;
        health.dependencies.push(crate::module::DependencyHealth {
            name: "PostgreSQL",
            healthy: db_ok,
            detail: format!("连接池大小 {}", self.api_state.db.stats().size),
        });
        if self.api_state.event_publisher.is_some() {
            health.dependencies.push(crate::module::DependencyHealth {
                name: "EventBus",
                healthy: true,
                detail: "事件发布器已创建".to_string(),
            });
        }
        health
    }
}
