#!/bin/bash
# TOPEMS 运行日志本地归档（WS04 控制面）v2
#   为什么存在：GitHub Actions 日志只留 90 天（实测 1–90 天窗口全 200，90 天外 404 BlobNotFound），
#   且取日志必须 GET 跟随 302（HEAD 恒 401）。把失败 run 的日志提前落到本地，排障不依赖 GitHub 留存期。
#   用法：
#     topems-log-archive.sh                     # 常规轮：最近 7 天失败/取消 run，缺什么补什么
#     topems-log-archive.sh --run <id> [--force]  # 按需拉任意 run；--force 覆盖已归档的
#   产物：/home/tykj/gh-log-archive/YYYY-MM/<run_id>-<conclusion>.zip   逐 job 全量日志
#         /home/tykj/gh-log-archive/YYYY-MM/<run_id>-failed.txt      仅失败 job（翻起来快）
#   状态：/home/tykj/.local/state/log-archive.tsv / .fail.count
set -uo pipefail
REPO=paulwy/TOPEMS
ROOT=/home/tykj/gh-log-archive
STATE=/home/tykj/.local/state/log-archive.tsv
FAILN=/home/tykj/.local/state/log-archive.failcount
LOG=/home/tykj/.local/state/log-archive.log
ENVF=/home/tykj/.config/topems-webhook.env
KEEP_DAYS=60
MIN_FREE_GB=5
FAIL_ALERT=3          # 连续几轮下载失败才叫人（避免 GitHub 抖动时刷屏）
say(){ echo "$(date '+%F %T') $*" >> "$LOG"; }
notify(){             # notify <文本>：读 env 文件里的 TOPEMS_WEBHOOK，没有就只记日志
  local hook=""
  [ -r "$ENVF" ] && hook=$(grep -m1 '^TOPEMS_WEBHOOK=' "$ENVF" 2>/dev/null | cut -d= -f2-)
  hook=${hook:-${TOPEMS_WEBHOOK:-}}
  [ -z "$hook" ] && return 0
  curl -s -m 8 -H 'Content-Type: application/json' \
    -d "{\"msg_type\":\"text\",\"content\":{\"text\":\"[TOPEMS CI][log-archive@$(hostname -s)] $1\"}}" \
    "$hook" >/dev/null 2>&1 || say "webhook 发送失败"
}
mkdir -p "$ROOT" "$(dirname "$STATE")"; touch "$STATE" "$LOG"

free_gb=$(df -BG --output=avail "$ROOT" 2>/dev/null | tail -1 | tr -dc '0-9')
free_gb=${free_gb:-999}
if [ "$free_gb" -lt "$MIN_FREE_GB" ]; then
  say "SKIP 磁盘可用 ${free_gb}G < ${MIN_FREE_GB}G，本轮不下载"
  exit 0
fi

done_ok(){
  local id=$1
  grep -q "^$id	" "$STATE" 2>/dev/null
}

fetch(){                     # fetch <run_id> <conclusion> <force 0|1>
  local id=$1 concl=$2 force=${3:-0} ym file tmp n
  if [ "$force" != "1" ] && done_ok "$id"; then return 0; fi
  ym=$(date '+%Y-%m'); file="$ROOT/$ym/$id-$concl.zip"
  mkdir -p "$ROOT/$ym"; tmp="$file.part"
  for n in 1 2 3; do
    if curl -sL --fail -m 180 -o "$tmp" \
         -H "Authorization: Bearer $(gh auth token)" \
         "https://api.github.com/repos/$REPO/actions/runs/$id/logs" 2>/dev/null && [ -s "$tmp" ]; then
      mv -f "$tmp" "$file"
      # 只留失败 job 的日志，单独一份 txt：解 zip 翻 20 个 job 太慢
      : > "$ROOT/$ym/$id-failed.txt"
      timeout 120 gh run view "$id" --repo "$REPO" --log-failed > "$ROOT/$ym/$id-failed.txt" 2>/dev/null
      [ -s "$ROOT/$ym/$id-failed.txt" ] || rm -f "$ROOT/$ym/$id-failed.txt"
      # 同一 run 重复归档时先剔旧行，避免状态表堆重复
      grep -v "^$id	" "$STATE" > "$STATE.tmp" 2>/dev/null; mv -f "$STATE.tmp" "$STATE" 2>/dev/null || true
      printf '%s\t%s\t%s\t%s\n' "$id" "$concl" "$file" "$(stat -c %s "$file")" >> "$STATE"
      say "OK   $id ($concl) → $file $(stat -c %s "$file")B$([ -f "$ROOT/$ym/$id-failed.txt" ] && echo " +failed.txt $(stat -c %s "$ROOT/$ym/$id-failed.txt")B")"
      echo 0 > "$FAILN"; return 0
    fi
    sleep $((n*5))
  done
  rm -f "$tmp"
  say "FAIL $id ($concl) 三次下载失败（可能仍在打包，下一轮重试）"
  return 1
}

if [ "${1:-}" = "--run" ] && [ -n "${2:-}" ]; then
  force=0; [ "${3:-}" = "--force" ] && force=1
  concl=$(gh api "repos/$REPO/actions/runs/$2" --jq .conclusion 2>/dev/null); concl=${concl:-unknown}
  fetch "$2" "$concl" "$force"; rc=$?
  say "on-demand run=$2 force=$force rc=$rc"; exit $rc
fi

# 常规轮：最近 7 天，按天切片扫。/actions/runs 翻页上限 1000，7 天 2500+ 个 run，
# 单次 per_page=100 只能拿到最新 100 个（≈3 小时），必须按天 --paginate 才覆盖 7 天。
tot=0; new=0; fail=0; list_fail=0
for d in 6 5 4 3 2 1 0; do
  day_from=$(date -u -d "$d days ago" '+%Y-%m-%dT00:00:00Z')
  day_to=$(date -u -d "$((d-1)) days ago" '+%Y-%m-%dT00:00:00Z')
  if ! runs=$(gh api --paginate "repos/$REPO/actions/runs?per_page=100&created=$day_from..$day_to" \
        --jq '.workflow_runs[] | select(.status=="completed") | select(.conclusion=="failure" or .conclusion=="cancelled" or .conclusion=="timed_out" or .conclusion=="startup_failure") | "\(.id)\t\(.conclusion)"' 2>/dev/null); then
    say "FAIL 列表拉取失败 $day_from..$day_to（gh token / 网络）"
    list_fail=1; break
  fi
  while IFS=$'\t' read -r id concl; do
    [ -z "${id:-}" ] && continue
    tot=$((tot+1))
    done_ok "$id" && continue                    # 已归档：跳过且不计入 new
    if fetch "$id" "$concl" 0; then new=$((new+1)); else fail=$((fail+1)); fi
  done <<< "$runs"
done

# 列表拉不到（token 过期 / 网络断）必须留个红点：没人盯的时候 systemctl status 是唯一线索
if [ "$list_fail" -eq 1 ]; then
  c=$(cat "$FAILN" 2>/dev/null || echo 0); c=$((c+1)); echo "$c" > "$FAILN"
  notify "日志归档列表拉取失败（gh token / 网络），本轮中断，连续第 ${c} 轮"
  say "ALERT 列表拉取失败，已发飞书，exit 1"; exit 1
fi

# 连续失败告警：token 过期 / 网络断时不能静默
if [ "$fail" -gt 0 ]; then
  c=$(cat "$FAILN" 2>/dev/null || echo 0); c=$((c+1)); echo "$c" > "$FAILN"
  if [ "$c" -ge "$FAIL_ALERT" ]; then
    notify "日志归档连续 ${c} 轮下载失败，最近一轮失败 ${fail} 个 run，检查 gh token / 网络"
    say "ALERT 连续 ${c} 轮失败，已发飞书"; echo 0 > "$FAILN"
  fi
elif [ "$tot" -gt 0 ]; then
  echo 0 > "$FAILN"
fi

# 清理超期归档
find "$ROOT" -type f \( -name '*.zip' -o -name '*-failed.txt' \) -mtime +"$KEEP_DAYS" -delete 2>/dev/null
say "round done: failure_runs=$tot new=$new fail=$fail keep=${KEEP_DAYS}d free=${free_gb}G size=$(du -sh "$ROOT" 2>/dev/null | cut -f1)"
exit 0
