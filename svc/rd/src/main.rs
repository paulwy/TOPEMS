use axum::{routing::get, Json, Router};
use prometheus::{default_registry, Gauge};
use serde::Serialize;
use topems_shared_auth::middleware::{
    require_module_access, require_permission, require_scope_write,
};
use topems_shared_bootstrap::{
    bootstrap_service_with_search_path, build_application, build_detailed_service_health,
    build_simple_status_response, prometheus_metrics_handler, run, Application, ServiceConfig,
};
use topems_shared_core::config::Config;
use topems_shared_core::response::ApiResponse;
use topems_shared_db::scope::Db;
use utoipa::OpenApi;

mod cache;
mod event_handlers;
mod models;
pub mod modules;
mod repositories;
mod services;
mod shared;

use modules::ApiState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenv::dotenv().ok();

    let config_app: Config = Config::load()
        .await
        .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    tracing::info!("Configuration loaded, environment: {}", config_app.env());

    // ── ServiceConfig ──────────────────────────────────────────────
    let config = ServiceConfig {
        name: "topems-rd",
        port: 8053,
        port_env_var: Some("RD_PORT"),
        max_db_connections: 10,
        enable_events: true,
        enable_rls: true,
        enable_request_context: true,
        api_prefix: "/api/rd",
        // 兼容 V1 三层前缀：主路径 /api/rd + legacy /api/v1/rd + /api/core/rd/v1
        legacy_prefixes: &["/api/core/rd/v1"],
        init_telemetry: true,
    };

    let ctx = bootstrap_service_with_search_path(&config, "rs, public").await?;
    tracing::info!("🚀 TOPEMS-RD 科研研发管理系统启动...");

    // ── 自定义 Prometheus Gauge ─────────────────────────────────────
    let custom_gauge = Gauge::new(
        "topems_rd_custom_metric",
        "This is a custom metric for TOPEMS-RD",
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

    // ── 数据库初始化 ───────────────────────────────────────────────

    // ── 事件订阅者（失败不阻塞启动） ────────────────────────────────
    if let Err(e) =
        event_handlers::start_event_subscribers(ctx.db.clone(), ctx.event_publisher.clone()).await
    {
        tracing::warn!("⚠️ RD 事件订阅者启动失败: {}", e);
    }

    // ── 构建自定义 modules::ApiState ─────────────────────────────────────
    let api_state = ApiState {
        // 请求链路统一走受守卫的 Db；handler 复用 tenant_middleware 注入的请求事务。
        db: Db::new(ctx.db.clone(), "rs, public, shared")
            .deny_request_own_txn()
            .deny_request_tenant_scope(),
        // 审计落库、健康探针与池指标使用原始池，不参与请求租户查询。
        system_pool: ctx.db.clone(),
        auth_state: ctx.auth_state.clone(),
        config: config_app.clone(),
        metrics: ctx.metrics.clone(),
        start_time: ctx.start_time,
        event_publisher: ctx.event_publisher.clone(),
    };

    // ── public_routes（无状态：/api-docs + plugins） ───────────────
    // 注：标准 /health /metrics 被 stateful_public 覆盖（因为 rd 有自定义健康检查）
    let public_routes = Router::new()
        .route(
            "/api/plugins/info",
            get(modules::rs_plugin::get_plugin_info),
        )
        .route(
            "/api/plugins/health",
            get(modules::rs_plugin::plugin_health_check),
        )
        // /metrics 放 build_application 内（prometheus_layer 包裹），请求被 layer
        // 记录 → GLOBAL_METRIC_HANDLE.render() 含 axum 指标（避免 registry 空）
        .route("/metrics", get(prometheus_metrics_handler));

    // ── protected_routes（业务路由 + State<ApiState>） ────────────────────
    // auth / rls / rate_limit 中间件由 build_application 在 protected 层自动叠加
    // 模块门只负责「能进 rd + 读」；其余写仍要求 rd:admin（避免 rd:read 提权），
    // 配方写单独走细粒度码 rd:formula:write（见下方 merge）。
    let protected_routes = modules::create_routes()
        .layer(axum::middleware::from_fn(require_scope_write(
            "rd",
            modules::scopes::WRITE_SCOPES,
        )))
        .layer(axum::middleware::from_fn(require_module_access("rd")))
        .with_state(api_state.clone())
        .layer(axum::middleware::from_fn_with_state(
            ctx.db.clone(),
            topems_shared_auth::tenant_middleware(),
        ))
        // 配方写路由：细粒度码 rd:formula:write，不再要求模块伞码 rd:admin。
        // 该 Router 在 protected_routes 层化之后 merge，只带自己的守卫。
        .merge(
            modules::formula::create_write_routes()
                .layer(axum::middleware::from_fn(require_module_access("rd")))
                .layer(axum::middleware::from_fn(require_permission(
                    "rd:formula:write",
                )))
                .with_state(api_state.clone())
                .layer(axum::middleware::from_fn_with_state(
                    ctx.db.clone(),
                    topems_shared_auth::tenant_middleware(),
                )),
        );

    // ── OpenAPI JSON ─────────────────────────────────────────────────
    let openapi_json = Some(
        serde_json::to_string_pretty(&modules::openapi::ApiDoc::openapi())
            .unwrap_or_else(|_| "{}".to_string()),
    );

    // ── 组装 Application（build_application 返回 Router<()>） ────────
    let app = build_application(&ctx, &config, public_routes, protected_routes, openapi_json);

    // ── stateful_public（需要 ApiState 的自定义公共路由） ─────────────
    // 外层嵌套：health_check + health_check_detailed 使用自定义 DB/IAM 双重健康检查逻辑
    // + /metrics/json 自定义 JSON 指标端点（区别于标准 Prometheus /metrics）
    let stateful_public = Router::new()
        .route("/health", get(health_check))
        .route("/health/detailed", get(health_check_detailed))
        .route("/metrics/json", get(get_metrics))
        .with_state(api_state.clone())
        // stateful_public 在 build_application 返回后才 merge（且 /metrics/json 以
        // /metrics 开头），中央层覆盖不到，需单独补 metrics 鉴权层。
        .layer(topems_shared_bootstrap::metrics_auth_layer());

    // ── 最终 Application 合并 ───────────────────────────────────────
    let final_app = Application {
        router: Router::new().merge(stateful_public).merge(app.router),
        port: app.port,
        name: app.name,
    };

    // ── 启动时自动注册到统一核心 ──────────────────────────────────────
    let core_url = std::env::var("CORE_URL").ok();
    tokio::spawn(async move {
        modules::rs_plugin::auto_register_to_core(core_url.as_deref()).await;
    });

    // D6：事件发布重试后台任务——周期扫描 Redis ZSET 到期项重发（typed 通道直重发；
    // rd 跨服务总线无 searchable 通道，rebuild 回调恒返回 None）。对齐 pm/hrm 注册范式。
    {
        let publisher = ctx.event_publisher.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(15));
            loop {
                tick.tick().await;
                if let Some(p) = &publisher {
                    topems_shared_event::event::commit_retry::run_relay(
                        "rd",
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

    run(final_app).await?;
    Ok(())
}

// ── 自定义公共 handler（V1 保留，带 ApiState 依赖） ──────────────────────────

async fn health_check(
    axum::extract::State(state): axum::extract::State<ApiState>,
) -> Json<ApiResponse<String>> {
    build_simple_status_response(&state.system_pool).await
}

async fn health_check_detailed(
    axum::extract::State(state): axum::extract::State<ApiState>,
) -> Json<ApiResponse<topems_shared_core::health::ServiceHealth>> {
    build_detailed_service_health(
        &state.system_pool,
        "topems-rd",
        Some(&state.metrics.get_uptime()),
        vec![],
    )
    .await
}

#[derive(Serialize, Clone)]
struct RdServiceMetrics {
    service_name: String,
    uptime_seconds: u64,
    uptime_formatted: String,
    request_count: u64,
    error_count: u64,
    active_connections: u64,
    database_pool_size: u32,
    database_pool_idle: usize,
}

#[utoipa::path(
    get,
    security(("BearerAuth" = ["rd:read"])),
    path = "/metrics/json",
    responses(
        (status = 200, description = "OK", body = serde_json::Value),
        (status = 500, description = "Internal server error")
    ),
    tag = "main"
)]
async fn get_metrics(
    axum::extract::State(state): axum::extract::State<ApiState>,
) -> Json<ApiResponse<RdServiceMetrics>> {
    let pool_stats = state.db.stats();
    let metrics = RdServiceMetrics {
        service_name: "topems-rd".to_string(),
        uptime_seconds: state.metrics.get_uptime_seconds(),
        uptime_formatted: state.metrics.get_uptime(),
        request_count: state.metrics.get_request_count(),
        error_count: state.metrics.get_error_count(),
        active_connections: state.metrics.get_active_connections(),
        database_pool_size: pool_stats.size,
        database_pool_idle: pool_stats.idle,
    };

    Json(ApiResponse::success(metrics, "服务指标"))
}
