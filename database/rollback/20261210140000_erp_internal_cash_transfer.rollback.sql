ALTER TABLE erp.internal_transactions
    DROP CONSTRAINT IF EXISTS ck_internal_transactions_cash_transfer_tag;

ALTER TABLE erp.internal_transactions
    DROP CONSTRAINT IF EXISTS ck_internal_transactions_cash_flow_item;

ALTER TABLE erp.internal_transactions
    DROP COLUMN IF EXISTS cash_flow_item;
