#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
//! P1-1 回归：公告创建占位符错位曾导致 `created_at` 绑到状态文本、`tenant_id` 绑到时间戳，
//! 运行期 500（`column "created_at" is of type timestamp ... but expression is of type text`）。
//! 本用例钉住修好后的行为：合法入参 200，回读行的时间戳/租户/状态正确；
//! 缺少必填（标题/作者）必须返回 4xx，而不是裸 500。
#![cfg(feature = "db-tests")]

#[path = "common/app_state.rs"]
mod app_state;

use axum::extract::State;
use axum::http::HeaderMap;
use axum::{Extension, Json};
use sqlx::PgPool;
use uuid::Uuid;

use app_state::{tenant_claims, test_api_state};
use topems_erp::models::CreateAnnouncementRequest;
use topems_erp::modules::announcement::create_announcement;

type RlsTxnCell =
    std::sync::Arc<tokio::sync::Mutex<Option<sqlx::Transaction<'static, sqlx::Postgres>>>>;

/// 与 `tenant_middleware` 一致：BEGIN + 事务级 GUC。
async fn begin_request_txn(pool: &PgPool, tenant: Uuid) -> RlsTxnCell {
    let mut txn = pool.begin().await.unwrap();
    sqlx::query(
        "SELECT set_config('app.tenant_id', $1, true), \
                set_config('app.rls_system', $2, true)",
    )
    .bind(tenant.to_string())
    .bind("off")
    .execute(&mut *txn)
    .await
    .unwrap();
    std::sync::Arc::new(tokio::sync::Mutex::new(Some(txn)))
}

async fn setup_schema(pool: &PgPool) {
    sqlx::raw_sql(
        r#"
        CREATE SCHEMA IF NOT EXISTS erp;
        CREATE TABLE IF NOT EXISTS erp.announcements (
            id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
            title VARCHAR(255) NOT NULL,
            content TEXT,
            author VARCHAR(255) NOT NULL,
            status VARCHAR(50) NOT NULL DEFAULT 'draft',
            priority VARCHAR(50),
            publish_at TIMESTAMPTZ,
            expire_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP,
            deleted_at TIMESTAMPTZ,
            tenant_id UUID,
            title_en VARCHAR(255),
            content_en TEXT
        );
        "#,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn tenant_of(pool: &PgPool, id: Uuid) -> Option<Uuid> {
    sqlx::query_scalar("SELECT tenant_id FROM erp.announcements WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
        .unwrap()
}

topems_test_support::sqlx_dsn_guard!();

#[sqlx::test(migrations = false)]
async fn create_announcement_succeeds_and_binds_tenant(pool: PgPool) {
    setup_schema(&pool).await;
    let state = test_api_state(pool.clone());
    let tenant = Uuid::new_v4();
    let headers = HeaderMap::new();

    let resp = create_announcement(
        State(state),
        headers,
        Extension(tenant_claims(tenant)),
        Extension(begin_request_txn(&pool, tenant).await),
        Json(CreateAnnouncementRequest {
            title: "P1-1 回归公告".to_string(),
            content: Some("占位符对齐后创建应成功".to_string()),
            title_en: None,
            content_en: None,
            category: None,
            author: "tester".to_string(),
            priority: Some("normal".to_string()),
            expire_at: None,
        }),
    )
    .await;

    assert_eq!(resp.code, 200, "创建公告必须成功: {}", resp.message);
    let ann = resp.data.unwrap();

    // 租户必须落到 claims 租户（占位符错位时 tenant_id 会被绑成时间戳）。
    assert_eq!(
        tenant_of(&pool, ann.id).await,
        Some(tenant),
        "公告必须落 claims 租户"
    );
    assert_eq!(ann.title, "P1-1 回归公告");
    assert_eq!(ann.author, "tester");
    // 默认状态为草稿；时间戳必须落库（错位时 created_at 绑到文本会直接 500）。
    assert_eq!(ann.status, "draft");
    assert!(
        ann.created_at.timestamp() > 0,
        "created_at 必须为非空时间戳"
    );
    assert!(
        ann.updated_at.timestamp() > 0,
        "updated_at 必须为非空时间戳"
    );
}

#[sqlx::test(migrations = false)]
async fn create_announcement_rejects_blank_title(pool: PgPool) {
    setup_schema(&pool).await;
    let state = test_api_state(pool.clone());
    let tenant = Uuid::new_v4();
    let headers = HeaderMap::new();

    let resp = create_announcement(
        State(state),
        headers,
        Extension(tenant_claims(tenant)),
        Extension(begin_request_txn(&pool, tenant).await),
        Json(CreateAnnouncementRequest {
            title: String::new(),
            content: None,
            title_en: None,
            content_en: None,
            category: None,
            author: "tester".to_string(),
            priority: None,
            expire_at: None,
        }),
    )
    .await;

    assert_eq!(
        resp.code, 400,
        "空标题应返回 4xx 校验错误，而非裸 500: code={} msg={}",
        resp.code, resp.message
    );
    assert!(resp.data.is_none());
}

#[sqlx::test(migrations = false)]
async fn create_announcement_rejects_blank_author(pool: PgPool) {
    setup_schema(&pool).await;
    let state = test_api_state(pool.clone());
    let tenant = Uuid::new_v4();
    let headers = HeaderMap::new();

    let resp = create_announcement(
        State(state),
        headers,
        Extension(tenant_claims(tenant)),
        Extension(begin_request_txn(&pool, tenant).await),
        Json(CreateAnnouncementRequest {
            title: "缺作者公告".to_string(),
            content: None,
            title_en: None,
            content_en: None,
            category: None,
            author: String::new(),
            priority: None,
            expire_at: None,
        }),
    )
    .await;

    assert_eq!(
        resp.code, 400,
        "空作者应返回 4xx 校验错误，而非裸 500: code={} msg={}",
        resp.code, resp.message
    );
    assert!(resp.data.is_none());
}
