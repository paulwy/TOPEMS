use rust_decimal::Decimal;
use serde_json::{json, Value};
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::FinanceService;
use topems_shared_core::error::TopemsError;

/// 从 JSON 数值解析为 Decimal（仅入参解析，落库保持 Decimal 精度）
fn decimal_from_value(v: Option<&Value>) -> Option<Decimal> {
    v.and_then(|v| v.as_f64())
        .and_then(Decimal::from_f64_retain)
}

/// 由预收余额派生预收状态：`balance <= 0` → `settled`，否则 `open`。
fn derive_prepayment_status(balance: Decimal) -> &'static str {
    if balance <= Decimal::ZERO {
        "settled"
    } else {
        "open"
    }
}

impl FinanceService {
    /// B1-R3 预收台账列表（只读）：按租户隔离，支持状态 / 客户筛选。
    pub async fn list_prepayments(
        &self,
        tenant_id: Uuid,
        page: i64,
        page_size: i64,
        status: Option<String>,
        customer_id: Option<Uuid>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let offset = (page - 1) * page_size;

        let mut sql =
            "SELECT id, tenant_id, customer_id, customer_name, currency, amount, balance, status, source_collection_id, remark, created_at, updated_at
             FROM finance.erp_customer_prepayments
             WHERE tenant_id = $1::uuid"
                .to_string();
        let mut count_sql =
            "SELECT COUNT(*) FROM finance.erp_customer_prepayments WHERE tenant_id = $1::uuid"
                .to_string();

        let mut cond = Vec::new();
        if status.is_some() {
            cond.push("status = $2".to_string());
        }
        if customer_id.is_some() {
            let idx = if status.is_some() { 3 } else { 2 };
            cond.push(format!("customer_id = ${}", idx));
        }

        if !cond.is_empty() {
            let cond_str = cond.join(" AND ");
            sql.push_str(" AND ");
            sql.push_str(&cond_str);
            count_sql.push_str(" AND ");
            count_sql.push_str(&cond_str);
        }

        sql.push_str(" ORDER BY created_at DESC LIMIT $");
        let limit_idx = if status.is_some() && customer_id.is_some() {
            4
        } else if status.is_some() || customer_id.is_some() {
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
        if let Some(cid) = customer_id {
            query = query.bind(cid);
            count_query = count_query.bind(cid);
        }
        query = query.bind(page_size).bind(offset);

        let mut scope = self.read_scope(txn).await?;

        let rows = query.fetch_all(&mut scope).await?;
        let total = count_query.fetch_one(&mut scope).await.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "预收台账总数统计失败，分页总数按 0 展示");
            0
        });

        let items: Vec<Value> = rows
            .iter()
            .map(|row| {
                let id: Uuid = sqlx::Row::get(row, "id");
                let customer_id: Option<Uuid> =
                    sqlx::Row::try_get(row, "customer_id").ok().flatten();
                let customer_name: Option<String> = sqlx::Row::try_get(row, "customer_name").ok();
                let currency: Option<String> = sqlx::Row::try_get(row, "currency").ok();
                let amount: Decimal = sqlx::Row::try_get(row, "amount").unwrap_or(Decimal::ZERO);
                let balance: Decimal = sqlx::Row::try_get(row, "balance").unwrap_or(Decimal::ZERO);
                let status: Option<String> = sqlx::Row::try_get(row, "status").ok();
                let source_collection_id: Option<Uuid> =
                    sqlx::Row::try_get(row, "source_collection_id")
                        .ok()
                        .flatten();
                let remark: Option<String> = sqlx::Row::try_get(row, "remark").ok();
                let created_at: Option<chrono::DateTime<chrono::Utc>> =
                    sqlx::Row::try_get(row, "created_at").ok();
                json!({
                    "id": id.to_string(),
                    "customer_id": customer_id.map(|v| v.to_string()),
                    "customer_name": customer_name,
                    "currency": currency,
                    "amount": amount,
                    "balance": balance,
                    "status": status,
                    "source_collection_id": source_collection_id.map(|v| v.to_string()),
                    "remark": remark,
                    "created_at": created_at.map(|d| d.to_rfc3339()),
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

    /// F-P1 预收台账单查：按租户隔离回传一条预收全字段，不存在返回 NotFound。
    pub async fn get_prepayment(
        &self,
        tenant_id: Uuid,
        prepayment_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, tenant_id, customer_id, customer_name, currency, amount, balance, status, source_collection_id, remark, created_at, updated_at
             FROM finance.erp_customer_prepayments
             WHERE tenant_id = $1::uuid AND id = $2"
        ))
        .bind(tenant_id)
        .bind(prepayment_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("预收台账不存在".to_string()))?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let customer_id: Option<Uuid> = sqlx::Row::try_get(&row, "customer_id").ok().flatten();
        let customer_name: Option<String> = sqlx::Row::try_get(&row, "customer_name").ok();
        let currency: Option<String> = sqlx::Row::try_get(&row, "currency").ok();
        let amount: Decimal = sqlx::Row::try_get(&row, "amount").unwrap_or(Decimal::ZERO);
        let balance: Decimal = sqlx::Row::try_get(&row, "balance").unwrap_or(Decimal::ZERO);
        let status: Option<String> = sqlx::Row::try_get(&row, "status").ok();
        let source_collection_id: Option<Uuid> = sqlx::Row::try_get(&row, "source_collection_id")
            .ok()
            .flatten();
        let remark: Option<String> = sqlx::Row::try_get(&row, "remark").ok();
        let created_at: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::Row::try_get(&row, "created_at").ok();
        let updated_at: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::Row::try_get(&row, "updated_at").ok();

        // F-U3 详情回传冲抵追溯明细（erp_prepayment_applications），join 应收取票号/客户便于追溯
        let app_rows = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT a.id, a.receivable_id, a.amount, a.currency, a.applied_at,
                    r.invoice_no, r.customer_name
             FROM finance.erp_prepayment_applications a
             LEFT JOIN finance.erp_receivables r ON r.id = a.receivable_id
             WHERE a.tenant_id = $1 AND a.prepayment_id = $2
             ORDER BY a.applied_at ASC"
        ))
        .bind(tenant_id)
        .bind(id)
        .fetch_all(&mut scope)
        .await?;

        let applications: Vec<Value> = app_rows
            .iter()
            .map(|ar| {
                let aid: Uuid = sqlx::Row::get(ar, "id");
                let receivable_id: Option<Uuid> =
                    sqlx::Row::try_get(ar, "receivable_id").ok().flatten();
                let amount: Decimal = sqlx::Row::try_get(ar, "amount").unwrap_or(Decimal::ZERO);
                let currency: Option<String> = sqlx::Row::try_get(ar, "currency").ok();
                let applied_at: Option<chrono::DateTime<chrono::Utc>> =
                    sqlx::Row::try_get(ar, "applied_at").ok();
                let invoice_no: Option<String> = sqlx::Row::try_get(ar, "invoice_no").ok();
                let app_customer_name: Option<String> =
                    sqlx::Row::try_get(ar, "customer_name").ok();
                json!({
                    "id": aid.to_string(),
                    "receivable_id": receivable_id.map(|v| v.to_string()),
                    "invoice_no": invoice_no,
                    "customer_name": app_customer_name,
                    "amount": amount,
                    "currency": currency,
                    "applied_at": applied_at.map(|d| d.to_rfc3339()),
                })
            })
            .collect();

        Ok(json!({
            "id": id.to_string(),
            "customer_id": customer_id.map(|v| v.to_string()),
            "customer_name": customer_name,
            "currency": currency,
            "amount": amount,
            "balance": balance,
            "status": status,
            "source_collection_id": source_collection_id.map(|v| v.to_string()),
            "remark": remark,
            "created_at": created_at.map(|d| d.to_rfc3339()),
            "updated_at": updated_at.map(|d| d.to_rfc3339()),
            "applications": applications,
        }))
    }

    /// B1-S3 显式登记预收：独立于收款落一笔客户预收台账，`balance = amount`、`open`。
    pub async fn create_prepayment(
        &self,
        tenant_id: Uuid,
        req: Value,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let pick_str = |keys: &[&str]| -> Option<String> {
            keys.iter()
                .find_map(|k| req.get(*k).and_then(|v| v.as_str()))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };

        let customer_name = pick_str(&["customer_name"]).unwrap_or_default();
        let customer_id = pick_str(&["customer_id"]).and_then(|v| Uuid::parse_str(&v).ok());
        let currency = pick_str(&["currency"]).unwrap_or_else(|| "CNY".to_string());
        let remark = pick_str(&["remark"]);
        let amount = decimal_from_value(req.get("amount")).unwrap_or(Decimal::ZERO);
        if amount <= Decimal::ZERO {
            return Err(TopemsError::ValidationFailed(
                "预收金额必须大于 0".to_string(),
            ));
        }

        let mut scope = self.write_scope(txn).await?;

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "INSERT INTO finance.erp_customer_prepayments
                (tenant_id, customer_id, customer_name, currency, amount, balance, status, remark)
             VALUES ($1, $2, $3, $4, $5, $5, 'open', $6)
             RETURNING id, balance, status, created_at"
        ))
        .bind(tenant_id)
        .bind(customer_id)
        .bind(customer_name.clone())
        .bind(currency)
        .bind(amount)
        .bind(remark)
        .fetch_one(&mut scope)
        .await?;

        scope.commit().await?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let balance: Decimal = sqlx::Row::get(&row, "balance");
        let status: String = sqlx::Row::get(&row, "status");
        let created_at: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::Row::try_get(&row, "created_at").ok();

        Ok(json!({
            "id": id.to_string(),
            "amount": amount,
            "balance": balance,
            "status": status,
            "customer_id": customer_id.map(|v| v.to_string()),
            "customer_name": customer_name,
            "created_at": created_at.map(|d| d.to_rfc3339()),
            "message": "预收登记成功"
        }))
    }

    /// B1-S4 预收冲抵应收：锁预收 → 同客户 / 币种 / 预收余额 / 应收余额校验 → 累计应收、扣减预收；
    /// `balance = 0` 置 `settled`，快照条件更新防并发。不跨客户摊派、不造负应收。
    pub async fn apply_prepayment(
        &self,
        tenant_id: Uuid,
        prepayment_id: Uuid,
        receivable_id: Uuid,
        amount: Decimal,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        if amount <= Decimal::ZERO {
            return Err(TopemsError::ValidationFailed(
                "冲抵金额必须大于 0".to_string(),
            ));
        }
        let mut scope = self.write_scope(txn).await?;

        // 锁读预收台账：取余额 / 状态 / 客户 / 币种，同事务防并发重复冲抵
        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, customer_id, customer_name, currency, amount, balance, status
             FROM finance.erp_customer_prepayments
             WHERE tenant_id = $1 AND id = $2
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(prepayment_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("预收台账不存在".to_string()))?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let prep_status: String = sqlx::Row::get(&row, "status");
        if prep_status == "settled" {
            return Ok(json!({
                "id": id.to_string(),
                "status": "settled",
                "message": "预收已结清，无需重复冲抵"
            }));
        }

        let balance_before: Decimal = sqlx::Row::get(&row, "balance");
        if amount > balance_before {
            return Err(TopemsError::ValidationFailed(format!(
                "冲抵金额超出预收余额 ¥{}，不可超额冲抵",
                balance_before
            )));
        }

        let prep_customer_id: Option<Uuid> = sqlx::Row::try_get(&row, "customer_id").ok().flatten();
        let prep_customer_name: Option<String> = sqlx::Row::try_get(&row, "customer_name").ok();
        let prep_currency: Option<String> = sqlx::Row::try_get(&row, "currency").ok();

        // 应收累计：同客户强校 / 币种一致 / 应收余额 / 并发快照在应收方法内校验
        let receivable = self
            .apply_collection_to_receivable(
                tenant_id,
                receivable_id,
                amount,
                prep_currency.as_deref(),
                prep_customer_id,
                prep_customer_name.as_deref(),
                &mut scope,
            )
            .await?;

        let new_balance = balance_before - amount;
        let new_status = derive_prepayment_status(new_balance);

        // 扣减预收余额（balance 快照防并发）
        let updated = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_customer_prepayments
             SET balance = $3, status = $4, updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $1 AND id = $2 AND balance = $5
             RETURNING id, balance, status"
        ))
        .bind(tenant_id)
        .bind(prepayment_id)
        .bind(new_balance)
        .bind(new_status)
        .bind(balance_before)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("预收台账状态已变化，请刷新后重试".to_string())
        })?;

        // F-P2 同事务写预收→应收冲抵明细行，逐笔追溯预收冲抵来源（不替代收款分摊明细表）
        sqlx::query(only_own_schema_query!(
            "finance",
            "INSERT INTO finance.erp_prepayment_applications
                (tenant_id, prepayment_id, receivable_id, amount, currency)
             VALUES ($1, $2, $3, $4, $5)"
        ))
        .bind(tenant_id)
        .bind(id)
        .bind(receivable_id)
        .bind(amount)
        .bind(prep_currency)
        .execute(&mut scope)
        .await?;

        scope.commit().await?;

        let updated_id: Uuid = sqlx::Row::get(&updated, "id");
        let updated_balance: Decimal = sqlx::Row::get(&updated, "balance");
        let updated_status: String = sqlx::Row::get(&updated, "status");

        Ok(json!({
            "prepayment_id": updated_id.to_string(),
            "balance": updated_balance,
            "status": updated_status,
            "receivable": receivable,
            "message": "冲抵成功"
        }))
    }

    /// F-L2 预收 ↔ 2203 预收账款只读对账（决策 9.7）：只核对不过账、不回写任何台账/凭证。
    ///
    /// - 台账侧：`open` 预收本金 / 余额 / 笔数汇总，并按客户给出下钻明细。
    /// - 科目侧双口径：`core_finance_ledger` 已过账贷方余额（credit − debit，负债方向）；
    ///   `core_finance_voucher_lines` 关联 `draft` 凭证的在途净额；参考合计 = 已过账 + 草稿在途。
    /// - 差异标记：`matched` 参考合计与台账余额一致；`draft_unposted` 存在草稿未过账，差异待审批过账复核；
    ///   `legacy_gap` 剔除草稿在途后台账与科目仍有差，需人工复核历史存量或缺凭证。
    pub async fn reconcile_prepayments(
        &self,
        tenant_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        // 台账侧：open 预收汇总
        let ledger_row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT COALESCE(SUM(amount), 0) AS principal,
                    COALESCE(SUM(balance), 0) AS balance,
                    COUNT(*)::bigint AS cnt
             FROM finance.erp_customer_prepayments
             WHERE tenant_id = $1::uuid AND status = 'open'"
        ))
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        let open_principal: Decimal =
            sqlx::Row::try_get(&ledger_row, "principal").unwrap_or(Decimal::ZERO);
        let open_balance: Decimal =
            sqlx::Row::try_get(&ledger_row, "balance").unwrap_or(Decimal::ZERO);
        let open_count: i64 = sqlx::Row::try_get(&ledger_row, "cnt").unwrap_or(0);

        // 科目侧：2203 已过账贷方余额（负债方向 credit − debit）
        let posted_row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT COALESCE(SUM(credit) - SUM(debit), 0) AS credit_balance
             FROM finance.core_finance_ledger
             WHERE tenant_id = $1::uuid AND account_code = '2203' AND deleted_at IS NULL"
        ))
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        let posted_credit_balance: Decimal =
            sqlx::Row::try_get(&posted_row, "credit_balance").unwrap_or(Decimal::ZERO);

        // 科目侧：draft 草稿在途净额（贷 − 借），尚未写入 ledger
        let draft_row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT COALESCE(SUM(vl.credit) - SUM(vl.debit), 0) AS draft_net
             FROM finance.core_finance_voucher_lines vl
             JOIN finance.core_finance_vouchers v ON v.id = vl.voucher_id
             WHERE vl.tenant_id = $1::uuid AND vl.account_code = '2203'
               AND v.status = 'draft' AND v.deleted_at IS NULL"
        ))
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await?;
        let draft_in_transit_net: Decimal =
            sqlx::Row::try_get(&draft_row, "draft_net").unwrap_or(Decimal::ZERO);

        let reference_credit_balance = posted_credit_balance + draft_in_transit_net;
        let balance_diff = reference_credit_balance - open_balance;
        let principal_diff = reference_credit_balance - open_principal;

        let (status, source) = if balance_diff == Decimal::ZERO {
            (
                "matched",
                "科目参考余额（已过账 + 草稿在途）与预收台账余额一致",
            )
        } else if draft_in_transit_net != Decimal::ZERO {
            (
                "draft_unposted",
                "存在草稿凭证尚未审批过账，科目余额仅含已过账部分；差异待草稿过账后复核",
            )
        } else {
            (
                "legacy_gap",
                "剔除草稿在途后台账与科目仍存在差异，需人工复核历史存量或缺漏凭证",
            )
        };

        // 台账客户维度下钻明细
        let detail_rows = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT customer_id, customer_name, currency,
                    COALESCE(SUM(amount), 0) AS principal,
                    COALESCE(SUM(balance), 0) AS balance,
                    COUNT(*)::bigint AS cnt
             FROM finance.erp_customer_prepayments
             WHERE tenant_id = $1::uuid AND status = 'open'
             GROUP BY customer_id, customer_name, currency
             ORDER BY balance DESC"
        ))
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;
        let customers: Vec<Value> = detail_rows
            .iter()
            .map(|row| {
                let customer_id: Option<Uuid> =
                    sqlx::Row::try_get(row, "customer_id").ok().flatten();
                let customer_name: Option<String> = sqlx::Row::try_get(row, "customer_name").ok();
                let currency: Option<String> = sqlx::Row::try_get(row, "currency").ok();
                let principal: Decimal =
                    sqlx::Row::try_get(row, "principal").unwrap_or(Decimal::ZERO);
                let balance: Decimal = sqlx::Row::try_get(row, "balance").unwrap_or(Decimal::ZERO);
                let cnt: i64 = sqlx::Row::try_get(row, "cnt").unwrap_or(0);
                json!({
                    "customer_id": customer_id.map(|v| v.to_string()),
                    "customer_name": customer_name,
                    "currency": currency,
                    "principal": principal,
                    "balance": balance,
                    "count": cnt,
                })
            })
            .collect();

        Ok(json!({
            "account_code": "2203",
            "account_name": "预收账款",
            "ledger": {
                "open_principal": open_principal,
                "open_balance": open_balance,
                "open_count": open_count,
            },
            "voucher": {
                "posted_credit_balance": posted_credit_balance,
                "draft_in_transit_net": draft_in_transit_net,
                "reference_credit_balance": reference_credit_balance,
            },
            "diff": {
                "balance_diff": balance_diff,
                "principal_diff": principal_diff,
                "status": status,
                "source": source,
            },
            "customers": customers,
        }))
    }
}

#[cfg(test)]
mod b1_prepayment_state_tests {
    use super::*;

    fn dec(v: i64) -> Decimal {
        Decimal::new(v, 0)
    }

    #[test]
    fn open_when_balance_remains() {
        assert_eq!(derive_prepayment_status(dec(40)), "open");
    }

    #[test]
    fn settled_when_balance_zero() {
        assert_eq!(derive_prepayment_status(Decimal::ZERO), "settled");
    }

    #[test]
    fn settled_on_non_positive_balance_boundary() {
        // 余额为负在服务层已被余额校验拦截；派生边界只判 <= 0 即结清。
        assert_eq!(derive_prepayment_status(dec(-5)), "settled");
    }
}

#[cfg(test)]
mod b1_prepayment_db_tests {
    use super::*;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};

    topems_test_support::sqlx_dsn_guard!();

    async fn ensure_b1_tables(pool: &sqlx::PgPool) {
        let _fixture_guard = topems_test_support::fixture_lock().lock().await;
        sqlx::query("CREATE SCHEMA IF NOT EXISTS finance")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            r#"CREATE TABLE IF NOT EXISTS finance.erp_receivables (
                id UUID PRIMARY KEY DEFAULT gen_random_uuid(), tenant_id UUID, customer_id UUID, customer_name TEXT,
                invoice_no TEXT, currency TEXT, amount NUMERIC, received_amount NUMERIC DEFAULT 0,
                status TEXT DEFAULT 'active', settlement_status TEXT NOT NULL DEFAULT 'unpaid',
                deleted_at TIMESTAMPTZ, created_at TIMESTAMPTZ DEFAULT NOW(),
                updated_at TIMESTAMPTZ DEFAULT NOW()
            )"#,
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            r#"CREATE TABLE IF NOT EXISTS finance.erp_customer_prepayments (
                id UUID PRIMARY KEY DEFAULT gen_random_uuid(), tenant_id UUID, customer_id UUID,
                customer_name TEXT, currency TEXT, amount NUMERIC NOT NULL DEFAULT 0,
                balance NUMERIC NOT NULL DEFAULT 0, status TEXT NOT NULL DEFAULT 'open',
                source_collection_id UUID, remark TEXT,
                created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
            )"#,
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            r#"CREATE TABLE IF NOT EXISTS finance.erp_prepayment_applications (
                id UUID PRIMARY KEY DEFAULT gen_random_uuid(), tenant_id UUID,
                prepayment_id UUID, receivable_id UUID,
                amount NUMERIC NOT NULL, currency TEXT,
                applied_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
                created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
            )"#,
        )
        .execute(pool)
        .await
        .unwrap();
    }

    fn test_service(db: Db) -> FinanceService {
        let client = TypedServiceClient::new(WorkflowApi, "http://localhost:0")
            .expect("空壳 workflow 客户端");
        FinanceService::new(db, client)
    }

    async fn seed_receivable(
        db: &Db,
        tenant: Uuid,
        rid: Uuid,
        customer_id: Option<Uuid>,
        customer_name: &str,
        amount: Decimal,
        currency: &str,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query(
            r#"INSERT INTO finance.erp_receivables
               (id, tenant_id, customer_id, customer_name, invoice_no, currency, amount,
                received_amount, status, settlement_status)
               VALUES ($1,$2,$3,$4,$5,$6,$7,0,'active','unpaid')"#,
        )
        .bind(rid)
        .bind(tenant)
        .bind(customer_id)
        .bind(customer_name)
        .bind(format!("INV-{}", &rid.to_string()[..8]))
        .bind(currency)
        .bind(amount)
        .execute(&mut sys)
        .await
        .expect("测试应收插入");
        sys.commit().await.expect("测试应收提交");
    }

    #[allow(clippy::too_many_arguments)]
    async fn seed_prepayment(
        db: &Db,
        tenant: Uuid,
        pid: Uuid,
        customer_id: Option<Uuid>,
        customer_name: &str,
        amount: Decimal,
        currency: &str,
        balance: Decimal,
        status: &str,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query(
            r#"INSERT INTO finance.erp_customer_prepayments
               (id, tenant_id, customer_id, customer_name, currency, amount, balance, status)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8)"#,
        )
        .bind(pid)
        .bind(tenant)
        .bind(customer_id)
        .bind(customer_name)
        .bind(currency)
        .bind(amount)
        .bind(balance)
        .bind(status)
        .execute(&mut sys)
        .await
        .expect("测试预收插入");
        sys.commit().await.expect("测试预收提交");
    }

    /// T6：分次冲抵累计应收、扣减预收余额；余额不足拒绝；冲抵至 0 置 settled。
    #[tokio::test]
    async fn apply_prepayment_accumulates_then_settles() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let pid = Uuid::new_v4();
        let r1 = Uuid::new_v4();
        let r2 = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_prepayment(
            &db,
            tenant,
            pid,
            Some(customer),
            "测试客户",
            Decimal::new(100, 0),
            "CNY",
            Decimal::new(100, 0),
            "open",
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            r1,
            Some(customer),
            "测试客户",
            Decimal::new(80, 0),
            "CNY",
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            r2,
            Some(customer),
            "测试客户",
            Decimal::new(20, 0),
            "CNY",
        )
        .await;
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let (out1, out2, over_err, out3) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out1 = svc
                .apply_prepayment(tenant, pid, r1, Decimal::new(30, 0), &mut txn)
                .await
                .expect("首笔冲抵应成功");
            let out2 = svc
                .apply_prepayment(tenant, pid, r1, Decimal::new(50, 0), &mut txn)
                .await
                .expect("第二笔冲抵应成功");
            let over_err = svc
                .apply_prepayment(tenant, pid, r2, Decimal::new(30, 0), &mut txn)
                .await
                .expect_err("余额不足必须被拒绝");
            let out3 = svc
                .apply_prepayment(tenant, pid, r2, Decimal::new(20, 0), &mut txn)
                .await
                .expect("结清冲抵应成功");
            // F-P2 明细追溯：成功 3 笔（r1 30 + r1 50 + r2 20），被拒的超额笔不写明细
            let app_count = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM finance.erp_prepayment_applications WHERE tenant_id = $1",
                )
                .bind(tenant)
                .fetch_one(&mut scope)
                .await
                .expect("明细计数查询")
            };
            let app_sum = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                sqlx::query_scalar::<_, Decimal>(
                    "SELECT COALESCE(SUM(amount), 0) FROM finance.erp_prepayment_applications WHERE tenant_id = $1",
                )
                .bind(tenant)
                .fetch_one(&mut scope)
                .await
                .expect("明细汇总查询")
            };
            assert_eq!(app_count, 3, "冲抵明细应为 3 笔");
            assert_eq!(app_sum, Decimal::new(100, 0), "明细汇总应等于成功冲抵合计 100");
            txn.rollback().await.unwrap();
            (out1, out2, over_err, out3)
        })
        .await;

        assert_eq!(out1["balance"].as_str().unwrap(), "70");
        assert_eq!(
            out1["receivable"]["received_amount"].as_str().unwrap(),
            "30"
        );
        assert_eq!(out2["balance"].as_str().unwrap(), "20");
        assert_eq!(
            out2["receivable"]["received_amount"].as_str().unwrap(),
            "80"
        );
        assert_eq!(
            out2["receivable"]["settlement_status"].as_str().unwrap(),
            "paid"
        );
        assert!(
            over_err.to_string().contains("超出预收余额"),
            "错误应指明余额不足：{}",
            over_err
        );
        assert_eq!(out3["balance"].as_str().unwrap(), "0");
        assert_eq!(out3["status"].as_str().unwrap(), "settled");
    }

    /// T7：预收已 settled 后重复冲抵幂等返回，不二次累计应收。
    #[tokio::test]
    async fn settled_prepayment_reapply_idempotent() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let pid = Uuid::new_v4();
        let r1 = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_prepayment(
            &db,
            tenant,
            pid,
            Some(customer),
            "测试客户",
            Decimal::new(20, 0),
            "CNY",
            Decimal::ZERO,
            "settled",
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            r1,
            Some(customer),
            "测试客户",
            Decimal::new(20, 0),
            "CNY",
        )
        .await;
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .apply_prepayment(tenant, pid, r1, Decimal::new(20, 0), &mut txn)
                .await
                .expect("已结清预收应幂等返回");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(out["status"].as_str().unwrap(), "settled");
        assert!(
            out["message"].as_str().unwrap().contains("已结清"),
            "幂等提示：{}",
            out["message"]
        );
    }

    /// C1：预收余额并发冲抵竞态压测。
    ///
    /// 多事务并发竞争同一预收 / 应收：FOR UPDATE 行锁串行化，叠加
    /// `balance = 快照` / 应收 `received_amount` 快照条件兜底。断言终态不变量——
    /// 无超收、无双算、无负余额、无状态错乱；超额或快照冲突的事务必须失败回滚。
    #[tokio::test]
    async fn concurrent_apply_no_overdraw_no_double_count() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let pid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_prepayment(
            &db,
            tenant,
            pid,
            Some(customer),
            "并发客户",
            Decimal::new(100, 0),
            "CNY",
            Decimal::new(100, 0),
            "open",
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            rid,
            Some(customer),
            "并发客户",
            Decimal::new(100, 0),
            "CNY",
        )
        .await;

        // 5 并发各冲抵 30（合计 150 > 预收/应收 100）；超额与快照冲突事务必须失败回滚。
        const N: usize = 5;
        let amount = Decimal::new(30, 0);
        let mut handles = Vec::with_capacity(N);
        for _ in 0..N {
            let svc = test_service(db.clone());
            let p = pool.clone();
            handles.push(tokio::spawn(async move {
                let ctx = RlsRequestTenant {
                    tenant,
                    system: false,
                };
                scope_request_tenant(ctx, async {
                    let mut txn = p.begin().await.map_err(|e| e.to_string())?;
                    match svc
                        .apply_prepayment(tenant, pid, rid, amount, &mut txn)
                        .await
                    {
                        // scope_with 为借用事务，其 commit 是空操作；外层事务由调用方提交。
                        Ok(v) => {
                            txn.commit().await.map_err(|e| e.to_string())?;
                            Ok(v)
                        }
                        Err(e) => {
                            let _ = txn.rollback().await;
                            Err(e.to_string())
                        }
                    }
                })
                .await
            }));
        }

        let mut success = 0_usize;
        let mut failures = 0_usize;
        for handle in handles {
            match handle.await.expect("并发任务不得 panic") {
                Ok(_) => success += 1,
                Err(_) => failures += 1,
            }
        }
        assert_eq!(success + failures, N, "5 个任务都应收尾");
        assert!(failures > 0, "超额竞争下应至少有一笔被拒绝回滚");

        // 终态不变量（系统通道只读核查）
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        let (balance, status): (Decimal, String) = sqlx::query_as(
            "SELECT balance, status FROM finance.erp_customer_prepayments WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant)
        .bind(pid)
        .fetch_one(&mut sys)
        .await
        .expect("预收终态查询");
        let received: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(received_amount, 0) FROM finance.erp_receivables WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant)
        .bind(rid)
        .fetch_one(&mut sys)
        .await
        .expect("应收终态查询");
        let applied_sum: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(SUM(amount), 0) FROM finance.erp_prepayment_applications WHERE tenant_id = $1 AND prepayment_id = $2",
        )
        .bind(tenant)
        .bind(pid)
        .fetch_one(&mut sys)
        .await
        .expect("冲抵明细汇总");
        sys.rollback().await.expect("系统查询回滚");

        let principal = Decimal::new(100, 0);
        assert!(balance >= Decimal::ZERO, "预收余额不得为负: {balance}");
        assert!(
            received >= Decimal::ZERO && received <= principal,
            "应收累计不得超收: {received}"
        );
        assert_eq!(
            applied_sum,
            principal - balance,
            "明细汇总必须等于已冲抵额（无双算）"
        );
        assert_eq!(received, applied_sum, "应收累计必须与冲抵明细一致");
        if balance == Decimal::ZERO {
            assert_eq!(status, "settled", "余额结清应置 settled");
        } else {
            assert_eq!(status, "open", "余额未清仍为 open");
        }

        // 清理本租户并发测试数据
        let mut cleanup = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.erp_prepayment_applications WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理冲抵明细");
        sqlx::query("DELETE FROM finance.erp_customer_prepayments WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理预收");
        sqlx::query("DELETE FROM finance.erp_receivables WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理应收");
        cleanup.commit().await.expect("清理提交");
    }

    fn dec(v: &Value) -> Decimal {
        v.as_str()
            .and_then(|s| s.parse().ok())
            .unwrap_or(Decimal::ZERO)
    }

    /// 种子测试租户 + 唯一公司主体（凭证表 tenant_id 有 FK 指向 core_tenants）。
    async fn seed_tenant_row(db: &Db, tenant: Uuid) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query("INSERT INTO public.core_tenants (id, name, code) VALUES ($1, $2, $3)")
            .bind(tenant)
            .bind("L2 Reconcile E2E")
            .bind(format!("l2-{}", &tenant.to_string()[..8]))
            .execute(&mut sys)
            .await
            .expect("创建测试租户失败");
        sqlx::query(
            "INSERT INTO hrm.companies (tenant_id, name, code, status) VALUES ($1, 'L2 测试公司', 'DEFAULT', 'active')",
        )
        .bind(tenant)
        .execute(&mut sys)
        .await
        .expect("创建测试公司失败");
        sys.commit().await.expect("租户种子提交");
    }

    /// 种子一条 2203 已过账台账行（ledger，credit−debit 为负债方向贷方余额）。
    async fn seed_ledger_posting(
        db: &Db,
        tenant: Uuid,
        company: Uuid,
        debit: Decimal,
        credit: Decimal,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query(
            r#"INSERT INTO finance.core_finance_ledger
               (tenant_id, company_id, account_id, account_code, account_name, voucher_id,
                voucher_no, voucher_date, period, debit, credit, balance)
               VALUES ($1,$2,gen_random_uuid(),'2203','预收账款',gen_random_uuid(),'REC-FIX',
                       NOW(),'202612',COALESCE($3,0),COALESCE($4,0),COALESCE($4,0)-COALESCE($3,0))"#,
        )
        .bind(tenant)
        .bind(company)
        .bind(debit)
        .bind(credit)
        .execute(&mut sys)
        .await
        .expect("种子 2203 已过账台账行");
        sys.commit().await.expect("台账种子提交");
    }

    /// 种子一张 draft 草稿凭证 + 一行 2203 分录（贷 − 借为草稿在途净额）。
    async fn seed_draft_voucher(
        db: &Db,
        tenant: Uuid,
        company: Uuid,
        debit: Decimal,
        credit: Decimal,
    ) -> Uuid {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        let vid = Uuid::new_v4();
        sqlx::query(
            r#"INSERT INTO finance.core_finance_vouchers
               (id, tenant_id, company_id, voucher_no, voucher_date, period, voucher_type,
                total_debit, total_credit, status, created_by, source_module, source_id)
               VALUES ($1,$2,$3,'DRAFT-FIX',NOW(),'202612','general',$4,$5,'draft','system','reconcile_fixture',$6)"#,
        )
        .bind(vid)
        .bind(tenant)
        .bind(company)
        .bind(debit)
        .bind(credit)
        .bind(vid.to_string())
        .execute(&mut sys)
        .await
        .expect("种子草稿凭证头");
        sqlx::query(
            r#"INSERT INTO finance.core_finance_voucher_lines
               (voucher_id, tenant_id, company_id, line_no, account_id, account_code,
                account_name, debit, credit)
               VALUES ($1,$2,$3,1,gen_random_uuid(),'2203','预收账款',$4,$5)"#,
        )
        .bind(vid)
        .bind(tenant)
        .bind(company)
        .bind(debit)
        .bind(credit)
        .execute(&mut sys)
        .await
        .expect("种子草稿凭证分录");
        sys.commit().await.expect("草稿种子提交");
        vid
    }

    async fn cleanup_reconcile(db: &Db, tenant: Uuid) {
        let mut cleanup = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.core_finance_voucher_lines WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理凭证分录");
        sqlx::query("DELETE FROM finance.core_finance_vouchers WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理凭证头");
        sqlx::query("DELETE FROM finance.core_finance_ledger WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理台账过账行");
        sqlx::query("DELETE FROM finance.erp_prepayment_applications WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理冲抵明细");
        sqlx::query("DELETE FROM finance.erp_customer_prepayments WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理预收");
        sqlx::query("DELETE FROM finance.erp_receivables WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理应收");
        sqlx::query("DELETE FROM hrm.companies WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理公司主体");
        sqlx::query("DELETE FROM public.core_tenants WHERE id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理租户");
        cleanup.commit().await.expect("清理提交");
    }

    /// L2 对账：台账余额 = 2203 已过账贷方余额（无草稿），判 matched；客户下钻两行。
    #[tokio::test]
    async fn reconcile_matched_open_balance_equals_posted() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let company = Uuid::new_v4();
        let ca = Uuid::new_v4();
        let cb = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_tenant_row(&db, tenant).await;
        seed_prepayment(
            &db,
            tenant,
            Uuid::new_v4(),
            Some(ca),
            "客户甲",
            Decimal::new(100, 0),
            "CNY",
            Decimal::new(60, 0),
            "open",
        )
        .await;
        seed_prepayment(
            &db,
            tenant,
            Uuid::new_v4(),
            Some(cb),
            "客户乙",
            Decimal::new(100, 0),
            "CNY",
            Decimal::new(40, 0),
            "open",
        )
        .await;
        seed_ledger_posting(&db, tenant, company, Decimal::ZERO, Decimal::new(100, 0)).await;

        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let v = svc
                .reconcile_prepayments(tenant, &mut txn)
                .await
                .expect("对账查询");
            txn.rollback().await.unwrap();
            v
        })
        .await;

        assert_eq!(dec(&out["ledger"]["open_principal"]), Decimal::new(200, 0));
        assert_eq!(dec(&out["ledger"]["open_balance"]), Decimal::new(100, 0));
        assert_eq!(out["ledger"]["open_count"].as_i64().unwrap(), 2);
        assert_eq!(
            dec(&out["voucher"]["posted_credit_balance"]),
            Decimal::new(100, 0)
        );
        assert_eq!(dec(&out["voucher"]["draft_in_transit_net"]), Decimal::ZERO);
        assert_eq!(
            dec(&out["voucher"]["reference_credit_balance"]),
            Decimal::new(100, 0)
        );
        assert_eq!(dec(&out["diff"]["balance_diff"]), Decimal::ZERO);
        assert_eq!(out["diff"]["status"].as_str().unwrap(), "matched");

        let customers = out["customers"].as_array().expect("客户下钻数组");
        assert_eq!(customers.len(), 2, "两个客户应各出一行下钻");
        assert_eq!(
            dec(&customers[0]["balance"]),
            Decimal::new(60, 0),
            "按余额降序首行为客户甲"
        );

        cleanup_reconcile(&db, tenant).await;
    }

    /// L2 对账：存在草稿未过账导致差异，判 draft_unposted（参考合计 = 已过账 + 草稿在途）。
    #[tokio::test]
    async fn reconcile_draft_unposted_gap_flagged() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let company = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_tenant_row(&db, tenant).await;
        seed_prepayment(
            &db,
            tenant,
            Uuid::new_v4(),
            Some(Uuid::new_v4()),
            "草稿客户",
            Decimal::new(100, 0),
            "CNY",
            Decimal::new(100, 0),
            "open",
        )
        .await;
        // 已过账 0；草稿凭证 2203 贷方 40（在途）
        seed_draft_voucher(&db, tenant, company, Decimal::ZERO, Decimal::new(40, 0)).await;

        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let v = svc
                .reconcile_prepayments(tenant, &mut txn)
                .await
                .expect("对账查询");
            txn.rollback().await.unwrap();
            v
        })
        .await;

        assert_eq!(dec(&out["ledger"]["open_balance"]), Decimal::new(100, 0));
        assert_eq!(dec(&out["voucher"]["posted_credit_balance"]), Decimal::ZERO);
        assert_eq!(
            dec(&out["voucher"]["draft_in_transit_net"]),
            Decimal::new(40, 0)
        );
        assert_eq!(
            dec(&out["voucher"]["reference_credit_balance"]),
            Decimal::new(40, 0)
        );
        // 参考合计 40 − 台账余额 100 = −60，草稿在途非 0 → draft_unposted
        assert_eq!(dec(&out["diff"]["balance_diff"]), Decimal::new(-60, 0));
        assert_eq!(out["diff"]["status"].as_str().unwrap(), "draft_unposted");

        cleanup_reconcile(&db, tenant).await;
    }

    /// L2 对账：剔除草稿在途后台账与科目仍差，且无草稿，判 legacy_gap。
    #[tokio::test]
    async fn reconcile_legacy_gap_flagged_without_draft() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let company = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_tenant_row(&db, tenant).await;
        seed_prepayment(
            &db,
            tenant,
            Uuid::new_v4(),
            Some(Uuid::new_v4()),
            "历史客户",
            Decimal::new(100, 0),
            "CNY",
            Decimal::new(100, 0),
            "open",
        )
        .await;
        seed_ledger_posting(&db, tenant, company, Decimal::ZERO, Decimal::new(20, 0)).await;

        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let v = svc
                .reconcile_prepayments(tenant, &mut txn)
                .await
                .expect("对账查询");
            txn.rollback().await.unwrap();
            v
        })
        .await;

        assert_eq!(dec(&out["ledger"]["open_balance"]), Decimal::new(100, 0));
        assert_eq!(
            dec(&out["voucher"]["posted_credit_balance"]),
            Decimal::new(20, 0)
        );
        assert_eq!(dec(&out["voucher"]["draft_in_transit_net"]), Decimal::ZERO);
        assert_eq!(
            dec(&out["voucher"]["reference_credit_balance"]),
            Decimal::new(20, 0)
        );
        // 参考合计 20 − 台账余额 100 = −80，无草稿 → legacy_gap
        assert_eq!(dec(&out["diff"]["balance_diff"]), Decimal::new(-80, 0));
        assert_eq!(out["diff"]["status"].as_str().unwrap(), "legacy_gap");

        cleanup_reconcile(&db, tenant).await;
    }

    /// create：预收登记落库 open，本金=余额=录入金额，客户名/币种回写。
    #[tokio::test]
    async fn create_prepayment_persists_open_with_balance() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_prepayment(
                    tenant,
                    json!({"customer_name": "预收客户", "customer_id": customer.to_string(), "currency": "CNY", "amount": 80}),
                    &mut txn,
                )
                .await
                .expect("预收登记应成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        let new_id = Uuid::parse_str(out["id"].as_str().unwrap()).expect("预收 id 解析");
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (name, amount, balance, status): (String, Decimal, Decimal, String) = sqlx::query_as(
            "SELECT customer_name, amount, balance, COALESCE(status,'open')
             FROM finance.erp_customer_prepayments WHERE id = $1",
        )
        .bind(new_id)
        .fetch_one(&mut sys)
        .await
        .expect("预收落库核查");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(name, "预收客户");
        assert_eq!(amount, Decimal::new(80, 0));
        assert_eq!(balance, Decimal::new(80, 0), "新建预收余额应=本金 80");
        assert_eq!(status, "open", "新建预收应为 open");
        cleanup_reconcile(&db, tenant).await;
    }

    /// create：预收金额 ≤ 0 拒绝，不落预收台账。
    #[tokio::test]
    async fn create_prepayment_nonpositive_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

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
                .create_prepayment(
                    tenant,
                    json!({"customer_name": "零额客户", "amount": 0}),
                    &mut txn,
                )
                .await
                .expect_err("零额预收必须拒绝");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("大于 0"),
            "错误应指明金额必须大于 0: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.erp_customer_prepayments WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("预收计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(count, 0, "拒绝后不得落预收台账");
        cleanup_reconcile(&db, tenant).await;
    }
}
