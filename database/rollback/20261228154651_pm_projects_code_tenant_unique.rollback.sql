-- 回滚：pm.projects 项目编号唯一键租户化（20261228154651）
--
-- 仅撤销本迁移：删除租户内部分唯一索引 ux_projects_tenant_code_active，
-- 恢复 20261221205000 第 6 段的全局「仅活跃行」部分唯一索引
-- ux_projects_4b74f7_active ON pm.projects (code) WHERE deleted_at IS NULL。
--
-- 注意：
--   1) 若租户化期间已产生「跨租户相同 code」的活跃项目，重建全局唯一索引会因重复键失败，
--      需先合并或改写跨租户同号项目后再执行本回滚。
--   2) 本回滚不恢复更早的全量 projects_code_key 约束 / idx_projects_code_unique
--      （那两个对象由 20261221205000、20261221205001 管理；正常前向路径下在本迁移之前已删除）。
--   3) 本文件不含 BEGIN/COMMIT/ROLLBACK，由回滚执行器在事务内包裹。

SET lock_timeout = '10s';
SET statement_timeout = '120s';

DROP INDEX IF EXISTS pm.ux_projects_tenant_code_active;

CREATE UNIQUE INDEX IF NOT EXISTS ux_projects_4b74f7_active
    ON pm.projects (code)
    WHERE deleted_at IS NULL;
