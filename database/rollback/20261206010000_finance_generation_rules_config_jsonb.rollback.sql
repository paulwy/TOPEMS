-- 回滚：撤销类 4 配置列 jsonb 归一（20261206010000），mapping_config / source_filter 退回 text
-- （只回滚列类型；不还原业务数据。jsonb → text USING col::text 保留 JSON 文本表示）

DO $$
BEGIN
    IF to_regclass('finance.finance_voucher_generation_rules') IS NULL THEN
        RETURN;
    END IF;

    IF EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'finance' AND table_name = 'finance_voucher_generation_rules'
          AND column_name = 'mapping_config' AND data_type = 'jsonb'
    ) THEN
        ALTER TABLE finance.finance_voucher_generation_rules
            ALTER COLUMN mapping_config TYPE text USING mapping_config::text;
    END IF;

    IF EXISTS (
        SELECT 1 FROM information_schema.columns
        WHERE table_schema = 'finance' AND table_name = 'finance_voucher_generation_rules'
          AND column_name = 'source_filter' AND data_type = 'jsonb'
    ) THEN
        ALTER TABLE finance.finance_voucher_generation_rules
            ALTER COLUMN source_filter TYPE text USING source_filter::text;
    END IF;
END $$;
