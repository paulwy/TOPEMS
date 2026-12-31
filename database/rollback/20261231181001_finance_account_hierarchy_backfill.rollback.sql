-- 回滚 20261231181001_finance_account_hierarchy_backfill
--
-- 从迁移同事务创建的 archive 快照，按 account_id 精确恢复 parent_id / parent_code / level
-- 为迁移前旧值（含迁移前已存在 parent_id 的行）。
--
-- 注意：
--   * 备份只含迁移时未软删的科目；迁移之后新建的科目不在快照内，INNER JOIN 不会改动它们；
--   * 备份表 archive.finance_account_hierarchy_backfill_20261231181001 默认保留供审计，
--     确认无需回滚后由 DBA 自行 DROP，本脚本不删除备份；
--   * 若回填后人工调整过层级，本回滚会按快照把这些行一并恢复到迁移前状态，执行前请先备份。
--
-- 事务：由 scripts/migration/apply-forward.sh 单事务执行；本文件不含 BEGIN/COMMIT。

SET LOCAL search_path = pg_catalog, public, pg_temp;

-- 回滚同样是跨租户恢复：启用 rls_tenant_isolation 策略内置的 app.rls_system 系统通道，
-- 使普通迁移角色也能按 archive 快照恢复全部租户行；SET LOCAL 事务结束自动复位。
SET LOCAL app.rls_system = 'on';

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 回滚科目层级回填，按 archive 快照把 parent_id/parent_code/level 恢复为迁移前旧值
-- destructive-owner: finance
-- destructive-ticket: FINANCE-ACCT-HIER-20261229
-- destructive-expires: 2027-06-20
-- destructive-max-rows: 10000
-- destructive-backup: archive.finance_account_hierarchy_backfill_20261231181001（迁移时全量快照，回滚数据源，回滚后保留）
UPDATE finance.core_finance_accounts
   SET parent_id = b.old_parent_id,
       parent_code = b.old_parent_code,
       level = b.old_level,
       updated_at = now()
  FROM archive.finance_account_hierarchy_backfill_20261231181001 b
 WHERE finance.core_finance_accounts.id = b.account_id;
