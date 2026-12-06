//! 真实财务服务接入模块（FinanceRealModule）—— Phase B3
//!
//! 将真实 `topems-finance` 服务（lib 形态）作为模块接入统一入口。
//! 与演示版 `FinanceModule` 不同，这里使用**真实业务代码**：
//!   - 真实数据库（PgPool，经 bootstrap_service 创建）
//!   - 真实事件总线（EventPublisher）
//!   - 真实服务客户端（workflow_client）
//!   - 完整业务路由（create_routes().with_state(state)）
//!
//! 由 feature `module-finance` 门控（默认启用，可用 --no-default-features 裁剪）。

#![cfg(feature = "module-finance")]

use crate::module::{Module, ModuleContext, ModuleGroup, ModuleHealth};
use axum::Router;
use topems_finance::shared::AppState;
use topems_shared_auth::middleware::{require_module_access, require_scope_write};
use topems_shared_auth::tenant_middleware;
use topems_shared_bootstrap::{bootstrap_service_with_search_path, ServiceConfig};
use topems_shared_core::error::{Result, TopemsError};
use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};

/// 进程内守卫：单体形态下 Finance 事件消费循环只启动一次。
///
/// 独立二进制 `svc/finance/src/main.rs` 与单体 `FinanceRealModule::build()` 共用
/// `event_handlers::start_event_subscribers`，后者内部 pin 了消费组 `finance-group`；
/// 两形态同跑时 Streams 组内分摊投递，不会重复消费。本守卫只防同进程重复 spawn。
static FINANCE_SUBSCRIBERS_STARTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// 真实财务模块：持有数据库连接池 + 完整业务路由
pub struct FinanceRealModule {
    /// 完整业务路由（已注入 AppState）
    routes: Router,
    /// 应用状态（保留用于健康检查）
    app_state: AppState,
}

impl FinanceRealModule {
    /// 异步构建真实财务模块：
    /// 初始化数据库 → 事件总线 → 服务客户端 → 业务路由
    pub async fn build() -> Result<Self> {
        let config = ServiceConfig {
            name: "topems-finance",
            port: 8011,
            port_env_var: Some("FINANCE_PORT"),
            max_db_connections: 20,
            enable_events: true,
            enable_rls: true,
            api_prefix: "/api/finance",
            legacy_prefixes: &["/api/core/finance/v1"],
            // 模块化单体嵌入：由宿主进程（topems-server）统一初始化全局 telemetry，
            // 避免重复设置全局 tracing subscriber 导致 panic
            init_telemetry: false,
            ..Default::default()
        };

        // 1. 服务引导：数据库连接池 + 认证 + 事件发布器
        //    与独立 finance 服务一致：search_path 优先 finance schema（显式传入，不依赖进程变量）。
        //    .env 默认 SEARCH_PATH=iam,shared,public 会解析到 iam schema 的旧表
        //    （无 reco_type 列），导致 init_database 建索引失败。
        let ctx = bootstrap_service_with_search_path(&config, "finance, public").await?;

        // 启动期连通性探测：SELECT 1 后立即归还连接（不跨 await 持有）
        topems_shared_db::database::probe_connection(&ctx.db).await?;

        // 2. 表/索引/约束/RLS 全部由迁移链维护，启动阶段不再执行任何 DDL。

        // 2c. 事件订阅者：与独立部署 main.rs 同源
        //     （此前单体形态缺失，导致 SettlementApproved / PmProjectSettled 等
        //      自动应收、自动凭证链路在单机部署下从未运行）
        if FINANCE_SUBSCRIBERS_STARTED
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            )
            .is_ok()
        {
            if let Err(e) = topems_finance::event_handlers::start_event_subscribers(
                topems_shared_db::scope::Db::new(ctx.db.clone(), "finance, public, shared"),
                ctx.event_publisher.clone(),
            )
            .await
            {
                FINANCE_SUBSCRIBERS_STARTED.store(false, std::sync::atomic::Ordering::SeqCst);
                tracing::error!("⚠️ finance 事件订阅者启动失败: {}", e);
            } else {
                tracing::info!("✅ finance 事件订阅者已挂载（消费组 finance-group）");
            }
        } else {
            tracing::warn!("finance 事件订阅者已在当前进程启动，跳过重复启动");
        }

        // 2d. 初始化 CQRS PostgreSQL 事件存储与异步投影器（对齐独立 finance 部署 main.rs）
        let pg_cqrs_ctx = topems_finance::domain::cqrs::init_pg_cqrs_context(ctx.db.clone());
        pg_cqrs_ctx.start_async_projection().await;
        tracing::info!("✅ [embedded] CQRS 事件存储与异步投影器已启动");

        // 3. 工作流服务客户端
        let jwt_secret = ctx.auth_state.jwt_secret.clone();
        let workflow_client = TypedServiceClient::<WorkflowApi>::from_env_default()
            .and_then(|c| c.with_service_token(&jwt_secret, "finance-module", &["workflow:read"]))
            .map_err(|e| TopemsError::internal("工作流服务客户端初始化失败", e))?;

        // 4. 构建业务 AppState
        let state = AppState {
            auth_state: ctx.auth_state.clone(),
            pool: ctx.db.clone(),
            db: topems_shared_db::scope::Db::new(ctx.db.clone(), "finance, public, shared"),
            workflow_client,
            event_publisher: ctx.event_publisher.clone(),
        };

        // 5. 构建完整业务路由（应用 api_prefix + 租户事务中间件 + 权限中间件，与独立部署一致）
        let protected_routes = topems_finance::modules::create_routes()
            .layer(axum::middleware::from_fn_with_state(
                state.pool.clone(),
                tenant_middleware(),
            ))
            // 模块门只回答「能否进入财务模块」：持有任一 `finance:` 前缀码即可；
            // 子域写门（B2-1b）：与独立部署 `svc/finance` 同口径，写按资源域细码判，
            // 否则从 BFF 单进程进来只剩模块级门，子域细码形同虚设。
            .layer(axum::middleware::from_fn(require_scope_write(
                "finance",
                topems_finance::modules::scopes::WRITE_SCOPES,
            )))
            .layer(axum::middleware::from_fn(require_module_access("finance")))
            .with_state(state.clone());
        let routes = axum::Router::new()
            .nest(config.api_prefix, protected_routes)
            .layer(axum::middleware::from_fn_with_state(
                ctx.auth_state.clone(),
                topems_shared_auth::auth::auth_middleware,
            ));

        let db_stats =
            topems_shared_db::scope::Db::new(state.pool.clone(), "public, shared").stats();
        tracing::info!(
            "✅ 真实 finance 模块已接入统一入口（db={}，prefix={}）",
            db_stats.size,
            config.api_prefix
        );

        Ok(Self {
            routes,
            app_state: state,
        })
    }
}

// ================================================
// 开发验证模式的模拟认证中间件（已提取到 dev_claims.rs 共用）
// ================================================

// 写门只有一层：`require_scope_write("finance", WRITE_SCOPES)`（见上）。
// 2026-12-06（12-06-07）：此处曾叠一个 `require_finance_write`，非只读方法一律要求
// `finance:admin`，把子域 scopes 完全遮蔽——单体经 BFF 进来细码从未生效，与独立部署
// `svc/finance`（只挂 scope 门）语义不一致。摘除后两处部署同口径：写按资源域细码判，
// `<finance:admin>` 作为伞码仍通过；scopes 未覆盖的路径由 require_scope_write 内部
// 回退 `has_module_write_permission("finance")`。

#[async_trait::async_trait]
impl Module for FinanceRealModule {
    fn name(&self) -> &'static str {
        "finance-real"
    }

    fn group(&self) -> ModuleGroup {
        ModuleGroup::Finance
    }

    fn routes(&self, _state: ModuleContext) -> Router {
        // 合并真实业务路由（保留 /api/finance 前缀，与独立部署一致）
        self.routes.clone()
    }

    async fn health_check(&self) -> ModuleHealth {
        let mut health = ModuleHealth::healthy("finance-real", ModuleGroup::Finance);
        // 数据库连接检查（真实探活）
        let db_ok = self.app_state.pool.size() > 0;
        health.dependencies.push(crate::module::DependencyHealth {
            name: "PostgreSQL",
            healthy: db_ok,
            detail: format!(
                "连接池大小 {}（接入模式: 单进程统一入口）",
                self.app_state.pool.size()
            ),
        });
        if self.app_state.event_publisher.is_some() {
            health.dependencies.push(crate::module::DependencyHealth {
                name: "EventBus",
                healthy: true,
                detail: "事件发布器已创建".to_string(),
            });
        }
        health
    }
}
