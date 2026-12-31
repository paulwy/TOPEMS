use rust_decimal::Decimal;
use serde_json::{json, Value};
use uuid::Uuid;

use super::FinanceService;
use topems_shared_core::error::TopemsError;

/// 账龄金额在聚合结果中为 Decimal 序列化字符串，解析回 Decimal（解析失败按 0 兜底）。
fn value_amount_decimal(v: &Value) -> Decimal {
    v.as_str()
        .and_then(|s| s.parse::<Decimal>().ok())
        .unwrap_or(Decimal::ZERO)
}

impl FinanceService {
    pub async fn calculate_receivable_aging(
        &self,
        tenant_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        self.get_receivable_aging(tenant_id, None, txn).await
    }

    pub async fn calculate_payable_aging(
        &self,
        tenant_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        self.get_payable_aging(tenant_id, None, txn).await
    }

    pub async fn get_aging_summary(
        &self,
        tenant_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let receivable_aging = self.get_receivable_aging(tenant_id, None, txn).await?;
        let payable_aging = self.get_payable_aging(tenant_id, None, txn).await?;

        let receivable_total = value_amount_decimal(
            receivable_aging
                .get("total_overdue_amount")
                .unwrap_or(&Value::Null),
        );
        let payable_total = value_amount_decimal(
            payable_aging
                .get("total_overdue_amount")
                .unwrap_or(&Value::Null),
        );

        Ok(json!({
            "receivable": receivable_aging,
            "payable": payable_aging,
            "net_overdue": receivable_total - payable_total,
            "summary": {
                "total_receivable_overdue": receivable_total,
                "total_payable_overdue": payable_total,
                "net_position": receivable_total - payable_total
            }
        }))
    }

    pub async fn get_aging_detail(
        &self,
        tenant_id: Uuid,
        direction: &str,
        bucket: Option<String>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let table = match direction {
            "receivable" => "finance.erp_receivables",
            "payable" => "finance.erp_payables",
            _ => "finance.erp_receivables",
        };

        // 两张表列名不一致（receivable 侧是 receivable_no/customer_name，payable 侧是
        // payable_no/supplier_name），只取两边共有的业务列；否则默认 direction 落到
        // receivable 表时会报 `column "payable_no" does not exist`。
        let party_col = if table == "finance.erp_receivables" {
            "customer_name"
        } else {
            "supplier_name"
        };
        let mut sql = format!(
            "SELECT id, tenant_id, amount, due_date, {} AS party_name, status, deleted_at FROM {} WHERE (tenant_id = $1::uuid) AND settlement_status IN ('unpaid', 'partial') AND deleted_at IS NULL",
            party_col, table
        );

        if let Some(ref b) = bucket {
            let date_condition = match b.as_str() {
                "0-30天" => "due_date >= CURRENT_DATE - 30",
                "31-60天" => "due_date < CURRENT_DATE - 30 AND due_date >= CURRENT_DATE - 60",
                "61-90天" => "due_date < CURRENT_DATE - 60 AND due_date >= CURRENT_DATE - 90",
                "90天以上" => "due_date < CURRENT_DATE - 90",
                _ => "1=1",
            };
            sql.push_str(" AND ");
            sql.push_str(date_condition);
        }

        sql.push_str(" ORDER BY due_date ASC LIMIT 100");

        let mut scope = self.read_scope(txn).await?;

        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(tenant_id)
            .fetch_all(&mut scope)
            .await?;

        let items: Vec<Value> = rows
            .iter()
            .map(|row| {
                let id: Uuid = sqlx::Row::get(row, "id");
                let amount: Option<Decimal> = sqlx::Row::try_get(row, "amount").ok();
                let due_date: Option<chrono::NaiveDate> = sqlx::Row::try_get(row, "due_date").ok();
                let name: Option<String> = sqlx::Row::try_get(row, "party_name").ok();
                json!({
                    "id": id.to_string(),
                    "name": name,
                    "amount": amount,
                    "due_date": due_date.map(|d| d.to_string()),
                })
            })
            .collect();

        Ok(json!({
            "direction": direction,
            "bucket": bucket,
            "items": items,
            "total": items.len()
        }))
    }

    pub async fn get_aging_trend(
        &self,
        tenant_id: Uuid,
        direction: &str,
        months: i32,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let table = match direction {
            "receivable" => "finance.erp_receivables",
            "payable" => "finance.erp_payables",
            _ => "finance.erp_receivables",
        };

        let mut trend_data = Vec::new();

        let mut scope = self.read_scope(txn).await?;

        for i in 0..months {
            let month_offset = months - i - 1;
            let month_end = format!(
                "DATE_TRUNC('month', CURRENT_DATE - INTERVAL '{} month') + INTERVAL '1 month' - INTERVAL '1 day'",
                month_offset
            );
            // 时间窗上界必须用「下个月 1 日零点」这个排他边界，不能用 `month_end`：
            // `DATE_TRUNC('month', ...) + 1 month - 1 day` 得到的是月末当天 **00:00:00**，
            // 于是 `created_at <= month_end` 会把「月末当天零点之后创建」的记录全部漏掉。
            // 平时看不出来（那天的记录本来就在未来），但一到每月最后一天，当天创建的
            // 应收就整批掉出该段，趋势总数突然少一截（#2586 在 2026-12-31 复现：
            // 本月段 total 从 40 变 30，缺的正是当天创建的 10）。
            let month_next = format!(
                "DATE_TRUNC('month', CURRENT_DATE - INTERVAL '{} month') + INTERVAL '1 month'",
                month_offset
            );
            let month_label = format!("{}月前", month_offset);

            let sql = format!(
                "SELECT
                    COALESCE(SUM(CASE WHEN due_date >= {} - INTERVAL '30 days' AND settlement_status IN ('unpaid', 'partial') THEN amount ELSE 0 END), 0) as bucket_0_30,
                    COALESCE(SUM(CASE WHEN due_date < {} - INTERVAL '30 days' AND due_date >= {} - INTERVAL '60 days' AND settlement_status IN ('unpaid', 'partial') THEN amount ELSE 0 END), 0) as bucket_31_60,
                    COALESCE(SUM(CASE WHEN due_date < {} - INTERVAL '60 days' AND due_date >= {} - INTERVAL '90 days' AND settlement_status IN ('unpaid', 'partial') THEN amount ELSE 0 END), 0) as bucket_61_90,
                    COALESCE(SUM(CASE WHEN due_date < {} - INTERVAL '90 days' AND settlement_status IN ('unpaid', 'partial') THEN amount ELSE 0 END), 0) as bucket_90_plus
                 FROM {} WHERE (tenant_id = $1::uuid) AND created_at < {}",
                month_end, month_end, month_end,
                month_end, month_end,
                month_end,
                table, month_next
            );

            let row = sqlx::query(sqlx::AssertSqlSafe(sql))
                .bind(tenant_id)
                .fetch_one(&mut scope)
                .await?;

            let bucket_0_30: Decimal =
                sqlx::Row::try_get(&row, "bucket_0_30").unwrap_or(Decimal::ZERO);
            let bucket_31_60: Decimal =
                sqlx::Row::try_get(&row, "bucket_31_60").unwrap_or(Decimal::ZERO);
            let bucket_61_90: Decimal =
                sqlx::Row::try_get(&row, "bucket_61_90").unwrap_or(Decimal::ZERO);
            let bucket_90_plus: Decimal =
                sqlx::Row::try_get(&row, "bucket_90_plus").unwrap_or(Decimal::ZERO);
            let total = bucket_0_30 + bucket_31_60 + bucket_61_90 + bucket_90_plus;

            trend_data.push(json!({
                "period": month_label,
                "buckets": {
                    "0-30天": bucket_0_30,
                    "31-60天": bucket_31_60,
                    "61-90天": bucket_61_90,
                    "90天以上": bucket_90_plus
                },
                "total": total
            }));
        }

        Ok(json!({
            "direction": direction,
            "months": months,
            "trend": trend_data
        }))
    }
}

#[cfg(test)]
mod b3_aging_db_tests {
    use super::*;
    use chrono::{Duration, Utc};
    use rust_decimal::Decimal;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};
    use uuid::Uuid;

    topems_test_support::sqlx_dsn_guard!();

    async fn ensure_aging_tables(pool: &sqlx::PgPool) {
        let _fixture_guard = topems_test_support::fixture_lock().lock().await;
        sqlx::query("CREATE SCHEMA IF NOT EXISTS finance")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            r#"CREATE TABLE IF NOT EXISTS finance.erp_receivables (
                id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
                tenant_id UUID,
                amount NUMERIC,
                currency TEXT,
                received_amount NUMERIC DEFAULT 0,
                status TEXT DEFAULT 'active',
                settlement_status TEXT NOT NULL DEFAULT 'unpaid',
                due_date TIMESTAMPTZ,
                deleted_at TIMESTAMPTZ,
                created_at TIMESTAMPTZ DEFAULT NOW(),
                updated_at TIMESTAMPTZ DEFAULT NOW()
            )"#,
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            r#"CREATE TABLE IF NOT EXISTS finance.erp_payables (
                id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
                tenant_id UUID,
                amount NUMERIC,
                currency TEXT,
                paid_amount NUMERIC DEFAULT 0,
                status TEXT DEFAULT 'active',
                settlement_status TEXT NOT NULL DEFAULT 'unpaid',
                due_date TIMESTAMPTZ,
                deleted_at TIMESTAMPTZ,
                created_at TIMESTAMPTZ DEFAULT NOW(),
                updated_at TIMESTAMPTZ DEFAULT NOW()
            )"#,
        )
        .execute(pool)
        .await
        .unwrap();
        for stmt in [
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS settlement_status TEXT NOT NULL DEFAULT 'unpaid'",
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS due_date TIMESTAMPTZ",
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS deleted_at TIMESTAMPTZ",
            "ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS settlement_status TEXT NOT NULL DEFAULT 'unpaid'",
            "ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS due_date TIMESTAMPTZ",
            "ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS deleted_at TIMESTAMPTZ",
        ] {
            sqlx::query(stmt).execute(pool).await.unwrap();
        }
    }

    fn test_service(db: Db) -> FinanceService {
        let client = TypedServiceClient::new(WorkflowApi, "http://localhost:0")
            .expect("空壳 workflow 客户端");
        FinanceService::new(db, client)
    }

    async fn seed_receivable(
        db: &Db,
        tenant: Uuid,
        id: Uuid,
        amount: i64,
        settlement_status: &str,
        days_ago: i64,
        deleted: bool,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        let due = Utc::now()
            .checked_sub_signed(Duration::days(days_ago))
            .expect("到期日换算");
        let deleted_at = deleted.then(Utc::now);
        sqlx::query(
            r#"INSERT INTO finance.erp_receivables
               (id, tenant_id, amount, currency, received_amount, status, settlement_status, due_date, deleted_at)
               VALUES ($1,$2,$3,'CNY',0,'active',$4,$5,$6)"#,
        )
        .bind(id)
        .bind(tenant)
        .bind(Decimal::new(amount, 0))
        .bind(settlement_status)
        .bind(due)
        .bind(deleted_at)
        .execute(&mut sys)
        .await
        .expect("测试应收插入");
        sys.commit().await.expect("测试应收提交");
    }

    async fn seed_payable(
        db: &Db,
        tenant: Uuid,
        id: Uuid,
        amount: i64,
        status: &str,
        days_ago: i64,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        let due = Utc::now()
            .checked_sub_signed(Duration::days(days_ago))
            .expect("到期日换算");
        sqlx::query(
            r#"INSERT INTO finance.erp_payables
               (id, tenant_id, amount, currency, paid_amount, status, settlement_status, due_date)
               VALUES ($1,$2,$3,'CNY',0,'active',$4,$5)"#,
        )
        .bind(id)
        .bind(tenant)
        .bind(Decimal::new(amount, 0))
        .bind(status)
        .bind(due)
        .execute(&mut sys)
        .await
        .expect("测试应付插入");
        sys.commit().await.expect("测试应付提交");
    }

    /// 扩展应收种子：台账态 status、进度态 settlement_status、客户名、创建时点均可指定。
    #[allow(clippy::too_many_arguments)]
    async fn seed_receivable_full(
        db: &Db,
        tenant: Uuid,
        id: Uuid,
        amount: i64,
        status: &str,
        settlement_status: &str,
        customer_name: Option<&str>,
        days_ago: i64,
        deleted: bool,
        created_at: Option<chrono::DateTime<chrono::Utc>>,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        let due = Utc::now()
            .checked_sub_signed(Duration::days(days_ago))
            .expect("到期日换算");
        let deleted_at = deleted.then(Utc::now);
        let created_at = created_at.unwrap_or_else(Utc::now);
        sqlx::query(
            r#"INSERT INTO finance.erp_receivables
               (id, tenant_id, amount, currency, received_amount, status, settlement_status, customer_name, due_date, deleted_at, created_at)
               VALUES ($1,$2,$3,'CNY',0,$4,$5,$6,$7,$8,$9)"#,
        )
        .bind(id)
        .bind(tenant)
        .bind(Decimal::new(amount, 0))
        .bind(status)
        .bind(settlement_status)
        .bind(customer_name)
        .bind(due)
        .bind(deleted_at)
        .bind(created_at)
        .execute(&mut sys)
        .await
        .expect("测试应收插入");
        sys.commit().await.expect("测试应收提交");
    }

    /// 扩展应付种子：台账态 status、供应商名、创建时点均可指定。
    #[allow(clippy::too_many_arguments)]
    async fn seed_payable_full(
        db: &Db,
        tenant: Uuid,
        id: Uuid,
        amount: i64,
        status: &str,
        supplier_name: Option<&str>,
        days_ago: i64,
        created_at: Option<chrono::DateTime<chrono::Utc>>,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        let due = Utc::now()
            .checked_sub_signed(Duration::days(days_ago))
            .expect("到期日换算");
        let created_at = created_at.unwrap_or_else(Utc::now);
        sqlx::query(
            r#"INSERT INTO finance.erp_payables
               (id, tenant_id, amount, currency, paid_amount, status, settlement_status, supplier_name, due_date, created_at)
               VALUES ($1,$2,$3,'CNY',0,$4,'unpaid',$5,$6,$7)"#,
        )
        .bind(id)
        .bind(tenant)
        .bind(Decimal::new(amount, 0))
        .bind(status)
        .bind(supplier_name)
        .bind(due)
        .bind(created_at)
        .execute(&mut sys)
        .await
        .expect("测试应付插入");
        sys.commit().await.expect("测试应付提交");
    }

    async fn cleanup_aging(db: &Db, tenant: Uuid) {
        let mut cleanup = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.erp_receivables WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理应收");
        sqlx::query("DELETE FROM finance.erp_payables WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理应付");
        cleanup.commit().await.expect("清理提交");
    }

    fn bucket_amount_count(v: &Value, name: &str) -> (String, i64) {
        let arr = v["aging_buckets"].as_array().expect("账龄桶数组");
        let row = arr
            .iter()
            .find(|b| b["bucket"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("账龄桶 {name} 缺失"));
        (
            row["amount"].as_str().unwrap_or("0").to_string(),
            row["count"].as_i64().unwrap_or(0),
        )
    }

    /// 应收账龄：按 due_date 落四桶，仅 unpaid/partial 计入；paid/written_off/软删排除。
    #[tokio::test]
    async fn receivable_aging_buckets_split_by_due_date() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_aging_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        // 0-30：15 天前 unpaid 10；10 天前 partial 5（计入）
        seed_receivable(&db, tenant, Uuid::new_v4(), 10, "unpaid", 15, false).await;
        seed_receivable(&db, tenant, Uuid::new_v4(), 5, "partial", 10, false).await;
        // 31-60：45 天前 unpaid 20
        seed_receivable(&db, tenant, Uuid::new_v4(), 20, "unpaid", 45, false).await;
        // 61-90：75 天前 unpaid 30
        seed_receivable(&db, tenant, Uuid::new_v4(), 30, "unpaid", 75, false).await;
        // 90 天以上：120 天前 unpaid 40
        seed_receivable(&db, tenant, Uuid::new_v4(), 40, "unpaid", 120, false).await;
        // 排除：paid / written_off / 软删
        seed_receivable(&db, tenant, Uuid::new_v4(), 60, "paid", 5, false).await;
        seed_receivable(&db, tenant, Uuid::new_v4(), 70, "written_off", 10, false).await;
        seed_receivable(&db, tenant, Uuid::new_v4(), 80, "unpaid", 20, true).await;

        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_receivable_aging(tenant, None, &mut txn)
                .await
                .expect("应收账龄聚合");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(bucket_amount_count(&out, "0-30天"), ("15".into(), 2));
        assert_eq!(bucket_amount_count(&out, "31-60天"), ("20".into(), 1));
        assert_eq!(bucket_amount_count(&out, "61-90天"), ("30".into(), 1));
        assert_eq!(bucket_amount_count(&out, "90天以上"), ("40".into(), 1));
        assert_eq!(out["total_overdue_amount"].as_str().unwrap(), "105");
        assert_eq!(out["total_overdue_count"].as_i64().unwrap(), 5);

        cleanup_aging(&db, tenant).await;
    }

    /// 应付账龄：口径与应收一致（`settlement_status IN ('unpaid','partial')` + 已过到期日），
    /// 台账态（`status`）不参与过滤。
    #[tokio::test]
    async fn payable_aging_buckets_split_by_due_date() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_aging_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        // 0-30：15 天前 unpaid 10；31-60：45 天前 unpaid 20；90+：120 天前 unpaid 30
        seed_payable(&db, tenant, Uuid::new_v4(), 10, "unpaid", 15).await;
        seed_payable(&db, tenant, Uuid::new_v4(), 20, "unpaid", 45).await;
        seed_payable(&db, tenant, Uuid::new_v4(), 30, "unpaid", 120).await;
        // 排除：已结清（settlement_status='paid'）不计入账龄
        seed_payable(&db, tenant, Uuid::new_v4(), 40, "paid", 20).await;

        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_payable_aging(tenant, None, &mut txn)
                .await
                .expect("应付账龄聚合");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(bucket_amount_count(&out, "0-30天"), ("10".into(), 1));
        assert_eq!(bucket_amount_count(&out, "31-60天"), ("20".into(), 1));
        assert_eq!(bucket_amount_count(&out, "61-90天"), ("0".into(), 0));
        assert_eq!(bucket_amount_count(&out, "90天以上"), ("30".into(), 1));
        assert_eq!(out["total_overdue_amount"].as_str().unwrap(), "60");
        assert_eq!(out["total_overdue_count"].as_i64().unwrap(), 3);

        cleanup_aging(&db, tenant).await;
    }

    /// 汇总：净逾期 = 应收逾期合计 − 应付逾期合计。
    #[tokio::test]
    async fn aging_summary_net_overdue_receivable_minus_payable() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_aging_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        // 应收汇总按进度态 settlement_status=unpaid 计入 100；应付汇总按 status=unpaid 计入 60。
        seed_receivable_full(
            &db,
            tenant,
            Uuid::new_v4(),
            100,
            "active",
            "unpaid",
            Some("客户甲"),
            15,
            false,
            None,
        )
        .await;
        seed_payable_full(
            &db,
            tenant,
            Uuid::new_v4(),
            60,
            "unpaid",
            Some("供应商乙"),
            15,
            None,
        )
        .await;

        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_aging_summary(tenant, &mut txn)
                .await
                .expect("账龄汇总");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(
            out["receivable"]["total_overdue_amount"].as_str().unwrap(),
            "100"
        );
        assert_eq!(
            out["payable"]["total_overdue_amount"].as_str().unwrap(),
            "60"
        );
        assert_eq!(out["net_overdue"].as_str().unwrap(), "40");
        let summary = &out["summary"];
        assert_eq!(summary["total_receivable_overdue"].as_str().unwrap(), "100");
        assert_eq!(summary["total_payable_overdue"].as_str().unwrap(), "60");
        assert_eq!(summary["net_position"].as_str().unwrap(), "40");

        cleanup_aging(&db, tenant).await;
    }

    /// 明细下钻：按桶日期过滤，软删排除；不传桶返回全部未删行。
    #[tokio::test]
    async fn aging_detail_filters_by_bucket_and_excludes_deleted() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_aging_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        // detail 筛台账态 status='unpaid'（既有口径）；15 天前 甲 10、120 天前 乙 20、20 天前 丙 软删 30。
        seed_receivable_full(
            &db,
            tenant,
            Uuid::new_v4(),
            10,
            "unpaid",
            "unpaid",
            Some("客户甲"),
            15,
            false,
            None,
        )
        .await;
        seed_receivable_full(
            &db,
            tenant,
            Uuid::new_v4(),
            20,
            "unpaid",
            "unpaid",
            Some("客户乙"),
            120,
            false,
            None,
        )
        .await;
        seed_receivable_full(
            &db,
            tenant,
            Uuid::new_v4(),
            30,
            "unpaid",
            "unpaid",
            Some("客户丙"),
            20,
            true,
            None,
        )
        .await;

        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let in_bucket = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_aging_detail(tenant, "receivable", Some("0-30天".to_string()), &mut txn)
                .await
                .expect("账龄明细 0-30 桶");
            txn.rollback().await.unwrap();
            out
        })
        .await;
        assert_eq!(in_bucket["total"].as_i64().unwrap(), 1);
        let item = &in_bucket["items"][0];
        assert_eq!(item["name"].as_str().unwrap(), "客户甲");
        assert_eq!(item["amount"].as_str().unwrap(), "10");

        let all = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_aging_detail(tenant, "receivable", None, &mut txn)
                .await
                .expect("账龄明细全量");
            txn.rollback().await.unwrap();
            out
        })
        .await;
        assert_eq!(all["total"].as_i64().unwrap(), 2, "软删行应被排除");

        cleanup_aging(&db, tenant).await;
    }

    /// 月度趋势：按 created_at 归属月份分桶，本月/上月两段分别聚合四桶。
    #[tokio::test]
    async fn aging_trend_two_months_buckets_by_created_at() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_aging_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let this_month = Utc::now();
        let last_month = Utc::now()
            .checked_sub_signed(Duration::days(40))
            .expect("上月时点换算");
        // 本月创建、到期日当天 10；上月创建、到期日 150 天前 30。
        // trend 桶以该段月末为基准日按 due_date 分桶：90 天以上桶要求
        // `due_date < 月末-90天`。到期日按 `now - N 天` 推算，N 必须大到在
        // 任何月长下都满足该不等式：N=120 时临界式为 `now < 月末+30`，
        // 在 31 天月份的月末两天（如 2026-12-30/31）会落到 61-90 桶致红；
        // 取 N=150（临界式 `now < 月末+60`）恒成立，避免跨日期抖动。
        seed_receivable_full(
            &db,
            tenant,
            Uuid::new_v4(),
            10,
            "unpaid",
            "unpaid",
            None,
            0,
            false,
            Some(this_month),
        )
        .await;
        seed_receivable_full(
            &db,
            tenant,
            Uuid::new_v4(),
            30,
            "unpaid",
            "unpaid",
            None,
            150,
            false,
            Some(last_month),
        )
        .await;

        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_aging_trend(tenant, "receivable", 2, &mut txn)
                .await
                .expect("账龄趋势");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        let trend = out["trend"].as_array().expect("趋势数组");
        // 本用例同时钉住两件与日期相关的事：
        //   · 到期日按月内月末的 90 天边界分桶（N=150 保证任何月长都落 90 天以上）；
        //   · 段的时间窗上界是「下月 1 日零点」这个排他边界。若实现退回
        //     `created_at <= 月末当天零点`，每月最后一天当天创建的种子会被漏掉，
        //     下面 trend[1] 的 total 就会从 40 掉到 30 —— 这正是 2026-12-31 的复现形态。
        assert_eq!(trend[0]["period"].as_str().unwrap(), "1月前");
        assert_eq!(trend[0]["total"].as_str().unwrap(), "30");
        assert_eq!(trend[0]["buckets"]["90天以上"].as_str().unwrap(), "30");
        // trend[1] 为 0 月前段：两条均计入，0-30 天 10 + 90 天以上 30 = 40。
        assert_eq!(trend[1]["period"].as_str().unwrap(), "0月前");
        assert_eq!(trend[1]["total"].as_str().unwrap(), "40");
        assert_eq!(trend[1]["buckets"]["0-30天"].as_str().unwrap(), "10");
        assert_eq!(trend[1]["buckets"]["90天以上"].as_str().unwrap(), "30");

        cleanup_aging(&db, tenant).await;
    }
}
