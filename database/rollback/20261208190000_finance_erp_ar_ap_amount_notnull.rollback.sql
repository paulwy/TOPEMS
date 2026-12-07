-- 回滚：撤回 finance.erp_receivables / erp_payables 四个金额列的 NOT NULL
--
-- 对应正向迁移：20261208190000_finance_erp_ar_ap_amount_notnull.sql
--
-- 说明：
--   - 只 DROP NOT NULL，保留 DEFAULT 0（该默认在正向迁移之前就已存在）。
--   - 正向迁移回填的 NULL→0 不可逆（无旧值留痕），回滚后数据保持 0，语义等价。
--   - 纯结构操作，无数据风险。

ALTER TABLE finance.erp_receivables
    ALTER COLUMN amount DROP NOT NULL,
    ALTER COLUMN received_amount DROP NOT NULL;

ALTER TABLE finance.erp_payables
    ALTER COLUMN amount DROP NOT NULL,
    ALTER COLUMN paid_amount DROP NOT NULL;
