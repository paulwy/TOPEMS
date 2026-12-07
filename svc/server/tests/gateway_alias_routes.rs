//! 网关别名路由守卫（2026-12-08）
//!
//! `/api/mf/*` 与 `/api/reports*` 是前端 baseURL 直连的根前缀，2026-12 才接到 core。
//! axum 在 `.route` / `.nest` 插入路由时就会检测路径冲突并 panic，所以「能构建出
//! Router」本身即是「无 Overlapping route」的判据，不需要起进程、不连数据库。
//!
//! 这里按实际装配顺序复刻：网关直挂路由（registry.rs）+ 两条别名 nest。

use axum::routing::{get, post};

#[test]
fn gateway_alias_paths_do_not_conflict() {
    let mf = axum::Router::<()>::new()
        .route("/registry", get(|| async { "ok" }).post(|| async { "ok" }));
    let reports = axum::Router::<()>::new()
        .route("/", get(|| async { "ok" }))
        .route("/{id}", get(|| async { "ok" }))
        .route("/{id}/refresh", post(|| async { "ok" }));

    let _router: axum::Router = axum::Router::new()
        .route("/api/docs", get(|| async { "ok" }))
        .route("/api/openapi.json", get(|| async { "ok" }))
        .route("/api/{svc}/health", get(|| async { "ok" }))
        .route(
            "/plugin-health/{code}/api/plugins/info",
            get(|| async { "ok" }),
        )
        .route(
            "/plugin-health/{code}/api/plugins/health",
            get(|| async { "ok" }),
        )
        .nest("/api/mf", mf)
        .nest("/api/reports", reports);
}
