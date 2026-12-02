-- 归档 lims.audit_logs 空壳表
--
-- 现状（2026-11-30）：lims.audit_logs 只有 3 列（id / deleted_at / organization_id），0 行，
-- 无 RLS 策略；LIMSS 服务实际读写的是 lims.qa_lims_audit_logs（有 RLS 策略），
-- 请求审计的权威表是 public.audit_logs（14291 真实租户 + 1992 平台哨兵）。
--
-- 风险：lims 服务的 search_path 是 "lims, public, shared"。任何「不带 schema 前缀」的
-- audit_logs 查询会落在 lims.audit_logs 这张空壳上，读到 0 行而不是权威表数据。
--
-- 处置：改名归档（不 DROP，保留一周观察窗），让无前缀查询自然落到 public.audit_logs。

DO $$
BEGIN
  IF to_regclass('lims.audit_logs') IS NULL THEN
    RAISE NOTICE 'skip: lims.audit_logs 不存在';
    RETURN;
  END IF;

  IF (SELECT count(*) FROM lims.audit_logs) > 0 THEN
    RAISE EXCEPTION 'lims.audit_logs 非空，禁止自动归档';
  END IF;

  ALTER TABLE lims.audit_logs RENAME TO _deprecated_audit_logs_20261130;
END
$$;

-- 回退：
--   ALTER TABLE lims._deprecated_audit_logs_20261130 RENAME TO audit_logs;
