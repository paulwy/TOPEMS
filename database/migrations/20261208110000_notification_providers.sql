-- 通知中心「Provider（渠道服务商）」表（2026-12-08）
--
-- 背景：前端 apps/web/src/api/notification/channel.ts 的 providers 增删改查与
-- provider-types 共 6 个调用后端缺失（channels CRUD 已有）。
-- handler 见 svc/communication/src/notification_provider.rs。


CREATE TABLE IF NOT EXISTS public.core_notification_providers (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    name text NOT NULL,
    provider_type text NOT NULL,
    status text NOT NULL DEFAULT 'unconfigured',
    config jsonb,
    is_predefined boolean NOT NULL DEFAULT false,
    description text,
    last_tested_at timestamptz,
    created_by uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX IF NOT EXISTS idx_core_notification_providers_tenant
    ON public.core_notification_providers (tenant_id) WHERE deleted_at IS NULL;



ALTER TABLE public.core_notification_providers ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.core_notification_providers FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS tenant_isolation ON public.core_notification_providers;
CREATE POLICY tenant_isolation ON public.core_notification_providers
    FOR ALL
    USING (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    )
    WITH CHECK (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    );

