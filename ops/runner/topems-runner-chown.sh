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
# 4) root 属主的 sccache server 兜底清理
# 2026-12-28 实证：ws03/ws10 上各有一个由 `wsl -u root` 起的 root sccache server（etime 1h / 52m），
# 它派生的 rustc 子进程同样是 root，编译产物（openapi-w6c-spec-*/debug/deps/*.o）写成 root 属主，
# 下一次 job 用 tykj 写 dep-info 就被拒。正常 server 一定属于 tykj，发现 root server 直接清掉。
for p in $(pgrep -u root -x sccache.real 2>/dev/null); do
  echo "$(ts) kill root sccache server pid=$p" >> "$LOG"
  kill "$p" 2>/dev/null || true
done

# 5) root 编译入口封堵：本脚本是「事后修复」，root 直接跑 cargo/rustc 还会持续产出
# root 属主产物；把同一份守护挂在这里，让既有 timer 顺带把入口焊死（脚本由
# ops/runner/root-toolchain-guard.sh 部署到 /usr/local/sbin，缺失就跳过）。
G=/usr/local/sbin/topems-root-toolchain-guard.sh
if [ -x "$G" ]; then
  "$G" --apply --quiet >/dev/null 2>&1 || echo "$(ts) root-toolchain-guard apply 失败" >> "$LOG"
fi

[ "$fixed" -gt 0 ] && echo "$(ts) done, total=$fixed" >> "$LOG"
exit 0
