-- 通知中心 6 张表补 FORCE ROW LEVEL SECURITY（前向收敛）
--
-- 背景：20261208080000 / 08090000 / 08100000 / 08110000 / 08130000 的
--   FORCE ROW LEVEL SECURITY 语句是在生产按原始字节应用**之后**才加进文件的
--   （见 scripts/ci/migration-checksum-drift-allow.json 的 I3 登记 #903）。
--   登记只让门禁不红，并不会让加固在生产生效：生产只读核验（2026-12-09）
--   这几张表 relrowsecurity=t、relforcerowsecurity=f，表 owner 是 xingzhai。
--   因此单开一条前向迁移，真正把 FORCE 打上，不再改写已应用迁移的字节。
--
-- 口径：
--   1) 只对「RLS 已开启（relrowsecurity=t）」且「尚未 FORCE」的表执行 FORCE；
--      RLS 未开启的表不在这里 ENABLE —— 它们没有策略，贸然开启会直接拒绝访问，
--      属于独立的安全设计（另案）。
--   2) 表不存在则 RAISE NOTICE 跳过，幂等可重放。
--   3) 不含 BEGIN/COMMIT，由 apply-forward 的 --single-transaction 包事务。
--
-- 覆盖：core_notification_groups / topics / digests / scheduled /
--       webhooks / providers（迁移里还提到 bulk_tasks，生产不存在，跳过即可）。

DO $$
DECLARE
    t_force text;
    n_force int := 0;
    n_skip  int := 0;
BEGIN
    FOREACH t_force IN ARRAY ARRAY[
        'core_notification_groups',
        'core_notification_topics',
        'core_notification_digests',
        'core_notification_scheduled',
        'core_notification_webhooks',
        'core_notification_providers',
        'core_notification_bulk_tasks'
    ]
    LOOP
        IF to_regclass('public.' || t_force) IS NULL THEN
            RAISE NOTICE 'skip FORCE RLS %: 表不存在（或不在 public）', t_force;
            n_skip := n_skip + 1;
            CONTINUE;
        END IF;

        IF NOT EXISTS (
            SELECT 1
            FROM pg_class c
            JOIN pg_namespace n ON n.oid = c.relnamespace
            WHERE n.nspname = 'public'
              AND c.relname = t_force
              AND c.relrowsecurity
        ) THEN
            RAISE WARNING 'skip FORCE RLS %: RLS 未开启（需先补策略再 ENABLE，另案处理）', t_force;
            n_skip := n_skip + 1;
            CONTINUE;
        END IF;

        IF NOT EXISTS (
            SELECT 1
            FROM pg_class c
            JOIN pg_namespace n ON n.oid = c.relnamespace
            WHERE n.nspname = 'public'
              AND c.relname = t_force
              AND c.relforcerowsecurity
        ) THEN
            EXECUTE format('ALTER TABLE public.%I FORCE ROW LEVEL SECURITY', t_force);
            RAISE NOTICE 'FORCE RLS applied: public.%', t_force;
            n_force := n_force + 1;
        ELSE
            RAISE NOTICE '已是 FORCE RLS，跳过: public.%', t_force;
            n_skip := n_skip + 1;
        END IF;
    END LOOP;

    RAISE NOTICE '通知中心 FORCE RLS 收敛完成：新建 % 张，跳过 % 张', n_force, n_skip;
END $$;
