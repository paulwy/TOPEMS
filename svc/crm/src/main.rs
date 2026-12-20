// [2026-11-03] sqlx 0.9.0 query! 宏对 NUMERIC 在 bigdecimal+rust_decimal 双 feature 下无条件 emit deprecation
// （sqlx.toml 配置 preferred-crates 亦无法消除，属 0.9.0 实现缺陷），被 pre-push hook 的
// RUSTFLAGS="-D warnings" 升为 error；本 crate 内无其他 deprecated API 使用，故 bin 级 allow。
#![allow(deprecated)]
use anyhow::Result;
use axum::{routing::get, Router};
use std::env;
use std::sync::Arc;
use std::time::Duration;
use utoipa::OpenApi;
use uuid::Uuid;

use topems_shared_bootstrap::{
    bootstrap_service_with_search_path, build_application, create_health_state,
    create_standard_health_routes, run, ServiceConfig,
};
use topems_shared_core::cache::{
    CacheInvalidationEvent, CacheInvalidationListener, InvalidationLevel,
};
use topems_shared_core::l2_cache::{AsyncL2Cache, AsyncL2CacheInvalidationHandler, L2CacheConfig};
use topems_shared_event::event::{CacheInvalidatedPayload, EventSubscriber, EventType};
use topems_shared_service_client::service_client::{
    ErpApi, TypedServiceClient, WmsApi, WorkflowApi,
};

mod models;
mod shared;

mod event_handlers;
pub mod modules;

use modules::ApiState;
use topems_shared_auth::middleware::{require_module_access, require_scope_write};

#[tokio::main]
async fn main() -> Result<()> {
    let config = ServiceConfig {
        name: "topems-crm",
        port: 8029,
        port_env_var: Some("CRM_PORT"),
        max_db_connections: 10,
        enable_events: true,
        api_prefix: "/api/crm",
        legacy_prefixes: &[],
        ..Default::default()
    };

    let ctx = bootstrap_service_with_search_path(&config, "crm, public, shared").await?;

    if let Err(e) = event_handlers::start_event_subscribers(ctx.db.clone()).await {
        tracing::warn!("⚠️ CRM 事件订阅者启动失败: {}", e);
    }

    let encryption_service = topems_shared::init_encryption_from_env();
    tracing::info!("🔐 字段加密服务初始化成功");

    // ===== 多级缓存初始化（L1: moka 进程内缓存 + L2: Redis 分布式缓存）=====
    let redis_url = std::env::var("REDIS_URL").ok();

    let customer_l2_config = L2CacheConfig {
        instance_prefix: "crm".to_string(),
        l1_ttl: Duration::from_secs(60),
        l2_ttl: Duration::from_secs(600),
        l1_capacity: 10_000,
        ..Default::default()
    }
    .with_metrics("crm", "customer");
    let customer_cache =
        match AsyncL2Cache::<serde_json::Value>::try_new(customer_l2_config, redis_url.as_deref())
            .await
        {
            Ok(cache) => {
                if cache.has_l2() {
                    tracing::info!("💾 多级缓存初始化完成（CRM customer，L1+L2 Redis）");
                } else {
                    tracing::info!("💾 多级缓存初始化完成（CRM customer，纯 L1）");
                }
                Arc::new(cache)
            }
            Err((cache, warn)) => {
                tracing::warn!("💾 多级缓存初始化降级（CRM customer）: {}", warn);
                Arc::new(cache)
            }
        };

    let opportunity_l2_config = L2CacheConfig {
        instance_prefix: "crm".to_string(),
        l1_ttl: Duration::from_secs(60),
        l2_ttl: Duration::from_secs(600),
        l1_capacity: 10_000,
        ..Default::default()
    }
    .with_metrics("crm", "opportunity");
    let opportunity_cache = match AsyncL2Cache::<serde_json::Value>::try_new(
        opportunity_l2_config,
        redis_url.as_deref(),
    )
    .await
    {
        Ok(cache) => {
            if cache.has_l2() {
                tracing::info!("💾 多级缓存初始化完成（CRM opportunity，L1+L2 Redis）");
            } else {
                tracing::info!("💾 多级缓存初始化完成（CRM opportunity，纯 L1）");
            }
            Arc::new(cache)
        }
        Err((cache, warn)) => {
            tracing::warn!("💾 多级缓存初始化降级（CRM opportunity）: {}", warn);
            Arc::new(cache)
        }
    };

    let dict_l2_config = L2CacheConfig {
        instance_prefix: "crm".to_string(),
        l1_ttl: Duration::from_secs(60),
        l2_ttl: Duration::from_secs(600),
        l1_capacity: 10_000,
        ..Default::default()
    }
    .with_metrics("crm", "dict");
    let dict_cache =
        match AsyncL2Cache::<String>::try_new(dict_l2_config, redis_url.as_deref()).await {
            Ok(cache) => {
                if cache.has_l2() {
                    tracing::info!("💾 多级缓存初始化完成（CRM dict，L1+L2 Redis）");
                } else {
                    tracing::info!("💾 多级缓存初始化完成（CRM dict，纯 L1）");
                }
                Arc::new(cache)
            }
            Err((cache, warn)) => {
                tracing::warn!("💾 多级缓存初始化降级（CRM dict）: {}", warn);
                Arc::new(cache)
            }
        };

    let dashboard_l2_config = L2CacheConfig {
        instance_prefix: "crm".to_string(),
        l1_ttl: Duration::from_secs(60),
        l2_ttl: Duration::from_secs(300),
        l1_capacity: 10_000,
        ..Default::default()
    }
    .with_metrics("crm", "dashboard");
    let dashboard_cache =
        match AsyncL2Cache::<serde_json::Value>::try_new(dashboard_l2_config, redis_url.as_deref())
            .await
        {
            Ok(cache) => {
                if cache.has_l2() {
                    tracing::info!("💾 多级缓存初始化完成（CRM dashboard，L1+L2 Redis）");
                } else {
                    tracing::info!("💾 多级缓存初始化完成（CRM dashboard，纯 L1）");
                }
                Arc::new(cache)
            }
            Err((cache, warn)) => {
                tracing::warn!("💾 多级缓存初始化降级（CRM dashboard）: {}", warn);
                Arc::new(cache)
            }
        };

    // 缓存预热：启动时异步加载客户列表默认页，避免首次请求缓存未命中
    {
        let cache = customer_cache.clone();
        let pool = ctx.db.clone();
        tokio::spawn(async move {
            tracing::info!("[crm] 开始客户列表缓存预热...");
            // 预热使用默认租户占位（与 create_customer 中使用的组织 UUID 一致），
            // 默认参数：page=1, page_size=25, search=None
            let warmup_tenant = match Uuid::parse_str("00000000-0000-0000-0000-000000000001") {
                Ok(u) => u,
                Err(e) => {
                    tracing::warn!(
                        "[crm] 默认租户 UUID 常量解析失败(代码常量不应发生): {}, 跳过客户列表预热",
                        e
                    );
                    return;
                }
            };
            match sqlx::query_scalar::<_, serde_json::Value>(
                r#"
                SELECT json_build_object(
                    'items', COALESCE(json_agg(t), '[]'::json),
                    'total', (SELECT COUNT(*) FROM crm.customers WHERE deleted_at IS NULL AND tenant_id = $1),
                    'page', 1,
                    'page_size', 25
                ) as data
                FROM (
                    SELECT c.* FROM crm.customers c
                    WHERE c.deleted_at IS NULL AND c.tenant_id = $1
                    ORDER BY c.created_at DESC
                    LIMIT 25 OFFSET 0
                ) t
                "#,
            )
            .bind(warmup_tenant)
            .fetch_optional(&pool)
            .await
            {
                Ok(Some(data)) => {
                    let cache_key = format!(
                        "crm:customer:list:{}:page:1:size:25:search:None",
                        warmup_tenant
                    );
                    cache.set(cache_key, data).await;
                    tracing::info!("[crm] 客户列表缓存预热完成");
                }
                Ok(None) => tracing::info!("[crm] 客户列表为空，跳过预热"),
                Err(e) => tracing::warn!("[crm] 客户列表缓存预热失败: {}", e),
            }
        });
    }

    // 缓存失效事件订阅（事件驱动缓存一致性）
    {
        let mut cache_invalidation_listener = CacheInvalidationListener::new("crm");
        cache_invalidation_listener.register_handler(AsyncL2CacheInvalidationHandler::new(
            "crm_customer_cache",
            customer_cache.clone(),
            "crm:customer:",
        ));
        cache_invalidation_listener.register_handler(AsyncL2CacheInvalidationHandler::new(
            "crm_opportunity_cache",
            opportunity_cache.clone(),
            "crm:opportunity:",
        ));
        cache_invalidation_listener.register_handler(AsyncL2CacheInvalidationHandler::new(
            "crm_dict_cache",
            dict_cache.clone(),
            "crm:dict:",
        ));
        cache_invalidation_listener.register_handler(AsyncL2CacheInvalidationHandler::new(
            "crm_dashboard_cache",
            dashboard_cache.clone(),
            "crm:dashboard:",
        ));
        let cache_invalidation_listener = Arc::new(cache_invalidation_listener);

        match EventSubscriber::new("crm-cache-invalidation") {
            Ok(cache_subscriber) => {
                let listener = cache_invalidation_listener;
                let cache_subscriber =
                    cache_subscriber.subscribe(vec![EventType::CacheInvalidated], move |event| {
                        let listener = listener.clone();
                        Box::pin(async move {
                            if let Ok(payload) = event.parse_payload::<CacheInvalidatedPayload>() {
                                let invalidation_event = CacheInvalidationEvent {
                                    source_service: payload.source_service,
                                    source_instance: payload.source_instance,
                                    cache_key_pattern: payload.cache_key_pattern,
                                    invalidation_level: InvalidationLevel::from_str(
                                        &payload.invalidation_level,
                                    ),
                                    reason: payload.reason,
                                };
                                listener.dispatch_invalidation(&invalidation_event);
                            }
                        })
                    });

                tokio::spawn(async move {
                    if let Err(e) = cache_subscriber.start_listening().await {
                        tracing::error!("[crm] 缓存失效事件订阅者异常退出: {}", e);
                    }
                });
                tracing::info!("[crm] 缓存失效事件订阅者启动成功");
            }
            Err(e) => {
                tracing::warn!("[crm] 缓存失效事件订阅者创建失败: {}", e);
            }
        }
    }

    // 初始化 ERP / WMS 服务客户端（失败不阻塞启动，相关联动功能会优雅降级）
    let jwt_secret = ctx.auth_state.jwt_secret.clone();
    let erp_client = match TypedServiceClient::<ErpApi>::from_env_default()
        .and_then(|c| c.with_service_token(&jwt_secret, "crm-service", &["erp:admin"]))
    {
        Ok(client) => {
            tracing::info!("🔗 ERP 服务客户端初始化成功（service token）");
            Some(Arc::new(client))
        }
        Err(e) => {
            tracing::warn!("⚠️ ERP 服务客户端初始化失败: {}", e);
            None
        }
    };
    let wms_client = match TypedServiceClient::<WmsApi>::from_env_default()
        .and_then(|c| c.with_service_token(&jwt_secret, "crm-service", &["wms:admin"]))
    {
        Ok(client) => {
            tracing::info!("🔗 WMS 服务客户端初始化成功（service token）");
            Some(Arc::new(client))
        }
        Err(e) => {
            tracing::warn!("⚠️ WMS 服务客户端初始化失败: {}", e);
            None
        }
    };

    let workflow_url =
        env::var("WORKFLOW_SERVICE_URL").unwrap_or_else(|_| "http://localhost:8000".to_string());
    let jwt_secret = ctx.auth_state.jwt_secret.clone();
    // U10 降级治理（FCRM-07）：与 erp/wms 客户端一致，令牌签发/构建失败时不再 .expect panic，
    // 降级为同地址 tokenless 客户端并告警；下游 unified-core(workflow) 不可达仅影响工作流相关
    // 接口，主服务 /health 与核心功能继续可用；仅 reqwest HTTP 栈异常时才 fail-fast。
    let workflow_client = match TypedServiceClient::<WorkflowApi>::from_env_default().and_then(
        |c| {
            c.with_service_token(
                &jwt_secret,
                "crm-service",
                &["workflow:read", "workflow:write"],
            )
        },
    ) {
        Ok(client) => {
            tracing::info!(
                "🔗 工作流服务客户端初始化成功（service token）: {}",
                workflow_url
            );
            client
        }
        Err(e) => {
            tracing::warn!(error = %e, "工作流服务客户端带令牌初始化失败，降级为同地址tokenless客户端；审批流在恢复前将报错，主服务继续启动");
            TypedServiceClient::new(WorkflowApi, &workflow_url)
                .map_err(|e| anyhow::anyhow!("工作流降级客户端也无法构建（HTTP栈异常）: {e}"))?
        }
    };

    // 请求链路统一走受守卫的 Db；handler 复用 tenant_middleware 注入的请求事务。
    let request_db = topems_shared_db::scope::Db::new(ctx.db.clone(), "crm, public, shared")
        .deny_request_own_txn()
        .deny_request_tenant_scope();
    let api_state = ApiState {
        db: request_db,
        // 审计落库使用原始池（系统通道），不参与请求租户查询。
        system_pool: ctx.db.clone(),
        auth_state: ctx.auth_state.clone(),
        metrics: ctx.metrics.clone(),
        start_time: ctx.start_time,
        encryption: Arc::new(encryption_service),
        event_publisher: ctx.event_publisher.clone(),
        erp_client,
        wms_client,
        workflow_client,
        customer_cache,
        opportunity_cache,
        dict_cache,
        dashboard_cache,
    };

    // 标准健康检查路由（使用 BootstrapAppState）
    let health_state = create_health_state(&ctx, &config);
    // 插件路由（需要 ApiState）
    let plugin_routes = Router::new()
        .route("/plugins/info", get(modules::crm_plugin::get_plugin_info))
        .route(
            "/plugins/health",
            get(modules::crm_plugin::plugin_health_check),
        )
        .with_state(api_state.clone());
    let public_routes = create_standard_health_routes(health_state).merge(plugin_routes);

    // 业务路由（预应用 tenant_middleware，build_application 会叠加 auth + rls + rate_limit）
    let protected_routes = modules::create_routes()
        .layer(axum::middleware::from_fn_with_state(
            ctx.db.clone(),
            topems_shared_auth::tenant_middleware(),
        ))
        // 子域写门（B2-1b）：写端点要求 `<域>:create|update|delete|write|approve`，
        // 不在 WRITE_SCOPES 里的路径退回模块级写门；GET/HEAD/OPTIONS 不拦。
        .layer(axum::middleware::from_fn(require_scope_write(
            "crm",
            modules::scopes::WRITE_SCOPES,
        )))
        .layer(axum::middleware::from_fn(require_module_access("crm")))
        .with_state(api_state);

    // OpenAPI 文档
    let openapi_json = Some(
        serde_json::to_string_pretty(&modules::openapi::CrmApiDoc::openapi()).unwrap_or_else(|e| {
            tracing::error!("Failed to serialize OpenAPI spec: {}", e);
            "{}".to_string()
        }),
    );

    let app = build_application(&ctx, &config, public_routes, protected_routes, openapi_json);

    // 启动时自动注册到统一核心
    let core_url = env::var("CORE_URL").ok();
    tokio::spawn(async move {
        modules::crm_plugin::auto_register_to_core(core_url.as_deref()).await;
    });

    // D6：事件发布重试后台任务——周期扫描 Redis ZSET 到期项重发（typed 通道直重发；
    // crm 无 searchable 通道，rebuild 回调恒返回 None）。
    {
        let publisher = ctx.event_publisher.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(15));
            loop {
                tick.tick().await;
                if let Some(p) = &publisher {
                    topems_shared_event::event::commit_retry::run_relay(
                        "crm",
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

    run(app).await
}
