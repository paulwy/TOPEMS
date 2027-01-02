-- pm_projects_code_tenant_unique：pm.projects 项目编号唯一键由「全局 code」收敛为「租户内 (tenant_id, code)，仅活跃行」
--
-- 背景：多租户共用 pm.projects。历史上 code 上的唯一对象都不含 tenant_id：
--   * projects_code_key（早期 UNIQUE CONSTRAINT，见 pg_constraint contype='u'）
--   * idx_projects_code_unique（20261027100000 / 20261121130000 建的全量唯一索引）
--   * ux_projects_4b74f7_active（20261221205000 第 6 段建的全局「仅活跃行」部分唯一索引）
-- 它们导致不同租户不能使用相同项目编号，创建接口返回 409「项目代码已存在」
-- （多租户环境批量录入时实测，只能给编号加租户前缀绕过）。
-- 本迁移把唯一键租户化，并与 svc/pm/src/modules/project.rs 创建语句的
-- ON CONFLICT (tenant_id, code) WHERE deleted_at IS NULL 对齐；
-- 若索引与冲突目标不匹配，Postgres 会在规划期报 42P10，故迁移与代码须同批发布（先迁移后部署应用）。
--
-- 存量安全：上述任一历史唯一对象都保证「活跃行 code 全局唯一」，因此活跃行
--   (tenant_id, code) 必然唯一，创建租户内部分唯一索引不会因重复而失败；软删行被
--   WHERE deleted_at IS NULL 排除，编号在软删后可复用（与 20261221205000 第 6 段口径一致）。
--   仅当某环境曾手工删除全部 code 唯一对象且存在重复活跃行时，CREATE INDEX 才会失败，
--   此时迁移整体回滚、不损坏数据，需先按 (tenant_id, code) 查重合并后重跑。
--
-- 幂等：所有 DROP 均带 IF EXISTS、CREATE INDEX 带 IF NOT EXISTS，可安全重放；
--   对「旧约束形态 / 全量索引形态 / 硬化后部分索引形态」三类历史环境逐个兜底清理。
-- 事务：本文件不含 BEGIN/COMMIT/ROLLBACK，由 apply-forward 外层 --single-transaction 包裹。
-- 回滚：database/rollback/20270102081600_pm_projects_code_tenant_unique.rollback.sql
--   （恢复 ux_projects_4b74f7_active 全局部分唯一索引；若回滚期间已产生跨租户同号活跃行，重建会失败，需先合并）。

-- 1) 移除历史上同语义的全局 code 唯一对象（不同环境停留在不同迁移时点，逐个 IF EXISTS 兜底）。
--    先删两个索引名（含 20261221205000/001 已处理过的对象，正常前向路径下此处为 NOTICE 跳过）。
DROP INDEX IF EXISTS pm.idx_projects_code_unique;
DROP INDEX IF EXISTS pm.ux_projects_4b74f7_active;
--    projects_code_key 早期是 UNIQUE CONSTRAINT，其支撑索引与约束同名：
--    DROP CONSTRAINT 会连带删除支撑索引；再 DROP INDEX IF EXISTS 兜底「它只是独立唯一索引」的环境。
ALTER TABLE pm.projects DROP CONSTRAINT IF EXISTS projects_code_key;
DROP INDEX IF EXISTS pm.projects_code_key;

-- 2) 租户内、仅活跃行唯一：同一租户内项目编号不可重复，跨租户允许使用相同编号。
CREATE UNIQUE INDEX IF NOT EXISTS ux_projects_tenant_code_active
    ON pm.projects (tenant_id, code)
    WHERE deleted_at IS NULL;
