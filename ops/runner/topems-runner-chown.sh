#!/usr/bin/env bash
# 由 topems-runner-chown.timer 周期调用；也可手动执行。
set -u
RU=tykj
RH=/home/tykj
LOG=/var/log/topems-runner-chown.log
ts() { date '+%Y-%m-%d %H:%M:%S'; }
fixed=0
repair() { # $1 = 目录；仅在存在非 tykj 属主时 chown，避免无谓遍历
  local d="$1"
  [ -d "$d" ] || return 0
  local n
  n=$(find "$d" -xdev ! -user "$RU" -print 2>/dev/null | wc -l | tr -d ' ')
  if [ "$n" -gt 0 ]; then
    find "$d" -xdev ! -user "$RU" -exec chown "$RU:$RU" {} + 2>/dev/null
    echo "$(ts) repaired $n entries under $d" >> "$LOG"
    fixed=$((fixed+n))
  fi
}

# 1) 跨 runner 共享的 action 归档缓存
repair "$RH/action-archive"
# 2) 每个 runner 实例的自管目录（Set up job / action 解压高频故障点）
for w in "$RH"/_work-*; do
  [ -d "$w" ] || continue
  for sub in _actions _temp _tool _PipelineMapping; do
    repair "$w/$sub"
  done
  # 3) 仓库 checkout（容器 root 写 target/node_modules 会让 git clean/checkout 失败）
  for repo in "$w"/*/; do
    [ -d "$repo/.git" ] || continue
    repair "$repo"
  done
done
[ "$fixed" -gt 0 ] && echo "$(ts) done, total=$fixed" >> "$LOG"
exit 0
