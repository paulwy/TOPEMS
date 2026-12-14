-- 撤掉 20261208450000 里新加的 PT 状态约束。
-- lims.qa_lims_pt_plans 早已有 ck_qa_lims_pt_plans_status_sc，词表是
-- planning / sample_received / testing / evaluated；新约束写成
-- planning / in_progress / completed / evaluated，与既有约束冲突，
-- 反而让「更新状态」被既有约束拒绝。这里只删多余的新约束，
-- 状态词表以既有 ck_qa_lims_pt_plans_status_sc 为准，前端/后端已同步到这四个码。

DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ck_pt_plans_status_codes') THEN
    ALTER TABLE lims.qa_lims_pt_plans DROP CONSTRAINT IF EXISTS ck_pt_plans_status_codes;
  END IF;
END $$;
