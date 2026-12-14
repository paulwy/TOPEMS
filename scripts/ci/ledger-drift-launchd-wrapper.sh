#!/usr/bin/env bash
# launchd 包装：每小时跑一次「生产迁移账本 ↔ 仓库字节」漂移核对（#1059）
#
# 与 patrol-launchd-wrapper.sh 同一套口径，避免把「库连不上」记成「漂移」：
#   退出码 0 → 一致，只追加日志；若上一轮是红/错，补一条「已恢复」通知
#   退出码 1 → DRIFT（真的字节漂移）：写 ledger-last-red.log + 系统通知
#   退出码 2 → 核对不可信（迁移目录空/同版本多文件/快照坏）：写 ledger-last-error.log
#   退出码 3 → DB-UNREACHABLE：同样只是 ERROR，不污染 last-red
#
# 只在「状态发生变化」时发系统通知，避免每小时弹一次同样的红。
#
# 通道优先级（都只读，见 scripts/ci/check-prod-ledger-drift.py 头部安全边界）：
#   1. TOPEMS_PROD_LEDGER_JSON  离线快照（推荐给 CI / 无网环境，不连库）
#   2. TOPEMS_PROD_SSH_HOST     只读 ssh + psql
#   3. TOPEMS_AUDIT_DSN         本地直连（默认 dbname=topems_prod，与插队巡检同一条）
#
# plist: ~/Library/LaunchAgents/com.topems.ledger-drift-watch.plist（StartInterval=3600）
set -uo pipefail

export PATH="/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
cd "${TOPEMS_ROOT:-/Users/xingzhai/TOPEMS}" || exit 2
mkdir -p ops/ledger

LOG="ops/ledger/ledger-drift.log"
LAST_RC="ops/ledger/ledger-drift.last-rc"
RUN_OUT="ops/ledger/.ledger-drift-run.tmp"

# 日志轮转：超过 1MB 只留尾部
if [ -f "$LOG" ] && [ "$(wc -c < "$LOG" | tr -d ' ')" -gt 1048576 ]; then
  tail -c 200000 "$LOG" > "$LOG.tmp" && mv "$LOG.tmp" "$LOG"
fi

TS="$(date '+%Y-%m-%d %H:%M:%S')"

ARGS=()
if [ -n "${TOPEMS_PROD_LEDGER_JSON:-}" ]; then
  ARGS+=(--ledger-json "$TOPEMS_PROD_LEDGER_JSON")
  CHANNEL="snapshot"
elif [ -n "${TOPEMS_PROD_SSH_HOST:-}" ]; then
  ARGS+=(--ssh-host "$TOPEMS_PROD_SSH_HOST")
  CHANNEL="ssh:$TOPEMS_PROD_SSH_HOST"
else
  ARGS+=(--db-url "${TOPEMS_AUDIT_DSN:-dbname=topems_prod}")
  CHANNEL="dsn"
fi

python3 scripts/ci/check-prod-ledger-drift.py "${ARGS[@]}" > "$RUN_OUT" 2>&1
RC=$?

PREV_RC="$(cat "$LAST_RC" 2>/dev/null || echo none)"
echo "$RC" > "$LAST_RC"

notify() {
  /usr/bin/osascript -e "display notification \"$2\" with title \"$1\"" >/dev/null 2>&1 || true
}

case "$RC" in
  0)
    echo "[$TS] GREEN channel=$CHANNEL" >> "$LOG"
    cat "$RUN_OUT" >> "$LOG"
    rm -f "$RUN_OUT"
    if [ "$PREV_RC" != "0" ] && [ "$PREV_RC" != "none" ]; then
      notify "TOPEMS 账本漂移已恢复" "上一轮 rc=${PREV_RC}，本轮一致"
    fi
    exit 0
    ;;
  1)
    { echo "=== DRIFT $TS channel=$CHANNEL ==="; cat "$RUN_OUT"; } > ops/ledger/ledger-last-red.log
    { echo "[$TS] DRIFT channel=$CHANNEL"; cat "$RUN_OUT"; } >> "$LOG"
    rm -f "$RUN_OUT"
    if [ "$PREV_RC" != "1" ]; then
      notify "TOPEMS 生产账本漂移" "迁移字节已改但未登记，详见 ops/ledger/ledger-last-red.log"
    fi
    exit 1
    ;;
  *)
    { echo "=== ERROR $TS rc=$RC channel=$CHANNEL ==="; cat "$RUN_OUT"; } > ops/ledger/ledger-last-error.log
    { echo "[$TS] ERROR rc=$RC channel=$CHANNEL"; cat "$RUN_OUT"; } >> "$LOG"
    rm -f "$RUN_OUT"
    if [ "$PREV_RC" != "$RC" ]; then
      if [ "$RC" = "3" ]; then
        notify "TOPEMS 账本核对 ERROR" "库不可达（不是漂移），详见 ops/ledger/ledger-last-error.log"
      else
        notify "TOPEMS 账本核对不可信" "rc=${RC}，详见 ops/ledger/ledger-last-error.log"
      fi
    fi
    exit "$RC"
    ;;
esac
