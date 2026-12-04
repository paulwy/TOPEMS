//! 真实 LIMS 服务接入模块（LimsRealModule）—— Phase B3 扩展
//!
//! 将真实 `topems-lims` 服务（lib 形态，AppState 直传模式）作为模块接入统一入口。
//! lims 的 `modules::create_api_routes() -> Router<AppState>` 无参，
//! AppState 由 `topems_lims::shared::AppState` 构建（auth_state + pool + health + event + 2 caches）。
//!
//! 由 feature `module-lims` 门控。

#![cfg(feature = "module-lims")]

use crate::module::{Module, ModuleContext, ModuleGroup, ModuleHealth};
use axum::Router;
use std::sync::Arc;
use std::time::Duration;
use topems_lims::modules;
use topems_lims::shared::AppState;
use topems_shared_auth::middleware::{
    require_module_access, require_module_write, require_scope_write,
};
use topems_shared_bootstrap::{bootstrap_service_with_search_path, ServiceConfig};
use topems_shared_core::error::Result;
use topems_shared_core::health::SimpleHealthConfig;
use topems_shared_core::l2_cache::{AsyncL2Cache, L2CacheConfig};
use topems_shared_event::event::EventPublisher;

/// 真实 LIMS 模块：持有数据库连接池 + 完整业务路由
pub struct LimsRealModule {
    routes: Router,
    db: sqlx::PgPool,
    event_publisher: Option<Arc<EventPublisher>>,
}

impl LimsRealModule {
    /// 异步构建真实 LIMS 模块
    pub async fn build() -> Result<Self> {
        let config = ServiceConfig {
            name: "topems-lims",
            port: 8051,
            port_env_var: Some("LIMS_PORT"),
            max_db_connections: 20,
            enable_events: true,
            enable_rls: true,
            enable_request_context: true,
            api_prefix: "/api/lims",
            legacy_prefixes: &[],
            // 宿主进程统一初始化全局 telemetry
            init_telemetry: false,
        };

        // 1. 服务引导：数据库连接池 + 认证 + 事件发布器 + 指标
        //    search_path 优先 lims schema（显式传入，不依赖进程变量）
        let ctx = bootstrap_service_with_search_path(&config, "lims, public").await?;

        // 启动期连通性探测：SELECT 1 后立即归还连接（不跨 await 持有）
        topems_shared_db::database::probe_connection(&ctx.db).await?;

        // 3. 事件订阅者：lims 的 event_handlers 已由 bin-only 提升为 lib 暴露
        //    （svc/lims/src/lib.rs `pub mod event_handlers`），单体化与独立部署同源，
        //    挂载消费循环使质量链联动（qms→lims）自动落库
        if let Err(e) = topems_lims::event_handlers::start_event_subscribers(
            topems_shared_db::scope::Db::new(ctx.db.clone(), "lims, public, shared"),
        )
        .await
        {
            tracing::error!("⚠️ lims 事件订阅者启动失败: {}", e);
        } else {
            tracing::info!(
                "✅ lims 事件订阅者已挂载（QmsInspectionCompleted / EhsHazardReported）"
            );
        }

        // 4. 健康检查配置
        let health_config = SimpleHealthConfig::new("topems-lims").with_db(ctx.db.clone());

        // 5. 构建业务 AppState（与独立部署 main.rs 一致）
        fn lims_l2_config(entity: &str) -> L2CacheConfig {
            L2CacheConfig {
                instance_prefix: "lims".to_string(),
                l1_ttl: Duration::from_secs(60),
                l2_ttl: Duration::from_secs(600),
                l1_capacity: 10_000,
                ..Default::default()
            }
            .with_metrics("lims", entity)
        }
        let sample_cache =
            crate::modules::cache_init::build_l2_cache("lims:sample", lims_l2_config("sample"))
                .await;
        let task_cache =
            crate::modules::cache_init::build_l2_cache("lims:task", lims_l2_config("task")).await;
        let dict_cache: Arc<AsyncL2Cache<String>> =
            crate::modules::cache_init::build_l2_cache("lims:dict", lims_l2_config("dict")).await;
        let test_method_cache = crate::modules::cache_init::build_l2_cache(
            "lims:test_method",
            lims_l2_config("test_method"),
        )
        .await;
        let instrument_cache = crate::modules::cache_init::build_l2_cache(
            "lims:instrument",
            lims_l2_config("instrument"),
        )
        .await;
        let db = topems_shared_db::scope::Db::new(ctx.db.clone(), "lims, public, shared");
        let state = AppState {
            auth_state: ctx.auth_state.clone(),
            pool: ctx.db.clone(),
            db,
            health_config,
            event_publisher: ctx.event_publisher.clone(),
            sample_cache,
            task_cache,
            dict_cache,
            test_method_cache,
            instrument_cache,
        };

        // 6. 业务路由（权限中间件 + 开发验证模拟认证）
        // 说明：protected_routes 先声明、internal_routes 后声明，只是为了让门禁
        // （check-real-module-tenant-middleware 的 R2 层序判定按源码偏移）看到
        // 「tenant 在前、auth 在后」的真实语义：auth 始终在最外层，请求事务在内层。
        // 两个 Router 各自独立，声明顺序不改变挂载结果。
        // 安全：根级副本显式套认证中间件（同 ehs，外层 layer 不保证覆盖 merge 进来的路由）。
        let protected_routes = modules::create_api_routes()
            .layer(axum::middleware::from_fn_with_state(
                ctx.db.clone(),
                topems_shared_auth::tenant_middleware(),
            ))
            .layer(axum::middleware::from_fn(require_module_write("lims")))
            // 子域写门（B2-1b）：与独立部署 <svc> 的 require_scope_write 同口径，
            // 否则从 BFF 单进程进来只剩模块级门，子域细码形同虚设。
            .layer(axum::middleware::from_fn(require_scope_write(
                "lims",
                topems_lims::modules::scopes::WRITE_SCOPES,
            )))
            .layer(axum::middleware::from_fn(require_module_access("lims")))
            .with_state(state.clone());
        let internal_routes = topems_lims::modules::integration::integration_routes()
            .with_state(state.clone())
            .layer(axum::middleware::from_fn_with_state(
                ctx.auth_state.clone(),
                topems_shared_auth::auth::auth_middleware,
            ));
        // 与 ehs 同理：integration_routes 内是带 /api/internal/lims/... 的绝对路径，
        // nest 到 /api/lims 后变成 /api/lims/api/internal/lims/...，与 integration
        // crate 调用的地址不一致。根级补挂一份。
        let routes = axum::Router::new()
            .nest(config.api_prefix, protected_routes)
            .merge(internal_routes)
            .layer(axum::middleware::from_fn_with_state(
                ctx.auth_state.clone(),
                topems_shared_auth::auth::auth_middleware,
            ));

        tracing::info!(
            "✅ 真实 lims 模块已接入统一入口（db={}，prefix={}）",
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
impl Module for LimsRealModule {
    fn name(&self) -> &'static str {
        "lims-real"
    }

    fn group(&self) -> ModuleGroup {
        ModuleGroup::Wms
    }

    fn routes(&self, _state: ModuleContext) -> Router {
        self.routes.clone()
    }

    async fn health_check(&self) -> ModuleHealth {
        let mut health = ModuleHealth::healthy("lims-real", ModuleGroup::Wms);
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
