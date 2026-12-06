use topems_shared_core::error::TopemsError;
use uuid::Uuid;

/// 解析租户的记账主体（公司）。
///
/// 记账数据必须归属确定公司：单主体租户直接返回唯一公司；无公司或多公司
/// 一律 fail-closed（不猜测、不随机取第一条），由调用方报错或要求显式指定。
pub(crate) async fn resolve_tenant_company<'e, E>(
    executor: E,
    tenant_id: Uuid,
) -> Result<Uuid, TopemsError>
where
    E: sqlx::Executor<'e, Database = sqlx::Postgres>,
{
    // 请求已声明公司（x-company-id / 默认公司 / 唯一成员推断）时优先采用，
    // 多主体租户必须按请求公司落账，不能再靠“唯一公司”推断（BUG-026）。
    // 公司归属已由 company middleware 校验（属于本租户且在用户数据范围内）。
    if let Some(company_id) = topems_shared_auth::company_context::current_company_id() {
        return Ok(company_id);
    }

    let ids: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM hrm.companies WHERE tenant_id = $1 AND deleted_at IS NULL ORDER BY created_at ASC, id ASC LIMIT 2",
    )
    .bind(tenant_id)
    .fetch_all(executor)
    .await
    .map_err(|e| TopemsError::DatabaseQuery(format!("解析租户公司主体失败: {e}")))?;

    match ids.as_slice() {
        [(id,)] => Ok(*id),
        [] => Err(TopemsError::ValidationFailed(format!(
            "租户 {tenant_id} 无公司主体，无法生成凭证"
        ))),
        _ => Err(TopemsError::ValidationFailed(format!(
            "租户 {tenant_id} 存在多个公司主体，凭证缺少公司归属，拒绝生成"
        ))),
    }
}

#[cfg(test)]
mod b3_company_db_tests {
    use super::*;
    use sqlx::PgPool;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use uuid::Uuid;

    async fn seed_tenant(db: &Db) -> Uuid {
        let tenant = Uuid::new_v4();
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query("INSERT INTO public.core_tenants (id, name, code) VALUES ($1, $2, $3)")
            .bind(tenant)
            .bind("F-V Company Resolve")
            .bind(format!("fvc-{}", &tenant.to_string()[..8]))
            .execute(&mut sys)
            .await
            .expect("创建测试租户");
        sys.commit().await.expect("租户种子提交");
        tenant
    }

    async fn seed_company(db: &Db, tenant: Uuid, code: &str) -> Uuid {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO hrm.companies (tenant_id, name, code, status) VALUES ($1, $2, $3, 'active') RETURNING id",
        )
        .bind(tenant)
        .bind(format!("F-V 测试公司 {code}"))
        .bind(code)
        .fetch_one(&mut sys)
        .await
        .expect("创建测试公司");
        sys.commit().await.expect("公司种子提交");
        id
    }

    async fn cleanup(db: &Db, tid: Uuid) {
        let mut sys = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM hrm.companies WHERE tenant_id = $1")
            .bind(tid)
            .execute(&mut sys)
            .await
            .expect("清理公司主体");
        sqlx::query("DELETE FROM public.core_tenants WHERE id = $1")
            .bind(tid)
            .execute(&mut sys)
            .await
            .expect("清理租户");
        sys.commit().await.expect("清理提交");
    }

    /// 单主体租户：解析返回唯一公司 id。
    #[tokio::test]
    async fn single_company_resolves_to_id() {
        let pool = PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant(&db).await;
        let company_id = seed_company(&db, tenant, "C1").await;

        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let resolved = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let mut scope = db.scope_with(&mut txn).await.expect("开启租户作用域");
            let out = resolve_tenant_company(&mut scope, tenant).await;
            drop(scope);
            txn.rollback().await.unwrap();
            out
        })
        .await
        .expect("单主体应解析成功");

        assert_eq!(resolved, company_id);
        cleanup(&db, tenant).await;
    }

    /// 无公司主体：fail-closed 拒绝，不猜测取第一条。
    #[tokio::test]
    async fn no_company_rejected() {
        let pool = PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant(&db).await;

        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let mut scope = db.scope_with(&mut txn).await.expect("开启租户作用域");
            let out = resolve_tenant_company(&mut scope, tenant).await;
            drop(scope);
            txn.rollback().await.unwrap();
            out
        })
        .await
        .expect_err("无主体应拒绝");

        assert!(err.to_string().contains("无公司主体"));
        cleanup(&db, tenant).await;
    }

    /// 多公司主体：fail-closed 拒绝，不随机取第一条。
    #[tokio::test]
    async fn multi_company_rejected() {
        let pool = PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant(&db).await;
        seed_company(&db, tenant, "C1").await;
        seed_company(&db, tenant, "C2").await;

        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let mut scope = db.scope_with(&mut txn).await.expect("开启租户作用域");
            let out = resolve_tenant_company(&mut scope, tenant).await;
            drop(scope);
            txn.rollback().await.unwrap();
            out
        })
        .await
        .expect_err("多主体应拒绝");

        assert!(err.to_string().contains("多个公司主体"));
        cleanup(&db, tenant).await;
    }
}
