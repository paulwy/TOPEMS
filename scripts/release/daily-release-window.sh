#!/bin/bash
# =====================================================================
# daily-release-window.sh — 「一天至少发一次」的兜底窗口
# =====================================================================
# 定位：fastlane-release.sh 每 5 分钟看一次 origin/main，只有「有新提交」才发。
#       一旦出现「有提交但发不出去」的长期阻塞（破坏性迁移等待、构建失败进黑名单、
#       限速挤掉、机器刚恢复），可以一整天零发布而没人发现。本脚本每天固定时刻跑
#       一次，先量化新鲜度，陈旧且无阻塞就强制发一轮，保证每天至少有一版上线。
#
# 判据（只读文件，不连库）：
#   node scripts/ci/check-release-freshness.mjs --ledger <生产台账> [--skip-log ...]
#   GREEN → 当天已发布过，不重复构建（省一次 4~5 小时预算）
#   RED   → 陈旧或同一阻塞原因连续 ≥6 次 → 进入兜底发布
#
# 兜底发布与快车道的区别只有三条：跳过 MIN_INTERVAL、放开 MAX_PER_HOUR、TIP_AGE=0。
# 其余守卫（PAUSE、run.lock、迁移闸门、失败拉黑、安装回滚）全部照旧，一条都不绕。
#
# 调用：
#   ./daily-release-window.sh --check   # 只报新鲜度，不发
#   ./daily-release-window.sh --run     # 兜底一轮（launchd 每天 10:00）
#
# 退出码：0 = 当天已发布（GREEN，或兜底后转 GREEN）；3 = 判定不了（台账取不到/用法问题，
#         明确不做兜底发布）；4 = 兜底跑过但台账仍为 RED（未达成，需人工介入）。
#         注意 fastlane 的「跳过」是 exit 0，本脚本绝不用它的 rc 当发布成功。
# =====================================================================
set -uo pipefail

SELF_DIR="$(cd "$(dirname "$0")" && pwd)"
if [ -n "${TOPEMS_REPO:-}" ]; then
  REPO="$TOPEMS_REPO"
elif [ -e "$SELF_DIR/../../.git" ]; then
  REPO="$(cd "$SELF_DIR/../.." && pwd)"
else
  REPO="$HOME/TOPEMS"
fi
DIR="${TOPEMS_FASTLANE_DIR:-$HOME/topems-release}"
PROD="${TOPEMS_PROD_HOST:-topems-prod}"
PROD_REPO="${TOPEMS_PROD_REPO:-/Users/xingzhai/topems}"
LOG="$DIR/daily.log"
SNAPSHOT="$DIR/ledger-snapshot.jsonl"
MAX_AGE_HOURS="${TOPEMS_RELEASE_MAX_AGE_HOURS:-24}"
SKIP_STREAK="${TOPEMS_RELEASE_SKIP_STREAK:-6}"

MODE="run"
for a in "$@"; do
  case "$a" in
    --check) MODE="check" ;;
    --run) MODE="run" ;;
    -h|--help) sed -n '2,25p' "$0"; exit 0 ;;
    *) echo "未知参数: $a" >&2; exit 2 ;;
  esac
done

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin:${PATH:-}"
mkdir -p "$DIR"
log() { printf '%s %s\n' "$(date '+%F %T')" "$*" | tee -a "$LOG"; }

log "== 每日发布窗口（模式=${MODE}）"

# 1) 取生产台账快照：新鲜度的唯一判据是 install-release.sh 写的台账，不接受本机日志替代
if ! scp -q -o BatchMode=yes -o ConnectTimeout=10 "$PROD:$PROD_REPO/ops/release-ledger.jsonl" "$SNAPSHOT" 2>>"$LOG"; then
  log "跳过：取不到生产发布台账（$PROD:$PROD_REPO/ops/release-ledger.jsonl），无法判定新鲜度，本轮不做兜底发布"
  exit 3
fi

# 2) 判新鲜度（0=GREEN，1=RED，2=用法/台账问题）
node "$REPO/scripts/ci/check-release-freshness.mjs" --ledger "$SNAPSHOT" \
  --skip-log "$DIR/skip-log.jsonl" --max-age-hours "$MAX_AGE_HOURS" --skip-streak "$SKIP_STREAK" 2>&1 | tee -a "$LOG"
fresh_rc=${PIPESTATUS[0]}
if [ "$fresh_rc" -eq 2 ]; then
  log "跳过：新鲜度判定失败（用法或台账问题），本轮不做兜底发布"
  exit 3
fi
if [ "$fresh_rc" -eq 0 ]; then
  log "当天已发布过（新鲜度 GREEN），不做重复发布"
  exit 0
fi

if [ "$MODE" = "check" ]; then
  log "检查模式：判定为 RED，需要兜底发布（--run 才会真正发）"
  exit 0
fi

if [ -f "$DIR/PAUSE" ]; then
  log "跳过：存在 $DIR/PAUSE 暂停开关，人工恢复后下一轮再发"
  exit 0
fi

# 3) 兜底发布：只放开限速，守卫全部保留
log "兜底发布：放开 MIN_INTERVAL / MAX_PER_HOUR，TIP_AGE=0，其余守卫照旧"
TOPEMS_FASTLANE_MIN_INTERVAL=0 \
TOPEMS_FASTLANE_MAX_PER_HOUR=99 \
TOPEMS_FASTLANE_TIP_AGE=0 \
TOPEMS_FASTLANE_TRIGGER=daily-window \
  bash "$REPO/scripts/release/fastlane-release.sh" --run >>"$LOG" 2>&1
rc=$?

# fastlane 的「跳过」也是 exit 0（skip 属正常退出），所以「rc=0」不能当成发布成功。
# 这里必须回读 status.json 并把「跳过原因」原样打进 daily.log，再以台账重新判定：
# 只有台账真的前进（GREEN）才算兜底达成，否则 exit 4 让 launchd/巡检看到红。
if [ -f "$DIR/status.json" ]; then
  action="$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1])).get("action",""), end="")' "$DIR/status.json" 2>/dev/null || true)"
  reason="$(python3 -c 'import json,sys;print(json.load(open(sys.argv[1])).get("reason",""), end="")' "$DIR/status.json" 2>/dev/null || true)"
  log "兜底一轮结果：fastlane rc=${rc} action=${action:-未知} reason=${reason:-无}"
fi

scp -q -o BatchMode=yes -o ConnectTimeout=10 "$PROD:$PROD_REPO/ops/release-ledger.jsonl" "$SNAPSHOT" 2>>"$LOG" || true
node "$REPO/scripts/ci/check-release-freshness.mjs" --ledger "$SNAPSHOT" \
  --skip-log "$DIR/skip-log.jsonl" --max-age-hours "$MAX_AGE_HOURS" --skip-streak "$SKIP_STREAK" 2>&1 | tee -a "$LOG"
fresh_after=${PIPESTATUS[0]}

if [ "$fresh_after" -ne 0 ]; then
  log "当天仍未发布（新鲜度仍为 RED）：兜底未达成，需人工介入（看 $DIR/fastlane.log 与 $DIR/status.json）"
  exit 4
fi
log "兜底达成：生产台账已前进到当天"
exit 0
