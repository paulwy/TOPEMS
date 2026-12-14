-- ============================================================================
-- 20261210170000 — core_workflow_instances.status 回填 + NOT NULL
-- ============================================================================
-- 背景：public.core_workflow_instances.status 一直是 nullable，列默认值是 'pending'，
-- 但历史写入路径（含早期直接 INSERT 的脚本、以及 update 透传）存在把 status 写成
-- NULL 的口子；应用侧长期靠 COALESCE(status,'pending') 兜底读，属于「约束缺失靠代码补」。
-- 本次把约束收回数据库：
--   步骤 1 回填：把现存 NULL 行写成 'pending'（与列默认值、前端待办口径一致）
--   步骤 2 约束：SET DEFAULT 'pending'（幂等，兼容曾丢默认的克隆库）+ SET NOT NULL
--
-- 为什么先回填再约束：SET NOT NULL 是全表校验，存量 NULL 会让它直接失败；
-- 回填必须幂等（WHERE status IS NULL），重复执行 0 行。
--
-- RLS：本表 FORCE ROW LEVEL SECURITY + tenant 隔离策略，topems_owner 不带
-- app.rls_system 时 UPDATE 命中 0 行且不报错（静默失效）。故显式开系统通道，
-- 与 20261210160000 同一手法；set_config(..., true) 为事务内局部设置。
--
-- 生产现状（2026-12-10 只读复核）：topems_prod 该表 0 行、0 个 NULL；回填为 no-op，
-- 真正的收益是把「未来写 NULL 就报错」的约束落到库上。
-- 回滚见 database/rollback/20261210170000_core_workflow_instances_status_notnull.rollback.sql
-- （只 DROP NOT NULL，不回滚数据：'pending' 是合法状态，回填值保留）。
-- ============================================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

SELECT set_config('app.rls_system', 'on', true);

DO $wnn_guard$
BEGIN
    IF to_regclass('public.core_workflow_instances') IS NULL THEN
        RAISE EXCEPTION 'public.core_workflow_instances 不存在，迁移前置条件不满足';
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM information_schema.columns
         WHERE table_schema = 'public'
           AND table_name = 'core_workflow_instances'
           AND column_name = 'status'
    ) THEN
        RAISE EXCEPTION 'public.core_workflow_instances.status 列不存在';
    END IF;
END
$wnn_guard$;

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 把 status 的存量 NULL 回填为列默认值 pending，为 SET NOT NULL 清障（只改 NULL 行）
-- destructive-owner: xingzhai
-- destructive-ticket: CHG-2026-1210-STATUS-NOTNULL
-- destructive-expires: 2027-03-31
-- destructive-max-rows: 10000
-- destructive-backup: 窗口前 pg_dump -t public.core_workflow_instances 存档；回滚按 note 清单把回填行改回 NULL
-- destructive-note: 回填只命中 status IS NULL 的行；生产实测 0 行，上限 10000 用于兜住异常积压
UPDATE public.core_workflow_instances
   SET status = 'pending'
 WHERE status IS NULL;

ALTER TABLE public.core_workflow_instances
    ALTER COLUMN status SET DEFAULT 'pending';

ALTER TABLE public.core_workflow_instances
    ALTER COLUMN status SET NOT NULL;
