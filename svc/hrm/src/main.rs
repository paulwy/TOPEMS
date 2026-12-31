// [2026-12-31] ci-heavy：7 个 self-hosted job 迁离 docker service 容器（改宿主 PG18 / redis-server），
// 本行注释仅用于把 heavy/db/rust/hrm 长跑作业拉起来验证这次迁移，可随时删除。
mod models;
mod services;

mod event_handlers;
pub mod modules;
mod shared;

use anyhow::Result;
use std::sync::Arc;
use std::time::Duration;
use utoipa::OpenApi;

use modules::ApiState;
use topems_shared_auth::middleware::{require_module_access, require_scope_write};
use topems_shared_bootstrap::{
    bootstrap_service_with_search_path, build_application, create_health_state,
    create_standard_health_routes, run, ServiceConfig,
};
use topems_shared_core::config::enhanced::RedisConfig;
use topems_shared_core::config::CacheConfig;
use topems_shared_core::l2_cache::{AsyncL2Cache, L2CacheConfig};
use topems_shared_db::scope::Db;
use topems_shared_event::redis::{CacheService, RedisCacheService, RedisPool as RedisPoolTrait};

#[tokio::main]
async fn main() -> Result<()> {
    let config = ServiceConfig {
        name: "topems-hrm",
        port: 8020,
        port_env_var: Some("HRM_PORT"),
        max_db_connections: 10,
        enable_events: true,
        api_prefix: "/api/hrm",
        legacy_prefixes: &["/api/core/hrm/v1"],
        ..Default::default()
    };

    let ctx = bootstrap_service_with_search_path(&config, "hrm, public, shared").await?;

    let cache = init_cache().await;
    tracing::info!("🗄️ 缓存服务初始化完成");

    let encryption = topems_shared_auth::security::init_encryption_from_env();
    tracing::info!("🔐 字段加密服务初始化完成");

    // 多级缓存初始化（L1: moka 进程内缓存 + L2: Redis 分布式缓存）
    let l2_config = L2CacheConfig {
        instance_prefix: "hrm".to_string(),
        l1_ttl: Duration::from_secs(60),
        l2_ttl: Duration::from_secs(3600),
        l1_capacity: 10_000,
        ..Default::default()
    }
    .with_metrics("hrm", "employee");
    let redis_url = std::env::var("REDIS_URL").ok();
    let employee_cache = match AsyncL2Cache::try_new(l2_config, redis_url.as_deref()).await {
        Ok(cache) => {
            if cache.has_l2() {
                tracing::info!("💾 多级缓存初始化完成（HRM，L1+L2 Redis 已启用）");
            } else {
                tracing::info!("💾 多级缓存初始化完成（HRM，纯 L1 模式，Redis 未配置）");
            }
            Arc::new(cache)
        }
        Err((cache, warn)) => {
            tracing::warn!("💾 多级缓存初始化降级（HRM）: {}", warn);
            Arc::new(cache)
        }
    };

    if let Err(e) =
        event_handlers::start_event_subscribers(ctx.db.clone(), employee_cache.clone()).await
    {
        tracing::warn!("⚠️ HRM 事件订阅者启动失败: {}", e);
    }

    let api_state = ApiState {
        // 请求链路统一走受守卫的 Db；handler 复用 tenant_middleware 注入的请求事务。
        db: Db::new(ctx.db.clone(), "hrm, public, shared")
            .deny_request_own_txn()
            .deny_request_tenant_scope(),
        // 审计落库（hrm.audit_logs 仅系统通道）与健康探针使用原始池，不参与请求租户查询。
        system_pool: ctx.db.clone(),
        auth_state: ctx.auth_state.clone(),
        metrics: ctx.metrics.clone(),
        start_time: ctx.start_time,
        cache,
        encryption: Arc::new(encryption),
        event_publisher: ctx.event_publisher.clone(),
        employee_cache,
    };

    // 标准健康检查路由（使用 BootstrapAppState）
    let health_state = create_health_state(&ctx, &config);
    let public_routes = create_standard_health_routes(health_state);

    // 企业通讯录目录：JWT（build_application 统一挂载）+ 租户即可读，不要求 hrm 模块权限。
    // 必须在下方三层模块中间件之后 merge，使 directory 路由不继承 require_module_access
    // 与 require_scope_write；directory 自带 tenant_middleware 注入 RLS 事务。
    let directory_routes =
        modules::directory::create_routes().layer(axum::middleware::from_fn_with_state(
            ctx.db.clone(),
            topems_shared_auth::tenant_middleware(),
        ));

    // 业务路由
    let protected_routes = modules::create_routes()
        .layer(axum::middleware::from_fn_with_state(
            ctx.db.clone(),
            topems_shared_auth::tenant_middleware(),
        ))
        // 模块门只负责「能进 hrm + 读」（hrm: 前缀任一码）；写仍要求 hrm:admin，
        // 保持改前「无 hrm:admin 不能写」的实际效果，避免 hrm:read 角色提权。
        .layer(axum::middleware::from_fn(require_scope_write(
            "hrm",
            modules::scopes::WRITE_SCOPES,
        )))
        .layer(axum::middleware::from_fn(require_module_access("hrm")))
        .merge(directory_routes)
        .with_state(api_state);

    // OpenAPI 文档
    let openapi_json = Some(
        serde_json::to_string_pretty(&modules::openapi::ApiDoc::openapi()).unwrap_or_else(|e| {
            tracing::error!("Failed to serialize OpenAPI spec: {}", e);
            "{}".to_string()
        }),
    );

    let app = build_application(&ctx, &config, public_routes, protected_routes, openapi_json);

    // 启动时自动注册到统一核心
    let core_url = std::env::var("CORE_URL").ok();
    tokio::spawn(async move {
        modules::hrm_plugin::auto_register_to_core(core_url.as_deref()).await;
    });

    // D6：事件发布重试后台任务——周期扫描 Redis ZSET 到期项重发，成功 ZREM。
    // hrm 的 EventType 总线事件（HrmEmployeeCreated/HrmPayrollPosted/CacheInvalidated）为 typed 通道；
    // MDM 主数据事件走独立 master_data stream（自有消费组重试），不在此重建。
    {
        let publisher = ctx.event_publisher.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(15));
            loop {
                tick.tick().await;
                if let Some(ref publisher) = publisher {
                    topems_shared_event::event::commit_retry::run_relay(
                        "hrm",
                        publisher,
                        |_et: &str, _eid: uuid::Uuid| async move { None },
                    )
                    .await;
                }
            }
        });
    }

    run(app).await
}

async fn init_cache() -> Arc<dyn CacheService + Send + Sync> {
    match std::env::var("REDIS_URL") {
        Ok(_) => {
            let redis_config = RedisConfig::default();
            match RedisPoolTrait::new(&redis_config).await {
                Ok(pool) => {
                    tracing::info!("✅ 使用 Redis 缓存");
                    Arc::new(RedisCacheService::new(Arc::new(pool)))
                }
                Err(e) => {
                    tracing::warn!("⚠️ Redis 连接失败，回退到内存缓存: {}", e);
                    let cache_config = CacheConfig::default();
                    Arc::new(topems_shared_event::cache::InMemoryCache::new(cache_config))
                }
            }
        }
        Err(_) => {
            tracing::info!("⚠️ REDIS_URL 未设置，使用内存缓存");
            let cache_config = CacheConfig::default();
            Arc::new(topems_shared_event::cache::InMemoryCache::new(cache_config))
        }
    }
}
