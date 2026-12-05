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

/// 退款状态机（决策 10.2）：独立于收款三态。
/// `pending` 申请 → `approved` 审批通过 → `refunded` 已退款；旁路 `rejected` 驳回。
const STATUS_PENDING: &str = "pending";
const STATUS_APPROVED: &str = "approved";
const STATUS_REFUNDED: &str = "refunded";
const STATUS_REJECTED: &str = "rejected";

/// 来源类型：本期仅开放预收余额退款；应收 / 收款退回枚举预留后续批次。
const SOURCE_PREPAYMENT: &str = "prepayment";

fn refund_row_to_value(row: &sqlx::postgres::PgRow) -> Value {
    let id: Uuid = sqlx::Row::get(row, "id");
    let refund_no: Option<String> = sqlx::Row::try_get(row, "refund_no").ok();
    let source_type: String = sqlx::Row::get(row, "source_type");
    let source_id: Uuid = sqlx::Row::get(row, "source_id");
    let customer_id: Option<Uuid> = sqlx::Row::try_get(row, "customer_id").ok().flatten();
    let customer_name: Option<String> = sqlx::Row::try_get(row, "customer_name").ok();
    let currency: Option<String> = sqlx::Row::try_get(row, "currency").ok();
    let amount: Decimal = sqlx::Row::get(row, "amount");
    let reason: Option<String> = sqlx::Row::try_get(row, "reason").ok();
    let status: String = sqlx::Row::get(row, "status");
    let reject_reason: Option<String> = sqlx::Row::try_get(row, "reject_reason").ok();
    let applicant_id: Option<Uuid> = sqlx::Row::try_get(row, "applicant_id").ok().flatten();
    let approver_id: Option<Uuid> = sqlx::Row::try_get(row, "approver_id").ok().flatten();
    let approved_at: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::Row::try_get(row, "approved_at").ok();
    let refunded_at: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::Row::try_get(row, "refunded_at").ok();
    let created_at: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::Row::try_get(row, "created_at").ok();
    let updated_at: Option<chrono::DateTime<chrono::Utc>> =
        sqlx::Row::try_get(row, "updated_at").ok();

    json!({
        "id": id.to_string(),
        "refund_no": refund_no,
        "source_type": source_type,
        "source_id": source_id.to_string(),
        "customer_id": customer_id.map(|v| v.to_string()),
        "customer_name": customer_name,
        "currency": currency,
        "amount": amount,
        "reason": reason,
        "status": status,
        "reject_reason": reject_reason,
        "applicant_id": applicant_id.map(|v| v.to_string()),
        "approver_id": approver_id.map(|v| v.to_string()),
        "approved_at": approved_at.map(|d| d.to_rfc3339()),
        "refunded_at": refunded_at.map(|d| d.to_rfc3339()),
        "created_at": created_at.map(|d| d.to_rfc3339()),
        "updated_at": updated_at.map(|d| d.to_rfc3339()),
    })
}

impl FinanceService {
    /// 退款单分页列表：按状态 / 来源类型 / 客户筛选；软删行不返回。
    pub async fn list_refunds(
        &self,
        tenant_id: Uuid,
        page: i64,
        page_size: i64,
        status: Option<String>,
        source_type: Option<String>,
        customer_id: Option<Uuid>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let offset = (page - 1) * page_size;

        let mut sql =
            "SELECT id, refund_no, source_type, source_id, customer_id, customer_name, currency,
                    amount, reason, status, reject_reason, applicant_id, approver_id,
                    approved_at, refunded_at, created_at, updated_at
             FROM finance.erp_refund_records
             WHERE deleted_at IS NULL AND tenant_id = $1::uuid"
                .to_string();
        let mut count_sql =
            "SELECT COUNT(*) FROM finance.erp_refund_records WHERE deleted_at IS NULL AND tenant_id = $1::uuid"
                .to_string();

        let mut cond = Vec::new();
        if status.is_some() {
            cond.push("status = $2".to_string());
        }
        if source_type.is_some() {
            let idx = if status.is_some() { 3 } else { 2 };
            cond.push(format!("source_type = ${}", idx));
        }
        if customer_id.is_some() {
            let idx = 2 + cond.len();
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
        let limit_idx = 2 + cond.len();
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
        if let Some(ref st) = source_type {
            query = query.bind(st);
            count_query = count_query.bind(st);
        }
        if let Some(cid) = customer_id {
            query = query.bind(cid);
            count_query = count_query.bind(cid);
        }

        query = query.bind(page_size).bind(offset);

        let mut scope = self.read_scope(txn).await?;
        let rows = query.fetch_all(&mut scope).await?;
        let total = count_query
            .fetch_one(&mut scope)
            .await
            .unwrap_or_else(|_| 0);

        let items: Vec<Value> = rows.iter().map(refund_row_to_value).collect();

        Ok(json!({
            "items": items,
            "total": total,
            "page": page,
            "page_size": page_size
        }))
    }

    /// 退款单详情。
    pub async fn get_refund(
        &self,
        tenant_id: Uuid,
        refund_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;
        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, refund_no, source_type, source_id, customer_id, customer_name, currency,
                    amount, reason, status, reject_reason, applicant_id, approver_id,
                    approved_at, refunded_at, created_at, updated_at
             FROM finance.erp_refund_records
             WHERE deleted_at IS NULL AND tenant_id = $1::uuid AND id = $2"
        ))
        .bind(tenant_id)
        .bind(refund_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("退款单不存在".to_string()))?;

        Ok(refund_row_to_value(&row))
    }

    /// 申请退款（本期仅预收余额退款）：锁预收行校验状态 / 余额 / 币种，登记 pending 退款单；
    /// 申请阶段不扣减预收余额，余额扣减在执行退款同事务内完成。
    pub async fn create_refund(
        &self,
        tenant_id: Uuid,
        req: Value,
        applicant_id: Option<Uuid>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;

        let pick_str = |keys: &[&str]| -> Option<String> {
            keys.iter()
                .find_map(|k| req.get(*k).and_then(|v| v.as_str()))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };

        let source_type =
            pick_str(&["source_type"]).unwrap_or_else(|| SOURCE_PREPAYMENT.to_string());
        if source_type != SOURCE_PREPAYMENT {
            return Err(TopemsError::ValidationFailed(
                "本期仅开放预收余额退款，应收 / 收款退回后续批次扩展".to_string(),
            ));
        }
        let source_id = pick_str(&["source_id"])
            .and_then(|v| Uuid::parse_str(&v).ok())
            .ok_or_else(|| TopemsError::ValidationFailed("来源单据 ID 缺失或非法".to_string()))?;
        let reason = pick_str(&["reason"]);
        let currency = pick_str(&["currency"]);
        let amount = decimal_from_value(req.get("amount")).unwrap_or(Decimal::ZERO);
        if amount <= Decimal::ZERO {
            return Err(TopemsError::ValidationFailed(
                "退款金额必须大于 0".to_string(),
            ));
        }

        let mut scope = self.write_scope(txn).await?;

        // 锁读预收台账：状态 / 余额 / 币种 / 客户快照校验（申请阶段只读校验，不扣余额）
        let prep = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, customer_id, customer_name, currency, balance, status
             FROM finance.erp_customer_prepayments
             WHERE tenant_id = $1 AND id = $2
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(source_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("预收台账不存在".to_string()))?;

        let prep_status: String = sqlx::Row::get(&prep, "status");
        if prep_status == "settled" {
            return Err(TopemsError::ValidationFailed(
                "预收已结清，不可退款".to_string(),
            ));
        }
        let balance: Decimal = sqlx::Row::get(&prep, "balance");
        if amount > balance {
            return Err(TopemsError::ValidationFailed(format!(
                "退款金额超出预收余额 ¥{}，不可超额退款",
                balance
            )));
        }
        let prep_currency: Option<String> = sqlx::Row::try_get(&prep, "currency").ok();
        if let Some(ref c) = currency {
            if prep_currency.as_deref() != Some(c.as_str()) {
                return Err(TopemsError::ValidationFailed(
                    "退款币种与预收币种不一致，跨币种退款拒绝".to_string(),
                ));
            }
        }
        let customer_id: Option<Uuid> = sqlx::Row::try_get(&prep, "customer_id").ok().flatten();
        let customer_name: Option<String> = sqlx::Row::try_get(&prep, "customer_name").ok();
        let refund_currency = currency.or_else(|| prep_currency);

        let refund_no = format!("REF-{}", Uuid::new_v4().simple());

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "INSERT INTO finance.erp_refund_records
                (tenant_id, refund_no, source_type, source_id, customer_id, customer_name,
                 currency, amount, reason, status, applicant_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'pending', $10)
             RETURNING id, refund_no, status, amount, created_at"
        ))
        .bind(tenant_id)
        .bind(refund_no)
        .bind(source_type)
        .bind(source_id)
        .bind(customer_id)
        .bind(customer_name)
        .bind(refund_currency)
        .bind(amount)
        .bind(reason)
        .bind(applicant_id)
        .fetch_one(&mut scope)
        .await?;

        scope.commit().await?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let status: String = sqlx::Row::get(&row, "status");

        Ok(json!({
            "id": id.to_string(),
            "status": status,
            "amount": amount,
            "message": "退款申请已提交，待审批"
        }))
    }

    /// 审批通过：`pending → approved`；终态锁定，重复审批拒绝。
    pub async fn approve_refund(
        &self,
        tenant_id: Uuid,
        refund_id: Uuid,
        approver_id: Option<Uuid>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.write_scope(txn).await?;

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, status FROM finance.erp_refund_records
             WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(refund_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("退款单不存在".to_string()))?;

        let status: String = sqlx::Row::get(&row, "status");
        if status != STATUS_PENDING {
            return Err(TopemsError::ValidationFailed(format!(
                "退款单当前状态 {} 不可审批",
                status
            )));
        }

        let updated = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_refund_records
             SET status = 'approved', approver_id = $3, approved_at = NOW(), updated_at = NOW()
             WHERE tenant_id = $1 AND id = $2 AND status = 'pending'
             RETURNING id, status"
        ))
        .bind(tenant_id)
        .bind(refund_id)
        .bind(approver_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("退款单状态已变化，请刷新后重试".to_string())
        })?;

        scope.commit().await?;

        let id: Uuid = sqlx::Row::get(&updated, "id");
        Ok(json!({
            "id": id.to_string(),
            "status": STATUS_APPROVED,
            "message": "退款审批通过，待执行退款"
        }))
    }

    /// 审批驳回：`pending → rejected`（终态），记录驳回原因。
    pub async fn reject_refund(
        &self,
        tenant_id: Uuid,
        refund_id: Uuid,
        approver_id: Option<Uuid>,
        reason: Option<String>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.write_scope(txn).await?;

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, status FROM finance.erp_refund_records
             WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(refund_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("退款单不存在".to_string()))?;

        let status: String = sqlx::Row::get(&row, "status");
        if status != STATUS_PENDING {
            return Err(TopemsError::ValidationFailed(format!(
                "退款单当前状态 {} 不可驳回",
                status
            )));
        }

        let updated = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_refund_records
             SET status = 'rejected', reject_reason = $3, approver_id = $4,
                 approved_at = NOW(), updated_at = NOW()
             WHERE tenant_id = $1 AND id = $2 AND status = 'pending'
             RETURNING id, status"
        ))
        .bind(tenant_id)
        .bind(refund_id)
        .bind(reason)
        .bind(approver_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("退款单状态已变化，请刷新后重试".to_string())
        })?;

        scope.commit().await?;

        let id: Uuid = sqlx::Row::get(&updated, "id");
        Ok(json!({
            "id": id.to_string(),
            "status": STATUS_REJECTED,
            "message": "退款申请已驳回"
        }))
    }

    /// 执行退款：`approved → refunded`；同事务锁预收 + 退款单，再校状态 / 余额 / 币种，
    /// 扣减预收余额，余额 0 置 settled。凭证（借 2203 / 贷 1002）随决策 9 事件联动异步生成，
    /// 不在本台账事务内直写。
    pub async fn execute_refund(
        &self,
        tenant_id: Uuid,
        refund_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.write_scope(txn).await?;

        // 锁退款单：仅 approved 可执行，终态锁定
        let refund = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, source_type, source_id, customer_id, customer_name, amount, currency, status
             FROM finance.erp_refund_records
             WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(refund_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("退款单不存在".to_string()))?;

        let status: String = sqlx::Row::get(&refund, "status");
        if status != STATUS_APPROVED {
            return Err(TopemsError::ValidationFailed(format!(
                "退款单当前状态 {} 不可执行退款",
                status
            )));
        }
        let source_type: String = sqlx::Row::get(&refund, "source_type");
        if source_type != SOURCE_PREPAYMENT {
            return Err(TopemsError::ValidationFailed(
                "本期仅可执行预收余额退款".to_string(),
            ));
        }
        let source_id: Uuid = sqlx::Row::get(&refund, "source_id");
        let amount: Decimal = sqlx::Row::get(&refund, "amount");
        let refund_currency: Option<String> = sqlx::Row::try_get(&refund, "currency").ok();
        let customer_id: Option<Uuid> = sqlx::Row::try_get(&refund, "customer_id").ok().flatten();
        let customer_name: Option<String> = sqlx::Row::try_get(&refund, "customer_name").ok();

        // 锁预收行：执行前再次快照校验，防审批后余额 / 币种 / 状态变动
        let prep = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, currency, balance, status
             FROM finance.erp_customer_prepayments
             WHERE tenant_id = $1 AND id = $2
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(source_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("预收台账不存在".to_string()))?;

        let prep_status: String = sqlx::Row::get(&prep, "status");
        if prep_status == "settled" {
            return Err(TopemsError::ValidationFailed(
                "预收已结清，不可退款".to_string(),
            ));
        }
        let balance_before: Decimal = sqlx::Row::get(&prep, "balance");
        if amount > balance_before {
            return Err(TopemsError::ValidationFailed(format!(
                "退款金额超出预收余额 ¥{}，不可超额退款",
                balance_before
            )));
        }
        let prep_currency: Option<String> = sqlx::Row::try_get(&prep, "currency").ok();
        if refund_currency.is_some() && prep_currency != refund_currency {
            return Err(TopemsError::ValidationFailed(
                "退款币种与预收币种不一致，跨币种退款拒绝".to_string(),
            ));
        }

        let new_balance = balance_before - amount;
        let new_prep_status = if new_balance <= Decimal::ZERO {
            "settled"
        } else {
            "open"
        };

        // 扣减预收余额（balance 快照防并发）
        let prep_updated = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_customer_prepayments
             SET balance = $3, status = $4, updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $1 AND id = $2 AND balance = $5"
        ))
        .bind(tenant_id)
        .bind(source_id)
        .bind(new_balance)
        .bind(new_prep_status)
        .bind(balance_before)
        .execute(&mut scope)
        .await?
        .rows_affected();
        if prep_updated == 0 {
            return Err(TopemsError::ValidationFailed(
                "预收台账状态已变化，请刷新后重试".to_string(),
            ));
        }

        // 退款单置 refunded（状态快照防并发）
        let updated = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_refund_records
             SET status = 'refunded', refunded_at = NOW(), updated_at = NOW()
             WHERE tenant_id = $1 AND id = $2 AND status = 'approved'
             RETURNING id, status"
        ))
        .bind(tenant_id)
        .bind(refund_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("退款单状态已变化，请刷新后重试".to_string())
        })?;

        scope.commit().await?;

        let id: Uuid = sqlx::Row::get(&updated, "id");
        Ok(json!({
            "id": id.to_string(),
            "status": STATUS_REFUNDED,
            "amount": amount,
            "source_id": source_id.to_string(),
            "customer_id": customer_id.map(|v| v.to_string()),
            "customer_name": customer_name,
            "currency": refund_currency,
            "prepayment_balance": new_balance,
            "message": "退款执行完成"
        }))
    }

    /// 撤回退款单：`pending` 申请软删作废；`approved` 未退款撤回回退 `pending`；
    /// `refunded` / `rejected` 终态锁定。
    pub async fn cancel_refund(
        &self,
        tenant_id: Uuid,
        refund_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.write_scope(txn).await?;

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, status FROM finance.erp_refund_records
             WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(refund_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("退款单不存在".to_string()))?;

        let status: String = sqlx::Row::get(&row, "status");
        match status.as_str() {
            STATUS_PENDING => {
                // 申请阶段撤回：软删作废（不回写预收，余额本就未扣减）
                sqlx::query(only_own_schema_query!(
                    "finance",
                    "UPDATE finance.erp_refund_records
                     SET deleted_at = NOW(), updated_at = NOW()
                     WHERE tenant_id = $1 AND id = $2 AND status = 'pending'"
                ))
                .bind(tenant_id)
                .bind(refund_id)
                .execute(&mut scope)
                .await?;
            }
            STATUS_APPROVED => {
                // 审批通过但未退款：撤回回退 pending，清审批人与审批时点
                let affected = sqlx::query(only_own_schema_query!(
                    "finance",
                    "UPDATE finance.erp_refund_records
                     SET status = 'pending', approver_id = NULL, approved_at = NULL,
                         updated_at = NOW()
                     WHERE tenant_id = $1 AND id = $2 AND status = 'approved'"
                ))
                .bind(tenant_id)
                .bind(refund_id)
                .execute(&mut scope)
                .await?
                .rows_affected();
                if affected == 0 {
                    return Err(TopemsError::ValidationFailed(
                        "退款单状态已变化，请刷新后重试".to_string(),
                    ));
                }
            }
            other => {
                return Err(TopemsError::ValidationFailed(format!(
                    "退款单终态 {} 不可撤回",
                    other
                )));
            }
        }

        scope.commit().await?;

        Ok(json!({
            "id": refund_id.to_string(),
            "status": "cancelled",
            "message": "退款申请已撤回"
        }))
    }
}

#[cfg(test)]
mod refund_db_tests {
    use super::*;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};

    topems_test_support::sqlx_dsn_guard!();

    async fn ensure_refund_tables(pool: &sqlx::PgPool) {
        let _fixture_guard = topems_test_support::fixture_lock().lock().await;
        sqlx::query("CREATE SCHEMA IF NOT EXISTS finance")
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
            r#"CREATE TABLE IF NOT EXISTS finance.erp_refund_records (
                id UUID PRIMARY KEY DEFAULT gen_random_uuid(), tenant_id UUID, refund_no TEXT,
                source_type TEXT NOT NULL, source_id UUID NOT NULL, customer_id UUID, customer_name TEXT,
                currency TEXT, amount NUMERIC NOT NULL, reason TEXT, status TEXT NOT NULL DEFAULT 'pending',
                reject_reason TEXT, applicant_id UUID, approver_id UUID,
                approved_at TIMESTAMPTZ, refunded_at TIMESTAMPTZ, deleted_at TIMESTAMPTZ,
                created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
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

    async fn prep_balance_status(
        svc: &FinanceService,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant: Uuid,
        pid: Uuid,
    ) -> (Decimal, String) {
        let mut scope = svc.db.scope_with(txn).await.expect("作用域开启");
        let row = sqlx::query(
            "SELECT balance, status FROM finance.erp_customer_prepayments WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant)
        .bind(pid)
        .fetch_optional(&mut scope)
        .await
        .expect("预收查询")
        .expect("预收行存在");
        (
            sqlx::Row::get(&row, "balance"),
            sqlx::Row::get(&row, "status"),
        )
    }

    async fn refund_status(
        svc: &FinanceService,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant: Uuid,
        rid: Uuid,
    ) -> (String, Option<Uuid>, Option<chrono::DateTime<chrono::Utc>>) {
        let mut scope = svc.db.scope_with(txn).await.expect("作用域开启");
        let row = sqlx::query(
            "SELECT status, approver_id, approved_at FROM finance.erp_refund_records WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant)
        .bind(rid)
        .fetch_optional(&mut scope)
        .await
        .expect("退款单查询")
        .expect("退款单行存在");
        (
            sqlx::Row::get(&row, "status"),
            sqlx::Row::try_get(&row, "approver_id").ok().flatten(),
            sqlx::Row::try_get(&row, "approved_at").ok().flatten(),
        )
    }

    /// R-T1：open 预收、余额内、同币种申请成功；申请阶段不扣预收余额，落 pending。
    #[tokio::test]
    async fn create_keeps_prepayment_balance() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_refund_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let pid = Uuid::new_v4();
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
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_refund(
                    tenant,
                    json!({"source_type": "prepayment", "source_id": pid.to_string(), "amount": 30, "currency": "CNY", "reason": "测试退款"}),
                    Some(customer),
                    &mut txn,
                )
                .await
                .expect("余额内同币种申请应成功");
            let (balance, status) = prep_balance_status(&svc, &mut txn, tenant, pid).await;
            txn.rollback().await.unwrap();
            (out, balance, status)
        })
        .await;

        assert_eq!(out.0["status"].as_str().unwrap(), "pending");
        assert_eq!(out.0["amount"].as_str().unwrap(), "30");
        assert!(out.0["message"].as_str().unwrap().contains("待审批"));
        assert_eq!(out.1, Decimal::new(100, 0), "申请阶段不得扣减预收余额");
        assert_eq!(out.2, "open");
    }

    /// R-T2：超额退款拒绝，预收余额不变，不写退款单。
    #[tokio::test]
    async fn create_over_balance_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_refund_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let pid = Uuid::new_v4();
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
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let (err, balance, refund_count) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .create_refund(
                    tenant,
                    json!({"source_type": "prepayment", "source_id": pid.to_string(), "amount": 120, "currency": "CNY"}),
                    Some(customer),
                    &mut txn,
                )
                .await
                .expect_err("超额必须被拒绝");
            let balance = prep_balance_status(&svc, &mut txn, tenant, pid).await.0;
            let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
            let refund_count: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM finance.erp_refund_records WHERE tenant_id = $1",
            )
            .bind(tenant)
            .fetch_one(&mut scope)
            .await
            .unwrap();
            drop(scope);
            txn.rollback().await.unwrap();
            (err, balance, refund_count)
        })
        .await;

        assert!(
            err.to_string().contains("超出预收余额"),
            "错误应指明超额：{}",
            err
        );
        assert_eq!(balance, Decimal::new(100, 0), "被拒后余额不得变动");
        assert_eq!(refund_count, 0, "被拒不得落退款单");
    }

    /// R-T3：跨币种退款拒绝。
    #[tokio::test]
    async fn create_cross_currency_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_refund_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let pid = Uuid::new_v4();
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
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .create_refund(
                    tenant,
                    json!({"source_type": "prepayment", "source_id": pid.to_string(), "amount": 30, "currency": "USD"}),
                    Some(customer),
                    &mut txn,
                )
                .await
                .expect_err("跨币种必须被拒绝");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("跨币种"),
            "错误应指明跨币种：{}",
            err
        );
    }

    /// R-T4：审批通过 → 执行退款，同事务扣预收余额；余额 0 置 settled，退款单 refunded。
    #[tokio::test]
    async fn approve_execute_deducts_balance_to_settled() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_refund_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let pid = Uuid::new_v4();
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
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let (approve_out, execute_out, prep, refund) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let created = svc
                .create_refund(
                    tenant,
                    json!({"source_type": "prepayment", "source_id": pid.to_string(), "amount": 100, "currency": "CNY"}),
                    Some(customer),
                    &mut txn,
                )
                .await
                .expect("申请成功");
            let rid = Uuid::parse_str(created["id"].as_str().unwrap()).unwrap();
            let approve_out = svc
                .approve_refund(tenant, rid, Some(customer), &mut txn)
                .await
                .expect("审批通过应成功");
            let execute_out = svc
                .execute_refund(tenant, rid, &mut txn)
                .await
                .expect("执行退款应成功");
            let prep = prep_balance_status(&svc, &mut txn, tenant, pid).await;
            let refund = refund_status(&svc, &mut txn, tenant, rid).await;
            txn.rollback().await.unwrap();
            (approve_out, execute_out, prep, refund)
        })
        .await;

        assert_eq!(approve_out["status"].as_str().unwrap(), "approved");
        assert_eq!(execute_out["status"].as_str().unwrap(), "refunded");
        assert_eq!(execute_out["prepayment_balance"].as_str().unwrap(), "0");
        assert_eq!(prep.0, Decimal::ZERO, "执行后预收余额扣至 0");
        assert_eq!(prep.1, "settled", "余额 0 置 settled");
        assert_eq!(refund.0, "refunded");
    }

    /// R-T5：驳回为终态，审批 / 执行 / 撤回均锁定拒绝。
    #[tokio::test]
    async fn reject_is_terminal_and_locks_actions() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_refund_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let pid = Uuid::new_v4();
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
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let (reject_out, approve_err, execute_err, cancel_err) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let created = svc
                .create_refund(
                    tenant,
                    json!({"source_type": "prepayment", "source_id": pid.to_string(), "amount": 30, "currency": "CNY"}),
                    Some(customer),
                    &mut txn,
                )
                .await
                .expect("申请成功");
            let rid = Uuid::parse_str(created["id"].as_str().unwrap()).unwrap();
            let reject_out = svc
                .reject_refund(tenant, rid, Some(customer), Some("信息不全".to_string()), &mut txn)
                .await
                .expect("驳回应成功");
            let approve_err = svc
                .approve_refund(tenant, rid, Some(customer), &mut txn)
                .await
                .expect_err("终态不可再审批");
            let execute_err = svc
                .execute_refund(tenant, rid, &mut txn)
                .await
                .expect_err("终态不可执行");
            let cancel_err = svc
                .cancel_refund(tenant, rid, &mut txn)
                .await
                .expect_err("终态不可撤回");
            txn.rollback().await.unwrap();
            (reject_out, approve_err, execute_err, cancel_err)
        })
        .await;

        assert_eq!(reject_out["status"].as_str().unwrap(), "rejected");
        assert!(approve_err.to_string().contains("不可审批"));
        assert!(execute_err.to_string().contains("不可执行退款"));
        assert!(cancel_err.to_string().contains("不可撤回"));
    }

    /// R-T6：pending 撤回软删作废；approved 撤回回退 pending 并清审批人 / 时点。
    #[tokio::test]
    async fn cancel_pending_soft_delete_and_approved_rollback() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_refund_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let pid = Uuid::new_v4();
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
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let (pending_cancel, approved_cancel) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();

            // pending 单：撤回软删
            let c1 = svc
                .create_refund(
                    tenant,
                    json!({"source_type": "prepayment", "source_id": pid.to_string(), "amount": 20, "currency": "CNY"}),
                    Some(customer),
                    &mut txn,
                )
                .await
                .expect("申请 1 成功");
            let r1 = Uuid::parse_str(c1["id"].as_str().unwrap()).unwrap();
            let pending_cancel = svc.cancel_refund(tenant, r1, &mut txn).await.expect("pending 撤回应成功");
            let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
            let deleted: Option<chrono::DateTime<chrono::Utc>> =
                sqlx::query_scalar(
                    "SELECT deleted_at FROM finance.erp_refund_records WHERE tenant_id = $1 AND id = $2",
                )
                .bind(tenant)
                .bind(r1)
                .fetch_one(&mut scope)
                .await
                .unwrap();
            drop(scope);

            // approved 单：撤回回退 pending，清审批人 / 时点
            let c2 = svc
                .create_refund(
                    tenant,
                    json!({"source_type": "prepayment", "source_id": pid.to_string(), "amount": 30, "currency": "CNY"}),
                    Some(customer),
                    &mut txn,
                )
                .await
                .expect("申请 2 成功");
            let r2 = Uuid::parse_str(c2["id"].as_str().unwrap()).unwrap();
            svc.approve_refund(tenant, r2, Some(customer), &mut txn)
                .await
                .expect("审批通过");
            let approved_cancel = svc.cancel_refund(tenant, r2, &mut txn).await.expect("approved 撤回应成功");
            let rollback = refund_status(&svc, &mut txn, tenant, r2).await;

            txn.rollback().await.unwrap();
            (pending_cancel, (approved_cancel, rollback, deleted))
        })
        .await;

        assert_eq!(pending_cancel["status"].as_str().unwrap(), "cancelled");
        assert!(approved_cancel.2.is_some(), "pending 撤回应置 deleted_at");
        assert_eq!(approved_cancel.1 .0, "pending", "approved 撤回回退 pending");
        assert!(approved_cancel.1 .1.is_none(), "回退后清审批人");
        assert!(approved_cancel.1 .2.is_none(), "回退后清审批时点");
    }

    /// 空库退款列表：原生 query 空 Vec 不调 `refund_row_to_value`，不传状态/来源/客户过滤，返空 items 与 total 0。
    #[tokio::test]
    async fn list_refunds_empty_returns_zero() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_refund_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .list_refunds(tenant, 1, 20, None, None, None, &mut txn)
                .await
                .expect("空库退款列表");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert!(out["items"].as_array().unwrap().is_empty());
        assert_eq!(out["total"].as_i64().unwrap(), 0);
    }
}
