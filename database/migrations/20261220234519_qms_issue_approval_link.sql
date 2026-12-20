-- qms_issue_approval_link：质量问题行上记录关联的 Flow 审批实例
--
-- 背景：`qms.qa_quality_issues` 此前没有审批指针，`POST /issues/{id}/approval/start`
-- 建完 Flow 实例什么都不记，`approval/approve|reject` 直接回一个编出来的
-- `approval_status`——三端都查不到「这个问题批过没有、批的是哪张单」。
--
-- 设计取舍（不复制状态）：审批的权威状态在 Flow 的 `core_workflow_instances.status`，
-- QMS 只存指针。因此这里只有一列 `approval_instance_id`，没有 approval_status——
-- 避免两处状态各写各的、对不上时无法判断谁真。读侧需要状态时向 Flow 取。
--
-- 空值语义：NULL = 从未发起过审批；取消审批时清空指针（实例同时作废）。
-- 幂等：ADD COLUMN IF NOT EXISTS / CREATE INDEX IF NOT EXISTS，可安全重放。

ALTER TABLE qms.qa_quality_issues
    ADD COLUMN IF NOT EXISTS approval_instance_id uuid;

COMMENT ON COLUMN qms.qa_quality_issues.approval_instance_id IS
    '关联的 Flow 审批实例（public.core_workflow_instances.id）；NULL 表示未发起过审批。状态以 Flow 侧为准，本表不复制。';

-- 反查用：按实例找问题（补偿 / 对账时用得上）。部分索引，未发起审批的行不占位。
CREATE INDEX IF NOT EXISTS idx_qa_quality_issues_approval_instance
    ON qms.qa_quality_issues (approval_instance_id)
    WHERE approval_instance_id IS NOT NULL;