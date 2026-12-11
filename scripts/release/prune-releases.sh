#!/bin/bash
# =====================================================================
# prune-releases.sh — releases/ 保留策略（默认留最近 3 份）
# =====================================================================
# 背景：install-release.sh 只装不清，每次安装都留下「解包目录 + tar.gz + sha256」
# 三份约 318M 的产物。2026-12-11 一天装了 5 次，releases/ 从 810M 涨到 2.0G。
#
# 判据：
#   - 只处理「发布名」是 topems-server-<commit>-<YYYYMMDD-HHMMSS> 的条目；
#   - 按名字里的时间戳排序，留最近 --keep 份（默认 3），再并上账本里正在跑的
#     那一份（ops/release-ledger.jsonl 最后一条的 pkg）——在跑的版本永不删；
#   - 同一发布名的目录 / .tar.gz / .tar.gz.sha256 一起删，不留孤儿；
#   - RELEASES.md、VERSION、非发布名目录（如 w7b4_mfg_20261111）一概不碰。
#
# 用法:
#   bash scripts/release/prune-releases.sh                 # 真删
#   bash scripts/release/prune-releases.sh --keep 5
#   bash scripts/release/prune-releases.sh --dry-run       # 只打印计划
#
# 环境变量:
#   TOPEMS_REPO   仓库根（默认按脚本位置推出来；worktree 里跑时显式指定主树）
#   TOPEMS_KEEP_RELEASES  默认保留份数（install-release.sh 会透传）
# =====================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="${TOPEMS_REPO:-$(cd "$SCRIPT_DIR/../.." && pwd)}"
RELEASES="$REPO/releases"
LEDGER="$REPO/ops/release-ledger.jsonl"

keep="${TOPEMS_KEEP_RELEASES:-3}"
dry_run=0

while [ $# -gt 0 ]; do
  case "$1" in
    --keep) keep="${2:-}"; shift 2 ;;
    --keep=*) keep="${1#--keep=}"; shift ;;
    --dry-run) dry_run=1; shift ;;
    -h|--help) sed -n '2,26p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

case "$keep" in ''|*[!0-9]*) echo "ERROR: --keep 需要非负整数（当前: ${keep:-<空>}）" >&2; exit 2 ;; esac
[ "$keep" -ge 1 ] || { echo "ERROR: --keep 至少为 1（0 会把正在跑的版本之外全删光）" >&2; exit 2; }
[ -d "$RELEASES" ] || { echo "ERROR: 目录不存在: $RELEASES" >&2; exit 2; }

# 正在跑的版本：账本最后一条的 pkg 去掉 .tar.gz
active=""
if [ -f "$LEDGER" ]; then
  active="$(tail -1 "$LEDGER" 2>/dev/null | python3 -c 'import json,sys
try:
    print(json.loads(sys.stdin.readline())["pkg"].replace(".tar.gz",""))
except Exception:
    print("")' 2>/dev/null || true)"
fi

# 发布名清单：目录 / tar.gz / sha256 三形态归一，按名字尾部的 YYYYMMDD-HHMMSS 排时间序
# （不能直接对整名排序——名字里 commit 在前、时间在后，字典序排的是 commit）
names="$(cd "$RELEASES" && {
  for d in topems-server-*; do
    [ -d "$d" ] && echo "$d"
  done
  for f in topems-server-*.tar.gz topems-server-*.tar.gz.sha256; do
    [ -f "$f" ] || continue
    b="${f%.tar.gz.sha256}"; b="${b%.tar.gz}"; echo "$b"
  done
} | sort -u | while IFS= read -r n; do
  ts="$(printf '%s' "$n" | sed -E 's/^.*-([0-9]{8}-[0-9]{6})$/\1/')"
  printf '%s\t%s\n' "$ts" "$n"
done | sort | cut -f2)"

[ -n "$names" ] || { echo "releases/ 下没有发布条目，无事可做"; exit 0; }

total="$(printf '%s\n' "$names" | wc -l | tr -d ' ')"
# 保留集合 = 最近 keep 份 + 在跑的那份
kept="$(printf '%s\n' "$names" | tail -n "$keep")"
[ -n "$active" ] && kept="$(printf '%s\n%s\n' "$kept" "$active" | sort -u)"

echo "REPO=$REPO  keep=$keep  条目=$total  在跑=${active:-<未知>}"
echo "--- 保留 ---"
printf '%s\n' "$kept" | sed 's/^/  keep /'

freed=0
echo "--- 删除 ---"
while IFS= read -r name; do
  [ -n "$name" ] || continue
  printf '%s\n' "$kept" | grep -qxF "$name" && continue
  for target in "$RELEASES/$name" "$RELEASES/$name.tar.gz" "$RELEASES/$name.tar.gz.sha256"; do
    [ -e "$target" ] || continue
    sz="$(du -sk "$target" 2>/dev/null | awk '{print $1}')"; sz="${sz:-0}"
    if [ "$dry_run" = "1" ]; then
      echo "  would rm ${target#$RELEASES/}  ($((sz/1024))M)"
    else
      rm -rf "$target"
      echo "  rm ${target#$RELEASES/}  ($((sz/1024))M)"
      freed=$((freed + sz))
    fi
  done
done <<< "$names"

if [ "$dry_run" = "1" ]; then
  echo "DRY-RUN 结束，未删除任何东西"
else
  echo "已释放 $((freed/1024))M；现存 $(ls -1 "$RELEASES" | wc -l | tr -d ' ') 个条目，$(du -sh "$RELEASES" | awk '{print $1}')"
fi