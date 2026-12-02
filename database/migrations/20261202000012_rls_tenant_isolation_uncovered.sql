-- RLS 补漏：13 张「有 tenant_id 列却无任何策略」的业务表
--
-- 背景（2026-11-30，遗留清单 §8 / docs/database/rls-coverage-2026-11-30.md）
--   topems_app 不是表 owner、不是 superuser、不走 BYPASSRLS，而这 13 张表对它有
--   完整 DML 权限却没有策略 —— 等于租户过滤在这一层完全不存在。
--   其中 crm.crm_master_data_refs 已有 8 行业务数据，其余 12 张为空表。
--
--   这 13 张都出现在 20260908000018_rls_force 的 FORCE 名单里，但该迁移只 FORCE
--   不建策略，加策略的迁移漏了它们 —— 属漏建，不是设计如此。
--   另有 8 张是跨 schema 同名空壳（代码实际访问 ticket./public./qms. 版），
--   这里一并上锁：空表加策略零成本，且避免将来有路径误命中时裸奔。
--
-- 策略表达式与全库 775 张表的标准模板完全一致（app.rls_system 系统通道 + 租户匹配）。
-- 幂等：可重复执行。

DO $$
DECLARE
  sch text;
  tbl text;
  targets text[][] := ARRAY[
    ['crm',   'crm_master_data_refs'],
    ['scm',   'scm_master_data_refs'],
    ['finance','core_finance_approval_workflows'],
    ['finance','settlement_center_dashboards'],
    ['lims',  'qa_lab_inspection_reports'],
    ['lims',  'qa_lab_reagent_alerts'],
    ['lims',  'qa_lab_reagent_history'],
    ['lims',  'qa_lab_sample_lifecycle'],
    ['public','core_tickets'],
    ['public','core_ticket_comments'],
    ['public','core_ticket_activities'],
    ['public','qa_qms_sync_records'],
    ['iam',   'core_roles']
  ];
  i int;
BEGIN
  FOR i IN 1 .. array_length(targets, 1) LOOP
    sch := targets[i][1];
    tbl := targets[i][2];

    IF to_regclass(format('%I.%I', sch, tbl)) IS NULL THEN
      RAISE NOTICE 'skip missing %.%', sch, tbl;
      CONTINUE;
    END IF;

    EXECUTE format('ALTER TABLE %I.%I ENABLE ROW LEVEL SECURITY', sch, tbl);
    EXECUTE format('ALTER TABLE %I.%I FORCE ROW LEVEL SECURITY', sch, tbl);
    EXECUTE format('DROP POLICY IF EXISTS rls_tenant_isolation ON %I.%I', sch, tbl);
    EXECUTE format($f$
      CREATE POLICY rls_tenant_isolation ON %I.%I
        FOR ALL TO PUBLIC
        USING (
          COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
          OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
        )
        WITH CHECK (
          COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
          OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
        )
    $f$, sch, tbl);
  END LOOP;
END
$$;

-- 回退：
--   ALTER TABLE <schema>.<table> NO FORCE ROW LEVEL SECURITY;
--   DROP POLICY IF EXISTS rls_tenant_isolation ON <schema>.<table>;
--   ALTER TABLE <schema>.<table> DISABLE ROW LEVEL SECURITY;
