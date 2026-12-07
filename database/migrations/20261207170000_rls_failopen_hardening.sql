-- RLS 策略 fail-open 收敛（C 组收口 · RLS-FAILCLOSED）
-- 背景：5 张表策略把「租户上下文为空/空串/零值」当作全量放行，任何未设 app.tenant_id
--       的连接（含误配置的 BFF / 后台脚本）都能读到全表。按 2026-11-27 定案改成 fail-closed：
--       无租户上下文即拒绝，只有系统通道（app.rls_system=on）或本租户可见。
-- 范围：
--   public.core_flow_task_attachments / _comments / _events
--     —— 来自 20261206093000_flow_task_contract_tables.sql 的 fail-open 模板
--   erp.repair_steps / erp.repair_workflows
--     —— 旧库手工遗留，仓库无迁移；生产不存在（本地存在，需幂等跳过保护）
-- 现状：五表均 0 行（本地），生产 flow 三表存在且 0 行，收敛无数据损失。
-- 幂等：DROP POLICY IF EXISTS + CREATE POLICY，可重复执行。
-- 已应用迁移不得改字节（20261206093000 不动），故以新迁移覆盖策略。

SET LOCAL app.rls_system = 'on';

-- 1) public flow 三表
DO $$
DECLARE
  t text;
  pred text :=
    '(current_setting(''app.rls_system'', true) = ''on'')'
    ' OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting(''app.tenant_id'', true), ''''))::uuid)';
BEGIN
  FOREACH t IN ARRAY ARRAY[
    'core_flow_task_comments',
    'core_flow_task_attachments',
    'core_flow_task_events'
  ] LOOP
    IF to_regclass('public.' || t) IS NULL THEN
      RAISE NOTICE 'skip missing table public.%', t;
      CONTINUE;
    END IF;
    EXECUTE format('ALTER TABLE public.%I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE public.%I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format('DROP POLICY IF EXISTS rls_tenant_isolation ON public.%I', t);
    EXECUTE format(
      'CREATE POLICY rls_tenant_isolation ON public.%I FOR ALL USING (%s) WITH CHECK (%s)',
      t, pred, pred);
  END LOOP;
END $$;

-- 2) erp 遗留两表（生产不存在，本地存在；缺表跳过，不阻断）
DO $$
DECLARE
  t text;
  pred text :=
    '(current_setting(''app.rls_system'', true) = ''on'')'
    ' OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting(''app.tenant_id'', true), ''''))::uuid)';
BEGIN
  IF to_regnamespace('erp') IS NULL THEN
    RAISE NOTICE 'skip missing schema erp';
    RETURN;
  END IF;
  FOREACH t IN ARRAY ARRAY['repair_steps', 'repair_workflows'] LOOP
    IF to_regclass('erp.' || t) IS NULL THEN
      RAISE NOTICE 'skip missing table erp.%', t;
      CONTINUE;
    END IF;
    EXECUTE format('ALTER TABLE erp.%I ENABLE ROW LEVEL SECURITY', t);
    EXECUTE format('ALTER TABLE erp.%I FORCE ROW LEVEL SECURITY', t);
    EXECUTE format('DROP POLICY IF EXISTS rls_tenant_isolation ON erp.%I', t);
    EXECUTE format('DROP POLICY IF EXISTS tenant_isolation_%s ON erp.%I', t, t);
    EXECUTE format(
      'CREATE POLICY rls_tenant_isolation ON erp.%I FOR ALL USING (%s) WITH CHECK (%s)',
      t, pred, pred);
  END LOOP;
END $$;
