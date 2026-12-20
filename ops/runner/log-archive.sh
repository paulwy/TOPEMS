#!/bin/bash
# TOPEMS 运行日志本地归档（WS04 控制面）
#   目的：GitHub Actions 日志只保留 90 天（实测 1-90 天窗口全部 200，90 天外 404 BlobNotFound），
#        且取日志必须 GET 跟随 302（HEAD 恒 401）。把「失败/取消」的 run 日志落在本地，
#        排障时不依赖 GitHub 留存期与网络。
#   用法：
#     topems-log-archive.sh              # 常规：扫最近 7 天失败/取消 run，缺什么补什么
#     topems-log-archive.sh --run <id>   # 按需：拉任意一个 run（成功也拉）
#   产物：/home/tykj/gh-log-archive/YYYY-MM/<run_id>-<conclusion>.zip
#        状态：/home/tykj/.local/state/log-archive.tsv（run_id \t conclusion \t 文件 \t 字节）
set -uo pipefail
REPO=paulwy/TOPEMS
ROOT=/home/tykj/gh-log-archive
STATE=/home/tykj/.local/state/log-archive.tsv
LOG=/home/tykj/.local/state/log-archive.log
KEEP_DAYS=60
MIN_FREE_GB=5
say(){ echo "$(date '+%F %T') $*" >> "$LOG"; }
mkdir -p "$ROOT" "$(dirname "$STATE")"; touch "$STATE" "$LOG"

free_gb=$(df -BG --output=avail "$ROOT" 2>/dev/null | tail -1 | tr -dc '0-9')
free_gb=${free_gb:-999}
if [ "$free_gb" -lt "$MIN_FREE_GB" ]; then
  say "SKIP 磁盘可用 ${free_gb}G < ${MIN_FREE_GB}G，本轮不下载"
  exit 0
fi

fetch(){                     # fetch <run_id> <conclusion>
  local id=$1 concl=$2 ym file tmp n
  if grep -q "^$id	" "$STATE" 2>/dev/null; then return 0; fi
  ym=$(date '+%Y-%m'); file="$ROOT/$ym/$id-$concl.zip"
  mkdir -p "$ROOT/$ym"; tmp="$file.part"
  for n in 1 2 3; do
    if curl -sL --fail -m 120 -o "$tmp" \
         -H "Authorization: Bearer $(gh auth token)" \
         "https://api.github.com/repos/$REPO/actions/runs/$id/logs" 2>/dev/null && [ -s "$tmp" ]; then
      mv -f "$tmp" "$file"
      printf '%s\t%s\t%s\t%s\n' "$id" "$concl" "$file" "$(stat -c %s "$file")" >> "$STATE"
      say "OK   $id ($concl) → $file $(stat -c %s "$file")B"
      return 0
    fi
    sleep $((n*5))
  done
  rm -f "$tmp"
  say "FAIL $id ($concl) 三次下载失败（可能仍在打包，下一轮重试）"
  return 1
}

if [ "${1:-}" = "--run" ] && [ -n "${2:-}" ]; then
  concl=$(gh api "repos/$REPO/actions/runs/$2" --jq .conclusion 2>/dev/null); concl=${concl:-unknown}
  fetch "$2" "$concl"; rc=$?
  say "on-demand run=$2 rc=$rc"; exit $rc
fi

# 常规轮：最近 7 天、结论为 failure/cancelled/timed_out/startup_failure
since=$(date -u -d '7 days ago' '+%Y-%m-%dT%H:%M:%SZ')
tot=0; new=0
while IFS=$'\t' read -r id concl; do
  [ -z "${id:-}" ] && continue
  tot=$((tot+1))
  if grep -q "^$id	" "$STATE" 2>/dev/null; then continue; fi   # 已归档，跳过且不计入 new
  fetch "$id" "$concl" && new=$((new+1))
done < <(gh api "repos/$REPO/actions/runs?per_page=100&created=>=$since" \
           --jq '.workflow_runs[] | select(.status=="completed") | select(.conclusion=="failure" or .conclusion=="cancelled" or .conclusion=="timed_out" or .conclusion=="startup_failure") | "\(.id)\t\(.conclusion)"' 2>/dev/null)

# 清理超期归档
find "$ROOT" -type f -name '*.zip' -mtime +"$KEEP_DAYS" -delete 2>/dev/null
say "round done: failure_runs=$tot new=$new keep=${KEEP_DAYS}d free=${free_gb}G size=$(du -sh "$ROOT" 2>/dev/null | cut -f1)"
exit 0
