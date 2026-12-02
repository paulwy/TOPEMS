use std::sync::Arc;
use std::time::Instant;

use axum::{
    extract::State,
    routing::{get, post},
    Router,
};

use topems_shared_bootstrap::{
    bootstrap_service_shared, build_application, prometheus_metrics_handler, run, ServiceConfig,
};
use topems_shared_core::health::{DependencyHealth, HealthStatus, ServiceHealth, SystemMetrics};
use topems_shared_core::response::ApiResponse;
use topems_shared_db::scope::Db;

mod shared;

pub mod modules;

// 让 handlers 中 `use crate::{AppState, CoreResponse};` 在 binary crate 的根命名空间也能解析
// （注意 binary crate 与 library crate 的 crate:: 根是独立的，这里各自补一份）
pub use shared::{AppState, CoreResponse};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = ServiceConfig {
        name: "topems-plugin-registry",
        port: 8096,
        port_env_var: Some("PLUGIN_REGISTRY_PORT"),
        max_db_connections: 10,
        enable_events: false,
        enable_rls: true,
        enable_request_context: true,
        api_prefix: "/api",
        legacy_prefixes: &[],
        init_telemetry: true,
    };

    let ctx = bootstrap_service_shared(&config).await?;

    tracing::info!(
        "🚀 TOPEMS Plugin Registry Service (拆分自 unified-core / V68.1 A2.2) starting..."
    );

    // 表/索引/约束/RLS 全部由迁移链维护，启动阶段不再执行任何 DDL。

    let start_time = Instant::now();
    let app_state = AppState {
        db: Db::new(ctx.db.clone(), "public")
            .deny_request_own_txn()
            .deny_request_tenant_scope(),
        auth_state: ctx.auth_state.clone(),
        metrics: Arc::new(SystemMetrics::new()),
        start_time,
    };

    let public_routes = Router::new().route("/", get(home));

    // checker:ignore R2 — plugin-registry is tenant-agnostic metadata service, no tenant isolation required
    let protected_routes = Router::new()
        .merge(modules::create_routes_with_prefix(""))
        .route("/health/detailed", get(detailed_health))
        .layer(axum::middleware::from_fn_with_state(
            app_state.auth_state.clone(),
            shared::middleware::jwt_auth_middleware,
        ))
        .with_state(app_state.clone())
        .layer(axum::middleware::from_fn_with_state(
            ctx.db.clone(),
            topems_shared_auth::tenant_middleware(),
        ));

    // plugin-registry 暂未独立生成 OpenAPI 文档
    let openapi_json = None::<String>;

    let mut app = build_application(&ctx, &config, public_routes, protected_routes, openapi_json);

    // 无鉴权层只留三类：健康检查、指标、插件运行时自注册（X-Plugin-Token 门控）。
    //
    // 2026-11-30 收口：此前这里还挂了 marketplace 的 6 个 GET 与 1 个 POST。
    // 全部移除，原因有三：
    //   1. 业务读写统一走 BFF(:8099) 的 `modules::plugin::create_routes()`，那里是
    //      JWT + tenant + `admin:plugin:read/write`，实测 `/api/plugin/marketplace` 返回 401；
    //      本进程是 127.0.0.1:8096 的独立形态，nginx 已不再转发，留着纯属第二入口。
    //   2. 那 6 个 GET handler 不依赖 Claims，挂在无鉴权层等于真能匿名读到插件元数据。
    //   3. `POST /api/plugin/plugins/{code}/reviews` 依赖 `Extension<Claims>`，在无鉴权层
    //      永远不会被注入 → 必然 500，是坏路由而非可用能力。
    //
    // 独立进程的 57 条业务路由：2026-12-01 起走 `create_routes_with_prefix("")`，路径为
    // 相对形式（`/plugin/...`），经 build_application 的 `nest("/api", …)` 后落在
    // `/api/plugin/*`，与 BFF(:8099) 同一对外路径。此前 create_routes 硬编码
    // `/api/plugin` 前缀，nest 后变成 `/api/api/plugin/*`，前端与网关都打不到。
    //
    // 注意不能直接把 create_routes 改死成相对路径：BFF 是 `router.merge(module.routes())`，
    // 不给模块路由加前缀，裸路径会让 BFF 掉到 `/plugin/*`。所以保留 create_routes()（= "/api"）
    // 给 BFF，独立进程用带参版本。
    //
    // 实测（本进程 127.0.0.1:8096）：
    //   GET /api/plugin/marketplace      → 401（路由存在，需 JWT）
    //   GET /api/api/plugin/marketplace  → 404（双前缀已消失）
    //   GET /api/plugin/health           → 200
    // 注意：改的是「路由注册」，handler 上 `#[utoipa::path(path = "/api/plugin/...")]`
    // 是 OpenAPI 里的对外路径，保持不变。
    let stateful_public = Router::new()
        .route("/health", get(health))
        .route("/api/plugin/health", get(health))
        .route(
            "/metrics",
            get(move || async { prometheus_metrics_handler().await }),
        )
        // 插件运行时自注册：9 个业务服务启动时 POST 到此，走 `verify_registration_token`
        // （仓库内唯一的无 JWT 写入口，令牌门控在 handlers/runtime.rs）。
        .route(
            "/dev/runtime/{code}/register",
            post(modules::plugin::handlers::runtime::register_plugin),
        )
        .with_state(app_state)
        // stateful_public 在 build_application 返回后才 merge，需单独补 metrics 鉴权层。
        .layer(topems_shared_bootstrap::metrics_auth_layer());

    app.router = app.router.merge(stateful_public);

    tracing::info!(
        "✅ Plugin Registry Service (V68.1 A2.2) is running at http://0.0.0.0:{}",
        app.port
    );

    run(app).await?;
    Ok(())
}

async fn home() -> &'static str {
    "TOPEMS Plugin Registry Service\n\n\
     Marketplace · Tenant Plugins · Reviews · Runtime · Upgrade Workflow · Versioning\n\
     (拆分自 unified-core / V68.1 A2.2)\n\n\
     - /health   - Health check\n\
     - /metrics  - Prometheus metrics\n\
     - /health/detailed - Detailed service health"
}

async fn health(State(state): State<AppState>) -> ServiceHealth {
    let start = Instant::now();
    let db_ok = state.db.check_health().await.is_ok();
    let status = if db_ok {
        HealthStatus::Healthy
    } else {
        HealthStatus::Unhealthy
    };
    let uptime = {
        let secs = state.start_time.elapsed().as_secs();
        let (days, hours, minutes, seconds) = (
            secs / 86400,
            (secs % 86400) / 3600,
            (secs % 3600) / 60,
            secs % 60,
        );
        if days > 0 {
            format!("{}d {}h {}m {}s", days, hours, minutes, seconds)
        } else if hours > 0 {
            format!("{}h {}m {}s", hours, minutes, seconds)
        } else if minutes > 0 {
            format!("{}m {}s", minutes, seconds)
        } else {
            format!("{}s", seconds)
        }
    };
    ServiceHealth {
        service_name: "topems-plugin-registry".to_string(),
        status: status.clone(),
        message: "topems-plugin-registry is running".to_string(),
        timestamp: chrono::Utc::now().to_rfc3339(),
        uptime: Some(uptime),
        dependencies: Some(vec![DependencyHealth {
            name: "postgresql".to_string(),
            status,
            message: if db_ok { "healthy" } else { "unhealthy" }.to_string(),
        }]),
        response_time_ms: u64::try_from(start.elapsed().as_millis()).ok(),
        last_check: None,
    }
}

async fn detailed_health(State(state): State<AppState>) -> ApiResponse<serde_json::Value> {
    use topems_shared_bootstrap::build_detailed_health_response_db;
    let modules = serde_json::json!({
        "handlers/tenant_plugins": "active",
        "handlers/marketplace": "active",
        "handlers/runtime": "active",
        "handlers/simple_api": "active",
        "handlers/upgrade_workflow": "active",
        "handlers/automated_upgrade": "active",
        "handlers/versioning": "active",
        "handlers/reviews_stats": "active"
    });
    let extra = serde_json::json!({
        "split_from": "unified-core",
        "v68_1_task": "A2.2",
    });
    let resp = build_detailed_health_response_db(
        &state.db,
        "topems-plugin-registry",
        modules,
        env!("CARGO_PKG_VERSION"),
        extra,
    )
    .await;
    ApiResponse::success(resp, "Detailed health check")
}
