use rust_decimal::Decimal;
use serde_json::{json, Value};
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

/// 从 JSON 数值解析为 Decimal（仅入参解析，落库保持 Decimal 精度）
fn decimal_from_value(v: Option<&Value>) -> Option<Decimal> {
    v.and_then(|v| v.as_f64())
        .and_then(Decimal::from_f64_retain)
}

/// 由应收总额与已收金额派生收款进度态（不落库冗余，服务层计算）。
/// `received <= 0` → `unpaid`；`received >= amount` → `paid`；其余 → `partial`。
fn derive_settlement(amount: Decimal, received: Decimal) -> &'static str {
    if received <= Decimal::ZERO {
        "unpaid"
    } else if received >= amount {
        "paid"
    } else {
        "partial"
    }
}

/// 币种归一：空值按 `CNY`，去空白并大写，供收款 ↔ 应收一致比对。
fn currency_normalized(c: Option<&str>) -> String {
    c.map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("CNY")
        .to_uppercase()
}

use super::erp_ar_ap_status::ErpLedgerStatus;
use super::FinanceService;
use topems_shared_core::error::TopemsError;
use topems_shared_db::scope::ScopedTxn;

impl FinanceService {
    pub async fn list_receivables(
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
            "SELECT id, tenant_id, receivable_no, customer_id, customer_name, invoice_no, invoice_date, due_date, amount, currency, received_amount, status, settlement_status, description, created_by, created_at, updated_at FROM finance.erp_receivables WHERE deleted_at IS NULL AND (tenant_id = $1::uuid)".to_string();
        let mut count_sql =
            "SELECT COUNT(*) FROM finance.erp_receivables WHERE deleted_at IS NULL AND (tenant_id = $1::uuid)"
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
            tracing::warn!(error = %e, "应收单总数统计失败，分页总数按 0 展示");
            0
        });

        let items: Vec<Value> = rows
            .iter()
            .map(|row| {
                let id: Uuid = sqlx::Row::get(row, "id");
                let customer_id: Option<Uuid> =
                    sqlx::Row::try_get(row, "customer_id").ok().flatten();
                let customer_name: Option<String> = sqlx::Row::try_get(row, "customer_name").ok();
                let amount: Option<Decimal> = sqlx::Row::try_get(row, "amount").ok();
                let status: Option<String> = sqlx::Row::try_get(row, "status").ok();
                let created_at: Option<chrono::DateTime<chrono::Utc>> =
                    sqlx::Row::try_get(row, "created_at").ok();
                let receivable_no: Option<String> = sqlx::Row::try_get(row, "receivable_no").ok();
                let invoice_no: Option<String> = sqlx::Row::try_get(row, "invoice_no").ok();
                let currency: Option<String> = sqlx::Row::try_get(row, "currency").ok();
                let due_date: Option<chrono::DateTime<chrono::Utc>> =
                    sqlx::Row::try_get(row, "due_date").ok();
                let received_amount: Decimal =
                    sqlx::Row::try_get(row, "received_amount").unwrap_or(Decimal::ZERO);
                let settlement_status: Option<String> =
                    sqlx::Row::try_get(row, "settlement_status").ok();
                let amt = amount.unwrap_or(Decimal::ZERO);
                let balance = amt - received_amount;
                json!({
                    "id": id.to_string(),
                    "receivable_no": receivable_no,
                    "customer_id": customer_id.map(|v| v.to_string()),
                    "customer_name": customer_name,
                    "invoice_no": invoice_no,
                    "amount": amount,
                    "currency": currency,
                    "received_amount": received_amount,
                    "balance": balance,
                    "status": status,
                    "settlement_status": settlement_status,
                    "due_date": due_date.map(|d| d.to_rfc3339()),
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

    pub async fn get_receivable(
        &self,
        tenant_id: Uuid,
        receivable_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let row = sqlx::query(
            only_own_schema_query!("finance", "SELECT id, tenant_id, receivable_no, customer_id, customer_name, invoice_no, invoice_date, due_date, amount, currency, received_amount, status, settlement_status, description, created_by, created_at, updated_at FROM finance.erp_receivables WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND id = $2"),
        )
        .bind(tenant_id)
        .bind(receivable_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("应收账款不存在".to_string()))?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let customer_name: Option<String> = sqlx::Row::try_get(&row, "customer_name").ok();
        let amount: Option<Decimal> = sqlx::Row::try_get(&row, "amount").ok();
        let status: Option<String> = sqlx::Row::try_get(&row, "status").ok();
        let receivable_no: Option<String> = sqlx::Row::try_get(&row, "receivable_no").ok();
        let customer_id: Option<Uuid> = sqlx::Row::try_get(&row, "customer_id").ok().flatten();
        let invoice_no: Option<String> = sqlx::Row::try_get(&row, "invoice_no").ok();
        let currency: Option<String> = sqlx::Row::try_get(&row, "currency").ok();
        let due_date: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::Row::try_get(&row, "due_date").ok();
        let received_amount: Decimal =
            sqlx::Row::try_get(&row, "received_amount").unwrap_or(Decimal::ZERO);
        let settlement_status: Option<String> = sqlx::Row::try_get(&row, "settlement_status").ok();
        let balance = amount.unwrap_or(Decimal::ZERO) - received_amount;

        Ok(json!({
            "id": id.to_string(),
            "receivable_no": receivable_no,
            "customer_id": customer_id.map(|v| v.to_string()),
            "customer_name": customer_name,
            "invoice_no": invoice_no,
            "amount": amount,
            "currency": currency,
            "received_amount": received_amount,
            "balance": balance,
            "status": status,
            "settlement_status": settlement_status,
            "due_date": due_date.map(|d| d.to_rfc3339()),
        }))
    }

    pub async fn create_receivable(
        &self,
        tenant_id: Uuid,
        req: Value,
        created_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let created_by = Uuid::parse_str(created_by)
            .map_err(|_| TopemsError::ValidationFailed("无效的操作人ID".to_string()))?;
        let customer_name = req
            .get("customer_name")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let amount = decimal_from_value(req.get("amount")).unwrap_or(Decimal::ZERO);

        let mut scope = self.write_scope(txn).await?;

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "INSERT INTO finance.erp_receivables (tenant_id, customer_name, amount, status, created_by)
             VALUES ($1, $2, $3, 'active', $4)
             RETURNING id, customer_name, amount, status, created_at"
        ))
        .bind(tenant_id)
        .bind(customer_name)
        .bind(amount)
        .bind(created_by)
        .fetch_one(&mut scope)
        .await?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let customer_name: String = sqlx::Row::get(&row, "customer_name");
        let amount: Decimal = sqlx::Row::get(&row, "amount");
        let status: String = sqlx::Row::get(&row, "status");

        scope.commit().await?;

        Ok(json!({
            "id": id.to_string(),
            "customer_name": customer_name,
            "amount": amount,
            "status": status,
        }))
    }

    pub async fn update_receivable(
        &self,
        tenant_id: Uuid,
        receivable_id: Uuid,
        req: Value,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let customer_name = req.get("customer_name").and_then(|v| v.as_str());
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
            "SELECT status FROM finance.erp_receivables \
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(tenant_id)
        .bind(receivable_id)
        .fetch_optional(&mut scope)
        .await?;
        let current_raw =
            current_raw.ok_or_else(|| TopemsError::NotFound("应收账款不存在".to_string()))?;
        let current = ErpLedgerStatus::from_db_str(&current_raw).ok_or_else(|| {
            TopemsError::ValidationFailed("应收账款状态不在规范集合内".to_string())
        })?;
        if current == ErpLedgerStatus::Archived {
            return Err(TopemsError::ValidationFailed(
                "已归档应收账款不可编辑".to_string(),
            ));
        }
        if let Some(target) = status {
            if !current.can_transition_to(target) {
                return Err(TopemsError::ValidationFailed(
                    "应收账款状态流转不合法".to_string(),
                ));
            }
        }

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_receivables
             SET customer_name = COALESCE($1, customer_name),
                 amount = COALESCE($2, amount),
                 status = COALESCE($3, status),
                 updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $4 AND id = $5 AND status = $6 AND deleted_at IS NULL
             RETURNING id, customer_name, amount, status, updated_at"
        ))
        .bind(customer_name)
        .bind(amount)
        .bind(status.map(ErpLedgerStatus::as_str))
        .bind(tenant_id)
        .bind(receivable_id)
        .bind(current.as_str())
        .fetch_optional(&mut scope)
        .await?;
        let row = row.ok_or_else(|| {
            TopemsError::ValidationFailed("应收账款状态已变化，请刷新后重试".to_string())
        })?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let customer_name: String = sqlx::Row::get(&row, "customer_name");
        let amount: Decimal = sqlx::Row::get(&row, "amount");
        let status: String = sqlx::Row::get(&row, "status");

        scope.commit().await?;

        Ok(json!({
            "id": id.to_string(),
            "customer_name": customer_name,
            "amount": amount,
            "status": status,
        }))
    }

    pub async fn delete_receivable(
        &self,
        tenant_id: Uuid,
        receivable_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(), TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let current_raw: Option<String> = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            "SELECT status FROM finance.erp_receivables \
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(tenant_id)
        .bind(receivable_id)
        .fetch_optional(&mut scope)
        .await?;
        let current_raw =
            current_raw.ok_or_else(|| TopemsError::NotFound("应收账款不存在".to_string()))?;
        let current = ErpLedgerStatus::from_db_str(&current_raw).ok_or_else(|| {
            TopemsError::ValidationFailed("应收账款状态不在规范集合内".to_string())
        })?;
        if !current.can_delete() {
            return Err(TopemsError::ValidationFailed(
                "启用中的应收账款不可删除，请先停用或归档".to_string(),
            ));
        }

        let result = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_receivables SET deleted_at = NOW() \
             WHERE tenant_id = $1 AND id = $2 AND status = $3 AND deleted_at IS NULL"
        ))
        .bind(tenant_id)
        .bind(receivable_id)
        .bind(current.as_str())
        .execute(&mut scope)
        .await?;

        if result.rows_affected() == 0 {
            return Err(TopemsError::ValidationFailed(
                "应收账款状态已变化，请刷新后重试".to_string(),
            ));
        }

        scope.commit().await?;

        Ok(())
    }

    pub async fn get_receivable_aging(
        &self,
        tenant_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let rows = sqlx::query(
            only_own_schema_query!("finance", "SELECT
                '0-30天' as bucket,
                COALESCE(SUM(CASE WHEN due_date >= CURRENT_DATE - INTERVAL '30 days' AND settlement_status IN ('unpaid', 'partial') THEN amount ELSE 0 END), 0) as amount,
                COUNT(*) FILTER (WHERE due_date >= CURRENT_DATE - INTERVAL '30 days' AND settlement_status IN ('unpaid', 'partial')) as cnt
             FROM finance.erp_receivables WHERE deleted_at IS NULL AND (tenant_id = $1::uuid)
             UNION ALL
             SELECT '31-60天',
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '30 days' AND due_date >= CURRENT_DATE - INTERVAL '60 days' AND settlement_status IN ('unpaid', 'partial') THEN amount ELSE 0 END), 0),
                COUNT(*) FILTER (WHERE due_date < CURRENT_DATE - INTERVAL '30 days' AND due_date >= CURRENT_DATE - INTERVAL '60 days' AND settlement_status IN ('unpaid', 'partial'))
             FROM finance.erp_receivables WHERE deleted_at IS NULL AND (tenant_id = $1::uuid)
             UNION ALL
             SELECT '61-90天',
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '60 days' AND due_date >= CURRENT_DATE - INTERVAL '90 days' AND settlement_status IN ('unpaid', 'partial') THEN amount ELSE 0 END), 0),
                COUNT(*) FILTER (WHERE due_date < CURRENT_DATE - INTERVAL '60 days' AND due_date >= CURRENT_DATE - INTERVAL '90 days' AND settlement_status IN ('unpaid', 'partial'))
             FROM finance.erp_receivables WHERE deleted_at IS NULL AND (tenant_id = $1::uuid)
             UNION ALL
             SELECT '90天以上',
                COALESCE(SUM(CASE WHEN due_date < CURRENT_DATE - INTERVAL '90 days' AND settlement_status IN ('unpaid', 'partial') THEN amount ELSE 0 END), 0),
                COUNT(*) FILTER (WHERE due_date < CURRENT_DATE - INTERVAL '90 days' AND settlement_status IN ('unpaid', 'partial'))
             FROM finance.erp_receivables WHERE deleted_at IS NULL AND (tenant_id = $1::uuid)"),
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

    pub async fn batch_create_receivables(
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
            match self
                .create_receivable(tenant_id, item, created_by, txn)
                .await
            {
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

    /// P1 核销回写：把一笔收款累计到指定应收台账，重算收款进度态。
    ///
    /// 在调用方（收款核销）的同一事务 / 作用域内执行；不自行提交。口径见方案
    /// §2.2 / §2.3 / §五：币种一致才核销；超应收余额拒绝（不造负应收）；进度态派生
    /// `unpaid/partial/paid`，`paid → written_off` 闭环动作不在此触发；条件更新带
    /// 已收金额快照，防并发重复累计。
    pub(crate) async fn apply_collection_to_receivable(
        &self,
        tenant_id: Uuid,
        receivable_id: Uuid,
        amount: Decimal,
        collection_currency: Option<&str>,
        collection_customer_id: Option<Uuid>,
        collection_customer_name: Option<&str>,
        scope: &mut ScopedTxn<'_>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;

        if amount <= Decimal::ZERO {
            return Err(TopemsError::ValidationFailed(
                "核销金额必须大于 0".to_string(),
            ));
        }

        // 锁读应收行：同事务内防并发改动这笔应收
        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, amount, currency, COALESCE(received_amount, 0) AS received_amount,
                    status, settlement_status, customer_id, customer_name
             FROM finance.erp_receivables
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(receivable_id)
        .fetch_optional(&mut *scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("应收账款不存在".to_string()))?;

        let status: String = sqlx::Row::get(&row, "status");
        if status == ErpLedgerStatus::Archived.as_str() {
            return Err(TopemsError::ValidationFailed(
                "已归档应收账款不可核销".to_string(),
            ));
        }

        let existing_settlement: Option<String> =
            sqlx::Row::try_get(&row, "settlement_status").ok();
        if existing_settlement.as_deref() == Some("written_off") {
            // 已闭环：幂等返回当前应收，不二次累计
            let archived_amount: Decimal =
                sqlx::Row::try_get(&row, "amount").unwrap_or(Decimal::ZERO);
            let archived_received: Decimal = sqlx::Row::get(&row, "received_amount");
            return Ok(json!({
                "id": receivable_id.to_string(),
                "received_amount": archived_received,
                "settlement_status": "written_off",
                "balance": archived_amount - archived_received,
            }));
        }

        // 同客户强校（决策 7）：id 优先、名称兜底；跨客户 / 依据不对称拒绝。
        let rec_customer_id: Option<Uuid> = sqlx::Row::try_get(&row, "customer_id").ok().flatten();
        let rec_customer_name: Option<String> = sqlx::Row::try_get(&row, "customer_name").ok();
        super::assert_same_customer(
            collection_customer_id,
            collection_customer_name,
            rec_customer_id,
            rec_customer_name.as_deref(),
        )?;

        let receivable_amount: Decimal =
            sqlx::Row::try_get(&row, "amount").unwrap_or(Decimal::ZERO);
        let received_before: Decimal = sqlx::Row::get(&row, "received_amount");
        let receivable_currency: Option<String> = sqlx::Row::try_get(&row, "currency").ok();

        // 币种一致校验（空值按 CNY 归一，大小写不敏感）
        if currency_normalized(receivable_currency.as_deref())
            != currency_normalized(collection_currency)
        {
            return Err(TopemsError::ValidationFailed(
                "收款与应收币种不一致，请换汇或另立台账后再核销".to_string(),
            ));
        }

        let balance = receivable_amount - received_before;
        if amount > balance {
            return Err(TopemsError::ValidationFailed(format!(
                "核销金额超出应收余额 ¥{}，超出部分需转预收或退款，不能累计到当前应收",
                balance
            )));
        }

        let new_received = received_before + amount;
        let new_settlement = derive_settlement(receivable_amount, new_received);

        // 条件更新：带已收金额快照，并发改了这笔即冲突回滚
        let updated = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_receivables
             SET received_amount = $3, settlement_status = $4, updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $1 AND id = $2 AND COALESCE(received_amount, 0) = $5 AND deleted_at IS NULL
             RETURNING id, amount, received_amount, settlement_status"
        ))
        .bind(tenant_id)
        .bind(receivable_id)
        .bind(new_received)
        .bind(new_settlement)
        .bind(received_before)
        .fetch_optional(&mut *scope)
        .await?
        .ok_or_else(|| TopemsError::ValidationFailed("应收账款已变化，请刷新后重试".to_string()))?;

        let final_amount: Decimal = sqlx::Row::get(&updated, "amount");
        let final_received: Decimal = sqlx::Row::get(&updated, "received_amount");
        let final_settlement: String = sqlx::Row::get(&updated, "settlement_status");

        Ok(json!({
            "id": receivable_id.to_string(),
            "received_amount": final_received,
            "settlement_status": final_settlement,
            "balance": final_amount - final_received,
        }))
    }

    /// P2：发票开具同事务生成应收台账（按 `invoice_no` 幂等，重复开具不重复建账）。
    ///
    /// 金额取发票含税合计；币种缺省 CNY；新建应收 `received_amount=0`、进度态 `unpaid`、
    /// 台账态 `active`。同事务内执行，不自行另开事务；调用方（发票开具）持有事务。
    #[allow(clippy::too_many_arguments)]
    pub async fn ensure_receivable_from_invoice(
        &self,
        tenant_id: Uuid,
        invoice_no: &str,
        customer_id: Option<Uuid>,
        customer_name: &str,
        invoice_date: Option<chrono::DateTime<chrono::Utc>>,
        due_date: Option<chrono::DateTime<chrono::Utc>>,
        amount: Decimal,
        currency: &str,
        created_by: &str,
        scope: &mut ScopedTxn<'_>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let created_by = Uuid::parse_str(created_by)
            .map_err(|_| TopemsError::ValidationFailed("无效的操作人ID".to_string()))?;

        // 幂等：同票号已有有效应收则直接返回既有台账，不重复建账。
        if let Some(existing) = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, receivable_no, amount, received_amount, settlement_status
             FROM finance.erp_receivables
             WHERE tenant_id = $1 AND invoice_no = $2 AND deleted_at IS NULL
             LIMIT 1"
        ))
        .bind(tenant_id)
        .bind(invoice_no)
        .fetch_optional(&mut *scope)
        .await?
        {
            let id: Uuid = sqlx::Row::get(&existing, "id");
            let no: Option<String> = sqlx::Row::try_get(&existing, "receivable_no").ok();
            let amt: Decimal = sqlx::Row::try_get(&existing, "amount").unwrap_or(Decimal::ZERO);
            let recv: Decimal = sqlx::Row::get(&existing, "received_amount");
            let st: String = sqlx::Row::get(&existing, "settlement_status");
            return Ok(json!({
                "id": id.to_string(),
                "receivable_no": no,
                "amount": amt,
                "received_amount": recv,
                "settlement_status": st,
                "created": false,
            }));
        }

        if amount <= Decimal::ZERO {
            return Err(TopemsError::ValidationFailed(
                "应收金额必须大于 0".to_string(),
            ));
        }

        let month_tag = chrono::Utc::now().format("%Y%m").to_string();
        let seq: i64 = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "finance",
            "SELECT COUNT(*) FROM finance.erp_receivables
             WHERE tenant_id = $1 AND receivable_no LIKE $2"
        ))
        .bind(tenant_id)
        .bind(format!("AR{month_tag}%"))
        .fetch_one(&mut *scope)
        .await?;
        let receivable_no = format!("AR{month_tag}{:04}", seq + 1);
        let currency = currency.trim().to_uppercase();
        let currency = if currency.is_empty() {
            "CNY".to_string()
        } else {
            currency
        };

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "INSERT INTO finance.erp_receivables
                (tenant_id, receivable_no, customer_id, customer_name, invoice_no, invoice_date,
                 due_date, amount, currency, received_amount, status, settlement_status, created_by)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,0,'active','unpaid',$10)
             RETURNING id, receivable_no, amount, received_amount, settlement_status"
        ))
        .bind(tenant_id)
        .bind(receivable_no)
        .bind(customer_id)
        .bind(customer_name)
        .bind(invoice_no)
        .bind(invoice_date)
        .bind(due_date)
        .bind(amount)
        .bind(currency)
        .bind(created_by)
        .fetch_one(&mut *scope)
        .await?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let no: String = sqlx::Row::get(&row, "receivable_no");
        let amt: Decimal = sqlx::Row::get(&row, "amount");
        let recv: Decimal = sqlx::Row::get(&row, "received_amount");
        let st: String = sqlx::Row::get(&row, "settlement_status");

        Ok(json!({
            "id": id.to_string(),
            "receivable_no": no,
            "amount": amt,
            "received_amount": recv,
            "settlement_status": st,
            "created": true,
        }))
    }

    /// P2 应收闭环动作：已收讫（`paid`）应收经勾稽 / 坏账 / 红冲后置 `written_off`。
    ///
    /// 独立于收款核销事务触发；非 `paid` 不可闭环；已 `written_off` 幂等返回。
    pub async fn settle_receivable(
        &self,
        tenant_id: Uuid,
        receivable_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.write_scope(txn).await?;

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, amount, received_amount, status, settlement_status
             FROM finance.erp_receivables
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(receivable_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("应收账款不存在".to_string()))?;

        let status: String = sqlx::Row::get(&row, "status");
        if status == ErpLedgerStatus::Archived.as_str() {
            return Err(TopemsError::ValidationFailed(
                "已归档应收账款不可闭环核销".to_string(),
            ));
        }
        let current: String = sqlx::Row::get(&row, "settlement_status");
        if current == "written_off" {
            let amt: Decimal = sqlx::Row::try_get(&row, "amount").unwrap_or(Decimal::ZERO);
            let recv: Decimal = sqlx::Row::get(&row, "received_amount");
            return Ok(json!({
                "id": receivable_id.to_string(),
                "settlement_status": "written_off",
                "received_amount": recv,
                "balance": amt - recv,
            }));
        }
        if current != "paid" {
            return Err(TopemsError::ValidationFailed(format!(
                "仅已收讫(paid)应收可闭环核销，当前进度态为 {current}"
            )));
        }

        let updated = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_receivables
             SET settlement_status = 'written_off', updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $1 AND id = $2 AND settlement_status = 'paid' AND deleted_at IS NULL
             RETURNING received_amount"
        ))
        .bind(tenant_id)
        .bind(receivable_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::ValidationFailed("应收账款已变化，请刷新后重试".to_string()))?;

        let recv: Decimal = sqlx::Row::get(&updated, "received_amount");
        scope.commit().await?;
        Ok(json!({
            "id": receivable_id.to_string(),
            "settlement_status": "written_off",
            "received_amount": recv,
        }))
    }
}

#[cfg(test)]
mod b3_settlement_tests {
    use super::*;

    fn dec(v: i64) -> Decimal {
        Decimal::new(v, 0)
    }

    #[test]
    fn derive_unpaid_when_nothing_received() {
        assert_eq!(derive_settlement(dec(100), dec(0)), "unpaid");
    }

    #[test]
    fn derive_partial_when_partial_received() {
        assert_eq!(derive_settlement(dec(100), dec(30)), "partial");
    }

    #[test]
    fn derive_paid_when_fully_received() {
        assert_eq!(derive_settlement(dec(100), dec(100)), "paid");
    }

    #[test]
    fn derive_paid_when_over_received() {
        // 超收在服务层已被拦截；这里只校验派生边界：>= amount 即 paid。
        assert_eq!(derive_settlement(dec(100), dec(120)), "paid");
    }

    #[test]
    fn currency_normalized_treats_missing_as_cny_and_case_insensitive() {
        assert_eq!(currency_normalized(None), "CNY");
        assert_eq!(currency_normalized(Some("")), "CNY");
        assert_eq!(currency_normalized(Some(" cny ")), "CNY");
        assert_eq!(currency_normalized(Some("usd")), "USD");
        assert!(currency_normalized(Some("CNY")) == currency_normalized(Some(" cny ")));
        assert_ne!(
            currency_normalized(Some("USD")),
            currency_normalized(Some("CNY"))
        );
    }
}

#[cfg(test)]
mod b3_db_tests {
    use super::*;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};
    use uuid::Uuid;

    topems_test_support::sqlx_dsn_guard!();

    async fn ensure_receivable_table(pool: &sqlx::PgPool) {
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
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS received_amount NUMERIC DEFAULT 0",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS settlement_status TEXT NOT NULL DEFAULT 'unpaid'",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS due_date TIMESTAMPTZ",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS receivable_no TEXT",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS customer_id UUID",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS customer_name TEXT",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS invoice_no TEXT")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS invoice_date TIMESTAMPTZ",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS created_by UUID")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS description TEXT",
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

    /// 经系统作用域插入测试应收（绕过 RLS 插数；业务校验仍走租户通道）。
    async fn seed_receivable(db: &Db, tenant: Uuid, rid: Uuid, amount: i64) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query(
            r#"INSERT INTO finance.erp_receivables (id, tenant_id, amount, currency, received_amount, status)
               VALUES ($1, $2, $3, 'CNY', 0, 'active')"#,
        )
        .bind(rid)
        .bind(tenant)
        .bind(Decimal::new(amount, 0))
        .execute(&mut sys)
        .await
        .expect("测试应收插入");
        sys.commit().await.expect("测试应收提交");
    }

    /// T1/T2：部分核销累计 → partial；补足到全额 → paid，且不跳 written_off。
    #[tokio::test]
    async fn apply_partial_then_paid_accumulates() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_receivable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_receivable(&db, tenant, rid, 100).await;
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let (first, second) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();

            let first = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                let r = svc
                    .apply_collection_to_receivable(
                        tenant,
                        rid,
                        Decimal::new(30, 0),
                        Some("CNY"),
                        None,
                        None,
                        &mut scope,
                    )
                    .await
                    .expect("部分核销应成功");
                r
            };

            let second = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                let r = svc
                    .apply_collection_to_receivable(
                        tenant,
                        rid,
                        Decimal::new(70, 0),
                        Some("CNY"),
                        None,
                        None,
                        &mut scope,
                    )
                    .await
                    .expect("补足核销应成功");
                r
            };

            txn.rollback().await.unwrap();
            (first, second)
        })
        .await;

        assert_eq!(first["received_amount"].as_str().unwrap(), "30");
        assert_eq!(first["settlement_status"].as_str().unwrap(), "partial");
        assert_eq!(second["received_amount"].as_str().unwrap(), "100");
        assert_eq!(second["settlement_status"].as_str().unwrap(), "paid");
    }

    /// T3：超应收余额核销应整体拒绝，应收已收金额不变。
    #[tokio::test]
    async fn apply_over_balance_is_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_receivable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_receivable(&db, tenant, rid, 100).await;
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                svc.apply_collection_to_receivable(
                    tenant,
                    rid,
                    Decimal::new(150, 0),
                    Some("CNY"),
                    None,
                    None,
                    &mut scope,
                )
                .await
                .expect_err("超收必须被拒绝")
            };
            txn.rollback().await.unwrap();
            out
        })
        .await;

        let msg = err.to_string();
        assert!(msg.contains("超出应收余额"), "错误应指明超收：{msg}");
    }

    /// C5：账龄只统计未收讫（unpaid/partial）应收；已收讫 paid、已核销 written_off、软删应收均不计入。
    #[tokio::test]
    async fn aging_counts_only_open_settlements() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_receivable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");

        // (amount, settlement_status, soft-deleted)；仅前两条应进入账龄。
        let cases: &[(i64, &str, bool)] = &[
            (100, "unpaid", false),
            (100, "partial", false),
            (100, "paid", false),
            (100, "written_off", false),
            (100, "unpaid", true),
        ];
        {
            let mut sys = db.scope_system().await.expect("系统作用域开启");
            for (amount, status, soft_deleted) in cases {
                let deleted_at = soft_deleted.then(chrono::Utc::now);
                sqlx::query(
                    r#"INSERT INTO finance.erp_receivables
                       (id, tenant_id, amount, currency, received_amount, status, settlement_status, due_date, deleted_at)
                       VALUES ($1,$2,$3,'CNY',0,'active',$4, NOW() - INTERVAL '10 days',$5)"#,
                )
                .bind(Uuid::new_v4())
                .bind(tenant)
                .bind(Decimal::new(*amount, 0))
                .bind(*status)
                .bind(deleted_at)
                .execute(&mut sys)
                .await
                .expect("测试应收插入");
            }
            sys.commit().await.expect("测试应收提交");
        }

        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let aging = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_receivable_aging(tenant, &mut txn)
                .await
                .expect("账龄查询");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        let amt = aging["total_overdue_amount"]
            .as_str()
            .unwrap()
            .parse::<i64>()
            .unwrap();
        let cnt = aging["total_overdue_count"].as_i64().unwrap();
        assert_eq!(amt, 200, "账龄金额只含 unpaid/partial 未软删应收");
        assert_eq!(cnt, 2, "账龄条数只含 unpaid/partial 未软删应收");
    }

    /// 向测试库经系统作用域插入一条指定进度态应收。
    async fn seed_receivable_status(db: &Db, tenant: Uuid, rid: Uuid, amount: i64, status: &str) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query(
            r#"INSERT INTO finance.erp_receivables
               (id, tenant_id, amount, currency, received_amount, status, settlement_status)
               VALUES ($1, $2, $3, 'CNY', $4, 'active', $5)"#,
        )
        .bind(rid)
        .bind(tenant)
        .bind(Decimal::new(amount, 0))
        .bind(Decimal::new(amount, 0))
        .bind(status)
        .execute(&mut sys)
        .await
        .expect("测试应收插入");
        sys.commit().await.expect("测试应收提交");
    }

    /// P2-S1：发票开具建账幂等——同票号重复建账只生成一条应收，第二次返回 created=false。
    #[tokio::test]
    async fn ensure_receivable_from_invoice_is_idempotent() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_receivable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();
        let inv_no = format!("INV-P2-{}", Uuid::new_v4());

        let (first, second) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let first = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                svc.ensure_receivable_from_invoice(
                    tenant,
                    &inv_no,
                    None,
                    "测试客户",
                    None,
                    None,
                    Decimal::new(1000, 0),
                    "CNY",
                    &actor,
                    &mut scope,
                )
                .await
                .expect("首次建账成功")
            };
            let second = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                svc.ensure_receivable_from_invoice(
                    tenant,
                    &inv_no,
                    None,
                    "测试客户",
                    None,
                    None,
                    Decimal::new(1000, 0),
                    "CNY",
                    &actor,
                    &mut scope,
                )
                .await
                .expect("重复建账幂等返回")
            };
            txn.rollback().await.unwrap();
            (first, second)
        })
        .await;

        assert!(first["created"].as_bool().unwrap());
        assert!(!second["created"].as_bool().unwrap());
        assert_eq!(
            first["receivable_no"].as_str().unwrap(),
            second["receivable_no"].as_str().unwrap(),
            "幂等返回既有台账编号"
        );
    }

    /// P2-S3：已收讫(paid)应收可闭环置 written_off；重复闭环幂等返回；非 paid 拒绝。
    #[tokio::test]
    async fn settle_paid_to_written_off_and_rejects_others() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_receivable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let paid_id = Uuid::new_v4();
        let unpaid_id = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_receivable_status(&db, tenant, paid_id, 100, "paid").await;
        seed_receivable_status(&db, tenant, unpaid_id, 100, "unpaid").await;
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let (settled, again, rejected) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let settled = svc
                .settle_receivable(tenant, paid_id, &mut txn)
                .await
                .expect("paid 应收闭环成功");
            let again = svc
                .settle_receivable(tenant, paid_id, &mut txn)
                .await
                .expect("重复闭环幂等返回");
            let rejected = svc
                .settle_receivable(tenant, unpaid_id, &mut txn)
                .await
                .expect_err("unpaid 应收不可闭环");
            txn.rollback().await.unwrap();
            (settled, again, rejected)
        })
        .await;

        assert_eq!(
            settled["settlement_status"].as_str().unwrap(),
            "written_off"
        );
        assert_eq!(again["settlement_status"].as_str().unwrap(), "written_off");
        assert!(
            rejected.to_string().contains("仅已收讫"),
            "非 paid 拒绝：{}",
            rejected
        );
    }

    /// P3 契约：应收详情回传进度态、已收金额与余额，供前端展示余额 / 进度。
    #[tokio::test]
    async fn get_receivable_returns_progress_and_balance() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_receivable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_receivable_status(&db, tenant, rid, 100, "paid").await;
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_receivable(tenant, rid, &mut txn)
                .await
                .expect("应收详情");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(out["settlement_status"].as_str().unwrap(), "paid");
        assert_eq!(out["received_amount"].as_str().unwrap(), "100");
        assert_eq!(out["balance"].as_str().unwrap(), "0");
    }

    async fn seed_receivable_ledger(
        db: &Db,
        tenant: Uuid,
        rid: Uuid,
        amount: i64,
        ledger_status: &str,
        customer_name: &str,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query(
            r#"INSERT INTO finance.erp_receivables
               (id, tenant_id, customer_name, amount, currency, received_amount, status, settlement_status)
               VALUES ($1,$2,$3,$4,'CNY',0,$5,'unpaid')"#,
        )
        .bind(rid)
        .bind(tenant)
        .bind(customer_name)
        .bind(Decimal::new(amount, 0))
        .bind(ledger_status)
        .execute(&mut sys)
        .await
        .expect("测试应收插入");
        sys.commit().await.expect("测试应收提交");
    }

    async fn cleanup_receivable(db: &Db, tenant: Uuid) {
        let mut cleanup = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.erp_receivables WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理应收");
        cleanup.commit().await.expect("清理提交");
    }

    /// CRUD：新建应收落库 active、未收 0、进度态 unpaid，客户名/金额回写。
    #[tokio::test]
    async fn create_receivable_persists_active_unpaid() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_receivable_table(&pool).await;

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
                .create_receivable(
                    tenant,
                    json!({"customer_name": "CRUD客户", "amount": 80}),
                    &Uuid::new_v4().to_string(),
                    &mut txn,
                )
                .await
                .expect("新建应收应成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        let new_id = Uuid::parse_str(out["id"].as_str().unwrap()).expect("应收 id 解析");
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (name, amount, status, settlement, received): (
            String,
            Decimal,
            String,
            String,
            Decimal,
        ) = sqlx::query_as(
            "SELECT customer_name, amount, status, settlement_status, COALESCE(received_amount,0)
                 FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(new_id)
        .fetch_one(&mut sys)
        .await
        .expect("应收落库核查");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(name, "CRUD客户");
        assert_eq!(amount, Decimal::new(80, 0));
        assert_eq!(status, "active", "新建应收台账态应为 active");
        assert_eq!(settlement, "unpaid", "新建应收进度态应为 unpaid");
        assert_eq!(received, Decimal::ZERO, "新建应收已收应为 0");
        cleanup_receivable(&db, tenant).await;
    }

    /// CRUD：active 应收可更名/改金额，台账态保持 active。
    #[tokio::test]
    async fn update_receivable_active_editable() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_receivable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_receivable_ledger(&db, tenant, rid, 100, "active", "旧客户").await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.update_receivable(
                tenant,
                rid,
                json!({"customer_name": "更名客户", "amount": 120}),
                &mut txn,
            )
            .await
            .expect("active 应收应可编辑");
            txn.commit().await.unwrap();
        })
        .await;

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (name, amount, status): (String, Decimal, String) = sqlx::query_as(
            "SELECT customer_name, amount, status FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(rid)
        .fetch_one(&mut sys)
        .await
        .expect("应收编辑核查");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(name, "更名客户");
        assert_eq!(amount, Decimal::new(120, 0));
        assert_eq!(status, "active");
        cleanup_receivable(&db, tenant).await;
    }

    /// CRUD：已归档应收不可编辑，字段保持不变。
    #[tokio::test]
    async fn update_receivable_archived_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_receivable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_receivable_ledger(&db, tenant, rid, 100, "archived", "归档客户").await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .update_receivable(tenant, rid, json!({"customer_name": "试图更名"}), &mut txn)
                .await
                .expect_err("归档应收必须拒绝编辑");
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
            sqlx::query_scalar("SELECT customer_name FROM finance.erp_receivables WHERE id = $1")
                .bind(rid)
                .fetch_one(&mut sys)
                .await
                .expect("应收字段核查");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(name, "归档客户", "拒绝后字段不变");
        cleanup_receivable(&db, tenant).await;
    }

    /// CRUD：inactive（停用）应收可软删；active 启用中应收拒绝删除。
    #[tokio::test]
    async fn delete_receivable_inactive_soft_deletes_and_active_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_receivable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let inactive = Uuid::new_v4();
        let active = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_receivable_ledger(&db, tenant, inactive, 60, "inactive", "停用客户").await;
        seed_receivable_ledger(&db, tenant, active, 60, "active", "启用客户").await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        // inactive 停用应收：独立事务提交软删
        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.delete_receivable(tenant, inactive, &mut txn)
                .await
                .expect("停用应收软删应成功");
            txn.commit().await.unwrap();
        })
        .await;

        // active 启用中应收：拒绝删除，事务回滚
        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .delete_receivable(tenant, active, &mut txn)
                .await
                .expect_err("启用中应收必须拒绝删除");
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
            "SELECT deleted_at IS NOT NULL FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(inactive)
        .fetch_one(&mut sys)
        .await
        .expect("停用应收删除核查");
        let active_deleted: bool = sqlx::query_scalar(
            "SELECT deleted_at IS NOT NULL FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(active)
        .fetch_one(&mut sys)
        .await
        .expect("启用应收删除核查");
        sys.rollback().await.expect("查询回滚");

        assert!(inactive_deleted, "停用应收应已软删");
        assert!(!active_deleted, "启用应收不应被删除");
        cleanup_receivable(&db, tenant).await;
    }

    /// CRUD 批量：两笔合法应收逐项创建，success_count=2 / fail_count=0，台账各落 active/unpaid。
    #[tokio::test]
    async fn batch_create_receivables_success_counts_items() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_receivable_table(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();
        let items = vec![
            json!({"customer_name": "批量甲", "amount": 60}),
            json!({"customer_name": "批量乙", "amount": 40}),
        ];

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .batch_create_receivables(tenant, items, &actor, &mut txn)
                .await
                .expect("批量创建应收应成功");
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
        let (total, active, unpaid): (i64, i64, i64) = sqlx::query_as(
            r#"SELECT
                 COUNT(*),
                 COUNT(*) FILTER (WHERE status = 'active'),
                 COUNT(*) FILTER (WHERE settlement_status = 'unpaid')
               FROM finance.erp_receivables WHERE tenant_id = $1"#,
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("批量应收计数核查");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(total, 2);
        assert_eq!(active, 2);
        assert_eq!(unpaid, 2);
        cleanup_receivable(&db, tenant).await;
    }

    /// create：操作人 ID 非合法 UUID 拒绝建账，不落应收台账。
    #[tokio::test]
    async fn create_receivable_invalid_created_by_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_receivable_table(&pool).await;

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
                .create_receivable(
                    tenant,
                    json!({"customer_name": "坏操作人客户", "amount": 30}),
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
            sqlx::query_scalar("SELECT COUNT(*) FROM finance.erp_receivables WHERE tenant_id = $1")
                .bind(tenant)
                .fetch_one(&mut sys)
                .await
                .expect("应收计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(count, 0, "拒绝后不得落应收台账");
        cleanup_receivable(&db, tenant).await;
    }
}
