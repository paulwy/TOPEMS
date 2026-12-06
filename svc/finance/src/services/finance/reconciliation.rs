use chrono::Utc;
use rust_decimal::Decimal;
use topems_shared_boundary::only_own_schema_query;
use topems_shared_db::scope::Db;
use uuid::Uuid;

use crate::models::*;
use topems_shared_core::error::TopemsError;

pub struct ReconciliationService {
    db: Db,
}

impl ReconciliationService {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// 读作用域：复用请求事务（M-1）。
    async fn read_scope<'a>(
        &'a self,
        txn: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<topems_shared_db::scope::ScopedTxn<'a>, TopemsError> {
        Ok(self.db.scope_with(txn).await?)
    }

    /// 写作用域：复用请求事务（M-1）。
    async fn write_scope<'a>(
        &'a self,
        txn: &'a mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<topems_shared_db::scope::ScopedTxn<'a>, TopemsError> {
        Ok(self.db.scope_with(txn).await?)
    }

    pub async fn create_session(
        &self,
        tenant_id: Uuid,
        req: CreateReconciliationSessionRequest,
        created_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<ReconciliationSession, TopemsError> {
        let session_no = self.generate_session_no(tenant_id, txn).await?;

        let period_start = req
            .period_start
            .parse::<chrono::NaiveDate>()
            .map_err(|e| TopemsError::Validation(format!("Invalid period_start: {}", e)))?;
        let period_end = req
            .period_end
            .parse::<chrono::NaiveDate>()
            .map_err(|e| TopemsError::Validation(format!("Invalid period_end: {}", e)))?;

        let mut scope = self.write_scope(txn).await?;
        let session = sqlx::query_as::<_, ReconciliationSession>(
            only_own_schema_query!("finance", r#"
            INSERT INTO finance.core_finance_reconciliation_sessions
                (tenant_id, session_no, reco_type, period_start, period_end, bank_account_id, entity_id, created_by)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            RETURNING *
            "#),
        )
        .bind(tenant_id)
        .bind(&session_no)
        .bind(req.reco_type)
        .bind(period_start)
        .bind(period_end)
        .bind(req.bank_account_id)
        .bind(req.entity_id)
        .bind(created_by)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        scope.commit().await?;

        Ok(session)
    }

    async fn generate_session_no(
        &self,
        tenant_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<String, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;
        let count: i64 = sqlx::query_scalar(
            only_own_schema_query!("finance", "SELECT COUNT(*) FROM finance.core_finance_reconciliation_sessions WHERE (tenant_id = $1::uuid) AND deleted_at IS NULL"),
        )
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        let now = Utc::now();
        Ok(format!("RC{}{:06}", now.format("%Y%m%d"), count + 1))
    }

    pub async fn get_session(
        &self,
        tenant_id: Uuid,
        session_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<ReconciliationSession, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;
        let session = sqlx::query_as::<_, ReconciliationSession>(
            only_own_schema_query!("finance", "SELECT id, tenant_id, session_no, reco_type, period_start, period_end, bank_account_id, entity_id, status, total_items, matched_items, unmatched_items, diff_items, created_by, created_at, updated_at, completed_at FROM finance.core_finance_reconciliation_sessions WHERE id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL"),
        )
        .bind(session_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?
        .ok_or_else(|| {
            TopemsError::DatabaseRecordNotFound(format!("对账会话不存在: {session_id}"))
        })?;

        Ok(session)
    }

    pub async fn list_sessions(
        &self,
        tenant_id: Uuid,
        reco_type: Option<ReconciliationType>,
        status: Option<ReconciliationStatus>,
        page: i64,
        page_size: i64,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(Vec<ReconciliationSession>, i64), TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut query =
            String::from("SELECT id, tenant_id, session_no, reco_type, period_start, period_end, bank_account_id, entity_id, status, total_items, matched_items, unmatched_items, diff_items, created_by, created_at, updated_at, completed_at FROM finance.core_finance_reconciliation_sessions WHERE (tenant_id = $1::uuid) AND deleted_at IS NULL");
        let mut count_query = String::from(
            "SELECT COUNT(*) FROM finance.core_finance_reconciliation_sessions WHERE (tenant_id = $1::uuid) AND deleted_at IS NULL",
        );

        let reco_type_param = reco_type.clone();
        let status_param = status.clone();
        let mut data_param_idx = 2i32;
        let mut count_param_idx = 2i32;

        if reco_type_param.is_some() {
            query.push_str(&format!(" AND reco_type = ${}", data_param_idx));
            count_query.push_str(&format!(" AND reco_type = ${}", count_param_idx));
            data_param_idx += 1;
            count_param_idx += 1;
        }
        if status_param.is_some() {
            query.push_str(&format!(" AND status = ${}", data_param_idx));
            count_query.push_str(&format!(" AND status = ${}", count_param_idx));
            data_param_idx += 1;
            // count_param_idx 无需自增：count 查询不使用 LIMIT/OFFSET，这是最后一次引用
        }

        query.push_str(&format!(
            " ORDER BY created_at DESC LIMIT ${} OFFSET ${}",
            data_param_idx,
            data_param_idx + 1
        ));

        let mut sessions_qb =
            sqlx::query_as::<_, ReconciliationSession>(sqlx::AssertSqlSafe(query)).bind(tenant_id);
        if let Some(rt) = reco_type_param {
            sessions_qb = sessions_qb.bind(rt);
        }
        if let Some(s) = status_param {
            sessions_qb = sessions_qb.bind(s);
        }
        sessions_qb = sessions_qb.bind(page_size).bind((page - 1) * page_size);

        let mut scope = self.read_scope(txn).await?;
        let sessions = sessions_qb
            .fetch_all(&mut scope)
            .await
            .map_err(|e| TopemsError::Database(e.to_string()))?;

        let mut count_qb = sqlx::query_scalar(sqlx::AssertSqlSafe(count_query)).bind(tenant_id);
        if let Some(rt) = reco_type.clone() {
            count_qb = count_qb.bind(rt);
        }
        if let Some(s) = status.clone() {
            count_qb = count_qb.bind(s);
        }

        let total: i64 = count_qb.fetch_one(&mut scope).await.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "对账会话总数统计失败，分页总数按 0 展示");
            0
        });

        Ok((sessions, total))
    }

    pub async fn import_items(
        &self,
        tenant_id: Uuid,
        req: ImportReconciliationItemsRequest,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<i32, TopemsError> {
        let session = self.get_session(tenant_id, req.session_id, txn).await?;

        if session.status.is_terminal() {
            return Err(TopemsError::Validation(format!(
                "对账会话 {} 已处于终态 {}，不能继续导入明细",
                session.session_no, session.status
            )));
        }

        let mut imported = 0;
        let mut scope = self.write_scope(txn).await?;
        for item in req.items {
            let transaction_date = item
                .transaction_date
                .parse::<chrono::NaiveDate>()
                .map_err(|e| TopemsError::Validation(format!("Invalid transaction_date: {}", e)))?;

            sqlx::query(only_own_schema_query!(
                "finance",
                r#"
                INSERT INTO finance.core_finance_reconciliation_items
                    (session_id, tenant_id, source_type, transaction_date, amount, direction,
                     counterparty_name, counterparty_account, reference_no, description)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
                "#
            ))
            .bind(req.session_id)
            .bind(tenant_id)
            .bind(&req.source_type)
            .bind(transaction_date)
            .bind(item.amount)
            .bind(&item.direction)
            .bind(&item.counterparty_name)
            .bind(&item.counterparty_account)
            .bind(&item.reference_no)
            .bind(&item.description)
            .execute(&mut scope)
            .await
            .map_err(|e| TopemsError::Database(e.to_string()))?;

            imported += 1;
        }

        // 释放写作用域借用，会话统计更新复用同一请求事务。
        scope.commit().await?;
        self.update_session_counts(tenant_id, req.session_id, txn)
            .await?;

        Ok(imported)
    }

    pub async fn auto_match(
        &self,
        tenant_id: Uuid,
        session_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<MatchResult, TopemsError> {
        let session = self.get_session(tenant_id, session_id, txn).await?;

        if session.status.is_terminal() {
            return Err(TopemsError::Validation(format!(
                "对账会话 {} 已处于终态 {}，不能继续自动匹配",
                session.session_no, session.status
            )));
        }

        self.set_session_status(tenant_id, session_id, ReconciliationStatus::Processing, txn)
            .await?;

        let bank_items = self
            .get_unmatched_items(tenant_id, session_id, ItemSource::Bank, txn)
            .await?;
        let erp_items = self
            .get_unmatched_items(tenant_id, session_id, ItemSource::Erp, txn)
            .await?;

        let mut matched_pairs = Vec::new();
        let mut matched_bank_ids = Vec::new();
        let mut matched_erp_ids = Vec::new();

        // 第一轮：仅高置信度匹配（exact/reference 强键）自动 mark_matched。
        // 弱匹配（fuzzy/amount：仅金额+松日期配对，不同业务流水同额即可能错配）
        // 不在此落库，统一在收集完强匹配与拆分匹配后作为 low_confidence 建议返回，转人工确认。
        for bank_item in &bank_items {
            for erp_item in &erp_items {
                if matched_bank_ids.contains(&bank_item.id)
                    || matched_erp_ids.contains(&erp_item.id)
                {
                    continue;
                }

                if let Some(mt) = self.classify_match(bank_item, erp_item) {
                    if Self::is_high_confidence_match(&mt) {
                        self.mark_matched(tenant_id, bank_item.id, erp_item.id, txn)
                            .await?;
                        matched_pairs.push(MatchedPair {
                            bank_item_id: bank_item.id,
                            erp_item_id: erp_item.id,
                            amount: bank_item.amount,
                            match_type: mt,
                            confidence: "high".to_string(),
                        });
                        matched_bank_ids.push(bank_item.id);
                        matched_erp_ids.push(erp_item.id);
                    }
                }
            }
        }

        // 第二轮：尝试模糊匹配 + 拆分/合并匹配
        for bank_item in &bank_items {
            if matched_bank_ids.contains(&bank_item.id) {
                continue;
            }

            // 拆分匹配：一笔银行流水对应多笔 ERP 发票
            let split_matches = self.find_split_matches(bank_item, &erp_items, &matched_erp_ids);
            for erp_item in split_matches {
                self.mark_matched(tenant_id, bank_item.id, erp_item.id, txn)
                    .await?;
                matched_pairs.push(MatchedPair {
                    bank_item_id: bank_item.id,
                    erp_item_id: erp_item.id,
                    amount: bank_item.amount,
                    match_type: "split".to_string(),
                    confidence: "high".to_string(),
                });
                matched_bank_ids.push(bank_item.id);
                matched_erp_ids.push(erp_item.id);
            }
        }

        // 第三轮：对仍未配对的项收集低置信度匹配建议（fuzzy/amount）。
        // 仅做响应标注（low_confidence），不写库、不改 match_status，
        // 等待人工确认后再落 matched；未 mark_matched 故重复执行不会重复扣减。
        let mut low_confidence_pairs = Vec::new();
        for bank_item in &bank_items {
            if matched_bank_ids.contains(&bank_item.id) {
                continue;
            }
            for erp_item in &erp_items {
                if matched_erp_ids.contains(&erp_item.id) {
                    continue;
                }
                if low_confidence_pairs
                    .iter()
                    .any(|p: &MatchedPair| p.erp_item_id == erp_item.id)
                {
                    continue;
                }
                if let Some(mt) = self.classify_match(bank_item, erp_item) {
                    if !Self::is_high_confidence_match(&mt) {
                        low_confidence_pairs.push(MatchedPair {
                            bank_item_id: bank_item.id,
                            erp_item_id: erp_item.id,
                            amount: bank_item.amount,
                            match_type: mt,
                            confidence: "low".to_string(),
                        });
                        break; // 每个银行流水至多产出一条弱匹配建议
                    }
                }
            }
        }

        self.update_session_counts(tenant_id, session_id, txn)
            .await?;
        self.set_session_status(tenant_id, session_id, ReconciliationStatus::Pending, txn)
            .await?;

        let unmatched_bank: Vec<ReconciliationItem> = bank_items
            .into_iter()
            .filter(|i| !matched_bank_ids.contains(&i.id))
            .collect();
        let unmatched_erp: Vec<ReconciliationItem> = erp_items
            .into_iter()
            .filter(|i| !matched_erp_ids.contains(&i.id))
            .collect();

        Ok(MatchResult {
            matched_pairs,
            low_confidence_pairs,
            unmatched_bank,
            unmatched_erp,
        })
    }

    /// 高置信度匹配（自动 mark_matched 落库）：
    /// exact（金额+紧日期±1天/名称高相似/单据号一致）与 reference（单据号=发票号强键）。
    /// 其余 fuzzy/amount 类（仅金额+松日期配对）一律视为 low_confidence，只建议不自动匹配。
    fn is_high_confidence_match(match_type: &str) -> bool {
        matches!(match_type, "exact" | "reference")
    }

    /// 分类匹配 - 返回匹配类型
    /// 返回 None 表示不匹配；Some("exact"/"reference"/"fuzzy"/"amount") 表示匹配类型。
    /// 其中 exact/reference 为高置信度自动匹配；fuzzy/amount 为低置信度建议（需人工确认）。
    fn classify_match(
        &self,
        bank_item: &ReconciliationItem,
        erp_item: &ReconciliationItem,
    ) -> Option<String> {
        if bank_item.amount != erp_item.amount {
            return None;
        }

        let date_diff = (bank_item.transaction_date - erp_item.transaction_date)
            .num_days()
            .abs();

        // 1. 完全匹配：金额相等 + 日期 ±3 天 + 名称相似度 > 80%
        if date_diff <= 3 {
            if let (Some(bank_ref), Some(erp_ref)) =
                (&bank_item.reference_no, &erp_item.reference_no)
            {
                if bank_ref == erp_ref {
                    return Some("exact".to_string());
                }
            }
            if let (Some(bank_name), Some(erp_name)) =
                (&bank_item.counterparty_name, &erp_item.counterparty_name)
            {
                if self.string_similarity(bank_name, erp_name) > 0.8 {
                    return Some("exact".to_string());
                }
            }
            // 仅日期 + 金额也认为是完全匹配（最常见情形）
            if date_diff <= 1 {
                return Some("exact".to_string());
            }
        }

        // 2. 引用号匹配：银行流水号 = ERP 发票号（即使日期相差较大）
        if let (Some(bank_ref), Some(erp_ref)) = (&bank_item.reference_no, &erp_item.reference_no) {
            if !bank_ref.is_empty() && bank_ref == erp_ref {
                return Some("reference".to_string());
            }
        }

        // 3. 模糊匹配：日期 ±7 天 + 名称相似度 > 70%
        if date_diff <= 7 {
            if let (Some(bank_name), Some(erp_name)) =
                (&bank_item.counterparty_name, &erp_item.counterparty_name)
            {
                if self.string_similarity(bank_name, erp_name) > 0.7 {
                    return Some("fuzzy".to_string());
                }
            }
        }

        // 4. 仅金额匹配：日期超出 7 天但金额一致
        if date_diff > 7 && date_diff <= 30 {
            return Some("amount".to_string());
        }

        None
    }

    /// 拆分匹配：一笔银行流水可能对应多笔 ERP 发票（金额总和相等）
    /// 典型场景：客户分批开票、合并付款
    fn find_split_matches(
        &self,
        bank_item: &ReconciliationItem,
        erp_items: &[ReconciliationItem],
        matched_erp_ids: &[Uuid],
    ) -> Vec<ReconciliationItem> {
        let mut result = Vec::new();
        let mut accumulated = rust_decimal::Decimal::ZERO;

        for erp_item in erp_items {
            if matched_erp_ids.contains(&erp_item.id) {
                continue;
            }
            if result
                .iter()
                .any(|m: &ReconciliationItem| m.id == erp_item.id)
            {
                continue;
            }

            // 只考虑同向（in/out 一致）且日期 ±30 天内的项
            if erp_item.direction != bank_item.direction {
                continue;
            }
            let date_diff = (bank_item.transaction_date - erp_item.transaction_date)
                .num_days()
                .abs();
            if date_diff > 30 {
                continue;
            }

            accumulated += erp_item.amount;
            result.push(erp_item.clone());

            if accumulated >= bank_item.amount {
                break;
            }
        }

        if accumulated == bank_item.amount && !result.is_empty() {
            result
        } else {
            Vec::new()
        }
    }

    #[allow(clippy::as_conversions, clippy::cast_precision_loss)]
    fn string_similarity(&self, a: &str, b: &str) -> f64 {
        let a = a.trim().to_lowercase();
        let b = b.trim().to_lowercase();
        if a == b {
            return 1.0;
        }
        let distance = strsim::levenshtein(&a, &b);
        let max_len = a.len().max(b.len());
        if max_len == 0 {
            return 1.0;
        }
        1.0 - (distance as f64 / max_len as f64)
    }

    pub async fn update_diff(
        &self,
        tenant_id: Uuid,
        item_id: Uuid,
        diff_reason: DiffReason,
        notes: Option<String>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<ReconciliationItem, TopemsError> {
        let mut scope = self.write_scope(txn).await?;
        let item = sqlx::query_as::<_, ReconciliationItem>(only_own_schema_query!(
            "finance",
            r#"
            UPDATE finance.core_finance_reconciliation_items
            SET diff_reason = $1, notes = $2, match_status = 'diff', updated_at = NOW()
            WHERE id = $3 AND tenant_id = $4 AND deleted_at IS NULL
            RETURNING *
            "#
        ))
        .bind(diff_reason)
        .bind(notes)
        .bind(item_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        // 释放写作用域借用，会话统计更新复用同一请求事务。
        scope.commit().await?;
        if let Some(session_id) = self.get_session_id_by_item(item_id, txn).await? {
            self.update_session_counts(tenant_id, session_id, txn)
                .await?;
        }

        Ok(item)
    }

    pub async fn get_items(
        &self,
        tenant_id: Uuid,
        session_id: Uuid,
        source_type: Option<ItemSource>,
        match_status: Option<MatchStatus>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Vec<ReconciliationItem>, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut query = String::from(
            "SELECT id, session_id, tenant_id, source_type, transaction_date, amount, direction, counterparty_name, counterparty_account, reference_no, description, match_status, matched_item_id, diff_reason, diff_amount, notes, created_at, updated_at FROM finance.core_finance_reconciliation_items WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL",
        );

        let source_type_param = source_type.clone();
        let match_status_param = match_status.clone();
        let mut param_idx = 3i32;

        if source_type_param.is_some() {
            query.push_str(&format!(" AND source_type = ${}", param_idx));
            param_idx += 1;
        }
        if match_status_param.is_some() {
            query.push_str(&format!(" AND match_status = ${}", param_idx));
        }

        query.push_str(" ORDER BY transaction_date, amount");

        let mut qb = sqlx::query_as::<_, ReconciliationItem>(sqlx::AssertSqlSafe(query))
            .bind(session_id)
            .bind(tenant_id);
        if let Some(st) = source_type_param {
            qb = qb.bind(st);
        }
        if let Some(ms) = match_status_param {
            qb = qb.bind(ms);
        }

        let mut scope = self.read_scope(txn).await?;
        let items = qb
            .fetch_all(&mut scope)
            .await
            .map_err(|e| TopemsError::Database(e.to_string()))?;

        Ok(items)
    }

    #[allow(clippy::as_conversions)]
    pub async fn get_summary(
        &self,
        tenant_id: Uuid,
        session_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<ReconciliationSummary, TopemsError> {
        let session = self.get_session(tenant_id, session_id, txn).await?;
        let total = session.total_items;
        let matched = session.matched_items;
        let rate = if total > 0 {
            (matched as f64 / total as f64) * 100.0
        } else {
            0.0
        };

        Ok(ReconciliationSummary {
            session_id,
            total_items: total,
            matched_items: matched,
            unmatched_items: session.unmatched_items,
            diff_items: session.diff_items,
            match_rate: rate,
        })
    }

    pub async fn complete_session(
        &self,
        tenant_id: Uuid,
        session_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<ReconciliationSession, TopemsError> {
        let current = self.get_session(tenant_id, session_id, txn).await?;
        if current.status == ReconciliationStatus::Completed {
            return Ok(current);
        }
        if let Err(message) = current
            .status
            .can_transition_to(&ReconciliationStatus::Completed)
        {
            return Err(TopemsError::Validation(message));
        }

        let mut scope = self.write_scope(txn).await?;
        let session = sqlx::query_as::<_, ReconciliationSession>(only_own_schema_query!(
            "finance",
            r#"
            UPDATE finance.core_finance_reconciliation_sessions
            SET status = 'completed', completed_at = COALESCE(completed_at, NOW()), updated_at = NOW()
            WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL AND status IN ('pending', 'processing')
            RETURNING *
            "#
        ))
        .bind(session_id)
        .bind(tenant_id)
        .fetch_optional(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?
        .ok_or_else(|| {
            TopemsError::Validation("对账会话状态已被并发修改，请刷新后重试".to_string())
        })?;

        scope.commit().await?;

        Ok(session)
    }

    async fn get_unmatched_items(
        &self,
        tenant_id: Uuid,
        session_id: Uuid,
        source_type: ItemSource,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Vec<ReconciliationItem>, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;
        let items = sqlx::query_as::<_, ReconciliationItem>(
            only_own_schema_query!("finance", r#"
            SELECT id, session_id, tenant_id, source_type, transaction_date, amount, direction, counterparty_name, counterparty_account, reference_no, description, match_status, matched_item_id, diff_reason, diff_amount, notes, created_at, updated_at FROM finance.core_finance_reconciliation_items
            WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL AND source_type = $3 AND match_status = 'unmatched'
            ORDER BY amount, transaction_date
            "#),
        )
        .bind(session_id)
        .bind(tenant_id)
        .bind(source_type)
        .fetch_all(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        Ok(items)
    }

    async fn mark_matched(
        &self,
        tenant_id: Uuid,
        bank_item_id: Uuid,
        erp_item_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(), TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.write_scope(txn).await?;
        sqlx::query(only_own_schema_query!(
            "finance",
            r#"
            UPDATE finance.core_finance_reconciliation_items
            SET match_status = 'matched', matched_item_id = $1, updated_at = NOW()
            WHERE id = $2 AND (tenant_id = $3::uuid) AND deleted_at IS NULL
            "#
        ))
        .bind(erp_item_id)
        .bind(bank_item_id)
        .bind(tenant_id)
        .execute(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        sqlx::query(only_own_schema_query!(
            "finance",
            r#"
            UPDATE finance.core_finance_reconciliation_items
            SET match_status = 'matched', matched_item_id = $1, updated_at = NOW()
            WHERE id = $2 AND (tenant_id = $3::uuid) AND deleted_at IS NULL
            "#
        ))
        .bind(bank_item_id)
        .bind(erp_item_id)
        .bind(tenant_id)
        .execute(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        scope.commit().await?;

        Ok(())
    }

    async fn update_session_counts(
        &self,
        tenant_id: Uuid,
        session_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(), TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.write_scope(txn).await?;
        let total: i32 = sqlx::query_scalar(
            only_own_schema_query!("finance", "SELECT COUNT(*)::INT FROM finance.core_finance_reconciliation_items WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL"),
        )
        .bind(session_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        let matched: i32 = sqlx::query_scalar(
            only_own_schema_query!("finance", "SELECT COUNT(*)::INT FROM finance.core_finance_reconciliation_items WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL AND match_status = 'matched'"),
        )
        .bind(session_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        let diff: i32 = sqlx::query_scalar(
            only_own_schema_query!("finance", "SELECT COUNT(*)::INT FROM finance.core_finance_reconciliation_items WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL AND match_status = 'diff'"),
        )
        .bind(session_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        let unmatched = total - matched - diff;

        sqlx::query(
            only_own_schema_query!("finance", r#"
            UPDATE finance.core_finance_reconciliation_sessions
            SET total_items = $1, matched_items = $2, unmatched_items = $3, diff_items = $4, updated_at = NOW()
            WHERE id = $5 AND tenant_id = $6 AND deleted_at IS NULL
            "#),
        )
        .bind(total)
        .bind(matched)
        .bind(unmatched)
        .bind(diff)
        .bind(session_id)
        .bind(tenant_id)
        .execute(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        scope.commit().await?;

        Ok(())
    }

    async fn set_session_status(
        &self,
        tenant_id: Uuid,
        session_id: Uuid,
        status: ReconciliationStatus,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(), TopemsError> {
        let allowed_from = ReconciliationStatus::allowed_from(&status);
        let mut scope = self.write_scope(txn).await?;
        let result = sqlx::query(
            only_own_schema_query!("finance", "UPDATE finance.core_finance_reconciliation_sessions SET status = $1, updated_at = NOW() WHERE id = $2 AND tenant_id = $3 AND deleted_at IS NULL AND status::text = ANY($4::text[])"),
        )
        .bind(status)
        .bind(session_id)
        .bind(tenant_id)
        .bind(allowed_from)
        .execute(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        if result.rows_affected() == 0 {
            scope.rollback().await?;
            return Err(TopemsError::Validation(
                "对账会话状态已被并发修改，请刷新后重试".to_string(),
            ));
        }

        scope.commit().await?;

        Ok(())
    }

    async fn get_session_id_by_item(
        &self,
        item_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Option<Uuid>, TopemsError> {
        let mut scope = self.read_scope(txn).await?;
        let session_id: Option<Uuid> = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            "SELECT session_id FROM finance.core_finance_reconciliation_items WHERE id = $1 AND deleted_at IS NULL"
        ))
        .bind(item_id)
        .fetch_optional(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        Ok(session_id)
    }

    // ==================== 报告与差异处理（P0，V15 Phase 2）====================

    #[allow(clippy::as_conversions)]
    /// 对账报告：余额调节表 + 完成率 + 金额汇总
    pub async fn get_report(
        &self,
        tenant_id: Uuid,
        session_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<ReconciliationReport, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let session = self.get_session(tenant_id, session_id, txn).await?;

        let mut scope = self.read_scope(txn).await?;
        // 银行端总金额（所有银行流水）
        let bank_total: Decimal = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            r#"
            SELECT COALESCE(SUM(amount), 0)
            FROM finance.core_finance_reconciliation_items
            WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL AND source_type = 'bank'
            "#
        ))
        .bind(session_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        // ERP 端总金额
        let erp_total: Decimal = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            r#"
            SELECT COALESCE(SUM(amount), 0)
            FROM finance.core_finance_reconciliation_items
            WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL AND source_type = 'erp'
            "#
        ))
        .bind(session_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        let total_matched: Decimal = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            r#"
            SELECT COALESCE(SUM(amount), 0)
            FROM finance.core_finance_reconciliation_items
            WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL AND match_status = 'matched'
            "#
        ))
        .bind(session_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        let total_unmatched: Decimal = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            r#"
            SELECT COALESCE(SUM(amount), 0)
            FROM finance.core_finance_reconciliation_items
            WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL AND match_status = 'unmatched'
            "#
        ))
        .bind(session_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        let total_diff: Decimal = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            r#"
            SELECT COALESCE(SUM(COALESCE(diff_amount, amount)), 0)
            FROM finance.core_finance_reconciliation_items
            WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL AND match_status = 'diff'
            "#
        ))
        .bind(session_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        let unreconciled_difference = bank_total - erp_total;

        let total_items = session.total_items;
        let match_rate = if total_items > 0 {
            (session.matched_items as f64 / total_items as f64) * 100.0
        } else {
            0.0
        };

        Ok(ReconciliationReport {
            session_id,
            session_no: session.session_no,
            reco_type: session.reco_type,
            period_start: session.period_start,
            period_end: session.period_end,
            total_items,
            matched_items: session.matched_items,
            unmatched_items: session.unmatched_items,
            diff_items: session.diff_items,
            match_rate,
            total_matched_amount: total_matched,
            total_unmatched_amount: total_unmatched,
            total_diff_amount: total_diff,
            bank_balance: bank_total,
            erp_balance: erp_total,
            unreconciled_difference,
        })
    }

    /// 账龄分析：应收/应付按账龄区间汇总（30/60/90/180/360/360+ 天）
    pub async fn get_aging(
        &self,
        tenant_id: Uuid,
        as_of_date: chrono::NaiveDate,
        direction: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<AgingReport, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let buckets = vec![
            ("0-30", 0i64, 30i64),
            ("31-60", 31, 60),
            ("61-90", 61, 90),
            ("91-180", 91, 180),
            ("181-360", 181, 360),
            ("360+", 361, i64::MAX),
        ];

        let mut aging_buckets = Vec::new();
        let mut total_amount = Decimal::ZERO;
        let mut total_count: i64 = 0;

        let mut scope = self.read_scope(txn).await?;
        for (bucket_name, from_days, to_days) in buckets {
            // 仅统计未对账（unmatched/diff）的项目作为账龄对象
            let (amount, count): (Decimal, i64) = match direction {
                "receivable" => {
                    // 应收：银行入账方向（in）但未匹配，或正向未平
                    let q: (Option<Decimal>, Option<i64>) = sqlx::query_as(only_own_schema_query!(
                        "finance",
                        r#"
                        SELECT SUM(amount), COUNT(*)
                        FROM finance.core_finance_reconciliation_items
                        WHERE (tenant_id = $1::uuid) AND deleted_at IS NULL
                          AND source_type = 'erp'
                          AND direction = 'in'
                          AND match_status IN ('unmatched', 'diff')
                          AND (CURRENT_DATE - transaction_date) >= $2
                          AND (CURRENT_DATE - transaction_date) <= $3
                        "#
                    ))
                    .bind(tenant_id)
                    .bind(from_days)
                    .bind(to_days)
                    .fetch_one(&mut scope)
                    .await
                    .map_err(|e| TopemsError::Database(e.to_string()))?;
                    (q.0.unwrap_or(Decimal::ZERO), q.1.unwrap_or(0))
                }
                _ => {
                    // 应付：银行出账方向（out）但未匹配
                    let q: (Option<Decimal>, Option<i64>) = sqlx::query_as(only_own_schema_query!(
                        "finance",
                        r#"
                        SELECT SUM(amount), COUNT(*)
                        FROM finance.core_finance_reconciliation_items
                        WHERE (tenant_id = $1::uuid) AND deleted_at IS NULL
                          AND source_type = 'erp'
                          AND direction = 'out'
                          AND match_status IN ('unmatched', 'diff')
                          AND (CURRENT_DATE - transaction_date) >= $2
                          AND (CURRENT_DATE - transaction_date) <= $3
                        "#
                    ))
                    .bind(tenant_id)
                    .bind(from_days)
                    .bind(to_days)
                    .fetch_one(&mut scope)
                    .await
                    .map_err(|e| TopemsError::Database(e.to_string()))?;
                    (q.0.unwrap_or(Decimal::ZERO), q.1.unwrap_or(0))
                }
            };

            total_amount += amount;
            total_count += count;

            aging_buckets.push(AgingBucket {
                bucket: bucket_name.to_string(),
                range_days: format!(
                    "{}-{}",
                    from_days,
                    if to_days == i64::MAX {
                        "+".to_string()
                    } else {
                        to_days.to_string()
                    }
                ),
                amount,
                count,
            });
        }

        Ok(AgingReport {
            as_of_date,
            direction: direction.to_string(),
            total_amount,
            total_count,
            buckets: aging_buckets,
        })
    }

    /// 批量处理差异项：标记原因 + 备注
    pub async fn batch_update_diff(
        &self,
        tenant_id: Uuid,
        req: BatchDiffRequest,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<BatchDiffResponse, TopemsError> {
        let mut success_count = 0i32;
        let mut failed_count = 0i32;
        let mut failed_ids = Vec::new();
        let mut touched_sessions = std::collections::HashSet::new();
        let mut succeeded_items = Vec::new();

        let mut scope = self.write_scope(txn).await?;
        for item in req.items {
            let result = sqlx::query(only_own_schema_query!(
                "finance",
                r#"
                UPDATE finance.core_finance_reconciliation_items
                SET diff_reason = $1, notes = $2, match_status = 'diff', updated_at = NOW()
                WHERE id = $3 AND tenant_id = $4 AND deleted_at IS NULL
                "#
            ))
            .bind(item.diff_reason.clone())
            .bind(item.notes.clone())
            .bind(item.item_id)
            .bind(tenant_id)
            .execute(&mut scope)
            .await;

            match result {
                Ok(r) if r.rows_affected() > 0 => {
                    success_count += 1;
                    succeeded_items.push(item.item_id);
                }
                _ => {
                    failed_count += 1;
                    failed_ids.push(item.item_id);
                }
            }
        }

        // 释放写作用域借用，会话重新统计复用同一请求事务。
        scope.commit().await?;
        for item_id in succeeded_items {
            if let Ok(Some(sid)) = self.get_session_id_by_item(item_id, txn).await {
                touched_sessions.insert(sid);
            }
        }

        // 重新统计受影响的会话
        for sid in touched_sessions {
            let _ = self.update_session_counts(tenant_id, sid, txn).await;
        }

        Ok(BatchDiffResponse {
            success_count,
            failed_count,
            failed_ids,
        })
    }

    /// 差异统计：按原因和状态聚合
    pub async fn get_diff_statistics(
        &self,
        tenant_id: Uuid,
        session_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<DiffStatistics, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;
        // 总差异项
        let total_diff_items: i32 = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            r#"
            SELECT COUNT(*)::INT FROM finance.core_finance_reconciliation_items
            WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL AND match_status = 'diff'
            "#
        ))
        .bind(session_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        let total_diff_amount: Decimal = sqlx::query_scalar(only_own_schema_query!(
            "finance",
            r#"
            SELECT COALESCE(SUM(COALESCE(diff_amount, amount)), 0)
            FROM finance.core_finance_reconciliation_items
            WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL AND match_status = 'diff'
            "#
        ))
        .bind(session_id)
        .bind(tenant_id)
        .fetch_one(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        // 按原因分组
        let by_reason_rows: Vec<(Option<String>, i32, Option<Decimal>)> =
            sqlx::query_as(only_own_schema_query!(
                "finance",
                r#"
            SELECT diff_reason::text, COUNT(*)::INT, SUM(COALESCE(diff_amount, amount))
            FROM finance.core_finance_reconciliation_items
            WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL AND match_status = 'diff'
            GROUP BY diff_reason
            "#
            ))
            .bind(session_id)
            .bind(tenant_id)
            .fetch_all(&mut scope)
            .await
            .map_err(|e| TopemsError::Database(e.to_string()))?;

        let by_reason: Vec<DiffReasonCount> = by_reason_rows
            .into_iter()
            .map(|(reason, count, amount)| DiffReasonCount {
                reason: reason.unwrap_or_else(|| "unknown".to_string()),
                count,
                amount: amount.unwrap_or(Decimal::ZERO),
            })
            .collect();

        // 按状态分组
        let by_status_rows: Vec<(String, i32)> = sqlx::query_as(only_own_schema_query!(
            "finance",
            r#"
            SELECT match_status::text, COUNT(*)::INT
            FROM finance.core_finance_reconciliation_items
            WHERE session_id = $1 AND (tenant_id = $2::uuid) AND deleted_at IS NULL
            GROUP BY match_status
            "#
        ))
        .bind(session_id)
        .bind(tenant_id)
        .fetch_all(&mut scope)
        .await
        .map_err(|e| TopemsError::Database(e.to_string()))?;

        let by_status: Vec<DiffStatusCount> = by_status_rows
            .into_iter()
            .map(|(status, count)| DiffStatusCount { status, count })
            .collect();

        Ok(DiffStatistics {
            session_id,
            total_diff_items,
            by_reason,
            by_status,
            total_diff_amount,
        })
    }
}

#[cfg(test)]
mod b3_reconciliation_db_tests {
    use super::*;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use uuid::Uuid;

    topems_test_support::sqlx_dsn_guard!();

    async fn ensure_tables(pool: &sqlx::PgPool) {
        let _fixture_guard = topems_test_support::fixture_lock().lock().await;
        sqlx::query("CREATE SCHEMA IF NOT EXISTS finance")
            .execute(pool)
            .await
            .unwrap();
    }

    async fn cleanup_sessions(db: &Db, tenant: Uuid) {
        let mut sys = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.core_finance_reconciliation_items WHERE tenant_id = $1")
            .bind(tenant)
            .execute(&mut sys)
            .await
            .expect("清理对账明细");
        sqlx::query(
            "DELETE FROM finance.core_finance_reconciliation_sessions WHERE tenant_id = $1",
        )
        .bind(tenant)
        .execute(&mut sys)
        .await
        .expect("清理对账会话");
        sys.commit().await.expect("清理提交");
    }

    /// 期间起止日期非法格式拒绝，不落会话。
    ///
    /// 注：会话 create/import/auto_match/complete 写路径当前阻塞于双轨 enum 漂移——
    /// 列绑 `public.reconciliation_type/status/item_source`，模型 sqlx::Type 裸名按
    /// search_path（finance 在前）先命中 `finance.*` 同名 enum，bind 类型不兼容
    /// （drill 库实测 `column "reco_type" is of type public.reconciliation_type but
    /// expression is of type reconciliation_type`）。该迁移/schema 对齐列入待源码批次，
    /// 本批仅落入口校验拒绝例；状态机与强匹配计数例待 enum 轨统一后补。
    #[tokio::test]
    async fn create_session_invalid_period_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = ReconciliationService::new(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let bad = CreateReconciliationSessionRequest {
            reco_type: ReconciliationType::Bank,
            period_start: "not-a-date".to_string(),
            period_end: "2026-11-30".to_string(),
            bank_account_id: None,
            entity_id: None,
        };
        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let r = svc.create_session(tenant, bad, "tester", &mut txn).await;
            txn.rollback().await.unwrap();
            r
        })
        .await;

        assert!(err.is_err(), "非法日期应拒绝");
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_reconciliation_sessions WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("会话计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(count, 0, "拒绝后不得落会话");
        cleanup_sessions(&db, tenant).await;
    }

    /// 空库列表：不传类型/状态过滤参数（规避双轨 enum bind），返回空集合与总数 0。
    #[tokio::test]
    async fn list_sessions_empty_returns_zero() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = ReconciliationService::new(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let (sessions, total) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .list_sessions(tenant, None, None, 1, 20, &mut txn)
                .await
                .expect("对账会话列表");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert!(sessions.is_empty());
        assert_eq!(total, 0);
        cleanup_sessions(&db, tenant).await;
    }

    /// 空库差异统计：纯 COUNT/SUM 聚合（`::text` cast、不 bind enum、不解码 Item 模型），
    /// 零差异项、零金额、原因/状态分组均为空集合。
    #[tokio::test]
    async fn diff_statistics_empty_returns_zero() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let session_id = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = ReconciliationService::new(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let stats = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_diff_statistics(tenant, session_id, &mut txn)
                .await
                .expect("空库差异统计");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(stats.session_id, session_id);
        assert_eq!(stats.total_diff_items, 0);
        assert_eq!(stats.total_diff_amount, Decimal::ZERO);
        assert!(stats.by_reason.is_empty());
        assert!(stats.by_status.is_empty());
        cleanup_sessions(&db, tenant).await;
    }

    /// 空库对账账龄：应收方向六桶全零；纯 SUM/COUNT 元组聚合，方向/状态文本硬编码，不 bind enum。
    #[tokio::test]
    async fn aging_empty_returns_zero_buckets() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let tenant = Uuid::new_v4();
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = ReconciliationService::new(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let as_of = chrono::NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();

        let report = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_aging(tenant, as_of, "receivable", &mut txn)
                .await
                .expect("空库对账账龄");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(report.direction, "receivable");
        assert_eq!(report.total_amount, Decimal::ZERO);
        assert_eq!(report.total_count, 0);
        assert_eq!(report.buckets.len(), 6);
        for bucket in &report.buckets {
            assert_eq!(bucket.amount, Decimal::ZERO);
            assert_eq!(bucket.count, 0);
        }
        cleanup_sessions(&db, tenant).await;
    }
}
