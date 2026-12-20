-- 回滚 20261219043118_notification_archive_config.sql
--
-- 顺序与正向迁移相反：先撤配置表（含策略/索引，DROP TABLE 级联），再撤归档时间列。
-- 归档时间列只在本迁移新增，回滚即删列；已写入的 archived_at 数据随之丢失（可接受：
-- 归档语义仍由 is_archived 承载）。

DROP TABLE IF EXISTS communication.notification_archive_config;

DROP INDEX IF EXISTS public.idx_core_notifications_user_archived_at;

ALTER TABLE public.core_notifications
    DROP COLUMN IF EXISTS archived_at;
