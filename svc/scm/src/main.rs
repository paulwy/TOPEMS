mod event_handlers;
mod models;

use topems_scm::modules;

use anyhow::Result;
use axum::{routing::get, Router};
use std::env;
use std::sync::Arc;
use std::time::Duration;
use utoipa::OpenApi;

use prometheus::{default_registry, Gauge};
use topems_shared_bootstrap::{
    bootstrap_service_with_search_path, build_application, create_health_state,
    create_standard_health_routes, run, Application, ServiceConfig,
};
use topems_shared_core::config::enhanced::RedisConfig;
use topems_shared_core::l2_cache::{AsyncL2Cache, L2CacheConfig};
use topems_shared_event::redis::{RedisCacheService, RedisPool as RedisPoolTrait};
use tower_http::{compression::CompressionLayer, timeout::TimeoutLayer};

use topems_shared_auth::middleware::{require_module_access, require_scope_write};

use modules::{scm_plugin, ApiState};

#[tokio::main]
async fn main() -> Result<()> {
    // 设置search_path环境变量（供lib使用）

    let config = ServiceConfig {
        name: "topems-scm",
        port: 8040,
        port_env_var: Some("SCM_PORT"),
        max_db_connections: 50,
        enable_events: true,
        api_prefix: "/api/scm",
        legacy_prefixes: &[],
        ..Default::default()
    };

    // 注册自定义 Prometheus 指标（在 bootstrap_service 之前注册，确保 /metrics 可用）
    let custom_gauge = Gauge::new(
        "topems_scm_custom_metric",
        "This is a custom metric for TOPEMS-SCM",
    )
    .unwrap_or_else(|e| {
        tracing::error!("Failed to create Prometheus gauge: {}", e);
        panic!("Prometheus gauge creation failed - check for duplicate metric registrations")
    });
    default_registry()
        .register(Box::new(custom_gauge.clone()))
        .unwrap_or_else(|e| {
            tracing::error!("Failed to register Prometheus gauge: {}", e);
            panic!(
                "Prometheus gauge registration failed - check for duplicate metric registrations"
            )
        });
    custom_gauge.set(42.0);
    tracing::info!("✅ Prometheus 监控已初始化");

    let ctx = bootstrap_service_with_search_path(&config, "scm, public, shared").await?;

    // Redis 缓存（可选，失败不阻塞启动）
    let redis_cache = match env::var("REDIS_URL").ok() {
        Some(url) => {
            let redis_config = RedisConfig {
                url,
                max_connections: 20,
                connect_timeout: Some(5),
            };
            match RedisPoolTrait::new(&redis_config).await {
                Ok(pool) => {
                    let cache = Arc::new(RedisCacheService::new(Arc::new(pool)));
                    tracing::info!("✅ Redis 缓存服务已初始化");
                    Some(cache)
                }
                Err(e) => {
                    tracing::warn!("⚠️ Redis 初始化失败: {}", e);
                    None
                }
            }
        }
        None => {
            tracing::info!("ℹ️ 未配置 Redis URL，跳过缓存初始化");
            None
        }
    };

    // 多级缓存初始化（L1: moka 进程内缓存 + L2: Redis 分布式缓存）
    let supplier_l2_config = L2CacheConfig {
        instance_prefix: "scm_supplier".to_string(),
        l1_ttl: Duration::from_secs(60),
        l2_ttl: Duration::from_secs(300),
        l1_capacity: 10_000,
        ..Default::default()
    }
    .with_metrics("scm", "supplier");
    let purchase_l2_config = L2CacheConfig {
        instance_prefix: "scm_purchase".to_string(),
        l1_ttl: Duration::from_secs(60),
        l2_ttl: Duration::from_secs(120),
        l1_capacity: 10_000,
        ..Default::default()
    }
    .with_metrics("scm", "purchase");
    let redis_url = std::env::var("REDIS_URL").ok();

    let supplier_cache = match AsyncL2Cache::try_new(supplier_l2_config, redis_url.as_deref()).await
    {
        Ok(cache) => {
            if cache.has_l2() {
                tracing::info!("💾 多级缓存初始化完成（SCM 供应商，L1+L2 Redis 已启用）");
            } else {
                tracing::info!("💾 多级缓存初始化完成（SCM 供应商，纯 L1 模式，Redis 未配置）");
            }
            Arc::new(cache)
        }
        Err((cache, warn)) => {
            tracing::warn!("💾 多级缓存初始化降级（SCM 供应商）: {}", warn);
            Arc::new(cache)
        }
    };

    let purchase_cache = match AsyncL2Cache::try_new(purchase_l2_config, redis_url.as_deref()).await
    {
        Ok(cache) => {
            if cache.has_l2() {
                tracing::info!("💾 多级缓存初始化完成（SCM 采购，L1+L2 Redis 已启用）");
            } else {
                tracing::info!("💾 多级缓存初始化完成（SCM 采购，纯 L1 模式，Redis 未配置）");
            }
            Arc::new(cache)
        }
        Err((cache, warn)) => {
            tracing::warn!("💾 多级缓存初始化降级（SCM 采购）: {}", warn);
            Arc::new(cache)
        }
    };

    let dict_l2_config = L2CacheConfig {
        instance_prefix: "scm_dict".to_string(),
        l1_ttl: Duration::from_secs(60),
        l2_ttl: Duration::from_secs(600),
        l1_capacity: 10_000,
        ..Default::default()
    }
    .with_metrics("scm", "dict");
    let dict_cache = match AsyncL2Cache::try_new(dict_l2_config, redis_url.as_deref()).await {
        Ok(cache) => {
            if cache.has_l2() {
                tracing::info!("💾 多级缓存初始化完成（SCM 字典，L1+L2 Redis 已启用）");
            } else {
                tracing::info!("💾 多级缓存初始化完成（SCM 字典，纯 L1 模式，Redis 未配置）");
            }
            Arc::new(cache)
        }
        Err((cache, warn)) => {
            tracing::warn!("💾 多级缓存初始化降级（SCM 字典）: {}", warn);
            Arc::new(cache)
        }
    };

    // 缓存预热：服务启动时异步加载常用字典数据，避免首次请求缓存未命中
    {
        let cache = supplier_cache.clone();
        let pool = ctx.db.clone();
        tokio::spawn(async move {
            tracing::info!("[scm] 开始缓存预热...");

            // 预热供应商列表（第一页，默认参数）
            match sqlx::query_scalar::<_, serde_json::Value>(
                r#"
                SELECT json_build_object(
                    'items', COALESCE(json_agg(t), '[]'::json),
                    'total', (SELECT COUNT(*) FROM scm.suppliers WHERE deleted_at IS NULL),
                    'page', 1,
                    'page_size', 20
                ) as data
                FROM (
                    SELECT s.* FROM scm.suppliers s
                    WHERE s.deleted_at IS NULL
                    ORDER BY s.created_at DESC
                    LIMIT 20 OFFSET 0
                ) t
                "#,
            )
            .fetch_optional(&pool)
            .await
            {
                Ok(Some(data)) => {
                    let cache_key =
                        "scm:suppliers:list:default:page:1:size:20:search:None:status:None:zh";
                    cache.set(cache_key.to_string(), data).await;
                    tracing::info!("[scm] 供应商列表缓存预热完成");
                }
                Ok(None) => {
                    tracing::info!("[scm] 供应商列表为空，跳过预热");
                }
                Err(e) => {
                    tracing::warn!("[scm] 供应商列表缓存预热失败: {}", e);
                }
            }

            tracing::info!("[scm] 缓存预热完成");
        });
    }

    if let Err(e) = event_handlers::start_event_subscribers(
        ctx.db.clone(),
        supplier_cache.clone(),
        purchase_cache.clone(),
        dict_cache.clone(),
    )
    .await
    {
        tracing::warn!("⚠️ SCM 事件订阅者启动失败: {}", e);
    }

    // 请求链路统一走受守卫的 Db；handler 复用 tenant_middleware 注入的请求事务。
    let request_db = topems_shared_db::scope::Db::new(ctx.db.clone(), "scm, public, shared")
        .deny_request_own_txn()
        .deny_request_tenant_scope();
    let api_state = ApiState {
        db: request_db,
        // 审计落库、补偿短事务、健康探针与后台同步任务使用原始池（系统通道）。
        system_pool: ctx.db.clone(),
        auth_state: ctx.auth_state.clone(),
        cache: redis_cache,
        event_publisher: ctx.event_publisher.clone(),
        supplier_cache,
        purchase_cache,
        dict_cache,
    };

    // 标准健康检查路由（使用 BootstrapAppState）
    let health_state = create_health_state(&ctx, &config);
    // 插件路由（需要 ApiState）
    let plugin_routes = Router::new()
        .route("/api/plugins/info", get(scm_plugin::get_plugin_info))
        .route("/api/plugins/health", get(scm_plugin::plugin_health_check))
        .with_state(api_state.clone());
    let public_routes = create_standard_health_routes(health_state).merge(plugin_routes);

    // 业务路由
    let protected_routes = modules::create_routes()
        .layer(axum::middleware::from_fn_with_state(
            ctx.db.clone(),
            topems_shared_auth::tenant_middleware(),
        ))
        // 子域写门（B2-1b）：切门前 scm 只有模块读门，写端点全裸奔，本次为纯收紧。
        .layer(axum::middleware::from_fn(require_scope_write(
            "scm",
            modules::scopes::WRITE_SCOPES,
        )))
        .layer(axum::middleware::from_fn(require_module_access("scm")))
        .with_state(api_state);

    // OpenAPI 文档
    let openapi_json = Some(
        serde_json::to_string_pretty(&modules::openapi::ScmApiDoc::openapi()).unwrap_or_else(|e| {
            tracing::error!("Failed to serialize OpenAPI spec: {}", e);
            "{}".to_string()
        }),
    );

    let app = build_application(&ctx, &config, public_routes, protected_routes, openapi_json);

    // SCM 额外的全局中间件：压缩 + 超时
    let router = app
        .router
        .layer(CompressionLayer::new())
        .layer(TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(30),
        ));

    // 启动时自动注册到统一核心
    let core_url = env::var("CORE_URL").ok();
    tokio::spawn(async move {
        scm_plugin::auto_register_to_core(core_url.as_deref()).await;
    });

    // D6：事件发布重试后台任务——周期扫描 Redis ZSET 到期项重发（typed 通道直重发；
    // scm 无 searchable 通道，rebuild 回调恒返回 None）。
    {
        let publisher = ctx.event_publisher.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(15));
            loop {
                tick.tick().await;
                if let Some(p) = &publisher {
                    topems_shared_event::event::commit_retry::run_relay(
                        "scm",
                        p,
                        |_entity_type: &str, _entity_id: uuid::Uuid| async {
                            Option::<serde_json::Value>::None
                        },
                    )
                    .await;
                }
            }
        });
    }

    run(Application {
        router,
        port: app.port,
        name: app.name,
    })
    .await
}
