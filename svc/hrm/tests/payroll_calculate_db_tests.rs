//! 发薪计算 handler（`PUT /api/hrm/payroll-runs/{id}/calculate`）两条关键分支的真库用例。
//!
//! 为什么需要它：#2024 把发薪基数改成「合同薪资优先，缺失回退档案月薪」，并把「一个可发薪员工
//! 都没有」从「静默生成 0 元 0 人周期」改成明确 400。基数口径由
//! `modules::payroll::payroll_source_db_tests` 覆盖；本文件补的是 **handler 分支**——空集合必须
//! 400、有员工必须把真实条数与总额回写进 run、明细按人落库。
//!
//! 跑法：`TEST_DATABASE_URL=... cargo test -p topems-hrm --features db-tests --test payroll_calculate_db_tests`。
//! CI 的 `Gate · DB integration tests` job 会跑（本文件在 `db-tests` feature 下编译）。
//!
//! **覆盖边界**：不验租户隔离，声明见 `modules/payroll.rs` 里 `payroll_source_db_tests` 的文档注释
//! （唯一出处，避免两处各写一份口径）。
//!
//! **RLS 前提**：两条用例的判定都依赖「连接看不到别的租户」。测试角色是超管或 `BYPASSRLS` 时
//! RLS 被绕过，库里任何其它在职员工都会进来——那种连接下本文件会显式跳过（见 `rls_enforced`），
//! 而不是给出一个受库内容影响的结论。CI 的 db-tests job 用 `topems_db_test`（NOBYPASSRLS），
//! 因此 CI 上这两条是真跑的。

#![cfg(feature = "db-tests")]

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

fn bd(s: &str) -> BigDecimal {
    s.parse::<BigDecimal>().expect("金额字面量")
}

/// DSN 走 `topems-test-support`：未设置返回 None（整组跳过），并带生产库特征拦截。
async fn test_pool() -> Option<PgPool> {
    let Some(dsn) = topems_test_support::try_test_database_url() else {
        eprintln!("[SKIP] TEST_DATABASE_URL 未设置，payroll 计算 handler DB 用例跳过");
        return None;
    };
    Some(
        PgPool::connect(&dsn)
            .await
            .expect("[db-tests] 测试库连接失败"),
    )
}

/// 连接是否仍受 RLS 约束（非超管且非 BYPASSRLS）。为 false 时全集合断言没有意义。
async fn rls_enforced(pool: &PgPool) -> bool {
    sqlx::query_scalar::<_, bool>(
        "SELECT NOT (rolsuper OR rolbypassrls) FROM pg_roles WHERE rolname = current_user",
    )
    .fetch_one(pool)
    .await
    .expect("查询当前角色是否绕过 RLS")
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

/// 清掉本次种子行。**必须在任何断言之前调用**：成功分支 handler 已经提交请求事务，
/// 一旦断言失败 panic 跳出，残留会让下一轮的全集合口径继续漂移（越跑越红）。
async fn cleanup_seeds(pool: &PgPool, tenant: Uuid, run_id: Uuid, employee_id: Uuid) {
    let mut cleanup = begin_with_tenant(pool, tenant).await;
    for sql in [
        "DELETE FROM hrm.payroll_items WHERE payroll_run_id = $1",
        "DELETE FROM hrm.payroll_runs WHERE id = $1",
    ] {
        if let Err(e) = sqlx::query(sql).bind(run_id).execute(&mut *cleanup).await {
            eprintln!("[WARN] 清理种子失败（{sql}）：{e}");
        }
    }
    if let Err(e) = sqlx::query("DELETE FROM hrm.employees WHERE id = $1")
        .bind(employee_id)
        .execute(&mut *cleanup)
        .await
    {
        eprintln!("[WARN] 清理种子员工失败：{e}");
    }
    if let Err(e) = cleanup.commit().await {
        eprintln!("[WARN] 清理事务提交失败：{e}");
    }
}

/// 无可发薪员工：必须 400 且带明确原因，而不是生成 0 元 0 人周期。
#[tokio::test]
async fn calculate_without_payable_employees_returns_400() {
    let Some(pool) = test_pool().await else {
        return;
    };
    if !rls_enforced(&pool).await {
        eprintln!(
            "[SKIP] 当前连接是超管 / BYPASSRLS，RLS 被绕过时「看不到任何可发薪员工」这个前提不成立；\
             本用例由 CI 的非超管角色 topems_db_test 真跑"
        );
        return;
    }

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

    // handler 在 400 分支不提交，事务还在 cell 里；先收尾回滚，再断言。
    let mut guard = cell.lock().await;
    if let Some(t) = guard.take() {
        if let Err(e) = t.rollback().await {
            eprintln!("[WARN] 回滚空集合事务失败：{e}");
        }
    }
    drop(guard);

    assert_eq!(resp.code, 400, "空集合必须 400，实际 {}", resp.code);
    assert!(!resp.success, "空集合不能回 success");
    assert!(
        resp.message.contains("没有可参与发薪的员工"),
        "400 原因要可解释，实际：{}",
        resp.message
    );
    assert!(resp.data.is_none(), "400 不应带 run 数据");
}

/// 有可发薪员工：真实条数与总额写回 run，明细逐人落库且金额取自档案月薪（无生效合同）。
#[tokio::test]
async fn calculate_with_payable_employee_writes_real_totals() {
    let Some(pool) = test_pool().await else {
        return;
    };
    if !rls_enforced(&pool).await {
        eprintln!(
            "[SKIP] 当前连接是超管 / BYPASSRLS，全集合口径会混入其它租户员工；\
             本用例的严格断言由 CI 的非超管角色 topems_db_test 验证"
        );
        return;
    }

    let tenant = Uuid::new_v4();
    let mut txn = begin_with_tenant(&pool, tenant).await;
    let run_id = seed_draft_run(&mut txn, tenant, "2026-12").await;
    let employee_id = seed_active_employee(&mut txn, tenant, "C-01", Some(bd("8000"))).await;

    let cell: RlsTxnCell = Arc::new(tokio::sync::Mutex::new(Some(txn)));
    let resp = calculate_payroll_run(
        State(api_state(pool.clone())),
        Path(run_id),
        Extension(cell.clone()),
    )
    .await;

    // 成功分支 handler 已提交请求事务。明细要读就得带租户上下文（RLS 会对无 app.tenant_id
    // 的连接直接过滤掉），所以先开一个租户事务读、回滚，再清种子 —— 两步都在断言之前，
    // 断言失败 panic 也留不下种子，也不会把「读不到明细」误判成「没落库」。
    let mut read = begin_with_tenant(&pool, tenant).await;
    let items: Vec<(Uuid, BigDecimal)> = match sqlx::query_as(
        "SELECT employee_id, gross_amount FROM hrm.payroll_items WHERE payroll_run_id = $1",
    )
    .bind(run_id)
    .fetch_all(&mut *read)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            let _ = read.rollback().await;
            cleanup_seeds(&pool, tenant, run_id, employee_id).await;
            panic!("读取薪资明细失败：{e}");
        }
    };
    let _ = read.rollback().await;
    cleanup_seeds(&pool, tenant, run_id, employee_id).await;

    assert!(
        resp.success,
        "有员工应成功，实际 {}：{}",
        resp.code, resp.message
    );
    let run = resp.data.as_ref().expect("成功必须回 run");
    assert_eq!(run.id, run_id);
    assert_eq!(run.status.to_string(), "calculated");

    // 1) 与种子相关的确定断言：本次员工那一行存在，金额是档案月薪 8000（无生效合同 → 回退）。
    let seeded = items.iter().find(|(id, _)| *id == employee_id);
    let gross = seeded
        .unwrap_or_else(|| panic!("本次种子员工 {} 没有落明细：{:?}", employee_id, items))
        .1
        .clone();
    assert_eq!(gross, bd("8000"), "无生效合同时应回退档案月薪");

    // 2) 自洽等式：不依赖「库里还有谁」，只要求聚合口径与明细一致。
    assert_eq!(
        usize::try_from(run.employee_count).expect("员工数非负"),
        items.len(),
        "employee_count 应等于本次 run 的明细行数"
    );
    let sum: BigDecimal = items.iter().map(|(_, g)| g.clone()).sum();
    assert_eq!(run.total_amount, sum, "total_amount 应等于明细金额之和");

    // 3) RLS 生效（已在上方确认）时，本租户只有这一名员工 → 严格值。
    assert_eq!(run.employee_count, 1, "本租户只有一名可发薪员工");
    assert_eq!(run.total_amount, bd("8000"));
}
