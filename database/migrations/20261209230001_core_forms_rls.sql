-- public.core_form_definitions / public.core_form_instances 租户隔离（RLS coverage 检出 2 张裸奔表）
--
-- 背景：audit-rls-coverage.py --gate 报「新增 2 张有租户列却无策略的表」：
--   + public.core_form_definitions
--   + public.core_form_instances
-- 两表都有 tenant_id 列（可空），但 relrowsecurity / relforcerowsecurity 均为 f。
--
-- 形态对齐 W7 严格模板（同 20261208170000_mf_registry_reports.sql）：
--   ENABLE + FORCE（owner 也不能绕过）+ 单策略 rls_tenant_isolation，
--   谓词允许 app.rls_system='on' 的系统通道，其余按 app.tenant_id 精确匹配。
-- 不写 `OR tenant_id IS NULL` —— 那等于对全租户开放；租户为空的行由写侧约束保证不产生。
--
-- 幂等：DROP POLICY IF EXISTS + CREATE POLICY，迁移版本表防重跑。

ALTER TABLE public.core_form_definitions ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.core_form_definitions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON public.core_form_definitions;
CREATE POLICY rls_tenant_isolation ON public.core_form_definitions
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );

ALTER TABLE public.core_form_instances ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.core_form_instances FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON public.core_form_instances;
CREATE POLICY rls_tenant_isolation ON public.core_form_instances
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );
