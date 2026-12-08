-- 通知中心「分组 / 话题」四张表（2026-12-08）
--
-- 背景：前端 apps/web/src/api/notification/group.ts 的 19 个调用（分组增删改查、
-- 成员、广播、话题、订阅）在后端 svc/communication 一直没有实现，页面点了就 404。
-- 本迁移补齐表结构，handler 见 svc/communication/src/notification_group.rs。
--
-- 幂等：CREATE TABLE IF NOT EXISTS / CREATE INDEX IF NOT EXISTS，可重跑。
-- RLS：与其它 public.core_* 表一致，policy 名称沿用 tenant_isolation。


CREATE TABLE IF NOT EXISTS public.core_notification_groups (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    name text NOT NULL,
    description text,
    group_type text NOT NULL DEFAULT 'custom',
    is_private boolean NOT NULL DEFAULT false,
    member_count integer NOT NULL DEFAULT 0,
    created_by uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX IF NOT EXISTS idx_core_notification_groups_tenant
    ON public.core_notification_groups (tenant_id) WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS public.core_notification_group_members (
    group_id uuid NOT NULL REFERENCES public.core_notification_groups (id) ON DELETE CASCADE,
    user_id uuid NOT NULL,
    user_name text,
    member_role text NOT NULL DEFAULT 'member',
    joined_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (group_id, user_id)
);

CREATE TABLE IF NOT EXISTS public.core_notification_topics (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    name text NOT NULL,
    description text,
    group_id uuid REFERENCES public.core_notification_groups (id) ON DELETE SET NULL,
    event_type text NOT NULL DEFAULT 'custom',
    subscriber_count integer NOT NULL DEFAULT 0,
    status text NOT NULL DEFAULT 'active',
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX IF NOT EXISTS idx_core_notification_topics_tenant
    ON public.core_notification_topics (tenant_id) WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS public.core_notification_topic_subscriptions (
    topic_id uuid NOT NULL REFERENCES public.core_notification_topics (id) ON DELETE CASCADE,
    user_id uuid NOT NULL,
    subscribed_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (topic_id, user_id)
);



ALTER TABLE public.core_notification_groups ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.core_notification_groups FORCE ROW LEVEL SECURITY;
ALTER TABLE public.core_notification_topics ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.core_notification_topics FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS tenant_isolation ON public.core_notification_groups;
CREATE POLICY tenant_isolation ON public.core_notification_groups
    FOR ALL
    USING (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    )
    WITH CHECK (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    );

DROP POLICY IF EXISTS tenant_isolation ON public.core_notification_topics;
CREATE POLICY tenant_isolation ON public.core_notification_topics
    FOR ALL
    USING (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    )
    WITH CHECK (
        (current_setting('app.rls_system', true) = 'on')
        OR (tenant_id IS NOT NULL AND tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    );

