-- ============================================================
-- 回滚：20261208150000_flow_form_instances.sql
--
-- 回滚对象（按依赖逆序）：
--   public.core_form_instance_history
--   public.core_form_instances
--
-- 口径：
--   1. 先删历史表，再删实例表；全部 IF EXISTS，重复执行 no-op。
--   2. 数据影响：表单实例与其变更历史全部丢失（业务数据，代价最高），
--      回滚前必须 pg_dump 两表存档，并确认无下游报表/审批依赖。
--   3. RLS 由 20261209230001_core_forms_rls 施加，理由同
--      20261208140000 的 rollback：先回滚 RLS 迁移或确认其未应用。
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

DROP TABLE IF EXISTS public.core_form_instance_history;
DROP TABLE IF EXISTS public.core_form_instances;
