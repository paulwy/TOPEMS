//! 发薪计算 handler（`PUT /api/hrm/payroll-runs/{id}/calculate`）两条关键分支的真库用例。
//!
//! 为什么需要它：#2024 把发薪基数改成「合同薪资优先，缺失回退档案月薪」，并把「一个可发薪员工
//! 都没有」从「静默生成 0 元 0 人周期」改成明确 400。基数口径由 `modules::payroll::payroll_source_db_tests`
//! 覆盖；本文件补的是**handler 分支**——空集合必须 400、有员工必须把真实条数与总额回写进 run。
//!
//! 只认 `TEST_DATABASE_URL`，未设置整组跳过。空集合用例全程不提交；成功用例会提交（handler 自己
//! 提交请求事务），因此收尾按租户逐表清理种子行。
//!
//! **覆盖边界**：不验租户隔离（隔离由 rls-coverage / check-tenant-context 覆盖）；测试角色若是
//! 超管或表属主，RLS 会被绕过，所以断言只针对本次种子的 id，不做全表计数断言。

use std::sync::Arc;
use std::time::Instant;

use axum::extract::{Path, State};
use axum::Extension;
use bigdecimal::BigDecimal;
use sqlx::PgPool;
use topems_hrm::modules::payroll::calculate_payroll_run;
use topems_hrm::modules::ApiState;
use topems_shared_auth::auth::AuthState;
use topems_shared_auth::middleware::tenant::RlsTxnCell;
use topems_shared_auth::security::encryption::{FieldEncryptionService, KeyManager};
use topems_shared_core::config::CacheConfig;
use topems_shared_core::health::SystemMetrics;
use topems_shared_core::l2_cache::{AsyncL2Cache, L2CacheConfig};
use topems_shared_db::scope::Db;
use topems_shared_event::cache::InMemoryCache;
use uuid::Uuid;

/// 测试 JWT / Refresh 密钥：满足 32 字符校验，且不等于 `AuthState` 的开发默认值。
const TEST_JWT_SECRET: &str = "topems-hrm-db-test-jwt-secret-key-0123456789";
const TEST_REFRESH_SECRET: &str = "topems-hrm-db-test-refresh-secret-0123456789";

async fn test_pool() -> Option<PgPool> {
    match std::env::var("TEST_DATABASE_URL") {
        Ok(dsn) if !dsn.trim().is_empty() => Some(
            PgPool::connect(&dsn)
                .await
                .expect("[db-tests] 测试库连接失败"),
        ),
        _ => {
            eprintln!(
                "[SKIP] TEST_DATABASE_URL 未设置，payroll 计算 handler DB 用例跳过（cargo test 无需 DB）"
            );
            None
        }
    }
}

/// handler 只用 `RlsTxnCell`，`ApiState` 是签名要求但不会被读取；这里给一份最小可用实例。
fn api_state(pool: PgPool) -> ApiState {
    ApiState {
        db: Db::new(pool.clone(), "hrm, public, shared"),
        system_pool: pool,
        auth_state: AuthState::new(
            TEST_JWT_SECRET.to_string(),
            TEST_REFRESH_SECRET.to_string(),
            24,
        ),
        metrics: Arc::new(SystemMetrics::new()),
        start_time: Instant::now(),
        cache: Arc::new(InMemoryCache::new(CacheConfig::default())),
        encryption: Arc::new(FieldEncryptionService::new(KeyManager::new(&[7u8; 32]))),
        event_publisher: None,
        employee_cache: Arc::new(AsyncL2Cache::new_l1_only(L2CacheConfig::default())),
    }
}

async fn seed_draft_run(conn: &mut sqlx::PgConnection, tenant: Uuid, pay_period: &str) -> Uuid {
    sqlx::query_scalar(
        r#"
        INSERT INTO hrm.payroll_runs (id, tenant_id, pay_period, status, created_at, updated_at)
        VALUES ($1, $2, $3, 'draft', NOW(), NOW())
        RETURNING id
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(tenant)
    .bind(pay_period)
    .fetch_one(&mut *conn)
    .await
    .expect("种子薪资周期")
}

async fn seed_active_employee(
    conn: &mut sqlx::PgConnection,
    tenant: Uuid,
    employee_number: &str,
    monthly_salary: Option<BigDecimal>,
) -> Uuid {
    sqlx::query_scalar(
        r#"
        INSERT INTO hrm.employees (
            id, tenant_id, employee_number, name, status, hire_date,
            monthly_salary, created_at, updated_at
        )
        VALUES ($1, $2, $3, $4, 'active', DATE '2026-01-05', $5, NOW(), NOW())
        RETURNING id
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(tenant)
    .bind(employee_number)
    .bind(format!("DB 计算用例 {employee_number}"))
    .bind(monthly_salary)
    .fetch_one(&mut *conn)
    .await
    .expect("种子员工")
}

async fn begin_with_tenant(
    pool: &PgPool,
    tenant: Uuid,
) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut txn = pool.begin().await.expect("开启事务");
    sqlx::query("SELECT set_config('app.tenant_id', $1, true)")
        .bind(tenant.to_string())
        .execute(&mut *txn)
        .await
        .expect("设置租户上下文");
    txn
}

/// 无可发薪员工：必须 400 且带明确原因，而不是生成 0 元 0 人周期。
#[tokio::test]
async fn calculate_without_payable_employees_returns_400() {
    let Some(pool) = test_pool().await else {
        return;
    };
    let tenant = Uuid::new_v4();
    let mut txn = begin_with_tenant(&pool, tenant).await;
    let run_id = seed_draft_run(&mut txn, tenant, "2026-12").await;

    let cell: RlsTxnCell = Arc::new(tokio::sync::Mutex::new(Some(txn)));
    let resp = calculate_payroll_run(
        State(api_state(pool.clone())),
        Path(run_id),
        Extension(cell.clone()),
    )
    .await;

    assert_eq!(resp.code, 400, "空集合必须 400，实际 {}", resp.code);
    assert!(!resp.success, "空集合不能回 success");
    assert!(
        resp.message.contains("没有可参与发薪的员工"),
        "400 原因要可解释，实际：{}",
        resp.message
    );
    assert!(resp.data.is_none(), "400 不应带 run 数据");

    // handler 在 400 分支不提交，事务还在 cell 里，收尾回滚。
    let mut guard = cell.lock().await;
    if let Some(t) = guard.take() {
        t.rollback().await.expect("回滚空集合事务");
    }
}

/// 有可发薪员工：真实条数与总额写回 run，明细逐人落库。
#[tokio::test]
async fn calculate_with_payable_employee_writes_real_totals() {
    let Some(pool) = test_pool().await else {
        return;
    };
    let tenant = Uuid::new_v4();
    let mut txn = begin_with_tenant(&pool, tenant).await;
    let run_id = seed_draft_run(&mut txn, tenant, "2026-12").await;
    let employee_id = seed_active_employee(
        &mut txn,
        tenant,
        "C-01",
        Some("8000".parse::<BigDecimal>().expect("金额字面量")),
    )
    .await;

    let cell: RlsTxnCell = Arc::new(tokio::sync::Mutex::new(Some(txn)));
    let resp = calculate_payroll_run(
        State(api_state(pool.clone())),
        Path(run_id),
        Extension(cell.clone()),
    )
    .await;

    assert!(
        resp.success,
        "有员工应成功，实际 {}：{}",
        resp.code, resp.message
    );
    let run = resp.data.as_ref().expect("成功必须回 run");
    assert_eq!(run.id, run_id);
    assert_eq!(run.employee_count, 1, "员工数应来自真实聚合");
    assert_eq!(
        run.total_amount,
        "8000".parse::<BigDecimal>().expect("金额字面量"),
        "总额应等于档案月薪（无生效合同回退）"
    );
    assert_eq!(run.status.to_string(), "calculated");

    // 成功分支 handler 已提交，按租户清理种子行。
    let mut cleanup = begin_with_tenant(&pool, tenant).await;
    sqlx::query("DELETE FROM hrm.payroll_items WHERE payroll_run_id = $1")
        .bind(run_id)
        .execute(&mut *cleanup)
        .await
        .expect("清理薪资明细");
    sqlx::query("DELETE FROM hrm.payroll_runs WHERE id = $1")
        .bind(run_id)
        .execute(&mut *cleanup)
        .await
        .expect("清理薪资周期");
    sqlx::query("DELETE FROM hrm.employees WHERE id = $1")
        .bind(employee_id)
        .execute(&mut *cleanup)
        .await
        .expect("清理员工");
    cleanup.commit().await.expect("清理提交");
}
