-- 回滚：pm.projects 状态词表约束（20261228230453）
-- 只撤销本迁移新增的约束，**不回滚数据映射**：
--   五处 UPDATE 不可逆（原值已被覆盖）：
--     inactive→paused / archived→cancelled / pending→pending_approval
--     in_progress→active / planning→draft
--   撤销约束后这些行保持归一后的值——它们都在代码词表内，语义等价，不需要再改回去。
--   要恢复旧口径请人工确认后单独补数据迁移。
SET lock_timeout = '5s';
SET statement_timeout = '120s';

ALTER TABLE pm.projects DROP CONSTRAINT IF EXISTS ck_projects_status_standard;
