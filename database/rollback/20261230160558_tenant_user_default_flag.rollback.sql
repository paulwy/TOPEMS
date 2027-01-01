-- 回滚：20261230160558_tenant_user_default_flag
-- 删掉 core_tenant_users.is_default 与配套唯一索引，登录落点回到「最早的 active 成员行」。
--
-- 说明：
--   · 回滚不恢复任何业务数据 —— is_default 只是落点偏好，删列后 pick_membership_tenant
--     会按 created_at 重新排序，行为等价于本次迁移之前；
--   · 索引先删再删列（列删除会连带索引，但显式删除能保证单步幂等）；
--   · 若已有代码依赖该列（本 PR 的 login/switch 改动），必须先回滚应用再执行本脚本。

DROP INDEX IF EXISTS public.uq_core_tenant_users_default;

DO $$
BEGIN
    IF to_regclass('public.core_tenant_users') IS NULL THEN
        RAISE NOTICE 'skipped: public.core_tenant_users 不存在';
        RETURN;
    END IF;

    IF EXISTS (
        SELECT 1
          FROM pg_attribute
         WHERE attrelid = 'public.core_tenant_users'::regclass
           AND attname = 'is_default'
           AND NOT attisdropped
    ) THEN
        ALTER TABLE public.core_tenant_users DROP COLUMN is_default;
    END IF;
END $$;
