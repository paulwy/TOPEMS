#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
//! C2 退役探针（2026-12-01）：`embedded.rs` 删掉 245 + 66 条零消费 REST 路由后，
//! 17 个退役模块（245 + 66 条路由）的路径必须同时从**路由表**和**对外 OpenAPI 契约**里消失。
//!
//! 两处判据都是运行时构造的，不是文本 grep：
//! 1. `build_router` 能成功返回——axum 对同一路径重复注册 method 会 panic，
//!    构造成功即证明路由表内部自洽；
//! 2. `ApiDoc::openapi()` 是 `/api-docs/openapi.json` 的真实输出源，
//!    断言退役前缀不在其 `paths` 里，即证明对外不再宣称这些 API。
//!
//! 连接池用 `connect_lazy`，本测试不需要数据库在跑。

use axum::Router;
use sqlx::postgres::PgPoolOptions;
use topems_portal::embedded::build_router;
use topems_portal::shared::AppState;
use topems_portal::ApiDoc;
use utoipa::OpenApi;

/// 17 个已退役模块的路径前缀（13 + 4 补盘模块）。
const RETIRED_PREFIXES: &[&str] = &[
    "/api/portal/ai-ops",
    "/api/portal/deep-federation",
    "/api/portal/deployment-manager",
    "/api/portal/edge-computing",
    "/api/portal/intelligent-gateway",
    "/api/portal/orchestration",
    "/api/portal/persisted-query",
    "/api/portal/query-optimizer",
    "/api/portal/realtime-processing",
    "/api/portal/security-v1",
    "/api/portal/streaming-processing",
    "/api/portal/subscription-manager",
    "/api/portal/version-control",
    // 第三批（66 条，2026-12-01 同日）：
    "/api/portal/adaptive-execution",
    "/api/portal/gateway-monitoring",
    "/api/portal/gateway-security",
    "/api/portal/schema-versioning",
];

#[tokio::test]
async fn router_builds_after_retirement() {
    std::env::set_var(
        "JWT_SECRET",
        "test-only-jwt-secret-0123456789abcdef0123456789abcdef",
    );
    std::env::set_var(
        "JWT_REFRESH_SECRET",
        "test-only-refresh-secret-0123456789abcdef0123456789",
    );
    let dsn = std::env::var("TOPEMS_TEST_DSN")
        .unwrap_or_else(|_| "postgres:///topems_prod?host=/tmp".to_string());
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect_lazy(&dsn)
        .expect("构造惰性连接池失败");
    let _app = build_router(pool.clone(), pool, None, Router::<AppState>::new())
        .await
        .expect("build_router 失败：路由表自相矛盾（多半是删除后 method 冲突）");
}

#[test]
fn openapi_no_longer_advertises_retired_paths() {
    let spec = ApiDoc::openapi();
    let paths: Vec<&String> = spec.paths.paths.keys().collect();
    assert!(!paths.is_empty(), "OpenAPI paths 为空，注册表被误清");

    let leaked: Vec<&&String> = paths
        .iter()
        .filter(|p| RETIRED_PREFIXES.iter().any(|pre| p.starts_with(pre)))
        .collect();
    assert!(
        leaked.is_empty(),
        "OpenAPI 仍在宣称已退役路径：{leaked:?}"
    );
}

/// 保留的路由与 GraphQL 必须仍在契约里——防「一刀切」误删。
#[test]
fn openapi_keeps_live_paths() {
    let spec = ApiDoc::openapi();
    let keys: Vec<&String> = spec.paths.paths.keys().collect();
    // 注意：personal_routes 的 utoipa 注解写的是相对路径（挂 /api/portal 前缀前），
    // 所以契约键是 "/todos" 而不是 "/api/portal/todos"。
    for want in ["/todos", "/services", "/announcements"] {
        assert!(
            keys.iter().any(|p| p.as_str() == want),
            "{want} 从 OpenAPI 契约里消失了，误删"
        );
    }
}

/// 源码守恒：`embedded.rs` 里不得再出现退役前缀的字符串字面量，
/// 且路由条目数不得超过退役后的 90（新增合法路由请同步上调此常量）。
///
/// 这条不是「文本启发式判断调用方」，而是数量守恒——加回任何一条退役路由都会让它红。
#[test]
fn embedded_source_has_no_retired_route_literals() {
    let src = include_str!("../src/embedded.rs");
    for pre in RETIRED_PREFIXES {
        let needle = format!("\"{pre}");
        assert!(
            !src.contains(&needle),
            "embedded.rs 仍含退役路径字面量 {needle}"
        );
    }
    let count = src.matches(".route(").count();
    assert!(
        count <= 90,
        "路由条目 {count} 条 > 90：退役后又加回了路由，请确认是否应恢复"
    );
}
