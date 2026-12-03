#!/usr/bin/env bash
# 重新生成 fixtures/full_schema_contract.sql（CI 的 runtime SQL contract 门禁用来建库的基线快照）
#
# 为什么要有这个脚本：这份 fixture 以前是「2026-10-15 某次 pg_dump」扔进仓库、谁生成的没登记，
# 之后各模块持续加表，基线越来越落后，门禁把所有新表都判成 42P01（relation does not exist）。
# 现在把生成口径固化：schema-only、不带走属主/权限/注释、排除回收站与测试 schema、
# 清掉 pg17+ 才有的 SET / psql 的 \restrict 指令（CI 用 pg16，会因未知 GUC 直接失败）。
#
# 用法：
#   bash scripts/db/refresh-schema-fixture.sh                       # 用 .env 里的 MIGRATE_URL
#   DATABASE_URL=postgresql://... bash scripts/db/refresh-schema-fixture.sh
#   OUT=/tmp/x.sql bash scripts/db/refresh-schema-fixture.sh        # 不覆盖仓库文件，先看 diff
#
# 生成后建议（CI 等价用法）：
#   createdb topems_fixture_check && psql -v ON_ERROR_STOP=1 -q -f fixtures/full_schema_contract.sql topems_fixture_check
#   python3 scripts/dev/check-runtime-sql-contract.py --all --db-url postgresql:///topems_fixture_check
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT" || exit 1

OUT="${OUT:-$ROOT/fixtures/full_schema_contract.sql}"

if [ -z "${DATABASE_URL:-}" ]; then
  if [ ! -f .env ]; then
    echo "[fixture] 缺少 .env，且未设置 DATABASE_URL" >&2
    exit 1
  fi
  DATABASE_URL="$(grep -E '^MIGRATE_URL=' .env | head -1 | cut -d= -f2- | tr -d '"')"
fi
if [ -z "$DATABASE_URL" ]; then
  echo "[fixture] MIGRATE_URL / DATABASE_URL 为空" >&2
  exit 1
fi

command -v pg_dump >/dev/null || { echo "[fixture] 需要 pg_dump" >&2; exit 1; }

TMP="$(mktemp)"
trap 'rm -f "$TMP"' EXIT

# pg_dump 会连库读 catalog；用只读事务避免副作用
PGOPTIONS='-c default_transaction_read_only=on' pg_dump "$DATABASE_URL" \
  --schema-only --no-owner --no-privileges --no-comments \
  --exclude-schema=archive \
  --exclude-schema=_sqlx_test \
  --exclude-schema=pg_catalog \
  --exclude-schema=information_schema \
  > "$TMP"

{
  echo '--'
  echo '-- TOPEMS schema contract fixture（由 scripts/db/refresh-schema-fixture.sh 生成，勿手改）'
  echo "-- 生成时间: $(date '+%Y-%m-%d %H:%M:%S %z')"
  echo "-- 来源: $(pg_dump --version)"
  echo '-- 口径: schema-only / 无属主 / 无权限 / 无注释 / 排除 archive 与 _sqlx_test'
  echo '--'
  echo
  grep -vE '^\\(un)?restrict' "$TMP" \
    | grep -vE '^SET transaction_timeout' \
    | grep -vE '^-- Dumped (from|by) ' \
    | awk '
        # CI 用 pgvector/pgvector:pg16 官方镜像起库：只有 contrib + vector，
        # 没有 postgis；本地库装了 postgis/pg_trgm/btree_gin/pg_stat_statements，
        # 但 schema 并没有依赖它们的类型或操作符类，所以这几条 CREATE EXTENSION
        # 连注释块一起剔掉，保证 fixture 能导入任意 pg16 + vector 环境。
        /^-- Name: (btree_gin|pg_stat_statements|pg_trgm|postgis); Type: EXTENSION/ { skip = 1; next }
        skip && /^CREATE EXTENSION IF NOT EXISTS "?(btree_gin|pg_stat_statements|pg_trgm|postgis)"? / { skip = 0; next }
        skip { next }
        { print }
      ' \
    | grep -vE '^--$' \
    | cat -s
} > "$OUT.tmp"

mv "$OUT.tmp" "$OUT"

echo "[fixture] 已写入 $OUT"
echo "[fixture] 行数: $(wc -l < "$OUT" | tr -d ' ')"
echo "[fixture] schema 数: $(grep -cE '^CREATE SCHEMA' "$OUT" || true)"
echo "[fixture] 表数: $(grep -cE '^CREATE TABLE' "$OUT" || true)"
