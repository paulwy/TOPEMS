-- 通知中心「Webhook」三张表（2026-12-08）
--
-- 背景：前端 apps/web/src/api/notification/webhook.ts 的 11 个调用
-- （webhooks 增删改查、test、events、deliveries、enable/disable、rotate-secret）
-- 后端一直没有实现。handler 见 svc/communication/src/notification_webhook.rs。


CREATE TABLE IF NOT EXISTS public.core_notification_webhooks (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    name text NOT NULL,
    url text NOT NULL,
    description text,
    secret text,
    event_types text[] NOT NULL DEFAULT '{}',
    headers jsonb,
    is_enabled boolean NOT NULL DEFAULT true,
    max_retries integer NOT NULL DEFAULT 3,
    retry_count integer NOT NULL DEFAULT 0,
    timeout_seconds integer NOT NULL DEFAULT 10,
    last_delivery_at timestamptz,
    last_error text,
    created_by uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX IF NOT EXISTS idx_core_notification_webhooks_tenant
    ON public.core_notification_webhooks (tenant_id) WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS public.core_notification_webhook_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    webhook_id uuid NOT NULL REFERENCES public.core_notification_webhooks (id) ON DELETE CASCADE,
    event_type text NOT NULL,
    payload jsonb,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_core_notification_webhook_events_hook
    ON public.core_notification_webhook_events (webhook_id, created_at DESC);

CREATE TABLE IF NOT EXISTS public.core_notification_webhook_deliveries (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    webhook_id uuid NOT NULL REFERENCES public.core_notification_webhooks (id) ON DELETE CASCADE,
    event_id uuid REFERENCES public.core_notification_webhook_events (id) ON DELETE SET NULL,
    request_url text NOT NULL,
    response_status integer,
    response_body text,
    duration_ms integer NOT NULL DEFAULT 0,
    retry_count integer NOT NULL DEFAULT 0,
    delivered_at timestamptz,
    failed_at timestamptz,
    error_message text,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_core_notification_webhook_deliveries_event
    ON public.core_notification_webhook_deliveries (event_id);



ALTER TABLE public.core_notification_webhooks ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.core_notification_webhooks FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS tenant_isolation ON public.core_notification_webhooks;
CREATE POLICY tenant_isolation ON public.core_notification_webhooks
    FOR ALL
    USING (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    )
    WITH CHECK (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    );

