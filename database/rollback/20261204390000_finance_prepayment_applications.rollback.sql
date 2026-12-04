-- 回滚：撤销 F-P2 预收冲抵明细表 erp_prepayment_applications（20261204390000）
-- （只回滚表 / 约束 / 索引 / 策略；已冲抵明细与预收余额属业务数据，不还原）

DO $$
BEGIN
    IF to_regclass('finance.erp_prepayment_applications') IS NOT NULL THEN
        DROP POLICY IF EXISTS rls_tenant_isolation ON finance.erp_prepayment_applications;
        DROP INDEX IF EXISTS finance.idx_erp_prepayment_applications_tenant_prepayment;
        DROP INDEX IF EXISTS finance.idx_erp_prepayment_applications_tenant_receivable;
        ALTER TABLE finance.erp_prepayment_applications
            DROP CONSTRAINT IF EXISTS ck_erp_prepayment_applications_amount;
        DROP TABLE IF EXISTS finance.erp_prepayment_applications;
    END IF;
END $$;
