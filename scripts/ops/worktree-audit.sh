#!/usr/bin/env bash
# 巡检同仓额外 worktree：脏文件数、体积、是否持有运行态端口。
#
# 背景：2026-11-30 出现 5 个并行会话 worktree 长期滞留（合计 ~55G），它们共享固定端口与
# target/release 的运行时约定，导致二进制被别的 checkout 顶替。本脚本只读巡检，不改任何东西。
#
# 用法：bash scripts/ops/worktree-audit.sh [--quick]
#   默认会统计每个 worktree 的 target 体积（慢）；--quick 只报脏文件数与端口。
# 退出码：0 无异常；1 存在脏 worktree 或与运行中服务绑定的 worktree。

set -u
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
QUICK=0
[[ "${1:-}" == "--quick" ]] && QUICK=1

PORTS=(8099 8082 8090 8010)

BAD=0
while read -r line; do
  path="${line%% *}"
  [[ -z "$path" || "$path" == "$ROOT" ]] && continue
  if [[ ! -d "$path" ]]; then
    echo "STALE $path  （已不存在，执行 git worktree prune 清理）"
    BAD=$((BAD + 1))
    continue
  fi
  dirty="$(git -C "$path" status --porcelain 2>/dev/null | wc -l | tr -d ' ')"
  head="$(git -C "$path" rev-parse --short HEAD 2>/dev/null)"
  size="-"
  if (( ! QUICK )); then
    size="$(du -sh "$path" 2>/dev/null | awk '{print $1}')"
  fi
  holder=""
  for p in "${PORTS[@]}"; do
    pid="$(lsof -nP -iTCP:"$p" -sTCP:LISTEN -t 2>/dev/null | head -1)"
    [[ -z "$pid" ]] && continue
    if lsof -p "$pid" 2>/dev/null | grep -qF "$path"; then holder+="$p "; fi
  done
  tag="OK"
  if [[ "$dirty" != "0" || -n "$holder" ]]; then tag="WARN"; BAD=$((BAD + 1)); fi
  echo "$tag   $path  head=$head dirty=$dirty size=$size holder=[${holder% }]"
done < <(git -C "$ROOT" worktree list)

echo
if (( BAD == 0 )); then
  echo "WORKTREES OK（无额外 worktree 或全部干净且不占端口）"
  exit 0
fi
echo "WORKTREES WARN（${BAD} 项）：先归档该提交的改动（salvage 分支 + 推送），再 git worktree remove --force"
exit 1
