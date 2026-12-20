-- 数据层硬化基线/终态核对（只读）。
-- 用法：开窗前与收窗后各跑一次，两次结果贴进变更单对比。
--   psql "$PROD_URL" -f scripts/ci/sql/hardening-baseline.sql
-- 期望值见 docs/ops/data-layer-hardening-window-2026-12-19.md 第 5 节。

\pset pager off

SELECT 'updated_at_triggers' AS metric, count(*)::text AS value
  FROM pg_trigger WHERE NOT tgisinternal AND tgname LIKE '%updated_at%'
UNION ALL
SELECT 'not_valid_constraints', count(*)::text FROM pg_constraint WHERE NOT convalidated
UNION ALL
SELECT 'tenant_id_defaults', count(*)::text FROM information_schema.columns
 WHERE column_name = 'tenant_id' AND column_default IS NOT NULL
UNION ALL
SELECT 'invalid_indexes', count(*)::text FROM pg_index WHERE NOT indisvalid
UNION ALL
SELECT 'duplicate_index_groups', (
  SELECT count(*)::text FROM (
    SELECT i.indrelid, i.indkey
      FROM pg_index i
      JOIN pg_class c ON c.oid = i.indrelid
      JOIN pg_namespace n ON n.oid = c.relnamespace
     WHERE n.nspname NOT LIKE 'archive%'
     GROUP BY i.indrelid, i.indkey HAVING count(*) > 1
  ) s)
UNION ALL
SELECT 'float8_amount_cols', count(*)::text FROM information_schema.columns
 WHERE table_schema NOT IN ('archive', 'pg_catalog', 'information_schema')
   AND data_type = 'double precision'
   AND column_name ~ '(amount|price|cost|value|total)'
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
 WHERE version BETWEEN 20261219183322 AND 20261219183330
UNION ALL
SELECT 'demo_po_rows', (
  SELECT count(*)::text FROM scm.purchase_orders
   WHERE deleted_at IS NULL AND (po_no LIKE 'PO-INB-T57-%' OR po_no = 'PO-DEMO-T60'))
ORDER BY 1;
