-- 回滚 20270101120000_doc_documents_status_lifecycle_check.sql
--
-- 正向上一步把 public.core_doc_documents 的状态约束从「借用词表」
-- （active/deployed/draft/inactive/published，来自 20261202000007）替换为
-- 文档生命周期词表（draft/in_review/approved/published/archived，NOT VALID）。
-- 回滚的方向只能是「把词表还原成借用词表」，不能 DROP 掉约束了事：
-- 没有约束时应用层的状态白名单失去最后一道库侧兜底。
--
-- 以 NOT VALID 加回：回滚不校验存量行，因此正向上新写入的 in_review /
-- approved / archived 存量不会让回滚失败（也不改写它们，改写会改变业务含义）。
-- 回滚后这些值仍在库内存在，只是新写入被限制在借用词表内——这与
-- 20261202000007 引入借用词表时的状态一致。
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
    CHECK (status IS NULL OR status IN ('active', 'deployed', 'draft', 'inactive', 'published'))
    NOT VALID;

  RAISE NOTICE 'public.core_doc_documents: 已回滚到借用词表（NOT VALID）';
END $$;
