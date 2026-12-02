-- ============================================================================
-- 回滚：20261202000072_core_dict_types_tenant_scoped_unique.sql
--
-- 恢复 `core_dict_types.code` 全局唯一。⚠️ 若已有多个租户定义了相同 code，
-- 本回滚会因唯一键冲突失败——需先人工确认并清理重复 code 后再执行。
-- ============================================================================

BEGIN;

DROP INDEX IF EXISTS public.ux_core_dict_types_tenant_code;

DO $$
BEGIN
    IF EXISTS (
        SELECT 1
          FROM pg_constraint con
          JOIN pg_class rel     ON rel.oid = con.conrelid
          JOIN pg_namespace nsp ON nsp.oid = rel.relnamespace
         WHERE nsp.nspname = 'public'
           AND rel.relname = 'core_dict_types'
           AND con.contype = 'u'
           AND con.conname = 'core_dict_types_code_key'
    ) THEN
        RAISE NOTICE '全局唯一约束已存在，跳过';
    ELSE
        ALTER TABLE public.core_dict_types
            ADD CONSTRAINT core_dict_types_code_key UNIQUE (code);
        RAISE NOTICE '已恢复 core_dict_types.code 全局唯一约束';
    END IF;
END $$;

COMMIT;
