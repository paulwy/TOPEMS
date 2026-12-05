#!/bin/bash
# =====================================================================
# assert-prod-dsn.sh — 运行期断言：生产服务连的是 topems_prod
# =====================================================================
# /health 只查进程存活，不查库身份：2026-12-05 那次错库，站点与 /health 全程 200，
# 只有登录报 "user not found"。安装脚本里已有一次断言（install-release.sh），
# 但错库也可能来自「进程重启后 plist 已改、没人重装」——所以需要运行期周期性兜底。
#
# 用法：
#   bash scripts/ops/assert-prod-dsn.sh            # 期望 topems_prod，异常 exit 1
#   bash scripts/ops/assert-prod-dsn.sh --expect topems_prod --quiet
#
# cron（每 10 分钟，异常时写日志并退出非 0，交给现有守望机制告警）：
#   */10 * * * * /bin/bash /Users/xingzhai/topems/scripts/ops/assert-prod-dsn.sh >> /Users/xingzhai/topems/logs/dsn-watch.log 2>&1
#
# 检查三项，任一不符即 FAIL：
#   1) 进程 env 的 DATABASE_URL 库名 == 期望库
#   2) plist 里的 DATABASE_URL 库名 == 期望库
#   3) 进程 env 与 plist 逐字一致（防「plist 改了没重载」这类静默漂移）
# =====================================================================
set -euo pipefail

REPO="${TOPEMS_REPO:-$HOME/topems}"
PL="${TOPEMS_PLIST:-$HOME/Library/LaunchAgents/com.topems.server.plist}"
EXPECT="topems_prod"
QUIET=0

while [ $# -gt 0 ]; do
  case "$1" in
    --expect) EXPECT="$2"; shift 2 ;;
    --plist) PL="$2"; shift 2 ;;
    --quiet) QUIET=1; shift ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

db_of() { printf '%s' "$1" | sed -E 's#^.*/([A-Za-z0-9_]+)(\?.*)?$#\1#'; }

# 只认「argv[0] 就是该二进制」的进程：pgrep -f 会命中任何命令行里提到这个路径的
# shell/编辑器/ssh 包装进程（实测本机 agent 的 bash -c 包装即被误命中）。
BIN="$REPO/bin/topems-server"
pid=""
for p in $(pgrep -f "$BIN" 2>/dev/null || true); do
  # 取 argv 前两项：真实二进制 argv[1]=路径；脚本解释器场景 argv[1]=解释器、argv[2]=脚本
  a1="$(ps -p "$p" -o command= 2>/dev/null | awk '{print $1}')"
  a2="$(ps -p "$p" -o command= 2>/dev/null | awk '{print $2}')"
  if [ "$a1" = "$BIN" ]; then pid="$p"; break; fi
  case "$a1" in */bash|*/sh|*/zsh|*/env|bash|sh) [ "$a2" = "$BIN" ] && { pid="$p"; break; } ;; esac
done
[ -n "$pid" ] || { echo "FAIL: 找不到 $REPO/bin/topems-server 进程"; exit 1; }

# macOS 读不到别的进程 environ（ps eww / -E 都只有命令行，ps -eww 还会忽略 -p），
# 改用 launchd 的 job 环境块：它就是进程实际拿到的 DSN，且能暴露「plist 改了没 bootstrap」。
proc_dsn="$(launchctl print "gui/$(id -u)/com.topems.server" 2>/dev/null \
  | sed -n '/^[[:space:]]*environment = {/,/^[[:space:]]*}/p' \
  | sed -n 's#^[[:space:]]*DATABASE_URL => ##p' | head -1)"
proc_db="$(db_of "${proc_dsn:-}")"

# 用 PlistBuddy 取（plutil -extract 失败时会把 "File Doesn't Exist, Will Create" 打到 stdout，
# 被当成 DSN 值）；只收 postgres:// 开头的行
plist_dsn="$(/usr/libexec/PlistBuddy -c 'Print :EnvironmentVariables:DATABASE_URL' "$PL" 2>/dev/null \
  | sed -n '/^postgres/p' | head -1)"
plist_db="$(db_of "${plist_dsn:-}")"

status=0
msg=""
[ "$proc_db" = "$EXPECT" ] || { status=1; msg="$msg 进程库=${proc_db:-<空>}(期望 $EXPECT);"; }
[ "$plist_db" = "$EXPECT" ] || { status=1; msg="$msg plist库=${plist_db:-<空>}(期望 $EXPECT);"; }
if [ -n "$proc_dsn" ] && [ -n "$plist_dsn" ] && [ "$proc_dsn" != "$plist_dsn" ]; then
  status=1; msg="$msg 进程与plist的DSN不一致(plist改了没重载?);"
fi

if [ "$status" -eq 0 ]; then
  [ "$QUIET" -eq 1 ] || echo "OK pid=$pid db=$proc_db"
  exit 0
fi
echo "FAIL pid=$pid$msg"
exit 1
