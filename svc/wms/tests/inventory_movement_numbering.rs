#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
//! P1 补测（2026-10-07）：inventory_movement 移动单号生成规则。
//! 覆盖 MV-YYYYMMDD-NNNNNN 格式、同 tenant 序号递增、跨 tenant 隔离。
//! sqlx::test 临时库 + 最小建表（对齐 wms.inventory_movements 关键列）。
//!
//! 2026-12-07：编号生成改用 `Db::scope_with` 建作用域，作用域要求 task-local 租户上下文
//! （缺失即 `RLS context missing` fail-closed），因此用例与中间件同口径先注入
//! `scope_request_tenant`，再传 `wms_db(&pool)` 构造的作用域视图。
#![cfg(feature = "db-tests")]

use sqlx::PgPool;
use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
use topems_wms::modules::inventory_movement::generate_movement_no;
use topems_wms::shared::scope::wms_db;

async fn setup_schema(pool: &PgPool) {
    sqlx::query("CREATE SCHEMA IF NOT EXISTS wms")
        .execute(pool)
        .await
        .unwrap();
    // 最小列集：generate_movement_no 只依赖 tenant_id + movement_no（COUNT + LIKE）
    sqlx::query(
        r#"CREATE TABLE IF NOT EXISTS wms.inventory_movements (
            id            TEXT PRIMARY KEY,
            movement_no   TEXT NOT NULL,
            tenant_id     UUID NOT NULL
        )"#,
    )
    .execute(pool)
    .await
    .unwrap();
}

topems_test_support::sqlx_dsn_guard!();
#[sqlx::test(migrations = false)]
async fn empty_table_yields_first_sequence(pool: PgPool) {
    setup_schema(&pool).await;
    let tenant = uuid::Uuid::new_v4();
    let today = chrono::Utc::now().format("%Y%m%d").to_string();
    let db = wms_db(&pool);

    let no = scope_request_tenant(
        RlsRequestTenant {
            tenant,
            system: false,
        },
        async {
            let mut txn = pool.begin().await.unwrap();
            let no = generate_movement_no(&db, &mut txn, tenant).await.unwrap();
            txn.rollback().await.unwrap();
            no
        },
    )
    .await;

    assert_eq!(no, format!("MV-{}-000001", today));
}

#[sqlx::test(migrations = false)]
async fn sequence_increments_within_tenant(pool: PgPool) {
    setup_schema(&pool).await;
    let tenant = uuid::Uuid::new_v4();
    let today = chrono::Utc::now().format("%Y%m%d").to_string();
    let db = wms_db(&pool);

    let (no1, no2) = scope_request_tenant(
        RlsRequestTenant {
            tenant,
            system: false,
        },
        async {
            let mut txn = pool.begin().await.unwrap();
            let no1 = generate_movement_no(&db, &mut txn, tenant).await.unwrap();
            sqlx::query(
                "INSERT INTO wms.inventory_movements (id, movement_no, tenant_id) VALUES ($1, $2, $3)",
            )
            .bind("m-1")
            .bind(&no1)
            .bind(tenant)
            .execute(&mut *txn)
            .await
            .unwrap();
            let no2 = generate_movement_no(&db, &mut txn, tenant).await.unwrap();
            txn.rollback().await.unwrap();
            (no1, no2)
        },
    )
    .await;

    assert_eq!(no1, format!("MV-{}-000001", today));
    assert_eq!(no2, format!("MV-{}-000002", today));
}

#[sqlx::test(migrations = false)]
async fn sequence_is_isolated_per_tenant(pool: PgPool) {
    setup_schema(&pool).await;
    let tenant_a = uuid::Uuid::new_v4();
    let tenant_b = uuid::Uuid::new_v4();
    let today = chrono::Utc::now().format("%Y%m%d").to_string();
    let db = wms_db(&pool);

    let (no_a, no_b) = scope_request_tenant(
        RlsRequestTenant {
            tenant: tenant_a,
            system: false,
        },
        async {
            let mut txn = pool.begin().await.unwrap();
            let no_a = generate_movement_no(&db, &mut txn, tenant_a).await.unwrap();
            sqlx::query(
                "INSERT INTO wms.inventory_movements (id, movement_no, tenant_id) VALUES ($1, $2, $3)",
            )
            .bind("m-a")
            .bind(&no_a)
            .bind(tenant_a)
            .execute(&mut *txn)
            .await
            .unwrap();
            let no_b = scope_request_tenant(
                RlsRequestTenant {
                    tenant: tenant_b,
                    system: false,
                },
                async { generate_movement_no(&db, &mut txn, tenant_b).await.unwrap() },
            )
            .await;
            txn.rollback().await.unwrap();
            (no_a, no_b)
        },
    )
    .await;

    assert_eq!(no_a, format!("MV-{}-000001", today));
    assert_eq!(no_b, format!("MV-{}-000001", today));
}
