-- 文档状态词表收口（过渡态）：把 20261202000007「借用」到 public.core_doc_documents 的通用词表
-- （active / deployed / draft / inactive / published）与本域真实生命周期词表
-- （draft / in_review / approved / published / archived）合并为并集。
--
-- 口径差异（勿据此判为不一致）：应用白名单 `svc/unified-core/src/modules/doc/handlers.rs`
-- 的 `DOC_STATUS_VALUES` 与前端 `apps/web/src/api/doc/versionControl.ts` 的 `DocumentStatus`
-- 都只是生命周期 5 值；本约束比它们多 3 个借用值，是**故意放宽**的过渡态，用来容忍存量借用值行，
-- 见下文 NOT VALID 与存量行 UPDATE 的说明。只有词表收窄迁移落地后两边才会收敛为同一集合。
--
-- 背景：20261202000009 的撤回脚本在表非空时会 RAISE EXCEPTION 拒绝自动撤回
-- （borrowed 约束可能已在拦截真实数据），所以这里不依赖撤回脚本，直接按语义词表替换。
--
-- 约束取「借用 5 值 ∪ 生命周期 5 值」的并集（NOT VALID）落地，理由见 PR 审查阻断：
--   `NOT VALID` 只跳过一次性全表校验，**不豁免 UPDATE 之后的新行版本**。存量行恰好都落在
--   借用词表（20261202000007 当时是 ADD + VALIDATE，已全表校验过），任何 `update_document`
--   改标题/正文/标签都会带原 status 过这条 CHECK 而撞 23514 → 历史文档一编辑就 500。
--   只写生命周期 5 值等于把「存量数据问题」转成「线上编辑偶发 500」。
-- 词表收窄与存量回填（active→published / inactive→archived / deployed→published 一类的语义映射）
-- 需业务确认后另开一条 migration 处理，届时把本约束改成 5 值并 VALIDATE；本条不做任何数据改写。
DO $$
BEGIN
  IF to_regclass('public.core_doc_documents') IS NULL THEN
    RAISE NOTICE 'skip public.core_doc_documents: 表不存在';
    RETURN;
  END IF;

  ALTER TABLE public.core_doc_documents
    DROP CONSTRAINT IF EXISTS ck_core_doc_documents_status_sc;

  ALTER TABLE public.core_doc_documents
    ADD CONSTRAINT ck_core_doc_documents_status_sc
    CHECK (status IS NULL OR status IN (
      'draft', 'in_review', 'approved', 'published', 'archived',
      'active', 'inactive', 'deployed'))
    NOT VALID;

  RAISE NOTICE 'public.core_doc_documents: 状态约束已替换为「生命周期 ∪ 借用」并集（NOT VALID，存量行 UPDATE 不再 23514）';
END $$;
