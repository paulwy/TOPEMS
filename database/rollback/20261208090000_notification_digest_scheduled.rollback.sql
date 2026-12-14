-- ============================================================
-- 回滚：20261208090000_notification_digest_scheduled.sql
--
-- 回滚对象（按依赖逆序）：
--   public.core_notification_digest_history
--   public.core_notification_digests
--   public.core_notification_scheduled
--
-- 口径：
--   1. 全部 IF EXISTS，重复执行 no-op；不使用 CASCADE。
--   2. 数据影响：摘要任务、摘要历史、定时发送记录一并丢失，
--      回滚前须按 destructive-backup 口径对三表 pg_dump 存档。
--   3. RLS 策略随表删除。
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

DROP TABLE IF EXISTS public.core_notification_digest_history;
DROP TABLE IF EXISTS public.core_notification_digests;
DROP TABLE IF EXISTS public.core_notification_scheduled;
