#!/usr/bin/env bash
# 幂等确保压测/门禁用库存在（默认 topems_gate）。
#
# 为什么要有这个脚本：wms 锁行争用 bench 的 DSN 历史默认值曾是 dbname=topems_prod，
# 在门禁里一跑就是 20 并发 × 数万事务直接打生产库（2026-12-07 生产窗口实测把 load
# 顶到 30+，同机接口 p50 从 ~50ms 涨到 1.5–6s）。现在默认改成 topems_gate，
# 但换机/新环境可能没有这个库，所以给一个幂等建库入口，避免有人图省事又改回 prod。
#
# 用法:
#   scripts/ops/ensure-bench-db.sh                # 确保 topems_gate 存在
#   scripts/ops/ensure-bench-db.sh topems_bench   # 指定别的库名
#   TOPEMS_ADMIN_DSN='postgres:///postgres?host=/tmp' \\
#   TOPEMS_BENCH_OWNER=topems_owner scripts/ops/ensure-bench-db.sh
#
# 权限：需要有 CREATEDB 的角色（socket peer 下的本机 superuser 即可）。

set -euo pipefail

DB="${1:-topems_gate}"
OWNER="${TOPEMS_BENCH_OWNER:-topems_owner}"
ADMIN_DSN="${TOPEMS_ADMIN_DSN:-postgres:///postgres?host=/tmp}"

if ! command -v psql >/dev/null 2>&1 && [ -x /opt/homebrew/bin/psql ]; then
    PATH="/opt/homebrew/bin:${PATH}"
    export PATH
fi

case "$DB" in
    topems_prod|*prod*)
        echo "[bench-db] 拒绝：压测/门禁库不能叫 '$DB'，请用 topems_gate 或独立库名" >&2
        exit 2
        ;;
esac

if psql "$ADMIN_DSN" -tAq -c "select 1 from pg_database where datname = '$DB'" | grep -qx 1; then
    echo "[bench-db] 已存在：$DB"
else
    psql "$ADMIN_DSN" -v ON_ERROR_STOP=1 -c "CREATE DATABASE \"$DB\" OWNER \"$OWNER\"" >/dev/null
    echo "[bench-db] 已创建：${DB}（owner=${OWNER}）"
fi

# 让应用角色也能在其中建 schema（bench 的 bench_wms 一次性 schema 用得到；superuser 不受限）
APP_ROLE="${TOPEMS_BENCH_APP_ROLE:-topems_app}"
if psql "$ADMIN_DSN" -tAq -c "select 1 from pg_roles where rolname = '$APP_ROLE'" | grep -qx 1; then
    psql "$ADMIN_DSN" -v ON_ERROR_STOP=1 -c "GRANT CONNECT, CREATE ON DATABASE \"$DB\" TO \"$APP_ROLE\"" >/dev/null
    echo "[bench-db] 已授权：$APP_ROLE CONNECT/CREATE on $DB"
fi
