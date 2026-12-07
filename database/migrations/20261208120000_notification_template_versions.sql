-- 通知模板：补 status/variables 列 + 版本表（2026-12-08）
--
-- 背景：前端 apps/web/src/api/notification/template.ts 的
-- {id}/test、{id}/versions、{id}/clone、{id}/variables、{id}/status 五个调用
-- 后端缺失；模板表 core_notification_templates 本身没有 status / variables 列。
-- handler 见 svc/communication/src/notification_template_extra.rs。

BEGIN;

ALTER TABLE public.core_notification_templates
    ADD COLUMN IF NOT EXISTS status text NOT NULL DEFAULT 'active';

ALTER TABLE public.core_notification_templates
    ADD COLUMN IF NOT EXISTS variables text[] NOT NULL DEFAULT '{}';

CREATE TABLE IF NOT EXISTS public.core_notification_template_versions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    template_id uuid NOT NULL REFERENCES public.core_notification_templates (id) ON DELETE CASCADE,
    version integer NOT NULL DEFAULT 1,
    name text,
    title_template text,
    content_template text,
    status text NOT NULL DEFAULT 'active',
    change_note text,
    created_by uuid,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_core_notification_template_versions_tpl
    ON public.core_notification_template_versions (template_id, version DESC);

COMMIT;
