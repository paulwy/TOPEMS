-- 表单定义/实例补 RLS（2026-12-10 项目合规整改 · P0-3）
--
-- 背景：20261208140000_flow_form_definitions.sql 与 20261208150000_flow_form_instances.sql
--       建表时只建了 tenant 索引，未启用 RLS。合规核查实测：全库"带 tenant_id 列、
--       未启用 RLS、且未归入 _deprecated/_archive"的表仅剩这两张。
--       public.core_form_definition_versions / core_form_instance_history 无 tenant_id 列，
--       属"无租户列"类（L3），不在本迁移范围。
--
-- 口径：沿用 public.core_file_attachments / core_reports 的 rls_tenant_isolation 范式
--       （app.rls_system=on 为系统旁路，否则按 app.tenant_id 隔离）。
--
-- 关于 tenant_id IS NULL：两张表允许 NULL（建表注释为"超管/共享定义"）。本迁移**不**加
--       `OR tenant_id IS NULL`，即 NULL 行仅系统会话可见——与同类表保持一致，避免跨租户可见。
--       若后续确认"共享定义必须对租户可见"，另开前向迁移显式放开，不在本迁移内预设。
--
-- 影响面：迁移执行时两表行数均为 0，启用 FORCE RLS 不改变任何既有数据可见性。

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