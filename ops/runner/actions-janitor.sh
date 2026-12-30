#!/usr/bin/env bash
# TOPEMS runner action 缓存治理（janitor）
#
# 背景（2026-12-11 #1475）：runner 在每个 job 开工前会 PrepareActions —— 删掉
# _work/_actions 下上一轮残留的 _temp_* 与 owner-repo 目录。只要这些条目属于
# 别的用户（root 跑过一次 runner、预置 action 缓存、被 kill 的 job 留下的树），
# .NET 的 DeleteDirectory 就抛 EACCES，该 lane 上**所有** job 会在 "Set up job"
# 直接失败，看起来像大面积门禁红（K46 记录的 _actions owner 坑的完整形态）。
#
# 本脚本以 root 运行，对每条 lane：
#   1) _actions 里出现非 lane 用户条目 → 整棵 chown 回 lane 用户；
#   2) 删掉 30 分钟以上的 _temp_*（30 分钟是为了不撞上正在下载 action 的 job）；
#   3) 最近 60 分钟日志里有 "Access to the path ... is denied" → WARN（exit 2）。
#
# 用法：/opt/gh/actions-janitor.sh            # 跑一轮
#       /opt/gh/actions-janitor.sh --dry-run  # 只报不改
set -uo pipefail

LOG=/var/log/actions-janitor.log
STATE=/run/actions-janitor.warn
LOCK=/run/actions-janitor.lock
DRY=0
[ "${1:-}" = "--dry-run" ] && DRY=1

ts() { date '+%F %H:%M:%S'; }
note() { echo "$(ts) $*" >> "$LOG"; }

# 同一时刻只允许一个实例（timer 与 gov.sh 都会调用）
exec 9>"$LOCK" 2>/dev/null || true
if command -v flock >/dev/null 2>&1; then flock -n 9 || exit 0; fi

changed=0
warns=""
lane_n=0

shopt -s nullglob
for d in /opt/gh/runner-*/_work-*/_actions /home/*/actions-runner-*/_work-*/_actions; do
  lane=${d%%/_work-*}
  [ -f "$lane/.runner" ] || continue
  lane_n=$((lane_n+1))
  owner=$(stat -c %U "$lane" 2>/dev/null) || continue
  group=$(stat -c %G "$lane" 2>/dev/null) || continue

  # 1) 属主归位：只有真的存在外来条目才整棵 chown，避免每次扫全树
  foreign=$(find "$d" ! -user "$owner" 2>/dev/null | head -5)
  if [ -n "$foreign" ]; then
    n=$(printf '%s\n' "$foreign" | wc -l | tr -d ' ')
    if [ "$DRY" -eq 1 ]; then
      note "[DRY-CHOWN] $d 有外来条目（示例 ${n}+）：$(printf '%s' "$foreign" | head -1)"
    else
      chown -R "$owner:$group" "$d" 2>/dev/null
      note "[CHOWN] $d 归位 ${n}+ 个外来条目 -> ${owner}:${group}"
    fi
    changed=1
  fi

  # 2) 残留 _temp_*（>30 分钟才算残留）
  while IFS= read -r t; do
    [ -n "$t" ] || continue
    if [ "$DRY" -eq 1 ]; then
      note "[DRY-TEMP] $t"
    else
      rm -rf "$t" 2>/dev/null && note "[TEMP] 删除残留 $t"
    fi
    changed=1
  done < <(find "$d" -maxdepth 1 -name '_temp_*' -mmin +30 2>/dev/null)

  # 3) target 下的 0 字节编译产物：job 被 cancel / 超时打断时，cargo 会留下半截
  #    .rlib / .rmeta / .d，下一个 job 编译时报
  #    `failed to build archive ...: memory map must have a non-zero length` 直接红。
  #    2026-12-28 #2294：ws03 一次 15 个，OpenAPI Gate 连红两轮；人工清了三台机器。
  #    只删「0 字节且 10 分钟没动过」的：正在写的文件也有瞬时 0 字节。
  #    maxdepth 3 覆盖 <target>/*/deps；incremental 的哈希目录由 cargo 自己重建，
  #    不扫（单轮少几十万次 stat）。
  while IFS= read -r t; do
    [ -n "$t" ] || continue
    zeros=$(find "$t" -maxdepth 3 -type f -size 0 -mmin +10 \
      \( -name '*.rlib' -o -name '*.rmeta' -o -name '*.d' -o -name '*.o' \) 2>/dev/null | head -200)
    [ -n "$zeros" ] || continue
    n=$(printf '%s\n' "$zeros" | wc -l | tr -d ' ')
    if [ "$DRY" -eq 1 ]; then
      note "[DRY-ZERO] $t 有 ${n} 个 0 字节产物（示例 $(printf '%s' "$zeros" | head -1)）"
    else
      printf '%s\n' "$zeros" | while IFS= read -r z; do rm -f "$z"; done
      note "[ZERO] $t 删除 ${n} 个 0 字节编译产物"
    fi
    changed=1
  done < <(find "$lane" -maxdepth 4 -type d -name target 2>/dev/null)

  # 4) 近期「删除被拒」= 这条 lane 的下一个 job 必死在 Set up job
  f=$(ls -t "$lane"/_diag/Worker_*.log 2>/dev/null | head -1)
  if [ -n "${f:-}" ] && [ -n "$(find "$f" -mmin -60 2>/dev/null)" ] \
     && grep -aqE "Access to the path '[^']*_actions/[^']*' is denied" "$f"; then
    msg=$(grep -aE "Access to the path '[^']*_actions/[^']*' is denied" "$f" | tail -1 | cut -c1-140)
    warns="${warns}${lane}: ${msg}"$'\n'
  fi
done
shopt -u nullglob

if [ -n "$warns" ]; then
  # 同样的告警只在变化时落一行，避免每 5 分钟刷一遍
  h=$(printf '%s' "$warns" | md5sum | cut -d' ' -f1)
  if [ "$(cat "$STATE" 2>/dev/null)" != "$h" ]; then
    printf '%s' "$h" > "$STATE"
    printf '%s' "$warns" | while IFS= read -r l; do [ -n "$l" ] && note "[WARN] 删除被拒 —— $l"; done
  fi
  exit 2
fi
[ -s "$STATE" ] && rm -f "$STATE"

if [ "$changed" -eq 0 ]; then
  hh=$(date +%H)
  if [ "$(cat /run/actions-janitor.okhour 2>/dev/null)" != "$hh" ]; then
    echo "$hh" > /run/actions-janitor.okhour
    note "[OK] ${lane_n} 条 lane 的 _actions 属主正常、无残留"
  fi
fi

tail -n 3000 "$LOG" > "$LOG.tmp" 2>/dev/null && mv "$LOG.tmp" "$LOG"
exit 0