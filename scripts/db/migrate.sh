#!/usr/bin/env bash
# 数据库迁移唯一入口（包装 scripts/db/apply-pending.sh）
#
# 为什么不把 `sqlx migrate run` 当入口：生产账本里有 2 条已应用迁移的 checksum
# 与仓库文件不一致（20260831191000、20261207120000），sqlx 的 checksum 校验会让
# 整批 pending 直接中止；apply-pending.sh 按「账本版本 vs 文件版本」判定 pending，
# 不校 checksum，逐文件事务、成功才记账，是本项目生产迁移的唯一正确路径。
#
# 用法:
#   scripts/db/migrate.sh plan    [--db topems_prod] [--only <version>]
#   scripts/db/migrate.sh dry-run [--db topems_prod] [--only <version>]
#   scripts/db/migrate.sh apply   [--db topems_prod] [--only <version>] [--limit <n>]
#
# DSN 解析顺序: --dsn > $MIGRATE_URL > 仓库 .env 的 MIGRATE_URL >
#   本地 socket peer（postgres:///<db>?host=/tmp，需以数据库超级用户所属的
#   操作系统账号运行，例如生产上的 xingzhai）。
# 前置校验: 连接身份必须是 superuser（或对象属主），否则 apply-pending 会因
#   「must be owner of table」中途失败。
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

# 生产（xingzhai-mini）的 psql 只在 Homebrew 前缀里，PATH 里没有
if ! command -v psql >/dev/null 2>&1 && [ -x /opt/homebrew/bin/psql ]; then
    PATH="/opt/homebrew/bin:${PATH}"
    export PATH
fi
MODE=""
DB="topems_prod"
DSN_OVERRIDE=""
PASS_ARGS=()

usage() {
    sed -n '3,20p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

while [ $# -gt 0 ]; do
    case "$1" in
        plan|dry-run|apply) MODE="$1"; shift ;;
        --db) DB="$2"; shift 2 ;;
        --dsn) DSN_OVERRIDE="$2"; shift 2 ;;
        --only|--from|--limit) PASS_ARGS+=("$1" "$2"); shift 2 ;;
        -h|--help) usage; exit 0 ;;
        *) echo "未知参数: $1" >&2; exit 2 ;;
    esac
done

if [ -z "$MODE" ]; then
    usage >&2
    exit 2
fi

DSN="${DSN_OVERRIDE:-${MIGRATE_URL:-}}"
if [ -z "$DSN" ] && [ -f "$ROOT/.env" ]; then
    DSN="$(grep -m1 '^MIGRATE_URL=' "$ROOT/.env" | cut -d= -f2- || true)"
fi
if [ -z "$DSN" ]; then
    DSN="postgres:///${DB}?host=/tmp"
    echo "[migrate] 未提供 MIGRATE_URL，回落到本地 socket peer: $DSN"
fi

ident="$(psql "$DSN" -Atc "select current_user||'|'||(select rolsuper from pg_roles where rolname=current_user)" 2>/dev/null || true)"
if [ -z "$ident" ]; then
    echo "[migrate] DSN 连接失败: $DSN" >&2
    exit 1
fi
echo "[migrate] 身份: ${ident} db=${DB} mode=${MODE}"

export MIGRATE_URL="$DSN"
if [ ${#PASS_ARGS[@]} -gt 0 ]; then
    exec bash "$ROOT/scripts/db/apply-pending.sh" "$MODE" "${PASS_ARGS[@]}"
else
    exec bash "$ROOT/scripts/db/apply-pending.sh" "$MODE"
fi
