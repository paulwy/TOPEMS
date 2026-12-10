-- ============================================================
-- 回滚：20261208120000_notification_template_versions.sql
--
-- 回滚对象：
--   1. public.core_notification_template_versions（版本表，整表）
--   2. public.core_notification_templates.variables（本迁移新增列）
--   3. public.core_notification_templates.status   （本迁移新增列）
--
-- 口径：
--   1. 先删版本表（其 REFERENCES core_notification_templates，须先于列操作）。
--   2. 两个 ADD COLUMN IF NOT EXISTS 的逆操作同样是 IF EXISTS，重复执行 no-op。
--   3. 数据影响：模板历史版本全部丢失；status/variables 两列数据丢失。
--      回滚前须 pg_dump -t public.core_notification_templates
--      -t public.core_notification_template_versions 存档。
--   4. 回滚后应用侧 notification_template_extra.rs 的 versions/status/variables
--      三个端点会因缺列报 500，须与代码回退同批次执行。
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

DROP TABLE IF EXISTS public.core_notification_template_versions;

ALTER TABLE IF EXISTS public.core_notification_templates
    DROP COLUMN IF EXISTS variables;

ALTER TABLE IF EXISTS public.core_notification_templates
    DROP COLUMN IF EXISTS status;
