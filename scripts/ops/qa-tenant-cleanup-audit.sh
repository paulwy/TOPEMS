#!/usr/bin/env bash
# 只读审计：按租户统计每张业务表的“总行 / 活动行 / 软删除行 / 前缀命中行”。
# 用于清理前基线、清理后复核，以及判断 count(*) 是否包含 deleted_at 行。
#
# 用法：
#   DATABASE_URL='postgres://...' scripts/ops/qa-tenant-cleanup-audit.sh \
#     --tenant-id <uuid> --prefix QA26- --out artifacts/qa-2026-12/tenant-audit.csv
#
# 约束：只执行 SELECT；建议同时加 PGOPTIONS='-cdefault_transaction_read_only=on'。
set -euo pipefail

TENANT_ID=""
PREFIX=""
DSN="${DATABASE_URL:-}"
OUT=""
INCLUDE_EMPTY=false

usage() {
  cat <<'EOF'
用法: qa-tenant-cleanup-audit.sh --tenant-id <uuid> [--prefix <业务前缀>] [--dsn <DSN>] [--out <csv>]

  --tenant-id  必填，租户 UUID
  --prefix     可选，单据/数据前缀，如 QA26-；为空时 prefix_rows 恒为 0
  --dsn        可选，默认取 DATABASE_URL
  --out        可选，CSV 输出路径；默认 stdout
  --all        可选，包含 0 行表；默认只输出有数据的表

输出列: schema,table,total_rows,active_rows,soft_deleted_rows,prefix_rows
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --tenant-id) TENANT_ID="${2:-}"; shift 2 ;;
    --prefix)    PREFIX="${2:-}"; shift 2 ;;
    --dsn)       DSN="${2:-}"; shift 2 ;;
    --out)       OUT="${2:-}"; shift 2 ;;
    --all)       INCLUDE_EMPTY=true; shift ;;
    -h|--help)   usage; exit 0 ;;
    *) echo "未知参数: $1" >&2; usage >&2; exit 2 ;;
  esac
done

if [[ -z "$TENANT_ID" ]]; then
  echo "缺少 --tenant-id" >&2; usage >&2; exit 2
fi
if [[ -z "$DSN" ]]; then
  echo "缺少 DSN：请传 --dsn 或设置 DATABASE_URL" >&2; exit 2
fi
if ! command -v psql >/dev/null 2>&1; then
  echo "找不到 psql" >&2; exit 2
fi

run() {
  PGOPTIONS='-cdefault_transaction_read_only=on' \
  psql "$DSN" -X -q -v ON_ERROR_STOP=1 \
    -v tenant_id="$TENANT_ID" -v prefix="$PREFIX" -f - <<'SQL'
\pset pager off
\pset format csv
\pset tuples_only on
SET app.rls_system = 'on';

\echo schema,table,total_rows,active_rows,soft_deleted_rows,prefix_rows

SELECT format(
  'SELECT %L, %L, count(*) AS total_rows, '
  'count(*) FILTER (WHERE %s) AS active_rows, '
  'count(*) FILTER (WHERE %s) AS soft_deleted_rows, '
  'count(*) FILTER (WHERE %s) AS prefix_rows '
  'FROM %I.%I t WHERE t.tenant_id = %L',
  c.table_schema,
  c.table_name,
  CASE WHEN bool_or(c.column_name = 'deleted_at')
       THEN 't.deleted_at IS NULL' ELSE 'true' END,
  CASE WHEN bool_or(c.column_name = 'deleted_at')
       THEN 't.deleted_at IS NOT NULL' ELSE 'false' END,
  CASE WHEN :'prefix' = '' THEN 'false'
       ELSE format('(t)::text ILIKE %L', '%' || :'prefix' || '%') END,
  c.table_schema,
  c.table_name,
  :'tenant_id'
)
FROM information_schema.columns c
JOIN information_schema.tables tb
  ON tb.table_schema = c.table_schema AND tb.table_name = c.table_name
WHERE tb.table_type = 'BASE TABLE'
  AND c.table_schema NOT IN ('pg_catalog', 'information_schema')
  AND EXISTS (
    SELECT 1 FROM information_schema.columns t
    WHERE t.table_schema = c.table_schema
      AND t.table_name = c.table_name
      AND t.column_name = 'tenant_id'
  )
GROUP BY c.table_schema, c.table_name
ORDER BY c.table_schema, c.table_name
\gexec
SQL
}

filter_rows() {
  if [[ "$INCLUDE_EMPTY" == "true" ]]; then
    cat
  else
    awk -F, 'NR == 1 || $3 != 0'
  fi
}

if [[ -n "$OUT" ]]; then
  mkdir -p "$(dirname "$OUT")"
  tmp="${OUT}.tmp.$$"
  trap 'rm -f "$tmp"' EXIT
  run > "$tmp"
  filter_rows < "$tmp" > "$OUT"
  rm -f "$tmp"
  trap - EXIT
  if [[ "$INCLUDE_EMPTY" == "true" ]]; then label="张表"; else label="张有数据表"; fi
  echo "已写入 ${OUT}（$(($(wc -l < "$OUT") - 1)) ${label}）" >&2
else
  run | filter_rows
fi
