-- 回滚：撤销类 6 状态约束 partial 收口（20261206020000），CHECK 退回七态
-- （只回滚约束允许集合；不删除业务数据。回滚后写 partial 会再次触发 23514，属预期）

DO $$
BEGIN
    IF to_regclass('finance.finance_u8_import_records') IS NULL THEN
        RETURN;
    END IF;

    ALTER TABLE finance.finance_u8_import_records
        DROP CONSTRAINT IF EXISTS ck_finance_u8_import_records_status_standard;
    ALTER TABLE finance.finance_u8_import_records
        ADD CONSTRAINT ck_finance_u8_import_records_status_standard
        CHECK (status IS NULL OR status IN (
            'active', 'inactive', 'archived',
            'processing', 'completed', 'failed', 'rolled_back'
        ));
END $$;
