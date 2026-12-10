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
#   2) DSN 来源（plist 字面量，或 keychain 模式下 Keychain 的 topems-database-url）库名 == 期望库
#      keychain 模式额外用该 DSN 实连一次（select current_database()）确认凭据可用
#   3) 进程 env 与上述来源逐字一致（防「plist / keychain 改了没重载」这类静默漂移）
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

# plist 有两种合法形态：
#   a) 字面 DSN：EnvironmentVariables.DATABASE_URL
#   b) Keychain 模式：plist 只留 TOPEMS_KEYCHAIN_KEYS，DSN 由 scripts/deploy/launch-with-keychain.sh
#      在 exec 前注入（System 钥匙串优先，回退登录钥匙串）。
# 取 plist 一律容错：PlistBuddy 打印不存在的键会非 0 退出，在 set -e 下静默终止——
# 2026-12-07 plist 切到 keychain 模式后本脚本就是这样空转了 2.5 天（cron 照跑、日志不增长）。
plist_read() { /usr/libexec/PlistBuddy -c "Print :EnvironmentVariables:$1" "$PL" 2>/dev/null || true; }
plist_dsn="$(plist_read DATABASE_URL | sed -n '/^postgres/p' | head -1)"
plist_db="$(db_of "${plist_dsn:-}")"
kc_keys="$(plist_read TOPEMS_KEYCHAIN_KEYS)"

mode="plist"
kc_dsn=""
kc_dsn_login=""
if [ -z "$plist_dsn" ] && printf '%s' " $kc_keys " | grep -q ' DATABASE_URL '; then
  mode="keychain"
  kc_dsn="$(security find-generic-password \
    -s "${TOPEMS_KEYCHAIN_PREFIX:-topems}-database-url" -w /Library/Keychains/System.keychain 2>/dev/null || true)"
  kc_dsn_login="$(security find-generic-password \
    -s "${TOPEMS_KEYCHAIN_PREFIX:-topems}-database-url" -w 2>/dev/null || true)"
  [ -n "$kc_dsn" ] || kc_dsn="$kc_dsn_login"
  kc_mig="$(security find-generic-password \
    -s "${TOPEMS_KEYCHAIN_PREFIX:-topems}-migrate-url" -w /Library/Keychains/System.keychain 2>/dev/null || true)"
  [ -n "$kc_mig" ] || kc_mig="$(security find-generic-password \
    -s "${TOPEMS_KEYCHAIN_PREFIX:-topems}-migrate-url" -w 2>/dev/null || true)"
fi
kc_db="$(db_of "${kc_dsn:-}")"
kc_mig_db="$(db_of "${kc_mig:-}")"

# 两个钥匙串（System / login）可能各存一份，比对时把回环主机名归一化：
# 实测 System 存 localhost、login 存 127.0.0.1，库与凭据相同，不能按字面判漂移。
norm_dsn() { printf '%s' "$1" | sed -E 's#@(localhost|127\.0\.0\.1|\[::1\]):#@127.0.0.1:#'; }

status=0
msg=""
# keychain 模式下 job env 不含 DATABASE_URL（由 launch-with-keychain.sh 在 exec 前注入，
# launchd 的 environment 块看不到），此时改为核对「运行中进程实际落在哪个库」。
if [ "$mode" = "plist" ]; then
  [ -n "$proc_dsn" ] || { status=1; msg="$msg 进程库=<空>(job env 里没有 DATABASE_URL);"; }
  [ "$proc_db" = "$EXPECT" ] || { status=1; msg="$msg 进程库=${proc_db:-<空>}(期望 $EXPECT);"; }
fi

if [ "$mode" = "keychain" ]; then
  if [ -z "$kc_dsn" ]; then
    status=1; msg="$msg keychain未取到 ${TOPEMS_KEYCHAIN_PREFIX:-topems}-database-url;"
  else
    [ "$kc_db" = "$EXPECT" ] || { status=1; msg="$msg keychain库=${kc_db:-<空>}(期望 $EXPECT);"; }
    [ "$kc_mig_db" = "$EXPECT" ] || { status=1; msg="$msg keychain迁移库=${kc_mig_db:-<空>}(期望 $EXPECT);"; }
    # 两个钥匙串都存了就必须语义一致，否则注入结果取决于 System 是否可读
    if [ -n "$kc_dsn_login" ] && [ "$(norm_dsn "$kc_dsn")" != "$(norm_dsn "$kc_dsn_login")" ]; then
      status=1; msg="$msg System与login钥匙串的DSN不一致;"
    fi
    if command -v psql >/dev/null 2>&1; then
      # 实际连一次库：只读，确认 DSN 凭据本身可用，而不是只比对字符串
      conn_db="$(psql "$kc_dsn" -XtAc 'select current_database()' 2>/dev/null || true)"
      [ "$conn_db" = "$EXPECT" ] || { status=1; msg="$msg keychain连接落库=${conn_db:-<连不上>}(期望 $EXPECT);"; }
      # 进程实际落库：2026-12-05 那次错库时站点与 /health 全程 200，只有登录报 user not found，
      # 所以必须看 pg_stat_activity，而不是看进程存活。
      live="$(psql "$kc_dsn" -XtAc \
        "select count(*) from pg_stat_activity where usename='topems_app' and datname='$EXPECT'" 2>/dev/null || echo 0)"
      [ "${live:-0}" -ge 1 ] || { status=1; msg="$msg 进程未连到 $EXPECT(连接数=${live:-0});"; }
      # dev 单元（com.topems.server.dev，8101）用同一角色连 topems_dev，属已知合法连接，不计入串库。
      # 它只在单元被显式加载（有 pid）时才豁免；未加载却出现 dev 连接，说明有别的进程在连，仍要报。
      dev_exempt=""
      if launchctl print "gui/$(id -u)/com.topems.server.dev" 2>/dev/null | grep -q "pid = "; then
        dev_exempt=" and datname<>'topems_dev'"
      fi
      leak="$(psql "$kc_dsn" -XtAc \
        "select string_agg(datname||'='||n, ',') from (select datname, count(*) n from pg_stat_activity where usename='topems_app' and datname<>'$EXPECT'$dev_exempt group by 1) t" 2>/dev/null || true)"
      [ -z "$leak" ] || { status=1; msg="$msg 进程存在非目标库连接($leak);"; }
    fi
    # 旧 plist 残留的 job env 若还在，顺带比对，暴露「改了没重载」
    if [ -n "$proc_dsn" ] && [ "$(norm_dsn "$proc_dsn")" != "$(norm_dsn "$kc_dsn")" ]; then
      status=1; msg="$msg 进程与keychain的DSN不一致(keychain改了没重载?);"
    fi
  fi
else
  [ "$plist_db" = "$EXPECT" ] || { status=1; msg="$msg plist库=${plist_db:-<空>}(期望 $EXPECT);"; }
  if [ -n "$proc_dsn" ] && [ -n "$plist_dsn" ] && [ "$(norm_dsn "$proc_dsn")" != "$(norm_dsn "$plist_dsn")" ]; then
    status=1; msg="$msg 进程与plist的DSN不一致(plist改了没重载?);"
  fi
fi

if [ "$status" -eq 0 ]; then
  shown_db="$proc_db"
  [ "$mode" = "keychain" ] && shown_db="$kc_db"
  [ "$QUIET" -eq 1 ] || echo "OK pid=$pid db=${shown_db:-?} src=$mode"
  exit 0
fi
echo "FAIL pid=$pid$msg"
exit 1
