#!/usr/bin/env bash
# 由 topems-runner-chown.timer 周期调用；也可手动执行。
# 2026-12-28 扩展：覆盖持久 target 缓存（/home/tykj/target-cache、/opt/gh/target-cache）
# 与 /opt/gh/runner-N/_work-N 布局（ws09/ws10 的 runner 不在 /home/tykj 下），并在日志里
# 记下样例路径，便于追溯是谁以 root 写了产物。
set -u
RU=tykj
RH=/home/tykj
LOG=/var/log/topems-runner-chown.log
ts() { date '+%Y-%m-%d %H:%M:%S'; }
fixed=0
repair() { # $1 = 目录；单趟 find 取证，再统一 chown
  local d="$1" tmp n
  [ -d "$d" ] || return 0
  tmp=$(mktemp) || return 0
  find "$d" -xdev ! -user "$RU" -print0 2>/dev/null > "$tmp"
  n=$(tr -cd '\0' < "$tmp" | wc -c | tr -d ' ')
  if [ "${n:-0}" -gt 0 ]; then
    echo "$(ts) sample: $(tr '\0' '\n' < "$tmp" | head -3 | tr '\n' ' ')" >> "$LOG"
    xargs -0r chown "$RU:$RU" < "$tmp" 2>/dev/null
    echo "$(ts) repaired $n entries under $d" >> "$LOG"
    fixed=$((fixed+n))
  fi
  rm -f "$tmp"
}

# 1) 跨 runner 共享的 action 归档缓存
repair "$RH/action-archive"
# 2) 持久 target 缓存：每个 job 都指向它，root 产物会直接毒化下一个 job 的 cargo（dep-info Permission denied）
repair "$RH/target-cache"
repair "/opt/gh/target-cache"
# 3) 每个 runner 实例的自管目录与 checkout（/home/tykj 与 /opt/gh 两套布局都覆盖）
for base in "$RH" /opt/gh; do
  for w in "$base"/_work-* "$base"/runner-*/_work*; do
    [ -d "$w" ] || continue
    for sub in _actions _temp _tool _PipelineMapping; do
      repair "$w/$sub"
    done
    for repo in "$w"/*/; do
      [ -d "$repo/.git" ] || continue
      repair "$repo"
    done
  done
done
[ "$fixed" -gt 0 ] && echo "$(ts) done, total=$fixed" >> "$LOG"
exit 0
