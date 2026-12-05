#!/bin/bash
# =====================================================================
# switch-db-env.sh — 生产 launchd 单元的数据库环境切换（prod / dev）
# =====================================================================
# 为什么要有这个脚本（2026-12-05 事故）：
#   有人为了往 dev 灌种子数据，直接 plutil 改了
#   ~/Library/LaunchAgents/com.topems.server.plist 的 DATABASE_URL / MIGRATE_URL，
#   切完没切回。之后一次 install-release 只做 kickstart -k（不重读 plist），
#   新进程静默继承了 dev 库：全站登录报 "user not found"，而 / 与 /health 仍 200，
#   55 分钟内外部完全看不出。手工改 plist 是这条链上最危险的一步，必须收口成脚本。
#
# 用法：
#   switch-db-env.sh prod                 # 切回生产（默认动作）
#   switch-db-env.sh dev --allow-dev      # 切到 dev，必须显式确认
#   switch-db-env.sh prod --dry-run       # 只打印将要写入的 DSN 与备份名
#
# 选项：
#   --plist <path>     默认 ~/Library/LaunchAgents/com.topems.server.plist
#   --label <label>    默认 com.topems.server
#   --no-reload        只改 plist 不重载（一般不要用）
#   --allow-dev        切 dev 的强制开关，防止误切生产
#
# 行为：
#   1) 拿发布锁（与 install-release 互斥）→ 2) 备份 plist（语义化名 + 时间戳）
#   → 3) plutil -replace 两处 DSN（只换库名，用户/口令/主机不变）
#   → 4) bootout + bootstrap（kickstart 不重读 plist）→ 5) 断言进程 env 的库名
#   → 6) 打印当前库名 + 追加 logs/env-switch.log。
#   任一步失败：恢复备份 plist、重载旧配置、退出非 0。
# =====================================================================
set -euo pipefail

REPO="${TOPEMS_REPO:-$HOME/topems}"
PL="${TOPEMS_PLIST:-$HOME/Library/LaunchAgents/com.topems.server.plist}"
LABEL="${TOPEMS_LABEL:-com.topems.server}"
LOCK="$REPO/scripts/release/release-lock.sh"
LOG_DIR="${TOPEMS_LOG_DIR:-$HOME/topems/logs}"

target="prod"
allow_dev=0
dry_run=0
reload=1

while [ $# -gt 0 ]; do
  case "$1" in
    prod|dev) target="$1"; shift ;;
    --allow-dev) allow_dev=1; shift ;;
    --dry-run) dry_run=1; shift ;;
    --no-reload) reload=0; shift ;;
    --plist) PL="$2"; shift 2 ;;
    --label) LABEL="$2"; shift 2 ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

case "$target" in
  prod) db="topems_prod" ;;
  dev)
    db="topems"
    [ "$allow_dev" -eq 1 ] || { echo "拒绝：切 dev 必须带 --allow-dev（生产库会立刻换成 dev，登录将全部失败）" >&2; exit 2; }
    ;;
  *) echo "未知目标: $target" >&2; exit 2 ;;
esac

[ -f "$PL" ] || { echo "plist 不存在: $PL" >&2; exit 2; }

mask_dsn() { printf '%s' "$1" | sed -E 's#://[^@/]*@#://***:***@#'; }

plist_get() {
  plutil -extract "EnvironmentVariables.$1" raw -o - "$PL" 2>/dev/null \
    || /usr/libexec/PlistBuddy -c "Print :EnvironmentVariables:$1" "$PL" 2>/dev/null
}

# 只替换库名：保留 user:pass@host:port 前缀与可能的 ?query
swap_db() {
  local dsn="$1"
  printf '%s' "$dsn" | sed -E "s#^(.*/)[A-Za-z0-9_]+(\\?.*)?\$#\\1${db}\\2#"
}

db_of() {
  local dsn="$1"
  printf '%s' "$dsn" | sed -E 's#^.*/([A-Za-z0-9_]+)(\?.*)?$#\1#'
}

cur_db="$(plist_get DATABASE_URL || true)"
cur_mig="$(plist_get MIGRATE_URL || true)"
[ -n "$cur_db" ] || { echo "plist 里取不到 DATABASE_URL: $PL" >&2; exit 2; }
[ -n "$cur_mig" ] || cur_mig="$cur_db"

new_db="$(swap_db "$cur_db")"
new_mig="$(swap_db "$cur_mig")"

echo "plist      : $PL"
echo "当前 DATABASE_URL 库: $(db_of "$cur_db") → 目标: $(db_of "$new_db")"
echo "当前 MIGRATE_URL 库 : $(db_of "$cur_mig") → 目标: $(db_of "$new_mig")"
if [ "$(db_of "$cur_db")" = "$db" ]; then
  echo "已是 ${db}，无需切换（仍会重载一次以确保进程 env 一致）"
fi

if [ "$dry_run" -eq 1 ]; then
  echo "[dry-run] 备份将写入: $PL.bak-pre-${target}-$(date +%Y%m%d-%H%M)"
  echo "[dry-run] DATABASE_URL=$(mask_dsn "$new_db")"
  echo "[dry-run] 不做写入、不重载"
  exit 0
fi

[ -x "$LOCK" ] || { echo "缺发布锁脚本: $LOCK" >&2; exit 2; }
bash "$LOCK" acquire "switch-db-env $target" --pid $$ || exit 3

bak="$PL.bak-pre-${target}-$(date +%Y%m%d-%H%M)"
restore() {
  echo "!! 失败，恢复 $bak" >&2
  cp -p "$bak" "$PL" 2>/dev/null || true
  if [ "$reload" -eq 1 ]; then
    launchctl bootout "gui/$(id -u)/$LABEL" >/dev/null 2>&1 || true
    launchctl bootstrap "gui/$(id -u)" "$PL" >/dev/null 2>&1 || true
  fi
}
trap restore EXIT

cp -p "$PL" "$bak"
echo "已备份: $bak"

plutil -replace "EnvironmentVariables.DATABASE_URL" -string "$new_db" "$PL"
plutil -replace "EnvironmentVariables.MIGRATE_URL" -string "$new_mig" "$PL"
plutil -lint "$PL" >/dev/null || { echo "plist 语法非法" >&2; exit 1; }

if [ "$reload" -eq 1 ]; then
  # kickstart -k 只重启进程、不重读 plist；切 env 必须 bootout + bootstrap。
  launchctl bootout "gui/$(id -u)/$LABEL" >/dev/null 2>&1 || true
  launchctl bootstrap "gui/$(id -u)" "$PL"
  launchctl kickstart -k "gui/$(id -u)/$LABEL" >/dev/null 2>&1 || true
fi

# 断言：进程 env 的库名必须是目标库
proc_dsn=""
n=0
while [ "$n" -lt 15 ]; do
  pid="$(pgrep -f "$REPO/bin/topems-server" | head -1 || true)"
  if [ -n "$pid" ]; then
    proc_dsn="$(ps eww "$pid" 2>/dev/null | tr ' ' '\n' | sed -n 's#^DATABASE_URL=##p' | head -1)"
  fi
  [ -n "$proc_dsn" ] && break
  n=$((n+1)); sleep 2
done

proc_db="$(db_of "${proc_dsn:-}")"
if [ "$proc_db" != "$db" ]; then
  echo "断言失败：进程 DATABASE_URL 库=${proc_db:-未取到}，期望 $db" >&2
  exit 1
fi

trap - EXIT
echo "切换完成：进程与 plist 均为 $db"

mkdir -p "$LOG_DIR"
printf '%s switch-db-env %s → %s plist=%s proc_db=%s\n' \
  "$(date '+%Y-%m-%d %H:%M:%S')" "$(db_of "$cur_db")" "$db" "$PL" "$proc_db" \
  >> "$LOG_DIR/env-switch.log"

cat <<EOF

RELEASES.md 建议追加（手抄）：
- $(date '+%Y-%m-%d %H:%M') 数据库环境切换：$(db_of "$cur_db") → ${db}（switch-db-env.sh，备份 ${bak}）
EOF

bash "$LOCK" release --pid $$ >/dev/null 2>&1 || true
