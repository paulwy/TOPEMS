#!/usr/bin/env bash
# launchd 包装：每 30 分钟跑 patrol-migration-drift.sh，RED 时落 latest-red 并弹系统通知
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
TOPEMS_AUDIT_DSN="${TOPEMS_AUDIT_DSN:-dbname=topems_prod}" \
  bash scripts/ci/patrol-migration-drift.sh >> ops/patrol/patrol.log 2>&1
RC=$?

if [ "$RC" -ne 0 ]; then
  {
    echo "=== RED $TS ==="
    tail -25 ops/patrol/patrol.log
  } > ops/patrol/patrol-last-red.log
  /usr/bin/osascript -e 'display notification "有插队迁移或状态词表违规" with title "TOPEMS 插队巡检 RED" subtitle "详见 ops/patrol/patrol-last-red.log"' >/dev/null 2>&1 || true
  exit 1
fi
exit 0
