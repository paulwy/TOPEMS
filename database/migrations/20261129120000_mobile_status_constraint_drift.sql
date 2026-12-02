-- mobile 状态约束漂移修复：把「旧 dump 升级库」上遗留的 active/inactive/archived 状态约束
-- 对齐到仓库现行语义（应用侧写入/读取的口径）。
--
-- 背景（2026-11-29 实测）：`20261121110000_mobile_schema_canonical.sql` 用
-- `CREATE TABLE IF NOT EXISTS` 建 mobile.push_notifications / mobile.mobile_tasks，
-- 因此在「先有旧表、后跑 canonical 迁移」的库上：
--   - mobile.push_notifications 仍保留旧约束 ck_push_notifications_status_standard
--     （只允许 active/inactive/archived），而 svc/mobile 写入 status='sent'、默认 'pending'
--     → POST /api/mobile/push/notifications 与 /broadcast 稳定 500（check violation）；
--   - mobile.mobile_tasks 的 ck_mobile_tasks_status_standard 仍是旧版（active/inactive/archived），
--     canonical 的 `IF NOT EXISTS` 判断同名约束已存在而跳过重建 → POST /api/mobile/task 500。
--
-- 本迁移做两件事，全部幂等、可重复执行：
--   1) 把遗留状态值归一到现行语义：active → pending，inactive/archived → cancelled；
--   2) 删旧约束（同名约束可能被历史 DDL 叠了多份，逐份删干净）、按 canonical 口径重建
--      （push: pending/sent/failed/cancelled；mobile_tasks: pending/in_progress/completed/cancelled/on_hold）。
-- 表不存在时整段跳过，不报错。

DO $$
BEGIN
    IF to_regclass('mobile.push_notifications') IS NOT NULL THEN
        UPDATE mobile.push_notifications
           SET status = 'pending'
         WHERE status = 'active';
        UPDATE mobile.push_notifications
           SET status = 'cancelled'
         WHERE status IN ('inactive', 'archived');

        WHILE EXISTS (
            SELECT 1 FROM pg_constraint
             WHERE conrelid = 'mobile.push_notifications'::regclass
               AND conname = 'ck_push_notifications_status_standard'
        ) LOOP
            ALTER TABLE mobile.push_notifications
                DROP CONSTRAINT "ck_push_notifications_status_standard";
        END LOOP;

        ALTER TABLE mobile.push_notifications
            ADD CONSTRAINT "ck_push_notifications_status_standard"
            CHECK (
                (status IS NULL)
                OR ((status)::text = ANY ((ARRAY[
                    'pending'::character varying,
                    'sent'::character varying,
                    'failed'::character varying,
                    'cancelled'::character varying
                ])::text[]))
            );
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('mobile.mobile_tasks') IS NOT NULL THEN
        UPDATE mobile.mobile_tasks
           SET status = 'pending'
         WHERE status = 'active';
        UPDATE mobile.mobile_tasks
           SET status = 'cancelled'
         WHERE status IN ('inactive', 'archived');

        WHILE EXISTS (
            SELECT 1 FROM pg_constraint
             WHERE conrelid = 'mobile.mobile_tasks'::regclass
               AND conname = 'ck_mobile_tasks_status_standard'
        ) LOOP
            ALTER TABLE mobile.mobile_tasks
                DROP CONSTRAINT "ck_mobile_tasks_status_standard";
        END LOOP;

        ALTER TABLE mobile.mobile_tasks
            ADD CONSTRAINT "ck_mobile_tasks_status_standard"
            CHECK (
                (status IS NULL)
                OR ((status)::text = ANY ((ARRAY[
                    'pending'::character varying,
                    'in_progress'::character varying,
                    'completed'::character varying,
                    'cancelled'::character varying,
                    'on_hold'::character varying
                ])::text[]))
            );
    END IF;
END $$;
