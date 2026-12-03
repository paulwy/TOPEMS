#!/bin/bash
# =====================================================================
# worktree-cache-reaper.sh — air 侧 worktree 构建缓存回收
# 目的：worktree 各自养 target/、node_modules/，几天就能堆回 90%+。
# 边界（硬性）：
#   1) 只处理 `git worktree list` 里的非主仓路径，主仓 $MAIN/target 永不触碰
#   2) 只删 target/ target-*/ node_modules/，源码、.git、docs 一律不动
#   3) 有进程占用（cwd 在其中）→ 跳过
#   4) 提交区脏（有未提交改动）→ 跳过
#   5) 近 N 天（默认 7）内有源码改动 → 跳过
# 用法: worktree-cache-reaper.sh [--dry-run] [--force] [--idle-days N]
# =====================================================================
set -uo pipefail

MAIN="/Users/air/TOPEMS"
IDLE_DAYS=7
FREE_GATE=40          # GB，可用高于此值不动手

DRY=0; FORCE=0
while [ $# -gt 0 ]; do
  case "$1" in
    --dry-run) DRY=1 ;;
    --force) FORCE=1 ;;
    --idle-days) IDLE_DAYS="${2:-7}"; shift ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
  shift
done

ts() { date '+%Y-%m-%d %H:%M:%S'; }
log() { echo "[$(ts)] $*"; }
run() { if [ "$DRY" = 1 ]; then log "[dry] $*"; else "$@" ; fi; }

free_gb=$(df -g /Users/air | awk 'NR==2 {print $4}')
log "可用 ${free_gb}G（门限 ${FREE_GATE}G），空闲判定 ${IDLE_DAYS} 天"
if [ "$FORCE" = 0 ] && [ "$free_gb" -ge "$FREE_GATE" ]; then
  log "水位充足，跳过"
  exit 0
fi

# 取正在构建/开发进程的 cwd（比 lsof +D 快几个数量级）
busy_paths=$(lsof -a -d cwd -c cargo -c rustc -c node -c rust-analyzer -Fn 2>/dev/null | sed -n 's/^n//p')

total=0   # 单位 MB
while IFS= read -r line; do
  path="${line#worktree }"
  [ -z "$path" ] && continue
  [ "$path" = "$MAIN" ] && continue           # 主仓永不处理
  name="$(basename "$path")"

  if [ ! -d "$path" ]; then
    log "STALE ${name}（目录已不存在）"
    run git -C "$MAIN" worktree prune
    continue
  fi

  case "$busy_paths" in
    *"$path"*) log "KEEP  ${name}（有进程占用）"; continue ;;
  esac

  dirty=$(git -C "$path" status --porcelain 2>/dev/null | head -1)
  if [ -n "$dirty" ]; then
    log "KEEP  ${name}（有未提交改动）"; continue
  fi

  # 活跃判定看缓存自身：源码的 mtime 会被 checkout 刷新，不可信
  cache_dirs=()
  for cache in "$path"/target "$path"/target-* "$path"/node_modules; do
    [ -d "$cache" ] && cache_dirs+=("$cache")
  done
  if [ "${#cache_dirs[@]}" -eq 0 ]; then
    log "SKIP  ${name}（无缓存目录）"; continue
  fi
  recent=$(find "${cache_dirs[@]}" -type f -mtime -"$IDLE_DAYS" 2>/dev/null | head -1)
  if [ -n "$recent" ]; then
    log "KEEP  ${name}（缓存 ${IDLE_DAYS} 天内有写入）"; continue
  fi

  for cache in "${cache_dirs[@]}"; do
    mb=$(du -sm "$cache" 2>/dev/null | awk '{print $1}')
    run rm -rf "$cache"
    log "CLEAN ${name}: $(basename "$cache")（${mb:-0}M）"
    total=$((total + ${mb:-0}))
  done
done < <(git -C "$MAIN" worktree list --porcelain 2>/dev/null | grep '^worktree ')

log "结束，本次回收约 $((total / 1024))G（${total}M），可用 $(df -g /Users/air | awk 'NR==2 {print $4}')G"
