-- 20261231181001: 回填 finance.core_finance_accounts 科目层级（parent_id / parent_code / level）
--
-- 背景：
--   历史账套科目经 POST /api/finance/accounts 批量导入时，父科目尚未创建（创建顺序与 code
--   层级不一致），而 create_account 不会按 code 前缀自动挂父，导致整批科目的 parent_id 为
--   NULL、parent_code 为 NULL；导入转换又把 4 位一级科目错误标注为 level=4（正确应为 1）。
--   list_accounts 真实使用 parent_id 与 level 作为过滤/建树条件，层级缺失会让科目树与按级
--   查询不完整。本迁移按科目 code 的字符前缀（兼容 4/7/9 位及任意“前缀即父 code”编码）
--   幂等回填，不依赖任何租户/公司标识，对所有租户通用。
--
-- 动作（单事务，由 scripts/migration/apply-forward.sh 执行；本文件不含 BEGIN/COMMIT）：
--   0) 幂等创建 archive schema 与全量快照表：首次执行把迁移前全部未软删科目的
--      id/tenant_id/parent_id/parent_code/level 原样备份；重放时表已存在则跳过，保留首份快照；
--   1) 对 parent_id IS NULL 的未软删科目，按“同租户 + 未软删 + code 严格前缀 + 最长前缀”
--      匹配直接父级，回填 parent_id/parent_code（无匹配父级的孤儿保持 NULL，不强行挂接）；
--   2) 只把「parent_id IS NULL 且 code 长度不超过一级长度（<=4 位）」认作真根，用带防环与
--      深度上限的递归 CTE 重算 level，仅更新 level 与推导值不一致的行（修正 4 位根被误标
--      level=4；已正确的 7/9 位 level 不写）。parent_id 为空但 code 超过一级长度的孤儿
--      （步骤 1 找不到父的明细科目）**不是根**，不参与重算、level 原样保留，只有其数量与
--      「本次将被改写的 level 分布」写进迁移日志（两条只读 SELECT），便于按 archive 快照核对。
--
-- 边界（刻意不做）：
--   * 不写 full_name：应用 create_account 全链路从不维护该列（线上恒为 NULL），不臆造路径分隔符；
--   * 不刷新 haschildren/is_detail/is_leaf：应用创建/删除科目时也不维护这些冗余标志，保持与
--     既有写入路径一致；如需可在后续独立迁移按真实子级统一重算；
--   * 不删除/不重命名任何科目，不改 code/name/account_type/余额等业务列；
--   * 不覆盖迁移前已存在 parent_id 的人工层级（步骤 1 仅处理 parent_id IS NULL；步骤 2 仅在
--     level 不一致时按父链修正 level 这一列）；
--   * 不把孤儿科目当一级：parent_id 为空但 code 比一级码更长的行，按「层级待定」处理，
--     level 保持迁移前的值，不在本迁移里赋 1（避免把 7/9 位明细科目伪造成一级科目）。
--
-- 幂等：备份表 IF NOT EXISTS 只建一次；步骤 1 第二次无 parent_id IS NULL 可挂；步骤 2 因
--   IS DISTINCT FROM 过滤，第二次 0 行更新。可安全重放。
--
-- 回滚：database/rollback/20261231181001_finance_account_hierarchy_backfill.rollback.sql
--   从 archive.finance_account_hierarchy_backfill_20261231181001 按 id 精确恢复旧
--   parent_id/parent_code/level（含迁移前已有 parent_id 的行）；备份表保留供审计，不自动 DROP。
--
-- 影响面：科目为低频配置表；步骤 1 预计更新“有前缀父的明细科目”（典型账套为 7/9 位科目），
--   步骤 2 预计仅修正 4 位一级科目的 level，孤儿科目一律不动。两条 UPDATE 的 destructive-max-rows
--   均为 10000 硬上限，超过则运行时 fail-closed 拒绝（需重新评估并走 --allow-destructive 票据）。

SET LOCAL search_path = pg_catalog, public, pg_temp;

-- 跨租户系统回填：finance.core_finance_accounts 已 ENABLE + FORCE ROW LEVEL SECURITY，
-- 迁移连接（topems_app 等非表 owner、无 BYPASSRLS 角色）在未设置租户上下文时会被策略
-- 过滤成 0 行（静默不更新）。这里启用 rls_tenant_isolation 策略内置的 app.rls_system
-- 系统通道（与 20261208300000 等跨租户回填迁移一致），使备份与两条 UPDATE 覆盖全部租户；
-- SET LOCAL 随本迁移事务提交/回滚自动复位，不影响后续请求会话。
SET LOCAL app.rls_system = 'on';

CREATE SCHEMA IF NOT EXISTS archive;

CREATE TABLE IF NOT EXISTS archive.finance_account_hierarchy_backfill_20261231181001 AS
SELECT
    a.id          AS account_id,
    a.tenant_id   AS tenant_id,
    a.parent_id   AS old_parent_id,
    a.parent_code AS old_parent_code,
    a.level       AS old_level,
    now()         AS backed_up_at
FROM finance.core_finance_accounts a
WHERE a.deleted_at IS NULL;

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 按同租户科目 code 的最长字符前缀回填缺失的直接父级 parent_id/parent_code，仅处理 parent_id 为空的行，可安全重放
-- destructive-owner: finance
-- destructive-ticket: FINANCE-ACCT-HIER-20261229
-- destructive-expires: 2027-06-20
-- destructive-max-rows: 10000
-- destructive-backup: archive.finance_account_hierarchy_backfill_20261231181001（同事务先全量快照未软删科目的旧 parent_id/parent_code/level）
UPDATE finance.core_finance_accounts
   SET parent_id = b.parent_id,
       parent_code = b.parent_code,
       updated_at = now()
  FROM (
        SELECT best.child_id,
               best.parent_id,
               best.parent_code
          FROM (
                SELECT child.id AS child_id,
                       parent.id AS parent_id,
                       parent.code AS parent_code,
                       row_number() OVER (
                           PARTITION BY child.id
                           ORDER BY length(parent.code) DESC, parent.code DESC
                       ) AS rn
                  FROM finance.core_finance_accounts child
                  JOIN finance.core_finance_accounts parent
                    ON parent.tenant_id = child.tenant_id
                   AND parent.deleted_at IS NULL
                   AND parent.code <> child.code
                   AND length(parent.code) < length(child.code)
                   AND left(child.code, length(parent.code)) = parent.code
                 WHERE child.deleted_at IS NULL
                   AND child.parent_id IS NULL
               ) best
         WHERE best.rn = 1
       ) b
 WHERE finance.core_finance_accounts.id = b.child_id;

-- 迁移日志（只读，不改任何列）：步骤 1 找不到父、code 又比一级码更长的孤儿有多少行。
-- 这些行在步骤 2 里被排除在重算之外（level 保持原值），数量随迁移输出留档。
SELECT 'acct_hier.orphan_rows_excluded' AS metric,
       count(*) AS row_count
  FROM finance.core_finance_accounts a
 WHERE a.deleted_at IS NULL
   AND a.parent_id IS NULL
   AND length(a.code) > 4;

-- 迁移日志（只读）：本次将被改写的 level 分布（旧值 → 推导值 → 行数），可按 archive 快照复核。
SELECT d.old_level,
       d.calc_level AS new_level,
       count(*) AS row_count
  FROM (
        WITH RECURSIVE tree AS (
            SELECT root.id,
                   root.tenant_id,
                   root.parent_id,
                   1 AS calc_level,
                   ARRAY[root.id] AS path
              FROM finance.core_finance_accounts root
             WHERE root.deleted_at IS NULL
               AND root.parent_id IS NULL
               -- 真根只认一级码长度：孤儿（code 更长且无父）不是根
               AND length(root.code) <= 4
            UNION ALL
            SELECT child.id,
                   child.tenant_id,
                   child.parent_id,
                   parent_tree.calc_level + 1,
                   parent_tree.path || child.id
              FROM finance.core_finance_accounts child
              JOIN tree parent_tree
                ON child.parent_id = parent_tree.id
             WHERE child.deleted_at IS NULL
               AND parent_tree.calc_level < 100
               AND child.id <> ALL (parent_tree.path)
        )
        SELECT a.id,
               a.level AS old_level,
               t.calc_level
          FROM tree t
          JOIN finance.core_finance_accounts a ON a.id = t.id
         WHERE a.level IS DISTINCT FROM t.calc_level
       ) d
 GROUP BY d.old_level, d.calc_level
 ORDER BY d.old_level, d.calc_level;

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 按回填后的 parent_id 链用带防环递归 CTE 从一级码根（code 长度 <=4）重算 level，孤儿科目不参与，仅更新与推导值不一致的行，幂等
-- destructive-owner: finance
-- destructive-ticket: FINANCE-ACCT-HIER-20261229
-- destructive-expires: 2027-06-20
-- destructive-max-rows: 10000
-- destructive-backup: archive.finance_account_hierarchy_backfill_20261231181001（同事务先全量快照未软删科目的旧 level）
UPDATE finance.core_finance_accounts
   SET level = t.calc_level,
       updated_at = now()
  FROM (
        WITH RECURSIVE tree AS (
            SELECT root.id,
                   root.tenant_id,
                   root.parent_id,
                   1 AS calc_level,
                   ARRAY[root.id] AS path
              FROM finance.core_finance_accounts root
             WHERE root.deleted_at IS NULL
               AND root.parent_id IS NULL
               -- 真根只认一级码长度：孤儿（code 更长且无父）不是根
               AND length(root.code) <= 4
            UNION ALL
            SELECT child.id,
                   child.tenant_id,
                   child.parent_id,
                   parent_tree.calc_level + 1,
                   parent_tree.path || child.id
              FROM finance.core_finance_accounts child
              JOIN tree parent_tree
                ON child.parent_id = parent_tree.id
             WHERE child.deleted_at IS NULL
               AND parent_tree.calc_level < 100
               AND child.id <> ALL (parent_tree.path)
        )
        SELECT id, calc_level
          FROM tree
       ) t
 WHERE finance.core_finance_accounts.id = t.id
   AND finance.core_finance_accounts.level IS DISTINCT FROM t.calc_level;
