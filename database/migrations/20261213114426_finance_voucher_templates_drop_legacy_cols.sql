-- ============================================================================
-- 20261213114426 — 凭证模板新旧列收敛（12-06-01 类 3）
-- ============================================================================
-- 背景：遗留清单 12-06-01 类 3。finance.finance_voucher_templates 同时存在
--   新列 template_type 与旧列 voucher_type，以及冗余默认账户列
--   default_debit_account / default_credit_account；Rust 侧长期
--   「读新列（COALESCE 兜底）、写旧列」，且结构体字段与 SELECT 列错位（#138）。
-- 口径（拍板方案 §类3）：
--   1. 模板类型唯一事实源 = template_type；先把 voucher_type 存量回填到
--      template_type（仅当新列为 NULL/空串），再删除旧列。
--   2. 默认借贷账户统一由明细行 finance.finance_voucher_template_lines
--      （direction=debit/credit + account_code）承载，删除模板头冗余两列。
-- 数据：生产 2026-12-13 只读复核 finance.finance_voucher_templates 0 行、
--   lines 0 行；回填语句仍保留以兼容其他环境的存量数据。
-- 幂等：回填 DO 块先判 voucher_type 列存在；DROP 用 IF EXISTS，可安全重放。
-- 回滚见 database/rollback/20261213114426_finance_voucher_templates_drop_legacy_cols.rollback.sql
--   （重新加回三列，并把 template_type 复制回 voucher_type；
--    default_debit/credit_account 的历史值在正向删除后无法恢复，
--    生产 0 行故无损失）。
-- ============================================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 仅在 template_type 为空时用旧 voucher_type 回填，生产复核 0 行
-- destructive-owner: finance
-- destructive-ticket: FINANCE-VT-LEGACY-COLS-20261213
-- destructive-expires: 2027-06-10
-- destructive-max-rows: 0
-- destructive-backup: 应用前 pg_dump -t finance.finance_voucher_templates（生产 0 行，/tmp/backup-finance-vt-legacy-20261213.sql）
DO $vt_backfill$
BEGIN
    IF EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'finance'
          AND table_name = 'finance_voucher_templates'
          AND column_name = 'voucher_type'
    ) THEN
        UPDATE finance.finance_voucher_templates
        SET template_type = voucher_type
        WHERE (template_type IS NULL OR btrim(template_type) = '')
          AND voucher_type IS NOT NULL
          AND btrim(voucher_type) <> '';
    END IF;
END
$vt_backfill$;

-- destructive-gate: allow
-- destructive-kind: DROP COLUMN
-- destructive-reason: 模板类型统一为 template_type、默认账户改由 lines 明细承载，三旧列生产 0 行且 Rust 已零引用
-- destructive-owner: finance
-- destructive-ticket: FINANCE-VT-LEGACY-COLS-20261213
-- destructive-expires: 2027-06-10
-- destructive-rows-at-review: 0
-- destructive-backup: 应用前 pg_dump -t finance.finance_voucher_templates（生产 0 行，/tmp/backup-finance-vt-legacy-20261213.sql）
ALTER TABLE finance.finance_voucher_templates
    DROP COLUMN IF EXISTS voucher_type,
    DROP COLUMN IF EXISTS default_debit_account,
    DROP COLUMN IF EXISTS default_credit_account;

COMMENT ON COLUMN finance.finance_voucher_templates.template_type IS
    '模板类型（payment/receipt/transfer/general 等）；20261213114426 起为唯一事实源，旧 voucher_type 已删除';
