-- 通知中心「摘要（digest）/ 定时发送（scheduled）」四张表（2026-12-08）
--
-- 背景：前端 apps/web/src/api/notification/digest.ts 的 18 个调用
-- （digests 增删改查、summary、history、scheduled 增删改查、cancel/send、
-- my-scheduled）后端一直没实现。表结构见本迁移，handler 见
-- svc/communication/src/notification_digest.rs。


CREATE TABLE IF NOT EXISTS public.core_notification_digests (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    name text NOT NULL,
    description text,
    scheduled_at timestamptz NOT NULL DEFAULT now(),
    channels text[] NOT NULL DEFAULT '{}',
    event_types text[] NOT NULL DEFAULT '{}',
    group_ids uuid[] NOT NULL DEFAULT '{}',
    include_read boolean NOT NULL DEFAULT false,
    max_items integer NOT NULL DEFAULT 50,
    enabled boolean NOT NULL DEFAULT true,
    last_sent_at timestamptz,
    created_by uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX IF NOT EXISTS idx_core_notification_digests_tenant
    ON public.core_notification_digests (tenant_id) WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS public.core_notification_digest_history (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    digest_id uuid NOT NULL REFERENCES public.core_notification_digests (id) ON DELETE CASCADE,
    sent_at timestamptz NOT NULL DEFAULT now(),
    item_count integer NOT NULL DEFAULT 0,
    recipient_count integer NOT NULL DEFAULT 0,
    status text NOT NULL DEFAULT 'sent',
    error_message text
);

CREATE TABLE IF NOT EXISTS public.core_notification_scheduled (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    title text NOT NULL,
    content text NOT NULL DEFAULT '',
    notification_type text NOT NULL DEFAULT 'scheduled',
    scheduled_at timestamptz NOT NULL,
    recipients uuid[] NOT NULL DEFAULT '{}',
    channels text[] NOT NULL DEFAULT '{}',
    status text NOT NULL DEFAULT 'pending',
    sent_at timestamptz,
    error_message text,
    created_by uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX IF NOT EXISTS idx_core_notification_scheduled_tenant
    ON public.core_notification_scheduled (tenant_id) WHERE deleted_at IS NULL;



ALTER TABLE public.core_notification_digests ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.core_notification_digests FORCE ROW LEVEL SECURITY;
ALTER TABLE public.core_notification_scheduled ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.core_notification_scheduled FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS tenant_isolation ON public.core_notification_digests;
CREATE POLICY tenant_isolation ON public.core_notification_digests
    FOR ALL
    USING (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    )
    WITH CHECK (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    );

DROP POLICY IF EXISTS tenant_isolation ON public.core_notification_scheduled;
CREATE POLICY tenant_isolation ON public.core_notification_scheduled
    FOR ALL
    USING (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    )
    WITH CHECK (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    );

