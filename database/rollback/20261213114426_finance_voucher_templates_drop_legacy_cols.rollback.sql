-- 回滚：恢复 finance.finance_voucher_templates 的三个旧列
-- 注意：default_debit_account/default_credit_account 的历史值在正向删除后
-- 无法恢复（生产 0 行，无损失）；voucher_type 用 template_type 回填。
SET lock_timeout = '5s';
SET statement_timeout = '120s';

DO $vt_legacy_cols_rollback$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'finance'
          AND table_name = 'finance_voucher_templates'
          AND column_name = 'voucher_type'
    ) THEN
        ALTER TABLE finance.finance_voucher_templates
            ADD COLUMN voucher_type character varying(255);
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'finance'
          AND table_name = 'finance_voucher_templates'
          AND column_name = 'default_debit_account'
    ) THEN
        ALTER TABLE finance.finance_voucher_templates
            ADD COLUMN default_debit_account character varying(255);
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'finance'
          AND table_name = 'finance_voucher_templates'
          AND column_name = 'default_credit_account'
    ) THEN
        ALTER TABLE finance.finance_voucher_templates
            ADD COLUMN default_credit_account character varying(255);
    END IF;

    UPDATE finance.finance_voucher_templates
    SET voucher_type = template_type
    WHERE voucher_type IS NULL
      AND template_type IS NOT NULL;
END
$vt_legacy_cols_rollback$;
