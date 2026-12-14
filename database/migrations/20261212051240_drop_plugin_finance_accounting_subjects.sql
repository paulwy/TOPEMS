-- plugin_finance 影子副本下线（PLUGIN-FINANCE-ACCOUNTING-SUBJECTS-DROP）
-- 背景：plugin_finance.accounting_subjects 是 finance.accounting_subjects 的历史影子副本（14 列同构）。
--       运行时唯一 TABLE 常量指向 finance.accounting_subjects（svc/finance/src/modules/accounting_subjects.rs），
--       全仓 plugin_finance. 只出现在注释与 lib/shared-boundary 的示例字符串（本 PR 已改用活表）。
-- 实测（2026-12-11，生产与本地只读）：两库均 0 行、无入向外键、无视图/物化视图依赖、无 pg_proc 引用；
--       表上仅一条 rls_tenant_isolation 策略，随表删除。plugin_finance schema 删后为空
--       （该 schema 下另一 6 张表已在 2026-11-30 那轮归档）。
-- 同 PR 已改：lib/shared-boundary 示例改用 finance.accounting_subjects、
--       scripts/db/rls-app-grants.sql 去掉失效的 plugin_* 段、bootstrap_schemas.sql 去掉该 schema、
--       归档登记件与迁移台账/校验和/RLS 期望快照同步。
-- 幂等：IF EXISTS，可重复执行。

-- destructive-gate: allow
-- destructive-kind: DROP TABLE
-- destructive-reason: 删除 finance.accounting_subjects 的影子副本 plugin_finance.accounting_subjects（两库 0 行、14 列同构、无入向外键/视图/函数依赖、运行时零引用）
-- destructive-owner: finance
-- destructive-ticket: PLUGIN-FINANCE-ACCOUNTING-SUBJECTS-DROP
-- destructive-expires: 2027-05-31
-- destructive-rows-at-review: 0
-- destructive-backup: 0 行无数据可备；DDL 见施工单回滚段（CREATE TABLE + 4 索引 + 1 策略）

DROP TABLE IF EXISTS plugin_finance.accounting_subjects;

-- schema 删后为空，一并下线。不带 CASCADE：万一还有对象存在会报错，而不是被连带删掉。
DROP SCHEMA IF EXISTS plugin_finance;
