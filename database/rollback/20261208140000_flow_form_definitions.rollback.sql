-- ============================================================
-- 回滚：20261208140000_flow_form_definitions.sql
--
-- 回滚对象（按依赖逆序）：
--   public.core_form_definition_versions
--   public.core_form_definitions
--
-- 口径：
--   1. 先删版本表，再删定义表；全部 IF EXISTS，重复执行 no-op。
--   2. 数据影响：表单定义与其版本快照全部丢失，回滚前须 pg_dump 存档。
--   3. 本迁移不建 RLS 策略（RLS 由 20261209230001_core_forms_rls 施加）；
--      若该迁移已应用，回滚顺序必须先回滚 20261209230001，否则 FORCE RLS
--      下 DROP 前的存在性检查仍可执行，但策略对象会随表一并删除、留下空壳登记。
--      因此本文件仅在其后续 RLS 迁移已回滚或从未应用时使用。
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

DROP TABLE IF EXISTS public.core_form_definition_versions;
DROP TABLE IF EXISTS public.core_form_definitions;
