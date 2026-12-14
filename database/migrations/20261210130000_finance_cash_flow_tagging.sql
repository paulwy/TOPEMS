-- 现金流量项目标记：录入侧在凭证行上打标，合并/单体取数侧据此汇总。
-- 允许值收了封闭集合，避免前端自由文本导致同一笔现金流归类飘移。
ALTER TABLE finance.core_finance_voucher_lines
    ADD COLUMN IF NOT EXISTS cash_flow_item varchar(20);

ALTER TABLE finance.core_finance_ledger
    ADD COLUMN IF NOT EXISTS cash_flow_item varchar(20);

ALTER TABLE finance.core_finance_voucher_lines
    ADD CONSTRAINT ck_voucher_lines_cash_flow_item
    CHECK (cash_flow_item IS NULL OR cash_flow_item IN ('operating', 'investing', 'financing'));

ALTER TABLE finance.core_finance_ledger
    ADD CONSTRAINT ck_ledger_cash_flow_item
    CHECK (cash_flow_item IS NULL OR cash_flow_item IN ('operating', 'investing', 'financing'));

COMMENT ON COLUMN finance.core_finance_voucher_lines.cash_flow_item IS
    '现金流量项目：operating/investing/financing，仅现金类科目行（1001/1002/1012）需要打标';
COMMENT ON COLUMN finance.core_finance_ledger.cash_flow_item IS
    '现金流量项目（过账时从凭证行带下来）';
