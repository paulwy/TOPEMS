//! 请求上下文响应头（遗留 12-06-08）
//!
//! 单体入口的 `/api/*` 响应此前只有 `/health` 带 `x-request-id`，验收与排障
//! 只能按时间戳对账。判据两条：
//!   1. 入站带 `x-request-id` → 响应原样复用（链路可串联）；
//!   2. 入站不带 → 响应生成一个 UUID，且 `x-trace-id` 同时存在。

use axum::routing::get;

fn app() -> axum::Router {
    axum::Router::new()
        .route("/api/demo", get(|| async { "ok" }))
        .layer(axum::middleware::from_fn(
            topems_shared_core::logging::request_context_middleware,
        ))
}

#[tokio::test]
async fn echoes_incoming_request_id() {
    let server = axum_test::TestServer::new(app());
    let resp = server
        .get("/api/demo")
        .add_header("x-request-id", "req-abc")
        .await;

    assert_eq!(resp.status_code(), 200);
    assert_eq!(resp.header("x-request-id"), "req-abc");
    assert!(
        !resp.header("x-trace-id").is_empty(),
        "x-trace-id 必须随请求上下文回写"
    );
}

#[tokio::test]
async fn generates_request_id_when_absent() {
    let server = axum_test::TestServer::new(app());
    let resp = server.get("/api/demo").await;

    let id = resp
        .header("x-request-id")
        .to_str()
        .expect("request id 必须是可见 ASCII")
        .to_string();
    assert_eq!(id.len(), 36, "缺失时生成 UUID，实际：{id}");
    assert!(uuid::Uuid::parse_str(&id).is_ok(), "不是合法 UUID：{id}");
    assert!(!resp.header("x-trace-id").is_empty());
}
