-- ============================================================
-- 回滚：20261208110000_notification_providers.sql
--
-- 回滚对象：
--   public.core_notification_providers
--
-- 口径：
--   1. IF EXISTS，重复执行 no-op；不使用 CASCADE。
--   2. 数据影响：各租户通知渠道配置（含密钥字段）一并丢失，
--      回滚前须 pg_dump 存档，并确认应用侧已停止读取该表。
--   3. RLS 策略随表删除。
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

DROP TABLE IF EXISTS public.core_notification_providers;
