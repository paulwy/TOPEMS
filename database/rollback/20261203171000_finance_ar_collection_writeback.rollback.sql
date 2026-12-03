-- 回滚：撤销 B-3 P1 收款 ↔ 应收核销回写闭环的 schema 变更（20261203171000）
-- （只回滚约束 / 索引 / 列；已回写的 received_amount 与进度态属业务数据，不还原）

DO $$
BEGIN
    IF to_regclass('finance.erp_collection_records') IS NOT NULL THEN
        ALTER TABLE finance.erp_collection_records
            DROP CONSTRAINT IF EXISTS fk_erp_collection_records_receivable_id;
        DROP INDEX IF EXISTS finance.idx_erp_collection_records_receivable_id;
        DROP INDEX IF EXISTS finance.idx_erp_collection_records_tenant_invoice;
        DROP INDEX IF EXISTS finance.idx_erp_collection_records_tenant_customer;
        ALTER TABLE finance.erp_collection_records DROP COLUMN IF EXISTS receivable_id;
    END IF;

    IF to_regclass('finance.erp_receivables') IS NOT NULL THEN
        DROP INDEX IF EXISTS finance.idx_erp_receivables_tenant_invoice;
        DROP INDEX IF EXISTS finance.idx_erp_receivables_tenant_customer;
        ALTER TABLE finance.erp_receivables
            DROP CONSTRAINT IF EXISTS ck_erp_receivables_received_amount_range;
        ALTER TABLE finance.erp_receivables
            DROP CONSTRAINT IF EXISTS ck_erp_receivables_settlement_status;
        ALTER TABLE finance.erp_receivables DROP COLUMN IF EXISTS settlement_status;
    END IF;
END $$;
