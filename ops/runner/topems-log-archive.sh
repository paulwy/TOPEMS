#!/bin/bash
# TOPEMS 运行日志本地归档（WS04 控制面）v3
#   为什么存在：GitHub Actions 日志只留 90 天（实测 1–90 天窗口全 200，90 天外 404 BlobNotFound），
#   且取日志必须 GET 跟随 302（HEAD 恒 401）。把失败 run 的日志提前落到本地，排障不依赖 GitHub 留存期。
#   用法：
#     topems-log-archive.sh                     # 常规轮：最近 7 天失败/取消 run，缺什么补什么
#     MAX_NEW=200 topems-log-archive.sh         # 放宽单轮新下载上限（默认 60，首次全量回填用）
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
MAX_NEW=${MAX_NEW:-60}  # 每轮最多新下载几个 run：7 天全量回填 ~950 个，一轮干完会跑几十倍于 timer 周期

# gh token 只取一次：fetch() 每次下载都要用，原先是 $(gh auth token) 在循环里反复起进程（单轮最多 60 次），
# 且不加超时——gh 卡在 token 刷新时 curl 还没启动就挂住，只能靠 timer 侧 TimeoutStartSec 兜底。
# 取不到 token 时直接判该 run 失败，不再白跑 3 轮 curl（每轮 -m 180，最坏 540s + 30s sleep）。
# 注意：必须「函数内赋值全局变量」，不能用 tok=$(gh_token) 取回显——
# $(...) 会开子 shell，缓存赋值只留在子 shell 里，父 shell 依然为空，每次调用都要重起 gh 进程
# （2026-12-26 实测：两种写法第 1、2 次分别为 55ms / 54ms，证明回显法缓存无效）。
GH_TOKEN_CACHE=""
gh_token_init(){
  [ -n "$GH_TOKEN_CACHE" ] && return 0
  GH_TOKEN_CACHE=$(timeout 30 gh auth token 2>/dev/null) || GH_TOKEN_CACHE=""
  [ -n "$GH_TOKEN_CACHE" ]
}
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

# 单实例锁：timer、手动 --run、排障时手敲，三者并发会把同一个 run 写两遍（本轮实测过）
LOCK=/home/tykj/.local/state/log-archive.lock
exec 9>"$LOCK"
flock -n 9 || { echo "$(date '+%F %T') SKIP 已有实例在跑（$LOCK）" >> "$LOG"; exit 0; }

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
  if ! gh_token_init; then say "FAIL $id 取不到 gh token（超时/未登录），本轮跳过"; return 1; fi
  for n in 1 2 3; do
    if curl -sL --fail -m 180 -o "$tmp" \
         -H "Authorization: Bearer $GH_TOKEN_CACHE" \
         "https://api.github.com/repos/$REPO/actions/runs/$id/logs" 2>/dev/null && [ -s "$tmp" ]; then
      sz=$(stat -c %s "$tmp" 2>/dev/null || echo 0)
      if [ "$sz" -lt 1024 ]; then     # 空 zip = 这个 run 没有 job 日志，别留个假文件
        rm -f "$tmp"
        printf 'no job logs (run %s, %s)\n' "$id" "$concl" > "$ROOT/$ym/$id-empty.txt"
        grep -v "^$id	" "$STATE" > "$STATE.tmp" 2>/dev/null; mv -f "$STATE.tmp" "$STATE" 2>/dev/null || true
        printf '%s\t%s\t%s\t%s\n' "$id" "$concl" "$ROOT/$ym/$id-empty.txt" 0 >> "$STATE"
        say "EMPTY $id ($concl) 无 job 日志（${sz}B），记 -empty 标记"
        echo 0 > "$FAILN"; return 3
      fi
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
  concl=$(timeout 60 gh api "repos/$REPO/actions/runs/$2" --jq .conclusion 2>/dev/null); concl=${concl:-unknown}
  fetch "$2" "$concl" "$force"; rc=$?
  say "on-demand run=$2 force=$force rc=$rc"; exit $rc
fi

# 常规轮：最近 7 天，按天切片扫。/actions/runs 翻页上限 1000，7 天 2500+ 个 run，
# 单次 per_page=100 只能拿到最新 100 个（≈3 小时），必须按天 --paginate 才覆盖 7 天。
tot=0; new=0; empty=0; fail=0; list_fail=0; capped=0
for d in 6 5 4 3 2 1 0; do
  day_from=$(date -u -d "$d days ago" '+%Y-%m-%dT00:00:00Z')
  day_to=$(date -u -d "$((d-1)) days ago" '+%Y-%m-%dT00:00:00Z')
  if ! runs=$(timeout 300 gh api --paginate "repos/$REPO/actions/runs?per_page=100&created=$day_from..$day_to" \
        --jq '.workflow_runs[] | select(.status=="completed") | select(.conclusion=="failure" or .conclusion=="cancelled" or .conclusion=="timed_out" or .conclusion=="startup_failure") | "\(.id)\t\(.conclusion)"' 2>/dev/null); then
    say "FAIL 列表拉取失败 $day_from..$day_to（gh token / 网络）"
    list_fail=1; break
  fi
  while IFS=$'\t' read -r id concl; do
    [ -z "${id:-}" ] && continue
    tot=$((tot+1))
    done_ok "$id" && continue                    # 已归档：跳过且不计入 new
    if [ $((new + empty)) -ge "$MAX_NEW" ]; then capped=1; break; fi
    fetch "$id" "$concl" 0; rc=$?
    case $rc in
      0) new=$((new+1)) ;;                       # 归档成功
      3) empty=$((empty+1)) ;;                   # 无 job 日志，记 -empty
      *) fail=$((fail+1)) ;;                     # 下载失败，下一轮重试
    esac
  done <<< "$runs"
  [ "$capped" -eq 1 ] && break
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
find "$ROOT" -type f \( -name '*.zip' -o -name '*-failed.txt' -o -name '*-empty.txt' \) -mtime +"$KEEP_DAYS" -delete 2>/dev/null
say "round done: failure_runs=$tot new=$new empty=$empty fail=$fail capped=$capped keep=${KEEP_DAYS}d free=${free_gb}G size=$(du -sh "$ROOT" 2>/dev/null | cut -f1)"
exit 0
