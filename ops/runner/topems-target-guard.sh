#!/bin/bash
# runner target 守护：每 4 小时检查，>12GB 且该 runner 空闲则整删
# 背景：Rust 作业一天可把 target 推到 40GB+，disk-roll 每天 03:30 才跑一次，追不上
LOG=/var/log/topems-target-guard.log
THRESHOLD_MB=12000

touch "$LOG" 2>/dev/null || true

for n in 1 2 3 4 5; do
  tgt="/home/tykj/actions-runner-$n/_work-$n/TOPEMS/TOPEMS/target"
  [ -d "$tgt" ] || continue

  busy=0
  for pid in $(pgrep -f "Runner.Worker" 2>/dev/null || true); do
    cwd=$(readlink "/proc/$pid/cwd" 2>/dev/null || true)
    case "$cwd" in *"/actions-runner-$n/"*) busy=1; break;; esac
  done
  if [ "$busy" = "1" ]; then
    echo "$(date '+%F %T') [跳过] runner-$n: 有作业运行" >> "$LOG"
    continue
  fi

  sz=$(du -sm "$tgt" 2>/dev/null | cut -f1)
  sz=${sz:-0}
  [ "$sz" -lt "$THRESHOLD_MB" ] && continue

  rm -rf "$tgt" 2>/dev/null
  echo "$(date '+%F %T') [清理] runner-$n target ${sz}MB" >> "$LOG"
done

tail -500 "$LOG" > "$LOG.tmp" 2>/dev/null && mv "$LOG.tmp" "$LOG" || true
exit 0
