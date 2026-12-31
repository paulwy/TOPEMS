use chrono::{DateTime, Datelike, Utc};
use rust_decimal::Decimal;
use sqlx::Row;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::super::super::models::*;
use topems_shared_core::error::TopemsError;

use super::company::resolve_tenant_company;
use super::FinanceService;

pub(super) fn parse_period_str(s: &str) -> Result<(i32, i32), TopemsError> {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() == 6 {
        let year_str: String = chars[0..4].iter().collect();
        let month_str: String = chars[4..6].iter().collect();
        let year = year_str
            .parse::<i32>()
            .map_err(|_| TopemsError::ValidationFailed("年份解析失败".to_string()))?;
        let month = month_str
            .parse::<i32>()
            .map_err(|_| TopemsError::ValidationFailed("月份解析失败".to_string()))?;
        Ok((year, month))
    } else if chars.len() == 7 && chars[4] == '-' {
        let year_str: String = chars[0..4].iter().collect();
        let month_str: String = chars[5..7].iter().collect();
        let year = year_str
            .parse::<i32>()
            .map_err(|_| TopemsError::ValidationFailed("年份解析失败".to_string()))?;
        let month = month_str
            .parse::<i32>()
            .map_err(|_| TopemsError::ValidationFailed("月份解析失败".to_string()))?;
        Ok((year, month))
    } else {
        Err(TopemsError::ValidationFailed(
            "无效的期间格式，应为 YYYYMM 或 YYYY-MM".to_string(),
        ))
    }
}

/// 凭证字前缀：与 `public.voucher_type` 的中文展示保持一致（记/付/收/转）。
pub(super) fn voucher_type_prefix(voucher_type: VoucherType) -> &'static str {
    match voucher_type {
        VoucherType::General => "记",
        VoucherType::Payment => "付",
        VoucherType::Receipt => "收",
        VoucherType::Transfer => "转",
    }
}

/// 期间编号前缀，例如 `记201811`（前缀本身即包含凭证字与 YYYYMM 期间）。
pub(super) fn voucher_no_period_prefix(prefix: &str, period: &str) -> String {
    format!("{prefix}{period}")
}

/// 组装凭证号：`记201811` + 4 位顺序号；序号超过 9999 时自然扩展，不截断。
pub(super) fn format_voucher_no(prefix: &str, period: &str, seq: i64) -> String {
    format!("{prefix}{period}{seq:04}")
}

impl FinanceService {
    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap
    )]
    pub async fn create_voucher(
        &self,
        tenant_id: Uuid,
        req: CreateVoucherRequest,
        created_by: &str,
        locale: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<VoucherResponse, TopemsError> {
        let period = format!(
            "{:04}{:02}",
            req.voucher_date.year(),
            req.voucher_date.month()
        );

        self.check_period_open(tenant_id, period.clone(), txn)
            .await?;

        let mut scope = self.write_scope(txn).await?;

        // 记账主体：凭证必须归属确定公司，多主体/无主体 fail-closed
        let company_id = resolve_tenant_company(&mut scope, tenant_id).await?;

        let total_debit: Decimal = req.lines.iter().map(|l| l.debit).sum();
        let total_credit: Decimal = req.lines.iter().map(|l| l.credit).sum();

        if (total_debit - total_credit).abs() > Decimal::new(1, 4) {
            return Err(TopemsError::ValidationFailed("借贷不平".to_string()));
        }

        // 释放写作用域：凭证号生成与科目校验各自复用同一请求事务的读写作用域。
        scope.commit().await?;

        let voucher_no = self
            .generate_voucher_no(
                txn,
                tenant_id,
                company_id,
                &period,
                req.voucher_type.clone(),
            )
            .await?;

        let mut accounts = Vec::with_capacity(req.lines.len());
        for line in &req.lines {
            accounts.push(
                self.get_account_by_code(tenant_id, &line.account_code, locale, txn)
                    .await?,
            );
        }

        let mut scope = self.write_scope(txn).await?;

        let voucher: Voucher = sqlx::query_as(
            only_own_schema_query!("finance", "INSERT INTO finance.core_finance_vouchers (tenant_id, company_id, voucher_no, voucher_date, period, voucher_type, total_debit, total_credit, status, description, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'draft', $9, $10)
             RETURNING *"),
        )
        .bind(tenant_id)
        .bind(company_id)
        .bind(voucher_no)
        .bind(req.voucher_date)
        .bind(period)
        .bind(req.voucher_type)
        .bind(total_debit)
        .bind(total_credit)
        .bind(req.description)
        .bind(created_by)
        .fetch_one(&mut scope)
        .await?;

        let mut lines = Vec::new();
        for (i, line) in req.lines.iter().enumerate() {
            let account = &accounts[i];

            let voucher_line = sqlx::query_as(
                only_own_schema_query!("finance", "INSERT INTO finance.core_finance_voucher_lines (voucher_id, line_no, account_id, account_code, account_name, description, debit, credit, project_id, department_id, aux_type, aux_id, tenant_id, company_id, cash_flow_item)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
                 RETURNING *"),
            )
            .bind(voucher.id)
            .bind(i as i32 + 1)
            .bind(account.id)
            .bind(&account.code)
            .bind(&account.name)
            .bind(line.description.clone())
            .bind(line.debit)
            .bind(line.credit)
            .bind(line.project_id)
            .bind(line.department_id)
            .bind(line.aux_type.clone())
            .bind(line.aux_id)
                .bind(tenant_id)
            .bind(company_id)
            .bind(line.cash_flow_item.clone())
            .fetch_one(&mut scope)
            .await?;

            lines.push(voucher_line);
        }

        scope.commit().await?;

        Ok(VoucherResponse {
            id: voucher.id,
            voucher_no: voucher.voucher_no,
            voucher_date: voucher.voucher_date,
            voucher_type: voucher.voucher_type,
            status: voucher.status,
            total_debit: voucher.total_debit,
            total_credit: voucher.total_credit,
            lines,
            description: voucher.description,
            created_at: voucher.created_at,
        })
    }

    /// 请求事务入口：复用请求事务作用域后，按凭证所属期间取号。
    pub(super) async fn generate_voucher_no(
        &self,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
        tenant_id: Uuid,
        company_id: Uuid,
        period: &str,
        voucher_type: VoucherType,
    ) -> Result<String, TopemsError> {
        let mut scope = self.read_scope(txn).await?;
        self.next_voucher_no_in_scope(&mut scope, tenant_id, company_id, period, voucher_type)
            .await
    }

    /// 同号段串行取号核心，作用域可来自请求事务（主路径）或借用/SAVEPOINT 作用域
    /// （付款单 `create_voucher_with_tx`、期末结转）。
    pub(super) async fn next_voucher_no_in_scope(
        &self,
        scope: &mut topems_shared_db::scope::ScopedTxn<'_>,
        tenant_id: Uuid,
        company_id: Uuid,
        period: &str,
        voucher_type: VoucherType,
    ) -> Result<String, TopemsError> {
        let prefix = voucher_type_prefix(voucher_type);
        let period_prefix = voucher_no_period_prefix(prefix, period);

        // 按 (租户, 公司, 期间, 凭证字) 加事务级咨询锁，串行化同号段「取号→插入」，
        // 锁随外层请求事务提交/回滚释放；唯一索引 uq_voucher_company_period_no 兜底。
        sqlx::query(only_own_schema_query!(
            "finance",
            "SELECT pg_advisory_xact_lock(hashtext($1)::bigint)"
        ))
        .bind(format!(
            "voucher-no:{tenant_id}:{company_id}:{period_prefix}"
        ))
        .execute(&mut *scope)
        .await?;
        // 取该号段「未删除凭证」的最大顺序号 +1：MAX 比 COUNT 更稳，
        // 删除中间号后不会因计数回退而与仍存在的大号相撞。
        // 前缀字符长度由应用层按 Unicode 字符数计算并绑定为整数起始位；
        // 不在 SQL 内写 LENGTH($1)，避免 SUBSTRING ... FROM LENGTH(...) 被
        // schema-prefix 静态检查把函数名误判为裸表名（UNKNOWN）。
        // 正则收在聚合的 FILTER 里：WHERE 与聚合求值顺序不受保证，若把 voucher_no ~ $5
        // 只写在 WHERE，`记2018110001-1` 这类带后缀的历史号仍可能被 CAST 扫到而报 22P02。
        let prefix_len = i32::try_from(period_prefix.chars().count()).unwrap_or(0);
        let seq: (i64,) = sqlx::query_as(only_own_schema_query!(
            "finance",
            "SELECT COALESCE(MAX(CAST(SUBSTRING(voucher_no FROM $1 + 1) AS BIGINT))
                             FILTER (WHERE voucher_no ~ $5), 0) AS max_seq
             FROM finance.core_finance_vouchers
             WHERE deleted_at IS NULL
               AND tenant_id = $2
               AND company_id = $3
               AND voucher_no LIKE $4"
        ))
        .bind(prefix_len)
        .bind(tenant_id)
        .bind(company_id)
        .bind(format!("{period_prefix}%"))
        .bind(format!("^{period_prefix}[0-9]+$"))
        .fetch_one(&mut *scope)
        .await?;

        Ok(format_voucher_no(prefix, period, seq.0 + 1))
    }

    pub async fn submit_voucher(
        &self,
        tenant_id: Uuid,
        voucher_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Voucher, TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let before: Voucher = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_no, voucher_date, period, voucher_type, total_debit, total_credit, status, description, created_by, approved_by, posted_by, created_at, updated_at FROM finance.core_finance_vouchers WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2 AND status = 'draft'"),
        )
        .bind(tenant_id)
        .bind(voucher_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("只有草稿凭证可以提交，或凭证已不存在".to_string())
        })?;

        before.status.validate_submit().map_err(|e| {
            let ModelValidationError::InvalidStatus(msg) = e;
            TopemsError::ValidationFailed(msg)
        })?;

        let voucher = sqlx::query_as(
            only_own_schema_query!("finance", "UPDATE finance.core_finance_vouchers SET status = 'submitted', updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $1 AND id = $2 AND status = 'draft' AND deleted_at IS NULL
             RETURNING *"),
        )
        .bind(tenant_id)
        .bind(voucher_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("凭证状态已被并发修改，提交失败".to_string())
        })?;

        scope.commit().await?;

        Ok(voucher)
    }

    pub async fn approve_voucher(
        &self,
        tenant_id: Uuid,
        voucher_id: Uuid,
        approved_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Voucher, TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let before: Voucher = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_no, voucher_date, period, voucher_type, total_debit, total_credit, status, description, created_by, approved_by, posted_by, created_at, updated_at FROM finance.core_finance_vouchers WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2 AND status = 'submitted'"),
        )
        .bind(tenant_id)
        .bind(voucher_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("只有已提交凭证可以审核，或凭证已不存在".to_string())
        })?;

        before.status.validate_approve().map_err(|e| {
            let ModelValidationError::InvalidStatus(msg) = e;
            TopemsError::ValidationFailed(msg)
        })?;

        let voucher = sqlx::query_as(
            only_own_schema_query!("finance", "UPDATE finance.core_finance_vouchers SET status = 'approved', approved_by = $3, updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $1 AND id = $2 AND status = 'submitted' AND deleted_at IS NULL
             RETURNING *"),
        )
        .bind(tenant_id)
        .bind(voucher_id)
        .bind(approved_by)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("凭证状态已被并发修改，审核失败".to_string())
        })?;

        scope.commit().await?;

        Ok(voucher)
    }

    pub async fn reject_voucher(
        &self,
        tenant_id: Uuid,
        voucher_id: Uuid,
        _rejected_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Voucher, TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let before: Voucher = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_no, voucher_date, period, voucher_type, total_debit, total_credit, status, description, created_by, approved_by, posted_by, created_at, updated_at FROM finance.core_finance_vouchers WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2 AND status = 'submitted'"),
        )
        .bind(tenant_id)
        .bind(voucher_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("只有已提交凭证可以驳回，或凭证已不存在".to_string())
        })?;

        before.status.validate_reject().map_err(|e| {
            let ModelValidationError::InvalidStatus(msg) = e;
            TopemsError::ValidationFailed(msg)
        })?;

        let voucher = sqlx::query_as(
            only_own_schema_query!("finance", "UPDATE finance.core_finance_vouchers SET status = 'rejected', updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $1 AND id = $2 AND status = 'submitted' AND deleted_at IS NULL
             RETURNING *"),
        )
        .bind(tenant_id)
        .bind(voucher_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("凭证状态已被并发修改，驳回失败".to_string())
        })?;

        scope.commit().await?;

        Ok(voucher)
    }

    pub async fn post_voucher(
        &self,
        tenant_id: Uuid,
        voucher_id: Uuid,
        posted_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Voucher, TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let voucher: Voucher = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_no, voucher_date, period, voucher_type, total_debit, total_credit, status, description, created_by, approved_by, posted_by, created_at, updated_at FROM finance.core_finance_vouchers WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2 AND status = 'approved'"),
        )
        .bind(tenant_id)
        .bind(voucher_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("只有已审核凭证可以过账，或凭证已不存在".to_string())
        })?;

        voucher.status.validate_post().map_err(|e| {
            let ModelValidationError::InvalidStatus(msg) = e;
            TopemsError::ValidationFailed(msg)
        })?;

        // 记账主体：过账写入 ledger/aux_balances 必须带公司维度
        let company_id: Uuid = sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
            "finance",
            "SELECT company_id FROM finance.core_finance_vouchers WHERE id = $1"
        ))
        .bind(voucher_id)
        .fetch_one(&mut scope)
        .await?
        .ok_or_else(|| TopemsError::ValidationFailed("凭证缺少公司归属，拒绝过账".to_string()))?;

        let period_month_str = &voucher.period;
        let (p_year, p_month): (i32, i32) = match parse_period_str(period_month_str) {
            Ok(v) => v,
            Err(_) => {
                return Err(TopemsError::ValidationFailed(
                    "无效的会计期间格式".to_string(),
                ))
            }
        };
        let period_status: Option<String> = sqlx::query_scalar(
            only_own_schema_query!("finance", "SELECT status::text FROM finance.core_finance_periods WHERE tenant_id = $1 AND year = $2 AND month = $3")
        )
        .bind(tenant_id)
        .bind(p_year)
        .bind(p_month)
        .fetch_optional(&mut scope)
        .await?;
        if let Some(status_str) = period_status {
            let status = match status_str.as_str() {
                "open" => PeriodStatus::Open,
                "closing" => PeriodStatus::Closing,
                "closed" => PeriodStatus::Closed,
                _ => PeriodStatus::Closed,
            };
            status
                .validate_create_entry()
                .map_err(|e| TopemsError::ValidationFailed(format!("凭证期间不允许过账：{}", e)))?;
        }

        let lines: Vec<VoucherLine> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_id, line_no, account_id, account_code, account_name, description, debit, credit, project_id, department_id, aux_type, aux_id, cash_flow_item, created_at FROM finance.core_finance_voucher_lines WHERE voucher_id = $1 ORDER BY line_no"),
        )
        .bind(voucher.id)
        .fetch_all(&mut scope)
        .await?;

        // 事务包裹：过账全链路（ledger 写入 + aux_balances upsert + 状态更新）原子化，
        // 中途失败整体回滚，杜绝部分写入导致的重复过账（幂等靠状态原子门保证）
        for line in &lines {
            // 余额读取必须落在本事务内：calculate_account_balance 先对账户主行
            // SELECT ... FOR UPDATE 加行锁，将同一账户的并发过账串行化，再在本事务内
            // 汇总 ledger（可见本事务已插入的分录），杜绝事务外独立连接读余额导致的并发丢更新
            let balance = self
                .calculate_account_balance(&mut scope, tenant_id, line.account_id)
                .await?;
            let new_balance = if line.debit > Decimal::ZERO {
                balance + line.debit - line.credit
            } else {
                balance - line.credit + line.debit
            };

            sqlx::query(
                only_own_schema_query!("finance", "INSERT INTO finance.core_finance_ledger (tenant_id, company_id, account_id, account_code, account_name, voucher_id, voucher_no, voucher_date, period, description, debit, credit, balance, aux_id, cash_flow_item)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)"),
            )
            .bind(tenant_id)
            .bind(company_id)
            .bind(line.account_id)
            .bind(line.account_code.clone())
            .bind(line.account_name.clone())
            .bind(voucher.id)
            .bind(voucher.voucher_no.clone())
            .bind(voucher.voucher_date)
            .bind(voucher.period.clone())
            .bind(line.description.clone())
            .bind(line.debit)
            .bind(line.credit)
            .bind(new_balance)
            .bind(line.aux_id)
            .bind(line.cash_flow_item.clone())
            .execute(&mut scope)
            .await?;

            // 辅助核算余额：凭证行带 aux 时同步 upsert aux_balances（按 租户+科目+aux+期间 累加）
            if let (Some(aux_type), Some(aux_id)) = (line.aux_type.as_deref(), line.aux_id) {
                sqlx::query(only_own_schema_query!("finance", r#"
                    INSERT INTO finance.core_finance_aux_balances (tenant_id, company_id, account_id, aux_type, aux_id, period, debit_balance, credit_balance)
                    VALUES ($1, $2, $3, $4::public.aux_type, $5, $6, $7, $8)
                    ON CONFLICT (tenant_id, company_id, account_id, aux_type, aux_id, period)
                    DO UPDATE SET debit_balance = finance.core_finance_aux_balances.debit_balance + EXCLUDED.debit_balance,
                                  credit_balance = finance.core_finance_aux_balances.credit_balance + EXCLUDED.credit_balance,
                                  updated_at = CURRENT_TIMESTAMP
                "#))
                .bind(tenant_id)
                .bind(company_id)
                .bind(line.account_id)
                .bind(aux_type)
                .bind(aux_id)
                .bind(voucher.period.clone())
                .bind(line.debit)
                .bind(line.credit)
                .execute(&mut scope)
                .await?;
            }
        }

        // 幂等状态原子门：仅 approved 状态可过账。并发/重试时状态已变 → UPDATE 0 行 → 回滚拒绝
        let updated_voucher = sqlx::query_as(
            only_own_schema_query!("finance", "UPDATE finance.core_finance_vouchers SET status = 'posted', posted_by = $3, updated_at = CURRENT_TIMESTAMP
             WHERE tenant_id = $1 AND id = $2 AND status = 'approved' AND deleted_at IS NULL
             RETURNING *"),
        )
        .bind(tenant_id)
        .bind(voucher_id)
        .bind(posted_by)
        .fetch_optional(&mut scope)
        .await?;

        let updated_voucher = updated_voucher.ok_or_else(|| {
            TopemsError::ValidationFailed(
                "凭证状态不允许过账：可能已过账或状态已被其他操作修改".to_string(),
            )
        })?;

        scope.commit().await?;

        Ok(updated_voucher)
    }

    /// 在过账事务内计算账户余额。
    ///
    /// 先对 `core_finance_accounts` 账户主行 `SELECT ... FOR UPDATE` 加行锁：
    /// 同一账户的并发过账事务在此串行排队，后者待前者提交后再读余额，保证累计链正确；
    /// 随后在同一事务内汇总 ledger（本事务内已插入的分录对自身可见），
    /// 替代原先走独立连接、事务外读余额的并发丢更新模式。
    /// 账户主行不存在时跳过加锁，退化为普通汇总（不阻断既有流程）。
    pub(super) async fn calculate_account_balance(
        &self,
        tx: &mut topems_shared_db::scope::ScopedTxn<'_>,
        tenant_id: Uuid,
        account_id: Uuid,
    ) -> Result<Decimal, TopemsError> {
        // 行锁：仅锁存在的账户主行；多笔凭证行命中同一账户时由本事务重入持有
        let _: Option<(Uuid,)> = sqlx::query_as(only_own_schema_query!(
            "finance",
            "SELECT id FROM finance.core_finance_accounts WHERE tenant_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(tenant_id)
        .bind(account_id)
        .fetch_optional(&mut *tx)
        .await?;

        let result: (Option<Decimal>,) = sqlx::query_as(only_own_schema_query!(
            "finance",
            "SELECT COALESCE(SUM(debit - credit), 0) as balance FROM finance.core_finance_ledger
             WHERE deleted_at IS NULL AND tenant_id = $1 AND account_id = $2"
        ))
        .bind(tenant_id)
        .bind(account_id)
        .fetch_one(tx)
        .await?;

        Ok(result.0.unwrap_or(Decimal::ZERO))
    }

    pub async fn get_voucher(
        &self,
        tenant_id: Uuid,
        voucher_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<VoucherResponse, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let voucher: Voucher =
            sqlx::query_as(only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_no, voucher_date, period, voucher_type, total_debit, total_credit, status, description, created_by, approved_by, posted_by, created_at, updated_at FROM finance.core_finance_vouchers WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND id = $2"))
                .bind(tenant_id)
                .bind(voucher_id)
                .fetch_one(&mut scope)
                .await?;

        let lines: Vec<VoucherLine> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_id, line_no, account_id, account_code, account_name, description, debit, credit, project_id, department_id, aux_type, aux_id, cash_flow_item, created_at FROM finance.core_finance_voucher_lines WHERE voucher_id = $1 ORDER BY line_no"),
        )
        .bind(voucher.id)
        .fetch_all(&mut scope)
        .await?;

        Ok(VoucherResponse {
            id: voucher.id,
            voucher_no: voucher.voucher_no,
            voucher_date: voucher.voucher_date,
            voucher_type: voucher.voucher_type,
            status: voucher.status,
            total_debit: voucher.total_debit,
            total_credit: voucher.total_credit,
            lines,
            description: voucher.description,
            created_at: voucher.created_at,
        })
    }

    pub async fn list_vouchers(
        &self,
        tenant_id: Uuid,
        status: Option<VoucherStatus>,
        period: Option<String>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Vec<Voucher>, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        // 枚举参数按文本绑定 + SQL 显式转型：避免 sqlx 在无缓存连接上为未知自定义类型
        // 额外发一次 pg_type 自省（简单协议会覆盖 unnamed 语句槽，触发 26000）。
        let query = "SELECT id, tenant_id, voucher_no, voucher_date, period, voucher_type, total_debit, total_credit, status, description, created_by, approved_by, posted_by, created_at, updated_at FROM finance.core_finance_vouchers WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND ($2::text IS NULL OR status = $2::public.voucher_status) AND ($3::text IS NULL OR period = $3) ORDER BY voucher_date DESC";

        let query_builder = sqlx::query_as(query)
            .bind(tenant_id)
            .bind(status.as_ref().map(ToString::to_string))
            .bind(period.as_deref());

        let vouchers = query_builder.fetch_all(&mut scope).await?;

        Ok(vouchers)
    }

    pub async fn batch_submit_vouchers(
        &self,
        tenant_id: Uuid,
        voucher_ids: Vec<Uuid>,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<BatchVoucherResponse, TopemsError> {
        let mut results = Vec::new();
        let mut success_count = 0;
        let mut fail_count = 0;

        for voucher_id in voucher_ids {
            match self.submit_voucher(tenant_id, voucher_id, txn).await {
                Ok(voucher) => {
                    success_count += 1;
                    results.push(BatchVoucherResult {
                        voucher_id,
                        voucher_no: Some(voucher.voucher_no),
                        success: true,
                        message: "提交成功".to_string(),
                    });
                }
                Err(e) => {
                    fail_count += 1;
                    results.push(BatchVoucherResult {
                        voucher_id,
                        voucher_no: None,
                        success: false,
                        message: e.to_string(),
                    });
                }
            }
        }

        Ok(BatchVoucherResponse {
            success_count,
            fail_count,
            results,
        })
    }

    pub async fn batch_approve_vouchers(
        &self,
        tenant_id: Uuid,
        voucher_ids: Vec<Uuid>,
        approved_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<BatchVoucherResponse, TopemsError> {
        let mut results = Vec::new();
        let mut success_count = 0;
        let mut fail_count = 0;

        for voucher_id in voucher_ids {
            match self
                .approve_voucher(tenant_id, voucher_id, approved_by, txn)
                .await
            {
                Ok(voucher) => {
                    success_count += 1;
                    results.push(BatchVoucherResult {
                        voucher_id,
                        voucher_no: Some(voucher.voucher_no),
                        success: true,
                        message: "审批成功".to_string(),
                    });
                }
                Err(e) => {
                    fail_count += 1;
                    results.push(BatchVoucherResult {
                        voucher_id,
                        voucher_no: None,
                        success: false,
                        message: e.to_string(),
                    });
                }
            }
        }

        Ok(BatchVoucherResponse {
            success_count,
            fail_count,
            results,
        })
    }

    pub async fn batch_post_vouchers(
        &self,
        tenant_id: Uuid,
        voucher_ids: Vec<Uuid>,
        posted_by: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<BatchVoucherResponse, TopemsError> {
        let mut results = Vec::new();
        let mut success_count = 0;
        let mut fail_count = 0;

        for voucher_id in voucher_ids {
            match self
                .post_voucher(tenant_id, voucher_id, posted_by, txn)
                .await
            {
                Ok(voucher) => {
                    success_count += 1;
                    results.push(BatchVoucherResult {
                        voucher_id,
                        voucher_no: Some(voucher.voucher_no),
                        success: true,
                        message: "过账成功".to_string(),
                    });
                }
                Err(e) => {
                    fail_count += 1;
                    results.push(BatchVoucherResult {
                        voucher_id,
                        voucher_no: None,
                        success: false,
                        message: e.to_string(),
                    });
                }
            }
        }

        Ok(BatchVoucherResponse {
            success_count,
            fail_count,
            results,
        })
    }

    pub async fn export_vouchers(
        &self,
        tenant_id: Uuid,
        req: ExportVoucherRequest,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<ExportVoucherResponse, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let status_param = req.status.map(|s| s.to_string());
        let period_param = req.period.clone();
        let ids_param = if req.voucher_ids.is_empty() {
            None
        } else {
            Some(req.voucher_ids.clone())
        };

        let query = "SELECT v.*, vl.* FROM finance.core_finance_vouchers v JOIN finance.core_finance_voucher_lines vl ON v.id = vl.voucher_id WHERE (v.tenant_id = $1::uuid) AND ($2::text IS NULL OR v.status = $2::public.voucher_status) AND ($3::text IS NULL OR v.period = $3) AND ($4::uuid[] IS NULL OR v.id = ANY($4::uuid[]))";

        let qb = sqlx::query(query)
            .bind(tenant_id)
            .bind(status_param.as_deref())
            .bind(period_param.as_deref())
            .bind(ids_param.as_deref());

        let rows = qb.fetch_all(&mut scope).await?;

        let mut total_debit = Decimal::ZERO;
        let mut total_credit = Decimal::ZERO;
        let mut export_rows = Vec::new();

        for row in rows {
            let voucher_no: String = row.get("voucher_no");
            let voucher_date: DateTime<Utc> = row.get("voucher_date");
            let period: String = row.get("period");
            let voucher_type: VoucherType = row.get("voucher_type");
            let status: VoucherStatus = row.get("status");
            let line_no: i32 = row.get("line_no");
            let account_code: String = row.get("account_code");
            let account_name: String = row.get("account_name");
            let description: Option<String> = row.get("description");
            let debit: Decimal = row.get("debit");
            let credit: Decimal = row.get("credit");
            let created_by: String = row.get("created_by");

            total_debit += debit;
            total_credit += credit;

            export_rows.push(VoucherExportRow {
                voucher_no,
                voucher_date: voucher_date.to_rfc3339(),
                period,
                voucher_type: voucher_type.to_string(),
                status: status.to_string(),
                line_no,
                account_code,
                account_name,
                description,
                debit,
                credit,
                project_name: None,
                department_name: None,
                created_by,
            });
        }

        let json_data = serde_json::to_string(&export_rows).map_err(|e| {
            TopemsError::Internal(format!("Failed to serialize export data: {}", e))
        })?;

        Ok(ExportVoucherResponse {
            file_name: format!("vouchers_export_{}.json", Utc::now().timestamp()),
            format: req.format,
            total_count: export_rows.len(),
            total_debit,
            total_credit,
            file_data: json_data,
            created_at: Utc::now(),
        })
    }

    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap
    )]
    /// V39.0 Phase 7: 更新凭证（仅 draft/submitted/rejected 状态可更新）
    pub async fn update_voucher(
        &self,
        tenant_id: Uuid,
        voucher_id: Uuid,
        req: UpdateVoucherRequest,
        _updated_by: &str,
        locale: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<VoucherResponse, TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let existing: Voucher =
            sqlx::query_as(only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_no, voucher_date, period, voucher_type, total_debit, total_credit, status, description, created_by, approved_by, posted_by, created_at, updated_at FROM finance.core_finance_vouchers WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2"))
                .bind(tenant_id)
                .bind(voucher_id)
                .fetch_optional(&mut scope)
                .await?
                .ok_or_else(|| {
                    TopemsError::ValidationFailed(
                        "凭证不存在或已删除，不能编辑".to_string(),
                    )
                })?;

        if let Err(err) = existing.status.validate_edit() {
            return Err(TopemsError::ValidationFailed(err.to_string()));
        }

        let voucher_date = req.voucher_date.unwrap_or(existing.voucher_date);
        let voucher_type = req.voucher_type.unwrap_or(existing.voucher_type);
        let description = req.description.or(existing.description);

        let period = format!("{:04}{:02}", voucher_date.year(), voucher_date.month());

        if let Some(ref lines) = req.lines {
            let total_debit: Decimal = lines.iter().map(|l| l.debit).sum();
            let total_credit: Decimal = lines.iter().map(|l| l.credit).sum();

            if (total_debit - total_credit).abs() > Decimal::new(1, 4) {
                return Err(TopemsError::ValidationFailed("借贷不平".to_string()));
            }

            let updated_row = sqlx::query(
                only_own_schema_query!("finance", "UPDATE finance.core_finance_vouchers SET voucher_date = $1, period = $2, voucher_type = $3, description = $4, total_debit = $5, total_credit = $6, updated_at = CURRENT_TIMESTAMP WHERE tenant_id = $7 AND id = $8 AND status::text = $9 AND deleted_at IS NULL"),
            )
            .bind(voucher_date)
            .bind(&period)
            .bind(&voucher_type)
            .bind(&description)
            .bind(total_debit)
            .bind(total_credit)
            .bind(tenant_id)
            .bind(voucher_id)
            .bind(existing.status.to_string())
            .execute(&mut scope)
            .await?;
            if updated_row.rows_affected() == 0 {
                return Err(TopemsError::ValidationFailed(
                    "凭证状态已变化或已删除，请刷新后重试".to_string(),
                ));
            }

            sqlx::query(only_own_schema_query!(
                "finance",
                "DELETE FROM finance.core_finance_voucher_lines WHERE voucher_id = $1 AND tenant_id = $2"
            ))
            .bind(voucher_id)
            .bind(tenant_id)
            .execute(&mut scope)
            .await?;

            let company_id: Uuid = sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
                "finance",
                "SELECT company_id FROM finance.core_finance_vouchers \
                 WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
            ))
            .bind(voucher_id)
            .bind(tenant_id)
            .fetch_one(&mut scope)
            .await?
            .ok_or_else(|| {
                TopemsError::ValidationFailed("凭证缺少公司归属，拒绝更新分录".to_string())
            })?;

            // 释放写作用域：科目校验各自复用同一请求事务的读作用域。
            scope.commit().await?;

            let mut accounts = Vec::with_capacity(lines.len());
            for line in lines {
                accounts.push(
                    self.get_account_by_code(tenant_id, &line.account_code, locale, txn)
                        .await?,
                );
            }

            let mut scope = self.write_scope(txn).await?;

            let mut new_lines = Vec::new();
            for (i, line) in lines.iter().enumerate() {
                let account = &accounts[i];

                let voucher_line = sqlx::query_as(
                    only_own_schema_query!("finance", "INSERT INTO finance.core_finance_voucher_lines (voucher_id, line_no, account_id, account_code, account_name, description, debit, credit, project_id, department_id, tenant_id, company_id, cash_flow_item)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
                     RETURNING *"),
                )
                .bind(voucher_id)
                .bind(i as i32 + 1)
                .bind(account.id)
                .bind(&account.code)
                .bind(&account.name)
                .bind(line.description.clone())
                .bind(line.debit)
                .bind(line.credit)
                .bind(line.project_id)
                .bind(line.department_id)
                .bind(tenant_id)
                .bind(company_id)
                .bind(line.cash_flow_item.clone())
                .fetch_one(&mut scope)
                .await?;

                new_lines.push(voucher_line);
            }

            let updated: Voucher = sqlx::query_as(
                only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_no, voucher_date, period, voucher_type, total_debit, total_credit, status, description, created_by, approved_by, posted_by, created_at, updated_at FROM finance.core_finance_vouchers WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2"),
            )
            .bind(tenant_id)
            .bind(voucher_id)
            .fetch_one(&mut scope)
            .await?;

            scope.commit().await?;

            Ok(VoucherResponse {
                id: updated.id,
                voucher_no: updated.voucher_no,
                voucher_date: updated.voucher_date,
                voucher_type: updated.voucher_type,
                status: updated.status,
                total_debit: updated.total_debit,
                total_credit: updated.total_credit,
                lines: new_lines,
                description: updated.description,
                created_at: updated.created_at,
            })
        } else {
            let updated: Option<Voucher> = sqlx::query_as(
                only_own_schema_query!("finance", "UPDATE finance.core_finance_vouchers SET voucher_date = $1, period = $2, voucher_type = $3, description = $4, updated_at = CURRENT_TIMESTAMP WHERE tenant_id = $5 AND id = $6 AND status::text = $7 AND deleted_at IS NULL RETURNING *"),
            )
            .bind(voucher_date)
            .bind(&period)
            .bind(&voucher_type)
            .bind(&description)
            .bind(tenant_id)
            .bind(voucher_id)
            .bind(existing.status.to_string())
            .fetch_optional(&mut scope)
            .await?;
            let Some(updated) = updated else {
                return Err(TopemsError::ValidationFailed(
                    "凭证状态已变化或已删除，请刷新后重试".to_string(),
                ));
            };

            let existing_lines: Vec<VoucherLine> = sqlx::query_as(
                only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_id, line_no, account_id, account_code, account_name, description, debit, credit, project_id, department_id, aux_type, aux_id, cash_flow_item, created_at FROM finance.core_finance_voucher_lines WHERE voucher_id = $1 ORDER BY line_no"),
            )
            .bind(voucher_id)
            .fetch_all(&mut scope)
            .await?;

            scope.commit().await?;

            Ok(VoucherResponse {
                id: updated.id,
                voucher_no: updated.voucher_no,
                voucher_date: updated.voucher_date,
                voucher_type: updated.voucher_type,
                status: updated.status,
                total_debit: updated.total_debit,
                total_credit: updated.total_credit,
                lines: existing_lines,
                description: updated.description,
                created_at: updated.created_at,
            })
        }
    }

    /// V39.0 Phase 7: 删除凭证（仅 draft/submitted/rejected/cancelled 状态可删除）
    pub async fn delete_voucher(
        &self,
        tenant_id: Uuid,
        voucher_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(), TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let existing: Voucher =
            sqlx::query_as(only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_no, voucher_date, period, voucher_type, total_debit, total_credit, status, description, created_by, approved_by, posted_by, created_at, updated_at FROM finance.core_finance_vouchers WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2"))
                .bind(tenant_id)
                .bind(voucher_id)
                .fetch_optional(&mut scope)
                .await?
                .ok_or_else(|| TopemsError::NotFound("凭证不存在".to_string()))?;

        if !existing.status.can_delete() {
            return Err(TopemsError::ValidationFailed(format!(
                "凭证状态 {} 不允许删除；仅 draft/submitted/rejected/cancelled 可删除",
                existing.status
            )));
        }
        let current_status = existing.status.to_string();

        sqlx::query(only_own_schema_query!(
            "finance",
            "DELETE FROM finance.core_finance_voucher_lines WHERE voucher_id = $1 AND tenant_id = $2"
        ))
        .bind(voucher_id)
        .bind(tenant_id)
        .execute(&mut scope)
        .await?;

        let delete_result = sqlx::query(
            only_own_schema_query!("finance", "UPDATE finance.core_finance_vouchers SET deleted_at = NOW() WHERE tenant_id = $1 AND id = $2 AND status::text = $3 AND deleted_at IS NULL"),
        )
        .bind(tenant_id)
        .bind(voucher_id)
        .bind(&current_status)
        .execute(&mut scope)
        .await?;
        if delete_result.rows_affected() == 0 {
            return Err(TopemsError::ValidationFailed(
                "凭证状态已被并发修改，删除失败".to_string(),
            ));
        }

        scope.commit().await?;

        Ok(())
    }

    /// V39.0 Phase 7: 反过账凭证（将已过账凭证回退到 approved 状态，并删除相关总账分录）
    pub async fn unpost_voucher(
        &self,
        tenant_id: Uuid,
        voucher_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<Voucher, TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let existing: Voucher =
            sqlx::query_as(only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_no, voucher_date, period, voucher_type, total_debit, total_credit, status, description, created_by, approved_by, posted_by, created_at, updated_at FROM finance.core_finance_vouchers WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2"))
                .bind(tenant_id)
                .bind(voucher_id)
                .fetch_optional(&mut scope)
                .await?
                .ok_or_else(|| TopemsError::NotFound("凭证不存在".to_string()))?;

        existing.status.validate_unpost().map_err(|e| {
            let ModelValidationError::InvalidStatus(msg) = e;
            TopemsError::ValidationFailed(msg)
        })?;

        // 先原子认领 posted → approved，再回滚账簿；并发反过账或已取消时直接失败，
        // 避免 ledger 已被软删但凭证状态没有成功回退。
        let voucher = sqlx::query_as(
            only_own_schema_query!("finance", "UPDATE finance.core_finance_vouchers SET status = 'approved', posted_by = NULL, updated_at = CURRENT_TIMESTAMP WHERE tenant_id = $1 AND id = $2 AND status = 'posted' AND deleted_at IS NULL RETURNING *"),
        )
        .bind(tenant_id)
        .bind(voucher_id)
        .fetch_optional(&mut scope)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed(
                "凭证状态已被并发修改，只有已过账凭证可以反过账".to_string(),
            )
        })?;

        sqlx::query(only_own_schema_query!("finance", "UPDATE finance.core_finance_ledger SET deleted_at = NOW() WHERE tenant_id = $1 AND voucher_id = $2"))
            .bind(tenant_id)
            .bind(voucher_id)
            .execute(&mut scope)
            .await?;

        // 辅助核算余额回滚：按该凭证的 aux 行减回 aux_balances（软删 ledger 的同时）
        let aux_lines: Vec<(Uuid, Uuid, String, Uuid, Decimal, Decimal)> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT company_id, account_id, aux_type, aux_id, debit, credit FROM finance.core_finance_voucher_lines WHERE tenant_id = $1 AND voucher_id = $2 AND aux_id IS NOT NULL AND deleted_at IS NULL"),
        )
        .bind(tenant_id)
        .bind(voucher_id)
        .fetch_all(&mut scope)
        .await?;
        for (company_id, account_id, aux_type, aux_id, debit, credit) in aux_lines {
            sqlx::query(only_own_schema_query!("finance", "UPDATE finance.core_finance_aux_balances
                SET debit_balance = GREATEST(debit_balance - $4, 0), credit_balance = GREATEST(credit_balance - $5, 0), updated_at = CURRENT_TIMESTAMP
                WHERE tenant_id = $1 AND company_id = $2 AND account_id = $3 AND aux_type = $6::public.aux_type AND aux_id = $7 AND period = $8"))
                .bind(tenant_id)
                .bind(company_id)
                .bind(account_id)
                .bind(debit)
                .bind(credit)
                .bind(aux_type)
                .bind(aux_id)
                .bind(&existing.period)
                .execute(&mut scope)
                .await?;
        }

        scope.commit().await?;

        Ok(voucher)
    }

    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap
    )]
    pub(super) async fn create_voucher_with_tx(
        &self,
        tx: &mut topems_shared_db::scope::ScopedTxn<'_>,
        tenant_id: Uuid,
        req: CreateVoucherRequest,
        created_by: &str,
        locale: &str,
    ) -> Result<VoucherResponse, TopemsError> {
        let period = format!(
            "{:04}{:02}",
            req.voucher_date.year(),
            req.voucher_date.month()
        );

        let total_debit: Decimal = req.lines.iter().map(|l| l.debit).sum();
        let total_credit: Decimal = req.lines.iter().map(|l| l.credit).sum();

        let company_id = resolve_tenant_company(&mut *tx, tenant_id).await?;

        let voucher_no = self
            .next_voucher_no_in_scope(
                &mut *tx,
                tenant_id,
                company_id,
                &period,
                req.voucher_type.clone(),
            )
            .await?;

        let voucher: Voucher = sqlx::query_as(
            only_own_schema_query!("finance", "INSERT INTO finance.core_finance_vouchers (tenant_id, company_id, voucher_no, voucher_date, period, voucher_type, total_debit, total_credit, status, description, created_by)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'draft', $9, $10)
             RETURNING *"),
        )
        .bind(tenant_id)
        .bind(company_id)
        .bind(voucher_no)
        .bind(req.voucher_date)
        .bind(period)
        .bind(req.voucher_type)
        .bind(total_debit)
        .bind(total_credit)
        .bind(req.description)
        .bind(created_by)
        .fetch_one(&mut *tx)
        .await?;

        let mut lines = Vec::new();
        for (i, line) in req.lines.iter().enumerate() {
            let account: Account = sqlx::query_as(
                only_own_schema_query!("finance", "SELECT id, tenant_id, code, CASE WHEN $3 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, parent_id, account_type, level, currency, is_enabled, description, name_en, full_name, balance_direction, type, parent_code, haschildren, is_cash_flow, enable_quantity, unit, enable_foreign_currency, default_currency, is_detail, status, created_by, updated_by, created_at, updated_at FROM finance.core_finance_accounts WHERE tenant_id = $1 AND code = $2"),
            )
            .bind(tenant_id)
            .bind(&line.account_code)
            .bind(locale)
            .fetch_one(&mut *tx)
            .await?;

            let voucher_line: VoucherLine = sqlx::query_as(
                only_own_schema_query!("finance", "INSERT INTO finance.core_finance_voucher_lines (voucher_id, line_no, account_id, account_code, account_name, description, debit, credit, project_id, department_id, tenant_id, company_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
                 RETURNING *"),
            )
            .bind(voucher.id)
            .bind(i as i32 + 1)
            .bind(account.id)
            .bind(account.code)
            .bind(account.name)
            .bind(line.description.clone())
            .bind(line.debit)
            .bind(line.credit)
            .bind(line.project_id)
            .bind(line.department_id)
                .bind(tenant_id)
            .bind(company_id)
            .fetch_one(&mut *tx)
            .await?;

            lines.push(voucher_line);
        }

        Ok(VoucherResponse {
            id: voucher.id,
            voucher_no: voucher.voucher_no,
            voucher_date: voucher.voucher_date,
            voucher_type: voucher.voucher_type,
            status: voucher.status,
            total_debit: voucher.total_debit,
            total_credit: voucher.total_credit,
            lines,
            description: voucher.description,
            created_at: voucher.created_at,
        })
    }

    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap
    )]
    pub(super) async fn update_voucher_lines_with_tx(
        &self,
        tx: &mut topems_shared_db::scope::ScopedTxn<'_>,
        tenant_id: Uuid,
        voucher_id: Uuid,
        lines: Vec<VoucherLineRequest>,
        _updated_by: &str,
        locale: &str,
    ) -> Result<(), TopemsError> {
        let total_debit: Decimal = lines.iter().map(|l| l.debit).sum();
        let total_credit: Decimal = lines.iter().map(|l| l.credit).sum();

        let updated = sqlx::query(
            only_own_schema_query!("finance", "UPDATE finance.core_finance_vouchers SET total_debit = $1, total_credit = $2, updated_at = NOW() WHERE id = $3 AND tenant_id = $4 AND status::text = 'draft' AND deleted_at IS NULL"),
        )
        .bind(total_debit)
        .bind(total_credit)
        .bind(voucher_id)
        .bind(tenant_id)
        .execute(&mut *tx)
        .await?;
        if updated.rows_affected() == 0 {
            return Err(TopemsError::ValidationFailed(
                "凭证状态已变化，请刷新后重试".to_string(),
            ));
        }

        let company_id: Uuid = sqlx::query_scalar::<_, Option<Uuid>>(only_own_schema_query!(
            "finance",
            "SELECT company_id FROM finance.core_finance_vouchers \
             WHERE id = $1 AND tenant_id = $2 AND deleted_at IS NULL"
        ))
        .bind(voucher_id)
        .bind(tenant_id)
        .fetch_one(&mut *tx)
        .await?
        .ok_or_else(|| {
            TopemsError::ValidationFailed("凭证缺少公司归属，拒绝更新分录".to_string())
        })?;

        for (i, line) in lines.iter().enumerate() {
            let account: Account = sqlx::query_as(
                only_own_schema_query!("finance", "SELECT id, tenant_id, code, CASE WHEN $3 = 'en' THEN COALESCE(name_en, name) ELSE name END AS name, parent_id, account_type, level, currency, is_enabled, description, name_en, full_name, balance_direction, type, parent_code, haschildren, is_cash_flow, enable_quantity, unit, enable_foreign_currency, default_currency, is_detail, status, created_by, updated_by, created_at, updated_at FROM finance.core_finance_accounts WHERE tenant_id = $1 AND code = $2"),
            )
            .bind(tenant_id)
            .bind(&line.account_code)
            .bind(locale)
            .fetch_one(&mut *tx)
            .await?;

            sqlx::query(
                only_own_schema_query!("finance", "INSERT INTO finance.core_finance_voucher_lines (voucher_id, line_no, account_id, account_code, account_name, description, debit, credit, project_id, department_id, tenant_id, company_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)"),
            )
            .bind(voucher_id)
            .bind(i as i32 + 1)
            .bind(account.id)
            .bind(account.code)
            .bind(account.name)
            .bind(line.description.clone())
            .bind(line.debit)
            .bind(line.credit)
            .bind(line.project_id)
            .bind(line.department_id)
            .bind(tenant_id)
            .bind(company_id)
            .execute(&mut *tx)
            .await?;
        }

        Ok(())
    }
}

use super::trial_balance::calculate_trial_balance;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum PostValidationError {
    InvalidVoucherStatus {
        actual: VoucherStatus,
    },
    PeriodMismatch {
        voucher_period: String,
        period_id: String,
    },
    PeriodNotOpen {
        actual: PeriodStatus,
    },
    EmptyEntries,
    TrialBalanceUnbalanced {
        debit: Decimal,
        credit: Decimal,
    },
    InvalidEntryAmount {
        index: usize,
        field: &'static str,
        amount: Decimal,
    },
    EmptyAccountCode {
        index: usize,
    },
}

impl fmt::Display for PostValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PostValidationError::InvalidVoucherStatus { actual } => {
                write!(
                    f,
                    "invalid voucher status for posting: expected Draft or Pending/Approved, actual {:?}",
                    actual
                )
            }
            PostValidationError::PeriodMismatch {
                voucher_period,
                period_id,
            } => {
                write!(
                    f,
                    "voucher period {} does not match target period {}",
                    voucher_period, period_id
                )
            }
            PostValidationError::PeriodNotOpen { actual } => {
                write!(
                    f,
                    "cannot post to non-Open period, actual status: {:?}",
                    actual
                )
            }
            PostValidationError::EmptyEntries => {
                write!(f, "voucher has no entries, cannot post")
            }
            PostValidationError::TrialBalanceUnbalanced { debit, credit } => {
                write!(
                    f,
                    "trial balance unbalanced for posting: debit {} != credit {}",
                    debit, credit
                )
            }
            PostValidationError::InvalidEntryAmount {
                index,
                field,
                amount,
            } => {
                write!(
                    f,
                    "entry at index {} has non-positive {} amount: {}",
                    index, field, amount
                )
            }
            PostValidationError::EmptyAccountCode { index } => {
                write!(f, "entry at index {} has empty account_code", index)
            }
        }
    }
}

impl std::error::Error for PostValidationError {}

#[derive(Debug, Clone)]
pub struct PostJournalEntry {
    pub voucher_no: String,
    pub voucher_date: DateTime<Utc>,
    pub account_code: String,
    pub account_name: String,
    pub description: Option<String>,
    pub debit: Decimal,
    pub credit: Decimal,
}

impl From<PostJournalEntry> for JournalEntry {
    fn from(e: PostJournalEntry) -> Self {
        JournalEntry {
            voucher_no: e.voucher_no,
            voucher_date: e.voucher_date,
            account_code: e.account_code,
            account_name: e.account_name,
            description: e.description,
            debit: e.debit,
            credit: e.credit,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PostVoucherInput {
    pub status: VoucherStatus,
    pub period_id: String,
    pub entries: Vec<PostJournalEntry>,
}

#[derive(Debug, Clone)]
pub struct PostPeriodInput {
    pub id: String,
    pub status: PeriodStatus,
}

pub fn validate_post_entry(
    voucher: &PostVoucherInput,
    period: &PostPeriodInput,
) -> Result<(), PostValidationError> {
    if !matches!(
        voucher.status,
        VoucherStatus::Draft | VoucherStatus::Submitted | VoucherStatus::Approved
    ) {
        return Err(PostValidationError::InvalidVoucherStatus {
            actual: voucher.status.clone(),
        });
    }

    if voucher.period_id != period.id {
        return Err(PostValidationError::PeriodMismatch {
            voucher_period: voucher.period_id.clone(),
            period_id: period.id.clone(),
        });
    }

    if !matches!(period.status, PeriodStatus::Open | PeriodStatus::Closing) {
        return Err(PostValidationError::PeriodNotOpen {
            actual: period.status.clone(),
        });
    }

    if voucher.entries.is_empty() {
        return Err(PostValidationError::EmptyEntries);
    }

    for (i, entry) in voucher.entries.iter().enumerate() {
        if entry.account_code.trim().is_empty() {
            return Err(PostValidationError::EmptyAccountCode { index: i });
        }
        if entry.debit < Decimal::ZERO {
            return Err(PostValidationError::InvalidEntryAmount {
                index: i,
                field: "debit",
                amount: entry.debit,
            });
        }
        if entry.credit < Decimal::ZERO {
            return Err(PostValidationError::InvalidEntryAmount {
                index: i,
                field: "credit",
                amount: entry.credit,
            });
        }
        if entry.debit == Decimal::ZERO && entry.credit == Decimal::ZERO {
            return Err(PostValidationError::InvalidEntryAmount {
                index: i,
                field: "debit_and_credit",
                amount: Decimal::ZERO,
            });
        }
    }

    let j_entries: Vec<JournalEntry> = voucher
        .entries
        .iter()
        .cloned()
        .map(JournalEntry::from)
        .collect();
    let tb = calculate_trial_balance(&j_entries);
    if !tb.is_balanced {
        return Err(PostValidationError::TrialBalanceUnbalanced {
            debit: tb.total_debits,
            credit: tb.total_credits,
        });
    }

    Ok(())
}

#[cfg(test)]
mod voucher_number_tests {
    use super::*;

    #[test]
    fn prefix_maps_voucher_types() {
        assert_eq!(voucher_type_prefix(VoucherType::General), "记");
        assert_eq!(voucher_type_prefix(VoucherType::Payment), "付");
        assert_eq!(voucher_type_prefix(VoucherType::Receipt), "收");
        assert_eq!(voucher_type_prefix(VoucherType::Transfer), "转");
    }

    #[test]
    fn period_prefix_and_number_format() {
        assert_eq!(voucher_no_period_prefix("记", "201811"), "记201811");
        assert_eq!(format_voucher_no("记", "201811", 1), "记2018110001");
        assert_eq!(format_voucher_no("记", "201811", 7), "记2018110007");
        assert_eq!(format_voucher_no("付", "202012", 138), "付2020120138");
        // 序号超过 4 位时自然扩展，不截断、不进位到期间段。
        assert_eq!(format_voucher_no("记", "202012", 10000), "记20201210000");
    }

    #[test]
    fn numbering_is_scoped_to_period_not_current_date() {
        // 回归：历史期间补录必须使用凭证所属期间，而非 Utc::now() 的当前年月。
        assert_eq!(format_voucher_no("记", "201811", 1), "记2018110001");
        assert_eq!(format_voucher_no("记", "201812", 1), "记2018120001");
        assert_ne!(
            format_voucher_no("记", "201811", 1),
            format_voucher_no("记", "201812", 1)
        );
    }
}

#[cfg(test)]
mod post_validation_tests {
    use super::super::periods::{validate_children_all_closed, PeriodValidationError};
    use super::super::trial_balance::validate_period_close_with_trial_balance;
    use super::*;

    fn now() -> DateTime<Utc> {
        Utc::now()
    }

    fn entry(account_code: &str, account_name: &str, debit: i64, credit: i64) -> PostJournalEntry {
        PostJournalEntry {
            voucher_no: "记2026080001".to_string(),
            voucher_date: now(),
            account_code: account_code.to_string(),
            account_name: account_name.to_string(),
            description: None,
            debit: Decimal::new(debit, 0),
            credit: Decimal::new(credit, 0),
        }
    }

    fn voucher(
        status: VoucherStatus,
        period_id: &str,
        entries: Vec<PostJournalEntry>,
    ) -> PostVoucherInput {
        PostVoucherInput {
            status,
            period_id: period_id.to_string(),
            entries,
        }
    }

    fn period(id: &str, status: PeriodStatus) -> PostPeriodInput {
        PostPeriodInput {
            id: id.to_string(),
            status,
        }
    }

    fn balanced_entries() -> Vec<PostJournalEntry> {
        vec![
            entry("1001", "库存现金", 1000, 0),
            entry("2001", "应付账款", 0, 1000),
        ]
    }

    // ===== Rule 1: InvalidVoucherStatus =====

    #[test]
    fn test_post_err_status_posted() {
        let v = voucher(VoucherStatus::Posted, "202608", balanced_entries());
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        let e = r.unwrap_err();
        assert!(matches!(
            e,
            PostValidationError::InvalidVoucherStatus {
                actual: VoucherStatus::Posted
            }
        ));
        assert!(format!("{}", e).contains("invalid voucher status"));
    }

    #[test]
    fn test_post_err_status_reversed() {
        let v = voucher(VoucherStatus::Reversed, "202608", balanced_entries());
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        let e = r.unwrap_err();
        assert!(matches!(
            e,
            PostValidationError::InvalidVoucherStatus {
                actual: VoucherStatus::Reversed
            }
        ));
    }

    #[test]
    fn test_post_err_status_cancelled() {
        let v = voucher(VoucherStatus::Cancelled, "202608", balanced_entries());
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        assert!(matches!(
            r.unwrap_err(),
            PostValidationError::InvalidVoucherStatus {
                actual: VoucherStatus::Cancelled
            }
        ));
    }

    #[test]
    fn test_post_err_status_rejected() {
        let v = voucher(VoucherStatus::Rejected, "202608", balanced_entries());
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        assert!(matches!(
            r.unwrap_err(),
            PostValidationError::InvalidVoucherStatus {
                actual: VoucherStatus::Rejected
            }
        ));
    }

    #[test]
    fn test_post_ok_status_draft() {
        let v = voucher(VoucherStatus::Draft, "202608", balanced_entries());
        let p = period("202608", PeriodStatus::Open);
        assert!(validate_post_entry(&v, &p).is_ok());
    }

    #[test]
    fn test_post_ok_status_submitted() {
        let v = voucher(VoucherStatus::Submitted, "202608", balanced_entries());
        let p = period("202608", PeriodStatus::Open);
        assert!(validate_post_entry(&v, &p).is_ok());
    }

    #[test]
    fn test_post_ok_status_approved() {
        let v = voucher(VoucherStatus::Approved, "202608", balanced_entries());
        let p = period("202608", PeriodStatus::Open);
        assert!(validate_post_entry(&v, &p).is_ok());
    }

    // ===== Rule 2: PeriodMismatch =====

    #[test]
    fn test_post_err_period_mismatch_different_month() {
        let v = voucher(VoucherStatus::Approved, "202607", balanced_entries());
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        let e = r.unwrap_err();
        assert!(matches!(
            e,
            PostValidationError::PeriodMismatch { ref voucher_period, ref period_id }
            if voucher_period == "202607" && period_id == "202608"
        ));
        assert!(format!("{}", e).contains("does not match"));
    }

    #[test]
    fn test_post_err_period_mismatch_different_year() {
        let v = voucher(VoucherStatus::Approved, "202508", balanced_entries());
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        assert!(matches!(
            r.unwrap_err(),
            PostValidationError::PeriodMismatch { .. }
        ));
    }

    #[test]
    fn test_post_err_period_mismatch_case() {
        let v = voucher(VoucherStatus::Approved, "2026AUG", balanced_entries());
        let p = period("2026aug", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err(), "case-sensitive string comparison");
    }

    // ===== Rule 3: PeriodNotOpen =====

    #[test]
    fn test_post_err_period_closed() {
        let v = voucher(VoucherStatus::Approved, "202608", balanced_entries());
        let p = period("202608", PeriodStatus::Closed);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        let e = r.unwrap_err();
        assert!(matches!(
            e,
            PostValidationError::PeriodNotOpen {
                actual: PeriodStatus::Closed
            }
        ));
        assert!(format!("{}", e).contains("non-Open period"));
    }

    #[test]
    fn test_post_ok_period_closing() {
        let v = voucher(VoucherStatus::Approved, "202608", balanced_entries());
        let p = period("202608", PeriodStatus::Closing);
        assert!(
            validate_post_entry(&v, &p).is_ok(),
            "Closing period allows posting"
        );
    }

    #[test]
    fn test_post_ok_period_open() {
        let v = voucher(VoucherStatus::Approved, "202608", balanced_entries());
        let p = period("202608", PeriodStatus::Open);
        assert!(validate_post_entry(&v, &p).is_ok());
    }

    // ===== Rule 4: EmptyEntries =====

    #[test]
    fn test_post_err_empty_entries() {
        let v = voucher(VoucherStatus::Approved, "202608", vec![]);
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        let e = r.unwrap_err();
        assert!(matches!(e, PostValidationError::EmptyEntries));
        assert!(format!("{}", e).contains("no entries"));
    }

    #[test]
    fn test_post_err_single_balanced_line_ok() {
        let lines = vec![entry("1001", "现金", 500, 500)];
        let v = voucher(VoucherStatus::Approved, "202608", lines);
        let p = period("202608", PeriodStatus::Open);
        assert!(validate_post_entry(&v, &p).is_ok());
    }

    // ===== Rule 5: TrialBalanceUnbalanced =====

    #[test]
    fn test_post_err_unbalanced_debit_greater() {
        let lines = vec![
            entry("1001", "现金", 1500, 0),
            entry("2001", "应付", 0, 1000),
        ];
        let v = voucher(VoucherStatus::Approved, "202608", lines);
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        let e = r.unwrap_err();
        assert!(matches!(
            e,
            PostValidationError::TrialBalanceUnbalanced { debit, credit }
            if debit == Decimal::new(1500, 0) && credit == Decimal::new(1000, 0)
        ));
        assert!(format!("{}", e).contains("unbalanced"));
    }

    #[test]
    fn test_post_err_unbalanced_credit_greater() {
        let lines = vec![
            entry("1001", "现金", 800, 0),
            entry("2001", "应付", 0, 1200),
        ];
        let v = voucher(VoucherStatus::Approved, "202608", lines);
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        assert!(matches!(
            r.unwrap_err(),
            PostValidationError::TrialBalanceUnbalanced { debit, credit }
            if debit == Decimal::new(800, 0) && credit == Decimal::new(1200, 0)
        ));
    }

    #[test]
    fn test_post_err_unbalanced_single_sided_debit() {
        let lines = vec![entry("1001", "现金", 500, 0)];
        let v = voucher(VoucherStatus::Approved, "202608", lines);
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        assert!(matches!(
            r.unwrap_err(),
            PostValidationError::TrialBalanceUnbalanced { .. }
        ));
    }

    #[test]
    fn test_post_err_unbalanced_off_by_one() {
        let lines = vec![
            entry("1001", "现金", 1000, 0),
            entry("2001", "应付", 0, 999),
        ];
        let v = voucher(VoucherStatus::Approved, "202608", lines);
        let p = period("202608", PeriodStatus::Open);
        assert!(validate_post_entry(&v, &p).is_err());
    }

    // ===== Rule 6: InvalidEntryAmount =====

    #[test]
    fn test_post_err_entry_zero_both() {
        let lines = vec![entry("1001", "现金", 0, 0), entry("2001", "应付", 0, 0)];
        let v = voucher(VoucherStatus::Approved, "202608", lines);
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        let e = r.unwrap_err();
        assert!(matches!(
            e,
            PostValidationError::InvalidEntryAmount { index: 0, .. }
        ));
    }

    #[test]
    fn test_post_err_entry_negative_debit() {
        let lines = vec![
            PostJournalEntry {
                voucher_no: "记001".to_string(),
                voucher_date: now(),
                account_code: "1001".to_string(),
                account_name: "现金".to_string(),
                description: None,
                debit: Decimal::new(-100, 0),
                credit: Decimal::ZERO,
            },
            entry("2001", "应付", 0, 100),
        ];
        let v = voucher(VoucherStatus::Approved, "202608", lines);
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        let e = r.unwrap_err();
        assert!(matches!(
            e,
            PostValidationError::InvalidEntryAmount { index: 0, field, .. }
            if field == "debit"
        ));
    }

    #[test]
    fn test_post_err_entry_negative_credit() {
        let lines = vec![
            entry("1001", "现金", 100, 0),
            PostJournalEntry {
                voucher_no: "记001".to_string(),
                voucher_date: now(),
                account_code: "2001".to_string(),
                account_name: "应付".to_string(),
                description: None,
                debit: Decimal::ZERO,
                credit: Decimal::new(-50, 0),
            },
        ];
        let v = voucher(VoucherStatus::Approved, "202608", lines);
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        assert!(matches!(
            r.unwrap_err(),
            PostValidationError::InvalidEntryAmount { index: 1, field, .. }
            if field == "credit"
        ));
    }

    #[test]
    fn test_post_err_entry_second_line_zero_amounts() {
        let lines = vec![entry("1001", "现金", 1000, 0), entry("2001", "应付", 0, 0)];
        let v = voucher(VoucherStatus::Approved, "202608", lines);
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        assert!(matches!(
            r.unwrap_err(),
            PostValidationError::InvalidEntryAmount { index: 1, .. }
        ));
    }

    // ===== Rule 7: EmptyAccountCode =====

    #[test]
    fn test_post_err_empty_account_code_first() {
        let lines = vec![
            PostJournalEntry {
                voucher_no: "记001".to_string(),
                voucher_date: now(),
                account_code: "".to_string(),
                account_name: "现金".to_string(),
                description: None,
                debit: Decimal::new(1000, 0),
                credit: Decimal::ZERO,
            },
            entry("2001", "应付", 0, 1000),
        ];
        let v = voucher(VoucherStatus::Approved, "202608", lines);
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        let e = r.unwrap_err();
        assert!(matches!(
            e,
            PostValidationError::EmptyAccountCode { index: 0 }
        ));
        assert!(format!("{}", e).contains("empty account_code"));
    }

    #[test]
    fn test_post_err_whitespace_account_code() {
        let lines = vec![
            entry("1001", "现金", 1000, 0),
            PostJournalEntry {
                voucher_no: "记001".to_string(),
                voucher_date: now(),
                account_code: "   ".to_string(),
                account_name: "应付".to_string(),
                description: None,
                debit: Decimal::ZERO,
                credit: Decimal::new(1000, 0),
            },
        ];
        let v = voucher(VoucherStatus::Approved, "202608", lines);
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        assert!(matches!(
            r.unwrap_err(),
            PostValidationError::EmptyAccountCode { index: 1 }
        ));
    }

    // ===== Happy path =====

    #[test]
    fn test_post_happy_path_ok() {
        let lines = vec![
            entry("1001", "库存现金", 5000, 0),
            entry("1002", "银行存款", 3000, 0),
            entry("2001", "应付账款", 0, 4000),
            entry("3001", "实收资本", 0, 4000),
        ];
        let v = voucher(VoucherStatus::Approved, "202606", lines);
        let p = period("202606", PeriodStatus::Open);
        assert!(validate_post_entry(&v, &p).is_ok());
    }

    #[test]
    fn test_post_happy_path_decimal_precision() {
        let lines = vec![
            PostJournalEntry {
                voucher_no: "记001".to_string(),
                voucher_date: now(),
                account_code: "1001".to_string(),
                account_name: "现金".to_string(),
                description: None,
                debit: Decimal::new(12345, 2),
                credit: Decimal::ZERO,
            },
            PostJournalEntry {
                voucher_no: "记001".to_string(),
                voucher_date: now(),
                account_code: "2001".to_string(),
                account_name: "应付".to_string(),
                description: None,
                debit: Decimal::ZERO,
                credit: Decimal::new(12345, 2),
            },
        ];
        let v = voucher(VoucherStatus::Draft, "202608", lines);
        let p = period("202608", PeriodStatus::Closing);
        assert!(validate_post_entry(&v, &p).is_ok());
    }

    #[test]
    fn test_post_happy_path_many_entries_balanced() {
        let mut lines = Vec::new();
        for i in 0..10 {
            lines.push(entry(&format!("1{:03}", 100 + i), "资产类", 100, 0));
        }
        for i in 0..10 {
            lines.push(entry(&format!("2{:03}", 200 + i), "负债类", 0, 100));
        }
        let v = voucher(VoucherStatus::Submitted, "202608", lines);
        let p = period("202608", PeriodStatus::Open);
        assert!(validate_post_entry(&v, &p).is_ok());
    }

    // ===== Error clone + PartialEq + std::Error =====

    #[test]
    fn test_post_validation_error_clone_and_partial_eq() {
        let a = PostValidationError::TrialBalanceUnbalanced {
            debit: Decimal::new(100, 0),
            credit: Decimal::new(200, 0),
        };
        let b = a.clone();
        assert_eq!(a, b);
        let c = PostValidationError::TrialBalanceUnbalanced {
            debit: Decimal::new(100, 0),
            credit: Decimal::new(300, 0),
        };
        assert_ne!(a, c);
    }

    #[test]
    fn test_post_validation_error_is_std_error() {
        let err: Box<dyn std::error::Error> = Box::new(PostValidationError::EmptyEntries);
        assert!(err.source().is_none());
    }

    #[test]
    fn test_post_validation_error_display_period_not_open() {
        let err = PostValidationError::PeriodNotOpen {
            actual: PeriodStatus::Closed,
        };
        let display = format!("{}", err);
        assert!(display.contains("non-Open"));
        assert!(display.contains("Closed"));
    }

    #[test]
    fn test_post_validation_error_display_invalid_amount() {
        let err = PostValidationError::InvalidEntryAmount {
            index: 3,
            field: "debit",
            amount: Decimal::new(-50, 0),
        };
        let display = format!("{}", err);
        assert!(display.contains("index 3"));
        assert!(display.contains("debit"));
        assert!(display.contains("-50"));
    }

    // ===== Integration tests =====

    #[test]
    fn test_integration_post_then_close_ok() {
        let lines = balanced_entries();
        let v = voucher(VoucherStatus::Approved, "202608", lines.clone());
        let p = period("202608", PeriodStatus::Open);
        let post_r = validate_post_entry(&v, &p);
        assert!(post_r.is_ok(), "post should succeed");

        let j_entries: Vec<JournalEntry> = lines.into_iter().map(JournalEntry::from).collect();
        let tb = calculate_trial_balance(&j_entries);
        assert!(tb.is_balanced, "trial balance should be balanced");

        let close_r = validate_period_close_with_trial_balance(&tb);
        assert!(close_r.is_ok(), "close should succeed with balanced TB");
    }

    #[test]
    fn test_integration_post_then_close_many_entries() {
        let lines = vec![
            entry("1001", "现金", 1000, 0),
            entry("1002", "银行", 2000, 0),
            entry("1122", "应收", 3000, 0),
            entry("2001", "应付", 0, 1500),
            entry("2202", "预收", 0, 2500),
            entry("3001", "实收", 0, 2000),
        ];
        let v = voucher(VoucherStatus::Approved, "202612", lines.clone());
        let p = period("202612", PeriodStatus::Closing);
        assert!(validate_post_entry(&v, &p).is_ok());

        let j_entries: Vec<JournalEntry> = lines.into_iter().map(JournalEntry::from).collect();
        let tb = calculate_trial_balance(&j_entries);
        assert!(validate_period_close_with_trial_balance(&tb).is_ok());
    }

    #[test]
    fn test_integration_unbalanced_post_rejected() {
        let lines = vec![
            entry("1001", "现金", 1000, 0),
            entry("2001", "应付", 0, 500),
        ];
        let v = voucher(VoucherStatus::Approved, "202608", lines.clone());
        let p = period("202608", PeriodStatus::Open);
        let post_r = validate_post_entry(&v, &p);
        assert!(post_r.is_err(), "unbalanced post should be rejected");
        assert!(matches!(
            post_r.unwrap_err(),
            PostValidationError::TrialBalanceUnbalanced { .. }
        ));
    }

    #[test]
    fn test_integration_closed_period_rejects_post() {
        let v = voucher(VoucherStatus::Approved, "202607", balanced_entries());
        let p = period("202607", PeriodStatus::Closed);
        let post_r = validate_post_entry(&v, &p);
        assert!(post_r.is_err());
        assert!(matches!(
            post_r.unwrap_err(),
            PostValidationError::PeriodNotOpen {
                actual: PeriodStatus::Closed
            }
        ));
    }

    #[test]
    fn test_integration_child_open_blocks_close() {
        let child_statuses = vec![
            PeriodStatus::Closed,
            PeriodStatus::Open,
            PeriodStatus::Closed,
        ];
        let r = validate_children_all_closed(&child_statuses);
        assert!(r.is_err());
        assert!(matches!(
            r.unwrap_err(),
            PeriodValidationError::ChildPeriodNotClosed { index: 1, .. }
        ));
    }

    #[test]
    fn test_integration_all_children_closed_allows_close() {
        let child_statuses = vec![
            PeriodStatus::Closed,
            PeriodStatus::Closed,
            PeriodStatus::Closed,
            PeriodStatus::Closed,
        ];
        let r = validate_children_all_closed(&child_statuses);
        assert!(r.is_ok());
    }

    #[test]
    fn test_integration_posted_status_rejects_repost() {
        let lines = balanced_entries();
        let v = voucher(VoucherStatus::Posted, "202608", lines);
        let p = period("202608", PeriodStatus::Open);
        let r = validate_post_entry(&v, &p);
        assert!(r.is_err());
        assert!(matches!(
            r.unwrap_err(),
            PostValidationError::InvalidVoucherStatus {
                actual: VoucherStatus::Posted
            }
        ));
    }

    #[test]
    fn test_integration_post_ok_child_open_then_close_blocked() {
        let lines = balanced_entries();
        let v = voucher(VoucherStatus::Approved, "202606", lines.clone());
        let p = period("202606", PeriodStatus::Open);
        assert!(validate_post_entry(&v, &p).is_ok(), "post to June OK");

        let child_statuses = vec![
            PeriodStatus::Closed,
            PeriodStatus::Open,
            PeriodStatus::Closed,
            PeriodStatus::Closed,
            PeriodStatus::Closed,
        ];
        let close_r = validate_children_all_closed(&child_statuses);
        assert!(
            close_r.is_err(),
            "closing June when Feb (index1) is Open should fail"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_period_str_yyyymm_ok() {
        let result = parse_period_str("202608");
        assert!(result.is_ok(), "YYYYMM format should parse");
        assert_eq!(result.unwrap(), (2026, 8));
    }

    #[test]
    fn test_parse_period_str_yyyy_mm_ok() {
        let result = parse_period_str("2026-08");
        assert!(result.is_ok(), "YYYY-MM format should parse");
        assert_eq!(result.unwrap(), (2026, 8));
    }

    #[test]
    fn test_parse_period_str_too_short_err() {
        let result = parse_period_str("2026");
        assert!(result.is_err(), "4 chars should be invalid");
    }

    #[test]
    fn test_parse_period_str_invalid_month_value_yyyymm() {
        let result = parse_period_str("202613");
        assert!(
            result.is_ok(),
            "YYYYMM 202613 still parses numerically (13 is valid i32)"
        );
        assert_eq!(result.unwrap(), (2026, 13));
    }

    #[test]
    fn test_parse_period_str_invalid_year_chars() {
        let result = parse_period_str("ABCD-EF");
        assert!(result.is_err(), "non-numeric year should fail");
    }
}

#[cfg(test)]
mod b3_voucher_db_tests {
    use super::*;
    use rust_decimal::Decimal;
    use topems_shared_auth::middleware::tenant::{scope_request_tenant, RlsRequestTenant};
    use topems_shared_db::scope::Db;
    use topems_shared_service_client::service_client::{TypedServiceClient, WorkflowApi};
    use uuid::Uuid;

    topems_test_support::sqlx_dsn_guard!();

    fn test_service(db: Db) -> FinanceService {
        let client = TypedServiceClient::new(WorkflowApi, "http://localhost:0")
            .expect("空壳 workflow 客户端");
        FinanceService::new(db, client)
    }

    async fn ensure_tables(pool: &sqlx::PgPool) {
        let _fixture_guard = topems_test_support::fixture_lock().lock().await;
        sqlx::query("CREATE SCHEMA IF NOT EXISTS finance")
            .execute(pool)
            .await
            .unwrap();
    }

    /// 系统通道播种：测试租户 + 唯一公司主体 + 默认科目（bootstrap 含 1002/2202）+ 当前月 open 期间。
    async fn seed_tenant_with_company_accounts(db: &Db) -> Uuid {
        let tenant = Uuid::new_v4();
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query("INSERT INTO public.core_tenants (id, name, code) VALUES ($1, $2, $3)")
            .bind(tenant)
            .bind("F-V Voucher E2E")
            .bind(format!("fvv-{}", &tenant.to_string()[..8]))
            .execute(&mut sys)
            .await
            .expect("创建测试租户失败");
        sqlx::query(
            "INSERT INTO hrm.companies (tenant_id, name, code, status) VALUES ($1, 'F-V 测试公司', 'DEFAULT', 'active')",
        )
        .bind(tenant)
        .execute(&mut sys)
        .await
        .expect("创建测试公司失败");
        sqlx::query("SELECT finance.bootstrap_defaults($1)")
            .bind(tenant)
            .execute(&mut sys)
            .await
            .expect("播种默认科目失败");
        sys.commit().await.expect("种子提交");
        tenant
    }

    /// 独立租户：仅登记租户、不挂公司主体，用于验证公司归属 fail-closed。
    async fn seed_tenant_without_company(db: &Db) -> Uuid {
        let tenant = Uuid::new_v4();
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query("INSERT INTO public.core_tenants (id, name, code) VALUES ($1, $2, $3)")
            .bind(tenant)
            .bind("F-V Voucher No-Company")
            .bind(format!("fvn-{}", &tenant.to_string()[..8]))
            .execute(&mut sys)
            .await
            .expect("创建无公司租户失败");
        sys.commit().await.expect("种子提交");
        tenant
    }

    async fn cleanup_voucher_tenant(db: &Db, tid: Uuid) {
        let mut sys = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.core_finance_aux_balances WHERE tenant_id = $1")
            .bind(tid)
            .execute(&mut sys)
            .await
            .expect("清理辅助余额");
        sqlx::query("DELETE FROM finance.core_finance_ledger WHERE tenant_id = $1")
            .bind(tid)
            .execute(&mut sys)
            .await
            .expect("清理总账分录");
        sqlx::query("DELETE FROM finance.core_finance_voucher_lines WHERE tenant_id = $1")
            .bind(tid)
            .execute(&mut sys)
            .await
            .expect("清理凭证明细");
        sqlx::query("DELETE FROM finance.core_finance_vouchers WHERE tenant_id = $1")
            .bind(tid)
            .execute(&mut sys)
            .await
            .expect("清理凭证头");
        sqlx::query("DELETE FROM finance.core_finance_accounts WHERE tenant_id = $1")
            .bind(tid)
            .execute(&mut sys)
            .await
            .expect("清理科目");
        sqlx::query("DELETE FROM finance.core_finance_periods WHERE tenant_id = $1")
            .bind(tid)
            .execute(&mut sys)
            .await
            .expect("清理会计期间");
        sqlx::query("DELETE FROM hrm.companies WHERE tenant_id = $1")
            .bind(tid)
            .execute(&mut sys)
            .await
            .expect("清理公司主体");
        sqlx::query("DELETE FROM public.core_tenants WHERE id = $1")
            .bind(tid)
            .execute(&mut sys)
            .await
            .expect("清理租户");
        sys.commit().await.expect("清理提交");
    }

    fn line(code: &str, debit: i64, credit: i64) -> VoucherLineRequest {
        VoucherLineRequest {
            account_code: code.to_string(),
            description: None,
            debit: Decimal::new(debit, 0),
            credit: Decimal::new(credit, 0),
            project_id: None,
            department_id: None,
            aux_type: None,
            aux_id: None,
            cash_flow_item: None,
        }
    }

    /// 平衡凭证连两行分录落库 draft，借贷合计相等、明细回带。
    #[tokio::test]
    async fn create_voucher_balanced_persists_draft() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let req = CreateVoucherRequest {
            voucher_date: Utc::now(),
            voucher_type: VoucherType::General,
            lines: vec![line("1002", 100, 0), line("2202", 0, 100)],
            description: Some("F-V 平衡测试凭证".to_string()),
            template_id: None,
        };

        let out = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_voucher(tenant, req, "tester", "zh", &mut txn)
                .await
                .expect("平衡凭证应创建成功");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(out.status, VoucherStatus::Draft);
        assert_eq!(out.lines.len(), 2);
        assert_eq!(out.total_debit, Decimal::new(100, 0));
        assert_eq!(out.total_credit, Decimal::new(100, 0));
        assert!(!out.voucher_no.is_empty());

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_vouchers WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("凭证计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(count, 1);
        cleanup_voucher_tenant(&db, tenant).await;
    }

    /// 借贷不平凭证拒绝，不落凭证头与明细。
    #[tokio::test]
    async fn create_voucher_unbalanced_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let req = CreateVoucherRequest {
            voucher_date: Utc::now(),
            voucher_type: VoucherType::General,
            lines: vec![line("1002", 100, 0), line("2202", 0, 80)],
            description: None,
            template_id: None,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let r = svc
                .create_voucher(tenant, req, "tester", "zh", &mut txn)
                .await;
            txn.rollback().await.unwrap();
            r
        })
        .await;

        assert!(err.is_err(), "借贷不平应拒绝");
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_vouchers WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("凭证计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(count, 0, "拒绝后不得落凭证");
        cleanup_voucher_tenant(&db, tenant).await;
    }

    /// 草稿→提交→审核→过账全链路状态流转，过账写入两条平衡总账分录。
    #[tokio::test]
    async fn submit_approve_post_transitions_and_writes_ledger() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let req = CreateVoucherRequest {
            voucher_date: Utc::now(),
            voucher_type: VoucherType::General,
            lines: vec![line("1002", 100, 0), line("2202", 0, 100)],
            description: Some("F-V 状态机测试凭证".to_string()),
            template_id: None,
        };

        let voucher_id = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .create_voucher(tenant, req, "tester", "zh", &mut txn)
                .await
                .expect("创建凭证");
            txn.commit().await.unwrap();
            out.id
        })
        .await;

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let submitted = svc
                .submit_voucher(tenant, voucher_id, &mut txn)
                .await
                .expect("提交凭证");
            assert_eq!(submitted.status, VoucherStatus::Submitted);
            txn.commit().await.unwrap();
        })
        .await;

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let approved = svc
                .approve_voucher(tenant, voucher_id, "auditor", &mut txn)
                .await
                .expect("审核凭证");
            assert_eq!(approved.status, VoucherStatus::Approved);
            txn.commit().await.unwrap();
        })
        .await;

        let posted = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .post_voucher(tenant, voucher_id, "poster", &mut txn)
                .await
                .expect("过账凭证");
            txn.commit().await.unwrap();
            out
        })
        .await;
        assert_eq!(posted.status, VoucherStatus::Posted);

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let ledger_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_ledger WHERE tenant_id = $1 AND voucher_id = $2",
        )
        .bind(tenant)
        .bind(voucher_id)
        .fetch_one(&mut sys)
        .await
        .expect("总账分录计数");
        let (debit_sum, credit_sum): (Option<Decimal>, Option<Decimal>) = sqlx::query_as(
            "SELECT COALESCE(SUM(debit),0), COALESCE(SUM(credit),0) FROM finance.core_finance_ledger WHERE tenant_id = $1 AND voucher_id = $2",
        )
        .bind(tenant)
        .bind(voucher_id)
        .fetch_one(&mut sys)
        .await
        .expect("总账借贷合计");
        sys.rollback().await.expect("查询回滚");

        assert_eq!(ledger_count, 2);
        assert_eq!(debit_sum, Some(Decimal::new(100, 0)));
        assert_eq!(credit_sum, Some(Decimal::new(100, 0)));
        cleanup_voucher_tenant(&db, tenant).await;
    }

    /// 无公司主体租户创建凭证 fail-closed，不落台账。
    #[tokio::test]
    async fn create_voucher_without_company_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_without_company(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let req = CreateVoucherRequest {
            voucher_date: Utc::now(),
            voucher_type: VoucherType::General,
            lines: vec![line("1002", 100, 0), line("2202", 0, 100)],
            description: None,
            template_id: None,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let r = svc
                .create_voucher(tenant, req, "tester", "zh", &mut txn)
                .await;
            txn.rollback().await.unwrap();
            r
        })
        .await;

        assert!(err.is_err(), "无公司主体应 fail-closed 拒绝");
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_vouchers WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("凭证计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(count, 0);
        cleanup_voucher_tenant(&db, tenant).await;
    }

    /// 按 id 查询凭证，回带两行明细与草稿状态、借贷金额。
    #[tokio::test]
    async fn get_voucher_returns_lines() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let voucher_id = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let req = CreateVoucherRequest {
                voucher_date: Utc::now(),
                voucher_type: VoucherType::General,
                lines: vec![line("1002", 100, 0), line("2202", 0, 100)],
                description: Some("F-V 查询测试凭证".to_string()),
                template_id: None,
            };
            let out = svc
                .create_voucher(tenant, req, "tester", "zh", &mut txn)
                .await
                .expect("创建凭证");
            txn.commit().await.unwrap();
            out.id
        })
        .await;

        let fetched = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .get_voucher(tenant, voucher_id, &mut txn)
                .await
                .expect("查询凭证");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(fetched.status, VoucherStatus::Draft);
        assert_eq!(fetched.lines.len(), 2);
        assert_eq!(fetched.total_debit, Decimal::new(100, 0));
        assert_eq!(fetched.total_credit, Decimal::new(100, 0));
        cleanup_voucher_tenant(&db, tenant).await;
    }

    /// 列表按租户隔离，并支持状态过滤；跨租户不可见。
    #[tokio::test]
    async fn list_vouchers_scoped_and_status_filter() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let other = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());

        let make = |_tid: Uuid| CreateVoucherRequest {
            voucher_date: Utc::now(),
            voucher_type: VoucherType::General,
            lines: vec![line("1002", 100, 0), line("2202", 0, 100)],
            description: None,
            template_id: None,
        };

        scope_request_tenant(
            RlsRequestTenant {
                tenant,
                system: false,
            },
            async {
                let mut txn = pool.begin().await.unwrap();
                svc.create_voucher(tenant, make(tenant), "tester", "zh", &mut txn)
                    .await
                    .expect("凭证 1");
                svc.create_voucher(tenant, make(tenant), "tester", "zh", &mut txn)
                    .await
                    .expect("凭证 2");
                txn.commit().await.unwrap();
            },
        )
        .await;

        let all = scope_request_tenant(
            RlsRequestTenant {
                tenant,
                system: false,
            },
            async {
                let mut txn = pool.begin().await.unwrap();
                let out = svc
                    .list_vouchers(tenant, None, None, &mut txn)
                    .await
                    .expect("全量列表");
                txn.rollback().await.unwrap();
                out
            },
        )
        .await;
        assert_eq!(all.len(), 2);

        let drafts = scope_request_tenant(
            RlsRequestTenant {
                tenant,
                system: false,
            },
            async {
                let mut txn = pool.begin().await.unwrap();
                let out = svc
                    .list_vouchers(tenant, Some(VoucherStatus::Draft), None, &mut txn)
                    .await
                    .expect("草稿过滤");
                txn.rollback().await.unwrap();
                out
            },
        )
        .await;
        assert_eq!(drafts.len(), 2);

        let posted = scope_request_tenant(
            RlsRequestTenant {
                tenant,
                system: false,
            },
            async {
                let mut txn = pool.begin().await.unwrap();
                let out = svc
                    .list_vouchers(tenant, Some(VoucherStatus::Posted), None, &mut txn)
                    .await
                    .expect("过账过滤");
                txn.rollback().await.unwrap();
                out
            },
        )
        .await;
        assert!(posted.is_empty());

        let cross = scope_request_tenant(
            RlsRequestTenant {
                tenant: other,
                system: false,
            },
            async {
                let mut txn = pool.begin().await.unwrap();
                let out = svc
                    .list_vouchers(other, None, None, &mut txn)
                    .await
                    .expect("跨租户列表");
                txn.rollback().await.unwrap();
                out
            },
        )
        .await;
        assert!(cross.is_empty());

        cleanup_voucher_tenant(&db, tenant).await;
        cleanup_voucher_tenant(&db, other).await;
    }

    /// 已提交凭证可驳回，终态回到 rejected。
    #[tokio::test]
    async fn reject_voucher_transitions_to_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let voucher_id = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let req = CreateVoucherRequest {
                voucher_date: Utc::now(),
                voucher_type: VoucherType::General,
                lines: vec![line("1002", 100, 0), line("2202", 0, 100)],
                description: None,
                template_id: None,
            };
            let out = svc
                .create_voucher(tenant, req, "tester", "zh", &mut txn)
                .await
                .expect("创建凭证");
            txn.commit().await.unwrap();
            out.id
        })
        .await;

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.submit_voucher(tenant, voucher_id, &mut txn)
                .await
                .expect("提交凭证");
            txn.commit().await.unwrap();
        })
        .await;

        let rejected = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .reject_voucher(tenant, voucher_id, "reviewer", &mut txn)
                .await
                .expect("驳回凭证");
            txn.commit().await.unwrap();
            out
        })
        .await;
        assert_eq!(rejected.status, VoucherStatus::Rejected);
        cleanup_voucher_tenant(&db, tenant).await;
    }

    /// 草稿凭证可整体替换分录与描述，回带新明细与金额。
    #[tokio::test]
    async fn update_voucher_draft_replaces_lines() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let voucher_id = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let req = CreateVoucherRequest {
                voucher_date: Utc::now(),
                voucher_type: VoucherType::General,
                lines: vec![line("1002", 100, 0), line("2202", 0, 100)],
                description: Some("原始描述".to_string()),
                template_id: None,
            };
            let out = svc
                .create_voucher(tenant, req, "tester", "zh", &mut txn)
                .await
                .expect("创建凭证");
            txn.commit().await.unwrap();
            out.id
        })
        .await;

        let update_req = UpdateVoucherRequest {
            voucher_date: None,
            voucher_type: None,
            lines: Some(vec![line("1002", 50, 0), line("6601", 0, 50)]),
            description: Some("更新后描述".to_string()),
        };
        let updated = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .update_voucher(tenant, voucher_id, update_req, "editor", "zh", &mut txn)
                .await
                .expect("更新凭证");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(updated.lines.len(), 2);
        assert_eq!(updated.total_debit, Decimal::new(50, 0));
        assert_eq!(updated.total_credit, Decimal::new(50, 0));
        assert_eq!(updated.description, Some("更新后描述".to_string()));
        cleanup_voucher_tenant(&db, tenant).await;
    }

    /// 批量提交逐项计数：草稿成功、不存在 ID 失败，互不牵连。
    #[tokio::test]
    async fn batch_submit_mixed_success_fail_counted() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let good = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let req = CreateVoucherRequest {
                voucher_date: Utc::now(),
                voucher_type: VoucherType::General,
                lines: vec![line("1002", 100, 0), line("2202", 0, 100)],
                description: None,
                template_id: None,
            };
            let out = svc
                .create_voucher(tenant, req, "tester", "zh", &mut txn)
                .await
                .expect("创建凭证");
            txn.commit().await.unwrap();
            out.id
        })
        .await;
        let missing = Uuid::new_v4();

        let resp = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .batch_submit_vouchers(tenant, vec![good, missing], &mut txn)
                .await
                .expect("批量提交");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(resp.success_count, 1);
        assert_eq!(resp.fail_count, 1);
        assert_eq!(resp.results.len(), 2);
        assert!(resp.results[0].success);
        assert!(!resp.results[1].success);
        cleanup_voucher_tenant(&db, tenant).await;
    }

    /// 批量过账逐项计数：已审核成功、草稿未审核失败，逐条兜底。
    #[tokio::test]
    async fn batch_post_mixed_success_fail_counted() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let make = async |txn: &mut sqlx::Transaction<'static, sqlx::Postgres>| -> Uuid {
            let req = CreateVoucherRequest {
                voucher_date: Utc::now(),
                voucher_type: VoucherType::General,
                lines: vec![line("1002", 100, 0), line("2202", 0, 100)],
                description: None,
                template_id: None,
            };
            svc.create_voucher(tenant, req, "tester", "zh", txn)
                .await
                .expect("创建凭证")
                .id
        };

        let approved = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let id = make(&mut txn).await;
            svc.submit_voucher(tenant, id, &mut txn)
                .await
                .expect("提交");
            svc.approve_voucher(tenant, id, "auditor", &mut txn)
                .await
                .expect("审核");
            txn.commit().await.unwrap();
            id
        })
        .await;

        let draft = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let id = make(&mut txn).await;
            txn.commit().await.unwrap();
            id
        })
        .await;

        let resp = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .batch_post_vouchers(tenant, vec![approved, draft], "poster", &mut txn)
                .await
                .expect("批量过账");
            txn.commit().await.unwrap();
            out
        })
        .await;

        assert_eq!(resp.success_count, 1);
        assert_eq!(resp.fail_count, 1);
        assert!(resp.results[0].success);
        assert!(!resp.results[1].success);
        cleanup_voucher_tenant(&db, tenant).await;
    }

    /// 空库导出：JOIN 无分录行，返回空集合与零借贷合计。
    #[tokio::test]
    async fn export_empty_returns_zero_totals() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let req = ExportVoucherRequest {
            voucher_ids: vec![],
            format: ExportFormat::Csv,
            include_attachments: false,
            period: None,
            status: None,
            start_date: None,
            end_date: None,
        };

        let resp = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc
                .export_vouchers(tenant, req, &mut txn)
                .await
                .expect("导出凭证");
            txn.rollback().await.unwrap();
            out
        })
        .await;

        assert_eq!(resp.total_count, 0);
        assert_eq!(resp.total_debit, Decimal::ZERO);
        assert_eq!(resp.total_credit, Decimal::ZERO);
        assert_eq!(resp.file_data, "[]");
        cleanup_voucher_tenant(&db, tenant).await;
    }

    async fn post_balanced_voucher(
        svc: &FinanceService,
        pool: &sqlx::PgPool,
        tenant: Uuid,
        ctx: RlsRequestTenant,
    ) -> Uuid {
        let voucher_id = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let req = CreateVoucherRequest {
                voucher_date: Utc::now(),
                voucher_type: VoucherType::General,
                lines: vec![line("1002", 100, 0), line("2202", 0, 100)],
                description: None,
                template_id: None,
            };
            let id = svc
                .create_voucher(tenant, req, "tester", "zh", &mut txn)
                .await
                .expect("创建凭证")
                .id;
            svc.submit_voucher(tenant, id, &mut txn)
                .await
                .expect("提交");
            svc.approve_voucher(tenant, id, "auditor", &mut txn)
                .await
                .expect("审核");
            svc.post_voucher(tenant, id, "poster", &mut txn)
                .await
                .expect("过账");
            txn.commit().await.unwrap();
            id
        })
        .await;
        voucher_id
    }

    /// 草稿凭证可软删，同时清空分录；软删后不再出现在活跃凭证集合。
    #[tokio::test]
    async fn delete_draft_voucher_soft_deletes_and_clears_lines() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let voucher_id = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let req = CreateVoucherRequest {
                voucher_date: Utc::now(),
                voucher_type: VoucherType::General,
                lines: vec![line("1002", 100, 0), line("2202", 0, 100)],
                description: None,
                template_id: None,
            };
            let id = svc
                .create_voucher(tenant, req, "tester", "zh", &mut txn)
                .await
                .expect("创建凭证")
                .id;
            txn.commit().await.unwrap();
            id
        })
        .await;

        scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            svc.delete_voucher(tenant, voucher_id, &mut txn)
                .await
                .expect("删除草稿凭证");
            txn.commit().await.unwrap();
        })
        .await;

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let deleted_at: Option<chrono::DateTime<Utc>> = sqlx::query_scalar(
            "SELECT deleted_at FROM finance.core_finance_vouchers WHERE tenant_id = $1 AND id = $2",
        )
        .bind(tenant)
        .bind(voucher_id)
        .fetch_one(&mut sys)
        .await
        .expect("读取删除标记");
        let lines: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_voucher_lines WHERE tenant_id = $1 AND voucher_id = $2",
        )
        .bind(tenant)
        .bind(voucher_id)
        .fetch_one(&mut sys)
        .await
        .expect("分录计数");
        let active: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_vouchers WHERE tenant_id = $1 AND deleted_at IS NULL",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("活跃凭证计数");
        sys.rollback().await.expect("查询回滚");

        assert!(deleted_at.is_some());
        assert_eq!(lines, 0);
        assert_eq!(active, 0);
        cleanup_voucher_tenant(&db, tenant).await;
    }

    /// 已过账凭证保留台账，删除被状态守卫拒绝。
    #[tokio::test]
    async fn delete_posted_voucher_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let voucher_id = post_balanced_voucher(&svc, &pool, tenant, ctx).await;

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc.delete_voucher(tenant, voucher_id, &mut txn).await;
            txn.rollback().await.unwrap();
            out
        })
        .await
        .expect_err("已过账应拒绝删除");
        assert!(err.to_string().contains("不允许删除"));

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let active: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_vouchers WHERE tenant_id = $1 AND deleted_at IS NULL",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("活跃凭证计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(active, 1);
        cleanup_voucher_tenant(&db, tenant).await;
    }

    /// 反过账把 posted 回退到 approved，并软删该凭证的活跃总账分录。
    #[tokio::test]
    async fn unpost_posted_voucher_reverts_and_soft_deletes_ledger() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let voucher_id = post_balanced_voucher(&svc, &pool, tenant, ctx).await;

        let reverted = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc.unpost_voucher(tenant, voucher_id, &mut txn).await;
            txn.commit().await.unwrap();
            out
        })
        .await
        .expect("反过账");
        assert_eq!(reverted.status, VoucherStatus::Approved);

        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let active_ledger: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_ledger WHERE tenant_id = $1 AND voucher_id = $2 AND deleted_at IS NULL",
        )
        .bind(tenant)
        .bind(voucher_id)
        .fetch_one(&mut sys)
        .await
        .expect("活跃分录计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(active_ledger, 0);
        cleanup_voucher_tenant(&db, tenant).await;
    }

    /// 删除不存在凭证返回 NotFound（空结果不触发行解码）。
    #[tokio::test]
    async fn delete_nonexistent_rejected_not_found() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");
        ensure_tables(&pool).await;

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc.delete_voucher(tenant, Uuid::new_v4(), &mut txn).await;
            txn.rollback().await.unwrap();
            out
        })
        .await
        .expect_err("不存在应 NotFound");
        assert!(err.to_string().contains("凭证不存在"));
        cleanup_voucher_tenant(&db, tenant).await;
    }
}
