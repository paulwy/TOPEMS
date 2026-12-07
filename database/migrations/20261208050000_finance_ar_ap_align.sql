-- P1b-1：finance.receivables / finance.payables 补齐 ERP 台账侧依赖列
--
-- 背景：回款（collection）、预付（prepayment）、账龄（aging）目前读写
-- finance.erp_receivables / finance.erp_payables，而前端应收应付页与
-- operational.rs 使用 finance.receivables / finance.payables。两套表并存。
-- 按模块边界决策（见 docs/audit/2026-12/20261208-finance-ar-ap-dual-impl-triage.md），
-- 废弃 finance.erp_*，统一到财务单据表，因此需要先给两张表补上回款链依赖的列。
--
-- 幂等：ADD COLUMN IF NOT EXISTS + 只回填 NULL；可回滚（DROP COLUMN，数据可由
-- invoice_number 与金额重建）。
-- 票号唯一：回款按票号 0 命中 / 多命中判定依赖唯一性，补部分唯一索引。

BEGIN;

-- 应收
ALTER TABLE finance.receivables
    ADD COLUMN IF NOT EXISTS receivable_no text,
    ADD COLUMN IF NOT EXISTS customer_id uuid,
    ADD COLUMN IF NOT EXISTS currency text DEFAULT 'CNY',
    ADD COLUMN IF NOT EXISTS settlement_status text;

UPDATE finance.receivables
   SET receivable_no = invoice_number
 WHERE receivable_no IS NULL;

UPDATE finance.receivables
   SET currency = 'CNY'
 WHERE currency IS NULL;

UPDATE finance.receivables
   SET settlement_status = CASE
        WHEN received_amount IS NULL OR received_amount <= 0 THEN 'unpaid'
        WHEN received_amount >= amount THEN 'paid'
        ELSE 'partial'
       END
 WHERE settlement_status IS NULL;

-- 应付
ALTER TABLE finance.payables
    ADD COLUMN IF NOT EXISTS payable_no text,
    ADD COLUMN IF NOT EXISTS supplier_id uuid,
    ADD COLUMN IF NOT EXISTS currency text DEFAULT 'CNY',
    ADD COLUMN IF NOT EXISTS settlement_status text;

UPDATE finance.payables
   SET payable_no = invoice_number
 WHERE payable_no IS NULL;

UPDATE finance.payables
   SET currency = 'CNY'
 WHERE currency IS NULL;

UPDATE finance.payables
   SET settlement_status = CASE
        WHEN paid_amount IS NULL OR paid_amount <= 0 THEN 'unpaid'
        WHEN paid_amount >= amount THEN 'paid'
        ELSE 'partial'
       END
 WHERE settlement_status IS NULL;

CREATE UNIQUE INDEX IF NOT EXISTS uq_finance_receivables_tenant_invoice
    ON finance.receivables (tenant_id, invoice_number)
 WHERE deleted_at IS NULL;

CREATE UNIQUE INDEX IF NOT EXISTS uq_finance_payables_tenant_invoice
    ON finance.payables (tenant_id, invoice_number)
 WHERE deleted_at IS NULL;

COMMIT;

-- 回滚（手工，勿自动执行）：
--   DROP INDEX IF EXISTS finance.uq_finance_receivables_tenant_invoice;
--   DROP INDEX IF EXISTS finance.uq_finance_payables_tenant_invoice;
--   ALTER TABLE finance.receivables
--     DROP COLUMN IF EXISTS receivable_no, DROP COLUMN IF EXISTS customer_id,
--     DROP COLUMN IF EXISTS currency, DROP COLUMN IF EXISTS settlement_status;
--   ALTER TABLE finance.payables
--     DROP COLUMN IF EXISTS payable_no, DROP COLUMN IF EXISTS supplier_id,
--     DROP COLUMN IF EXISTS currency, DROP COLUMN IF EXISTS settlement_status;
