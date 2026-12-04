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
            "SELECT id, source_type, source_id, amount, currency, status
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
                let updated = sqlx::query(only_own_schema_query!(
                    "finance",
                    "UPDATE finance.erp_refund_records
                     SET status = 'pending', approver_id = NULL, approved_at = NULL,
                         updated_at = NOW()
                     WHERE tenant_id = $1 AND id = $2 AND status = 'approved'
                     RETURNING id"
                ))
                .bind(tenant_id)
                .bind(refund_id)
                .fetch_optional(&mut scope)
                .await?
                .ok_or_else(|| {
                    TopemsError::ValidationFailed("退款单状态已变化，请刷新后重试".to_string())
                })?;
                let _ = updated;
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
