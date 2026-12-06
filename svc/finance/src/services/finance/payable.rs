use rust_decimal::Decimal;
use serde_json::{json, Value};
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

/// 从 JSON 数值解析为 Decimal（仅入参解析，落库保持 Decimal 精度）
fn decimal_from_value(v: Option<&Value>) -> Option<Decimal> {
    v.and_then(|v| v.as_f64())
        .and_then(Decimal::from_f64_retain)
}

use super::erp_ar_ap_status::ErpLedgerStatus;
use super::FinanceService;
use topems_shared_core::error::TopemsError;

impl FinanceService {
    pub async fn list_payables(
        &self,
        tenant_id: Uuid,
        page: i64,
        page_size: i64,
        status: Option<String>,
        supplier_id: Option<Uuid>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let offset = (page - 1) * page_size;

        let mut sql =
            "SELECT id, tenant_id, payable_no, supplier_id, supplier_name, invoice_no, invoice_date, due_date, amount, currency, paid_amount, status, description, created_by, created_at, updated_at FROM finance.erp_payables WHERE deleted_at IS NULL AND (tenant_id = $1::uuid)".to_string();
        let mut count_sql =
            "SELECT COUNT(*) FROM finance.erp_payables WHERE deleted_at IS NULL AND (tenant_id = $1::uuid)"
                .to_string();

        let mut cond = Vec::new();
        if status.is_some() {
            cond.push("status = $2".to_string());
        }
        if supplier_id.is_some() {
            let idx = if status.is_some() { 3 } else { 2 };
            cond.push(format!("supplier_id = ${}", idx));
        }

        if !cond.is_empty() {
            let cond_str = cond.join(" AND ");
            sql.push_str(" AND ");
            sql.push_str(&cond_str);
            count_sql.push_str(" AND ");
            count_sql.push_str(&cond_str);
        }

        sql.push_str(" ORDER BY created_at DESC LIMIT $");
        let limit_idx = if status.is_some() && supplier_id.is_some() {
            4
        } else if status.is_some() || supplier_id.is_some() {
            3
        } else {
            2
        };
        sql.push_str(&limit_idx.to_string());
        sql.push_str(" OFFSET $");
        sql.push_str(&(limit_idx + 1).to_string());

        let mut query = sqlx::query(sqlx::AssertSqlSafe(sql)).bind(tenant_id);
        let mut count_query =
            sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(count_sql)).bind(tenant_id);

        if let Some(ref s) = status {
            query = query.bind(s);
            count_query = count_query.bind(s);
        }
        if let Some(sid) = supplier_id {
            query = query.bind(sid);
            count_query = count_query.bind(sid);
        }

        query = query.bind(page_size).bind(offset);

        let mut scope = self.read_scope(txn).await?;

        let rows = query.fetch_all(&mut scope).await?;
        let total = count_query.fetch_one(&mut scope).await.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "应付单总数统计失败，分页总数按 0 展示");
            0
        });

        let items: Vec<Value> = rows
            .iter()
            .map(|row| {
                let id: Uuid = sqlx::Row::get(row, "id");
                let supplier_name: Option<String> = sqlx::Row::try_get(row, "supplier_name").ok();
                let amount: Option<Decimal> = sqlx::Row::try_get(row, "amount").ok();
                let status: Option<String> = sqlx::Row::try_get(row, "status").ok();
                let created_at: Option<chrono::DateTime<chrono::Utc>> =
                    sqlx::Row::try_get(row, "created_at").ok();
                let payable_no: Option<String> = sqlx::Row::try_get(row, "payable_no").ok();
                let supplier_id: Option<Uuid> =
                    sqlx::Row::try_get(row, "supplier_id").ok().flatten();
                let invoice_no: Option<String> = sqlx::Row::try_get(row, "invoice_no").ok();
                let invoice_date: Option<chrono::DateTime<chrono::Utc>> =
                    sqlx::Row::try_get(row, "invoice_date").ok();
                let due_date: Option<chrono::DateTime<chrono::Utc>> =
                    sqlx::Row::try_get(row, "due_date").ok();
                let currency: Option<String> = sqlx::Row::try_get(row, "currency").ok();
                let paid_amount: Decimal =
                    sqlx::Row::try_get(row, "paid_amount").unwrap_or(Decimal::ZERO);
                let description: Option<String> = sqlx::Row::try_get(row, "description").ok();
                let updated_at: Option<chrono::DateTime<chrono::Utc>> =
                    sqlx::Row::try_get(row, "updated_at").ok();
                json!({
                    "id": id.to_string(),
                    "payable_no": payable_no,
                    "supplier_id": supplier_id.map(|v| v.to_string()),
                    "supplier_name": supplier_name,
                    "invoice_no": invoice_no,
                    "amount": amount,
                    "currency": currency,
                    "paid_amount": paid_amount,
                    "status": status,
                    "description": description,
                    "invoice_date": invoice_date.map(|d| d.to_rfc3339()),
                    "due_date": due_date.map(|d| d.to_rfc3339()),
                    "created_at": created_at.map(|d| d.to_rfc3339()),
                    "updated_at": updated_at.map(|d| d.to_rfc3339()),
                })
            })
            .collect();

        Ok(json!({
            "items": items,
            "total": total,
            "page": page,
            "page_size": page_size
        }))
    }

    pub async fn get_payable(
        &self,
        tenant_id: Uuid,
        payable_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let row = sqlx::query(
            only_own_schema_query!("finance", "SELECT id, tenant_id, payable_no, supplier_id, supplier_name, invoice_no, invoice_date, due_date, amount, currency, paid_amount, status, description, created_by, created_at, updated_at FROM finance.erp_payables WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND id = $2"),
        )
        .bind(tenant_id)
        .bind(payable_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("应付账款不存在".to_string()))?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let supplier_name: Option<String> = sqlx::Row::try_get(&row, "supplier_name").ok();
        let amount: Option<Decimal> = sqlx::Row::try_get(&row, "amount").ok();
        let status: Option<String> = sqlx::Row::try_get(&row, "status").ok();
        let payable_no: Option<String> = sqlx::Row::try_get(&row, "payable_no").ok();
        let supplier_id: Option<Uuid> = sqlx::Row::try_get(&row, "supplier_id").ok().flatten();
        let invoice_no: Option<String> = sqlx::Row::try_get(&row, "invoice_no").ok();
        let invoice_date: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::Row::try_get(&row, "invoice_date").ok();
        let due_date: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::Row::try_get(&row, "due_date").ok();
        let currency: Option<String> = sqlx::Row::try_get(&row, "currency").ok();
        let paid_amount: Decimal = sqlx::Row::try_get(&row, "paid_amount").unwrap_or(Decimal::ZERO);
        let description: Option<String> = sqlx::Row::try_get(&row, "description").ok();
        let updated_at: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::Row::try_get(&row, "updated_at").ok();

        Ok(json!({
            "id": id.to_string(),
            "payable_no": payable_no,
            "supplier_id": supplier_id.map(|v| v.to_string()),
            "supplier_name": supplier_name,
            "invoice_no": invoice_no,
            "amount": amount,
            "currency": currency,
            "paid_amount": paid_amount,
            "status": status,
            "description": description,
            "invoice_date": invoice_date.map(|d| d.to_rfc3339()),
            "due_date": due_date.map(|d| d.to_rfc3339()),
            "updated_at": updated_at.map(|d| d.to_rfc3339()),
        }))
    }

    pub async fn create_payable(
        &self,
        tenant_id: Uuid,
        req: Value,
        created_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let created_by = Uuid::parse_str(created_by)
            .map_err(|_| TopemsError::ValidationFailed("无效的操作人ID".to_string()))?;
        let supplier_name = req
            .get("supplier_name")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let amount = decimal_from_value(req.get("amount")).unwrap_or(Decimal::ZERO);

        let mut scope = self.write_scope(txn).await?;

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "INSERT INTO finance.erp_payables (tenant_id, supplier_name, amount, status, created_by)
             VALUES ($1, $2, $3, 'active', $4)
             RETURNING id, supplier_name, amount, status, created_at"
        ))
        .bind(tenant_id)
        .bind(supplier_name)
        .bind(amount)
        .bind(created_by)
        .fetch_one(&mut scope)
        .await?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let supplier_name: String = sqlx::Row::get(&row, "supplier_name");
        let amount: Decimal = sqlx::Row::get(&row, "amount");
        let status: String = sqlx::Row::get(&row, "status");

        scope.commit().await?;

        Ok(json!({
            "id": id.to_string(),
            "supplier_name": supplier_name,
            "amount": amount,
            "status": status,
        }))
    }

    pub async fn update_payable(
        &self,
        tenant_id: Uuid,
        payable_id: Uuid,
        req: Value,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let supplier_name = req.get("supplier_name").and_then(|v| v.as_str());
        let amount = decimal_from_value(req.get("amount"));
        let status = match req.get("status").and_then(|v| v.as_str()) {
            None => None,
            Some(raw) => match ErpLedgerStatus::from_db_str(raw) {
                Some(status) => Some(status),
                None => {
                    return Err(TopemsError::ValidationFailed(
                        "状态仅支持 active/inactive/archived".to_string(),
                    ))
                }
            },
        };

        let mut scope = self.write_scope(txn).await?;

        let current_raw: Option<String> = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            "SELECT status FROM finance.erp_payables \
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(tenant_id)
        .bind(payable_id)
        .fetch_optional(&mut scope)
        .await?;
        let current_raw =
            current_raw.ok_or_else(|| TopemsError::NotFound("应付账款不存在".to_string()))?;
        let current = ErpLedgerStatus::from_db_str(&current_raw).ok_or_else(|| {
            TopemsError::ValidationFailed("应付账款状态不在规范集合内".to_string())
        })?;
        if current == ErpLedgerStatus::Archived {
            return Err(TopemsError::ValidationFailed(
                "已归档应付账款不可编辑".to_string(),
            ));
        }
        if let Some(target) = status {
            if !current.can_transition_to(target) {
                return Err(TopemsError::ValidationFailed(
                    "应付账款状态流转不合法".to_string(),
                ));
            }
        }

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_payables
             SET supplier_name = COALESCE($1, supplier_name),
                 amount = COALESCE($2, amount),
                 status = COALESCE($3, status),
                 updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $4 AND id = $5 AND status = $6 AND deleted_at IS NULL
             RETURNING id, supplier_name, amount, status, updated_at"
        ))
        .bind(supplier_name)
        .bind(amount)
        .bind(status.map(ErpLedgerStatus::as_str))
        .bind(tenant_id)
        .bind(payable_id)
        .bind(current.as_str())
        .fetch_optional(&mut scope)
        .await?;
        let row = row.ok_or_else(|| {
            TopemsError::ValidationFailed("应付账款状态已变化，请刷新后重试".to_string())
        })?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let supplier_name: String = sqlx::Row::get(&row, "supplier_name");
        let amount: Decimal = sqlx::Row::get(&row, "amount");
        let status: String = sqlx::Row::get(&row, "status");

        scope.commit().await?;

        Ok(json!({
            "id": id.to_string(),
            "supplier_name": supplier_name,
            "amount": amount,
            "status": status,
        }))
    }

    pub async fn delete_payable(
        &self,
        tenant_id: Uuid,
        payable_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(), TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let current_raw: Option<String> = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            "SELECT status FROM finance.erp_payables \
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(tenant_id)
        .bind(payable_id)
        .fetch_optional(&mut scope)
        .await?;
        let current_raw =
            current_raw.ok_or_else(|| TopemsError::NotFound("应付账款不存在".to_string()))?;
        let current = ErpLedgerStatus::from_db_str(&current_raw).ok_or_else(|| {
            TopemsError::ValidationFailed("应付账款状态不在规范集合内".to_string())
        })?;
        if !current.can_delete() {
            return Err(TopemsError::ValidationFailed(
                "启用中的应付账款不可删除，请先停用或归档".to_string(),
            ));
        }

        let result = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_payables SET deleted_at = NOW() \
             WHERE tenant_id = $1 AND id = $2 AND status = $3 AND deleted_at IS NULL"
        ))
        .bind(tenant_id)
        .bind(payable_id)
        .bind(current.as_str())
        .execute(&mut scope)
        .await?;

        if result.rows_affected() == 0 {
            return Err(TopemsError::ValidationFailed(
                "应付账款状态已变化，请刷新后重试".to_string(),
            ));
        }

        scope.commit().await?;

        Ok(())
    }

    pub async fn get_payable_aging(
        &self,
        tenant_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let rows = sqlx::query(
            only_own_schema_query!("finance", "SELECT
                '0-30天' as bucket,
                COALESCE(SUM(CASE WHEN due_date >= CURRENT_DATE - INTERVAL '30 days' AND status = 'unpaid' THEN amount ELSE 0 END), 0) as amount,
                COUNT(*) FILTER (WHERE due_date >= CURRENT_DATE - INTERVAL '30 days' AND status = 'unpaid') as cnt
             FROM finance.erp_payables WHERE (tenant_id = $1::uuid)
             UNION ALL
             SELECT '31-60天',
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '30 days' AND due_date >= CURRENT_DATE - INTERVAL '60 days' AND status = 'unpaid' THEN amount ELSE 0 END), 0),
                COUNT(*) FILTER (WHERE due_date < CURRENT_DATE - INTERVAL '30 days' AND due_date >= CURRENT_DATE - INTERVAL '60 days' AND status = 'unpaid')
             FROM finance.erp_payables WHERE (tenant_id = $1::uuid)
             UNION ALL
             SELECT '61-90天',
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '60 days' AND due_date >= CURRENT_DATE - INTERVAL '90 days' AND status = 'unpaid' THEN amount ELSE 0 END), 0),
                COUNT(*) FILTER (WHERE due_date < CURRENT_DATE - INTERVAL '60 days' AND due_date >= CURRENT_DATE - INTERVAL '90 days' AND status = 'unpaid')
             FROM finance.erp_payables WHERE (tenant_id = $1::uuid)
             UNION ALL
             SELECT '90天以上',
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '90 days' AND status = 'unpaid' THEN amount ELSE 0 END), 0),
                COUNT(*) FILTER (WHERE due_date < CURRENT_DATE - INTERVAL '90 days' AND status = 'unpaid')
             FROM finance.erp_payables WHERE (tenant_id = $1::uuid)"),
        )
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;

        let mut aging_buckets = Vec::new();
        let mut total_amount = Decimal::ZERO;
        let mut total_count = 0_i64;

        for row in &rows {
            let bucket: String = sqlx::Row::get(row, "bucket");
            let amount: Decimal = sqlx::Row::try_get(row, "amount").unwrap_or(Decimal::ZERO);
            let cnt: i64 = sqlx::Row::try_get(row, "cnt").unwrap_or(0);
            total_amount += amount;
            total_count += cnt;
            aging_buckets.push(json!({
                "bucket": bucket,
                "amount": amount,
                "count": cnt
            }));
        }

        Ok(json!({
            "aging_buckets": aging_buckets,
            "total_overdue_amount": total_amount,
            "total_overdue_count": total_count
        }))
    }

    pub async fn batch_create_payables(
        &self,
        tenant_id: Uuid,
        items: Vec<Value>,
        created_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let mut results = Vec::new();
        let mut success_count = 0;
        let mut fail_count = 0;

        for item in items {
            match self.create_payable(tenant_id, item, created_by, txn).await {
                Ok(data) => {
                    success_count += 1;
                    results.push(json!({
                        "success": true,
                        "data": data
                    }));
                }
                Err(e) => {
                    fail_count += 1;
                    results.push(json!({
                        "success": false,
                        "error": e.to_string()
                    }));
                }
            }
        }

        Ok(json!({
            "success_count": success_count,
            "fail_count": fail_count,
            "results": results
        }))
    }
}

#[cfg(test)]
mod b3_payable_db_tests {
    use super::*;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};
    use uuid::Uuid;

    topems_test_support::sqlx_dsn_guard!();

    async fn ensure_payable_table(pool: &sqlx::PgPool) {
        let _fixture_guard = topems_test_support::fixture_lock().lock().await;
        sqlx::query("CREATE SCHEMA IF NOT EXISTS finance")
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
            "ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS payable_no TEXT",
            "ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS supplier_id UUID",
            "ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS supplier_name TEXT",
            "ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS invoice_no TEXT",
            "ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS invoice_date TIMESTAMPTZ",
            "ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS description TEXT",
            "ALTER TABLE finance.erp_payables ADD COLUMN IF NOT EXISTS created_by UUID",
        ] {
            sqlx::query(stmt).execute(pool).await.unwrap();
        }
    }

    fn test_service(db: Db) -> FinanceService {
        let client = TypedServiceClient::new(WorkflowApi, "http://localhost:0")
            .expect("空壳 workflow 客户端");
        FinanceService::new(db, client)
    }

    /// 经系统作用域插入测试应付（绕过 RLS 插数；业务校验仍走租户通道）。
    async fn seed_payable_ledger(
        db: &Db,
        tenant: Uuid,
        pid: Uuid,
        amount: i64,
        ledger_status: &str,
        supplier_name: &str,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query(
            r#"INSERT INTO finance.erp_payables
               (id, tenant_id, supplier_name, amount, currency, paid_amount, status)
               VALUES ($1,$2,$3,$4,'CNY',0,$5)"#,
        )
        .bind(pid)
        .bind(tenant)
        .bind(supplier_name)
        .bind(Decimal::new(amount, 0))
        .bind(ledger_status)
        .execute(&mut sys)
        .await
        .expect("测试应付插入");
        sys.commit().await.expect("测试应付提交");
    }

    async fn cleanup_payable(db: &Db, tenant: Uuid) {
        let mut cleanup = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.erp_payables WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理应付");
        cleanup.commit().await.expect("清理提交");
    }

    /// CRUD：新建应付落库 active，供应商名/金额回写。
    #[tokio::test]
    async fn create_payable_persists_active() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_payable_table(&pool).await;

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
                .create_payable(
                    tenant,
                    json!({"supplier_name": "CRUD供应商", "amount": 80}),
                    &Uuid::new_v4().to_string(),
                    &mut txn,
                )
                .await
                .expect("新建应付应成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        let new_id = Uuid::parse_str(out["id"].as_str().unwrap()).expect("应付 id 解析");
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (name, amount, status): (String, Decimal, String) = sqlx::query_as(
            "SELECT supplier_name, amount, status FROM finance.erp_payables WHERE id = $1",
        )
        .bind(new_id)
        .fetch_one(&mut sys)
        .await
        .expect("应付落库核查");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(name, "CRUD供应商");
        assert_eq!(amount, Decimal::new(80, 0));
        assert_eq!(status, "active", "新建应付台账态应为 active");
        cleanup_payable(&db, tenant).await;
    }

    /// CRUD：active 应付可更名/改金额，台账态保持 active。
    #[tokio::test]
    async fn update_payable_active_editable() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_payable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let pid = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_payable_ledger(&db, tenant, pid, 100, "active", "旧供应商").await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.update_payable(
                tenant,
                pid,
                json!({"supplier_name": "更名供应商", "amount": 120}),
                &mut txn,
            )
            .await
            .expect("active 应付应可编辑");
            txn.commit().await.unwrap();
        })
        .await;

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (name, amount, status): (String, Decimal, String) = sqlx::query_as(
            "SELECT supplier_name, amount, status FROM finance.erp_payables WHERE id = $1",
        )
        .bind(pid)
        .fetch_one(&mut sys)
        .await
        .expect("应付编辑核查");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(name, "更名供应商");
        assert_eq!(amount, Decimal::new(120, 0));
        assert_eq!(status, "active");
        cleanup_payable(&db, tenant).await;
    }

    /// CRUD：已归档应付不可编辑，字段保持不变。
    #[tokio::test]
    async fn update_payable_archived_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_payable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let pid = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_payable_ledger(&db, tenant, pid, 100, "archived", "归档供应商").await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .update_payable(tenant, pid, json!({"supplier_name": "试图更名"}), &mut txn)
                .await
                .expect_err("归档应付必须拒绝编辑");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("已归档"),
            "错误应指明已归档不可编辑: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let name: String =
            sqlx::query_scalar("SELECT supplier_name FROM finance.erp_payables WHERE id = $1")
                .bind(pid)
                .fetch_one(&mut sys)
                .await
                .expect("应付字段核查");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(name, "归档供应商", "拒绝后字段不变");
        cleanup_payable(&db, tenant).await;
    }

    /// CRUD：inactive（停用）应付可软删；active 启用中应付拒绝删除。
    #[tokio::test]
    async fn delete_payable_inactive_soft_deletes_and_active_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_payable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let inactive = Uuid::new_v4();
        let active = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_payable_ledger(&db, tenant, inactive, 60, "inactive", "停用供应商").await;
        seed_payable_ledger(&db, tenant, active, 60, "active", "启用供应商").await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        // inactive 停用应付：独立事务提交软删
        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.delete_payable(tenant, inactive, &mut txn)
                .await
                .expect("停用应付软删应成功");
            txn.commit().await.unwrap();
        })
        .await;

        // active 启用中应付：拒绝删除，事务回滚
        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .delete_payable(tenant, active, &mut txn)
                .await
                .expect_err("启用中应付必须拒绝删除");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("启用中"),
            "错误应指明启用中不可删除: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let inactive_deleted: bool = sqlx::query_scalar(
            "SELECT deleted_at IS NOT NULL FROM finance.erp_payables WHERE id = $1",
        )
        .bind(inactive)
        .fetch_one(&mut sys)
        .await
        .expect("停用应付删除核查");
        let active_deleted: bool = sqlx::query_scalar(
            "SELECT deleted_at IS NOT NULL FROM finance.erp_payables WHERE id = $1",
        )
        .bind(active)
        .fetch_one(&mut sys)
        .await
        .expect("启用应付删除核查");
        sys.rollback().await.expect("查询回滚");

        assert!(inactive_deleted, "停用应付应已软删");
        assert!(!active_deleted, "启用应付不应被删除");
        cleanup_payable(&db, tenant).await;
    }

    /// CRUD 批量：两笔合法应付逐项创建，success_count=2 / fail_count=0，台账各落 active。
    #[tokio::test]
    async fn batch_create_payables_success_counts_items() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_payable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();
        let items = vec![
            json!({"supplier_name": "批量甲", "amount": 60}),
            json!({"supplier_name": "批量乙", "amount": 40}),
        ];

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .batch_create_payables(tenant, items, &actor, &mut txn)
                .await
                .expect("批量创建应付应成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(out["success_count"].as_i64().unwrap(), 2);
        assert_eq!(out["fail_count"].as_i64().unwrap(), 0);
        let results = out["results"].as_array().expect("results 数组");
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r["success"].as_bool().unwrap()));

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (total, active): (i64, i64) = sqlx::query_as(
            r#"SELECT COUNT(*), COUNT(*) FILTER (WHERE status = 'active')
               FROM finance.erp_payables WHERE tenant_id = $1"#,
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("批量应付计数核查");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(total, 2);
        assert_eq!(active, 2);
        cleanup_payable(&db, tenant).await;
    }

    /// create：操作人 ID 非合法 UUID 拒绝建账，不落应付台账。
    #[tokio::test]
    async fn create_payable_invalid_created_by_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_payable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .create_payable(
                    tenant,
                    json!({"supplier_name": "坏操作人供应商", "amount": 30}),
                    "not-a-uuid",
                    &mut txn,
                )
                .await
                .expect_err("非法操作人必须拒绝");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("无效的操作人ID"),
            "错误应指明操作人 ID 无效: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM finance.erp_payables WHERE tenant_id = $1")
                .bind(tenant)
                .fetch_one(&mut sys)
                .await
                .expect("应付计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(count, 0, "拒绝后不得落应付台账");
        cleanup_payable(&db, tenant).await;
    }
}
