#!/usr/bin/env bash
# 保守回收「确定没人用」的同仓 worktree：归档 → 删目录 → prune。
#
# 目的：并行会话会不断在 ~/ 下开 worktree，事后不清理。本脚本只处理满足全部条件的目录：
#   1) 属于本仓库的 worktree，且不是主工作区；
#   2) 目录内没有任何进程持有（lsof +D 为空）；
#   3) 24 小时内没有任何文件被改动（含未跟踪文件的 mtime）；
#   4) 脏改动先提交到 salvage/<name>-<YYYYMMDD> 分支并尝试推送，提交失败则跳过不删。
# 不满足条件的只打印一行 WARN，不动手。
#
# 用法：bash scripts/ops/worktree-reaper.sh [--dry-run] [--idle-hours N]
set -u
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT" || exit 1

DRY=0
IDLE_H=24
while (( $# )); do
  case "$1" in
    --dry-run) DRY=1 ;;
    --idle-hours) IDLE_H="${2:-24}"; shift ;;
  esac
  shift
done

STAMP="$(date +%Y%m%d)"
REMOVED=0
KEPT=0

while read -r line; do
  path="${line%% *}"
  [[ -z "$path" || "$path" == "$ROOT" ]] && continue
  name="$(basename "$path")"

  if [[ ! -d "$path" ]]; then
    echo "STALE  ${path}（目录已不存在）"
    (( DRY )) || git worktree prune >/dev/null 2>&1
    continue
  fi
  if [[ -n "$(lsof +D "$path" 2>/dev/null | awk 'NR>1{print $2}' | head -1)" ]]; then
    echo "KEEP   ${name}（有进程占用）"; KEPT=$((KEPT + 1)); continue
  fi
  newest="$(find "$path" -type f -not -path '*/.git/*' -mmin -$(( IDLE_H * 60 )) 2>/dev/null | head -1)"
  if [[ -n "$newest" ]]; then
    echo "KEEP   ${name}（${IDLE_H}h 内仍有改动：${newest#"$path"/}）"; KEPT=$((KEPT + 1)); continue
  fi

  dirty="$(git -C "$path" status --porcelain 2>/dev/null | wc -l | tr -d ' ')"
  if (( DRY )); then
    echo "WOULD  ${name}（dirty=${dirty}，$(( IDLE_H ))h 无改动、无进程）"; continue
  fi
  if [[ "$dirty" != "0" ]]; then
    branch="salvage/$name-$STAMP"
    git -C "$path" checkout -q -B "$branch" 2>/dev/null || true
    git -C "$path" add -A
    git -C "$path" ls-files -s | awk '$1=="160000" && $4 ~ /node_modules/ {print $4}' | while read -r p; do
      git -C "$path" rm -r -q --cached "$p" >/dev/null 2>&1
    done
    if ! git -C "$path" commit --no-verify -q -m "salvage($name): 自动回收归档 $STAMP"; then
      echo "KEEP   ${name}（归档提交失败，未删除）"; KEPT=$((KEPT + 1)); continue
    fi
    timeout 90 git push --no-verify -q origin "$branch" >/dev/null 2>&1 || true
    echo "ARCHIVE $name → $branch"
  fi
  if git worktree remove --force "$path" >/dev/null 2>&1; then
    echo "REMOVE $name"; REMOVED=$((REMOVED + 1))
  else
    mkdir -p "$HOME/.Trash" && mv "$path" "$HOME/.Trash/${name}-reaped-$STAMP" 2>/dev/null \
      && echo "REMOVE ${name}（git 拒绝，已移入废纸篓）" && REMOVED=$((REMOVED + 1)) \
      || { echo "KEEP   ${name}（删除失败）"; KEPT=$((KEPT + 1)); }
  fi
done < <(git worktree list)

git worktree prune >/dev/null 2>&1 || true
echo "----"
echo "reaper: removed=${REMOVED} kept=${KEPT}"
