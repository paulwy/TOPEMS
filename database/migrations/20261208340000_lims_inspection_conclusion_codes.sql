-- 检验结论收口：只允许 qualified / unqualified / pending（空串或 NULL 表示未出结论）。
--
-- 背景：前端把「合格/不合格/待定」中文标签直接写进 conclusion，后端也无校验；
-- dashboard 里已经有 pass|qualified|合格 三选一的临时兼容写法，属于半迁移状态。
-- 本轮把码值定为 qualified/unqualified/pending，后端新增 LabConclusion 校验，
-- 前端下拉只发码值，看板统计口径收敛为只认 qualified。
--
-- 同时把记录表统一到 public.qa_lab_records：inspection_record.rs 之前读
-- lims.qa_lab_records、inspection_task.rs 却写 public.qa_lab_records，两套表并行，
-- 读路径永远读不到新写入的记录。
--
-- 生产 public.qa_lab_records / public.qa_lab_tasks 实测 0 行，不做回填；
-- 其它环境若存有中文旧值，本迁移会因 CHECK 失败显式报错，需先人工归一。

ALTER TABLE public.qa_lab_records
  ADD CONSTRAINT qa_lab_records_conclusion_check
  CHECK (
    conclusion IS NULL
    OR conclusion = ''
    OR conclusion IN ('qualified','unqualified','pending')
  );

ALTER TABLE public.qa_lab_tasks
  ADD CONSTRAINT qa_lab_tasks_conclusion_check
  CHECK (
    conclusion IS NULL
    OR conclusion = ''
    OR conclusion IN ('qualified','unqualified','pending')
  );
