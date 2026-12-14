-- ============================================================
-- 回滚：20261208080000_notification_groups_topics.sql
--
-- 回滚对象（按依赖逆序，先子表后父表）：
--   public.core_notification_topic_subscriptions
--   public.core_notification_group_members
--   public.core_notification_topics
--   public.core_notification_groups
--
-- 口径：
--   1. 四条 DROP 全部 IF EXISTS，重复执行 no-op；不使用 CASCADE，
--      若存在本迁移之外的外部依赖会在此报错停下，避免静默连带删除。
--   2. 数据影响：四表数据一并丢失。本迁移只建表，不写业务数据；
--      回滚前按 destructive-backup 口径对四表做 pg_dump 存档。
--   3. RLS 策略随表删除，无需单独 DROP POLICY。
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

DROP TABLE IF EXISTS public.core_notification_topic_subscriptions;
DROP TABLE IF EXISTS public.core_notification_group_members;
DROP TABLE IF EXISTS public.core_notification_topics;
DROP TABLE IF EXISTS public.core_notification_groups;
