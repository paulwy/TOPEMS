use rust_decimal::Decimal;
use sqlx::Row;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::super::super::models::*;
use topems_shared_core::error::TopemsError;

use super::FinanceService;

impl FinanceService {
    pub async fn create_aux_account(
        &self,
        tenant_id: Uuid,
        req: CreateAuxiliaryAccountRequest,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<AuxiliaryAccount, TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let level = if let Some(parent_id) = req.parent_id {
            let parent: (i32,) = sqlx::query_as(only_own_schema_query!(
                "finance",
                "SELECT level FROM finance.core_finance_aux_accounts WHERE id = $1"
            ))
            .bind(parent_id)
            .fetch_one(&mut scope)
            .await?;
            parent.0 + 1
        } else {
            1
        };

        let aux_account = sqlx::query_as(
            only_own_schema_query!("finance", "INSERT INTO finance.core_finance_aux_accounts (tenant_id, aux_type, code, name, parent_id, level, description)
             VALUES ($1, $2::aux_type, $3, $4, $5, $6, $7)
             RETURNING *"),
        )
        .bind(tenant_id)
        .bind(req.aux_type.to_string())
        .bind(req.code)
        .bind(req.name)
        .bind(req.parent_id)
        .bind(level)
        .bind(req.description)
        .fetch_one(&mut scope)
        .await?;

        scope.commit().await?;

        Ok(aux_account)
    }

    pub async fn list_aux_accounts(
        &self,
        tenant_id: Uuid,
        aux_type: Option<AuxType>,
        locale: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Vec<AuxiliaryAccount>, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let accounts = if let Some(t) = aux_type {
            let type_str = t.to_string();
            sqlx::query_as(
                only_own_schema_query!("finance", "SELECT id, tenant_id, aux_type, code, CASE WHEN $3='en' THEN COALESCE(name_en, name) ELSE name END AS name, parent_id, level, is_enabled, description, created_at, updated_at FROM finance.core_finance_aux_accounts WHERE (tenant_id = $1::uuid) AND aux_type::text = $2 ORDER BY code"),
            )
            .bind(tenant_id)
            .bind(type_str)
            .bind(locale)
            .fetch_all(&mut scope)
            .await?
        } else {
            sqlx::query_as(
                only_own_schema_query!("finance", "SELECT id, tenant_id, aux_type, code, CASE WHEN $2='en' THEN COALESCE(name_en, name) ELSE name END AS name, parent_id, level, is_enabled, description, created_at, updated_at FROM finance.core_finance_aux_accounts WHERE (tenant_id = $1::uuid) ORDER BY aux_type, code"),
            )
            .bind(tenant_id)
            .bind(locale)
            .fetch_all(&mut scope)
            .await?
        };

        Ok(accounts)
    }

    pub async fn get_aux_account(
        &self,
        tenant_id: Uuid,
        aux_id: Uuid,
        locale: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<AuxiliaryAccount, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let account = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, aux_type, code, CASE WHEN $3='en' THEN COALESCE(name_en, name) ELSE name END AS name, parent_id, level, is_enabled, description, created_at, updated_at FROM finance.core_finance_aux_accounts WHERE (tenant_id = $1::uuid) AND id = $2"),
        )
        .bind(tenant_id)
        .bind(aux_id)
        .bind(locale)
        .fetch_one(&mut scope)
        .await?;

        Ok(account)
    }

    pub async fn get_aux_ledger(
        &self,
        tenant_id: Uuid,
        query: AuxLedgerQuery,
        locale: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Vec<AuxLedgerEntry>, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let type_str = query.aux_type.to_string();
        let aux_id = query.aux_id;
        let account_id = query.account_id;
        let period = query.period;
        let start_date = query.start_date;
        let end_date = query.end_date;

        let mut scope = self.read_scope(txn).await?;

        let entries = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"
            SELECT
                l.id,
                l.tenant_id,
                l.period,
                l.voucher_no,
                l.voucher_date,
                l.account_code,
                l.account_name,
                la.aux_type,
                la.id as aux_id,
                CASE WHEN $8 = 'en' THEN COALESCE(la.name_en, la.name) ELSE la.name END AS aux_name,
                l.description,
                l.debit,
                l.credit,
                l.balance
            FROM finance.core_finance_ledger l
            JOIN finance.core_finance_aux_accounts la ON la.id = l.aux_id
            WHERE (l.tenant_id = $1::uuid)
              AND la.aux_type::text = $2
              AND ($3::uuid IS NULL OR l.aux_id = $3)
              AND ($4::uuid IS NULL OR l.account_id = $4)
              AND ($5::text IS NULL OR l.period = $5)
              AND ($6::timestamptz IS NULL OR l.voucher_date >= $6)
              AND ($7::timestamptz IS NULL OR l.voucher_date <= $7)
            ORDER BY l.voucher_date, l.voucher_no
            "#
        ))
        .bind(tenant_id)
        .bind(type_str)
        .bind(aux_id)
        .bind(account_id)
        .bind(period)
        .bind(start_date)
        .bind(end_date)
        .bind(locale)
        .fetch_all(&mut scope)
        .await?;

        Ok(entries)
    }

    pub async fn get_aux_balance(
        &self,
        tenant_id: Uuid,
        query: AuxLedgerQuery,
        locale: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Vec<AuxBalanceReport>, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let type_str = query.aux_type.to_string();
        let aux_id = query.aux_id;
        let account_id = query.account_id;
        let period = query.period;

        let mut scope = self.read_scope(txn).await?;

        let rows = sqlx::query(only_own_schema_query!(
            "finance",
            r#"
            SELECT
                la.id as aux_id,
                CASE WHEN $6 = 'en' THEN COALESCE(la.name_en, la.name) ELSE la.name END AS aux_name,
                la.code as aux_code,
                a.id as account_id,
                a.code as account_code,
                CASE WHEN $6 = 'en' THEN COALESCE(a.name_en, a.name) ELSE a.name END AS account_name,
                COALESCE(SUM(l.debit), 0) as total_debit,
                COALESCE(SUM(l.credit), 0) as total_credit
            FROM finance.core_finance_aux_accounts la
            CROSS JOIN finance.core_finance_accounts a
            LEFT JOIN finance.core_finance_ledger l ON l.account_id = a.id AND l.aux_id = la.id
                AND ($4::text IS NULL OR l.period = $4)
            WHERE (la.tenant_id = $1::uuid)
              AND (a.tenant_id = $1::uuid)
              AND la.aux_type::text = $2
              AND ($3::uuid IS NULL OR la.id = $3)
              AND ($5::uuid IS NULL OR a.id = $5)
            GROUP BY la.id, CASE WHEN $6 = 'en' THEN COALESCE(la.name_en, la.name) ELSE la.name END, la.code, a.id, a.code, CASE WHEN $6 = 'en' THEN COALESCE(a.name_en, a.name) ELSE a.name END
            ORDER BY la.code, a.code
            "#
        ))
        .bind(tenant_id)
        .bind(type_str)
        .bind(aux_id)
        .bind(period)
        .bind(account_id)
        .bind(locale)
        .fetch_all(&mut scope)
        .await?;

        let mut acc: std::collections::HashMap<Uuid, AuxBalanceReport> =
            std::collections::HashMap::new();

        for row in rows.iter() {
            let aux_id: Uuid = row.get("aux_id");
            let aux_name: String = row.get("aux_name");
            let account_code: String = row.get("account_code");
            let account_name: String = row.get("account_name");
            let total_debit: Decimal = row.get("total_debit");
            let total_credit: Decimal = row.get("total_credit");

            if let std::collections::hash_map::Entry::Vacant(entry) = acc.entry(aux_id) {
                entry.insert(AuxBalanceReport {
                    aux_type: query.aux_type.clone(),
                    aux_id,
                    aux_name: aux_name.clone(),
                    items: vec![AuxBalanceItem {
                        account_code,
                        account_name,
                        debit_balance: total_debit,
                        credit_balance: total_credit,
                    }],
                    total_debit,
                    total_credit,
                });
            } else if let Some(report) = acc.get_mut(&aux_id) {
                report.total_debit += total_debit;
                report.total_credit += total_credit;
                report.items.push(AuxBalanceItem {
                    account_code,
                    account_name,
                    debit_balance: total_debit,
                    credit_balance: total_credit,
                });
            }
        }

        let reports: Vec<AuxBalanceReport> = acc.into_values().collect();
        Ok(reports)
    }
}

#[cfg(test)]
mod b3_aux_account_db_tests {
    use super::*;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};
    use uuid::Uuid;

    topems_test_support::sqlx_dsn_guard!();

    async fn ensure_aux_table(pool: &sqlx::PgPool) {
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

    async fn cleanup_aux(db: &Db, tenant: Uuid) {
        let mut sys = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.core_finance_aux_accounts WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut sys)
            .await
            .expect("清理辅助核算");
        sys.commit().await.expect("清理提交");
    }

    fn leaf_req(aux_type: AuxType, code: &str, name: &str) -> CreateAuxiliaryAccountRequest {
        CreateAuxiliaryAccountRequest {
            aux_type,
            code: code.to_string(),
            name: name.to_string(),
            parent_id: None,
            description: None,
        }
    }

    /// 新建一级辅助核算落库：level=1，类型/code/name 回写。
    #[tokio::test]
    async fn create_aux_account_persists_level_one() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_aux_table(&pool).await;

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
                .create_aux_account(
                    tenant,
                    leaf_req(AuxType::Project, "XM01", "甲项目"),
                    &mut txn,
                )
                .await
                .expect("建一级辅助核算应成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(out.code, "XM01");
        assert_eq!(out.name, "甲项目");
        assert_eq!(out.level, 1);
        assert_eq!(out.aux_type, AuxType::Project);
        assert!(out.parent_id.is_none());
        cleanup_aux(&db, tenant).await;
    }

    /// 子辅助核算 level = 父 level + 1，挂接 parent_id。
    #[tokio::test]
    async fn create_aux_account_child_level_inherits_parent() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_aux_table(&pool).await;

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
                .create_aux_account(
                    tenant,
                    leaf_req(AuxType::Department, "BM01", "财务部"),
                    &mut txn,
                )
                .await
                .expect("建父辅助核算");
            txn.commit().await.unwrap();
            out
        })
        .await;

        let child_req = CreateAuxiliaryAccountRequest {
            aux_type: AuxType::Department,
            code: "BM0101".to_string(),
            name: "财务-核算组".to_string(),
            parent_id: Some(parent.id),
            description: None,
        };
        let child = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_aux_account(tenant, child_req, &mut txn)
                .await
                .expect("建子辅助核算");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(child.level, 2);
        assert_eq!(child.parent_id, Some(parent.id));
        assert_eq!(child.code, "BM0101");
        cleanup_aux(&db, tenant).await;
    }

    /// 列表按类型过滤；不传类型返回全部并按 aux_type/code 排序。
    #[tokio::test]
    async fn list_aux_accounts_filtered_by_type() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_aux_table(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.create_aux_account(
                tenant,
                leaf_req(AuxType::Project, "XM02", "乙项目"),
                &mut txn,
            )
            .await
            .expect("建项目");
            svc.create_aux_account(
                tenant,
                leaf_req(AuxType::Department, "BM02", "人事部"),
                &mut txn,
            )
            .await
            .expect("建部门");
            txn.commit().await.unwrap();
        })
        .await;

        let only_project = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .list_aux_accounts(tenant, Some(AuxType::Project), "zh", &mut txn)
                .await
                .expect("按类型列表");
            txn.rollback().await.unwrap();
            out
        })
        .await;
        let all = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .list_aux_accounts(tenant, None, "zh", &mut txn)
                .await
                .expect("全量列表");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(only_project.len(), 1);
        assert_eq!(only_project[0].aux_type, AuxType::Project);
        assert_eq!(all.len(), 2, "不传类型应返回全部");
        cleanup_aux(&db, tenant).await;
    }

    /// 按 id 查询：en 优先 name_en，zh 取 name。
    #[tokio::test]
    async fn get_aux_account_locale_en_prefers_name_en() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_aux_table(&pool).await;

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
                .create_aux_account(
                    tenant,
                    leaf_req(AuxType::Customer, "KH01", "甲客户"),
                    &mut txn,
                )
                .await
                .expect("建辅助核算");
            txn.commit().await.unwrap();
            out
        })
        .await;

        let mut sys = db.scope_system().await.expect("本地化作用域开启");
        sqlx::query("UPDATE finance.core_finance_aux_accounts SET name_en = $2 WHERE id = $1")
            .bind(out.id)
            .bind("Customer A")
            .execute(&mut sys)
            .await
            .expect("补 name_en");
        sys.commit().await.expect("本地化提交");

        let en = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_aux_account(tenant, out.id, "en", &mut txn)
                .await
                .expect("en 查询");
            txn.rollback().await.unwrap();
            out
        })
        .await;
        let zh = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_aux_account(tenant, out.id, "zh", &mut txn)
                .await
                .expect("zh 查询");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(en.name, "Customer A");
        assert_eq!(zh.name, "甲客户");
        cleanup_aux(&db, tenant).await;
    }

    /// 列表仅返回当前租户辅助核算。
    #[tokio::test]
    async fn list_aux_accounts_scoped_to_tenant() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_aux_table(&pool).await;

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
                svc.create_aux_account(
                    tenant_a,
                    leaf_req(AuxType::Supplier, "GYS01", "甲供应商"),
                    &mut txn,
                )
                .await
                .expect("建供应商");
                txn.commit().await.unwrap();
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
                    .list_aux_accounts(tenant_b, None, "zh", &mut txn)
                    .await
                    .expect("列表 B");
                txn.rollback().await.unwrap();
                out
            },
        )
        .await;

        assert!(list_b.is_empty(), "租户 B 不得见租户 A 辅助核算");
        cleanup_aux(&db, tenant_a).await;
        cleanup_aux(&db, tenant_b).await;
    }

    fn empty_ledger_query() -> AuxLedgerQuery {
        AuxLedgerQuery {
            aux_type: AuxType::Project,
            aux_id: None,
            account_id: None,
            period: None,
            start_date: None,
            end_date: None,
        }
    }

    /// 空库辅助台账：JOIN ledger × aux_accounts 两表空，空 Vec 不构造 AuxLedgerEntry 行。
    #[tokio::test]
    async fn aux_ledger_empty_returns_zero() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_aux_table(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());

        let entries = scope_request_tenant(
            RlsRequestTenant {
                tenant,
                system: false,
            },
            async {
                let mut txn = pool.begin().await.unwrap();
                let out = svc
                    .get_aux_ledger(tenant, empty_ledger_query(), "zh", &mut txn)
                    .await
                    .expect("空库辅助台账");
                txn.rollback().await.unwrap();
                out
            },
        )
        .await;

        assert!(entries.is_empty());
        cleanup_aux(&db, tenant).await;
    }

    /// 空库辅助余额：CROSS JOIN aux_accounts × accounts 两表空，分组无行，空 Vec。
    #[tokio::test]
    async fn aux_balance_empty_returns_zero() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_aux_table(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());

        let rows = scope_request_tenant(
            RlsRequestTenant {
                tenant,
                system: false,
            },
            async {
                let mut txn = pool.begin().await.unwrap();
                let out = svc
                    .get_aux_balance(tenant, empty_ledger_query(), "zh", &mut txn)
                    .await
                    .expect("空库辅助余额");
                txn.rollback().await.unwrap();
                out
            },
        )
        .await;

        assert!(rows.is_empty());
        cleanup_aux(&db, tenant).await;
    }
}
