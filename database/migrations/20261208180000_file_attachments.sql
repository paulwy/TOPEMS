-- 业务附件关联表：把 core_files 里的文件挂到业务实体上
-- 前端 attachmentApi 调 /api/core/file/attachments（列表/详情/删除/下载），
-- core_files 没有 entity_type/entity_id，故单独建关联表，文件本体仍复用 core_files。
CREATE TABLE IF NOT EXISTS public.core_file_attachments (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    file_id     uuid NOT NULL REFERENCES public.core_files(id) ON DELETE CASCADE,
    entity_type varchar(64)  NOT NULL,
    entity_id   varchar(128) NOT NULL,
    tenant_id   uuid,
    uploader_id uuid,
    created_at  timestamptz NOT NULL DEFAULT now(),
    deleted_at  timestamptz
);

CREATE INDEX IF NOT EXISTS idx_core_file_attachments_entity
    ON public.core_file_attachments (entity_type, entity_id)
    WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_core_file_attachments_file_entity
    ON public.core_file_attachments (file_id, entity_type, entity_id)
    WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_core_file_attachments_tenant
    ON public.core_file_attachments (tenant_id);

ALTER TABLE public.core_file_attachments ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.core_file_attachments FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON public.core_file_attachments;
CREATE POLICY rls_tenant_isolation ON public.core_file_attachments
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );
