#!/usr/bin/env bash
# 标签漂移巡检：只报"多出来的标签"。
# 多余 heavy 会把重活派给不该承重的机器；缺标签只是少用一台，不告警（下线期间本就会缺）。
set -u
OUT=$(/usr/local/bin/topems-pool label-check 2>&1)
BAD=$(echo "$OUT" | grep -E '多=\[[^]]+\]' || true)
LOG=/var/log/topems-label-drift.log
if [ -n "$BAD" ]; then
  printf '%s\n%s\n\n处理: /usr/local/bin/topems-pool label-check --fix\n' \
    "$(date '+%F %T')" "$BAD" >> "$LOG"
  {
    echo "【标签漂移 $(date '+%F %T')】"
    echo "$BAD"
    echo "期望值以 /etc/topems/pool.yaml 为准；修法: topems-pool label-check --fix"
  } > "/mnt/c/Users/admin/Desktop/CI池标签告警.txt"
else
  printf '%s 无多余标签\n' "$(date '+%F %T')" >> "$LOG"
  rm -f "/mnt/c/Users/admin/Desktop/CI池标签告警.txt"
fi
