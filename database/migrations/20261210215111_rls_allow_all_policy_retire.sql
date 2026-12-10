-- 退役 27 张业务表上的 allow_all 策略，统一到 rls_tenant_isolation（2026-12-10）
--
-- 背景：rls-coverage 门禁报"34 张表的 allow_all 策略未登记"。逐张核查后发现两类：
--   A) 有 tenant_id 列、且大多已叠加了 rls_tenant_isolation —— 但 allow_all（qual = true）
--      与租户策略是 OR 关系，只要 allow_all 在，租户隔离就完全失效。这不是"漏登记"，
--      是隔离被旁路。本迁移处理这 27 张。
--   B) 无 tenant_id 列（会议室、车辆、门户公告等跨租户公共数据），技术上做不了行级隔离，
--      走 rls-global-tables-allow.json 登记（不在本迁移）。
--
-- 为什么现在做：27 张表全部 0 行（pg_stat_user_tables.n_live_tup 实测），改策略不涉及
--   任何历史数据回填；越晚做，等业务灌了数据再改就要停服迁移。
--
-- 关于 mes 的 8 张表：它们现有的 rls_tenant_isolation 用的是旧 GUC
--   app.current_tenant_id，表达式首条就是"GUC 为 NULL 即放行"（fail-open）。代码侧早已
--   统一到 app.tenant_id（313 处引用，app.current_tenant_id 只剩 3 处注释/测试说明），
--   所以旧策略对应用连接来说恒等于放行。这里一并重建成标准表达式，否则删了 allow_all
--   也只是从"显式放行"变成"隐式放行"。
--
-- 执行口径：删掉该表所有 qual = true 的策略 → ENABLE + FORCE RLS → 重建唯一的
--   rls_tenant_isolation（系统通道放行 / 否则按 app.tenant_id 过滤），与全库其它 944 张表一致。
--
-- 幂等：策略名按 pg_policies 实查生成，DROP POLICY IF EXISTS 兜底，可重复执行。
--
-- 回滚：逐表按各自原策略名重建 allow_all（见 20261210 快照
--   scripts/ci/rls-allow-all-20261210.json，含原策略名与表）。

DO $$
DECLARE
    t record;
    s record;
BEGIN
    FOR t IN
        SELECT * FROM (VALUES
            ('core',    'core_plugins'),
            ('crm',     'audit_logs'),
            ('ehs',     'health_records'),
            ('ehs',     'qa_ehs_employees'),
            ('ehs',     'safety_checks'),
            ('ehs',     'safety_hazards'),
            ('ehs',     'training_programs'),
            ('ehs',     'training_records'),
            ('erp',     'audit_logs'),
            ('erp',     'customers'),
            ('erp',     'financial_vouchers'),
            ('erp',     'fixed_assets'),
            ('erp',     'leave_requests'),
            ('erp',     'payables'),
            ('erp',     'receivables'),
            ('erp',     'suppliers'),
            ('finance', 'opening_balances'),
            ('hrm',     'audit_logs'),
            ('mes',     'capacities'),
            ('mes',     'demand_forecasts'),
            ('mes',     'process_flow_steps'),
            ('mes',     'process_flows'),
            ('mes',     'production_plans'),
            ('mes',     'quality_inspections'),
            ('mes',     'quality_patrol_items'),
            ('mes',     'quality_patrols'),
            ('portal',  'portal_todos')
        ) AS v(sch, tbl)
    LOOP
        FOR s IN
            SELECT policyname FROM pg_policies
             WHERE schemaname = t.sch AND tablename = t.tbl
               AND qual IN ('true', '(true)')
        LOOP
            EXECUTE format('DROP POLICY %I ON %I.%I', s.policyname, t.sch, t.tbl);
        END LOOP;

        EXECUTE format('ALTER TABLE %I.%I ENABLE ROW LEVEL SECURITY', t.sch, t.tbl);
        EXECUTE format('ALTER TABLE %I.%I FORCE ROW LEVEL SECURITY', t.sch, t.tbl);
        EXECUTE format('DROP POLICY IF EXISTS rls_tenant_isolation ON %I.%I', t.sch, t.tbl);
        EXECUTE format(
            $f$CREATE POLICY rls_tenant_isolation ON %I.%I
                   FOR ALL
                   USING (
                       COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                       OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
                   )
                   WITH CHECK (
                       COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                       OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
                   )$f$,
            t.sch, t.tbl);
    END LOOP;
END $$;