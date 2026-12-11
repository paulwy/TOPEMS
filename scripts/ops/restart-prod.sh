#!/bin/bash
# =====================================================================
# restart-prod.sh — 重启生产单元 com.topems.server（必须持发布锁）
# =====================================================================
# 背景（2026-12-10）：一次手工 `bootout` + `bootstrap` 与并行会话的
# install-release.sh 撞在同一分钟——二进制刚替换、kickstart 还没跑，重启就插进来了。
# 结果没出事，但两个入口同时操作同一个 launchd 单元本就不该发生。
#
# 规约：凡是 bootout / bootstrap / kickstart 生产单元的动作，先拿
# ~/.topems-release.lock（与 install-release.sh / switch-db-env.sh 同一把），
# 拿不到就退出、不排队。本脚本就是这条规约的唯一入口。
#
# 用法：
#   bash scripts/ops/restart-prod.sh                 # 重启并自检
#   bash scripts/ops/restart-prod.sh --reason "改完 plist"
#   bash scripts/ops/restart-prod.sh --dry-run       # 只做到前置断言
#
# 留痕：每次调用都往 logs/restart-prod.log 追加一行（时间 / reason / pid 变化 /
#       health / 退出码 / 调用来源）。2026-12-11 一次 pid 从 94522 变 92609，
#       既不知道谁重启的，也查不到原因——审计缺失比重启本身更麻烦。
#
# 退出码：0 成功；1 前置断言或自检失败；3 锁被占用；2 参数错误
# =====================================================================
set -euo pipefail

REPO="${TOPEMS_REPO:-$HOME/topems}"
PL="${TOPEMS_PLIST:-$HOME/Library/LaunchAgents/com.topems.server.plist}"
LABEL="com.topems.server"
PORT="${TOPEMS_PORT:-8099}"
REASON="restart-prod"
DRY=0

while [ $# -gt 0 ]; do
  case "$1" in
    --reason) REASON="$2"; shift 2 ;;
    --dry-run) DRY=1; shift ;;
    -h|--help) sed -n '1,20p' "$0"; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

RLOG="$REPO/logs/restart-prod.log"
mkdir -p "$REPO/logs"
START_TS="$(date +%s)"
rlog() { printf '%s %s\n' "$(date '+%F %T')" "$*" >>"$RLOG" 2>/dev/null || true; }

LOCK="$REPO/scripts/release/release-lock.sh"
uid="$(id -u)"
health() { curl -s -m 2 -o /dev/null -w '%{http_code}' "http://127.0.0.1:$PORT/health" 2>/dev/null || true; }
loaded() { launchctl print "gui/$uid/$LABEL" >/dev/null 2>&1; }

# 1) 持锁（失败即退出，不排队）
rlog "start reason=$REASON dry=$DRY pid=$$ user=$(id -un) caller=${SSH_CONNECTION:-local}"
if ! bash "$LOCK" acquire "$REASON" --pid "$$"; then
  rlog "busy reason=$REASON pid=$$ 别的发布/重启持锁中"
  exit 3
fi
cleanup() {
  local rc=$?
  bash "$LOCK" release --pid "$$" >/dev/null 2>&1 || true
  rlog "exit rc=$rc reason=$REASON dur=$(( $(date +%s) - START_TS ))s ${RESULT:-}"
}
trap cleanup EXIT

# 2) 前置断言：库必须已经是 prod，别把错库状态再重启一遍
bash "$REPO/scripts/ops/assert-prod-dsn.sh" || { echo "前置 DSN 断言失败，拒绝重启" >&2; exit 1; }

if [ "$DRY" -eq 1 ]; then
  RESULT="dry-run ok"
  echo "[dry-run] 锁、DSN 断言均通过；未执行 bootout/bootstrap"
  exit 0
fi

# 3) 卸下旧实例（未加载时 bootout 返回非 0，属正常）
before_pid="$(launchctl print "gui/$uid/$LABEL" 2>/dev/null | sed -n 's/.*pid = \([0-9]*\).*/\1/p' | head -1 || true)"
launchctl bootout "gui/$uid/$LABEL" 2>/dev/null || true
for _ in $(seq 1 30); do loaded || break; sleep 0.5; done
loaded && { echo "bootout 未完成，放弃重启" >&2; exit 1; }

# 4) 重新加载。macOS 上 bootstrap 偶发返回 "5: Input/output error" 但实际已加载，
#    所以以 `launchctl print` 为准，不看返回码。
for _ in 1 2 3; do
  launchctl bootstrap "gui/$uid" "$PL" >/dev/null 2>&1 || true
  loaded && break
  sleep 2
done
loaded || { echo "bootstrap 失败：$PL 未能加载" >&2; exit 1; }

# 5) 等就绪
ok=0
for _ in $(seq 1 120); do
  [ "$(health)" = "200" ] && { ok=1; break; }
  sleep 1
done
[ "$ok" -eq 1 ] || { echo "120s 内 /health 未恢复，看 $REPO/logs/server.err" >&2; exit 1; }

# 6) 后置自检：DSN 仍指向 prod，且进程确实连上去了
bash "$REPO/scripts/ops/assert-prod-dsn.sh" || { echo "重启后 DSN 断言失败" >&2; exit 1; }

after_pid="$(launchctl print "gui/$uid/$LABEL" 2>/dev/null | sed -n 's/.*pid = \([0-9]*\).*/\1/p' | head -1 || true)"
RESULT="ok pid=${before_pid:-<none>}->${after_pid:-?} health=$(health)"
printf 'restart ok: pid %s -> %s, health=%s\n' "${before_pid:-<none>}" "${after_pid:-?}" "$(health)"