//! create_session 租户/用户身份口径的 db-tests 回归。
//!
//! 覆盖 hbtykj review（2026-12-13）建议：
//! - 无租户上下文（claims 与 body 都没有）→ 400 `tenant_required`，且不写零租户行；
//! - 普通用户 claims 带租户 → 201，`tenant_id`/`user_id` 落 claims 身份，
//!   即使 body 伪造 tenant_id/user_id 也不采信。
//!
//! 运行：`cargo test -p topems-ai --features db-tests --test copilot_session_tenant_test`
//! 需要 `TEST_DATABASE_URL` 指向已迁移的测试库（与本 crate 其他 db-tests 一致）。

#![cfg(feature = "db-tests")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::sync::Arc;

use axum::body::to_bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::{Extension, Json};
use sqlx::PgPool;
use uuid::Uuid;

use topems_ai::handlers::business_copilot_handlers::{
    create_session, CopilotAppState, CreateSessionRequest,
};
use topems_shared_auth::auth::Claims;
use topems_shared_auth::middleware::tenant::{
    rls_request_tenant, scope_request_tenant, RlsTxnCell,
};
use topems_shared_db::scope::Db;

fn test_database_url() -> String {
    std::env::var("TEST_DATABASE_URL")
        .expect("[test-dsn] 未设置 TEST_DATABASE_URL：db-tests 必须显式提供测试库 DSN，禁止回退")
}

fn test_claims(tenant_id: Option<Uuid>, sub: &str) -> Claims {
    Claims {
        sub: sub.to_string(),
        username: "tenant-user".to_string(),
        role: "tenant_admin".to_string(),
        roles: vec!["tenant_admin".to_string()],
        permissions: vec![],
        is_superuser: false,
        exp: 9_999_999_999,
        iat: 1_700_000_000,
        email: None,
        department: None,
        tenant_id: tenant_id.map(|t| t.to_string()),
        department_id: None,
        position_id: None,
        position_code: None,
        must_change_password: false,
    }
}

fn test_state(pool: PgPool) -> CopilotAppState {
    CopilotAppState::new(Db::new(pool, "core, public"))
}

async fn begin_request_txn(pool: &PgPool) -> RlsTxnCell {
    let txn = pool.begin().await.expect("开启测试事务失败");
    Arc::new(tokio::sync::Mutex::new(Some(txn)))
}

/// 测试库若未跑迁移，补一张最小 `core.ai_conversations`；已迁移则直接复用真实表。
async fn ensure_table(pool: &PgPool) {
    sqlx::raw_sql(
        r#"
        CREATE SCHEMA IF NOT EXISTS core;
        CREATE TABLE IF NOT EXISTS core.ai_conversations (
            id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
            tenant_id uuid NOT NULL,
            user_id varchar(128) NOT NULL,
            title varchar(200) NOT NULL DEFAULT '新对话',
            module varchar(64) DEFAULT 'erp',
            messages jsonb NOT NULL DEFAULT '[]'::jsonb,
            selected_records jsonb NOT NULL DEFAULT '[]'::jsonb,
            context_data jsonb NOT NULL DEFAULT '{}'::jsonb,
            created_at timestamptz NOT NULL DEFAULT now(),
            updated_at timestamptz NOT NULL DEFAULT now()
        );
        "#,
    )
    .execute(pool)
    .await
    .expect("建测试表失败");
}

async fn cleanup_tenant(pool: &PgPool, tenant: Uuid) {
    let mut txn = pool.begin().await.expect("清理事务失败");
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(tenant.to_string())
        .execute(&mut *txn)
        .await
        .ok();
    sqlx::query("DELETE FROM core.ai_conversations WHERE tenant_id = $1")
        .bind(tenant)
        .execute(&mut *txn)
        .await
        .ok();
    txn.commit().await.ok();
}

async fn response_json(resp: axum::response::Response) -> (StatusCode, serde_json::Value) {
    let status = resp.status();
    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("读取响应体失败");
    let value = serde_json::from_slice(&bytes).expect("响应体不是合法 JSON");
    (status, value)
}

#[tokio::test]
async fn create_session_without_tenant_returns_400() {
    let pool = PgPool::connect(&test_database_url())
        .await
        .expect("连接测试库失败");
    ensure_table(&pool).await;

    let state = test_state(pool.clone());
    let claims = test_claims(None, &Uuid::new_v4().to_string());
    // 400 在取事务之前返回，cell 内无需真实事务。
    let cell: RlsTxnCell = Arc::new(tokio::sync::Mutex::new(None));
    let req = CreateSessionRequest {
        user_id: "anonymous".to_string(),
        module: Some("erp".to_string()),
        tenant_id: None,
    };

    let resp = create_session(Extension(cell), State(state), Extension(claims), Json(req))
        .await
        .into_response();

    let (status, body) = response_json(resp).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "tenant_required");

    // 没有任何会话被写入（无租户即 fail-closed）。
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM core.ai_conversations")
        .fetch_one(&pool)
        .await
        .expect("统计会话行数失败");
    assert_eq!(count, 0, "400 路径不得写入会话行");
}

#[tokio::test]
async fn create_session_with_tenant_persists_claims_identity() {
    let pool = PgPool::connect(&test_database_url())
        .await
        .expect("连接测试库失败");
    ensure_table(&pool).await;

    let tenant = Uuid::new_v4();
    let user = Uuid::new_v4();
    let state = test_state(pool.clone());
    let claims = test_claims(Some(tenant), &user.to_string());
    let cell = begin_request_txn(&pool).await;

    // body 故意伪造 tenant_id/user_id，普通用户态必须被忽略。
    let req = CreateSessionRequest {
        user_id: "anonymous".to_string(),
        module: Some("erp".to_string()),
        tenant_id: Some(Uuid::new_v4().to_string()),
    };

    let resp = scope_request_tenant(rls_request_tenant(&claims), async move {
        create_session(Extension(cell), State(state), Extension(claims), Json(req))
            .await
            .into_response()
    })
    .await;

    let (status, body) = response_json(resp).await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "有租户的建会话应返回 201: {body}"
    );
    assert_eq!(body["tenant_id"], tenant.to_string());
    assert_eq!(body["user_id"], user.to_string());

    let session_id = body["session_id"]
        .as_str()
        .expect("响应缺少 session_id")
        .to_string();
    let session_id = Uuid::parse_str(&session_id).expect("session_id 不是合法 UUID");

    // 回读确认落库身份来自 claims，而非 body 伪造值。
    let row: (Uuid, String) =
        sqlx::query_as("SELECT tenant_id, user_id FROM core.ai_conversations WHERE id = $1")
            .bind(session_id)
            .fetch_one(&pool)
            .await
            .expect("应能回读到刚创建的会话");
    assert_eq!(row.0, tenant);
    assert_eq!(row.1, user.to_string());

    cleanup_tenant(&pool, tenant).await;
}
