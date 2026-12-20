#!/usr/bin/env bash
# 连库基线批：4 项需要真实数据库的检查（只读 SELECT）。
# 用法：TOPEMS_AUDIT_DSN='postgres://ro_user@host:5432/topems_prod?sslmode=require' \
#         bash scripts/baseline/run-db-gates.sh
#
# 安全约定（重要）：
#   1. 只用只读账号（GRANT SELECT），脚本本身只发 SELECT；
#   2. audit-resource-read-gaps.py 的 --probe 会往 core_permissions 写探针行再删掉，
#      生产库一律禁止 --probe，本脚本不调用它；
#   3. 目标是生产库时必须显式确认：TOPEMS_DB_TARGET=prod TOPEMS_DB_ALLOW_PROD=1，
#      否则整批跳过，避免误连。
set -u
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

DSN="${1:-${TOPEMS_AUDIT_DSN:-}}"
TARGET="${TOPEMS_DB_TARGET:-local}"

baseline_init db-gates

if ! command -v psql >/dev/null 2>&1; then
  baseline_skip db-gates '本机没有 psql 客户端'
  baseline_finish
  exit $?
fi

if [ -z "$DSN" ]; then
  baseline_skip db-gates '未提供 TOPEMS_AUDIT_DSN（或第一个参数）'
  baseline_finish
  exit $?
fi

if [ "$TARGET" = prod ] && [ "${TOPEMS_DB_ALLOW_PROD:-0}" != 1 ]; then
  baseline_skip db-gates '目标标为 prod 但未设 TOPEMS_DB_ALLOW_PROD=1'
  baseline_finish
  exit $?
fi

printf '[baseline] 连库检查 target=%s（只读 SELECT）\n' "$TARGET"

baseline_run db-01-shadow-copies node scripts/check-shadow-copies.mjs --gate --dsn "$DSN"
baseline_run db-02-perm-usage    python3 scripts/audit-permission-usage.py --dsn "$DSN"
baseline_run db-03-fe-perm-codes env TOPEMS_AUDIT_DSN="$DSN" node scripts/audit-fe-permission-codes.mjs
baseline_run db-04-read-gaps     python3 scripts/audit-resource-read-gaps.py --gate --dsn "$DSN"

baseline_finish
