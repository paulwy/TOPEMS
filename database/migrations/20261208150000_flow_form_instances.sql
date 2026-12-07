-- 流程表单实例（form-instances）两张表（2026-12-08）
--
-- 背景：前端 `apps/web/src/api/workflow/form.ts` 的 form-instances 调用后端完全没有路由，
-- 且 `createCrudApi<FormInstance>('/form-instances')` 的 list/get/update/delete 也在其中。
-- handler 见 `svc/unified-core/src/modules/flow/form_instance.rs`。

BEGIN;

CREATE TABLE IF NOT EXISTS public.core_form_instances (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid,
    form_definition_id uuid NOT NULL REFERENCES public.core_form_definitions (id) ON DELETE RESTRICT,
    form_definition_name text,
    workflow_instance_id uuid,
    workflow_task_id uuid,
    status text NOT NULL DEFAULT 'draft',
    data jsonb NOT NULL DEFAULT '{}'::jsonb,
    submitted_by uuid,
    submitted_at timestamptz,
    created_by uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX IF NOT EXISTS idx_core_form_instances_tenant
    ON public.core_form_instances (tenant_id, created_at DESC) WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_core_form_instances_def
    ON public.core_form_instances (form_definition_id) WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_core_form_instances_wf
    ON public.core_form_instances (workflow_instance_id) WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_core_form_instances_owner
    ON public.core_form_instances (created_by) WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS public.core_form_instance_history (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    instance_id uuid NOT NULL REFERENCES public.core_form_instances (id) ON DELETE CASCADE,
    action text NOT NULL,
    status_before text,
    status_after text,
    snapshot jsonb,
    operator uuid,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_core_form_instance_history_inst
    ON public.core_form_instance_history (instance_id, created_at DESC);

COMMIT;
