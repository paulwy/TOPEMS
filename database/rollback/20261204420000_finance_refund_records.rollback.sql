-- 回滚：撤销 F-R2 退款单据台账 erp_refund_records（20261204230000）
-- （只回滚表 / 约束 / 索引 / 策略；已登记退款单与预收余额属业务数据，不还原）

DO $$
BEGIN
    IF to_regclass('finance.erp_refund_records') IS NOT NULL THEN
        DROP POLICY IF EXISTS rls_tenant_isolation ON finance.erp_refund_records;
        DROP INDEX IF EXISTS finance.idx_erp_refund_records_tenant_status;
        DROP INDEX IF EXISTS finance.idx_erp_refund_records_tenant_source;
        DROP INDEX IF EXISTS finance.idx_erp_refund_records_tenant_customer;
        ALTER TABLE finance.erp_refund_records
            DROP CONSTRAINT IF EXISTS ck_erp_refund_records_amount;
        ALTER TABLE finance.erp_refund_records
            DROP CONSTRAINT IF EXISTS ck_erp_refund_records_source_type;
        ALTER TABLE finance.erp_refund_records
            DROP CONSTRAINT IF EXISTS ck_erp_refund_records_status;
        DROP TABLE IF EXISTS finance.erp_refund_records;
    END IF;
END $$;
