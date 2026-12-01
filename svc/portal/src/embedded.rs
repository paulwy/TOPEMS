//! Portal 模块化单体嵌入入口（2026-09-08 一步到位嵌入）
//!
//! 将 `main.rs` 的启动组装链（事件订阅者 / AppState / 帮助中心与 schema 防御 /
//! GraphQL 聚合层 / 事件总线 / 430 条业务路由 / 遗留前缀别名 / GraphQL 端点 / CORS）
//! 提取为可复用 `build_router`：
//! - 独立部署：`main.rs` 构造 public 路由（health/metrics/plugins/home）后调用本函数
//! - 模块化单体：`topems-server` 的 `portal_real_module`（feature `module-portal`）
//!   以同一入口嵌入，传空 public 路由
//!
//! 与独立部署共享同一份组装逻辑，避免双轨漂移。

use axum::{
    response::IntoResponse,
    routing::{delete, get, post, put},
    Router,
};
use std::sync::Arc;
use topems_shared_auth::auth::auth_middleware;
use topems_shared_core::api_version::create_api_info_router;

use topems_shared_core::cors::create_cors_layer;

use topems_shared_auth::middleware::require_permission;
use topems_shared_auth::security::{rate_limit_middleware, RateLimitConfig, RateLimitMiddleware};
use topems_shared_core::api_version::register_routes_with_legacy_alias;
use topems_shared_core::logging::request_context_middleware;
use topems_shared_event::event::EventPublisher;
use topems_shared_observability::telemetry::telemetry_middleware;

use crate::modules;
use crate::shared::AppState;
use crate::ApiDoc;
use utoipa::OpenApi;

/// V38.0: WebSocket 活跃连接数计数器（嵌入式与独立部署共用；独立部署 main.rs 另有同名单份）
static WS_CONNECTION_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub fn get_ws_connection_count() -> usize {
    WS_CONNECTION_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

fn increment_ws_connections() {
    WS_CONNECTION_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

fn decrement_ws_connections() {
    WS_CONNECTION_COUNT.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
}

#[allow(clippy::as_conversions, clippy::cast_possible_truncation)]
/// 构建 Portal 业务路由（业务 API + GraphQL 聚合层 + 事件总线 + 遗留别名 + CORS）
///
/// - `db`：portal 连接池（search_path=`public, portal`，与独立部署一致；public 在前）
/// - `_migrate_pool`：预留的 DDL owner 连接池参数（表/索引/RLS 已全部由迁移链维护）
/// - `event_publisher`：事件发布器
/// - `public_routes`：调用方提供的健康/指标/首页等入口路由（无 state 依赖）；
///   独立部署传 `main.rs` 构造的 public 路由，server 嵌入传空 `Router::new()`
pub async fn build_router(
    db: sqlx::PgPool,
    _migrate_pool: sqlx::PgPool,
    event_publisher: Option<Arc<EventPublisher>>,
    public_routes: Router<AppState>,
) -> anyhow::Result<Router> {
    if let Err(e) =
        crate::event_handlers::start_event_subscribers(db.clone(), event_publisher.clone()).await
    {
        tracing::warn!("⚠️ PORTAL 事件订阅者启动失败: {}", e);
    }

    // 连接治理 B：共享运行时池之上固化本模块 search_path（public 在前，
    // 否则裸表名 core_faqs/core_guides 会解析到 portal 的空副本）。
    let scoped_db =
        topems_shared_db::scope::Db::new(db.clone(), "public, portal").deny_request_own_txn();
    let app_state = AppState::new(scoped_db, event_publisher.clone())
        .await
        .with_permission_resolver(db.clone());

    // V68.1 A2.4.2: 帮助中心数据表 DDL 已收敛至迁移链（D7 双源消除），不再运行时自建
    // 全模块 112 张 portal 表的表结构/索引/RLS 同样由迁移链维护，启动阶段不执行 DDL

    // V33.0 Portal BFF Phase 3: GraphQL 聚合层
    let graphql_schema = modules::graphql_schema::build_schema(app_state.clone());

    // V39.0 Phase 9: 启动事件总线后端（Redis PubSub 或降级为内存广播；
    // P1-9：演示模拟器仅 dev/演示模式启动，生产 Redis 故障时降级为纯内存广播并告警）
    {
        let event_bus = modules::graphql_schema::global_event_bus().clone();
        tokio::spawn(async move {
            if modules::graphql_schema::try_redis_pubsub().await {
                if !modules::graphql_schema::try_start_redis_listener(event_bus.clone()) {
                    if modules::graphql_schema::is_dev_demo_mode() {
                        tracing::warn!("⚠️ Redis 监听启动失败，dev 模式下降级为演示模拟器");
                        modules::graphql_schema::start_demo_simulator(event_bus);
                    } else {
                        tracing::warn!(
                            "⚠️ Redis 监听启动失败（生产）：降级为纯内存广播，不启动演示模拟器"
                        );
                    }
                }
            } else if modules::graphql_schema::is_dev_demo_mode() {
                tracing::info!(
                    "📡 Redis 不可用（dev 模式），启动演示事件模拟器（每 30 秒模拟事件）"
                );
                modules::graphql_schema::start_demo_simulator(event_bus);
            } else {
                tracing::warn!(
                    "⚠️ Redis 不可用（生产）：降级为纯内存广播（事件仅单实例内分发），不启动演示模拟器"
                );
            }
        });
    }

    let cors = create_cors_layer();

    // ===== 个人端点（2026-10-24 P2-4 修正）：todos / notifications / settings / navigation /
    // dashboard / announcements(读) / search 等个人数据，任意已认证用户可访问自身数据。
    // 此前整组被 require_permission("portal:admin") 门控，而该码未绑定任何角色 → REST 全员
    // 403 实际休眠（前端仅走 GraphQL）。现个人端点仅保留 auth 层；管理类写端点见下方
    // admin_routes（portal:admin 字典 seed 见迁移 20261020000024，角色绑定按 P0-4 约定留待统一授权）。
    let personal_routes = Router::new()
        .route("/services", get(modules::services::list_services))
        .route("/todos", get(modules::todos::get_todos))
        .route("/todos", post(modules::todos::add_todo))
        .route("/todos/{id}", post(modules::todos::complete_todo))
        .route("/todos/{id}", delete(modules::todos::delete_todo))
        .route("/user", get(modules::user::get_user_info))
        .route(
            "/notifications",
            get(modules::notifications::get_notifications),
        )
        .route(
            "/notifications/{id}",
            post(modules::notifications::mark_notification_read),
        )
        .route(
            "/notifications/mark-all-read",
            post(modules::notifications::mark_all_notifications_read),
        )
        .route(
            "/dashboard/stats",
            get(modules::dashboard::get_dashboard_stats),
        )
        .route(
            "/dashboard/cache/stats",
            get(modules::dashboard::get_cache_stats),
        )
        .route(
            "/dashboard/quick-access",
            get(modules::dashboard::get_quick_access),
        )
        .route(
            "/dashboard/quick-access",
            post(modules::dashboard::add_quick_access),
        )
        .route(
            "/dashboard/quick-access/{id}",
            delete(modules::dashboard::remove_quick_access),
        )
        .route(
            "/announcements",
            get(modules::announcements::get_announcements),
        )
        .route(
            "/announcements/{id}",
            get(modules::announcements::get_announcement),
        );

    // ===== 管理类写端点（portal:admin）：公告管理 + 帮助中心 FAQ/Guide 管理。
    // portal:admin 已由迁移 20261020000024 补入权限字典；角色绑定属授权变更，按 P0-4
    // 非破坏约定不擅绑（未绑定时管理写端点对全员 403，与修复前行为一致，不放宽）。
    let admin_routes = Router::new()
        .route(
            "/announcements",
            post(modules::announcements::create_announcement),
        )
        .route(
            "/announcements/{id}",
            put(modules::announcements::update_announcement),
        )
        .route(
            "/announcements/{id}",
            delete(modules::announcements::delete_announcement),
        )
        .route(
            "/announcements/{id}/pin",
            post(modules::announcements::toggle_announcement_pin),
        );

    let personal_routes = personal_routes
        .route(
            "/announcements/pinned",
            get(modules::announcements::get_pinned_announcements),
        )
        .route("/settings", get(modules::settings::get_user_settings))
        .route("/settings", put(modules::settings::update_user_settings))
        .route(
            "/settings/reset",
            post(modules::settings::reset_user_settings),
        )
        .route(
            "/settings/themes",
            get(modules::settings::get_available_themes),
        )
        .route(
            "/settings/languages",
            get(modules::settings::get_available_languages),
        )
        .route("/search", get(modules::search::global_search))
        .route(
            "/search/suggestions",
            get(modules::search::search_suggestions),
        )
        // V32.0 BFF Phase 2 聚合 API
        .route(
            "/dashboard/business-stats",
            get(modules::aggregation::get_business_stats),
        )
        .route(
            "/dashboard/unified-todos",
            get(modules::aggregation::get_unified_todos),
        )
        .route(
            "/quick-actions",
            get(modules::quick_actions::get_quick_actions),
        )
        .route(
            "/quick-actions/favorites",
            get(modules::quick_actions::get_favorite_actions),
        )
        .route(
            "/quick-actions/{id}/favorite",
            post(modules::quick_actions::toggle_favorite_action),
        )
        .route(
            "/quick-actions/{id}/execute",
            post(modules::quick_actions::execute_quick_action),
        )
        .route(
            "/navigation/menu",
            get(modules::navigation::get_navigation_menu),
        )
        .route(
            "/navigation/pinned",
            get(modules::navigation::get_pinned_apps),
        )
        .route(
            "/navigation/pinned",
            post(modules::navigation::add_pinned_app),
        )
        .route(
            "/navigation/pinned/{id}",
            delete(modules::navigation::remove_pinned_app),
        )
        .route(
            "/navigation/pinned/reorder",
            put(modules::navigation::reorder_pinned_apps),
        )
        // ===== V68.1 A2.4.2: 帮助中心（FAQ + 新手指南） =====
        .route("/help/faqs", get(modules::help::faq::list_faqs))
        .route(
            "/help/faqs/categories",
            get(modules::help::faq::get_faq_categories),
        )
        .route("/help/faqs/{id}", get(modules::help::faq::get_faq))
        .route("/help/guides", get(modules::help::guide::list_guides))
        .route(
            "/help/guides/categories",
            get(modules::help::guide::get_guide_categories),
        )
        .route("/help/guides/{id}", get(modules::help::guide::get_guide));

    let admin_routes = admin_routes
        // Help 管理操作：写操作需 portal:admin（2026-10-24 由注释占位升级为实际权限守卫）
        .route("/help/faqs", post(modules::help::faq::create_faq))
        .route(
            "/help/faqs/{id}",
            put(modules::help::faq::update_faq).delete(modules::help::faq::delete_faq),
        )
        .route("/help/guides", post(modules::help::guide::create_guide))
        .route(
            "/help/guides/{guide_id}/lessons",
            post(modules::help::guide::add_lesson),
        )
        .layer(axum::middleware::from_fn(require_permission(
            "portal:admin",
        )))
        .layer(axum::middleware::from_fn_with_state(
            db.clone(),
            topems_shared_auth::tenant_middleware(),
        ))
        .layer(axum::middleware::from_fn_with_state(
            app_state.auth_state.clone(),
            auth_middleware,
        ));

    let personal_routes = personal_routes
        .layer(axum::middleware::from_fn_with_state(
            db.clone(),
            topems_shared_auth::tenant_middleware(),
        ))
        .layer(axum::middleware::from_fn_with_state(
            app_state.auth_state.clone(),
            auth_middleware,
        ));

    let protected_routes = personal_routes.merge(admin_routes);

    let rate_limit_config = RateLimitConfig::new(200, 60)
        .with_by_user_id(false)
        .with_by_ip(true);
    let rate_limiter = Arc::new(RateLimitMiddleware::new(rate_limit_config));
    let protected_routes = protected_routes.layer(axum::middleware::from_fn({
        let mw = rate_limiter;
        move |req, next| {
            let mw = mw.clone();
            async move { rate_limit_middleware(mw, req, next).await }
        }
    }));

    let protected_routes = protected_routes.with_state(app_state.clone());

    let app = register_routes_with_legacy_alias(
        public_routes,
        "/api/portal",
        &[],
        protected_routes,
    )
    .merge(create_api_info_router("topems-portal"))
    // V33.0 Portal BFF Phase 3: GraphQL 聚合端点
    // V34.0 Portal BFF Phase 4: 新增 Subscription WebSocket 端点
    // V36.0 Phase 5: 新增 GET 方法支持 + Cache-Control 头（CDN 边缘缓存）
    // V37.0 Phase 7: 新增 ETag 头（基于缓存版本号）+ cache-version 端点
    // V39.0 Track E: 查询白名单 + 安全哈希验证 + 审计日志 + 差异化缓存
    .route(
        "/api/portal/graphql",
        post({
            let schema = graphql_schema.clone();
            let db_for_graphql = app_state.db.clone();
            move |headers: axum::http::HeaderMap,
                  axum::Extension(txn_arc): axum::Extension<
                topems_shared_auth::middleware::tenant::RlsTxnCell,
            >,
                  req: async_graphql_axum::GraphQLRequest| {
                let schema = schema.clone();
                async move {
                    let inner = req.into_inner();

                    // V40.0 Track E: 提取客户端 IP
                    let client_ip = modules::graphql_schema::extract_client_ip_from_headers(
                        |name| headers.get(name).and_then(|v| v.to_str().ok()),
                    );

                    // V40.0 Track E: 检查 IP 黑名单
                    if let Err(msg) = modules::graphql_schema::check_ip_blacklist(&client_ip) {
                        return (
                            axum::http::StatusCode::FORBIDDEN,
                            axum::Json(serde_json::json!({
                                "errors": [{ "message": msg.to_string() }],
                                "data": null
                            })),
                        )
                            .into_response();
                    }

                    // V40.0 Track E: 速率限制检查
                    if let Err(msg) = modules::graphql_schema::check_rate_limit(&client_ip) {
                        return (
                            axum::http::StatusCode::TOO_MANY_REQUESTS,
                            axum::Json(serde_json::json!({
                                "errors": [{ "message": msg.to_string() }],
                                "data": null
                            })),
                        )
                            .into_response();
                    }

                    // V39.0 Track E: 提取 APQ 查询哈希
                    let query_hash =
                        modules::graphql_schema::extract_query_hash(&inner.extensions);
                    let operation_name = inner.operation_name.clone();
                    let query_clone = inner.query.clone();

                    // V39.0 Track E: 查询白名单检查
                    if modules::graphql_schema::is_whitelist_enabled() {
                        match &query_hash {
                            Some(hash) => {
                                if !modules::graphql_schema::is_query_allowed(hash) {
                                    return async_graphql_axum::GraphQLResponse::from(
                                        modules::graphql_schema::create_whitelist_error_response(
                                            hash,
                                        ),
                                    )
                                    .into_response();
                                }
                            }
                            None => {
                                return async_graphql_axum::GraphQLResponse::from(
                                    modules::graphql_schema::create_no_hash_error_response(),
                                )
                                .into_response();
                            }
                        }
                    }

                    // V39.0 Track E: 安全哈希验证（查询内容与哈希匹配检查）
                    if let (Some(ref hash), ref query) = (&query_hash, &inner.query) {
                        if !query.is_empty()
                            && !modules::graphql_schema::verify_query_hash(query, hash)
                        {
                            // V40.0 Track E: 记录哈希不匹配安全事件
                            modules::graphql_schema::record_security_event(
                                modules::graphql_schema::SecurityEventType::HashMismatch,
                                Some(client_ip.clone()),
                                Some(hash.clone()),
                                format!("Query content does not match hash '{}'", hash),
                            );
                            return async_graphql_axum::GraphQLResponse::from(
                                modules::graphql_schema::create_hash_mismatch_error_response(hash),
                            )
                            .into_response();
                        }
                    }

                    // V40.0 Track E: 查询深度验证
                    if !query_clone.is_empty() {
                        if let Err(msg) = modules::graphql_schema::validate_query_depth(
                            &query_clone,
                            Some(&client_ip),
                            query_hash.as_deref(),
                        ) {
                            return (
                                axum::http::StatusCode::BAD_REQUEST,
                                axum::Json(serde_json::json!({
                                    "errors": [{ "message": msg.to_string() }],
                                    "data": null
                                })),
                            )
                                .into_response();
                        }
                    }

                    // V40.0 Track E: 查询复杂度验证
                    if !query_clone.is_empty() {
                        if let Err(msg) = modules::graphql_schema::validate_query_complexity(
                            &query_clone,
                            Some(&client_ip),
                            query_hash.as_deref(),
                        ) {
                            return (
                                axum::http::StatusCode::BAD_REQUEST,
                                axum::Json(serde_json::json!({
                                    "errors": [{ "message": msg.to_string() }],
                                    "data": null
                                })),
                            )
                                .into_response();
                        }
                    }

                    // M-1: 请求事务注入 GraphQL 上下文（解析器与 DataLoader 复用同一事务）
                    let inner = inner.data(txn_arc.clone()).data(
                        async_graphql::dataloader::DataLoader::new(
                            modules::graphql_dataloader::TodoLoader::with_request_txn(
                                db_for_graphql.clone(),
                                txn_arc,
                            ),
                            tokio::spawn,
                        ),
                    );
                    let start = std::time::Instant::now();
                    let result = schema.execute(inner).await;
                    let duration_ms = start.elapsed().as_millis() as u64;
                    let success = result.errors.is_empty();

                    // V39.0 Track E: 记录查询审计日志
                    let complexity =
                        modules::graphql_schema::estimate_query_complexity(&query_clone);
                    let depth = modules::graphql_schema::estimate_query_depth(&query_clone);
                    modules::graphql_schema::record_query_audit(
                        modules::graphql_schema::QueryAuditLog {
                            query_hash,
                            operation_name,
                            complexity,
                            depth,
                            duration_ms,
                            user_id: None,
                            timestamp: chrono::Utc::now(),
                            success,
                        },
                    );

                    let resp: async_graphql_axum::GraphQLResponse = result.into();
                    resp.into_response()
                }
            }
        })
        .get({
            let schema = graphql_schema.clone();
            let db_for_graphql = app_state.db.clone();
            move |headers: axum::http::HeaderMap,
                  axum::Extension(txn_arc): axum::Extension<
                topems_shared_auth::middleware::tenant::RlsTxnCell,
            >,
                  req: async_graphql_axum::GraphQLRequest| {
                let schema = schema.clone();
                async move {
                    let inner = req.into_inner();

                    // V40.0 Track E: 提取客户端 IP
                    let client_ip = modules::graphql_schema::extract_client_ip_from_headers(
                        |name| headers.get(name).and_then(|v| v.to_str().ok()),
                    );

                    // V40.0 Track E: 检查 IP 黑名单
                    if let Err(msg) = modules::graphql_schema::check_ip_blacklist(&client_ip) {
                        return (
                            axum::http::StatusCode::FORBIDDEN,
                            [
                                (
                                    axum::http::header::CACHE_CONTROL,
                                    axum::http::HeaderValue::from_static("no-store"),
                                ),
                            ],
                            axum::Json(serde_json::json!({
                                "errors": [{ "message": msg.to_string() }],
                                "data": null
                            })),
                        )
                            .into_response();
                    }

                    // V40.0 Track E: 速率限制检查
                    if let Err(msg) = modules::graphql_schema::check_rate_limit(&client_ip) {
                        return (
                            axum::http::StatusCode::TOO_MANY_REQUESTS,
                            [
                                (
                                    axum::http::header::CACHE_CONTROL,
                                    axum::http::HeaderValue::from_static("no-store"),
                                ),
                            ],
                            axum::Json(serde_json::json!({
                                "errors": [{ "message": msg.to_string() }],
                                "data": null
                            })),
                        )
                            .into_response();
                    }

                    // V39.0 Track E: 提取 APQ 查询哈希
                    let query_hash =
                        modules::graphql_schema::extract_query_hash(&inner.extensions);
                    let operation_name = inner.operation_name.clone();
                    let query_clone = inner.query.clone();

                    // V39.0 Track E: 查询白名单检查
                    if modules::graphql_schema::is_whitelist_enabled() {
                        match &query_hash {
                            Some(hash) => {
                                if !modules::graphql_schema::is_query_allowed(hash) {
                                    let error_resp =
                                        modules::graphql_schema::create_whitelist_error_response(
                                            hash,
                                        );
                                    let body =
                                        serde_json::to_string(&error_resp).unwrap_or_default();
                                    return (
                                        [
                                            (
                                                axum::http::header::CACHE_CONTROL,
                                                axum::http::HeaderValue::from_static("no-store"),
                                            ),
                                            (
                                                axum::http::header::ETAG,
                                                axum::http::HeaderValue::from_static(
                                                    "\"graphql-error\"",
                                                ),
                                            ),
                                        ],
                                        axum::Json(
                                            serde_json::from_str::<serde_json::Value>(&body)
                                                .unwrap_or_default(),
                                        ),
                                    )
                                        .into_response();
                                }
                            }
                            None => {
                                let error_resp =
                                    modules::graphql_schema::create_no_hash_error_response();
                                let body =
                                    serde_json::to_string(&error_resp).unwrap_or_default();
                                return (
                                    [
                                        (
                                            axum::http::header::CACHE_CONTROL,
                                            axum::http::HeaderValue::from_static("no-store"),
                                        ),
                                        (
                                            axum::http::header::ETAG,
                                            axum::http::HeaderValue::from_static(
                                                "\"graphql-error\"",
                                            ),
                                        ),
                                    ],
                                    axum::Json(
                                        serde_json::from_str::<serde_json::Value>(&body)
                                            .unwrap_or_default(),
                                    ),
                                )
                                    .into_response();
                            }
                        }
                    }

                    // V39.0 Track E: 安全哈希验证
                    if let (Some(ref hash), ref query) = (&query_hash, &inner.query) {
                        if !query.is_empty()
                            && !modules::graphql_schema::verify_query_hash(query, hash)
                        {
                            // V40.0 Track E: 记录哈希不匹配安全事件
                            modules::graphql_schema::record_security_event(
                                modules::graphql_schema::SecurityEventType::HashMismatch,
                                Some(client_ip.clone()),
                                Some(hash.clone()),
                                format!("Query content does not match hash '{}'", hash),
                            );
                            let error_resp =
                                modules::graphql_schema::create_hash_mismatch_error_response(hash);
                            let body = serde_json::to_string(&error_resp).unwrap_or_default();
                            return (
                                [
                                    (
                                        axum::http::header::CACHE_CONTROL,
                                        axum::http::HeaderValue::from_static("no-store"),
                                    ),
                                    (
                                        axum::http::header::ETAG,
                                        axum::http::HeaderValue::from_static("\"graphql-error\""),
                                    ),
                                ],
                                axum::Json(
                                    serde_json::from_str::<serde_json::Value>(&body)
                                        .unwrap_or_default(),
                                ),
                            )
                                .into_response();
                        }
                    }

                    // V40.0 Track E: 查询深度验证
                    if !query_clone.is_empty() {
                        if let Err(msg) = modules::graphql_schema::validate_query_depth(
                            &query_clone,
                            Some(&client_ip),
                            query_hash.as_deref(),
                        ) {
                            return (
                                axum::http::StatusCode::BAD_REQUEST,
                                [
                                    (
                                        axum::http::header::CACHE_CONTROL,
                                        axum::http::HeaderValue::from_static("no-store"),
                                    ),
                                ],
                                axum::Json(serde_json::json!({
                                    "errors": [{ "message": msg.to_string() }],
                                    "data": null
                                })),
                            )
                                .into_response();
                        }
                    }

                    // V40.0 Track E: 查询复杂度验证
                    if !query_clone.is_empty() {
                        if let Err(msg) = modules::graphql_schema::validate_query_complexity(
                            &query_clone,
                            Some(&client_ip),
                            query_hash.as_deref(),
                        ) {
                            return (
                                axum::http::StatusCode::BAD_REQUEST,
                                [
                                    (
                                        axum::http::header::CACHE_CONTROL,
                                        axum::http::HeaderValue::from_static("no-store"),
                                    ),
                                ],
                                axum::Json(serde_json::json!({
                                    "errors": [{ "message": msg.to_string() }],
                                    "data": null
                                })),
                            )
                                .into_response();
                        }
                    }

                    // M-1: 请求事务注入 GraphQL 上下文（解析器与 DataLoader 复用同一事务）
                    let inner = inner.data(txn_arc.clone()).data(
                        async_graphql::dataloader::DataLoader::new(
                            modules::graphql_dataloader::TodoLoader::with_request_txn(
                                db_for_graphql.clone(),
                                txn_arc,
                            ),
                            tokio::spawn,
                        ),
                    );
                    let start = std::time::Instant::now();
                    let result = schema.execute(inner).await;
                    let duration_ms = start.elapsed().as_millis() as u64;
                    let success = result.errors.is_empty();

                    // V39.0 Track E: 记录查询审计日志
                    let complexity =
                        modules::graphql_schema::estimate_query_complexity(&query_clone);
                    let depth = modules::graphql_schema::estimate_query_depth(&query_clone);
                    modules::graphql_schema::record_query_audit(
                        modules::graphql_schema::QueryAuditLog {
                            query_hash,
                            operation_name,
                            complexity,
                            depth,
                            duration_ms,
                            user_id: None,
                            timestamp: chrono::Utc::now(),
                            success,
                        },
                    );

                    let body = serde_json::to_string(&result).unwrap_or_default();
                    // V37.0: 基于缓存版本号生成 ETag，订阅事件推送时版本递增使缓存失效
                    let cache_version = modules::graphql_schema::get_cache_version();
                    let etag = axum::http::HeaderValue::from_str(
                        format!("\"graphql-v{}\"", cache_version).as_str(),
                    )
                    .unwrap_or_else(|_| axum::http::HeaderValue::from_static("\"graphql-v0\""));

                    // V39.0 Track E: 基于查询复杂度设置差异化 Cache-Control 头
                    let cache_tier =
                        modules::graphql_schema::determine_cache_tier_for_query(&query_clone);
                    let cache_control =
                        axum::http::HeaderValue::from_static(
                            modules::graphql_schema::cache_control_header(cache_tier),
                        );

                    (
                        [
                            (axum::http::header::CACHE_CONTROL, cache_control),
                            (axum::http::header::ETAG, etag),
                        ],
                        axum::Json(
                            match serde_json::from_str::<serde_json::Value>(&body) {
                                Ok(j) => j,
                                Err(e) => {
                                    tracing::warn!("Failed to deserialize GraphQL cache body: {}", e);
                                    serde_json::Value::Null
                                }
                            },
                        ),
                    )
                        .into_response()
                }
            }
        })
        // M-1: GraphQL 执行链补齐请求事务（与 REST protected 路由一致）
        .layer(axum::middleware::from_fn_with_state(
            db.clone(),
            topems_shared_auth::tenant_middleware(),
        )),
    )
    // V39.0 Track E: 查询白名单管理端点
    // GET /api/portal/graphql/whitelist — 返回白名单状态和前 10 个哈希
    .route(
        "/api/portal/graphql/whitelist",
        get(|| async move {
            let enabled = modules::graphql_schema::is_whitelist_enabled();
            let size = modules::graphql_schema::get_whitelist_size();
            let preview = modules::graphql_schema::get_whitelist_preview(10);
            axum::Json(serde_json::json!({
                "enabled": enabled,
                "size": size,
                "preview": preview,
            }))
        }),
    )
    // V39.0 Track E: 添加查询哈希到白名单
    // POST /api/portal/graphql/whitelist/add — body: { "hash": "..." }
    .route(
        "/api/portal/graphql/whitelist/add",
        post(|body: axum::Json<serde_json::Value>| async move {
            let hash = body
                .get("hash")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            match hash {
                Some(h) => {
                    modules::graphql_schema::add_to_whitelist(h.clone());
                    axum::Json(serde_json::json!({
                        "success": true,
                        "hash": h,
                        "size": modules::graphql_schema::get_whitelist_size(),
                    }))
                }
                None => axum::Json(serde_json::json!({
                    "success": false,
                    "error": "Missing 'hash' field in request body",
                })),
            }
        }),
    )
    // V39.0 Track E: 查询审计日志端点
    // GET /api/portal/graphql/audit-logs?limit=50 — 返回最近的审计日志
    .route(
        "/api/portal/graphql/audit-logs",
        get(|axum::extract::Query(params): axum::extract::Query<
            std::collections::HashMap<String, String>,
       >| async move {
            let limit: usize = params
                .get("limit")
                .and_then(|s| s.parse().ok())
                .unwrap_or(50)
                .min(1000);
            let logs = modules::graphql_schema::get_query_audit_logs(limit);
            let total = modules::graphql_schema::get_audit_log_count();
            axum::Json(serde_json::json!({
                "logs": logs,
                "count": logs.len(),
                "total": total,
            }))
        }),
    )
    // ==================== V40.0 Track E: GraphQL 安全管理端点 ====================
    //
    // GET /api/portal/graphql/security/stats — 安全统计
    .route(
        "/api/portal/graphql/security/stats",
        get(|| async move {
            let stats = modules::graphql_schema::get_security_stats();
            axum::Json(stats)
        }),
    )
    // GET /api/portal/graphql/security/events?limit=50 — 安全事件列表
    .route(
        "/api/portal/graphql/security/events",
        get(|axum::extract::Query(params): axum::extract::Query<
            std::collections::HashMap<String, String>,
       >| async move {
            let limit: usize = params
                .get("limit")
                .and_then(|s| s.parse().ok())
                .unwrap_or(50)
                .min(500);
            let events = modules::graphql_schema::get_security_events(limit);
            let total = modules::graphql_schema::get_security_event_count();
            axum::Json(serde_json::json!({
                "events": events,
                "count": events.len(),
                "total": total,
            }))
        }),
    )
    // GET /api/portal/graphql/security/blacklist — 获取 IP 黑名单列表
    .route(
        "/api/portal/graphql/security/blacklist",
        get(|| async move {
            let list = modules::graphql_schema::get_ip_blacklist();
            let size = modules::graphql_schema::get_ip_blacklist_size();
            axum::Json(serde_json::json!({
                "blacklist": list,
                "size": size,
            }))
        }),
    )
    // POST /api/portal/graphql/security/blacklist/add — 添加 IP 到黑名单
    // body: { "ip": "192.168.1.1" }
    .route(
        "/api/portal/graphql/security/blacklist/add",
        post(|body: axum::Json<serde_json::Value>| async move {
            let ip = body
                .get("ip")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            match ip {
                Some(ip_addr) => {
                    modules::graphql_schema::add_to_ip_blacklist(ip_addr.clone());
                    axum::Json(serde_json::json!({
                        "success": true,
                        "ip": ip_addr,
                        "size": modules::graphql_schema::get_ip_blacklist_size(),
                    }))
                }
                None => axum::Json(serde_json::json!({
                    "success": false,
                    "error": "Missing 'ip' field in request body",
                })),
            }
        }),
    )
    // POST /api/portal/graphql/security/blacklist/remove — 从黑名单移除 IP
    // body: { "ip": "192.168.1.1" }
    .route(
        "/api/portal/graphql/security/blacklist/remove",
        post(|body: axum::Json<serde_json::Value>| async move {
            let ip = body
                .get("ip")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            match ip {
                Some(ip_addr) => {
                    modules::graphql_schema::remove_from_ip_blacklist(&ip_addr);
                    axum::Json(serde_json::json!({
                        "success": true,
                        "ip": ip_addr,
                        "size": modules::graphql_schema::get_ip_blacklist_size(),
                    }))
                }
                None => axum::Json(serde_json::json!({
                    "success": false,
                    "error": "Missing 'ip' field in request body",
                })),
            }
        }),
    )
    // ==================== V41.0 Track E: GraphQL 运维管理端点 ====================
    //
    // GET /api/portal/graphql/ops/discovered-queries — 发现的查询列表
    .route(
        "/api/portal/graphql/ops/discovered-queries",
        get(|axum::extract::Query(params): axum::extract::Query<
            std::collections::HashMap<String, String>,
        >| async move {
            let status = params.get("status").cloned();
            let status_enum = status.as_deref().and_then(|s| match s {
                "new" => Some(modules::graphql_schema::DiscoveryStatus::New),
                "under_review" => Some(modules::graphql_schema::DiscoveryStatus::UnderReview),
                "approved" => Some(modules::graphql_schema::DiscoveryStatus::Approved),
                "rejected" => Some(modules::graphql_schema::DiscoveryStatus::Rejected),
                _ => None,
            });
            let queries = modules::graphql_schema::get_discovered_queries(status_enum);
            axum::Json(serde_json::json!({
                "queries": queries,
                "count": queries.len(),
            }))
        }),
    )
    // POST /api/portal/graphql/ops/discovered-queries/{hash}/approve — 审批通过
    .route(
        "/api/portal/graphql/ops/discovered-queries/{hash}/approve",
        post(|axum::extract::Path(hash): axum::extract::Path<String>| async move {
            let success = modules::graphql_schema::approve_discovered_query(&hash, Some("admin"));
            axum::Json(serde_json::json!({
                "success": success,
                "hash": hash,
            }))
        }),
    )
    // POST /api/portal/graphql/ops/discovered-queries/{hash}/reject — 拒绝
    .route(
        "/api/portal/graphql/ops/discovered-queries/{hash}/reject",
        post(|axum::extract::Path(hash): axum::extract::Path<String>| async move {
            let success = modules::graphql_schema::reject_discovered_query(&hash, Some("admin"));
            axum::Json(serde_json::json!({
                "success": success,
                "hash": hash,
            }))
        }),
    )
    // GET /api/portal/graphql/ops/auto-approval-policy — 获取自动审批策略
    .route(
        "/api/portal/graphql/ops/auto-approval-policy",
        get(|| async move {
            let policy = modules::graphql_schema::get_auto_approval_policy();
            axum::Json(policy)
        }),
    )
    // PUT /api/portal/graphql/ops/auto-approval-policy — 更新自动审批策略
    .route(
        "/api/portal/graphql/ops/auto-approval-policy",
        put(|body: axum::Json<serde_json::Value>| async move {
            use modules::graphql_schema::AutoApprovalPolicyInput;
            let input = AutoApprovalPolicyInput {
                enabled: body.get("enabled").and_then(|v| v.as_bool()),
                min_calls_for_auto: body.get("min_calls_for_auto").and_then(|v| v.as_i64()).map(|v| v as i32),
                max_depth_for_auto: body.get("max_depth_for_auto").and_then(|v| v.as_i64()).map(|v| v as i32),
                max_complexity_for_auto: body.get("max_complexity_for_auto").and_then(|v| v.as_f64()),
                unique_sources_min: body.get("unique_sources_min").and_then(|v| v.as_i64()).map(|v| v as i32),
                min_age_hours: body.get("min_age_hours").and_then(|v| v.as_i64()).map(|v| v as i32),
            };
            let success = modules::graphql_schema::update_auto_approval_policy(input);
            let policy = modules::graphql_schema::get_auto_approval_policy();
            axum::Json(serde_json::json!({
                "success": success,
                "policy": policy,
            }))
        }),
    )
    // POST /api/portal/graphql/ops/auto-approval/scan — 触发自动审批扫描
    .route(
        "/api/portal/graphql/ops/auto-approval/scan",
        post(|| async move {
            let approved = modules::graphql_schema::run_auto_approval_scan();
            axum::Json(serde_json::json!({
                "success": true,
                "approved_count": approved,
            }))
        }),
    )
    // GET /api/portal/graphql/ops/security-report?period=daily — 安全报表
    .route(
        "/api/portal/graphql/ops/security-report",
        get(|axum::extract::Query(params): axum::extract::Query<
            std::collections::HashMap<String, String>,
        >| async move {
            let period = params.get("period").cloned().unwrap_or_else(|| "daily".to_string());
            let report = modules::graphql_schema::generate_security_report(&period);
            axum::Json(report)
        }),
    )
    // GET /api/portal/graphql/ops/performance-tuning — 性能调优建议
    .route(
        "/api/portal/graphql/ops/performance-tuning",
        get(|| async move {
            let suggestions = modules::graphql_schema::get_performance_tuning_suggestions();
            axum::Json(serde_json::json!({
                "suggestions": suggestions,
                "count": suggestions.len(),
            }))
        }),
    )
    // GET /api/portal/graphql/ops/performance-analysis — 性能分析
    .route(
        "/api/portal/graphql/ops/performance-analysis",
        get(|| async move {
            let analysis = modules::graphql_schema::get_performance_analysis();
            axum::Json(analysis)
        }),
    )
    // GET /api/portal/graphql/ops/whitelist-health — 白名单健康度
    .route(
        "/api/portal/graphql/ops/whitelist-health",
        get(|| async move {
            let health = modules::graphql_schema::get_whitelist_health();
            axum::Json(health)
        }),
    )
    // V37.0 Phase 7: CDN 缓存版本查询端点
    // 客户端/CDN 可轮询此端点检查缓存是否过期（轻量级，无需执行 GraphQL 查询）
    .route(
        "/api/portal/graphql/cache-version",
        get(|| async move {
            let version = modules::graphql_schema::get_cache_version();
            (
                [(axum::http::header::CACHE_CONTROL, "no-cache")],
                axum::Json(serde_json::json!({ "cache_version": version })),
            )
        }),
    )
    // V34.0: GraphQL Subscription WebSocket 端点
    // V38.0: 添加连接计数
    .route(
        "/api/portal/graphql/ws",
        get({
            let schema = graphql_schema;
            move |protocol: async_graphql_axum::GraphQLProtocol,
                  ws: axum::extract::WebSocketUpgrade| {
                let schema = schema.clone();
                async move {
                    increment_ws_connections();
                    ws.protocols(async_graphql::http::ALL_WEBSOCKET_PROTOCOLS)
                        .on_upgrade(move |socket| {
                            let schema = schema.clone();
                            async move {
                                let result = async_graphql_axum::GraphQLWebSocket::new(socket, schema, protocol)
                                    .serve()
                                    .await;
                                decrement_ws_connections();
                                result
                            }
                        })
                }
            }
        }),
    )
    // V38.0: 订阅统计端点
    .route(
        "/api/portal/graphql/subscription-stats",
        get(|| async move {
            let ws_connections = get_ws_connection_count();
            let active_subscriptions = modules::graphql_schema::get_active_subscriptions();
            axum::Json(serde_json::json!({
                "ws_connections": ws_connections,
                "active_subscriptions": active_subscriptions,
                "timestamp": chrono::Utc::now().to_rfc3339(),
            }))
        }),
    )
    // V39.0 Phase 9: 事件频道列表端点
    .route(
        "/api/portal/graphql/events",
        get(|| async move {
            axum::Json(serde_json::json!({
                "channels": [
                    {
                        "name": "service_health_changed",
                        "description": "服务健康状态变化（每 30 秒推送）",
                        "filter": null,
                    },
                    {
                        "name": "master_data_changed",
                        "description": "主数据变更事件（客户/供应商/物料/员工等）",
                        "filter": "domain (可选)",
                    },
                    {
                        "name": "notification_received",
                        "description": "通知接收事件",
                        "filter": "user_id (必填)",
                    },
                    {
                        "name": "workflow_task_assigned",
                        "description": "工作流任务分配事件",
                        "filter": "assignee_id (必填)",
                    },
                    {
                        "name": "order_status_changed",
                        "description": "订单状态变更事件",
                        "filter": "order_type (可选)",
                    },
                ],
                "websocket_url": "/api/portal/graphql/ws",
                "timestamp": chrono::Utc::now().to_rfc3339(),
            }))
        }),
    )
    .route(
        "/api/portal/graphiql",
        get(|| async {
            axum::response::Html(r#"<!DOCTYPE html>
<html><head><title>TOPEMS Portal GraphQL</title>
<link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/graphiql@3.0.10/graphiql.min.css">
</head>
<body style="margin:0"><div id="graphiql" style="height:100vh"></div>
<script src="https://cdn.jsdelivr.net/npm/react@18.2.0/umd/react.production.min.js"></script>
<script src="https://cdn.jsdelivr.net/npm/react-dom@18.2.0/umd/react-dom.production.min.js"></script>
<script src="https://cdn.jsdelivr.net/npm/graphiql@3.0.10/graphiql.min.js"></script>
<script src="https://cdn.jsdelivr.net/npm/@graphiql/toolkit@0.11.2/dist/index.umd.js"></script>
<script>window.onload=()=>{const wsUrl=`ws://${location.host}/api/portal/graphql/ws`;const fetcher=GraphiQLToolkit.createGraphiQLFetcher({url:'/api/portal/graphql',subscriptionUrl:wsUrl});const r=ReactDOM.createRoot(document.getElementById('graphiql'));r.render(React.createElement(GraphiQL,{fetcher}));};</script>
</body></html>"#)
        }),
    )
    .route(
        "/api-docs/openapi.json",
        get(|| async {
            serde_json::to_string_pretty(&ApiDoc::openapi()).unwrap_or_else(|e| {
                tracing::error!("Failed to serialize OpenAPI spec: {}", e);
                "{}".to_string()
            })
        }),
    )
    // ==================== V42.0 Track E: GraphQL 企业级安全端点 ====================
    //
    // GET /api/portal/graphql/security/field-permissions — 字段权限列表
    .route(
        "/api/portal/graphql/security/field-permissions",
        get(|axum::extract::Query(params): axum::extract::Query<
            std::collections::HashMap<String, String>,
        >| async move {
            let entity_type = params.get("entity_type").cloned();
            let permissions =
                modules::graphql_schema::get_field_permissions(entity_type.as_deref());
            axum::Json(serde_json::json!({
                "permissions": permissions,
                "count": permissions.len(),
            }))
        }),
    )
    // POST /api/portal/graphql/security/field-permissions — 设置字段权限
    .route(
        "/api/portal/graphql/security/field-permissions",
        post(|body: axum::Json<serde_json::Value>| async move {
            use modules::graphql_schema::{set_field_permission, FieldPermission};
            let entity_type = body
                .get("entity_type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let field_name = body
                .get("field_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let allowed_roles = body
                .get("allowed_roles")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let denied_roles = body
                .get("denied_roles")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let condition = body
                .get("condition")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let perm = FieldPermission {
                entity_type,
                field_name,
                allowed_roles,
                denied_roles,
                condition,
            };
            set_field_permission(perm.clone());
            axum::Json(serde_json::json!({ "success": true, "permission": perm }))
        }),
    )
    // DELETE /api/portal/graphql/security/field-permissions — 移除字段权限
    .route(
        "/api/portal/graphql/security/field-permissions",
        delete(|body: axum::Json<serde_json::Value>| async move {
            let entity_type = body
                .get("entity_type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let field_name = body
                .get("field_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let success =
                modules::graphql_schema::remove_field_permission(&entity_type, &field_name);
            axum::Json(serde_json::json!({
                "success": success,
                "entity_type": entity_type,
                "field_name": field_name,
            }))
        }),
    )
    // GET /api/portal/graphql/security/masking-rules — 掩码规则列表
    .route(
        "/api/portal/graphql/security/masking-rules",
        get(|axum::extract::Query(params): axum::extract::Query<
            std::collections::HashMap<String, String>,
        >| async move {
            let entity_type = params.get("entity_type").cloned();
            let rules = modules::graphql_schema::get_masking_rules(entity_type.as_deref());
            axum::Json(serde_json::json!({
                "rules": rules,
                "count": rules.len(),
            }))
        }),
    )
    // POST /api/portal/graphql/security/masking-rules — 设置掩码规则
    .route(
        "/api/portal/graphql/security/masking-rules",
        post(|body: axum::Json<serde_json::Value>| async move {
            use modules::graphql_schema::{set_masking_rule, MaskingRule, MaskType};
            let entity_type = body
                .get("entity_type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let field_name = body
                .get("field_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let mask_type = body
                .get("mask_type")
                .and_then(|v| v.as_str())
                .map(MaskType::from_str)
                .unwrap_or(MaskType::Full);
            let exempt_roles = body
                .get("exempt_roles")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let rule = MaskingRule {
                entity_type,
                field_name,
                mask_type,
                exempt_roles,
            };
            set_masking_rule(rule.clone());
            axum::Json(serde_json::json!({ "success": true, "rule": rule }))
        }),
    )
    // DELETE /api/portal/graphql/security/masking-rules — 移除掩码规则
    .route(
        "/api/portal/graphql/security/masking-rules",
        delete(|body: axum::Json<serde_json::Value>| async move {
            let entity_type = body
                .get("entity_type")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let field_name = body
                .get("field_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let success =
                modules::graphql_schema::remove_masking_rule(&entity_type, &field_name);
            axum::Json(serde_json::json!({
                "success": success,
                "entity_type": entity_type,
                "field_name": field_name,
            }))
        }),
    )
    // GET /api/portal/graphql/security/field-access-audits — 字段访问审计
    .route(
        "/api/portal/graphql/security/field-access-audits",
        get(|axum::extract::Query(params): axum::extract::Query<
            std::collections::HashMap<String, String>,
        >| async move {
            let limit = params
                .get("limit")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(100);
            let entity_type = params.get("entity_type").cloned();
            let audits = modules::graphql_schema::get_field_access_audits(limit, entity_type.as_deref());
            let total = modules::graphql_schema::get_field_access_audit_count();
            axum::Json(serde_json::json!({
                "audits": audits,
                "count": audits.len(),
                "total": total,
            }))
        }),
    )
    // GET /api/portal/graphql/security/data-change-audits — 数据变更审计
    .route(
        "/api/portal/graphql/security/data-change-audits",
        get(|axum::extract::Query(params): axum::extract::Query<
            std::collections::HashMap<String, String>,
        >| async move {
            let limit = params
                .get("limit")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(100);
            let entity_type = params.get("entity_type").cloned();
            let audits = modules::graphql_schema::get_data_change_audits(limit, entity_type.as_deref());
            let total = modules::graphql_schema::get_data_change_audit_count();
            axum::Json(serde_json::json!({
                "audits": audits,
                "count": audits.len(),
                "total": total,
            }))
        }),
    )
    // GET /api/portal/graphql/security/config — 安全配置
    .route(
        "/api/portal/graphql/security/config",
        get(|| async move {
            let config = modules::graphql_schema::get_security_config();
            axum::Json(config)
        }),
    )
    // PUT /api/portal/graphql/security/config — 更新安全配置
    .route(
        "/api/portal/graphql/security/config",
        put(|body: axum::Json<serde_json::Value>| async move {
            use modules::graphql_schema::{update_security_config, SecurityConfig};
            let current = modules::graphql_schema::get_security_config();
            let new_config = SecurityConfig {
                field_permissions_enabled: body
                    .get("field_permissions_enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(current.field_permissions_enabled),
                data_masking_enabled: body
                    .get("data_masking_enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(current.data_masking_enabled),
                field_audit_enabled: body
                    .get("field_audit_enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(current.field_audit_enabled),
                data_change_audit_enabled: body
                    .get("data_change_audit_enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(current.data_change_audit_enabled),
                default_deny: body
                    .get("default_deny")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(current.default_deny),
                audit_sensitive_fields_only: body
                    .get("audit_sensitive_fields_only")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(current.audit_sensitive_fields_only),
            };
            let config = update_security_config(new_config);
            axum::Json(serde_json::json!({ "success": true, "config": config }))
        }),
    );

    // ===== batch40 路由分类修正：运维/管理面整组收编为 admin_ops_routes。
    // V51.0 起新增的 17 个运维模块（schema-versioning / adaptive-execution / intelligent-gateway /
    // subscription-manager / edge-computing / security-v1 / persisted-query / realtime-processing /
    // version-control / query-optimizer / orchestration / deep-federation / gateway-security /
    // gateway-monitoring / streaming-processing / ai-ops / deployment-manager）此前整组
    // `.route("/api/portal/...")` 直接挂在 app 主链上，仅靠最外层 auth_middleware 兜底——
    // 任意已登录用户即可执行部署/回滚/查询网关等运维写操作（328 条真实裸奔的主体）。
    // 现抽为独立子路由，与下方 admin_routes 同栈挂 require_permission("portal:admin")
    // （DB 核实：admin/superadmin 已在 core_role_permissions 持有该码，employee 不持有）。
    // 个人自助面（todos/notifications/settings/dashboard/announcements 读/help 读等）保持
    // personal_routes 不动，避免误伤正常用户。
    let admin_ops_routes = Router::new()
        // ==================== batch41: monitoring 5 条从 personal_routes 迁入运维面 ====================
        // 语义：系统运维面（查服务/指标/告警/日志、确认告警），非个人自服务；
        // handler 无 Claims 参数，纯转发 monitor 服务，须挂 portal:admin。
        // URL 零变更：原 personal_routes 挂 /api/portal 前缀，此处写全路径保持一致。
        .route(
            "/api/portal/monitoring/services",
            get(modules::monitoring::get_monitoring_services),
        )
        .route(
            "/api/portal/monitoring/metrics",
            get(modules::monitoring::get_monitoring_metrics),
        )
        .route(
            "/api/portal/monitoring/alerts",
            get(modules::monitoring::get_monitoring_alerts),
        )
        .route(
            "/api/portal/monitoring/alerts/{id}",
            post(modules::monitoring::acknowledge_alert),
        )
        .route(
            "/api/portal/monitoring/logs",
            get(modules::monitoring::get_monitoring_logs),
        )
        // ==================== V51.0 Phase 21: GraphQL Schema 演进 + 破坏性变更检测 + 版本协商 ====================
        // POST /api/portal/schema-versioning/schema/versions — 发布新 Schema 版本
        .route(
            "/api/portal/schema-versioning/schema/versions",
            post(modules::schema_versioning::handlers::publish_schema_version_handler),
        )
        // GET /api/portal/schema-versioning/schema/versions — 列出 Schema 版本
        .route(
            "/api/portal/schema-versioning/schema/versions",
            get(modules::schema_versioning::handlers::list_schema_versions_handler),
        )
        // GET /api/portal/schema-versioning/schema/versions/{version} — 获取指定版本
        .route(
            "/api/portal/schema-versioning/schema/versions/{version}",
            get(modules::schema_versioning::handlers::get_schema_version_handler),
        )
        // PUT /api/portal/schema-versioning/schema/versions/{version}/rollback — 回滚到指定版本
        .route(
            "/api/portal/schema-versioning/schema/versions/{version}/rollback",
            put(modules::schema_versioning::handlers::rollback_schema_handler),
        )
        // GET /api/portal/schema-versioning/schema/current — 获取当前 Schema
        .route(
            "/api/portal/schema-versioning/schema/current",
            get(modules::schema_versioning::handlers::get_current_schema_handler),
        )
        // POST /api/portal/schema-versioning/schema/compare — 对比 Schema 兼容性
        .route(
            "/api/portal/schema-versioning/schema/compare",
            post(modules::schema_versioning::handlers::compare_schemas_handler),
        )
        // POST /api/portal/schema-versioning/schema/detect-breaking — 检测破坏性变更
        .route(
            "/api/portal/schema-versioning/schema/detect-breaking",
            post(modules::schema_versioning::handlers::detect_breaking_changes_handler),
        )
        // POST /api/portal/schema-versioning/negotiate — 版本协商
        .route(
            "/api/portal/schema-versioning/negotiate",
            post(modules::schema_versioning::handlers::negotiate_version_handler),
        )
        // GET /api/portal/schema-versioning/versions/supported — 获取支持的版本列表
        .route(
            "/api/portal/schema-versioning/versions/supported",
            get(modules::schema_versioning::handlers::get_supported_versions_handler),
        )
        // PUT /api/portal/schema-versioning/versions/{version}/deprecate — 废弃版本
        .route(
            "/api/portal/schema-versioning/versions/{version}/deprecate",
            put(modules::schema_versioning::handlers::deprecate_version_handler),
        )
        // ==================== V52.0 Phase 22: 自适应执行引擎 + AI 查询优化 + 流式订阅增强 ====================
        // --- 自适应执行引擎 ---
        // POST /api/portal/adaptive-execution/execute — 执行自适应查询
        .route(
            "/api/portal/adaptive-execution/execute",
            post(modules::adaptive_execution::execute_adaptive_query_handler),
        )
        // GET /api/portal/adaptive-execution/execution/profile/{hash} — 获取执行配置
        .route(
            "/api/portal/adaptive-execution/execution/profile/{hash}",
            get(modules::adaptive_execution::get_execution_profile_handler),
        )
        // GET /api/portal/adaptive-execution/execution/metrics — 获取执行指标
        .route(
            "/api/portal/adaptive-execution/execution/metrics",
            get(modules::adaptive_execution::get_execution_metrics_handler),
        )
        // POST /api/portal/adaptive-execution/execution/configure — 配置执行策略
        .route(
            "/api/portal/adaptive-execution/execution/configure",
            post(modules::adaptive_execution::configure_strategy_handler),
        )
        // --- AI 查询优化 ---
        // POST /api/portal/adaptive-execution/optimize — 优化查询
        .route(
            "/api/portal/adaptive-execution/optimize",
            post(modules::adaptive_execution::optimize_query_handler),
        )
        // POST /api/portal/adaptive-execution/analyze — 分析查询计划
        .route(
            "/api/portal/adaptive-execution/analyze",
            post(modules::adaptive_execution::analyze_query_handler),
        )
        // GET /api/portal/adaptive-execution/optimization/suggestions — 获取优化建议
        .route(
            "/api/portal/adaptive-execution/optimization/suggestions",
            get(modules::adaptive_execution::get_optimization_suggestions_handler),
        )
        // POST /api/portal/adaptive-execution/optimization/batch — 批量优化
        .route(
            "/api/portal/adaptive-execution/optimization/batch",
            post(modules::adaptive_execution::batch_optimize_handler),
        )
        // --- 流式订阅 ---
        // POST /api/portal/adaptive-execution/streams — 创建流
        .route(
            "/api/portal/adaptive-execution/streams",
            post(modules::adaptive_execution::create_stream_handler),
        )
        // GET /api/portal/adaptive-execution/streams — 流列表
        .route(
            "/api/portal/adaptive-execution/streams",
            get(modules::adaptive_execution::list_streams_handler),
        )
        // GET /api/portal/adaptive-execution/streams/{id} — 获取流详情
        .route(
            "/api/portal/adaptive-execution/streams/{id}",
            get(modules::adaptive_execution::get_stream_handler),
        )
        // DELETE /api/portal/adaptive-execution/streams/{id} — 关闭流
        .route(
            "/api/portal/adaptive-execution/streams/{id}",
            delete(modules::adaptive_execution::close_stream_handler),
        )
        // POST /api/portal/adaptive-execution/streams/{id}/subscribe — 订阅流
        .route(
            "/api/portal/adaptive-execution/streams/{id}/subscribe",
            post(modules::adaptive_execution::subscribe_stream_handler),
        )
        // DELETE /api/portal/adaptive-execution/streams/{id}/unsubscribe — 取消订阅
        .route(
            "/api/portal/adaptive-execution/streams/{id}/unsubscribe",
            delete(modules::adaptive_execution::unsubscribe_stream_handler),
        )
        // GET /api/portal/adaptive-execution/streams/metrics — 流指标
        .route(
            "/api/portal/adaptive-execution/streams/metrics",
            get(modules::adaptive_execution::stream_metrics_handler),
        )
        // ==================== V53.0 Phase 24: GraphQL 智能网关 — AI 驱动查询路由 + 自动 Schema Stitching ====================
        // --- AI 查询路由 ---
        // --- 自动 Schema Stitching ---
        // ==================== V54.0 BFF Phase 24: GraphQL 订阅网关 + 消息队列集成 + 实时推送优化 ====================
        // --- 订阅网关 ---
        // --- 消息队列 ---
        // --- 推送优化 ---
        // ==================== V54.0 Phase 25: GraphQL 边缘计算 — 边缘渲染 + 全球加速 + 低延迟响应 ====================
        // --- 边缘渲染 ---
        // --- 全球加速 ---
        // --- 低延迟响应 ---
        // ==================== V55.0 BFF Phase 25: GraphQL 安全网关 + 零信任架构 + 数据脱敏 ====================
        // --- Security Gateway ---
        // --- Zero Trust ---
        // --- Data Masking ---
        // ==================== V55.0 BFF Phase 26: GraphQL 持久化演进 — 持久化查询 V2 + 版本化缓存 + 边缘持久化 ====================
        // --- 持久化查询 V2 ---
        // --- 版本化缓存 ---
        // --- 边缘持久化 ---
        // ==================== V56.0 BFF Phase 27: GraphQL 实时演进 — 订阅持久化 + 消息重放 + 实时聚合 ====================
        // --- 订阅持久化 ---
        // --- 消息重放 ---
        // --- 实时聚合 ---
        // ==================== V56.0 BFF Phase 26: GraphQL API 版本管理 + 灰度流量切换 + 向后兼容保证 ====================
        // --- API 版本管理 ---
        // --- 灰度流量切换 ---
        // --- 向后兼容保证 ---
        // ==================== V57.0 BFF Phase 28: GraphQL 查询优化 — 编译优化 + 查询计划 + 执行加速 ====================
        // --- 编译优化 ---
        // --- 查询计划 ---
        // --- 执行加速 ---
        // ==================== V57.0 BFF Phase 27: GraphQL 网关编排 + 服务发现 + 动态路由 ====================
        // --- 网关编排 ---
        // --- 服务发现 ---
        // --- 动态路由 ---
        // ==================== V58.0 GraphQL 联邦深化: 跨服务一致性 + 分布式查询 + 联邦认证 ====================
        // --- 跨服务一致性 ---
        // --- 分布式查询 ---
        // --- 联邦认证 ---
        // ==================== V58.0 BFF Phase 28: GraphQL 网关安全 V2 + 审计追踪 + 访问控制 ====================
        // --- 网关安全 V2 ---
        // POST /gateway-security/validate-token — 验证 Token
        .route(
            "/api/portal/gateway-security/validate-token",
            post(modules::gateway_security::validate_token_handler),
        )
        // POST /gateway-security/authenticate — 认证检查
        .route(
            "/api/portal/gateway-security/authenticate",
            post(modules::gateway_security::authenticate_handler),
        )
        // GET /gateway-security/incidents — 安全事件列表
        .route(
            "/api/portal/gateway-security/incidents",
            get(modules::gateway_security::get_incidents_handler),
        )
        // POST /gateway-security/policies — 创建安全策略
        .route(
            "/api/portal/gateway-security/policies",
            post(modules::gateway_security::create_security_policy_handler),
        )
        // GET /gateway-security/policies — 安全策略列表
        .route(
            "/api/portal/gateway-security/policies",
            get(modules::gateway_security::list_security_policies_handler),
        )
        // PUT /gateway-security/policies/{id} — 更新安全策略
        .route(
            "/api/portal/gateway-security/policies/{id}",
            put(modules::gateway_security::update_security_policy_handler),
        )
        // --- 审计追踪 ---
        // POST /gateway-security/audit/write — 写入审计条目
        .route(
            "/api/portal/gateway-security/audit/write",
            post(modules::gateway_security::write_audit_handler),
        )
        // GET /gateway-security/audit/query — 查询审计条目
        .route(
            "/api/portal/gateway-security/audit/query",
            get(modules::gateway_security::query_audit_handler),
        )
        // GET /gateway-security/audit/actor/{id} — 按演员查询审计
        .route(
            "/api/portal/gateway-security/audit/actor/{id}",
            get(modules::gateway_security::get_audit_by_actor_handler),
        )
        // GET /gateway-security/audit/resource/{type}/{id} — 按资源查询审计
        .route(
            "/api/portal/gateway-security/audit/resource/{type}/{id}",
            get(modules::gateway_security::get_audit_by_resource_handler),
        )
        // GET /gateway-security/audit/summary — 审计汇总
        .route(
            "/api/portal/gateway-security/audit/summary",
            get(modules::gateway_security::get_audit_summary_handler),
        )
        // POST /gateway-security/audit/export — 导出审计数据
        .route(
            "/api/portal/gateway-security/audit/export",
            post(modules::gateway_security::export_audit_handler),
        )
        // --- 访问控制 ---
        // POST /gateway-security/access/evaluate — 评估访问
        .route(
            "/api/portal/gateway-security/access/evaluate",
            post(modules::gateway_security::evaluate_access_handler),
        )
        // POST /gateway-security/access/grant — 授权
        .route(
            "/api/portal/gateway-security/access/grant",
            post(modules::gateway_security::grant_access_handler),
        )
        // DELETE /gateway-security/access/{id} — 撤销权限
        .route(
            "/api/portal/gateway-security/access/{id}",
            delete(modules::gateway_security::revoke_access_handler),
        )
        // GET /gateway-security/access/policies — 访问策略列表
        .route(
            "/api/portal/gateway-security/access/policies",
            get(modules::gateway_security::list_access_policies_handler),
        )
        // POST /gateway-security/access/policy — 创建访问策略
        .route(
            "/api/portal/gateway-security/access/policy",
            post(modules::gateway_security::create_access_policy_handler),
        )
        // GET /gateway-security/permissions/user/{id} — 用户权限
        .route(
            "/api/portal/gateway-security/permissions/user/{id}",
            get(modules::gateway_security::get_user_permissions_handler),
        )
        // POST /gateway-security/access/simulate — 模拟访问
        .route(
            "/api/portal/gateway-security/access/simulate",
            post(modules::gateway_security::simulate_access_handler),
        )
        // ==================== V59.0 BFF Phase 29: GraphQL 网关监控 + 性能追踪 + 异常检测 ====================
        // --- 网关监控 ---
        // POST /gateway-monitoring/metric — 记录指标
        .route(
            "/api/portal/gateway-monitoring/metric",
            post(modules::gateway_monitoring::record_metric_handler),
        )
        // GET /gateway-monitoring/metrics — 获取指标列表
        .route(
            "/api/portal/gateway-monitoring/metrics",
            get(modules::gateway_monitoring::get_metrics_handler),
        )
        // GET /gateway-monitoring/health — 网关健康检查
        .route(
            "/api/portal/gateway-monitoring/health",
            get(modules::gateway_monitoring::get_health_handler),
        )
        // GET /gateway-monitoring/dashboard — 仪表盘数据
        .route(
            "/api/portal/gateway-monitoring/dashboard",
            get(modules::gateway_monitoring::get_dashboard_handler),
        )
        // GET /gateway-monitoring/metric/history — 指标历史
        .route(
            "/api/portal/gateway-monitoring/metric/{metric_name}/history",
            get(modules::gateway_monitoring::get_metric_history_handler),
        )
        // POST /gateway-monitoring/threshold — 设置告警阈值
        .route(
            "/api/portal/gateway-monitoring/threshold",
            post(modules::gateway_monitoring::set_threshold_handler),
        )
        // GET /gateway-monitoring/thresholds — 获取告警阈值
        .route(
            "/api/portal/gateway-monitoring/thresholds",
            get(modules::gateway_monitoring::get_thresholds_handler),
        )
        // --- 性能追踪 ---
        // POST /gateway-monitoring/trace/start — 启动追踪
        .route(
            "/api/portal/gateway-monitoring/trace/start",
            post(modules::gateway_monitoring::start_trace_handler),
        )
        // POST /gateway-monitoring/trace/end — 结束追踪
        .route(
            "/api/portal/gateway-monitoring/trace/end",
            post(modules::gateway_monitoring::end_trace_handler),
        )
        // POST /gateway-monitoring/trace/resolver — 添加 Resolver 计时
        .route(
            "/api/portal/gateway-monitoring/trace/resolver",
            post(modules::gateway_monitoring::add_resolver_timing_handler),
        )
        // GET /gateway-monitoring/trace/{id} — 获取追踪详情
        .route(
            "/api/portal/gateway-monitoring/trace/{id}",
            get(modules::gateway_monitoring::get_trace_handler),
        )
        // GET /gateway-monitoring/traces — 追踪列表
        .route(
            "/api/portal/gateway-monitoring/traces",
            get(modules::gateway_monitoring::list_traces_handler),
        )
        // GET /gateway-monitoring/slow-queries — 慢查询列表
        .route(
            "/api/portal/gateway-monitoring/slow-queries",
            get(modules::gateway_monitoring::get_slow_queries_handler),
        )
        // GET /gateway-monitoring/performance — 性能汇总
        .route(
            "/api/portal/gateway-monitoring/performance",
            get(modules::gateway_monitoring::get_performance_handler),
        )
        // POST /gateway-monitoring/traces/export — 导出追踪数据
        .route(
            "/api/portal/gateway-monitoring/traces/export",
            post(modules::gateway_monitoring::export_traces_handler),
        )
        // --- 异常检测 ---
        // POST /gateway-monitoring/anomaly/detect — 异常检测
        .route(
            "/api/portal/gateway-monitoring/anomaly/detect",
            post(modules::gateway_monitoring::detect_anomalies_handler),
        )
        // GET /gateway-monitoring/anomalies — 异常事件列表
        .route(
            "/api/portal/gateway-monitoring/anomalies",
            get(modules::gateway_monitoring::get_anomalies_handler),
        )
        // POST /gateway-monitoring/anomaly/model — 创建检测模型
        .route(
            "/api/portal/gateway-monitoring/anomaly/model",
            post(modules::gateway_monitoring::create_model_handler),
        )
        // PUT /gateway-monitoring/anomaly/model/{id} — 更新检测模型
        .route(
            "/api/portal/gateway-monitoring/anomaly/model/{id}",
            put(modules::gateway_monitoring::update_model_handler),
        )
        // GET /gateway-monitoring/anomaly/models — 检测模型列表
        .route(
            "/api/portal/gateway-monitoring/anomaly/models",
            get(modules::gateway_monitoring::get_models_handler),
        )
        // GET /gateway-monitoring/anomaly/summary — 异常检测汇总
        .route(
            "/api/portal/gateway-monitoring/anomaly/summary",
            get(modules::gateway_monitoring::get_anomaly_summary_handler),
        )
        // POST /gateway-monitoring/anomaly/model/{id}/train — 训练模型
        .route(
            "/api/portal/gateway-monitoring/anomaly/model/{id}/train",
            post(modules::gateway_monitoring::train_model_handler),
        )
        // ==================== V59.0 GraphQL 实时深化: 流式订阅 V2 + 消息去重 + 背压控制 ====================
        // --- 流式订阅 V2 ---
        // --- 消息去重 ---
        // --- 背压控制 ---
        // ==================== V60.0 GraphQL AI 运维: 智能查询路由 + 自动缓存 + 自愈机制 ====================
        // --- 智能查询路由 ---
        // --- 自动缓存 ---
        // --- 自愈机制 ---
        // ==================== V60.0 BFF Phase 30: GraphQL 网关部署 + 配置管理 + 回滚策略 ====================
        // --- 网关部署 ---
        // --- 配置管理 ---
        // --- 回滚策略 ---
        // 与上方 admin_routes 完全同栈：require_permission(portal:admin) → tenant → auth
        // 租户上下文由 tenant_middleware + Db::scope 提供（不重复挂 shared-db rls_middleware）
        .layer(axum::middleware::from_fn(require_permission(
            "portal:admin",
        )))
        .layer(axum::middleware::from_fn_with_state(
            db.clone(),
            topems_shared_auth::tenant_middleware(),
        ))
        .layer(axum::middleware::from_fn_with_state(
            app_state.auth_state.clone(),
            auth_middleware,
        ));

    // ===== 运维管理面（portal:admin）收编结束：合并回主 app，再套全局外层中间件 =====
    let app = app
        .merge(admin_ops_routes)
        .layer(axum::middleware::from_fn(telemetry_middleware))
        .layer(axum::middleware::from_fn(request_context_middleware))
        // V65: Portal BFF 统一认证——graphql/管理端点此前绕过 auth 链（无 token 可查业务数据），
        // 在最外层补 auth_middleware（is_public_path 豁免 /health、login 等；cors 在其外保证预检放行）
        .layer(axum::middleware::from_fn_with_state(
            app_state.auth_state.clone(),
            auth_middleware,
        ))
        .layer(cors)
        .layer(tower_cookies::CookieManagerLayer::new());

    let app = app.with_state(app_state.clone());
    Ok(app)
}
