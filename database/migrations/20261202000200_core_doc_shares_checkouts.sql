-- T145 文档协作：共享给我 / 我的签出
-- 前端文档库（apps/web/src/api/doc/collaboration.ts、versionControl.ts）早就在调
-- GET /api/core/doc/documents/shared-with-me 与 /documents/my-checkouts，
-- 但文档主表是 public.core_doc_documents（历史文档里写作 doc.documents，该表从未落库），
-- doc schema 只有 folders/templates/document_versions，
-- 既没有"共享给谁"的关系表，也没有"谁签出了哪份文档"的锁表。
-- 这里补两张最小表：只做读侧展示与签出状态登记，不做权限继承（权限仍走 tenant RLS）。

CREATE TABLE IF NOT EXISTS doc.document_shares (
    id                   UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id            UUID NOT NULL,
    document_id          UUID NOT NULL REFERENCES public.core_doc_documents(id) ON DELETE CASCADE,
    shared_with_user_id  UUID NOT NULL,
    permission           VARCHAR(16) NOT NULL DEFAULT 'read',
    shared_by            UUID,
    shared_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at           TIMESTAMPTZ,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at           TIMESTAMPTZ
);

COMMENT ON TABLE doc.document_shares IS '文档共享关系（"共享给我"数据源）';
COMMENT ON COLUMN doc.document_shares.permission IS 'read 只读 / comment 可评论 / edit 可编辑';
COMMENT ON COLUMN doc.document_shares.expires_at IS '共享过期时间，NULL 表示长期';

CREATE UNIQUE INDEX IF NOT EXISTS uq_doc_shares_active
    ON doc.document_shares (tenant_id, document_id, shared_with_user_id)
    WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_doc_shares_recipient
    ON doc.document_shares (tenant_id, shared_with_user_id, shared_at DESC)
    WHERE deleted_at IS NULL;

ALTER TABLE doc.document_shares ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON doc.document_shares;
CREATE POLICY rls_tenant_isolation ON doc.document_shares
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');
ALTER TABLE doc.document_shares FORCE ROW LEVEL SECURITY;
GRANT SELECT, INSERT, UPDATE, DELETE ON doc.document_shares TO topems_app;

CREATE TABLE IF NOT EXISTS doc.document_checkouts (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL,
    document_id     UUID NOT NULL REFERENCES public.core_doc_documents(id) ON DELETE CASCADE,
    checked_out_by  UUID NOT NULL,
    checked_out_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at      TIMESTAMPTZ,
    released_at     TIMESTAMPTZ,
    note            TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at      TIMESTAMPTZ
);

COMMENT ON TABLE doc.document_checkouts IS '文档签出（检出）登记（"我的签出"数据源）';
COMMENT ON COLUMN doc.document_checkouts.released_at IS '释放/归还时间，NULL 表示仍在签出中';
COMMENT ON COLUMN doc.document_checkouts.expires_at IS '签出自动失效时间，NULL 表示不自动失效';

-- 同一份文档同一时刻只允许一个有效签出
CREATE UNIQUE INDEX IF NOT EXISTS uq_doc_checkouts_active
    ON doc.document_checkouts (document_id)
    WHERE released_at IS NULL AND deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_doc_checkouts_user
    ON doc.document_checkouts (tenant_id, checked_out_by, checked_out_at DESC)
    WHERE released_at IS NULL AND deleted_at IS NULL;

ALTER TABLE doc.document_checkouts ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON doc.document_checkouts;
CREATE POLICY rls_tenant_isolation ON doc.document_checkouts
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');
ALTER TABLE doc.document_checkouts FORCE ROW LEVEL SECURITY;
GRANT SELECT, INSERT, UPDATE, DELETE ON doc.document_checkouts TO topems_app;
