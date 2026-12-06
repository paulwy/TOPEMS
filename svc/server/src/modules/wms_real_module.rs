//! 真实 WMS 服务接入模块（WmsRealModule）—— Phase B3 扩展
//!
//! 将真实 `topems-wms` 服务（lib 形态）作为模块接入统一入口。
//! 与 FinanceRealModule / ErpRealModule / QmsRealModule / CrmRealModule / HrmRealModule
//! 相同模式：真实数据库 + 完整业务路由 + 字段加密 + 内存缓存。
//!
//! 由 feature `module-wms` 门控。

#![cfg(feature = "module-wms")]

use crate::module::{Module, ModuleContext, ModuleGroup, ModuleHealth};
use axum::Router;
use std::sync::Arc;
use std::time::Duration;
use topems_shared_auth::middleware::{require_module_access, require_scope_write};
use topems_shared_bootstrap::{bootstrap_service_with_search_path, ServiceConfig};
use topems_shared_core::error::Result;
use topems_shared_core::l2_cache::{AsyncL2Cache, L2CacheConfig};
use topems_unified_core::middleware::tier_gate::{tier_gate_middleware, TierGateConfig};
use topems_unified_core::modules::subscription::PlanTier;
use topems_wms::modules::{create_routes, ApiState};

/// 真实 WMS 模块：持有数据库连接池 + 完整业务路由 + 缓存
pub struct WmsRealModule {
    routes: Router,
    api_state: ApiState,
}

impl WmsRealModule {
    /// 异步构建真实 WMS 模块
    pub async fn build() -> Result<Self> {
        let config = ServiceConfig {
            name: "topems-wms",
            port: 8041,
            port_env_var: Some("WMS_PORT"),
            max_db_connections: 10,
            enable_events: true,
            enable_rls: true,
            enable_request_context: true,
            api_prefix: "/api/wms",
            legacy_prefixes: &[],
            // 宿主进程统一初始化全局 telemetry
            init_telemetry: false,
        };

        // 1. 服务引导：数据库连接池 + 认证 + 事件发布器 + 指标
        //    search_path 优先 wms schema（显式传入，不依赖进程变量）
        let ctx = bootstrap_service_with_search_path(&config, "wms, public, shared").await?;

        // 启动期连通性探测：SELECT 1 后立即归还连接（不跨 await 持有）
        topems_shared_db::database::probe_connection(&ctx.db).await?;

        // 3. 构建业务 ApiState（与独立部署 main.rs 一致）
        let redis_url = std::env::var("REDIS_URL").ok();
        let warehouse_cache = match AsyncL2Cache::try_new(
            L2CacheConfig {
                instance_prefix: "wms".to_string(),
                l1_ttl: Duration::from_secs(60),
                l2_ttl: Duration::from_secs(600),
                l1_capacity: 10_000,
                ..Default::default()
            }
            .with_metrics("wms", "warehouse"),
            redis_url.as_deref(),
        )
        .await
        {
            Ok(c) => Arc::new(c),
            Err((c, _)) => Arc::new(c),
        };
        let inventory_cache = crate::modules::cache_init::build_l2_cache(
            "wms:inventory",
            L2CacheConfig {
                instance_prefix: "wms".to_string(),
                l1_ttl: Duration::from_secs(60),
                l2_ttl: Duration::from_secs(600),
                l1_capacity: 10_000,
                ..Default::default()
            }
            .with_metrics("wms", "inventory"),
        )
        .await;
        let dict_cache = crate::modules::cache_init::build_l2_cache(
            "wms:dict",
            L2CacheConfig {
                instance_prefix: "wms".to_string(),
                l1_ttl: Duration::from_secs(60),
                l2_ttl: Duration::from_secs(600),
                l1_capacity: 10_000,
                ..Default::default()
            }
            .with_metrics("wms", "dict"),
        )
        .await;
        let state = ApiState {
            db: ctx.db.clone(),
            auth_state: ctx.auth_state.clone(),
            metrics: ctx.metrics.clone(),
            start_time: ctx.start_time,
            event_publisher: ctx.event_publisher.clone(),
            warehouse_cache,
            inventory_cache,
            dict_cache,
        };

        // 4. 事件订阅：采购单创建/审批与入库申请事件必须被消费，否则
        //    SCM 转入库只落快照、WMS 入库单永远不生成（BUG-027）。
        if let Err(e) = topems_wms::event_handlers::start_event_subscribers(
            ctx.db.clone(),
            ctx.event_publisher.clone(),
        )
        .await
        {
            tracing::warn!("⚠️ wms 事件订阅者启动失败（不影响路由）: {}", e);
        }

        // 5. 业务路由（tenant 中间件 + 权限中间件 + tier 治理 + with_state）
        let tier_gate_config = Arc::new(TierGateConfig::new("wms", PlanTier::Basic));
        let protected_routes = create_routes()
            .layer(axum::middleware::from_fn_with_state(
                ctx.db.clone(),
                topems_shared_auth::tenant_middleware(),
            ))
            // 子域写门（B2-1b）：与独立部署 <svc> 的 require_scope_write 同口径，
            // 否则从 BFF 单进程进来只剩模块级门，子域细码形同虚设。
            .layer(axum::middleware::from_fn(require_scope_write(
                "wms",
                topems_wms::modules::scopes::WRITE_SCOPES,
            )))
            .layer(axum::middleware::from_fn(require_module_access("wms")))
            .with_state(state.clone())
            // V1.3 tier 治理：WMS 模块要求 Basic 及以上订阅层级
            .layer(axum::middleware::from_fn_with_state(
                tier_gate_config.clone(),
                tier_gate_middleware,
            ))
            .with_state(tier_gate_config);

        // 5. 组装路由：api_prefix + 开发验证模拟认证
        let routes = axum::Router::new()
            .nest(config.api_prefix, protected_routes)
            .layer(axum::middleware::from_fn_with_state(
                ctx.auth_state.clone(),
                topems_shared_auth::auth::auth_middleware,
            ));

        tracing::info!(
            "✅ 真实 wms 模块已接入统一入口（db={}，prefix={}）",
            state.db.size(),
            config.api_prefix
        );

        Ok(Self {
            routes,
            api_state: state,
        })
    }
}

#[async_trait::async_trait]
impl Module for WmsRealModule {
    fn name(&self) -> &'static str {
        "wms-real"
    }

    fn group(&self) -> ModuleGroup {
        ModuleGroup::Wms
    }

    fn routes(&self, _state: ModuleContext) -> Router {
        self.routes.clone()
    }

    async fn health_check(&self) -> ModuleHealth {
        let mut health = ModuleHealth::healthy("wms-real", ModuleGroup::Wms);
        let db_ok = self.api_state.db.size() > 0;
        health.dependencies.push(crate::module::DependencyHealth {
            name: "PostgreSQL",
            healthy: db_ok,
            detail: format!("连接池大小 {}", self.api_state.db.size()),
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
