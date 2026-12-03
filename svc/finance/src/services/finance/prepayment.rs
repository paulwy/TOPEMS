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
        let new_status = if new_balance <= Decimal::ZERO {
            "settled"
        } else {
            "open"
        };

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
}
