-- 回滚：20261230142139_iam_role_name_per_tenant
-- 把角色名唯一键还原为全局 UNIQUE (name)。
--
-- 顺序说明：先建索引/约束再删旧索引 —— 单条 ALTER 内完成，失败时整体不生效。
-- 注意：回滚前必须确认「跨租户不存在同名且都未软删的角色」，否则唯一约束建不起来。
--   排查 SQL：
--     SELECT name, count(*) FROM public.core_roles
--      WHERE deleted_at IS NULL GROUP BY name HAVING count(*) > 1;
--   有结果时先人工合并/软删到每名只剩一条，再执行本回滚。

DO $$
BEGIN
    IF to_regclass('public.core_roles') IS NULL THEN
        RAISE NOTICE 'skipped: public.core_roles 不存在';
        RETURN;
    END IF;

    -- 1. 还原全局唯一约束（先判存在，幂等）
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conrelid = 'public.core_roles'::regclass
           AND conname = 'core_roles_name_key'
    ) THEN
        ALTER TABLE public.core_roles
            ADD CONSTRAINT core_roles_name_key UNIQUE (name);
    END IF;

    -- 2. 拆掉按作用域的唯一索引
    DROP INDEX IF EXISTS public.uq_core_roles_name_scope;
END $$;
