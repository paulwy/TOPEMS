#!/usr/bin/env bash
# launchd 包装：每 30 分钟跑 patrol-migration-drift.sh
#   退出码 0 → GREEN，只追加日志
#   退出码 1 → RED（真的插队/状态词表命中）：写 patrol-last-red.log（只含本次输出）+ 系统通知
#   其他     → ERROR（库连不上/启动中/工具缺失）：写 patrol-last-error.log，不污染 last-red
# plist: ~/Library/LaunchAgents/com.topems.patrol-migration-drift.plist（StartInterval=1800）
set -uo pipefail

export PATH="/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
cd /Users/xingzhai/TOPEMS || exit 2
mkdir -p ops/patrol

# 日志轮转：超过 1MB 只留尾部
if [ -f ops/patrol/patrol.log ] && [ "$(wc -c < ops/patrol/patrol.log | tr -d ' ')" -gt 1048576 ]; then
  tail -c 200000 ops/patrol/patrol.log > ops/patrol/patrol.log.tmp && mv ops/patrol/patrol.log.tmp ops/patrol/patrol.log
fi

TS="$(date '+%Y-%m-%d %H:%M:%S')"
RUN_OUT="ops/patrol/.patrol-run.tmp"

TOPEMS_AUDIT_DSN="${TOPEMS_AUDIT_DSN:-dbname=topems_prod}" \
  bash scripts/ci/patrol-migration-drift.sh > "$RUN_OUT" 2>&1
RC=$?

# patrol.log 只追加本次输出（不再靠 tail 猜边界）
cat "$RUN_OUT" >> ops/patrol/patrol.log

case "$RC" in
  0)
    rm -f "$RUN_OUT"
    exit 0
    ;;
  1)
    { echo "=== RED $TS ==="; cat "$RUN_OUT"; } > ops/patrol/patrol-last-red.log
    rm -f "$RUN_OUT"
    /usr/bin/osascript -e 'display notification "有插队迁移或状态词表违规" with title "TOPEMS 插队巡检 RED" subtitle "详见 ops/patrol/patrol-last-red.log"' >/dev/null 2>&1 || true
    exit 1
    ;;
  *)
    { echo "=== ERROR $TS rc=$RC ==="; cat "$RUN_OUT"; } > ops/patrol/patrol-last-error.log
    rm -f "$RUN_OUT"
    /usr/bin/osascript -e 'display notification "巡检未跑完（库不可达或工具缺失），非迁移插队" with title "TOPEMS 插队巡检 ERROR" subtitle "详见 ops/patrol/patrol-last-error.log"' >/dev/null 2>&1 || true
    exit "$RC"
    ;;
esac
