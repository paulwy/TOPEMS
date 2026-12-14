-- ============================================================
-- 回滚：20261210170000_core_workflow_instances_status_notnull.sql
--
-- 回滚对象：
--   1. public.core_workflow_instances.status 的 NOT NULL 约束（DROP NOT NULL）
--
-- 口径：
--   1. 只撤约束，不回滚数据：回填写入的 'pending' 是合法业务状态（与列默认值一致），
--      改回 NULL 反而会重新引入 COALESCE 兜底，故不回退。
--   2. 列默认值 'pending' 保留：本迁移的 SET DEFAULT 是幂等补写，回滚撤销它会让
--      克隆库与生产分叉，故不动。
--   3. IF EXISTS 由 DO 块的内联判断承担（ALTER TABLE ... DROP NOT NULL 本身可重复执行）。
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '60s';

DO $wnn_rb$
BEGIN
    IF to_regclass('public.core_workflow_instances') IS NULL THEN
        RAISE NOTICE 'public.core_workflow_instances 不存在，跳过';
        RETURN;
    END IF;
    ALTER TABLE public.core_workflow_instances
        ALTER COLUMN status DROP NOT NULL;
    RAISE NOTICE 'public.core_workflow_instances.status: NOT NULL 已撤销';
END
$wnn_rb$;
