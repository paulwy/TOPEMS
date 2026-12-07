-- erp 旧库手工遗留表下线（C 组收口 · ERP-LEGACY-REPAIR-DROP）
-- 背景：erp.repair_steps / erp.repair_workflows 只存在于本地 dev 库（手工建表，仓库从无对应迁移），
--       生产库从未存在；erp 质量闭环的修复流实际落在内存 OnceLock
--       （svc/erp/src/modules/master_data_quality_loop.rs:981「不具备落库修复能力」），
--       全仓 svc/lib/apps 无任何 SQL 读写这两张表。
-- 现状：本地两表各 0 行，唯一依赖是 repair_steps.workflow_id -> repair_workflows 外键，先子后父即可。
-- 执行记录：2026-12-07 本地 dev 库已以表 owner（air）身份完成 DROP（0 行）；
--       本迁移在本地、生产、CI drill 均为幂等 no-op，作用是把处置落入版本账本，
--       避免 check-rls-policy-snapshot 继续把这 2 张表当成「dev 超前迁移」。
-- 注意：历史手工表的 owner 是建表用户，不是迁移角色；若哪天从旧 dump 恢复后再跑本迁移，
--       需以表 owner 身份执行（否则报 must be owner of table）。
-- 幂等：IF EXISTS，可重复执行。

-- destructive-gate: allow
-- destructive-kind: DROP TABLE
-- destructive-reason: 删除 erp 旧库手工遗留的 repair_steps（本地 0 行、生产不存在、代码零引用，修复流走内存存储）
-- destructive-owner: erp
-- destructive-ticket: ERP-LEGACY-REPAIR-DROP
-- destructive-expires: 2027-05-31
-- destructive-rows-at-review: 0
-- destructive-backup: 生产不存在无需备份；本地 0 行，无数据可备（纯结构遗留对象，仓库无迁移可追溯）
DROP TABLE IF EXISTS erp.repair_steps;

-- destructive-gate: allow
-- destructive-kind: DROP TABLE
-- destructive-reason: 删除 erp 旧库手工遗留的 repair_workflows（本地 0 行、生产不存在、代码零引用，修复流走内存存储）
-- destructive-owner: erp
-- destructive-ticket: ERP-LEGACY-REPAIR-DROP
-- destructive-expires: 2027-05-31
-- destructive-rows-at-review: 0
-- destructive-backup: 生产不存在无需备份；本地 0 行，无数据可备（纯结构遗留对象，仓库无迁移可追溯）
DROP TABLE IF EXISTS erp.repair_workflows;
