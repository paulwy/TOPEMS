-- 20261203170000: DOC 协作表模型归位（B2-2）
--
-- 背景：20261202000200 早期在 dev/prod 建过 doc.document_shares / doc.document_checkouts
--       两张残缺表（doc schema、0 行）；权威文档主表是 public.core_doc_documents。
-- 本迁移按 B2-2 拍板口径归位：
--   1) 清理 200 早期残留的 doc.document_shares / doc.document_checkouts（0 行，可安全 DROP）；
--   2) 定向授权落在既有 public.core_doc_document_collaborators（不另建定向关系表），
--      补 created_by（授权人 username，对齐 shares 家族口径）；定向成员长期有效，不绑短过期；
--   3) 签出新建持久登记表 public.core_doc_document_checkouts（与主表短时编辑锁 locked_by 区分），
--      同一份文档同一时刻只允许一个有效签出（部分唯一索引兜底）。
-- 链接分享仍走既有 public.core_doc_document_shares（token / share_type / expires_at），本迁移不动。

-- 0) 幂等补建应用角色（空库重建链防御；PG 无 CREATE ROLE IF NOT EXISTS）。
DO $role$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'topems_app') THEN
    CREATE ROLE topems_app;
  END IF;
END $role$;

-- 1) 清理 200 早期残留（doc schema 两张残缺表，实测 0 行）。
-- destructive-gate: allow
-- destructive-kind: DROP TABLE
-- destructive-reason: doc.document_shares 为 20261202000200 早期残缺表，prod/dev 0 行，权威主表已归位 public.core_doc_documents
-- destructive-owner: B2-2 文档协作线
-- destructive-ticket: TOPEMS-DOC-B2-2-20261203
-- destructive-expires: 2027-01-15
-- destructive-rows-at-review: 0
-- destructive-backup: /Users/xingzhai/topems-backups/topems_prod-20261203-204014-pre-20261203170000.dump
DROP TABLE IF EXISTS doc.document_shares;
-- destructive-gate: allow
-- destructive-kind: DROP TABLE
-- destructive-reason: doc.document_checkouts 为 20261202000200 早期残缺表，prod/dev 0 行，签出登记已改为 public.core_doc_document_checkouts
-- destructive-owner: B2-2 文档协作线
-- destructive-ticket: TOPEMS-DOC-B2-2-20261203
-- destructive-expires: 2027-01-15
-- destructive-rows-at-review: 0
-- destructive-backup: /Users/xingzhai/topems-backups/topems_prod-20261203-204014-pre-20261203170000.dump
DROP TABLE IF EXISTS doc.document_checkouts;

-- 2) collaborators 补授权人列（可空；老行为 NULL；upsert 冲突时不覆盖首次授权人）。
ALTER TABLE public.core_doc_document_collaborators
    ADD COLUMN IF NOT EXISTS created_by VARCHAR(128);

-- 3) 签出持久登记表（归位 public 家族，外键主表 ON DELETE CASCADE）。
CREATE TABLE IF NOT EXISTS public.core_doc_document_checkouts (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL,
    document_id     UUID NOT NULL REFERENCES public.core_doc_documents(id) ON DELETE CASCADE,
    checked_out_by  UUID NOT NULL,
    checked_out_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at      TIMESTAMPTZ,
    released_at     TIMESTAMPTZ,
    note            TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    deleted_at      TIMESTAMPTZ
);

COMMENT ON TABLE public.core_doc_document_checkouts IS '文档签出（检出）持久登记（"我的签出"数据源）；与主表短时编辑锁 locked_by 是不同概念。';
COMMENT ON COLUMN public.core_doc_document_checkouts.released_at IS '释放/归还时间，NULL 表示仍在签出中';
COMMENT ON COLUMN public.core_doc_document_checkouts.expires_at IS '签出自动失效时间，NULL 表示不自动失效';

-- 同一文档同一时刻只允许一个有效签出（未释放、未软删）。
CREATE UNIQUE INDEX IF NOT EXISTS uq_core_doc_checkouts_active
    ON public.core_doc_document_checkouts (document_id)
    WHERE released_at IS NULL AND deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_core_doc_checkouts_user
    ON public.core_doc_document_checkouts (tenant_id, checked_out_by, checked_out_at DESC)
    WHERE released_at IS NULL AND deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_core_doc_checkouts_doc
    ON public.core_doc_document_checkouts (document_id);

-- RLS：与 core_doc_documents 同口径（系统通道 or 当前租户），强制开启。
ALTER TABLE public.core_doc_document_checkouts ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.core_doc_document_checkouts FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON public.core_doc_document_checkouts;
CREATE POLICY rls_tenant_isolation ON public.core_doc_document_checkouts
    USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
           OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid)
    WITH CHECK (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
           OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid);

GRANT SELECT, INSERT, UPDATE, DELETE ON public.core_doc_document_checkouts TO topems_app;
