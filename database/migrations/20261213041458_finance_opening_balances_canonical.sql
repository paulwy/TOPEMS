-- ============================================================================
-- 20261213041458 — 财务期初余额收敛为唯一标准表 finance.core_finance_account_opening_balances
-- ============================================================================
-- 背景：遗留清单 12-06-01 类 5。财务期初余额长期存在三处名字：
--   finance.opening_balances                                  ← report/接口实际读写（非标准前缀）
--   public.core_finance_account_opening_balances              ← 空壳，已于 20261119100000_b2 归档下线
--   erp.opening_balances                                      ← 误名旧表，属物料/库存口径，不并入财务期初
-- 口径：财务期初余额唯一收敛表 = finance.core_finance_account_opening_balances
--   （finance schema + core_finance_ 标准前缀），标准列
--   id/tenant_id/company_id/account_id/subject_code/subject_name/period/
--   debit_balance/credit_balance/created_at/updated_at/deleted_at 已在位。
--
-- 幂等：本迁移只做改名，先判「旧名存在且新名不存在」才执行；
--       重复执行时两个条件都不成立，为 no-op。
-- 数据：生产 2026-12-12 只读复核 finance.opening_balances 0 行，改名不涉及数据搬迁。
-- 回滚见 database/rollback/20261213041458_finance_opening_balances_canonical.rollback.sql
--   （新名 → 旧名，索引/约束名一并回滚；数据不受影响）。
-- ============================================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

DO $ob_canonical$
BEGIN
    IF to_regclass('finance.opening_balances') IS NOT NULL
       AND to_regclass('finance.core_finance_account_opening_balances') IS NULL THEN
        ALTER TABLE finance.opening_balances
            RENAME TO core_finance_account_opening_balances;
        RAISE NOTICE 'finance.opening_balances → finance.core_finance_account_opening_balances';
    ELSE
        RAISE NOTICE 'finance.opening_balances 不存在或标准名已存在，跳过表名收敛';
    END IF;

    IF to_regclass('finance.opening_balances_pkey') IS NOT NULL
       AND to_regclass('finance.core_finance_account_opening_balances_pkey') IS NULL THEN
        ALTER INDEX finance.opening_balances_pkey
            RENAME TO core_finance_account_opening_balances_pkey;
    END IF;

    IF to_regclass('finance.idx_opening_balances_account') IS NOT NULL
       AND to_regclass('finance.idx_core_finance_account_opening_balances_account') IS NULL THEN
        ALTER INDEX finance.idx_opening_balances_account
            RENAME TO idx_core_finance_account_opening_balances_account;
    END IF;

    IF to_regclass('finance.idx_opening_balances_tenant_company') IS NOT NULL
       AND to_regclass('finance.idx_core_finance_account_opening_balances_tenant_company') IS NULL THEN
        ALTER INDEX finance.idx_opening_balances_tenant_company
            RENAME TO idx_core_finance_account_opening_balances_tenant_company;
    END IF;

    IF to_regclass('finance.uq_opening_balance_company_period_subject') IS NOT NULL
       AND to_regclass('finance.uq_core_finance_account_opening_balance_company_period_subject') IS NULL THEN
        ALTER INDEX finance.uq_opening_balance_company_period_subject
            RENAME TO uq_core_finance_account_opening_balance_company_period_subject;
    END IF;
END
$ob_canonical$;

COMMENT ON TABLE finance.core_finance_account_opening_balances IS
    '财务期初余额唯一收敛表（类 5 口径：finance schema + core_finance_ 前缀）；report/接口一律引用本表，不出现 finance.opening_balances。';
