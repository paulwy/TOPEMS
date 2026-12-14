use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::super::super::models::*;
use topems_shared_core::error::TopemsError;

use super::FinanceService;

impl FinanceService {
    pub async fn create_account(
        &self,
        tenant_id: Uuid,
        req: CreateAccountRequest,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Account, TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let level = if let Some(parent_id) = req.parent_id {
            let parent: (i32,) = sqlx::query_as(only_own_schema_query!(
                "finance",
                "SELECT level FROM finance.core_finance_accounts WHERE id = $1"
            ))
            .bind(parent_id)
            .fetch_one(&mut scope)
            .await?;
            parent.0 + 1
        } else {
            1
        };

        let account = sqlx::query_as(
            only_own_schema_query!("finance", "INSERT INTO finance.core_finance_accounts (tenant_id, code, name, parent_id, account_type, level, currency, description, name_en)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             RETURNING *"),
        )
        .bind(tenant_id)
        .bind(req.code)
        .bind(req.name)
        .bind(req.parent_id)
        .bind(req.account_type.unwrap_or(AccountType::Asset))
        .bind(level)
        .bind(req.currency)
        .bind(req.description)
        .bind(req.name_en)
        .fetch_one(&mut scope)
        .await?;

        scope.commit().await?;

        Ok(account)
    }

    pub async fn get_account(
        &self,
        tenant_id: Uuid,
        account_id: Uuid,
        locale: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Account, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let account =
            sqlx::query_as(only_own_schema_query!("finance", "SELECT id, tenant_id, code, CASE WHEN $3 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, parent_id, account_type, level, currency, is_enabled, description, name_en, full_name, balance_direction, type, parent_code, haschildren, is_cash_flow, enable_quantity, unit, enable_foreign_currency, default_currency, is_detail, status, created_by, updated_by, created_at, updated_at FROM finance.core_finance_accounts WHERE (tenant_id = $1::uuid) AND id = $2"))
                .bind(tenant_id)
                .bind(account_id)
                .bind(locale)
                .fetch_one(&mut scope)
                .await?;

        Ok(account)
    }

    pub async fn get_account_by_code(
        &self,
        tenant_id: Uuid,
        code: &str,
        locale: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Account, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let account = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, code, CASE WHEN $3 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, parent_id, account_type, level, currency, is_enabled, description, name_en, full_name, balance_direction, type, parent_code, haschildren, is_cash_flow, enable_quantity, unit, enable_foreign_currency, default_currency, is_detail, status, created_by, updated_by, created_at, updated_at FROM finance.core_finance_accounts WHERE (tenant_id = $1::uuid) AND code = $2"),
        )
        .bind(tenant_id)
        .bind(code)
        .bind(locale)
        .fetch_one(&mut scope)
        .await?;

        Ok(account)
    }

    /// 科目列表。`parent_id` 给定时只返回该父科目的直接下级（含禁用），
    /// 与 `/api/finance/accounts?parent_id=` 的语义一致；不给则返回全部。
    pub async fn list_accounts(
        &self,
        tenant_id: Uuid,
        parent_id: Option<Uuid>,
        locale: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Vec<Account>, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let accounts = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, code, CASE WHEN $2 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, parent_id, account_type, level, currency, is_enabled, description, name_en, full_name, balance_direction, type, parent_code, haschildren, is_cash_flow, enable_quantity, unit, enable_foreign_currency, default_currency, is_detail, status, created_by, updated_by, created_at, updated_at FROM finance.core_finance_accounts WHERE (tenant_id = $1::uuid) AND ($3::uuid IS NULL OR parent_id = $3::uuid) ORDER BY code"),
        )
        .bind(tenant_id)
        .bind(locale)
        .bind(parent_id)
        .fetch_all(&mut scope)
        .await?;

        Ok(accounts)
    }
}

#[cfg(test)]
mod b3_account_db_tests {
    use super::*;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};
    use uuid::Uuid;

    topems_test_support::sqlx_dsn_guard!();

    async fn ensure_accounts_table(pool: &sqlx::PgPool) {
        let _fixture_guard = topems_test_support::fixture_lock().lock().await;
        sqlx::query("CREATE SCHEMA IF NOT EXISTS finance")
            .execute(pool)
            .await
            .unwrap();
    }

    fn test_service(db: Db) -> FinanceService {
        let client = TypedServiceClient::new(WorkflowApi, "http://localhost:0")
            .expect("空壳 workflow 客户端");
        FinanceService::new(db, client)
    }

    async fn cleanup_accounts(db: &Db, tenant: Uuid) {
        let mut sys = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.core_finance_accounts WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut sys)
            .await
            .expect("清理科目");
        sys.commit().await.expect("清理提交");
    }

    fn leaf_req(code: &str, name: &str, account_type: AccountType) -> CreateAccountRequest {
        CreateAccountRequest {
            code: code.to_string(),
            name: name.to_string(),
            parent_id: None,
            account_type: Some(account_type),
            currency: "CNY".to_string(),
            description: None,
            name_en: None,
        }
    }

    /// 新建一级科目落库：level=1，code/name/类型回写。
    #[tokio::test]
    async fn create_account_persists_leaf_asset() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_accounts_table(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_account(
                    tenant,
                    leaf_req("1001", "库存现金", AccountType::Asset),
                    &mut txn,
                )
                .await
                .expect("建一级科目应成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(out.code, "1001");
        assert_eq!(out.name, "库存现金");
        assert_eq!(out.level, 1);
        assert_eq!(out.account_type, Some(AccountType::Asset));
        assert_eq!(out.currency, "CNY");
        assert!(out.parent_id.is_none());

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let level: Option<i32> = sqlx::query_scalar(
            "SELECT level FROM finance.core_finance_accounts WHERE tenant_id = $1 AND code = $2",
        )
        .bind(tenant)
        .bind("1001")
        .fetch_optional(&mut sys)
        .await
        .expect("科目层级核查");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(level, Some(1));
        cleanup_accounts(&db, tenant).await;
    }

    /// 子科目 level = 父科目 level + 1，挂接 parent_id。
    #[tokio::test]
    async fn create_account_child_level_inherits_parent() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_accounts_table(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let parent = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_account(
                    tenant,
                    leaf_req("2202", "应付账款", AccountType::Liability),
                    &mut txn,
                )
                .await
                .expect("建父科目");
            txn.commit().await.unwrap();
            out
        })
        .await;

        let child_req = CreateAccountRequest {
            code: "220201".to_string(),
            name: "应付-甲单位".to_string(),
            parent_id: Some(parent.id),
            account_type: Some(AccountType::Liability),
            currency: "CNY".to_string(),
            description: None,
            name_en: None,
        };
        let child = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_account(tenant, child_req, &mut txn)
                .await
                .expect("建子科目");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(child.level, 2);
        assert_eq!(child.parent_id, Some(parent.id));
        assert_eq!(child.code, "220201");
        cleanup_accounts(&db, tenant).await;
    }

    /// `parent_id` 过滤：只返回该父科目的直接下级，不返回父科目本身与其它分支。
    #[tokio::test]
    async fn list_accounts_filters_by_parent_id() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_accounts_table(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let parent = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_account(
                    tenant,
                    leaf_req("1122", "应收账款", AccountType::Asset),
                    &mut txn,
                )
                .await
                .expect("建父科目");
            txn.commit().await.unwrap();
            out
        })
        .await;

        for (code, name) in [("112201", "应收-甲"), ("112202", "应收-乙")] {
            let req = CreateAccountRequest {
                code: code.to_string(),
                name: name.to_string(),
                parent_id: Some(parent.id),
                account_type: Some(AccountType::Asset),
                currency: "CNY".to_string(),
                description: None,
                name_en: None,
            };
            scope_request_tenant(ctx, async {
                let mut txn = pool.begin().await.unwrap();
                svc.create_account(tenant, req, &mut txn)
                    .await
                    .expect("建子科目");
                txn.commit().await.unwrap();
            })
            .await;
        }
        // 另建一个不带父级的一级科目，确认过滤后不出现。
        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.create_account(
                tenant,
                leaf_req("1001", "库存现金", AccountType::Asset),
                &mut txn,
            )
            .await
            .expect("建一级科目");
            txn.commit().await.unwrap();
        })
        .await;

        let children = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .list_accounts(tenant, Some(parent.id), "zh", &mut txn)
                .await
                .expect("按父科目列表");
            txn.rollback().await.unwrap();
            out
        })
        .await;
        let codes: Vec<&str> = children.iter().map(|a| a.code.as_str()).collect();
        assert_eq!(codes, vec!["112201", "112202"], "只返回该父科目的直接下级");

        let all = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .list_accounts(tenant, None, "zh", &mut txn)
                .await
                .expect("全量列表");
            txn.rollback().await.unwrap();
            out
        })
        .await;
        assert_eq!(all.len(), 4, "不给 parent_id 时仍应返回全部科目");

        cleanup_accounts(&db, tenant).await;
    }

    /// 按 code 查询：en 优先取 name_en，zh 取 name。
    #[tokio::test]
    async fn get_account_by_code_locale_en_prefers_name_en() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_accounts_table(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let mut req = leaf_req("1122", "应收账款", AccountType::Asset);
        req.name_en = Some("Accounts Receivable".to_string());
        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.create_account(tenant, req, &mut txn)
                .await
                .expect("建科目");
            txn.commit().await.unwrap();
        })
        .await;

        let en = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_account_by_code(tenant, "1122", "en", &mut txn)
                .await
                .expect("en 查询");
            txn.rollback().await.unwrap();
            out
        })
        .await;
        let zh = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_account_by_code(tenant, "1122", "zh", &mut txn)
                .await
                .expect("zh 查询");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(en.name, "Accounts Receivable");
        assert_eq!(zh.name, "应收账款");
        cleanup_accounts(&db, tenant).await;
    }

    /// 列表按 code 升序，且仅返回当前租户科目。
    #[tokio::test]
    async fn list_accounts_scoped_to_tenant_ordered_by_code() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_accounts_table(&pool).await;

        let tenant_a = Uuid::new_v4();
        let tenant_b = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());

        scope_request_tenant(
            RlsRequestTenant {
                tenant: tenant_a,
                system: false,
            },
            async {
                let mut txn = pool.begin().await.unwrap();
                svc.create_account(
                    tenant_a,
                    leaf_req("1002", "银行存款", AccountType::Asset),
                    &mut txn,
                )
                .await
                .expect("建 1002");
                svc.create_account(
                    tenant_a,
                    leaf_req("1001", "库存现金", AccountType::Asset),
                    &mut txn,
                )
                .await
                .expect("建 1001");
                txn.commit().await.unwrap();
            },
        )
        .await;

        let list_a = scope_request_tenant(
            RlsRequestTenant {
                tenant: tenant_a,
                system: false,
            },
            async {
                let mut txn = pool.begin().await.unwrap();
                let out = svc
                    .list_accounts(tenant_a, None, "zh", &mut txn)
                    .await
                    .expect("列表 A");
                txn.rollback().await.unwrap();
                out
            },
        )
        .await;
        let list_b = scope_request_tenant(
            RlsRequestTenant {
                tenant: tenant_b,
                system: false,
            },
            async {
                let mut txn = pool.begin().await.unwrap();
                let out = svc
                    .list_accounts(tenant_b, None, "zh", &mut txn)
                    .await
                    .expect("列表 B");
                txn.rollback().await.unwrap();
                out
            },
        )
        .await;

        let codes: Vec<&str> = list_a.iter().map(|a| a.code.as_str()).collect();
        assert_eq!(codes, vec!["1001", "1002"], "列表应按 code 升序");
        assert!(list_b.is_empty(), "租户 B 不得见租户 A 科目");
        cleanup_accounts(&db, tenant_a).await;
        cleanup_accounts(&db, tenant_b).await;
    }

    /// 同租户同 code 唯一约束拒绝，不产生第二条科目。
    #[tokio::test]
    async fn create_duplicate_code_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_accounts_table(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.create_account(
                tenant,
                leaf_req("1001", "库存现金", AccountType::Asset),
                &mut txn,
            )
            .await
            .expect("首次建科目");
            txn.commit().await.unwrap();
        })
        .await;

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let r = svc
                .create_account(
                    tenant,
                    leaf_req("1001", "重复科目", AccountType::Asset),
                    &mut txn,
                )
                .await;
            txn.rollback().await.unwrap();
            r
        })
        .await;

        assert!(err.is_err(), "同 code 重复建账应拒绝");

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_accounts WHERE tenant_id = $1 AND code = $2",
        )
        .bind(tenant)
        .bind("1001")
        .fetch_one(&mut sys)
        .await
        .expect("重复科目计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(count, 1, "拒绝后不得落第二条");
        cleanup_accounts(&db, tenant).await;
    }
}
