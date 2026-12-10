-- ============================================================
-- 回滚：20261208130000_notification_bulk_tasks.sql
--
-- 回滚对象：
--   public.core_notification_bulk_tasks
--
-- 口径：
--   1. IF EXISTS，重复执行 no-op；不使用 CASCADE。
--   2. 数据影响：批量发送任务及其进度一并丢失，回滚前须 pg_dump 存档。
--   3. RLS 策略随表删除。
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

DROP TABLE IF EXISTS public.core_notification_bulk_tasks;
