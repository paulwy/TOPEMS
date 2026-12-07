-- erp 空壳表下线（ERP-CORE-ERP-MATERIALS-DROP）
-- 背景：erp.core_erp_materials 是 20260725000000 批量建表时的骨架表，只建了 id，后续从未扩列；
--       权威物料表是 erp.materials，代码侧只剩一处注释（已改指 erp.materials）。
-- 实测（2026-12-07，生产只读）：0 行、仅 id+deleted_at 两列、无入向外键、无视图依赖、无 pg_proc 引用；
--       本地 dev 同为 0 行。删除会连带删掉 RLS 策略 erp_allow_all_core_erp_materials。
-- 幂等：IF EXISTS，可重复执行。

-- destructive-gate: allow
-- destructive-kind: DROP TABLE
-- destructive-reason: 删除 erp 骨架空壳表 core_erp_materials（生产与本地均 0 行、仅 id+deleted_at、无入向外键、代码零引用，权威表为 erp.materials）
-- destructive-owner: erp
-- destructive-ticket: ERP-CORE-ERP-MATERIALS-DROP
-- destructive-expires: 2027-05-31
-- destructive-rows-at-review: 0
-- destructive-backup: 0 行无数据可备；DDL 可回滚，见文档回滚段

DROP TABLE IF EXISTS erp.core_erp_materials;
