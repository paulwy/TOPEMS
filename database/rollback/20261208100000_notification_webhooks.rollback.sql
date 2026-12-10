-- ============================================================
-- 回滚：20261208100000_notification_webhooks.sql
--
-- 回滚对象（按依赖逆序）：
--   public.core_notification_webhook_deliveries
--   public.core_notification_webhook_events
--   public.core_notification_webhooks
--
-- 口径：
--   1. 全部 IF EXISTS，重复执行 no-op；不使用 CASCADE。
--   2. 数据影响：webhook 配置、事件与投递记录一并丢失，回滚前须 pg_dump 存档。
--   3. RLS 策略随表删除。
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

DROP TABLE IF EXISTS public.core_notification_webhook_deliveries;
DROP TABLE IF EXISTS public.core_notification_webhook_events;
DROP TABLE IF EXISTS public.core_notification_webhooks;
