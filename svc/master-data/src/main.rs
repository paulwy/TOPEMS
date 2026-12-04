use crate::shared::AppState;
use std::sync::Arc;

use axum::{extract::State, routing::get, Router};
use utoipa::OpenApi;

use topems_shared_auth::middleware::{require_module_access, require_scope_write};
use topems_shared_bootstrap::{
    bootstrap_service_with_search_path, build_application, prometheus_metrics_handler, run,
    ServiceConfig,
};
use topems_shared_core::health::{simple_health_check, ServiceHealth, SimpleHealthConfig};
use topems_shared_core::response::ApiResponse;

mod openapi;
mod shared;

pub mod modules;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config = ServiceConfig {
        name: "topems-master-data",
        port: 8090,
        port_env_var: Some("MASTER_DATA_PORT"),
        max_db_connections: 10,
        enable_events: true,
        enable_rls: true,
        enable_request_context: true,
        api_prefix: "/api/master-data",
        legacy_prefixes: &[],
        init_telemetry: true,
    };

    let ctx = bootstrap_service_with_search_path(&config, "master_data, public, shared").await?;

    tracing::info!("🚀 TOPEMS Master Data Service starting...");

    // U4：注入持久化 DB 句柄（v51-v60 MDM 集合快照落库），幂等确保表存在。
    // 快照无租户上下文，persist 内部走显式系统通道（scope_system / scope_read_system）。
    let app_db = topems_shared_db::Db::new(ctx.db.clone(), "master_data, public, shared")
        .deny_request_tenant_scope();
    modules::persist::init(app_db.clone());

    // 表/索引/触发器/RLS 全部由迁移链维护，启动阶段不再执行任何静态 DDL。

    // 把 ServiceContext 转换为下游 modules 依赖的 legacy AppState（零改造）
    let app_state = AppState {
        db: ctx.db.clone(),
        rls_db: app_db,
        auth_state: ctx.auth_state.clone(),
        metrics: Arc::clone(&ctx.metrics),
        start_time: ctx.start_time,
        system_pool: ctx.db.clone(),
        event_publisher: ctx.event_publisher.clone(),
    };

    // 无状态公共路由（/、/api、/api/info）—— 交给 build_application 的顶层 Router<()>
    let public_routes = Router::new().route("/", get(home));

    // 业务路由（modules）+ /health/detailed —— 需要 State<AppState>，先 with_state
    let protected_routes = Router::new()
        .merge(modules::create_routes())
        .route("/health/detailed", get(detailed_health))
        .layer(axum::middleware::from_fn(require_scope_write(
            "master-data",
            modules::scopes::WRITE_SCOPES,
        )))
        .layer(axum::middleware::from_fn(require_module_access(
            "master-data",
        )))
        .with_state(app_state.clone())
        .layer(axum::middleware::from_fn_with_state(
            ctx.db.clone(),
            topems_shared_auth::tenant_middleware(),
        ));

    let openapi_json = Some(
        serde_json::to_string(&openapi::MasterDataApiDoc::openapi())
            .unwrap_or_else(|_| "{}".to_string()),
    );

    let mut app = build_application(&ctx, &config, public_routes, protected_routes, openapi_json);

    // 带 State<AppState> 的公共路由（/health, /metrics）—— 在 build_application 外层嵌套
    let stateful_public = Router::new()
        .route("/health", get(health))
        .route(
            "/metrics",
            get(move || async { prometheus_metrics_handler().await }),
        )
        .with_state(app_state)
        // stateful_public 在 build_application 返回后才 merge，不会被中央 metrics 层覆盖，
        // 故在此单独补一层（中间件内部仅拦截 /metrics*，其余路径直通）。
        .layer(topems_shared_bootstrap::metrics_auth_layer());

    app.router = app.router.merge(stateful_public);

    tracing::info!(
        "✅ Master Data Service is running at http://0.0.0.0:{}",
        app.port
    );

    let core_url = std::env::var("CORE_URL").ok();
    tokio::spawn(async move {
        modules::master_plugin::auto_register_to_core(core_url.as_deref()).await;
    });

    // 搜索投影事件重试中继（Redis 抖动时被丢的事件在 ZSET 到期后重发）。
    {
        let relay_db = ctx.db.clone();
        let relay_pub = ctx.event_publisher.clone();
        tokio::spawn(async move {
            modules::searchable_projection::retry_due_events(&relay_db, &relay_pub).await;
        });
    }

    // B10 优雅退出钩子：SIGTERM/Ctrl+C 到达后、进程退出前再全量 flush 一次，
    // 兜底 3s ticker 窗口内未落库的快照（HTTP 写已由 flush_on_write 中间件同步落库）。
    let shutdown_flusher = tokio::spawn(async {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{signal, SignalKind};
            let mut term = signal(SignalKind::terminate()).expect("安装 SIGTERM 监听");
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
        }
        tracing::info!("📩 收到停机信号，退出前 flush 全部 MDM 快照...");
        modules::flush_all().await;
        tracing::info!("✅ 退出前 flush 完成");
    });

    run(app).await?;

    // run() 已完成优雅停机；给退出前 flush 最多 5s 收尾（已完成则立即返回）。
    let _ = tokio::time::timeout(std::time::Duration::from_secs(5), shutdown_flusher).await;
    Ok(())
}

async fn home() -> &'static str {
    "TOPEMS Master Data Service API\n\n\
     Master Data Management - Quality Closed Loop, Auto-Fix, Data Governance AI\n\n\
     - /health - Health check"
}

async fn health(State(state): State<AppState>) -> ServiceHealth {
    let config = SimpleHealthConfig::new("topems-master-data").with_db(state.db.clone());
    simple_health_check(&config).await
}

async fn detailed_health(State(state): State<AppState>) -> ApiResponse<serde_json::Value> {
    use topems_shared_bootstrap::build_detailed_health_response;
    let modules = serde_json::json!({
        "quality_v51": "active",
        "lineage_v52": "active",
        "knowledge_v53": "active",
        "versioning_v54": "active",
        "commercial_v55": "active",
        "disaster_v56": "active",
        "semantic_v57": "active",
        "governance_v58": "active",
        "ai_governance_v59": "active",
        "metadata_v60": "active"
    });
    let resp = build_detailed_health_response(
        &state.db,
        "topems-master-data",
        modules,
        "1.0.0",
        serde_json::json!({ "persist_enabled": modules::persist::enabled() }),
    )
    .await;
    ApiResponse::success(resp, "Detailed health check")
}
