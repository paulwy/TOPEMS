-- B2-1b 第二十四批：ai 问答历史按用户隔离（2026-12-04）
--
-- 缺陷（审计确认）：
--   ai.qa_history 只有 tenant_id，没有 user_id。所有读写 SQL 仅按 tenant 过滤：
--     · get_qa_history_paged / search_qa_history  → 本租户任意成员可读所有人的
--       question / answer / sources（问答内容常含业务数据与文档摘录）；
--     · delete_qa_history / batch_delete_qa_history → 可删任意成员的问答历史；
--     · submit_feedback → 可给任意成员的答案打反馈。
--   路由侧 ai_personal_routes（/qa/history、/qa/history/batch-delete、/qa/feedback、
--   /prompts/templates/{id}/favorite、/prompts/templates/{id}/use）只挂 auth + tenant，
--   属于「本人数据」组，却因为表里没有归属列而无法真正按人隔离。
--
-- 处理：
--   1. 加 ai.qa_history.user_id（nullable，存量无归属）；
--   2. 建 (tenant_id, user_id, created_at DESC) 索引支撑个人历史列表；
--   3. 回填：ai.usage_logs 已记录 qa_id → 用它把历史归属补上（user_id 列为 uuid，
--      历史行多为 NULL，UPDATE 只命中非空行）；
--   4. 把 user_id 纳入 RLS 无关列（RLS 仍按 tenant，行级归属由应用层 SQL 保证）。
--
-- 影响说明：user_id 为 NULL 的存量历史在任何用户的历史列表中都不可见（宁可不可见，
-- 不可越权可见）；管理端统计（model_admin_handlers）不走该过滤，口径不变。

ALTER TABLE ai.qa_history
    ADD COLUMN IF NOT EXISTS user_id uuid;

COMMENT ON COLUMN ai.qa_history.user_id IS
    '提问者身份（claims.sub）；NULL 表示 2026-12-04 前的无归属存量行';

CREATE INDEX IF NOT EXISTS idx_ai_qa_history_tenant_user_created
    ON ai.qa_history (tenant_id, user_id, created_at DESC)
    WHERE deleted_at IS NULL;

UPDATE ai.qa_history q
   SET user_id = u.user_id
  FROM ai.usage_logs u
 WHERE u.qa_id = q.id
   AND u.user_id IS NOT NULL
   AND q.user_id IS NULL;
