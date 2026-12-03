-- 回滚：撤销 B1 第一批（M1~M5）核销明细表、预收台账、收款累计/剩余列与中间态枚举（20261204000010）
-- （只回滚表 / 约束 / 索引 / 列；已分摊明细与预收余额属业务数据，不还原）

DO $$
BEGIN
    -- M1 核销明细表
    IF to_regclass('finance.erp_collection_allocations') IS NOT NULL THEN
        DROP POLICY IF EXISTS rls_tenant_isolation ON finance.erp_collection_allocations;
        DROP INDEX IF EXISTS finance.idx_erp_collection_allocations_tenant_collection;
        DROP INDEX IF EXISTS finance.idx_erp_collection_allocations_tenant_receivable;
        ALTER TABLE finance.erp_collection_allocations
            DROP CONSTRAINT IF EXISTS ck_erp_collection_allocations_amount;
        DROP TABLE IF EXISTS finance.erp_collection_allocations;
    END IF;

    -- M2 客户预收台账
    IF to_regclass('finance.erp_customer_prepayments') IS NOT NULL THEN
        DROP POLICY IF EXISTS rls_tenant_isolation ON finance.erp_customer_prepayments;
        DROP INDEX IF EXISTS finance.idx_erp_customer_prepayments_tenant_customer;
        DROP INDEX IF EXISTS finance.idx_erp_customer_prepayments_tenant_status;
        ALTER TABLE finance.erp_customer_prepayments
            DROP CONSTRAINT IF EXISTS ck_erp_customer_prepayments_amount_range;
        ALTER TABLE finance.erp_customer_prepayments
            DROP CONSTRAINT IF EXISTS ck_erp_customer_prepayments_status;
        DROP TABLE IF EXISTS finance.erp_customer_prepayments;
    END IF;

    -- M3/M4 收款表累计列与约束（status 回退三态 pending/confirmed/written_off）
    IF to_regclass('finance.erp_collection_records') IS NOT NULL THEN
        ALTER TABLE finance.erp_collection_records
            DROP CONSTRAINT IF EXISTS ck_erp_collection_records_applied_amount_range;
        ALTER TABLE finance.erp_collection_records
            DROP CONSTRAINT IF EXISTS ck_erp_collection_records_status_sc;
        ALTER TABLE finance.erp_collection_records
            ADD CONSTRAINT ck_erp_collection_records_status_sc
            CHECK (status IS NULL OR status IN ('pending', 'confirmed', 'written_off'));
        ALTER TABLE finance.erp_collection_records DROP COLUMN IF EXISTS remaining_amount;
        ALTER TABLE finance.erp_collection_records DROP COLUMN IF EXISTS applied_amount;
    END IF;
END $$;
