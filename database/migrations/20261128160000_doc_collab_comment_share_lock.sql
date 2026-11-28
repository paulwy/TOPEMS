-- DOC 协作面补齐：协作者 / 评论 / 分享 / 版本发布 / 文档锁
-- 背景：前端（src/api/doc、src/api/document/*）已经有协作者改权限、评论增改、分享创建、
-- 版本发布/取消发布、版本对比、加锁六类调用，后端此前只有 `*_stub` 返回 404「待上游支持」。
-- 本迁移只补真实存储，不改动既有 core_doc_documents / core_doc_document_versions 的既有列语义：
--   - 新增 3 张协作表（协作者、评论、分享），均带 tenant_id + 软删，走与 core_doc_* 一致的 RLS；
--   - 文档锁落在 documents 行上（locked_by / locked_at / lock_expires_at），避免多一张表却要 JOIN；
--   - 版本发布态落在 document_versions 行上（published_at / published_by）。
-- 全部语句幂等，可重复执行。

CREATE TABLE IF NOT EXISTS public.core_doc_document_collaborators (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL,
    document_id UUID NOT NULL REFERENCES public.core_doc_documents (id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    user_name VARCHAR(128),
    role VARCHAR(32) NOT NULL DEFAULT 'viewer',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at TIMESTAMPTZ,
    CONSTRAINT core_doc_document_collaborators_uk UNIQUE (document_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_core_doc_collaborators_doc
    ON public.core_doc_document_collaborators (document_id);
CREATE INDEX IF NOT EXISTS idx_core_doc_collaborators_tenant
    ON public.core_doc_document_collaborators (tenant_id);

CREATE TABLE IF NOT EXISTS public.core_doc_document_comments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL,
    document_id UUID NOT NULL REFERENCES public.core_doc_documents (id) ON DELETE CASCADE,
    parent_id UUID,
    author_id UUID,
    author_name VARCHAR(128),
    content TEXT NOT NULL,
    resolved BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_core_doc_comments_doc
    ON public.core_doc_document_comments (document_id, created_at);
CREATE INDEX IF NOT EXISTS idx_core_doc_comments_tenant
    ON public.core_doc_document_comments (tenant_id);

CREATE TABLE IF NOT EXISTS public.core_doc_document_shares (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id UUID NOT NULL,
    document_id UUID NOT NULL REFERENCES public.core_doc_documents (id) ON DELETE CASCADE,
    share_type VARCHAR(16) NOT NULL DEFAULT 'link',
    target_id VARCHAR(128),
    permission VARCHAR(32) NOT NULL DEFAULT 'read',
    token VARCHAR(64) NOT NULL,
    expires_at TIMESTAMPTZ,
    created_by VARCHAR(128),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX IF NOT EXISTS uk_core_doc_shares_token
    ON public.core_doc_document_shares (token);
CREATE INDEX IF NOT EXISTS idx_core_doc_shares_doc
    ON public.core_doc_document_shares (document_id);
CREATE INDEX IF NOT EXISTS idx_core_doc_shares_tenant
    ON public.core_doc_document_shares (tenant_id);

ALTER TABLE public.core_doc_documents
    ADD COLUMN IF NOT EXISTS locked_by VARCHAR(128),
    ADD COLUMN IF NOT EXISTS locked_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS lock_expires_at TIMESTAMPTZ;

ALTER TABLE public.core_doc_document_versions
    ADD COLUMN IF NOT EXISTS published_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS published_by VARCHAR(128);

-- RLS：与 core_doc_documents 同口径（系统通道 or 当前租户）
DO $$
DECLARE
    t text;
BEGIN
    FOREACH t IN ARRAY ARRAY[
        'core_doc_document_collaborators',
        'core_doc_document_comments',
        'core_doc_document_shares'
    ]
    LOOP
        EXECUTE format('ALTER TABLE public.%I ENABLE ROW LEVEL SECURITY', t);
        EXECUTE format('ALTER TABLE public.%I FORCE ROW LEVEL SECURITY', t);
        EXECUTE format('DROP POLICY IF EXISTS rls_tenant_isolation ON public.%I', t);
        EXECUTE format(
            'CREATE POLICY rls_tenant_isolation ON public.%I USING (%s) WITH CHECK (%s)',
            t,
            $p$COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid$p$,
            $p$COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid$p$
        );
    END LOOP;
END
$$;
