ALTER TABLE finance.core_finance_ledger
    DROP CONSTRAINT IF EXISTS ck_ledger_cash_flow_item;
ALTER TABLE finance.core_finance_voucher_lines
    DROP CONSTRAINT IF EXISTS ck_voucher_lines_cash_flow_item;
ALTER TABLE finance.core_finance_ledger
    DROP COLUMN IF EXISTS cash_flow_item;
ALTER TABLE finance.core_finance_voucher_lines
    DROP COLUMN IF EXISTS cash_flow_item;
