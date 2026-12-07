-- 微前端模块注册表 + 报表（2026-12-08）
-- 前端 registry-api.ts 用 GET/POST /api/mf/registry 做「整体拉取/整体推送」，
-- desktop reports.ts 用 /reports、/reports/{id}/refresh。两个前缀此前网关层为空。

CREATE TABLE IF NOT EXISTS public.core_mf_registry_modules (
    module_id  text PRIMARY KEY,
    payload    jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS public.core_reports (
    id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id         uuid,
    name              varchar(128) NOT NULL,
    description       text,
    type              varchar(32),
    category          varchar(64),
    last_generated_at timestamptz,
    owner_id          uuid,
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now(),
    deleted_at        timestamptz
);

CREATE INDEX IF NOT EXISTS idx_core_reports_category
    ON public.core_reports (category) WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_core_reports_tenant
    ON public.core_reports (tenant_id);

ALTER TABLE public.core_reports ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.core_reports FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON public.core_reports;
CREATE POLICY rls_tenant_isolation ON public.core_reports
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );
