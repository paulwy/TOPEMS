use chrono::{Datelike, Utc};
use csv::Writer;
use rust_decimal::Decimal;
use topems_shared_boundary::only_own_schema_query;
use uuid::Uuid;

use super::super::super::models::*;
use topems_shared_core::error::TopemsError;

use super::FinanceService;

impl FinanceService {
    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap
    )]
    pub async fn create_payment(
        &self,
        tenant_id: Uuid,
        req: CreatePaymentRequest,
        created_by: &str,
        locale: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<PaymentResponse, TopemsError> {
        let payment_date = req.payment_date.unwrap_or_else(|| Utc::now().date_naive());
        let voucher_date = chrono::DateTime::<Utc>::from_naive_utc_and_offset(
            payment_date.and_hms_opt(0, 0, 0).unwrap(),
            Utc,
        );
        let period = format!("{:04}{:02}", payment_date.year(), payment_date.month());
        let currency = req.currency.unwrap_or_else(|| "CNY".to_string());

        self.check_period_open(tenant_id, period.clone(), txn)
            .await?;

        let total_amount: Decimal = req.items.iter().map(|i| i.payment_amount).sum();
        if (total_amount - req.total_amount).abs() > Decimal::new(1, 4) {
            return Err(TopemsError::ValidationFailed(
                "付款明细金额合计与总金额不一致".to_string(),
            ));
        }

        // 先取付款单号（复用请求事务），再开启写作用域，避免同一事务双重可变借用。
        let payment_no = self.generate_payment_no(tenant_id, txn).await?;

        let mut tx = self.write_scope(txn).await?;

        let voucher_lines = vec![
            VoucherLineRequest {
                account_code: "2202".to_string(),
                description: Some(format!(
                    "付款-{}",
                    req.supplier_name.clone().unwrap_or_default()
                )),
                debit: total_amount,
                credit: Decimal::new(0, 0),
                project_id: None,
                department_id: None,
                aux_type: None,
                aux_id: None,
                cash_flow_item: None,
            },
            VoucherLineRequest {
                account_code: "1002".to_string(),
                description: Some(format!(
                    "付款-{}",
                    req.supplier_name.clone().unwrap_or_default()
                )),
                debit: Decimal::new(0, 0),
                credit: total_amount,
                project_id: None,
                department_id: None,
                aux_type: None,
                aux_id: None,
                cash_flow_item: None,
            },
        ];

        let voucher_req = CreateVoucherRequest {
            voucher_date,
            voucher_type: VoucherType::Payment,
            lines: voucher_lines,
            description: req.remark.clone(),
            template_id: None,
        };

        let voucher = self
            .create_voucher_with_tx(&mut tx, tenant_id, voucher_req, created_by, locale)
            .await?;

        let payment: Payment = sqlx::query_as(
            only_own_schema_query!("finance", "INSERT INTO finance.core_finance_payments (tenant_id, voucher_id, payment_no, supplier_id, supplier_name, payment_method, bank_account_id, bank_name, bank_account_no, total_amount, currency, payment_date, remark, created_by, status)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
             RETURNING id, tenant_id, voucher_id, payment_no, supplier_id, supplier_name, payment_method, bank_account_id, bank_name, bank_account_no, total_amount, currency, exchange_rate, payment_date::date AS payment_date, actual_payment_date::date AS actual_payment_date, bank_transaction_no, executed_by, executed_at, remark, attachment_url, created_by, approved_by, status, created_at, updated_at"),
        )
        .bind(tenant_id)
        .bind(voucher.id)
        .bind(&payment_no)
        .bind(req.supplier_id)
        .bind(&req.supplier_name)
        .bind(&req.payment_method)
        .bind(req.bank_account_id)
        .bind(&req.bank_name)
        .bind(&req.bank_account_no)
        .bind(req.total_amount)
        .bind(&currency)
        .bind(payment_date.and_time(chrono::NaiveTime::MIN))
        .bind(&req.remark)
        .bind(created_by)
        .bind(crate::modules::ap_payment_status::PaymentStatus::Draft.as_str())
        .fetch_one(&mut tx)
        .await?;

        let mut items = Vec::new();
        for (i, item) in req.items.iter().enumerate() {
            let payment_item: PaymentItem = sqlx::query_as(
                only_own_schema_query!("finance", "INSERT INTO finance.core_finance_payment_items (tenant_id, payment_id, line_no, invoice_id, invoice_no, payable_id, payable_amount, payment_amount, remark, remaining_amount)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
                 RETURNING *"),
            )
            .bind(tenant_id)
            .bind(payment.id)
            .bind(i as i32 + 1)
            .bind(item.invoice_id)
            .bind(&item.invoice_no)
            .bind(item.payable_id)
            .bind(item.payable_amount)
            .bind(item.payment_amount)
            .bind(&item.remark)
            .bind(item.payable_amount - item.payment_amount)
            .fetch_one(&mut tx)
            .await?;
            items.push(payment_item);
        }

        tx.commit().await?;

        Ok(PaymentResponse {
            id: payment.id,
            payment_no: payment.payment_no,
            supplier_id: payment.supplier_id,
            supplier_name: payment.supplier_name,
            payment_method: payment.payment_method,
            total_amount: payment.total_amount,
            currency: payment.currency,
            payment_date: payment.payment_date,
            actual_payment_date: payment.actual_payment_date,
            bank_transaction_no: payment.bank_transaction_no,
            executed_by: payment.executed_by,
            executed_at: payment.executed_at,
            status: payment.status.clone(),
            remark: payment.remark,
            items,
            voucher_id: Some(voucher.id),
            created_at: payment.created_at,
        })
    }

    pub async fn get_payment(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<PaymentResponse, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let payment: Payment =
            sqlx::query_as(only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_id, payment_no, supplier_id, supplier_name, payment_method, bank_account_id, bank_name, bank_account_no, total_amount, currency, exchange_rate, payment_date::date AS payment_date, actual_payment_date::date AS actual_payment_date, bank_transaction_no, executed_by, executed_at, remark, attachment_url, created_by, approved_by, status, created_at, updated_at FROM finance.core_finance_payments WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND id = $2"))
                .bind(tenant_id)
                .bind(payment_id)
                .fetch_one(&mut scope)
                .await?;

        let items: Vec<PaymentItem> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, payment_id, line_no, invoice_id, invoice_no, payable_id, payable_amount, payment_amount, write_off_amount, write_off_status, write_off_date, write_off_by, remaining_amount, remark, created_at FROM finance.core_finance_payment_items WHERE (tenant_id = $1::uuid) AND payment_id = $2 ORDER BY line_no"),
        )
        .bind(tenant_id)
        .bind(payment_id)
        .fetch_all(&mut scope)
        .await?;
        // 释放读作用域借用，凭证读取复用同一请求事务。
        scope.commit().await?;

        Ok(PaymentResponse {
            id: payment.id,
            payment_no: payment.payment_no,
            supplier_id: payment.supplier_id,
            supplier_name: payment.supplier_name,
            payment_method: payment.payment_method,
            total_amount: payment.total_amount,
            currency: payment.currency,
            payment_date: payment.payment_date,
            actual_payment_date: payment.actual_payment_date,
            bank_transaction_no: payment.bank_transaction_no,
            executed_by: payment.executed_by,
            executed_at: payment.executed_at,
            status: payment.status.clone(),
            remark: payment.remark,
            items,
            voucher_id: payment.voucher_id,
            created_at: payment.created_at,
        })
    }

    pub async fn list_payments(
        &self,
        tenant_id: Uuid,
        params: PaymentQueryParams,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(Vec<PaymentResponse>, i64), TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let page = params.page.unwrap_or(1);
        let page_size = params.page_size.unwrap_or(20);
        let offset = (page - 1) * page_size;

        let status = match params
            .status
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => Some(
                crate::modules::ap_payment_status::normalize_payment_status(raw).ok_or_else(
                    || {
                        TopemsError::ValidationFailed(format!(
                            "非法付款单状态: {raw}，可选值: {}",
                            crate::modules::ap_payment_status::PaymentStatus::ALL
                                .iter()
                                .map(|s| s.as_str())
                                .collect::<Vec<_>>()
                                .join("/")
                        ))
                    },
                )?,
            ),
            None => None,
        };
        let start_date = params
            .start_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                    .map_err(|_| TopemsError::ValidationFailed(format!("非法开始日期: {s}")))
            })
            .transpose()?;
        let end_date = params
            .end_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                    .map_err(|_| TopemsError::ValidationFailed(format!("非法结束日期: {s}")))
            })
            .transpose()?;

        let mut scope = self.read_scope(txn).await?;

        let total: (i64,) = sqlx::query_as(only_own_schema_query!(
            "finance",
            "SELECT COUNT(*) FROM finance.core_finance_payments WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND ($2::uuid IS NULL OR supplier_id = $2) AND ($3::text IS NULL OR status = $3) AND ($4::date IS NULL OR payment_date >= $4) AND ($5::date IS NULL OR payment_date <= $5)"
        ))
        .bind(tenant_id)
        .bind(params.supplier_id)
        .bind(status.map(|s| s.as_str()))
        .bind(start_date)
        .bind(end_date)
        .fetch_one(&mut scope)
        .await?;

        let payments: Vec<Payment> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_id, payment_no, supplier_id, supplier_name, payment_method, bank_account_id, bank_name, bank_account_no, total_amount, currency, exchange_rate, payment_date::date AS payment_date, actual_payment_date::date AS actual_payment_date, bank_transaction_no, executed_by, executed_at, remark, attachment_url, created_by, approved_by, status, created_at, updated_at FROM finance.core_finance_payments WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND ($2::uuid IS NULL OR supplier_id = $2) AND ($3::text IS NULL OR status = $3) AND ($4::date IS NULL OR payment_date >= $4) AND ($5::date IS NULL OR payment_date <= $5) ORDER BY created_at DESC LIMIT $6 OFFSET $7"),
        )
        .bind(tenant_id)
        .bind(params.supplier_id)
        .bind(status.map(|s| s.as_str()))
        .bind(start_date)
        .bind(end_date)
        .bind(page_size)
        .bind(offset)
        .fetch_all(&mut scope)
        .await?;
        // 释放读作用域借用，循环内凭证读取复用同一请求事务。
        scope.commit().await?;

        let mut results = Vec::new();
        for payment in payments {
            results.push(PaymentResponse {
                id: payment.id,
                payment_no: payment.payment_no,
                supplier_id: payment.supplier_id,
                supplier_name: payment.supplier_name,
                payment_method: payment.payment_method,
                total_amount: payment.total_amount,
                currency: payment.currency,
                payment_date: payment.payment_date,
                actual_payment_date: payment.actual_payment_date,
                bank_transaction_no: payment.bank_transaction_no,
                executed_by: payment.executed_by,
                executed_at: payment.executed_at,
                status: payment.status.clone(),
                remark: payment.remark,
                items: vec![],
                voucher_id: payment.voucher_id,
                created_at: payment.created_at,
            });
        }

        Ok((results, total.0))
    }

    pub(super) async fn get_payment_response(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<PaymentResponse, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        let mut scope = self.read_scope(txn).await?;

        let payment: Payment =
            sqlx::query_as(only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_id, payment_no, supplier_id, supplier_name, payment_method, bank_account_id, bank_name, bank_account_no, total_amount, currency, exchange_rate, payment_date::date AS payment_date, actual_payment_date::date AS actual_payment_date, bank_transaction_no, executed_by, executed_at, remark, attachment_url, created_by, approved_by, status, created_at, updated_at FROM finance.core_finance_payments WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND id = $2"))
                .bind(tenant_id)
                .bind(payment_id)
                .fetch_one(&mut scope)
                .await?;

        let items: Vec<PaymentItem> = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT id, tenant_id, payment_id, line_no, invoice_id, invoice_no, payable_id, payable_amount, payment_amount, write_off_amount, write_off_status, write_off_date, write_off_by, remaining_amount, remark, created_at FROM finance.core_finance_payment_items WHERE (tenant_id = $1::uuid) AND payment_id = $2 ORDER BY line_no"),
        )
        .bind(tenant_id)
        .bind(payment_id)
        .fetch_all(&mut scope)
        .await?;
        // 释放读作用域借用，凭证读取复用同一请求事务。
        scope.commit().await?;

        Ok(PaymentResponse {
            id: payment.id,
            payment_no: payment.payment_no,
            supplier_id: payment.supplier_id,
            supplier_name: payment.supplier_name,
            payment_method: payment.payment_method,
            total_amount: payment.total_amount,
            currency: payment.currency,
            payment_date: payment.payment_date,
            actual_payment_date: payment.actual_payment_date,
            bank_transaction_no: payment.bank_transaction_no,
            executed_by: payment.executed_by,
            executed_at: payment.executed_at,
            status: payment.status.clone(),
            remark: payment.remark,
            items,
            voucher_id: payment.voucher_id,
            created_at: payment.created_at,
        })
    }

    #[allow(
        clippy::as_conversions,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap
    )]
    pub async fn update_payment(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
        req: CreatePaymentRequest,
        updated_by: &str,
        locale: &str,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<PaymentResponse, TopemsError> {
        let mut tx = self.write_scope(txn).await?;

        let payment: Payment =
            sqlx::query_as(only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_id, payment_no, supplier_id, supplier_name, payment_method, bank_account_id, bank_name, bank_account_no, total_amount, currency, exchange_rate, payment_date::date AS payment_date, actual_payment_date::date AS actual_payment_date, bank_transaction_no, executed_by, executed_at, remark, attachment_url, created_by, approved_by, status, created_at, updated_at FROM finance.core_finance_payments WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2"))
                .bind(tenant_id)
                .bind(payment_id)
                .fetch_one(&mut tx)
                .await?;

        if crate::modules::ap_payment_status::normalize_payment_status(&payment.status)
            != Some(crate::modules::ap_payment_status::PaymentStatus::Draft)
        {
            return Err(TopemsError::ValidationFailed(
                "仅草稿状态的付款单可编辑".to_string(),
            ));
        }
        let voucher_id = payment
            .voucher_id
            .ok_or_else(|| TopemsError::ValidationFailed("付款单未关联凭证".to_string()))?;
        // 释放写作用域借用，凭证读取复用同一请求事务后再继续写入。
        tx.commit().await?;
        let voucher = self.get_voucher(tenant_id, voucher_id, txn).await?;
        if voucher.status != VoucherStatus::Draft {
            return Err(TopemsError::ValidationFailed(
                "仅草稿状态的付款单可编辑".to_string(),
            ));
        }
        let mut tx = self.write_scope(txn).await?;

        sqlx::query(only_own_schema_query!(
            "finance",
            "DELETE FROM finance.core_finance_voucher_lines WHERE voucher_id = $1 AND tenant_id = $2"
        ))
        .bind(voucher_id)
        .bind(tenant_id)
        .execute(&mut tx)
        .await?;

        let total_amount: Decimal = req.items.iter().map(|i| i.payment_amount).sum();

        let voucher_lines = vec![
            VoucherLineRequest {
                account_code: "2202".to_string(),
                description: Some(format!(
                    "付款-{}",
                    req.supplier_name.clone().unwrap_or_default()
                )),
                debit: total_amount,
                credit: Decimal::new(0, 0),
                project_id: None,
                department_id: None,
                aux_type: None,
                aux_id: None,
                cash_flow_item: None,
            },
            VoucherLineRequest {
                account_code: "1002".to_string(),
                description: Some(format!(
                    "付款-{}",
                    req.supplier_name.clone().unwrap_or_default()
                )),
                debit: Decimal::new(0, 0),
                credit: total_amount,
                project_id: None,
                department_id: None,
                aux_type: None,
                aux_id: None,
                cash_flow_item: None,
            },
        ];

        self.update_voucher_lines_with_tx(
            &mut tx,
            tenant_id,
            voucher_id,
            voucher_lines,
            updated_by,
            locale,
        )
        .await?;

        let payment_update = sqlx::query(
            only_own_schema_query!("finance", "UPDATE finance.core_finance_payments SET supplier_id = $1, supplier_name = $2, payment_method = $3, bank_account_id = $4, bank_name = $5, bank_account_no = $6, total_amount = $7, remark = $8, updated_at = NOW() \
             WHERE tenant_id = $9 AND id = $10 AND status = ANY($11) AND deleted_at IS NULL"),
        )
        .bind(req.supplier_id)
        .bind(&req.supplier_name)
        .bind(&req.payment_method)
        .bind(req.bank_account_id)
        .bind(&req.bank_name)
        .bind(&req.bank_account_no)
        .bind(req.total_amount)
        .bind(&req.remark)
        .bind(tenant_id)
        .bind(payment_id)
        .bind(crate::modules::ap_payment_status::PaymentStatus::DRAFT_ONLY)
        .execute(&mut tx)
        .await?;
        if payment_update.rows_affected() == 0 {
            return Err(TopemsError::ValidationFailed(
                "付款单已提交、已删除或状态已变化，不能继续编辑".to_string(),
            ));
        }

        sqlx::query(only_own_schema_query!(
            "finance",
            "DELETE FROM finance.core_finance_payment_items WHERE payment_id = $1"
        ))
        .bind(payment_id)
        .execute(&mut tx)
        .await?;

        let mut items = Vec::new();
        for (i, item) in req.items.iter().enumerate() {
            let payment_item: PaymentItem = sqlx::query_as(
                only_own_schema_query!("finance", "INSERT INTO finance.core_finance_payment_items (tenant_id, payment_id, line_no, invoice_id, invoice_no, payable_amount, payment_amount, remark)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 RETURNING *"),
            )
            .bind(tenant_id)
            .bind(payment_id)
            .bind(i as i32 + 1)
            .bind(item.invoice_id)
            .bind(&item.invoice_no)
            .bind(item.payable_amount)
            .bind(item.payment_amount)
            .bind(&item.remark)
            .fetch_one(&mut tx)
            .await?;
            items.push(payment_item);
        }

        tx.commit().await?;

        self.get_payment(tenant_id, payment_id, txn).await
    }

    pub async fn delete_payment(
        &self,
        tenant_id: Uuid,
        payment_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<(), TopemsError> {
        let mut scope = self.write_scope(txn).await?;

        let payment: Payment =
            sqlx::query_as(only_own_schema_query!("finance", "SELECT id, tenant_id, voucher_id, payment_no, supplier_id, supplier_name, payment_method, bank_account_id, bank_name, bank_account_no, total_amount, currency, exchange_rate, payment_date::date AS payment_date, actual_payment_date::date AS actual_payment_date, bank_transaction_no, executed_by, executed_at, remark, attachment_url, created_by, approved_by, status, created_at, updated_at FROM finance.core_finance_payments WHERE deleted_at IS NULL AND tenant_id = $1 AND id = $2"))
                .bind(tenant_id)
                .bind(payment_id)
                .fetch_one(&mut scope)
                .await?;

        if crate::modules::ap_payment_status::normalize_payment_status(&payment.status)
            != Some(crate::modules::ap_payment_status::PaymentStatus::Draft)
        {
            return Err(TopemsError::ValidationFailed(
                "仅草稿状态的付款单可删除".to_string(),
            ));
        }
        let voucher_id = payment
            .voucher_id
            .ok_or_else(|| TopemsError::ValidationFailed("付款单未关联凭证".to_string()))?;
        // 释放读作用域借用，凭证读取复用同一请求事务后再继续写入。
        scope.commit().await?;
        let voucher = self.get_voucher(tenant_id, voucher_id, txn).await?;
        if voucher.status != VoucherStatus::Draft {
            return Err(TopemsError::ValidationFailed(
                "仅草稿状态的付款单可删除".to_string(),
            ));
        }

        let mut scope = self.write_scope(txn).await?;
        let delete_result = sqlx::query(only_own_schema_query!(
            "finance",
            "UPDATE finance.core_finance_payments SET deleted_at = NOW() WHERE id = $1 AND tenant_id = $2 AND status = ANY($3) AND deleted_at IS NULL"
        ))
        .bind(payment_id)
        .bind(tenant_id)
        .bind(crate::modules::ap_payment_status::PaymentStatus::DRAFT_ONLY)
        .execute(&mut scope)
        .await?;
        if delete_result.rows_affected() == 0 {
            return Err(TopemsError::ValidationFailed(
                "付款单已提交、已删除或状态已变化，不能删除".to_string(),
            ));
        }

        scope.commit().await?;

        Ok(())
    }

    pub(super) async fn generate_payment_no(
        &self,
        tenant_id: Uuid,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<String, TopemsError> {
        let today = Utc::now();
        let date_str = format!("{}{:02}{:02}", today.year(), today.month(), today.day());
        let prefix = format!("FK{}", date_str);

        let mut scope = self.read_scope(txn).await?;

        let count: (i64,) = sqlx::query_as(
            only_own_schema_query!("finance", "SELECT COUNT(*) FROM finance.core_finance_payments WHERE deleted_at IS NULL AND tenant_id = $1 AND payment_no LIKE $2"),
        )
        .bind(tenant_id)
        .bind(format!("{}%", prefix))
        .fetch_one(&mut scope)
        .await?;

        Ok(format!("{}{:04}", prefix, count.0 + 1))
    }

    pub async fn export_payments(
        &self,
        tenant_id: Uuid,
        req: ExportPaymentRequest,
        txn: &mut sqlx::Transaction<'static, sqlx::Postgres>,
    ) -> Result<ExportPaymentResponse, TopemsError> {
        let tenant_id = super::require_tenant(tenant_id)?;
        tracing::info!(
            "开始导出付款单, tenant_id={}, format={}, status={}, start_date={}, end_date={}",
            tenant_id,
            req.format,
            req.status.as_deref().unwrap_or("None"),
            req.start_date.as_deref().unwrap_or("None"),
            req.end_date.as_deref().unwrap_or("None")
        );

        let status = match req
            .status
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => Some(
                crate::modules::ap_payment_status::normalize_payment_status(raw).ok_or_else(
                    || TopemsError::ValidationFailed(format!("非法付款单状态: {raw}")),
                )?,
            ),
            None => None,
        };
        let start_date = req
            .start_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                    .map_err(|_| TopemsError::ValidationFailed(format!("非法开始日期: {s}")))
            })
            .transpose()?;
        let end_date = req
            .end_date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                    .map_err(|_| TopemsError::ValidationFailed(format!("非法结束日期: {s}")))
            })
            .transpose()?;

        let mut scope = self.read_scope(txn).await?;

        let rows = sqlx::query_as::<_, Payment>(only_own_schema_query!(
            "finance",
            "SELECT id, tenant_id, voucher_id, payment_no, supplier_id, supplier_name, payment_method, bank_account_id, bank_name, bank_account_no, total_amount, currency, exchange_rate, payment_date::date AS payment_date, actual_payment_date::date AS actual_payment_date, bank_transaction_no, executed_by, executed_at, remark, attachment_url, created_by, approved_by, status, created_at, updated_at FROM finance.core_finance_payments WHERE deleted_at IS NULL AND (tenant_id = $1::uuid) AND ($2::text IS NULL OR status = $2) AND ($3::date IS NULL OR payment_date >= $3) AND ($4::date IS NULL OR payment_date <= $4) ORDER BY created_at DESC"
        ))
        .bind(tenant_id)
        .bind(status.map(|s| s.as_str()))
        .bind(start_date)
        .bind(end_date)
        .fetch_all(&mut scope)
        .await?;
        // 释放读作用域借用，循环内凭证读取复用同一请求事务。
        scope.commit().await?;

        tracing::info!("查询付款单数据成功, 共{}条记录", rows.len());

        let mut total_amount = Decimal::ZERO;
        let mut export_rows = Vec::new();

        for payment in rows {
            total_amount += payment.total_amount;

            let Some(voucher_id) = payment.voucher_id else {
                tracing::warn!("付款单未关联凭证，跳过导出, payment_id={}", payment.id);
                continue;
            };
            let voucher = match self.get_voucher(tenant_id, voucher_id, txn).await {
                Ok(v) => v,
                Err(_) => {
                    tracing::warn!(
                        "无法获取付款单关联凭证, payment_id={}, voucher_id={}",
                        payment.id,
                        voucher_id
                    );
                    continue;
                }
            };

            export_rows.push(serde_json::json!({
                "payment_no": payment.payment_no,
                "supplier_name": payment.supplier_name,
                "payment_method": payment.payment_method,
                "total_amount": payment.total_amount.to_string(),
                "currency": payment.currency,
                "payment_date": payment.payment_date.map(|d| d.to_string()),
                "actual_payment_date": payment.actual_payment_date.map(|d| d.to_string()),
                "bank_transaction_no": payment.bank_transaction_no,
                "status": voucher.status.to_string(),
                "created_at": payment.created_at.to_rfc3339(),
            }));
        }

        let total_count = export_rows.len();

        let file_data = match req.format {
            ExportFormat::Json => serde_json::to_string(&export_rows).map_err(|e| {
                TopemsError::Internal(format!("Failed to serialize export data: {}", e))
            })?,
            ExportFormat::Csv => {
                let mut wtr = Writer::from_writer(vec![]);
                wtr.write_record([
                    "付款单号",
                    "供应商",
                    "付款方式",
                    "金额",
                    "币种",
                    "付款日期",
                    "实际付款日期",
                    "银行流水号",
                    "状态",
                    "创建时间",
                ])
                .map_err(|e| TopemsError::Internal(format!("Failed to write CSV header: {}", e)))?;
                for row in &export_rows {
                    wtr.write_record([
                        row["payment_no"].as_str().unwrap_or(""),
                        row["supplier_name"].as_str().unwrap_or(""),
                        row["payment_method"].as_str().unwrap_or(""),
                        row["total_amount"].as_str().unwrap_or(""),
                        row["currency"].as_str().unwrap_or(""),
                        row["payment_date"].as_str().unwrap_or(""),
                        row["actual_payment_date"].as_str().unwrap_or(""),
                        row["bank_transaction_no"].as_str().unwrap_or(""),
                        row["status"].as_str().unwrap_or(""),
                        row["created_at"].as_str().unwrap_or(""),
                    ])
                    .map_err(|e| {
                        TopemsError::Internal(format!("Failed to write CSV row: {}", e))
                    })?;
                }
                String::from_utf8(wtr.into_inner().map_err(|e| {
                    TopemsError::Internal(format!("Failed to flush CSV writer: {}", e))
                })?)
                .map_err(|e| {
                    TopemsError::Internal(format!("Failed to convert CSV to string: {}", e))
                })?
            }
            _ => serde_json::to_string(&export_rows).map_err(|e| {
                TopemsError::Internal(format!("Failed to serialize export data: {}", e))
            })?,
        };

        let file_name = format!("payments_export_{}.{}", Utc::now().timestamp(), req.format);

        tracing::info!(
            "付款单导出完成, file_name={}, total_count={}, total_amount={}",
            file_name,
            total_count,
            total_amount
        );

        Ok(ExportPaymentResponse {
            file_name,
            format: req.format,
            total_count,
            total_amount,
            file_data,
            created_at: Utc::now(),
        })
    }
}

#[cfg(test)]
mod b3_payment_db_tests {
    use super::*;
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

    /// 系统通道播种：测试租户 + 唯一公司主体 + 默认科目（bootstrap 含 1002 / 2202）。
    async fn seed_tenant_with_company_accounts(db: &Db) -> Uuid {
        let tenant = Uuid::new_v4();
        let mut sys = db.scope_system().await.expect("系统作用域开启");
        sqlx::query("INSERT INTO public.core_tenants (id, name, code) VALUES ($1, $2, $3)")
            .bind(tenant)
            .bind("F-V Payment E2E")
            .bind(format!("fvp-{}", &tenant.to_string()[..8]))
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
            .bind("F-V No-Company")
            .bind(format!("fvn-{}", &tenant.to_string()[..8]))
            .execute(&mut sys)
            .await
            .expect("创建无公司租户失败");
        sys.commit().await.expect("种子提交");
        tenant
    }

    async fn cleanup_payment_tenant(db: &Db, tid: Uuid) {
        let mut sys = db.scope_system().await.expect("清理作用域开启");
        sqlx::query("DELETE FROM finance.core_finance_payment_items WHERE tenant_id = $1")
            .bind(tid)
            .execute(&mut sys)
            .await
            .expect("清理付款明细");
        sqlx::query("DELETE FROM finance.core_finance_payments WHERE tenant_id = $1")
            .bind(tid)
            .execute(&mut sys)
            .await
            .expect("清理付款单");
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

    fn payment_request(total: Decimal, item_amount: Decimal) -> CreatePaymentRequest {
        CreatePaymentRequest {
            supplier_id: None,
            supplier_name: Some("测试供应商".to_string()),
            payment_method: "银行转账".to_string(),
            bank_account_id: None,
            bank_name: None,
            bank_account_no: None,
            total_amount: total,
            currency: None,
            payment_date: None,
            remark: None,
            items: vec![PaymentItemRequest {
                invoice_id: None,
                invoice_no: None,
                payable_id: None,
                payable_amount: item_amount,
                payment_amount: item_amount,
                remark: None,
            }],
        }
    }

    /// 入口校验：明细合计与总金额不一致拒绝，不落付款单、不生成凭证。
    #[tokio::test]
    async fn create_payment_mismatched_total_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");

        let tenant =
            seed_tenant_with_company_accounts(&Db::new(pool.clone(), "finance, public, shared"))
                .await;
        let db = Db::new(pool.clone(), "finance, public, shared");
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();
        // 明细 80，总金额填 100，合计不符
        let req = payment_request(Decimal::new(100, 0), Decimal::new(80, 0));

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .create_payment(tenant, req, &actor, "zh-CN", &mut txn)
                .await
                .expect_err("合计不符必须拒绝");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("合计与总金额不一致"),
            "错误应指明明细合计与总金额不符: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let pay_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_payments WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("付款单计数");
        let voucher_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_vouchers WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("凭证计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(pay_count, 0, "拒绝后不得落付款单");
        assert_eq!(voucher_count, 0, "拒绝后不得生成凭证");
        cleanup_payment_tenant(&db, tenant).await;
    }

    /// fail-closed：租户无公司主体，拒绝生成凭证，不落付款单。
    #[tokio::test]
    async fn create_payment_missing_company_rejected() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_without_company(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };
        let actor = Uuid::new_v4().to_string();
        let req = payment_request(Decimal::new(80, 0), Decimal::new(80, 0));

        let err = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let err = svc
                .create_payment(tenant, req, &actor, "zh-CN", &mut txn)
                .await
                .expect_err("无公司主体必须拒绝");
            txn.rollback().await.unwrap();
            err
        })
        .await;

        assert!(
            err.to_string().contains("无公司主体"),
            "错误应指明无公司主体: {err}"
        );
        let mut sys = db.scope_system().await.expect("核查作用域开启");
        let pay_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM finance.core_finance_payments WHERE tenant_id = $1",
        )
        .bind(tenant)
        .fetch_one(&mut sys)
        .await
        .expect("付款单计数");
        sys.rollback().await.expect("查询回滚");
        assert_eq!(pay_count, 0, "拒绝后不得落付款单");
        cleanup_payment_tenant(&db, tenant).await;
    }

    /// 空库导出：query_as 空结果不构造 Payment 行（规避 #131 日期类型解码），返回零计数与空数组。
    #[tokio::test]
    async fn export_empty_returns_zero() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let req = ExportPaymentRequest {
            format: ExportFormat::Json,
            status: None,
            start_date: None,
            end_date: None,
        };

        let resp = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc.export_payments(tenant, req, &mut txn).await;
            txn.rollback().await.unwrap();
            out
        })
        .await
        .expect("空库导出应成功");

        assert_eq!(resp.total_count, 0);
        assert_eq!(resp.total_amount, Decimal::ZERO);
        assert_eq!(resp.file_data, "[]");
        cleanup_payment_tenant(&db, tenant).await;
    }

    /// 空库付款列表：query_as 空结果不构造 Payment 行（规避 #131 日期解码），返空 Vec 与总数 0。
    #[tokio::test]
    async fn list_empty_returns_zero() {
        let pool = sqlx::PgPool::connect(
            &std::env::var("TEST_DATABASE_URL").expect("[test-dsn] 未设置 TEST_DATABASE_URL"),
        )
        .await
        .expect("测试库连接");

        let db = Db::new(pool.clone(), "finance, public, shared");
        let tenant = seed_tenant_with_company_accounts(&db).await;
        let svc = test_service(db.clone());
        let ctx = RlsRequestTenant {
            tenant,
            system: false,
        };

        let params = PaymentQueryParams {
            supplier_id: None,
            status: None,
            start_date: None,
            end_date: None,
            page: None,
            page_size: None,
        };

        let (results, total) = scope_request_tenant(ctx, async {
            let mut txn = pool.begin().await.unwrap();
            let out = svc.list_payments(tenant, params, &mut txn).await;
            txn.rollback().await.unwrap();
            out
        })
        .await
        .expect("空库列表应成功");

        assert!(results.is_empty());
        assert_eq!(total, 0);
        cleanup_payment_tenant(&db, tenant).await;
    }
}
