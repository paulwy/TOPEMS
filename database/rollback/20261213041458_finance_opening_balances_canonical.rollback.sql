-- 回滚：finance.core_finance_account_opening_balances → finance.opening_balances
-- 只回名字（表/索引/约束），不动数据、不动 RLS 策略（策略随表，名字不变）。
SET lock_timeout = '5s';
SET statement_timeout = '120s';

DO $ob_canonical_rollback$
BEGIN
    IF to_regclass('finance.core_finance_account_opening_balances') IS NOT NULL
       AND to_regclass('finance.opening_balances') IS NULL THEN
        ALTER TABLE finance.core_finance_account_opening_balances
            RENAME TO opening_balances;
    END IF;

    IF to_regclass('finance.core_finance_account_opening_balances_pkey') IS NOT NULL
       AND to_regclass('finance.opening_balances_pkey') IS NULL THEN
        ALTER INDEX finance.core_finance_account_opening_balances_pkey
            RENAME TO opening_balances_pkey;
    END IF;

    IF to_regclass('finance.idx_core_finance_account_opening_balances_account') IS NOT NULL
       AND to_regclass('finance.idx_opening_balances_account') IS NULL THEN
        ALTER INDEX finance.idx_core_finance_account_opening_balances_account
            RENAME TO idx_opening_balances_account;
    END IF;

    IF to_regclass('finance.idx_core_finance_account_opening_balances_tenant_company') IS NOT NULL
       AND to_regclass('finance.idx_opening_balances_tenant_company') IS NULL THEN
        ALTER INDEX finance.idx_core_finance_account_opening_balances_tenant_company
            RENAME TO idx_opening_balances_tenant_company;
    END IF;

    IF to_regclass('finance.uq_core_finance_account_opening_balance_company_period_subject') IS NOT NULL
       AND to_regclass('finance.uq_opening_balance_company_period_subject') IS NULL THEN
        ALTER INDEX finance.uq_core_finance_account_opening_balance_company_period_subject
            RENAME TO uq_opening_balance_company_period_subject;
    END IF;
END
$ob_canonical_rollback$;
