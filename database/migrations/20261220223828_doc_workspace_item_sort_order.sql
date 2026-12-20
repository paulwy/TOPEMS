-- doc_workspace_item_sort_order：给工作区条目加顺序位
--
-- 背景：`POST /api/core/doc/workspaces/{id}/sort` 是「按名称/时间/大小/类型排序」的写端点，
-- 但 `core_doc_workspace_items` 只有 created_at，没有顺序位可写，端点只能返回 200 不落账
-- （刷新后顺序还原，属假成功）。前端 `docWorkspaceApi.sortItems` 已绑定该端点。
--
-- 设计口径：
--   · sort_order 只表达**工作区视图内**的展示顺序，不改文档/文件夹本身语义；
--   · 默认 0 = 未显式排序，读侧按 `ORDER BY sort_order, created_at` 兜底；
--   · 不建唯一索引：排序是「按当前 sort_by 整体写回」，并发写允许短暂重号，
--     读侧顺序仍稳定（created_at 作为次级键）。
-- 幂等：ADD COLUMN IF NOT EXISTS，可安全重放。

ALTER TABLE IF EXISTS public.core_doc_workspace_items
    ADD COLUMN IF NOT EXISTS sort_order INTEGER NOT NULL DEFAULT 0;

COMMENT ON COLUMN public.core_doc_workspace_items.sort_order IS
    '工作区视图内展示顺序，0 = 未排序（回落到 created_at）；由 workspaces/{id}/sort 整体写回';