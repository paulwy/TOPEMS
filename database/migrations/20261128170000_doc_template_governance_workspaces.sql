-- DOC 模板治理 + 工作区：真实存储
-- 背景：前端 src/api/doc 的模板治理（版本、审批、分配、依赖、克隆/导出/渲染）与工作区页面
-- 已经全部有调用，后端此前只有 `*_stub`（404 待上游支持 / 200 空数组）。
-- 本迁移补齐：
--   core_doc_template_versions     模板版本链（draft/active/archived）
--   core_doc_template_approvals    模板提交审批单（pending/approved/rejected/cancelled）
--   core_doc_template_assignments  模板分配（按用户/部门/角色）
--   core_doc_template_dependencies 模板依赖（A 依赖 B，登记用、带环检测在应用层）
--   core_doc_workspaces            工作区
--   core_doc_workspace_items       工作区条目（文档/文件夹的软归属，供回收站恢复）
-- 全部语句幂等；RLS 与 core_doc_documents 同口径。

CREATE TABLE IF NOT EXISTS public.core_doc_template_versions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL,
    template_id UUID NOT NULL REFERENCES public.core_doc_templates (id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    name VARCHAR(255),
    category VARCHAR(64),
    description TEXT,
    content TEXT,
    content_type VARCHAR(32),
    fields JSONB,
    changelog TEXT,
    status VARCHAR(16) NOT NULL DEFAULT 'draft',
    created_by VARCHAR(128),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    activated_at TIMESTAMPTZ,
    deleted_at TIMESTAMPTZ,
    CONSTRAINT core_doc_template_versions_uk UNIQUE (template_id, version)
);

CREATE INDEX IF NOT EXISTS idx_core_doc_tpl_versions_tenant
    ON public.core_doc_template_versions (tenant_id, template_id);

CREATE TABLE IF NOT EXISTS public.core_doc_template_approvals (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL,
    template_id UUID NOT NULL REFERENCES public.core_doc_templates (id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    status VARCHAR(16) NOT NULL DEFAULT 'pending',
    submitter VARCHAR(128),
    submitter_name VARCHAR(128),
    comment TEXT,
    reviewer VARCHAR(128),
    reviewer_name VARCHAR(128),
    review_comment TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    decided_at TIMESTAMPTZ,
    deleted_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_core_doc_tpl_approvals_status
    ON public.core_doc_template_approvals (tenant_id, status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_core_doc_tpl_approvals_tpl
    ON public.core_doc_template_approvals (template_id, created_at DESC);

CREATE TABLE IF NOT EXISTS public.core_doc_template_assignments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL,
    template_id UUID NOT NULL REFERENCES public.core_doc_templates (id) ON DELETE CASCADE,
    assignee_type VARCHAR(16) NOT NULL DEFAULT 'user',
    assignee_id VARCHAR(128),
    assignee_name VARCHAR(128),
    role VARCHAR(32) NOT NULL DEFAULT 'user',
    created_by VARCHAR(128),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_core_doc_tpl_assign_tpl
    ON public.core_doc_template_assignments (template_id);

CREATE TABLE IF NOT EXISTS public.core_doc_template_dependencies (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL,
    template_id UUID NOT NULL REFERENCES public.core_doc_templates (id) ON DELETE CASCADE,
    depends_on_template_id UUID NOT NULL REFERENCES public.core_doc_templates (id) ON DELETE CASCADE,
    dependency_type VARCHAR(32) NOT NULL DEFAULT 'requires',
    created_by VARCHAR(128),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT core_doc_template_dependencies_uk UNIQUE (template_id, depends_on_template_id)
);

CREATE TABLE IF NOT EXISTS public.core_doc_workspaces (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    owner VARCHAR(128),
    color VARCHAR(32),
    created_by VARCHAR(128),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_core_doc_workspaces_tenant
    ON public.core_doc_workspaces (tenant_id, created_at DESC);

CREATE TABLE IF NOT EXISTS public.core_doc_workspace_items (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL,
    workspace_id UUID NOT NULL REFERENCES public.core_doc_workspaces (id) ON DELETE CASCADE,
    item_type VARCHAR(16) NOT NULL DEFAULT 'document',
    item_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT core_doc_workspace_items_uk UNIQUE (workspace_id, item_type, item_id)
);

CREATE INDEX IF NOT EXISTS idx_core_doc_workspace_items_ws
    ON public.core_doc_workspace_items (workspace_id);

DO $$
DECLARE
    t text;
BEGIN
    FOREACH t IN ARRAY ARRAY[
        'core_doc_template_versions',
        'core_doc_template_approvals',
        'core_doc_template_assignments',
        'core_doc_template_dependencies',
        'core_doc_workspaces',
        'core_doc_workspace_items'
    ]
    LOOP
        EXECUTE format('ALTER TABLE public.%I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('ALTER TABLE public.%I FORCE ROW LEVEL SECURITY', t);
        EXECUTE format('DROP POLICY IF EXISTS rls_tenant_isolation ON public.%I', t);
        EXECUTE format(
            'CREATE POLICY rls_tenant_isolation ON public.%I USING (%s) WITH CHECK (%s)',
            t,
            $p$COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid$p$,
            $p$COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid$p$
        );
    END LOOP;
END
$$;
