//! 真实 RD 服务接入模块（RdRealModule）—— feature flag 控制
//!
//! 将真实 `topems-rd` 服务（lib 形态）作为模块接入统一入口。
//! rd 路由使用自定义 `modules::ApiState`（db/auth_state/config/metrics/start_time/event_publisher）。
//!
//! 由 feature `module-rd` 门控（默认启用，核心业务域）。

#![cfg(feature = "module-rd")]

use crate::module::{Module, ModuleContext, ModuleGroup, ModuleHealth};
use axum::Router;
use std::sync::Arc;
use topems_rd::modules::{create_routes, ApiState};
use topems_shared_auth::middleware::{
    require_module_access, require_module_write, require_permission, require_scope_write,
};
use topems_shared_bootstrap::{bootstrap_service_with_search_path, ServiceConfig};
use topems_shared_core::error::{Result, TopemsError};
use topems_shared_event::event::EventPublisher;

/// 真实 RD 模块：持有数据库连接池 + 完整业务路由
pub struct RdRealModule {
    routes: Router,
    db: sqlx::PgPool,
    event_publisher: Option<Arc<EventPublisher>>,
}

impl RdRealModule {
    /// 异步构建真实 RD 模块
    pub async fn build() -> Result<Self> {
        let config = ServiceConfig {
            name: "topems-rd",
            port: 8053,
            port_env_var: Some("RD_PORT"),
            max_db_connections: 10,
            enable_events: true,
            enable_rls: true,
            enable_request_context: true,
            api_prefix: "/api/rd",
            legacy_prefixes: &["/api/core/rd/v1"],
            // 宿主进程统一初始化全局 telemetry
            init_telemetry: false,
        };

        // 1. 服务引导：数据库连接池 + 认证 + 事件发布器 + 指标
        //    rd 业务表位于 rs schema（显式传入，不依赖进程变量）
        let ctx = bootstrap_service_with_search_path(&config, "rs, public").await?;

        // 启动期连通性探测：SELECT 1 后立即归还连接（不跨 await 持有）
        topems_shared_db::database::probe_connection(&ctx.db).await?;

        // 3. 构建业务 ApiState（与独立部署 main.rs 一致）
        let config_app = topems_shared_core::config::Config::load()
            .await
            .map_err(|e| TopemsError::internal("RD 配置加载失败", e))?;
        let request_db = crate::modules::request_scope_db(&ctx, "rs, public, shared");
        let api_state = ApiState {
            db: request_db,
            // 审计落库与健康探针使用原始池（系统通道），不参与请求租户查询。
            system_pool: ctx.db.clone(),
            auth_state: ctx.auth_state.clone(),
            config: config_app,
            metrics: ctx.metrics.clone(),
            start_time: ctx.start_time,
            event_publisher: ctx.event_publisher.clone(),
        };

        // 4. 业务路由（权限中间件 + 开发验证模拟认证）
        // 模块门只负责「能进 rd + 读」；其余写仍要求 rd:admin。
        // 配方写单独拆出，改判细粒度码 rd:formula:write（与 svc/rd 独立入口一致）。
        let protected_routes = create_routes()
            // 子域写门（B2-1b）：与独立部署 <svc> 的 require_scope_write 同口径，
            // 否则从 BFF 单进程进来只剩模块级门，子域细码形同虚设。
            .layer(axum::middleware::from_fn(require_scope_write(
                "rd",
                topems_rd::modules::scopes::WRITE_SCOPES,
            )))
            .layer(axum::middleware::from_fn(require_module_access("rd")))
            .layer(axum::middleware::from_fn(require_module_write("rd")))
            .with_state(api_state.clone())
            .layer(axum::middleware::from_fn_with_state(
                ctx.db.clone(),
                topems_shared_auth::tenant_middleware(),
            ))
            // 该 Router 在 protected_routes 层化之后 merge，只带自己的守卫。
            .merge(
                topems_rd::modules::formula::create_write_routes()
                    .layer(axum::middleware::from_fn(require_module_access("rd")))
                    .layer(axum::middleware::from_fn(require_permission(
                        "rd:formula:write",
                    )))
                    .with_state(api_state)
                    .layer(axum::middleware::from_fn_with_state(
                        ctx.db.clone(),
                        topems_shared_auth::tenant_middleware(),
                    )),
            );
        let routes = axum::Router::new()
            .nest(config.api_prefix, protected_routes)
            .layer(axum::middleware::from_fn_with_state(
                ctx.auth_state.clone(),
                topems_shared_auth::auth::auth_middleware,
            ));

        tracing::info!(
            "✅ 真实 rd 模块已接入统一入口（db={}，prefix={}）",
            ctx.db.size(),
            config.api_prefix
        );

        Ok(Self {
            routes,
            db: ctx.db.clone(),
            event_publisher: ctx.event_publisher.clone(),
        })
    }
}

#[async_trait::async_trait]
impl Module for RdRealModule {
    fn name(&self) -> &'static str {
        "rd-real"
    }

    fn group(&self) -> ModuleGroup {
        ModuleGroup::Wms
    }

    fn routes(&self, _state: ModuleContext) -> Router {
        self.routes.clone()
    }

    async fn health_check(&self) -> ModuleHealth {
        let mut health = ModuleHealth::healthy("rd-real", ModuleGroup::Wms);
        let db_ok = self.db.size() > 0;
        health.dependencies.push(crate::module::DependencyHealth {
            name: "PostgreSQL",
            healthy: db_ok,
            detail: format!("连接池大小 {}", self.db.size()),
        });
        if self.event_publisher.is_some() {
            health.dependencies.push(crate::module::DependencyHealth {
                name: "EventBus",
                healthy: true,
                detail: "事件发布器已创建".to_string(),
            });
        }
        health
    }
}
