-- 流程表单定义（form-definitions）两张表（2026-12-08）
--
-- 背景：前端 apps/web/src/api/workflow/form.ts 的 `flow/form-definitions/*` 19 个调用
-- 后端完全没有对应路由（`svc/unified-core` 里只有 `form_definition_id` 字段引用）。
-- handler 见 `svc/unified-core/src/modules/flow/form.rs`。
--
-- 字段风格与 public.core_workflows 保持一致：tenant_id 允许 NULL（超管/共享定义）。

BEGIN;

CREATE TABLE IF NOT EXISTS public.core_form_definitions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid,
    name text NOT NULL,
    description text,
    category text,
    fields jsonb NOT NULL DEFAULT '[]'::jsonb,
    layout jsonb,
    isactive boolean NOT NULL DEFAULT true,
    status text NOT NULL DEFAULT 'draft',
    version text NOT NULL DEFAULT '1.0.0',
    workflow_id uuid,
    created_by uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX IF NOT EXISTS idx_core_form_definitions_tenant
    ON public.core_form_definitions (tenant_id, created_at DESC) WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_core_form_definitions_workflow
    ON public.core_form_definitions (workflow_id) WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS public.core_form_definition_versions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    form_id uuid NOT NULL REFERENCES public.core_form_definitions (id) ON DELETE CASCADE,
    version text NOT NULL,
    name text,
    fields jsonb NOT NULL DEFAULT '[]'::jsonb,
    layout jsonb,
    status text NOT NULL DEFAULT 'draft',
    isactive boolean NOT NULL DEFAULT false,
    change_note text,
    created_by uuid,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_core_form_definition_versions_form
    ON public.core_form_definition_versions (form_id, created_at DESC);

COMMIT;
