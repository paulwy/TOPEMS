use rust_decimal::Decimal;
use serde_json::{json, Value};
use sqlx::Row;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use crate::modules::collection_status::{normalize_collection_status, CollectionStatus};

use super::erp_ar_ap_status::ErpLedgerStatus;
use super::FinanceService;
use topems_shared_core::error::TopemsError;

/// 从 JSON 数值解析为 Decimal（仅入参解析，落库保持 Decimal 精度）
fn decimal_from_value(v: Option<&Value>) -> Option<Decimal> {
    v.and_then(|v| v.as_f64())
        .and_then(Decimal::from_f64_retain)
}

/// CSV 字段转义：含逗号 / 引号 / 换行时加双引号包裹，引号双写。
fn csv_escape(v: &str) -> String {
    if v.contains(',') || v.contains('"') || v.contains('\n') {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.to_string()
    }
}

/// 由收款总额与已核销累计派生收款状态与剩余额。
/// `剩余 <= 0` → `written_off`；`剩余 > 0` → `partial`（部分核销、剩余待挂）。
/// 剩余钳制到非负，避免浮点/快照误差造成负剩余。
fn derive_collection_state(amount: Decimal, applied: Decimal) -> (&'static str, Decimal) {
    let remaining = (amount - applied).max(Decimal::ZERO);
    let status = if remaining <= Decimal::ZERO {
        CollectionStatus::WrittenOff.as_str()
    } else {
        CollectionStatus::Partial.as_str()
    };
    (status, remaining)
}

impl FinanceService {
    pub async fn list_collections(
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
            "SELECT id, tenant_id, collection_no, customer_id, customer_name, invoice_no, amount, currency, collected_amount, payment_method, COALESCE(status, 'pending') AS status, collection_date, reference_no, remark, receivable_id, COALESCE(applied_amount, 0) AS applied_amount, remaining_amount, created_by, created_at, updated_at FROM finance.erp_collection_records WHERE deleted_at IS NULL AND (tenant_id = $1::uuid)"
                .to_string();
        let mut count_sql =
            "SELECT COUNT(*) FROM finance.erp_collection_records WHERE deleted_at IS NULL AND (tenant_id = $1::uuid)".to_string();

        let mut cond = Vec::new();
        if status.is_some() {
            cond.push("COALESCE(status, 'pending') = $2".to_string());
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
            tracing::warn!(error = %e, "收款单总数统计失败，分页总数按 0 展示");
            0
        });

        let items: Vec<Value> = rows
            .iter()
            .map(|row| {
                let id: Uuid = sqlx::Row::get(row, "id");
                let collection_no: Option<String> = sqlx::Row::try_get(row, "collection_no").ok();
                let customer_name: Option<String> = sqlx::Row::try_get(row, "customer_name").ok();
                let amount: Option<Decimal> = sqlx::Row::try_get(row, "amount").ok();
                let status: Option<String> = sqlx::Row::try_get(row, "status").ok();
                let created_at: Option<chrono::DateTime<chrono::Utc>> =
                    sqlx::Row::try_get(row, "created_at").ok();
                // 列表列里要用收款方式/收款日期/币种等，SQL 已 SELECT，这里补齐
                let customer_id: Option<Uuid> = sqlx::Row::try_get(row, "customer_id").ok();
                let invoice_no: Option<String> = sqlx::Row::try_get(row, "invoice_no").ok();
                let currency: Option<String> = sqlx::Row::try_get(row, "currency").ok();
                let collected_amount: Option<Decimal> =
                    sqlx::Row::try_get(row, "collected_amount").ok();
                let payment_method: Option<String> = sqlx::Row::try_get(row, "payment_method").ok();
                let collection_date: Option<chrono::NaiveDate> =
                    sqlx::Row::try_get(row, "collection_date").ok();
                let reference_no: Option<String> = sqlx::Row::try_get(row, "reference_no").ok();
                let remark: Option<String> = sqlx::Row::try_get(row, "remark").ok();
                let updated_at: Option<chrono::DateTime<chrono::Utc>> =
                    sqlx::Row::try_get(row, "updated_at").ok();
                let receivable_id: Option<Uuid> =
                    sqlx::Row::try_get(row, "receivable_id").ok().flatten();
                let applied_amount: Decimal =
                    sqlx::Row::try_get(row, "applied_amount").unwrap_or(Decimal::ZERO);
                let remaining_amount: Option<Decimal> =
                    sqlx::Row::try_get(row, "remaining_amount").ok();
                // 历史行 remaining 留空时，由服务层按 amount − applied 派生并钳制非负
                let remaining_amount = remaining_amount
                    .or_else(|| amount.map(|a| a - applied_amount))
                    .map(|r| r.max(Decimal::ZERO));
                let unmatched = receivable_id.is_none() && status.as_deref() != Some("written_off");
                json!({
                    "id": id.to_string(),
                    "collection_no": collection_no,
                    "customer_id": customer_id.map(|v| v.to_string()),
                    "customer_name": customer_name,
                    "invoice_no": invoice_no,
                    "amount": amount,
                    "currency": currency,
                    "collected_amount": collected_amount,
                    "applied_amount": applied_amount,
                    "remaining_amount": remaining_amount,
                    "payment_method": payment_method,
                    "collection_date": collection_date.map(|d| d.to_string()),
                    "reference_no": reference_no,
                    "remark": remark,
                    "receivable_id": receivable_id.map(|v| v.to_string()),
                    "unmatched": unmatched,
                    "status": status,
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

    pub async fn get_collection(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;
        let row =
            sqlx::query(only_own_schema_query!("finance", "SELECT id, tenant_id, collection_no, customer_id, customer_name, invoice_no, amount, currency, collected_amount, payment_method, COALESCE(status, 'pending') AS status, collection_date, reference_no, remark, receivable_id, COALESCE(applied_amount, 0) AS applied_amount, remaining_amount, created_by, created_at, updated_at FROM finance.erp_collection_records WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND id = $2"))
                .bind(tenant_id)
                .bind(collection_id)
                .fetch_optional(&mut scope)
                .await?
                .ok_or_else(|| TopemsError::NotFound("收款记录不存在".to_string()))?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let collection_no: Option<String> = sqlx::Row::try_get(&row, "collection_no").ok();
        let customer_name: Option<String> = sqlx::Row::try_get(&row, "customer_name").ok();
        let amount: Option<Decimal> = sqlx::Row::try_get(&row, "amount").ok();
        let status: Option<String> = sqlx::Row::try_get(&row, "status").ok();
        // 编辑弹窗要靠这些字段回填，否则打开后除了金额全是空
        let customer_id: Option<Uuid> = sqlx::Row::try_get(&row, "customer_id").ok();
        let invoice_no: Option<String> = sqlx::Row::try_get(&row, "invoice_no").ok();
        let currency: Option<String> = sqlx::Row::try_get(&row, "currency").ok();
        let collected_amount: Option<Decimal> = sqlx::Row::try_get(&row, "collected_amount").ok();
        let payment_method: Option<String> = sqlx::Row::try_get(&row, "payment_method").ok();
        let collection_date: Option<chrono::NaiveDate> =
            sqlx::Row::try_get(&row, "collection_date").ok();
        let reference_no: Option<String> = sqlx::Row::try_get(&row, "reference_no").ok();
        let remark: Option<String> = sqlx::Row::try_get(&row, "remark").ok();
        let created_at: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::Row::try_get(&row, "created_at").ok();
        let updated_at: Option<chrono::DateTime<chrono::Utc>> =
            sqlx::Row::try_get(&row, "updated_at").ok();
        let receivable_id: Option<Uuid> = sqlx::Row::try_get(&row, "receivable_id").ok().flatten();
        let applied_amount: Decimal =
            sqlx::Row::try_get(&row, "applied_amount").unwrap_or(Decimal::ZERO);
        let remaining_amount: Option<Decimal> = sqlx::Row::try_get(&row, "remaining_amount").ok();
        let remaining_amount = remaining_amount
            .or_else(|| amount.map(|a| a - applied_amount))
            .map(|r| r.max(Decimal::ZERO));
        let unmatched = receivable_id.is_none() && status.as_deref() != Some("written_off");

        // 分摊明细：一对多逐笔载体（B1-S1），详情回传供前端追溯
        let allocations_rows = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT receivable_id, amount, currency, settled_at
             FROM finance.erp_collection_allocations
             WHERE tenant_id = $1 AND collection_id = $2
             ORDER BY settled_at ASC"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .fetch_all(&mut scope)
        .await?;
        let allocations: Vec<Value> = allocations_rows
            .iter()
            .map(|row| {
                let alloc_receivable_id: Option<Uuid> =
                    sqlx::Row::try_get(row, "receivable_id").ok().flatten();
                let alloc_amount: Decimal =
                    sqlx::Row::try_get(row, "amount").unwrap_or(Decimal::ZERO);
                let alloc_currency: Option<String> = sqlx::Row::try_get(row, "currency").ok();
                let settled_at: Option<chrono::DateTime<chrono::Utc>> =
                    sqlx::Row::try_get(row, "settled_at").ok();
                json!({
                    "receivable_id": alloc_receivable_id.map(|v| v.to_string()),
                    "amount": alloc_amount,
                    "currency": alloc_currency,
                    "settled_at": settled_at.map(|d| d.to_rfc3339()),
                })
            })
            .collect();

        Ok(json!({
            "id": id.to_string(),
            "collection_no": collection_no,
            "customer_id": customer_id.map(|v| v.to_string()),
            "customer_name": customer_name,
            "invoice_no": invoice_no,
            "amount": amount,
            "currency": currency,
            "collected_amount": collected_amount,
            "applied_amount": applied_amount,
            "remaining_amount": remaining_amount,
            "payment_method": payment_method,
            "collection_date": collection_date.map(|d| d.to_string()),
            "reference_no": reference_no,
            "remark": remark,
            "receivable_id": receivable_id.map(|v| v.to_string()),
            "allocations": allocations,
            "unmatched": unmatched,
            "status": status,
            "created_at": created_at.map(|d| d.to_rfc3339()),
            "updated_at": updated_at.map(|d| d.to_rfc3339()),
        }))
    }

    pub async fn create_collection(
        &self,
        tenant_id: Uuid,
        req: Value,
        created_by: &str,
        executor: &mut topems_shared_db::scope::ScopedTxn<'_>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let created_by = Uuid::parse_str(created_by)
            .map_err(|_| TopemsError::ValidationFailed("无效的操作人ID".to_string()))?;
        // 兼容前端历史字段名：receipt_no / payer_name / receipt_date / receipt_type / description
        let pick_str = |keys: &[&str]| -> Option<String> {
            keys.iter()
                .find_map(|k| req.get(*k).and_then(|v| v.as_str()))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        let customer_name = pick_str(&["customer_name", "payer_name"]).unwrap_or_default();
        let amount = decimal_from_value(req.get("amount")).unwrap_or(Decimal::ZERO);
        let collection_no = pick_str(&["collection_no", "receipt_no"]).unwrap_or_default();
        if collection_no.is_empty() {
            return Err(TopemsError::ValidationFailed(
                "收款单号不能为空".to_string(),
            ));
        }
        let customer_id = pick_str(&["customer_id"]).and_then(|v| Uuid::parse_str(&v).ok());
        let currency = pick_str(&["currency"]).unwrap_or_else(|| "CNY".to_string());
        let collected_amount = decimal_from_value(req.get("collected_amount"));
        let payment_method = pick_str(&["payment_method", "receipt_type"]);
        let invoice_no = pick_str(&["invoice_no"]);
        let reference_no = pick_str(&["reference_no", "bank_account"]);
        let remark = pick_str(&["remark", "description"]);
        let raw_collection_date =
            pick_str(&["collection_date", "receipt_date"]).unwrap_or_default();
        let collection_date =
            match sqlx::query_scalar::<_, Option<chrono::NaiveDate>>("SELECT NULLIF($1, '')::date")
                .bind(&raw_collection_date)
                .fetch_one(&mut *executor)
                .await
            {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!(error = %e, raw = %raw_collection_date, "收款日期解析失败");
                    return Err(TopemsError::ValidationFailed(format!(
                        "收款日期格式不合法：{raw_collection_date}"
                    )));
                }
            };
        let status = pick_str(&["status"]).unwrap_or_else(|| "pending".to_string());

        let row = sqlx::query(
            only_own_schema_query!("finance", "INSERT INTO finance.erp_collection_records
                (tenant_id, collection_no, customer_id, customer_name, amount, collected_amount, currency,
                 collection_date, payment_method, invoice_no, reference_no, remark, status, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)
             RETURNING id, collection_no, customer_name, amount, status::text AS status, created_at"),
        )
        .bind(tenant_id)
        .bind(collection_no)
        .bind(customer_id)
        .bind(customer_name)
        .bind(amount)
        .bind(collected_amount)
        .bind(currency)
        .bind(collection_date)
        .bind(payment_method)
        .bind(invoice_no.clone())
        .bind(reference_no)
        .bind(remark)
        .bind(status)
        .bind(created_by)
        .fetch_one(&mut *executor)
        .await
        .map_err(|e| {
            if let sqlx::Error::Database(ref dbe) = e {
                if dbe.constraint().is_some_and(|c| c.contains("collection_no")) {
                    return TopemsError::ValidationFailed("收款单号已存在，请更换后重试".to_string());
                }
            }
            TopemsError::from(e)
        })?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let collection_no: String = sqlx::Row::get(&row, "collection_no");
        let customer_name: String = sqlx::Row::get(&row, "customer_name");
        let amount: Decimal = sqlx::Row::get(&row, "amount");
        let status: Option<String> = sqlx::Row::get(&row, "status");

        // P2 收款匹配挂接：按票号（+客户）唯一命中应收才回填 receivable_id；
        // 0 命中 / 多命中（歧义）保持 NULL 落待认领，不补建应收、不按客户名摊派。
        let mut matched_receivable: Option<Uuid> = None;
        let inv_no = invoice_no.filter(|s| !s.is_empty());
        if let Some(inv_no) = inv_no {
            let rows = sqlx::query(only_own_schema_query!(
                "finance",
                "SELECT id, customer_id FROM finance.erp_receivables
                 WHERE tenant_id = $1 AND invoice_no = $2 AND deleted_at IS NULL
                   AND settlement_status <> 'written_off'"
            ))
            .bind(tenant_id)
            .bind(inv_no)
            .fetch_all(&mut *executor)
            .await?;

            // 先落纯数据，脱离 Row 借用；客户二次收敛：双方都带 customer_id 时不符者剔除。
            let candidates: Vec<(Uuid, Option<Uuid>)> = rows
                .iter()
                .map(|row| {
                    let rid: Uuid = sqlx::Row::get(row, "id");
                    let cid: Option<Uuid> = sqlx::Row::try_get(row, "customer_id").ok().flatten();
                    (rid, cid)
                })
                .collect();
            let mut hits =
                candidates
                    .into_iter()
                    .filter(|(_, rec_cid)| match (customer_id, *rec_cid) {
                        (Some(cid), Some(rec_cid)) => cid == rec_cid,
                        _ => true,
                    });
            let first = hits.next();
            let second = hits.next();
            if let (Some((rid, _)), None) = (first, second) {
                sqlx::query(only_own_schema_query!(
                    "finance",
                    "UPDATE finance.erp_collection_records
                     SET receivable_id = $3, updated_at = CURRENT_TIMESTAMP
                     WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL"
                ))
                .bind(tenant_id)
                .bind(id)
                .bind(rid)
                .execute(&mut *executor)
                .await?;
                matched_receivable = Some(rid);
            }
        }
        // 待认领派生标记：未挂接应收且非已核销收款（不扩收款状态枚举）。
        let unmatched = matched_receivable.is_none() && status.as_deref() != Some("written_off");

        Ok(json!({
            "id": id.to_string(),
            "collection_no": collection_no,
            "customer_name": customer_name,
            "amount": amount,
            "status": status,
            "receivable_id": matched_receivable.map(|u| u.to_string()),
            "unmatched": unmatched,
        }))
    }

    pub async fn update_collection(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        req: Value,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let customer_name = req.get("customer_name").and_then(|v| v.as_str());
        let amount = decimal_from_value(req.get("amount"));
        let status = match req
            .get("status")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => match normalize_collection_status(Some(raw)) {
                Some(CollectionStatus::Pending) => Some(CollectionStatus::Pending.as_str()),
                Some(CollectionStatus::Confirmed) => Some(CollectionStatus::Confirmed.as_str()),
                _ => {
                    return Err(TopemsError::ValidationFailed(
                        "status 仅支持 pending/confirmed；核销请走 write-off 接口".to_string(),
                    ))
                }
            },
            None => None,
        };

        let mut scope = self.write_scope(txn).await?;
        let current = sqlx::query_scalar::<_, Option<String>>(only_own_schema_query!(
            "finance",
            "SELECT COALESCE(status, 'pending') FROM finance.erp_collection_records \
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .fetch_optional(&mut scope)
        .await?;
        let current = match current {
            Some(Some(raw)) => raw,
            Some(None) => CollectionStatus::Pending.as_str().to_string(),
            None => return Err(TopemsError::ResourceNotFound("收款记录不存在".to_string())),
        };
        let Some(current_status) = normalize_collection_status(Some(&current)) else {
            return Err(TopemsError::ValidationFailed(
                "收款记录状态不在规范集合内".to_string(),
            ));
        };
        if !current_status.is_editable() {
            return Err(TopemsError::ValidationFailed(
                "收款记录已确认或已核销，不可编辑".to_string(),
            ));
        }

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_collection_records
             SET customer_name = COALESCE($1, customer_name),
                 amount = COALESCE($2, amount),
                 status = COALESCE($3, status),
                 updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $4 AND id = $5 AND deleted_at IS NULL
               AND COALESCE(status, 'pending') = $6
             RETURNING id, collection_no, customer_name, amount, COALESCE(status, 'pending') AS status, updated_at"
        ))
        .bind(customer_name)
        .bind(amount)
        .bind(status)
        .bind(tenant_id)
        .bind(collection_id)
        .bind(current_status.as_str())
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("收款记录状态已变化，请刷新后重试".to_string())
        })?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let collection_no: String = sqlx::Row::get(&row, "collection_no");
        let customer_name: String = sqlx::Row::get(&row, "customer_name");
        let amount: Decimal = sqlx::Row::get(&row, "amount");
        let status: String = sqlx::Row::get(&row, "status");

        scope.commit().await?;

        Ok(json!({
            "id": id.to_string(),
            "collection_no": collection_no,
            "customer_name": customer_name,
            "amount": amount,
            "status": status,
        }))
    }

    pub async fn delete_collection(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(), TopemsError> {
        let mut scope = self.write_scope(txn).await?;
        let current = sqlx::query_scalar::<_, Option<String>>(only_own_schema_query!(
            "finance",
            "SELECT COALESCE(status, 'pending') FROM finance.erp_collection_records \
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .fetch_optional(&mut scope)
        .await?;
        let current = match current {
            Some(Some(raw)) => raw,
            Some(None) => CollectionStatus::Pending.as_str().to_string(),
            None => return Err(TopemsError::ResourceNotFound("收款记录不存在".to_string())),
        };
        let Some(current_status) = normalize_collection_status(Some(&current)) else {
            return Err(TopemsError::ValidationFailed(
                "收款记录状态不在规范集合内".to_string(),
            ));
        };
        if !current_status.is_deletable() {
            return Err(TopemsError::ValidationFailed(
                "收款记录已确认或已核销，不可删除".to_string(),
            ));
        }

        let result = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_collection_records SET deleted_at = NOW() \
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL \
               AND COALESCE(status, 'pending') = $3"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .bind(current_status.as_str())
        .execute(&mut scope)
        .await?;

        if result.rows_affected() == 0 {
            return Err(TopemsError::ValidationFailed(
                "收款记录状态已变化或已删除，请刷新后重试".to_string(),
            ));
        }

        scope.commit().await?;

        Ok(())
    }

    pub async fn write_off_collection(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        receivable_id: Uuid,
        write_off_amount: Decimal,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        if write_off_amount <= Decimal::ZERO {
            return Err(TopemsError::ValidationFailed(
                "核销金额必须大于 0".to_string(),
            ));
        }

        let mut scope = self.write_scope(txn).await?;

        // 锁读收款记录，校验可核销状态并取币种/累计（同事务内防并发重复核销）
        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, collection_no, COALESCE(status, 'pending') AS status, currency,
                    customer_id, customer_name, COALESCE(amount, 0) AS amount,
                    COALESCE(applied_amount, 0) AS applied_amount
             FROM finance.erp_collection_records
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("收款记录不存在、已删除或当前状态不可核销".to_string())
        })?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let status: String = sqlx::Row::get(&row, "status");
        let currency: Option<String> = sqlx::Row::try_get(&row, "currency").ok();
        let customer_id: Option<Uuid> = sqlx::Row::try_get(&row, "customer_id").ok().flatten();
        let customer_name: Option<String> = sqlx::Row::try_get(&row, "customer_name").ok();
        let amount_total: Decimal = sqlx::Row::get(&row, "amount");
        let applied_before: Decimal = sqlx::Row::get(&row, "applied_amount");

        // 幂等：已核销直接返回原结果，不二次累计应收
        if status == CollectionStatus::WrittenOff.as_str() {
            return Ok(json!({
                "id": id.to_string(),
                "status": status,
                "receivable_id": receivable_id.to_string(),
                "write_off_amount": write_off_amount,
                "message": "收款记录已核销，无需重复操作"
            }));
        }

        let can_write_off = CollectionStatus::from_db_str(&status)
            .map(|s| s.can_write_off())
            .unwrap_or(false);
        if !can_write_off {
            return Err(TopemsError::ValidationFailed(
                "收款记录当前状态不可核销".to_string(),
            ));
        }

        // 同事务回写应收台账：客户 / 币种 / 超收 / 并发 / 进度态派生在应收方法内校验
        let receivable = self
            .apply_collection_to_receivable(
                tenant_id,
                receivable_id,
                write_off_amount,
                currency.as_deref(),
                customer_id,
                customer_name.as_deref(),
                &mut scope,
            )
            .await?;

        // S5 分摊明细模型：补写一条核销明细，并累计收款 applied / remaining
        sqlx::query(only_own_schema_query!(
            "finance",
            "INSERT INTO finance.erp_collection_allocations
                (tenant_id, collection_id, receivable_id, amount, currency, settled_at)
             VALUES ($1, $2, $3, $4, $5, CURRENT_TIMESTAMP)"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .bind(receivable_id)
        .bind(write_off_amount)
        .bind(currency.as_deref())
        .execute(&mut scope)
        .await?;

        let new_applied = applied_before + write_off_amount;
        let (_, new_remaining) = derive_collection_state(amount_total, new_applied);

        // 回写收款关联应收、累计列与核销状态（applied 快照防并发）
        let updated = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_collection_records
             SET status = 'written_off', receivable_id = $3,
                 applied_amount = $4, remaining_amount = $5, updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $1 AND id = $2
               AND COALESCE(applied_amount, 0) = $6
               AND COALESCE(status, 'pending') IN ('pending', 'confirmed', 'partial')
               AND deleted_at IS NULL
             RETURNING id, collection_no, COALESCE(status, 'pending') AS status,
                       applied_amount, remaining_amount"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .bind(receivable_id)
        .bind(new_applied)
        .bind(new_remaining)
        .bind(applied_before)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("收款记录状态已变化，请刷新后重试".to_string())
        })?;

        scope.commit().await?;

        let updated_id: Uuid = sqlx::Row::get(&updated, "id");
        let updated_status: String = sqlx::Row::get(&updated, "status");
        let updated_applied: Decimal = sqlx::Row::get(&updated, "applied_amount");
        let updated_remaining: Decimal = sqlx::Row::get(&updated, "remaining_amount");

        Ok(json!({
            "id": updated_id.to_string(),
            "status": updated_status,
            "receivable_id": receivable_id.to_string(),
            "write_off_amount": write_off_amount,
            "applied_amount": updated_applied,
            "remaining_amount": updated_remaining,
            "receivable": receivable,
            "message": "核销成功"
        }))
    }

    /// 确认回款（F-U2，决策 11.2）：复刻旧 `/sales-collections/{id}/confirm` 口径，
    /// 迁入新 collections 服务域。单事务 `FOR UPDATE` 锁回款记录 + 关联发票；
    /// `pending → confirmed` 原子谓词防并发重复确认；回写发票 `paid_amount` 超收封顶。
    /// 终态（confirmed/written_off/partial）锁定，不可重复确认。
    pub async fn confirm_collection(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.write_scope(txn).await?;

        // 锁读回款记录，取金额 / 归一状态 / 关联发票（按发票号文本匹配销售发票）
        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT erc.amount, COALESCE(erc.status, 'pending') AS status,
                    (SELECT si.id FROM finance.sales_invoices si
                     WHERE si.invoice_number = erc.invoice_no AND si.tenant_id = erc.tenant_id) AS invoice_id
             FROM finance.erp_collection_records erc
             WHERE erc.id = $1 AND erc.tenant_id = $2 AND erc.deleted_at IS NULL
             FOR UPDATE"
        ))
        .bind(collection_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("回款记录不存在".to_string()))?;

        let amount: Decimal = sqlx::Row::get(&row, "amount");
        let raw_status: String = sqlx::Row::get(&row, "status");
        let invoice_id: Option<Uuid> = sqlx::Row::try_get(&row, "invoice_id").ok();

        let status = CollectionStatus::from_db_str(&raw_status).ok_or_else(|| {
            TopemsError::ValidationFailed("回款记录状态不在规范集合内".to_string())
        })?;
        if !status.can_confirm() {
            return Err(TopemsError::ValidationFailed(
                "回款记录已确认或已核销，不能再次确认".to_string(),
            ));
        }

        // 原子谓词：并发下另一事务已确认时 rows_affected=0，显式拒绝，不静默成功
        let affected = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_collection_records
             SET status = 'confirmed', confirmed_at = NOW(), updated_at = NOW()
             WHERE id = $1 AND tenant_id = $2
               AND COALESCE(status, 'pending') = 'pending' AND deleted_at IS NULL"
        ))
        .bind(collection_id)
        .bind(tenant_id)
        .execute(&mut scope)
        .await?
        .rows_affected();
        if affected == 0 {
            return Err(TopemsError::ValidationFailed(
                "回款记录已被其他请求确认，请刷新后重试".to_string(),
            ));
        }

        // 回写销售发票：锁发票行，超收封顶（确认额 ≤ total − paid）
        if let Some(inv_id) = invoice_id {
            let inv = sqlx::query(only_own_schema_query!(
                "finance",
                "SELECT total_amount, paid_amount FROM finance.sales_invoices
                 WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL FOR UPDATE"
            ))
            .bind(inv_id)
            .bind(tenant_id)
            .fetch_optional(&mut scope)
            .await?
            .ok_or_else(|| TopemsError::NotFound("关联发票不存在".to_string()))?;
            let total: Decimal = sqlx::Row::get(&inv, "total_amount");
            let paid: Decimal = sqlx::Row::get(&inv, "paid_amount");
            let balance = total - paid;
            if amount > balance {
                return Err(TopemsError::ValidationFailed(format!(
                    "确认金额 {} 超过应收余额 {}，拒绝超收",
                    amount, balance
                )));
            }
            let inv_updated = sqlx::query(only_own_schema_query!(
                "finance",
                "UPDATE finance.sales_invoices
                 SET paid_amount = paid_amount + $3,
                     status = CASE WHEN paid_amount + $3 >= total_amount THEN 'paid' ELSE status END,
                     updated_at = NOW()
                 WHERE id = $1 AND tenant_id = $2 AND status IN ('issued', 'overdue')
                   AND deleted_at IS NULL"
            ))
            .bind(inv_id)
            .bind(tenant_id)
            .bind(amount)
            .execute(&mut scope)
            .await?
            .rows_affected();
            if inv_updated == 0 {
                return Err(TopemsError::ValidationFailed(
                    "仅已开具 / 逾期发票可回款".to_string(),
                ));
            }
        }

        scope.commit().await?;

        Ok(json!({
            "id": collection_id.to_string(),
            "status": "confirmed",
            "amount": amount,
            "invoice_id": invoice_id.map(|id| id.to_string()),
            "message": "回款确认成功"
        }))
    }

    /// 回款分页导出（F-U2，决策 11.3）：复刻旧 `/sales-collections/export` CSV 口径，
    /// 迁到新 collections 服务域；只读查询，不改列表数据口径。
    pub async fn export_collections(
        &self,
        tenant_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<String, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let rows = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT COALESCE(collection_no, '') AS no, COALESCE(customer_name, '') AS cname,
                    CASE WHEN collection_date IS NULL THEN '' ELSE to_char(collection_date, 'YYYY-MM-DD') END AS d,
                    COALESCE(amount, 0)::float8 AS amount, COALESCE(payment_method, '') AS pm, COALESCE(status, '') AS st
             FROM finance.erp_collection_records
             WHERE tenant_id = $1 AND deleted_at IS NULL ORDER BY created_at"
        ))
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await?;

        let mut csv = String::from("回款单号,客户,回款日期,金额,支付方式,状态\n");
        for r in rows {
            csv.push_str(&format!(
                "{},{},{},{},{},{}\n",
                csv_escape(&r.get::<String, _>("no")),
                csv_escape(&r.get::<String, _>("cname")),
                r.get::<String, _>("d"),
                r.get::<Option<f64>, _>("amount").unwrap_or(0.0),
                csv_escape(&r.get::<String, _>("pm")),
                csv_escape(&r.get::<String, _>("st")),
            ));
        }
        Ok(csv)
    }

    /// B2 独立挂接（决策 6）：仅回填 `receivable_id` 建立收款 ↔ 应收关系，
    /// 不累计已收、不置 `written_off`，收款维持 `pending/confirmed`；核销仍走 write-off。
    /// 关系层强校同客户（复用 `assert_same_customer`），币种一致校验留核销事务内。
    /// `written_off` 终态锁定，不可改挂；`pending/confirmed` 允许改挂。
    pub async fn attach_collection(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        receivable_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.write_scope(txn).await?;

        // 锁读收款行：取状态与客户，同事务内防并发改关系
        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, collection_no, COALESCE(status, 'pending') AS status,
                    customer_id, customer_name, receivable_id
             FROM finance.erp_collection_records
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("收款记录不存在、已删除或当前状态不可挂接".to_string())
        })?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let status: String = sqlx::Row::get(&row, "status");
        let col_customer_id: Option<Uuid> = sqlx::Row::try_get(&row, "customer_id").ok().flatten();
        let col_customer_name: Option<String> = sqlx::Row::try_get(&row, "customer_name").ok();
        let current_receivable_id: Option<Uuid> =
            sqlx::Row::try_get(&row, "receivable_id").ok().flatten();

        let can_attach = CollectionStatus::from_db_str(&status)
            .map(|s| s.can_write_off())
            .unwrap_or(false);
        if !can_attach {
            return Err(TopemsError::ValidationFailed(
                "收款记录已核销，终态不可改挂".to_string(),
            ));
        }

        // 幂等：已挂同一应收台账，不重复回填
        if current_receivable_id == Some(receivable_id) {
            return Ok(json!({
                "id": id.to_string(),
                "status": status,
                "receivable_id": receivable_id.to_string(),
                "message": "已挂接该应收台账，无需重复操作"
            }));
        }

        // 锁读应收行：存在、未归档、未闭环
        let rec = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, customer_id, customer_name, status, settlement_status
             FROM finance.erp_receivables
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(receivable_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::NotFound("应收账款不存在".to_string()))?;

        let rec_status: String = sqlx::Row::get(&rec, "status");
        if rec_status == ErpLedgerStatus::Archived.as_str() {
            return Err(TopemsError::ValidationFailed(
                "已归档应收账款不可挂接".to_string(),
            ));
        }
        let rec_settlement: Option<String> = sqlx::Row::try_get(&rec, "settlement_status").ok();
        if rec_settlement.as_deref() == Some("written_off") {
            return Err(TopemsError::ValidationFailed(
                "已闭环应收账款不可挂接".to_string(),
            ));
        }

        // 同客户强校（不校币种）
        let rec_customer_id: Option<Uuid> = sqlx::Row::try_get(&rec, "customer_id").ok().flatten();
        let rec_customer_name: Option<String> = sqlx::Row::try_get(&rec, "customer_name").ok();
        super::assert_same_customer(
            col_customer_id,
            col_customer_name.as_deref(),
            rec_customer_id,
            rec_customer_name.as_deref(),
        )?;

        // 仅回填 receivable_id；不改金额 / 币种 / 收款状态
        let updated = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_collection_records
             SET receivable_id = $3, updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
               AND COALESCE(status, 'pending') IN ('pending', 'confirmed')
             RETURNING id, collection_no, COALESCE(status, 'pending') AS status, receivable_id"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .bind(receivable_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("收款记录状态已变化，请刷新后重试".to_string())
        })?;

        scope.commit().await?;

        let updated_id: Uuid = sqlx::Row::get(&updated, "id");
        let updated_status: String = sqlx::Row::get(&updated, "status");

        Ok(json!({
            "id": updated_id.to_string(),
            "status": updated_status,
            "receivable_id": receivable_id.to_string(),
            "message": "挂接成功"
        }))
    }

    /// B2 解绑（决策 6③）：把收款行的 `receivable_id` 清空回待认领（`unmatched`），
    /// 不改金额 / 币种 / 收款状态；仅 `pending/confirmed` 可解绑，`written_off` 终态锁定。
    /// 挂接阶段不累计应收已收，解绑不回冲应收金额。
    pub async fn detach_collection(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.write_scope(txn).await?;

        // 锁读收款行：取状态与当前挂接关系，同事务内防并发改关系
        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, collection_no, COALESCE(status, 'pending') AS status, receivable_id
             FROM finance.erp_collection_records
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("收款记录不存在、已删除或当前状态不可解绑".to_string())
        })?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let status: String = sqlx::Row::get(&row, "status");
        let current_receivable_id: Option<Uuid> =
            sqlx::Row::try_get(&row, "receivable_id").ok().flatten();

        let can_detach = CollectionStatus::from_db_str(&status)
            .map(|s| s.can_write_off())
            .unwrap_or(false);
        if !can_detach {
            return Err(TopemsError::ValidationFailed(
                "收款记录已核销，终态不可解绑".to_string(),
            ));
        }

        // 幂等：本就未挂接，无需重复解绑
        if current_receivable_id.is_none() {
            return Ok(json!({
                "id": id.to_string(),
                "status": status,
                "receivable_id": Value::Null,
                "message": "当前未挂接应收台账，无需解绑"
            }));
        }

        // 仅清空 receivable_id；不改金额 / 币种 / 收款状态
        let updated = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_collection_records
             SET receivable_id = NULL, updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
               AND COALESCE(status, 'pending') IN ('pending', 'confirmed')
             RETURNING id, collection_no, COALESCE(status, 'pending') AS status, receivable_id"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("收款记录状态已变化，请刷新后重试".to_string())
        })?;

        scope.commit().await?;

        let updated_id: Uuid = sqlx::Row::get(&updated, "id");
        let updated_status: String = sqlx::Row::get(&updated, "status");

        Ok(json!({
            "id": updated_id.to_string(),
            "status": updated_status,
            "receivable_id": Value::Null,
            "message": "解绑成功"
        }))
    }

    /// B1-S1/S2 一对多分摊：把收款的一部分核销到指定应收，写分摊明细并累计收款/应收。
    /// 同一收款可分次挂不同应收，剩余逐笔递减；同一收款对同一应收重复分摊判重拒绝（不双算）。
    pub async fn allocate_collection(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        receivable_id: Uuid,
        amount: Decimal,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        if amount <= Decimal::ZERO {
            return Err(TopemsError::ValidationFailed(
                "分摊金额必须大于 0".to_string(),
            ));
        }
        let mut scope = self.write_scope(txn).await?;

        // 锁读收款：取总额/已核销累计/币种/客户/状态，同事务内防并发重复分摊
        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, collection_no, COALESCE(amount, 0) AS amount,
                    COALESCE(applied_amount, 0) AS applied_amount, currency,
                    customer_id, customer_name, COALESCE(status, 'pending') AS status, receivable_id
             FROM finance.erp_collection_records
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("收款记录不存在、已删除或当前状态不可分摊".to_string())
        })?;

        let status: String = sqlx::Row::get(&row, "status");
        let can_allocate = CollectionStatus::from_db_str(&status)
            .map(|s| s.can_write_off())
            .unwrap_or(false);
        if !can_allocate {
            return Err(TopemsError::ValidationFailed(
                "收款记录已核销，终态不可再分摊".to_string(),
            ));
        }

        let amount_total: Decimal = sqlx::Row::get(&row, "amount");
        let applied_before: Decimal = sqlx::Row::get(&row, "applied_amount");
        let currency: Option<String> = sqlx::Row::try_get(&row, "currency").ok();
        let col_customer_id: Option<Uuid> = sqlx::Row::try_get(&row, "customer_id").ok().flatten();
        let col_customer_name: Option<String> = sqlx::Row::try_get(&row, "customer_name").ok();

        let remaining = amount_total - applied_before;
        if amount > remaining {
            return Err(TopemsError::ValidationFailed(format!(
                "分摊金额超出收款剩余 ¥{}，超出部分需转预收或退款",
                remaining
            )));
        }

        // S2 判重：同一收款对同一应收已有分摊明细则拒绝（口径定为拒绝，避免双算）。
        let dup = sqlx::query_scalar::<_, i64>(only_own_schema_query!(
            "finance",
            "SELECT COUNT(*) FROM finance.erp_collection_allocations
             WHERE tenant_id = $1 AND collection_id = $2 AND receivable_id = $3"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .bind(receivable_id)
        .fetch_one(&mut scope)
        .await?;
        if dup > 0 {
            return Err(TopemsError::ValidationFailed(
                "该收款已分摊到此应收，请勿重复分摊".to_string(),
            ));
        }

        // 应收累计：同客户强校 / 币种一致 / 应收余额 / 并发快照在应收方法内校验
        let receivable = self
            .apply_collection_to_receivable(
                tenant_id,
                receivable_id,
                amount,
                currency.as_deref(),
                col_customer_id,
                col_customer_name.as_deref(),
                &mut scope,
            )
            .await?;

        // 写分摊明细行
        sqlx::query(only_own_schema_query!(
            "finance",
            "INSERT INTO finance.erp_collection_allocations
                (tenant_id, collection_id, receivable_id, amount, currency, settled_at)
             VALUES ($1, $2, $3, $4, $5, CURRENT_TIMESTAMP)"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .bind(receivable_id)
        .bind(amount)
        .bind(currency.as_deref())
        .execute(&mut scope)
        .await?;

        // 收款累计 + 派生剩余/状态（快照防并发）
        let new_applied = applied_before + amount;
        let (new_status, new_remaining) = derive_collection_state(amount_total, new_applied);
        let updated = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_collection_records
             SET applied_amount = $3, remaining_amount = $4, status = $5,
                 receivable_id = COALESCE(receivable_id, $6),
                 updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $1 AND id = $2
               AND COALESCE(applied_amount, 0) = $7 AND deleted_at IS NULL
             RETURNING id, applied_amount, remaining_amount, COALESCE(status,'pending') AS status"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .bind(new_applied)
        .bind(new_remaining)
        .bind(new_status)
        .bind(receivable_id)
        .bind(applied_before)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("收款记录状态已变化，请刷新后重试".to_string())
        })?;

        scope.commit().await?;

        let updated_id: Uuid = sqlx::Row::get(&updated, "id");
        let updated_status: String = sqlx::Row::get(&updated, "status");
        let updated_applied: Decimal = sqlx::Row::get(&updated, "applied_amount");
        let updated_remaining: Decimal = sqlx::Row::get(&updated, "remaining_amount");

        Ok(json!({
            "id": updated_id.to_string(),
            "status": updated_status,
            "applied_amount": updated_applied,
            "remaining_amount": updated_remaining,
            "receivable_id": receivable_id.to_string(),
            "receivable": receivable,
            "message": "分摊成功"
        }))
    }

    /// B1-S3 收款剩余转预收：分摊后仍有剩余且无可抵应收时，把剩余额登记为客户预收台账，
    /// 收款结清（applied=amount、remaining=0、written_off）；不跨客户摊派、不造负应收。
    pub async fn convert_collection_to_prepayment(
        &self,
        tenant_id: Uuid,
        collection_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.write_scope(txn).await?;

        let row = sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT id, collection_no, COALESCE(amount, 0) AS amount,
                    COALESCE(applied_amount, 0) AS applied_amount, currency,
                    customer_id, customer_name, COALESCE(status, 'pending') AS status
             FROM finance.erp_collection_records
             WHERE tenant_id = $1 AND id = $2 AND deleted_at IS NULL
             FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::ValidationFailed("收款记录不存在或已删除".to_string()))?;

        let id: Uuid = sqlx::Row::get(&row, "id");
        let status: String = sqlx::Row::get(&row, "status");
        let can_convert = CollectionStatus::from_db_str(&status)
            .map(|s| s.can_write_off())
            .unwrap_or(false);
        if !can_convert {
            return Err(TopemsError::ValidationFailed(
                "收款记录已核销，终态不可转预收".to_string(),
            ));
        }

        let amount_total: Decimal = sqlx::Row::get(&row, "amount");
        let applied_before: Decimal = sqlx::Row::get(&row, "applied_amount");
        let currency: Option<String> = sqlx::Row::try_get(&row, "currency").ok();
        let customer_id: Option<Uuid> = sqlx::Row::try_get(&row, "customer_id").ok().flatten();
        let customer_name: Option<String> = sqlx::Row::try_get(&row, "customer_name").ok();

        let remaining = amount_total - applied_before;
        if remaining <= Decimal::ZERO {
            return Err(TopemsError::ValidationFailed(
                "收款无剩余金额，无需转预收".to_string(),
            ));
        }

        // 写预收台账：余额=剩余，溯源来源收款
        let prep = sqlx::query(only_own_schema_query!(
            "finance",
            "INSERT INTO finance.erp_customer_prepayments
                (tenant_id, customer_id, customer_name, currency, amount, balance, status, source_collection_id, remark)
             VALUES ($1, $2, $3, $4, $5, $6, 'open', $7, '由收款剩余结转')
             RETURNING id, balance, status"
        ))
        .bind(tenant_id)
        .bind(customer_id)
        .bind(customer_name)
        .bind(currency.as_deref())
        .bind(remaining)
        .bind(remaining)
        .bind(id)
        .fetch_one(&mut scope)
        .await?;

        // 收款结清：applied=amount、remaining=0、written_off（快照防并发）
        let updated = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.erp_collection_records
             SET applied_amount = $3, remaining_amount = 0, status = 'written_off',
                 updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $1 AND id = $2 AND COALESCE(applied_amount, 0) = $4 AND deleted_at IS NULL
             RETURNING id, applied_amount, remaining_amount"
        ))
        .bind(tenant_id)
        .bind(collection_id)
        .bind(amount_total)
        .bind(applied_before)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("收款记录状态已变化，请刷新后重试".to_string())
        })?;

        scope.commit().await?;

        let prep_id: Uuid = sqlx::Row::get(&prep, "id");
        let prep_balance: Decimal = sqlx::Row::get(&prep, "balance");
        let prep_status: String = sqlx::Row::get(&prep, "status");
        let updated_applied: Decimal = sqlx::Row::get(&updated, "applied_amount");
        let updated_remaining: Decimal = sqlx::Row::get(&updated, "remaining_amount");

        Ok(json!({
            "collection_id": id.to_string(),
            "prepayment_id": prep_id.to_string(),
            "balance": prep_balance,
            "status": prep_status,
            "applied_amount": updated_applied,
            "remaining_amount": updated_remaining,
            "message": "剩余已结转预收"
        }))
    }

    pub async fn batch_write_off(
        &self,
        tenant_id: Uuid,
        items: Vec<Value>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Value, TopemsError> {
        let mut results = Vec::new();
        let mut success_count = 0;
        let mut fail_count = 0;

        for item in items {
            let collection_id_str = item
                .get("collection_id")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let receivable_id_str = item
                .get("receivable_id")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let amount = decimal_from_value(item.get("amount")).unwrap_or(Decimal::ZERO);

            match (
                Uuid::parse_str(collection_id_str),
                Uuid::parse_str(receivable_id_str),
            ) {
                (Ok(cid), Ok(rid)) => {
                    match self
                        .write_off_collection(tenant_id, cid, rid, amount, txn)
                        .await
                    {
                        Ok(data) => {
                            success_count += 1;
                            results.push(json!({
                                "success": true,
                                "collection_id": cid.to_string(),
                                "data": data
                            }));
                        }
                        Err(e) => {
                            fail_count += 1;
                            results.push(json!({
                                "success": false,
                                "collection_id": cid.to_string(),
                                "error": e.to_string()
                            }));
                        }
                    }
                }
                _ => {
                    fail_count += 1;
                    results.push(json!({
                        "success": false,
                        "error": "无效的ID格式"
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
mod b3_collection_tests {
    use super::*;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};

    topems_test_support::sqlx_dsn_guard!();

    async fn ensure_tables(pool: &sqlx::PgPool) {
        let _fixture_guard = topems_test_support::fixture_lock().lock().await;
        sqlx::query("CREATE SCHEMA IF NOT EXISTS finance")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            r#"CREATE TABLE IF NOT EXISTS finance.erp_receivables (
                id UUID PRIMARY KEY DEFAULT gen_random_uuid(), tenant_id UUID, customer_id UUID, customer_name TEXT,
                invoice_no TEXT, amount NUMERIC, received_amount NUMERIC DEFAULT 0,
                status TEXT DEFAULT 'active', settlement_status TEXT NOT NULL DEFAULT 'unpaid',
                deleted_at TIMESTAMPTZ, created_at TIMESTAMPTZ DEFAULT NOW(),
                updated_at TIMESTAMPTZ DEFAULT NOW()
            )"#,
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
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS receivable_no TEXT",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS invoice_date TIMESTAMPTZ",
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
        sqlx::query("ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS currency TEXT")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS description TEXT",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("ALTER TABLE finance.erp_receivables ADD COLUMN IF NOT EXISTS created_by UUID")
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            r#"CREATE TABLE IF NOT EXISTS finance.erp_collection_records (
                id UUID PRIMARY KEY DEFAULT gen_random_uuid(), tenant_id UUID, collection_no TEXT, customer_id UUID,
                customer_name TEXT, amount NUMERIC, collected_amount NUMERIC, currency TEXT,
                collection_date DATE, payment_method TEXT, invoice_no TEXT, reference_no TEXT,
                remark TEXT, status TEXT, receivable_id UUID, applied_amount NUMERIC DEFAULT 0,
                remaining_amount NUMERIC, created_by UUID,
                created_at TIMESTAMPTZ DEFAULT NOW(), updated_at TIMESTAMPTZ DEFAULT NOW()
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
        invoice_no: &str,
        customer_id: Option<Uuid>,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query(
            r#"INSERT INTO finance.erp_receivables
               (id, tenant_id, customer_id, customer_name, invoice_no, amount, settlement_status)
               VALUES ($1,$2,$3,'测试客户',$4,100,'unpaid')"#,
        )
        .bind(rid)
        .bind(tenant)
        .bind(customer_id)
        .bind(invoice_no)
        .execute(&mut sys)
        .await
        .expect("应收插入");
        sys.commit().await.expect("应收提交");
    }

    /// S2 唯一命中：票号+客户唯一匹配，收款回填 receivable_id，非待认领。
    #[tokio::test]
    async fn collection_matches_unique_receivable() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_receivable(&db, tenant, rid, "INV-UNIQUE", Some(cid)).await;
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();
        let req = json!({
            "collection_no": format!("COL-{}", Uuid::new_v4()),
            "customer_id": cid.to_string(),
            "customer_name": "测试客户",
            "amount": "100",
            "invoice_no": "INV-UNIQUE",
            "currency": "CNY"
        });

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                svc.create_collection(tenant, req, &actor, &mut scope)
                    .await
                    .expect("收款创建成功")
            };
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(
            out["receivable_id"].as_str().unwrap(),
            rid.to_string(),
            "唯一命中应挂接应收"
        );
        assert!(!out["unmatched"].as_bool().unwrap());
    }

    /// S2 多命中歧义：同票号两条应收，不摊派、保持待认领。
    #[tokio::test]
    async fn collection_leaves_unmatched_on_ambiguity() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        seed_receivable(
            &Db::new(pool.clone(), "finance, public, shared"),
            tenant,
            Uuid::new_v4(),
            "INV-DUP",
            None,
        )
        .await;
        seed_receivable(
            &Db::new(pool.clone(), "finance, public, shared"),
            tenant,
            Uuid::new_v4(),
            "INV-DUP",
            None,
        )
        .await;
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();
        let req = json!({
            "collection_no": format!("COL-{}", Uuid::new_v4()),
            "customer_name": "测试客户",
            "amount": "100",
            "invoice_no": "INV-DUP",
            "currency": "CNY"
        });

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                svc.create_collection(tenant, req, &actor, &mut scope)
                    .await
                    .expect("收款创建成功")
            };
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert!(out["receivable_id"].is_null(), "歧义命中不挂接");
        assert!(out["unmatched"].as_bool().unwrap());
    }

    /// S2 无命中：票号无对应应收，落待认领，不补建应收。
    #[tokio::test]
    async fn collection_unmatched_when_no_hit() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();
        let req = json!({
            "collection_no": format!("COL-{}", Uuid::new_v4()),
            "customer_name": "测试客户",
            "amount": "100",
            "invoice_no": "INV-NONE",
            "currency": "CNY"
        });

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                svc.create_collection(tenant, req, &actor, &mut scope)
                    .await
                    .expect("收款创建成功")
            };
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert!(out["receivable_id"].is_null(), "无命中不挂接");
        assert!(out["unmatched"].as_bool().unwrap());
    }

    /// P3 契约：收款列表回传挂接应收 ID 与待认领标记，供前端区分已挂接 / 待认领。
    #[tokio::test]
    async fn collection_list_returns_receivable_link() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_receivable(&db, tenant, rid, "INV-LINK", Some(cid)).await;
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();
        let req = json!({
            "collection_no": format!("COL-{}", Uuid::new_v4()),
            "customer_id": cid.to_string(),
            "customer_name": "测试客户",
            "amount": "100",
            "invoice_no": "INV-LINK",
            "currency": "CNY"
        });

        let list = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                svc.create_collection(tenant, req, &actor, &mut scope)
                    .await
                    .expect("收款创建成功");
            }
            let list = svc
                .list_collections(tenant, 1, 50, None, None, &mut txn)
                .await
                .expect("收款列表");
            txn.rollback().await.unwrap();
            list
        })
        .await;

        let items = list["items"].as_array().unwrap();
        let first = &items[0];
        assert_eq!(
            first["receivable_id"].as_str().unwrap(),
            rid.to_string(),
            "列表回传挂接应收"
        );
        assert!(!first["unmatched"].as_bool().unwrap());
    }
}

#[cfg(test)]
mod b1_collection_state_tests {
    use super::*;

    fn dec(v: i64) -> Decimal {
        Decimal::new(v, 0)
    }

    #[test]
    fn remaining_partial_when_under_allocated() {
        let (status, remaining) = derive_collection_state(dec(100), dec(60));
        assert_eq!(status, "partial");
        assert_eq!(remaining, dec(40));
    }

    #[test]
    fn written_off_when_fully_allocated() {
        let (status, remaining) = derive_collection_state(dec(100), dec(100));
        assert_eq!(status, "written_off");
        assert_eq!(remaining, Decimal::ZERO);
    }

    #[test]
    fn remaining_clamped_non_negative_on_overrun() {
        // 超收在服务层已被拦截；这里只校验派生边界：剩余钳制到非负。
        let (status, remaining) = derive_collection_state(dec(100), dec(120));
        assert_eq!(status, "written_off");
        assert_eq!(remaining, Decimal::ZERO);
    }

    #[test]
    fn remaining_full_when_nothing_allocated() {
        let (status, remaining) = derive_collection_state(dec(100), dec(0));
        assert_eq!(status, "partial");
        assert_eq!(remaining, dec(100));
    }
}

#[cfg(test)]
mod b1_allocation_db_tests {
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
            r#"CREATE TABLE IF NOT EXISTS finance.erp_collection_records (
                id UUID PRIMARY KEY DEFAULT gen_random_uuid(), tenant_id UUID, collection_no TEXT, customer_id UUID,
                customer_name TEXT, amount NUMERIC, collected_amount NUMERIC, currency TEXT,
                collection_date DATE, payment_method TEXT, invoice_no TEXT, reference_no TEXT,
                remark TEXT, status TEXT, receivable_id UUID, applied_amount NUMERIC DEFAULT 0,
                remaining_amount NUMERIC, created_by UUID, deleted_at TIMESTAMPTZ,
                created_at TIMESTAMPTZ DEFAULT NOW(), updated_at TIMESTAMPTZ DEFAULT NOW()
            )"#,
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            r#"CREATE TABLE IF NOT EXISTS finance.erp_collection_allocations (
                id UUID PRIMARY KEY DEFAULT gen_random_uuid(), tenant_id UUID, collection_id UUID,
                receivable_id UUID, amount NUMERIC NOT NULL, currency TEXT,
                settled_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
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
            r#"CREATE TABLE IF NOT EXISTS finance.sales_invoices (
                id UUID PRIMARY KEY DEFAULT gen_random_uuid(), tenant_id UUID, invoice_number TEXT,
                customer_id UUID, customer_name TEXT, total_amount NUMERIC, paid_amount NUMERIC DEFAULT 0,
                status TEXT, deleted_at TIMESTAMPTZ,
                created_at TIMESTAMPTZ DEFAULT NOW(), updated_at TIMESTAMPTZ DEFAULT NOW()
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

    async fn seed_collection(
        db: &Db,
        tenant: Uuid,
        cid: Uuid,
        customer_id: Option<Uuid>,
        customer_name: &str,
        amount: Decimal,
        currency: &str,
        status: &str,
        applied: Decimal,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query(
            r#"INSERT INTO finance.erp_collection_records
               (id, tenant_id, collection_no, customer_id, customer_name, amount, currency,
                status, applied_amount, remaining_amount)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)"#,
        )
        .bind(cid)
        .bind(tenant)
        .bind(format!("COL-{}", &cid.to_string()[..8]))
        .bind(customer_id)
        .bind(customer_name)
        .bind(amount)
        .bind(currency)
        .bind(status)
        .bind(applied)
        .bind(amount - applied)
        .execute(&mut sys)
        .await
        .expect("测试收款插入");
        sys.commit().await.expect("测试收款提交");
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

    /// T1：一笔收款分两笔应收，明细两行；收款 applied/remaining 与两笔应收 received 勾稽一致。
    #[tokio::test]
    async fn allocate_two_receivables_reconcile() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let ccol = Uuid::new_v4();
        let r1 = Uuid::new_v4();
        let r2 = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            ccol,
            Some(customer),
            "测试客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            r1,
            Some(customer),
            "测试客户",
            Decimal::new(60, 0),
            "CNY",
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            r2,
            Some(customer),
            "测试客户",
            Decimal::new(60, 0),
            "CNY",
        )
        .await;
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let (out1, out2, alloc_count) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out1 = svc
                .allocate_collection(tenant, ccol, r1, Decimal::new(40, 0), &mut txn)
                .await
                .expect("分摊 R1 应成功");
            let out2 = svc
                .allocate_collection(tenant, ccol, r2, Decimal::new(40, 0), &mut txn)
                .await
                .expect("分摊 R2 应成功");
            let alloc_count = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM finance.erp_collection_allocations WHERE tenant_id = $1 AND collection_id = $2",
                )
                .bind(tenant)
                .bind(ccol)
                .fetch_one(&mut scope)
                .await
                .unwrap()
            };
            txn.rollback().await.unwrap();
            (out1, out2, alloc_count)
        })
        .await;

        assert_eq!(alloc_count, 2, "一对多分摊应落两行明细");
        assert_eq!(
            out1["receivable"]["received_amount"].as_str().unwrap(),
            "40"
        );
        assert_eq!(
            out2["receivable"]["received_amount"].as_str().unwrap(),
            "40"
        );
        assert_eq!(out2["applied_amount"].as_str().unwrap(), "80");
        assert_eq!(out2["remaining_amount"].as_str().unwrap(), "20");
        assert_eq!(out2["status"].as_str().unwrap(), "partial");
    }

    /// T3：分摊额超出收款剩余应整体拒绝，收款累计与应收已收均不变化。
    #[tokio::test]
    async fn allocate_over_remaining_rejected_rolls_back() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let ccol = Uuid::new_v4();
        let r1 = Uuid::new_v4();
        let r2 = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            ccol,
            Some(customer),
            "测试客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            r1,
            Some(customer),
            "测试客户",
            Decimal::new(100, 0),
            "CNY",
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            r2,
            Some(customer),
            "测试客户",
            Decimal::new(60, 0),
            "CNY",
        )
        .await;
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let (first, err) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let first = svc
                .allocate_collection(tenant, ccol, r1, Decimal::new(70, 0), &mut txn)
                .await
                .expect("首笔分摊应成功");
            let err = svc
                .allocate_collection(tenant, ccol, r2, Decimal::new(40, 0), &mut txn)
                .await
                .expect_err("超出剩余必须被拒绝");
            txn.rollback().await.unwrap();
            (first, err)
        })
        .await;

        let msg = err.to_string();
        assert!(msg.contains("超出收款剩余"), "错误应指明超收款剩余：{msg}");
        assert_eq!(first["applied_amount"].as_str().unwrap(), "70");
    }

    /// T5：收款剩余结转预收，预收余额=剩余并溯源收款，收款结清置 written_off、剩余 0。
    #[tokio::test]
    async fn convert_remaining_to_prepayment() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let ccol = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            ccol,
            Some(customer),
            "测试客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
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
                .convert_collection_to_prepayment(tenant, ccol, &mut txn)
                .await
                .expect("剩余转预收应成功");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(out["balance"].as_str().unwrap(), "100");
        assert_eq!(out["status"].as_str().unwrap(), "open");
        assert_eq!(out["applied_amount"].as_str().unwrap(), "100");
        assert_eq!(out["remaining_amount"].as_str().unwrap(), "0");
    }

    /// T7a：同一收款对同一应收重复分摊判重拒绝，不双算，明细仍一行。
    #[tokio::test]
    async fn duplicate_allocation_to_same_receivable_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let ccol = Uuid::new_v4();
        let r1 = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            ccol,
            Some(customer),
            "测试客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            r1,
            Some(customer),
            "测试客户",
            Decimal::new(60, 0),
            "CNY",
        )
        .await;
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let (err, alloc_count) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.allocate_collection(tenant, ccol, r1, Decimal::new(30, 0), &mut txn)
                .await
                .expect("首笔分摊应成功");
            let err = svc
                .allocate_collection(tenant, ccol, r1, Decimal::new(30, 0), &mut txn)
                .await
                .expect_err("重复分摊必须被拒绝");
            let alloc_count = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM finance.erp_collection_allocations WHERE tenant_id = $1 AND collection_id = $2",
                )
                .bind(tenant)
                .bind(ccol)
                .fetch_one(&mut scope)
                .await
                .unwrap()
            };
            txn.rollback().await.unwrap();
            (err, alloc_count)
        })
        .await;

        let msg = err.to_string();
        assert!(msg.contains("重复分摊"), "错误应指明重复分摊：{msg}");
        assert_eq!(alloc_count, 1, "重复分摊不得落第二行明细");
    }

    /// T7b：已核销（written_off）终态收款不可再分摊。
    #[tokio::test]
    async fn written_off_collection_reallocate_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let ccol = Uuid::new_v4();
        let r1 = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            ccol,
            Some(customer),
            "测试客户",
            Decimal::new(100, 0),
            "CNY",
            "written_off",
            Decimal::new(100, 0),
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            r1,
            Some(customer),
            "测试客户",
            Decimal::new(60, 0),
            "CNY",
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
                .allocate_collection(tenant, ccol, r1, Decimal::new(10, 0), &mut txn)
                .await
                .expect_err("终态收款必须被拒绝");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(err.to_string().contains("已核销"), "终态锁定：{}", err);
    }

    /// T8：历史 written_off 行无明细、剩余 0，读取不补造明细、不重算应收。
    #[tokio::test]
    async fn historical_written_off_row_keeps_zero_without_allocation() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let ccol = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            ccol,
            None,
            "历史客户",
            Decimal::new(100, 0),
            "CNY",
            "written_off",
            Decimal::new(100, 0),
        )
        .await;
        let svc = test_service(db);
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let (detail, alloc_count) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let detail = svc
                .get_collection(tenant, ccol, &mut txn)
                .await
                .expect("历史收款读取应成功");
            let alloc_count = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                sqlx::query_scalar::<_, i64>(
                    "SELECT COUNT(*) FROM finance.erp_collection_allocations WHERE tenant_id = $1 AND collection_id = $2",
                )
                .bind(tenant)
                .bind(ccol)
                .fetch_one(&mut scope)
                .await
                .unwrap()
            };
            txn.rollback().await.unwrap();
            (detail, alloc_count)
        })
        .await;

        assert_eq!(detail["remaining_amount"].as_str().unwrap(), "0");
        assert_eq!(alloc_count, 0, "历史已核销行不补造明细");
        assert!(detail["allocations"].as_array().unwrap().is_empty());
    }

    /// C1-收款：收款 `applied_amount` / 应收 `received_amount` 并发分摊竞态压测。
    ///
    /// 多事务并发竞争同一收款 / 应收：FOR UPDATE 行锁串行化，叠加收款已分摊、
    /// 应收已收快照条件兜底。断言终态不变量——无超收、无双算、无负余额；
    /// 超额或快照冲突的事务必须失败回滚。
    #[tokio::test]
    async fn concurrent_allocate_no_overdraw_no_double_count() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let ccol = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            ccol,
            Some(customer),
            "并发客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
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

        // 5 并发各分摊 30（合计 150 > 收款/应收 100）；超额与快照冲突事务必须失败回滚。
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
                        .allocate_collection(tenant, ccol, rid, amount, &mut txn)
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
        let (applied, remaining): (Decimal, Option<Decimal>) = sqlx::query_as(
            "SELECT COALESCE(applied_amount, 0), remaining_amount FROM finance.erp_collection_records WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant)
        .bind(ccol)
        .fetch_one(&mut sys)
        .await
        .expect("收款终态查询");
        let received: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(received_amount, 0) FROM finance.erp_receivables WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant)
        .bind(rid)
        .fetch_one(&mut sys)
        .await
        .expect("应收终态查询");
        let alloc_sum: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(SUM(amount), 0) FROM finance.erp_collection_allocations WHERE tenant_id = $1 AND collection_id = $2",
        )
        .bind(tenant)
        .bind(ccol)
        .fetch_one(&mut sys)
        .await
        .expect("分摊明细汇总");
        sys.rollback().await.expect("系统查询回滚");

        let principal = Decimal::new(100, 0);
        assert!(
            applied >= Decimal::ZERO && applied <= principal,
            "收款已分摊不得超收: {applied}"
        );
        assert!(
            received >= Decimal::ZERO && received <= principal,
            "应收已收不得超收: {received}"
        );
        assert_eq!(
            alloc_sum, applied,
            "分摊明细合计必须等于收款已分摊额（无双算）"
        );
        assert_eq!(received, alloc_sum, "应收已收必须与分摊明细一致");
        if let Some(rem) = remaining {
            assert_eq!(rem, principal - applied, "收款剩余必须等于总额减已分摊");
        }

        // 清理本租户并发测试数据
        let mut cleanup = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.erp_collection_allocations WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理分摊明细");
        sqlx::query("DELETE FROM finance.erp_collection_records WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理收款");
        sqlx::query("DELETE FROM finance.erp_receivables WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理应收");
        cleanup.commit().await.expect("清理提交");
    }

    /// 种子一张销售发票（confirm 回写 paid_amount 的关联对象）。
    async fn seed_invoice(
        db: &Db,
        tenant: Uuid,
        inv_id: Uuid,
        number: &str,
        customer_id: Option<Uuid>,
        total: Decimal,
        paid: Decimal,
        status: &str,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query(
            r#"INSERT INTO finance.sales_invoices
               (id, tenant_id, invoice_number, customer_id, total_amount, paid_amount, status)
               VALUES ($1,$2,$3,$4,$5,$6,$7)"#,
        )
        .bind(inv_id)
        .bind(tenant)
        .bind(number)
        .bind(customer_id)
        .bind(total)
        .bind(paid)
        .bind(status)
        .execute(&mut sys)
        .await
        .expect("测试发票插入");
        sys.commit().await.expect("发票种子提交");
    }

    /// 种子一笔关联发票号的收款（invoice_no 参与发票匹配）。
    #[allow(clippy::too_many_arguments)]
    async fn seed_collection_with_invoice(
        db: &Db,
        tenant: Uuid,
        cid: Uuid,
        customer_id: Option<Uuid>,
        customer_name: &str,
        amount: Decimal,
        currency: &str,
        status: &str,
        invoice_no: Option<&str>,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query(
            r#"INSERT INTO finance.erp_collection_records
               (id, tenant_id, collection_no, customer_id, customer_name, amount, currency,
                status, invoice_no, applied_amount, remaining_amount)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,0,$10)"#,
        )
        .bind(cid)
        .bind(tenant)
        .bind(format!("COL-{}", &cid.to_string()[..8]))
        .bind(customer_id)
        .bind(customer_name)
        .bind(amount)
        .bind(currency)
        .bind(status)
        .bind(invoice_no)
        .bind(amount)
        .execute(&mut sys)
        .await
        .expect("测试收款插入");
        sys.commit().await.expect("收款种子提交");
    }

    async fn cleanup_confirm(db: &Db, tenant: Uuid) {
        let mut cleanup = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.sales_invoices WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理发票");
        sqlx::query("DELETE FROM finance.erp_collection_records WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理收款");
        cleanup.commit().await.expect("清理提交");
    }

    /// confirm：pending 部分回款 → confirmed，发票 paid_amount 累加，未足额仍 issued。
    #[tokio::test]
    async fn confirm_pending_partial_writes_paid_amount_keeps_issued() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let inv = Uuid::new_v4();
        let inv_no = format!("INV-{}", &inv.to_string()[..8]);
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_invoice(
            &db,
            tenant,
            inv,
            &inv_no,
            Some(Uuid::new_v4()),
            Decimal::new(100, 0),
            Decimal::ZERO,
            "issued",
        )
        .await;
        seed_collection_with_invoice(
            &db,
            tenant,
            cid,
            Some(Uuid::new_v4()),
            "部分回款客户",
            Decimal::new(60, 0),
            "CNY",
            "pending",
            Some(&inv_no),
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.confirm_collection(tenant, cid, &mut txn)
                .await
                .expect("部分回款确认应成功");
            txn.commit().await.unwrap();
        })
        .await;

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let status: String = sqlx::query_scalar(
            "SELECT COALESCE(status, '') FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款状态查询");
        let (paid, inv_status): (Decimal, String) = sqlx::query_as(
            "SELECT paid_amount, COALESCE(status, '') FROM finance.sales_invoices WHERE id = $1",
        )
        .bind(inv)
        .fetch_one(&mut sys)
        .await
        .expect("发票回写查询");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(status, "confirmed", "部分回款后收款应置 confirmed");
        assert_eq!(paid, Decimal::new(60, 0), "发票已收应累加 60");
        assert_eq!(inv_status, "issued", "未足额发票仍保持 issued");
        cleanup_confirm(&db, tenant).await;
    }

    /// confirm：pending 足额回款 → 发票置 paid。
    #[tokio::test]
    async fn confirm_pending_full_pays_invoice_to_paid() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let inv = Uuid::new_v4();
        let inv_no = format!("INV-{}", &inv.to_string()[..8]);
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_invoice(
            &db,
            tenant,
            inv,
            &inv_no,
            Some(Uuid::new_v4()),
            Decimal::new(100, 0),
            Decimal::ZERO,
            "issued",
        )
        .await;
        seed_collection_with_invoice(
            &db,
            tenant,
            cid,
            Some(Uuid::new_v4()),
            "足额回款客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Some(&inv_no),
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.confirm_collection(tenant, cid, &mut txn)
                .await
                .expect("足额回款确认应成功");
            txn.commit().await.unwrap();
        })
        .await;

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (paid, inv_status): (Decimal, String) = sqlx::query_as(
            "SELECT paid_amount, COALESCE(status, '') FROM finance.sales_invoices WHERE id = $1",
        )
        .bind(inv)
        .fetch_one(&mut sys)
        .await
        .expect("发票终态查询");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(paid, Decimal::new(100, 0), "足额回款后发票已收应等于总额");
        assert_eq!(inv_status, "paid", "足额发票应置 paid");
        cleanup_confirm(&db, tenant).await;
    }

    /// confirm：已确认收款重复确认拒绝，发票不二次回写。
    #[tokio::test]
    async fn confirm_already_confirmed_rejected_without_invoice_write() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let inv = Uuid::new_v4();
        let inv_no = format!("INV-{}", &inv.to_string()[..8]);
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_invoice(
            &db,
            tenant,
            inv,
            &inv_no,
            Some(Uuid::new_v4()),
            Decimal::new(100, 0),
            Decimal::ZERO,
            "issued",
        )
        .await;
        seed_collection_with_invoice(
            &db,
            tenant,
            cid,
            Some(Uuid::new_v4()),
            "重复确认客户",
            Decimal::new(60, 0),
            "CNY",
            "confirmed",
            Some(&inv_no),
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let result = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let r = svc.confirm_collection(tenant, cid, &mut txn).await;
            txn.rollback().await.unwrap();
            r
        })
        .await;
        assert!(result.is_err(), "已确认收款不得再次确认");

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let paid: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(paid_amount, 0) FROM finance.sales_invoices WHERE id = $1",
        )
        .bind(inv)
        .fetch_one(&mut sys)
        .await
        .expect("发票已收查询");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(paid, Decimal::ZERO, "重复确认拒绝时发票不得回写");
        cleanup_confirm(&db, tenant).await;
    }

    /// confirm：确认额超过发票余额拒绝超收，收款与发票一并回滚。
    #[tokio::test]
    async fn confirm_over_invoice_balance_rejected_rolls_back() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let inv = Uuid::new_v4();
        let inv_no = format!("INV-{}", &inv.to_string()[..8]);
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_invoice(
            &db,
            tenant,
            inv,
            &inv_no,
            Some(Uuid::new_v4()),
            Decimal::new(100, 0),
            Decimal::ZERO,
            "issued",
        )
        .await;
        seed_collection_with_invoice(
            &db,
            tenant,
            cid,
            Some(Uuid::new_v4()),
            "超收客户",
            Decimal::new(120, 0),
            "CNY",
            "pending",
            Some(&inv_no),
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let result = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let r = svc.confirm_collection(tenant, cid, &mut txn).await;
            txn.rollback().await.unwrap();
            r
        })
        .await;
        assert!(result.is_err(), "超过发票余额应拒绝超收");

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let status: String = sqlx::query_scalar(
            "SELECT COALESCE(status, '') FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款终态查询");
        let paid: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(paid_amount, 0) FROM finance.sales_invoices WHERE id = $1",
        )
        .bind(inv)
        .fetch_one(&mut sys)
        .await
        .expect("发票已收查询");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(status, "pending", "超收拒绝后收款仍为 pending");
        assert_eq!(paid, Decimal::ZERO, "超收拒绝后发票已收保持 0");
        cleanup_confirm(&db, tenant).await;
    }

    /// confirm：发票非 issued/overdue（draft）拒绝回款，状态与已收不变。
    #[tokio::test]
    async fn confirm_invoice_draft_status_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let inv = Uuid::new_v4();
        let inv_no = format!("INV-{}", &inv.to_string()[..8]);
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_invoice(
            &db,
            tenant,
            inv,
            &inv_no,
            Some(Uuid::new_v4()),
            Decimal::new(100, 0),
            Decimal::ZERO,
            "draft",
        )
        .await;
        seed_collection_with_invoice(
            &db,
            tenant,
            cid,
            Some(Uuid::new_v4()),
            "草稿发票客户",
            Decimal::new(40, 0),
            "CNY",
            "pending",
            Some(&inv_no),
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let result = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let r = svc.confirm_collection(tenant, cid, &mut txn).await;
            txn.rollback().await.unwrap();
            r
        })
        .await;
        assert!(result.is_err(), "草稿发票不应允许回款确认");

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let paid: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(paid_amount, 0) FROM finance.sales_invoices WHERE id = $1",
        )
        .bind(inv)
        .fetch_one(&mut sys)
        .await
        .expect("发票已收查询");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(paid, Decimal::ZERO, "草稿发票拒绝时不得回写已收");
        cleanup_confirm(&db, tenant).await;
    }

    /// confirm：收款无匹配发票（invoice_no 为空）→ 只置 confirmed，不回写任何发票。
    #[tokio::test]
    async fn confirm_without_matching_invoice_only_marks_confirmed() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection_with_invoice(
            &db,
            tenant,
            cid,
            Some(Uuid::new_v4()),
            "无票回款客户",
            Decimal::new(50, 0),
            "CNY",
            "pending",
            None,
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.confirm_collection(tenant, cid, &mut txn)
                .await
                .expect("无票回款确认应成功");
            txn.commit().await.unwrap();
        })
        .await;

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let status: String = sqlx::query_scalar(
            "SELECT COALESCE(status, '') FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款状态查询");
        let inv_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM finance.sales_invoices WHERE tenant_id = $1")
                .bind(tenant)
                .fetch_one(&mut sys)
                .await
                .expect("发票计数查询");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(status, "confirmed", "无票回款仍应置 confirmed");
        assert_eq!(inv_count, 0, "无票回款不应生成或回写发票");
        cleanup_confirm(&db, tenant).await;
    }

    /// 种子一笔可带挂接关系（receivable_id）的收款；用于 detach 前置与 attach 幂等前置。
    #[allow(clippy::too_many_arguments)]
    async fn seed_collection_with_link(
        db: &Db,
        tenant: Uuid,
        cid: Uuid,
        customer_id: Option<Uuid>,
        customer_name: &str,
        amount: Decimal,
        currency: &str,
        status: &str,
        receivable_id: Option<Uuid>,
    ) {
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query(
            r#"INSERT INTO finance.erp_collection_records
               (id, tenant_id, collection_no, customer_id, customer_name, amount, currency,
                status, receivable_id, applied_amount, remaining_amount)
               VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,0,$10)"#,
        )
        .bind(cid)
        .bind(tenant)
        .bind(format!("COL-{}", &cid.to_string()[..8]))
        .bind(customer_id)
        .bind(customer_name)
        .bind(amount)
        .bind(currency)
        .bind(status)
        .bind(receivable_id)
        .bind(amount)
        .execute(&mut sys)
        .await
        .expect("测试收款插入");
        sys.commit().await.expect("收款种子提交");
    }

    async fn cleanup_attach(db: &Db, tenant: Uuid) {
        let mut cleanup = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.erp_collection_records WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理收款");
        sqlx::query("DELETE FROM finance.erp_receivables WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理应收");
        cleanup.commit().await.expect("清理提交");
    }

    /// B2 attach：pending 收款挂同客户活跃应收，仅回填 receivable_id；
    /// 收款状态/金额不变，应收已收不累计（纯登记，不走核销）。
    #[tokio::test]
    async fn attach_pending_links_receivable_no_amount_change() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            cid,
            Some(customer),
            "挂接客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            rid,
            Some(customer),
            "挂接客户",
            Decimal::new(100, 0),
            "CNY",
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
                .attach_collection(tenant, cid, rid, &mut txn)
                .await
                .expect("挂接应成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(out["receivable_id"].as_str().unwrap(), rid.to_string());
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (linked, status, amount): (Option<Uuid>, String, Decimal) = sqlx::query_as(
            "SELECT receivable_id, COALESCE(status, 'pending'), amount FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款挂接核查");
        let received: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(received_amount, 0) FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(rid)
        .fetch_one(&mut sys)
        .await
        .expect("应收已收核查");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(linked, Some(rid), "收款应回填该应收台账");
        assert_eq!(status, "pending", "纯登记不改收款状态");
        assert_eq!(amount, Decimal::new(100, 0), "纯登记不改收款金额");
        assert_eq!(received, Decimal::ZERO, "挂接不累计应收已收");
        cleanup_attach(&db, tenant).await;
    }

    /// B2 attach：已挂同一应收台账，重复挂接幂等返回，不重复回填、不改状态。
    #[tokio::test]
    async fn attach_idempotent_same_receivable() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_receivable(
            &db,
            tenant,
            rid,
            Some(customer),
            "幂等客户",
            Decimal::new(100, 0),
            "CNY",
        )
        .await;
        seed_collection_with_link(
            &db,
            tenant,
            cid,
            Some(customer),
            "幂等客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Some(rid),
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
                .attach_collection(tenant, cid, rid, &mut txn)
                .await
                .expect("重复挂同一应收应幂等成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert!(
            out["message"].as_str().unwrap().contains("无需重复操作"),
            "幂等分支应提示无需重复操作: {}",
            out["message"]
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let linked: Option<Uuid> = sqlx::query_scalar(
            "SELECT receivable_id FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款挂接核查");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(linked, Some(rid), "挂接关系保持不变");
        cleanup_attach(&db, tenant).await;
    }

    /// B2 attach：收款与应收客户不一致，强校拒绝；收款未挂接、应收已收不变。
    #[tokio::test]
    async fn attach_cross_customer_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let ca = Uuid::new_v4();
        let cb = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            cid,
            Some(ca),
            "客户甲",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            rid,
            Some(cb),
            "客户乙",
            Decimal::new(100, 0),
            "CNY",
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .attach_collection(tenant, cid, rid, &mut txn)
                .await
                .expect_err("跨客户挂接必须被拒绝");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("客户不一致"),
            "错误应指明客户不一致: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let linked: Option<Uuid> = sqlx::query_scalar(
            "SELECT receivable_id FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款挂接核查");
        let received: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(received_amount, 0) FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(rid)
        .fetch_one(&mut sys)
        .await
        .expect("应收已收核查");
        sys.rollback().await.expect("查询回滚");

        assert!(linked.is_none(), "跨客户拒绝后收款不得挂接");
        assert_eq!(received, Decimal::ZERO, "跨客户拒绝后应收已收不变");
        cleanup_attach(&db, tenant).await;
    }

    /// B2 attach：已核销(written_off)收款终态锁定，拒绝改挂；挂接关系不变。
    #[tokio::test]
    async fn attach_written_off_collection_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            cid,
            Some(customer),
            "终态客户",
            Decimal::new(100, 0),
            "CNY",
            "written_off",
            Decimal::new(100, 0),
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            rid,
            Some(customer),
            "终态客户",
            Decimal::new(100, 0),
            "CNY",
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .attach_collection(tenant, cid, rid, &mut txn)
                .await
                .expect_err("已核销收款必须拒绝改挂");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("终态不可改挂"),
            "错误应指明终态锁定: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let linked: Option<Uuid> = sqlx::query_scalar(
            "SELECT receivable_id FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款挂接核查");
        sys.rollback().await.expect("查询回滚");
        assert!(linked.is_none(), "终态收款拒绝后不得挂接");
        cleanup_attach(&db, tenant).await;
    }

    /// B2 attach：应收已闭环(written_off)，拒绝挂接；收款未挂接。
    #[tokio::test]
    async fn attach_closed_receivable_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            cid,
            Some(customer),
            "闭环客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            rid,
            Some(customer),
            "闭环客户",
            Decimal::new(100, 0),
            "CNY",
        )
        .await;
        // 应收置为已闭环
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query(
            "UPDATE finance.erp_receivables SET settlement_status = 'written_off' WHERE id = $1",
        )
        .bind(rid)
        .execute(&mut sys)
        .await
        .expect("应收闭环置位");
        sys.commit().await.expect("闭环置位提交");

        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .attach_collection(tenant, cid, rid, &mut txn)
                .await
                .expect_err("闭环应收必须拒绝挂接");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("已闭环应收账款"),
            "错误应指明应收已闭环: {err}"
        );
        let mut chk = db.scope_system().await.expect("核查作用域开启");
        let linked: Option<Uuid> = sqlx::query_scalar(
            "SELECT receivable_id FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut chk)
        .await
        .expect("收款挂接核查");
        chk.rollback().await.expect("查询回滚");
        assert!(linked.is_none(), "闭环应收拒绝后收款不得挂接");
        cleanup_attach(&db, tenant).await;
    }

    /// B2 detach：已挂接收款解绑，receivable_id 清空回待认领；状态/金额不变，应收已收不回冲。
    #[tokio::test]
    async fn detach_linked_collection_clears_receivable_id() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_receivable(
            &db,
            tenant,
            rid,
            Some(customer),
            "解绑客户",
            Decimal::new(100, 0),
            "CNY",
        )
        .await;
        seed_collection_with_link(
            &db,
            tenant,
            cid,
            Some(customer),
            "解绑客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Some(rid),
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
                .detach_collection(tenant, cid, &mut txn)
                .await
                .expect("解绑应成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert!(out["message"].as_str().unwrap().contains("解绑成功"));
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (linked, status, amount): (Option<Uuid>, String, Decimal) = sqlx::query_as(
            "SELECT receivable_id, COALESCE(status, 'pending'), amount FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款解绑核查");
        let received: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(received_amount, 0) FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(rid)
        .fetch_one(&mut sys)
        .await
        .expect("应收已收核查");
        sys.rollback().await.expect("查询回滚");

        assert!(linked.is_none(), "解绑后 receivable_id 应清空");
        assert_eq!(status, "pending", "解绑不改收款状态");
        assert_eq!(amount, Decimal::new(100, 0), "解绑不改收款金额");
        assert_eq!(received, Decimal::ZERO, "解绑不回冲应收已收");
        cleanup_attach(&db, tenant).await;
    }

    /// B2 detach：本就未挂接，幂等返回，不产生写。
    #[tokio::test]
    async fn detach_idempotent_unlinked() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            cid,
            Some(customer),
            "未挂接客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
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
                .detach_collection(tenant, cid, &mut txn)
                .await
                .expect("未挂接解绑应幂等成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert!(
            out["message"].as_str().unwrap().contains("无需解绑"),
            "幂等分支应提示无需解绑: {}",
            out["message"]
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let linked: Option<Uuid> = sqlx::query_scalar(
            "SELECT receivable_id FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款挂接核查");
        sys.rollback().await.expect("查询回滚");
        assert!(linked.is_none(), "未挂接保持 NULL");
        cleanup_attach(&db, tenant).await;
    }

    /// B2 detach：已核销(written_off)收款终态锁定，拒绝解绑。
    #[tokio::test]
    async fn detach_written_off_collection_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_receivable(
            &db,
            tenant,
            rid,
            Some(customer),
            "终态客户",
            Decimal::new(100, 0),
            "CNY",
        )
        .await;
        seed_collection_with_link(
            &db,
            tenant,
            cid,
            Some(customer),
            "终态客户",
            Decimal::new(100, 0),
            "CNY",
            "written_off",
            Some(rid),
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .detach_collection(tenant, cid, &mut txn)
                .await
                .expect_err("已核销收款必须拒绝解绑");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("终态不可解绑"),
            "错误应指明终态锁定: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let linked: Option<Uuid> = sqlx::query_scalar(
            "SELECT receivable_id FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款挂接核查");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(linked, Some(rid), "终态收款拒绝后挂接关系保持");
        cleanup_attach(&db, tenant).await;
    }

    async fn cleanup_write_off(db: &Db, tenant: Uuid) {
        let mut cleanup = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.erp_collection_allocations WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理核销明细");
        sqlx::query("DELETE FROM finance.erp_collection_records WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理收款");
        sqlx::query("DELETE FROM finance.erp_receivables WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理应收");
        cleanup.commit().await.expect("清理提交");
    }

    /// write_off：足额核销 → 收款置 written_off、挂应收、累计 applied/剩余 0；
    /// 应收已收累计至全额置 paid；落一条核销明细。
    #[tokio::test]
    async fn write_off_full_settles_collection_and_receivable() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            cid,
            Some(customer),
            "核销客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            rid,
            Some(customer),
            "核销客户",
            Decimal::new(100, 0),
            "CNY",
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
                .write_off_collection(tenant, cid, rid, Decimal::new(100, 0), &mut txn)
                .await
                .expect("足额核销应成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(out["status"].as_str().unwrap(), "written_off");
        assert_eq!(out["applied_amount"].as_str().unwrap(), "100");
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (status, applied, remaining, linked): (String, Decimal, Decimal, Option<Uuid>) = sqlx::query_as(
            "SELECT COALESCE(status,'pending'), COALESCE(applied_amount,0), COALESCE(remaining_amount,0), receivable_id FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款核销核查");
        let (received, settlement): (Decimal, String) = sqlx::query_as(
            "SELECT COALESCE(received_amount,0), COALESCE(settlement_status,'unpaid') FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(rid)
        .fetch_one(&mut sys)
        .await
        .expect("应收核销核查");
        let alloc_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.erp_collection_allocations WHERE tenant_id = $1 AND collection_id = $2",
        )
        .bind(tenant)
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("核销明细计数");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(status, "written_off", "足额核销后收款应置 written_off");
        assert_eq!(applied, Decimal::new(100, 0), "收款已核销累计 100");
        assert_eq!(remaining, Decimal::ZERO, "收款剩余应为 0");
        assert_eq!(linked, Some(rid), "核销后收款挂接该应收");
        assert_eq!(received, Decimal::new(100, 0), "应收已收累计 100");
        assert_eq!(settlement, "paid", "足额应收应置 paid");
        assert_eq!(alloc_count, 1, "应落一条核销明细");
        cleanup_write_off(&db, tenant).await;
    }

    /// write_off：已核销(written_off)收款幂等返回，不二次累计应收、不增明细。
    #[tokio::test]
    async fn write_off_idempotent_already_written_off() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            cid,
            Some(customer),
            "幂等客户",
            Decimal::new(100, 0),
            "CNY",
            "written_off",
            Decimal::new(100, 0),
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            rid,
            Some(customer),
            "幂等客户",
            Decimal::new(100, 0),
            "CNY",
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
                .write_off_collection(tenant, cid, rid, Decimal::new(40, 0), &mut txn)
                .await
                .expect("已核销重复核销应幂等成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert!(
            out["message"].as_str().unwrap().contains("无需重复操作"),
            "幂等分支应提示无需重复操作: {}",
            out["message"]
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let received: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(received_amount,0) FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(rid)
        .fetch_one(&mut sys)
        .await
        .expect("应收已收核查");
        let alloc_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.erp_collection_allocations WHERE tenant_id = $1 AND collection_id = $2",
        )
        .bind(tenant)
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("核销明细计数");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(received, Decimal::ZERO, "幂等分支不得二次累计应收");
        assert_eq!(alloc_count, 0, "幂等分支不得新增核销明细");
        cleanup_write_off(&db, tenant).await;
    }

    /// write_off：核销额超出应收余额，整体拒绝；收款累计/应收已收/明细均不变。
    #[tokio::test]
    async fn write_off_over_receivable_balance_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            cid,
            Some(customer),
            "超余额客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            rid,
            Some(customer),
            "超余额客户",
            Decimal::new(60, 0),
            "CNY",
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .write_off_collection(tenant, cid, rid, Decimal::new(80, 0), &mut txn)
                .await
                .expect_err("超应收余额必须被拒绝");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("超出应收余额"),
            "错误应指明超应收余额: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (applied, status): (Decimal, String) = sqlx::query_as(
            "SELECT COALESCE(applied_amount,0), COALESCE(status,'pending') FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款核查");
        let received: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(received_amount,0) FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(rid)
        .fetch_one(&mut sys)
        .await
        .expect("应收已收核查");
        let alloc_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.erp_collection_allocations WHERE tenant_id = $1 AND collection_id = $2",
        )
        .bind(tenant)
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("核销明细计数");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(applied, Decimal::ZERO, "拒绝后收款累计不变");
        assert_eq!(status, "pending", "拒绝后收款状态不变");
        assert_eq!(received, Decimal::ZERO, "拒绝后应收已收不变");
        assert_eq!(alloc_count, 0, "拒绝后不得落核销明细");
        cleanup_write_off(&db, tenant).await;
    }

    /// write_off：收款与应收客户不一致，强校拒绝；台账与明细均不变。
    #[tokio::test]
    async fn write_off_cross_customer_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let ca = Uuid::new_v4();
        let cb = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            cid,
            Some(ca),
            "客户甲",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            rid,
            Some(cb),
            "客户乙",
            Decimal::new(100, 0),
            "CNY",
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .write_off_collection(tenant, cid, rid, Decimal::new(50, 0), &mut txn)
                .await
                .expect_err("跨客户核销必须被拒绝");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("客户不一致"),
            "错误应指明客户不一致: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let applied: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(applied_amount,0) FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款累计核查");
        let received: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(received_amount,0) FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(rid)
        .fetch_one(&mut sys)
        .await
        .expect("应收已收核查");
        let alloc_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.erp_collection_allocations WHERE tenant_id = $1 AND collection_id = $2",
        )
        .bind(tenant)
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("核销明细计数");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(applied, Decimal::ZERO, "拒绝后收款累计不变");
        assert_eq!(received, Decimal::ZERO, "拒绝后应收已收不变");
        assert_eq!(alloc_count, 0, "拒绝后不得落核销明细");
        cleanup_write_off(&db, tenant).await;
    }

    /// write_off：收款与应收币种不一致，拒绝核销；台账与明细均不变。
    #[tokio::test]
    async fn write_off_currency_mismatch_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let cid = Uuid::new_v4();
        let rid = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            cid,
            Some(customer),
            "币种客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            rid,
            Some(customer),
            "币种客户",
            Decimal::new(100, 0),
            "USD",
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .write_off_collection(tenant, cid, rid, Decimal::new(50, 0), &mut txn)
                .await
                .expect_err("币种不符核销必须被拒绝");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("币种不一致"),
            "错误应指明币种不一致: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let applied: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(applied_amount,0) FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("收款累计核查");
        let received: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(received_amount,0) FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(rid)
        .fetch_one(&mut sys)
        .await
        .expect("应收已收核查");
        let alloc_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.erp_collection_allocations WHERE tenant_id = $1 AND collection_id = $2",
        )
        .bind(tenant)
        .bind(cid)
        .fetch_one(&mut sys)
        .await
        .expect("核销明细计数");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(applied, Decimal::ZERO, "拒绝后收款累计不变");
        assert_eq!(received, Decimal::ZERO, "拒绝后应收已收不变");
        assert_eq!(alloc_count, 0, "拒绝后不得落核销明细");
        cleanup_write_off(&db, tenant).await;
    }

    /// batch_write_off：混合成功/失败逐项计数；成功笔累计落明细，失败笔不双算。
    #[tokio::test]
    async fn batch_write_off_mixed_success_and_fail() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let c1 = Uuid::new_v4();
        let c2 = Uuid::new_v4();
        let r1 = Uuid::new_v4();
        let r2 = Uuid::new_v4();
        let ca = Uuid::new_v4();
        let cb = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        // 成功笔：同客户同币种
        seed_collection(
            &db,
            tenant,
            c1,
            Some(ca),
            "批量客户甲",
            Decimal::new(60, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            r1,
            Some(ca),
            "批量客户甲",
            Decimal::new(60, 0),
            "CNY",
        )
        .await;
        // 失败笔：跨客户
        seed_collection(
            &db,
            tenant,
            c2,
            Some(ca),
            "批量客户甲",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        seed_receivable(
            &db,
            tenant,
            r2,
            Some(cb),
            "批量客户乙",
            Decimal::new(100, 0),
            "CNY",
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let items = vec![
            json!({"collection_id": c1.to_string(), "receivable_id": r1.to_string(), "amount": 60}),
            json!({"collection_id": c2.to_string(), "receivable_id": r2.to_string(), "amount": 50}),
        ];
        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .batch_write_off(tenant, items, &mut txn)
                .await
                .expect("批量核销应返回逐项结果");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(out["success_count"].as_i64().unwrap(), 1, "成功笔应为 1");
        assert_eq!(out["fail_count"].as_i64().unwrap(), 1, "失败笔应为 1");
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let received1: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(received_amount,0) FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(r1)
        .fetch_one(&mut sys)
        .await
        .expect("成功应收已收核查");
        let received2: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(received_amount,0) FROM finance.erp_receivables WHERE id = $1",
        )
        .bind(r2)
        .fetch_one(&mut sys)
        .await
        .expect("失败应收已收核查");
        let status2: String = sqlx::query_scalar(
            "SELECT COALESCE(status,'pending') FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(c2)
        .fetch_one(&mut sys)
        .await
        .expect("失败收款状态核查");
        let alloc_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.erp_collection_allocations WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("核销明细计数");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(received1, Decimal::new(60, 0), "成功应收已收累计 60");
        assert_eq!(received2, Decimal::ZERO, "失败应收已收不变");
        assert_eq!(status2, "pending", "失败收款状态不变");
        assert_eq!(alloc_count, 1, "仅成功笔落一条明细");
        cleanup_write_off(&db, tenant).await;
    }

    async fn cleanup_convert(db: &Db, tenant: Uuid) {
        let mut cleanup = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.erp_customer_prepayments WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理预收");
        sqlx::query("DELETE FROM finance.erp_collection_records WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理收款");
        cleanup.commit().await.expect("清理提交");
    }

    /// convert：收款剩余结转预收，预收台账落库余额=剩余、溯源来源收款、open；
    /// 收款结清置 written_off、剩余 0。
    #[tokio::test]
    async fn convert_success_creates_prepayment_traceable_to_collection() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let ccol = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            ccol,
            Some(customer),
            "结转客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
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
                .convert_collection_to_prepayment(tenant, ccol, &mut txn)
                .await
                .expect("剩余转预收应成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(out["balance"].as_str().unwrap(), "100");
        assert_eq!(out["status"].as_str().unwrap(), "open");
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (balance, prep_status, source): (Decimal, String, Option<Uuid>) = sqlx::query_as(
            "SELECT balance, COALESCE(status,'open'), source_collection_id FROM finance.erp_customer_prepayments WHERE tenant_id = $1 AND source_collection_id = $2",
        )
        .bind(tenant)
        .bind(ccol)
        .fetch_one(&mut sys)
        .await
        .expect("预收台账核查");
        let (status, applied, remaining): (String, Decimal, Decimal) = sqlx::query_as(
            "SELECT COALESCE(status,'pending'), COALESCE(applied_amount,0), COALESCE(remaining_amount,0) FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(ccol)
        .fetch_one(&mut sys)
        .await
        .expect("收款终态核查");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(balance, Decimal::new(100, 0), "预收余额应=收款剩余 100");
        assert_eq!(prep_status, "open", "新建预收应为 open");
        assert_eq!(source, Some(ccol), "预收应溯源来源收款");
        assert_eq!(status, "written_off", "结转后收款结清置 written_off");
        assert_eq!(applied, Decimal::new(100, 0), "收款已分摊累计全额");
        assert_eq!(remaining, Decimal::ZERO, "收款剩余应为 0");
        cleanup_convert(&db, tenant).await;
    }

    /// convert：收款无剩余金额（remaining=0），拒绝结转；不写预收台账。
    #[tokio::test]
    async fn convert_no_remaining_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let ccol = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            ccol,
            Some(customer),
            "无剩余客户",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::new(100, 0),
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .convert_collection_to_prepayment(tenant, ccol, &mut txn)
                .await
                .expect_err("无剩余金额必须被拒绝");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("无剩余金额"),
            "错误应指明无剩余金额: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let prep_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.erp_customer_prepayments WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("预收计数");
        let status: String = sqlx::query_scalar(
            "SELECT COALESCE(status,'pending') FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(ccol)
        .fetch_one(&mut sys)
        .await
        .expect("收款状态核查");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(prep_count, 0, "拒绝后不得新建预收台账");
        assert_eq!(status, "pending", "拒绝后收款状态不变");
        cleanup_convert(&db, tenant).await;
    }

    /// convert：已核销(written_off)收款终态锁定，拒绝结转预收。
    #[tokio::test]
    async fn convert_written_off_collection_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let ccol = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            ccol,
            Some(customer),
            "终态客户",
            Decimal::new(100, 0),
            "CNY",
            "written_off",
            Decimal::new(100, 0),
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .convert_collection_to_prepayment(tenant, ccol, &mut txn)
                .await
                .expect_err("已核销收款必须拒绝结转");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("终态不可转预收"),
            "错误应指明终态锁定: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let prep_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.erp_customer_prepayments WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("预收计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(prep_count, 0, "拒绝后不得新建预收台账");
        cleanup_convert(&db, tenant).await;
    }

    async fn cleanup_collection(db: &Db, tenant: Uuid) {
        let mut cleanup = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.erp_collection_records WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut cleanup)
            .await
            .expect("清理收款");
        cleanup.commit().await.expect("清理提交");
    }

    /// CRUD：pending 收款可更名/改金额/置 confirmed，字段回写。
    #[tokio::test]
    async fn update_collection_pending_editable() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let ccol = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            ccol,
            Some(customer),
            "旧收款",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.update_collection(
                tenant,
                ccol,
                json!({"customer_name": "更名收款", "amount": 120, "status": "confirmed"}),
                &mut txn,
            )
            .await
            .expect("pending 收款应可编辑");
            txn.commit().await.unwrap();
        })
        .await;

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (name, amount, status): (String, Decimal, String) = sqlx::query_as(
            "SELECT customer_name, amount, COALESCE(status,'pending') FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(ccol)
        .fetch_one(&mut sys)
        .await
        .expect("收款编辑核查");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(name, "更名收款");
        assert_eq!(amount, Decimal::new(120, 0));
        assert_eq!(status, "confirmed", "可置 confirmed");
        cleanup_collection(&db, tenant).await;
    }

    /// CRUD：confirmed 收款终态锁定，拒绝编辑；字段保持不变。
    #[tokio::test]
    async fn update_collection_confirmed_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let ccol = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            ccol,
            Some(customer),
            "已确认",
            Decimal::new(100, 0),
            "CNY",
            "confirmed",
            Decimal::ZERO,
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .update_collection(tenant, ccol, json!({"customer_name": "试图更名"}), &mut txn)
                .await
                .expect_err("confirmed 收款必须拒绝编辑");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("不可编辑"),
            "错误应指明不可编辑: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let name: String = sqlx::query_scalar(
            "SELECT customer_name FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(ccol)
        .fetch_one(&mut sys)
        .await
        .expect("收款字段核查");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(name, "已确认", "拒绝后字段不变");
        cleanup_collection(&db, tenant).await;
    }

    /// CRUD：status 非法值（written_off 等）拒绝，仅支持 pending/confirmed。
    #[tokio::test]
    async fn update_collection_invalid_status_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let ccol = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            ccol,
            Some(customer),
            "待改状态",
            Decimal::new(100, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .update_collection(tenant, ccol, json!({"status": "written_off"}), &mut txn)
                .await
                .expect_err("非法状态必须拒绝");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("仅支持 pending/confirmed"),
            "错误应指明合法状态集合: {err}"
        );
        cleanup_collection(&db, tenant).await;
    }

    /// CRUD：pending 收款可软删；confirmed 收款拒绝删除。
    #[tokio::test]
    async fn delete_collection_pending_soft_deletes_and_confirmed_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_b1_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let pending = Uuid::new_v4();
        let confirmed = Uuid::new_v4();
        let customer = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        seed_collection(
            &db,
            tenant,
            pending,
            Some(customer),
            "待删收款",
            Decimal::new(60, 0),
            "CNY",
            "pending",
            Decimal::ZERO,
        )
        .await;
        seed_collection(
            &db,
            tenant,
            confirmed,
            Some(customer),
            "已确认收款",
            Decimal::new(60, 0),
            "CNY",
            "confirmed",
            Decimal::ZERO,
        )
        .await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.delete_collection(tenant, pending, &mut txn)
                .await
                .expect("pending 收款软删应成功");
            txn.commit().await.unwrap();
        })
        .await;

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .delete_collection(tenant, confirmed, &mut txn)
                .await
                .expect_err("confirmed 收款必须拒绝删除");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("不可删除"),
            "错误应指明不可删除: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let pending_deleted: bool = sqlx::query_scalar(
            "SELECT deleted_at IS NOT NULL FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(pending)
        .fetch_one(&mut sys)
        .await
        .expect("pending 收款删除核查");
        let confirmed_deleted: bool = sqlx::query_scalar(
            "SELECT deleted_at IS NOT NULL FROM finance.erp_collection_records WHERE id = $1",
        )
        .bind(confirmed)
        .fetch_one(&mut sys)
        .await
        .expect("confirmed 收款删除核查");
        sys.rollback().await.expect("查询回滚");

        assert!(pending_deleted, "pending 收款应已软删");
        assert!(!confirmed_deleted, "confirmed 收款不应被删除");
        cleanup_collection(&db, tenant).await;
    }

    /// create：无发票号收款登记落库 pending，客户名/金额/单号回写，已分摊 0、未挂应收。
    #[tokio::test]
    async fn create_collection_persists_pending_with_initial_amounts() {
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
        let actor = Uuid::new_v4().to_string();
        let collection_no = format!("COL-{}", &Uuid::new_v4().to_string()[..8]);
        let req = json!({
            "collection_no": collection_no,
            "customer_id": customer.to_string(),
            "customer_name": "登记客户",
            "amount": 60,
            "currency": "CNY"
        });

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                svc.create_collection(tenant, req, &actor, &mut scope)
                    .await
                    .expect("收款登记应成功")
            };
            txn.commit().await.unwrap();
            out
        })
        .await;

        let new_id = Uuid::parse_str(out["id"].as_str().unwrap()).expect("收款 id 解析");
        assert_eq!(out["collection_no"].as_str().unwrap(), collection_no);
        assert!(out["unmatched"].as_bool().unwrap(), "无发票号应保持待认领");

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let (name, amount, status, applied, linked): (String, Decimal, String, Decimal, Option<Uuid>) =
            sqlx::query_as(
                "SELECT customer_name, amount, COALESCE(status,'pending'), COALESCE(applied_amount,0), receivable_id
                 FROM finance.erp_collection_records WHERE id = $1",
            )
            .bind(new_id)
            .fetch_one(&mut sys)
            .await
            .expect("收款落库核查");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(name, "登记客户");
        assert_eq!(amount, Decimal::new(60, 0));
        assert_eq!(status, "pending", "新建收款应为 pending");
        assert_eq!(applied, Decimal::ZERO, "新建收款已分摊应为 0");
        assert!(linked.is_none(), "无匹配应收不应挂接");
        cleanup_collection(&db, tenant).await;
    }

    /// create：收款单号为空拒绝登记，不落收款台账。
    #[tokio::test]
    async fn create_collection_missing_no_rejected() {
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
        let actor = Uuid::new_v4().to_string();
        let req = json!({"customer_name": "无单号客户", "amount": 50, "currency": "CNY"});

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = {
                let mut scope = svc.db.scope_with(&mut txn).await.unwrap();
                svc.create_collection(tenant, req, &actor, &mut scope)
                    .await
                    .expect_err("缺单号收款必须拒绝")
            };
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("收款单号不能为空"),
            "错误应指明收款单号不能为空: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.erp_collection_records WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("收款计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(count, 0, "拒绝后不得落收款台账");
        cleanup_collection(&db, tenant).await;
    }

    /// 空库导出：CSV 仅表头一行，无数据行；原生 query 不取台账模型行，空结果不解码。
    #[tokio::test]
    async fn export_empty_returns_header_only() {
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

        let csv = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .export_collections(tenant, &mut txn)
                .await
                .expect("导出收款");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        let mut lines = csv.lines();
        assert_eq!(
            lines.next(),
            Some("回款单号,客户,回款日期,金额,支付方式,状态")
        );
        assert!(lines.next().is_none(), "空库不应有数据行");
        cleanup_collection(&db, tenant).await;
    }
}
