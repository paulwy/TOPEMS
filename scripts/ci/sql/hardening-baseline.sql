-- 数据层硬化基线/终态核对（只读）。
-- 用法：开窗前与收窗后各跑一次，两次结果贴进变更单对比。
--   psql "$PROD_URL" -f scripts/ci/sql/hardening-baseline.sql
-- 期望值见 docs/ops/data-layer-hardening-window-2026-12-19.md 第 5 节。

\pset pager off

-- 扩展自带对象（pg_depend.deptype='e'）一律不计入任何指标：
-- 它们的结构由扩展自己管理，既不是本仓库的硬化债务，也没法通过迁移修掉。
-- 2026-12-29 实证：float8_amount_cols 读到 2，逐一定位后是 public.pg_stat_statements
-- 的 total_exec_time / total_plan_time（列名命中 ^total，语义却是毫秒耗时），
-- 属「指标口径把扩展对象当业务列」的假读数，不是金额列漏改。
SELECT 'updated_at_triggers' AS metric, count(*)::text AS value
  FROM pg_trigger
 WHERE NOT tgisinternal AND tgname LIKE '%updated_at%'
   AND tgrelid NOT IN (SELECT d.objid FROM pg_depend d
                        WHERE d.classid = 'pg_class'::regclass AND d.deptype = 'e')
UNION ALL
SELECT 'not_valid_constraints', count(*)::text FROM pg_constraint
 WHERE NOT convalidated
   AND conrelid NOT IN (SELECT d.objid FROM pg_depend d
                         WHERE d.classid = 'pg_class'::regclass AND d.deptype = 'e')
UNION ALL
SELECT 'tenant_id_defaults', count(*)::text FROM information_schema.columns
 WHERE column_name = 'tenant_id' AND column_default IS NOT NULL
UNION ALL
SELECT 'invalid_indexes', count(*)::text FROM pg_index WHERE NOT indisvalid
UNION ALL
SELECT 'duplicate_index_groups', (
  -- 同表 + 同列 + 同 opclass + 同 collation + 同 ASC/DESC·NULLS 次序 + 同表达式 + 同谓词才算重复。
  -- 三类同列索引不算冗余，必须保留：
  --   1) 谓词不同：如 (tenant_id, created_at) WHERE status='pending' 与全量索引服务不同查询；
  --   2) opclass/collation 不同：如 text_pattern_ops 前缀匹配与默认 btree 排序；
  --   3) indoption 不同：如 (tenant_id ASC) 与 (tenant_id DESC NULLS LAST)。
  -- 无效索引（构建失败的并发索引）不计入本指标：它们不是「重复」，由 invalid_indexes 单独盯。
  SELECT count(*)::text FROM (
    SELECT i.indrelid, i.indkey, i.indclass, i.indcollation, i.indoption, i.indpred, i.indexprs
      FROM pg_index i
      JOIN pg_class c ON c.oid = i.indrelid
      JOIN pg_namespace n ON n.oid = c.relnamespace
     WHERE n.nspname NOT LIKE 'archive%'
       AND i.indisvalid
     GROUP BY i.indrelid, i.indkey, i.indclass, i.indcollation, i.indoption, i.indpred, i.indexprs
    HAVING count(*) > 1
  ) s)
UNION ALL
SELECT 'float8_amount_cols', count(*)::text FROM information_schema.columns col
 WHERE col.table_schema NOT IN ('archive', 'pg_catalog', 'information_schema')
   AND col.data_type = 'double precision'
   AND col.column_name ~ '(amount|price|cost|value|total)'
   -- 同上的扩展对象排除，按「schema+表名」对回 pg_class，避免把扩展列算成业务金额列。
   AND NOT EXISTS (
         SELECT 1 FROM pg_class c
           JOIN pg_namespace n ON n.oid = c.relnamespace
          WHERE n.nspname = col.table_schema AND c.relname = col.table_name
            AND EXISTS (SELECT 1 FROM pg_depend d
                         WHERE d.classid = 'pg_class'::regclass
                           AND d.objid = c.oid AND d.deptype = 'e'))
UNION ALL
SELECT 'str_to_array_checks', count(*)::text FROM pg_constraint
 WHERE contype = 'c' AND pg_get_constraintdef(oid) LIKE '%string_to_array%'
UNION ALL
SELECT 'dict_types_platform', count(*)::text FROM public.core_dict_types
 WHERE tenant_id = '00000000-0000-0000-0000-000000000000'
UNION ALL
SELECT 'dict_items_platform', count(*)::text FROM public.core_dict_items
 WHERE tenant_id = '00000000-0000-0000-0000-000000000000'
UNION ALL
SELECT 'dict_provisioning_fn', count(*)::text FROM pg_proc
 WHERE proname = 'fn_seed_tenant_dicts'
UNION ALL
SELECT 'hardening_ledger_rows', count(*)::text FROM _sqlx_migrations
 -- 硬化 5 笔的现行版本号（2026-12-21 因插队判序改号）；同时认 2026-12-19 的旧号，
 -- 便于在按旧号登记的演练库（topems_pre 走 apply-forward 会写账本）上核对。
 -- 0 只在「该批次没写进账本」时才合法：dev 是用 psql 手工执行这段 SQL 的，
 -- _sqlx_migrations 里没有这 5 行，所以 dev 读到 0 属预期（见窗口文档第 5 节）。
 -- 批次已登记过的库（生产）读到 0 视为失败：账本行缺失或又改了号。
 WHERE version IN (20261221205000, 20261221205001, 20261221205002,
                   20261221205003, 20261221205004,
                   20261219124107, 20261219124108, 20261219124109,
                   20261219124110, 20261219124111)
UNION ALL
SELECT 'demo_po_rows', (
  SELECT count(*)::text FROM scm.purchase_orders
   WHERE deleted_at IS NULL AND (po_no LIKE 'PO-INB-T57-%' OR po_no = 'PO-DEMO-T60'))
ORDER BY 1;
