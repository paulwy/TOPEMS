-- 通知批量任务表（2026-12-08）
--
-- 背景：前端 apps/web/src/api/notification/batch.ts 的
-- POST /notify/broadcast-with-template 与 GET /notifications/bulk-progress/{id}
-- 后端缺失，需要一个批量任务记录表承载进度。


CREATE TABLE IF NOT EXISTS public.core_notification_bulk_tasks (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    template_id uuid,
    status text NOT NULL DEFAULT 'pending',
    total_count integer NOT NULL DEFAULT 0,
    processed_count integer NOT NULL DEFAULT 0,
    failed_count integer NOT NULL DEFAULT 0,
    started_at timestamptz,
    completed_at timestamptz,
    error_message text,
    created_by uuid,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_core_notification_bulk_tasks_tenant
    ON public.core_notification_bulk_tasks (tenant_id, created_at DESC);



ALTER TABLE public.core_notification_bulk_tasks ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.core_notification_bulk_tasks FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS tenant_isolation ON public.core_notification_bulk_tasks;
CREATE POLICY tenant_isolation ON public.core_notification_bulk_tasks
    FOR ALL
    USING (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    )
    WITH CHECK (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    );

