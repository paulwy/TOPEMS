#!/bin/bash
# =====================================================================
# rollback-web.sh — 前端自愈 / 应急回滚到上一份脚本发布且验真通过的版本
# =====================================================================
# 背景：health-gate 发现 current 缺 VERSION / 指针断裂 / 无发布日志（手工切过）时，
# 不能只告警等人——要能自动退回账本/日志里最近一份仍然可用的脚本发布版本。
#
# 候选来源（时间倒序，去重保序）：
#   1. logs/web-release.log 的 "publish done name=<X>" / "rollback done name=<X>"；
#   2. deploy-registry.tsv 中 kind=web|rollback、target=topems-web-* 的记录（兜底）。
# 逐个过 verify-web-release.sh --name（目录存在 / VERSION name 一致 / index.html 非空），
# 取第一个通过的；current 自身跳过。切换走 switch-web-link.sh（唯一写 current 的入口）。
#
# 用法:
#   bash rollback-web.sh                  # 自动挑最近一份可用候选回滚
#   bash rollback-web.sh --to <目录名>    # 回滚到指定版本
#   bash rollback-web.sh --dry-run        # 只打印候选与计划，不切换
#   bash rollback-web.sh --quiet
#
# 退出码: 0 已回滚（或当前已合规）；1 无可用候选；2 参数错误；3 发布锁被占用
# =====================================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="${TOPEMS_REPO:-$(cd "$SCRIPT_DIR/../.." && pwd)}"
DIST_ROOT="${TOPEMS_DIST_ROOT:-$REPO/dist}"
LOG="$REPO/logs/web-release.log"
REGISTRY="${TOPEMS_DEPLOY_REGISTRY:-$REPO/deploy-registry.tsv}"
LOCK="$REPO/scripts/release/release-lock.sh"
VERIFY="$SCRIPT_DIR/verify-web-release.sh"
SWITCH="$SCRIPT_DIR/switch-web-link.sh"
DEPLOY_RECORD="$REPO/scripts/ops/deploy-record.sh"

TO=""
DRY=0
QUIET=0
REASON="rollback-self-heal"

while [ $# -gt 0 ]; do
  case "$1" in
    --to) TO="${2:-}"; shift 2 ;;
    --to=*) TO="${1#--to=}"; shift ;;
    --dry-run) DRY=1; shift ;;
    --quiet) QUIET=1; shift ;;
    --reason) REASON="${2:-}"; shift 2 ;;
    --reason=*) REASON="${1#--reason=}"; shift ;;
    -h|--help) sed -n '2,30p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

log() { printf '%s %s\n' "$(date '+%F %T')" "$*" | tee -a "$LOG" >&2; }
say() { [ "$QUIET" -eq 1 ] || echo "$*"; }

CUR="$(readlink "$DIST_ROOT/current" 2>/dev/null || true)"
CUR="${CUR%/}"

# ── 候选清单：python 解析日志 + 台账，倒序去重，每行一个目录名 ──
list_candidates() {
  python3 - "$LOG" "$REGISTRY" <<'PY'
import re, sys, os
log, reg = sys.argv[1], sys.argv[2]
names = []
seen = set()
def add(n):
    if re.fullmatch(r"topems-web-[A-Za-z0-9-]+", n) and n not in seen:
        seen.add(n); names.append(n)
if os.path.isfile(log):
    for line in open(log, encoding="utf-8", errors="replace"):
        m = re.search(r"(?:publish|rollback) done name=(\S+)", line)
        if m: add(m.group(1))
if os.path.isfile(reg):
    for line in open(reg, encoding="utf-8", errors="replace"):
        if line.startswith("#"): continue
        parts = line.rstrip("\n").split("\t")
        if len(parts) >= 4 and parts[2] in ("web", "rollback"):
            add(parts[3])
for n in reversed(names):
    print(n)
PY
}

if [ -n "$TO" ]; then
  case "$TO" in topems-web-*) ;; *) echo "--to 必须是 topems-web-* 目录名: $TO" >&2; exit 2 ;; esac
  CANDIDATES="$TO"
else
  CANDIDATES="$(list_candidates)"
fi

TARGET=""
while IFS= read -r c; do
  [ -n "$c" ] || continue
  [ "$c" != "$CUR" ] || continue
  if VOUT="$(bash "$VERIFY" --dist-root "$DIST_ROOT" --name "$c" 2>&1)"; then
    TARGET="$c"; break
  fi
  say "候选 $c 未通过验真，跳过：${VOUT#FAIL: }"
done <<< "$CANDIDATES"

if [ -z "$TARGET" ]; then
  echo "FAIL: 没有可回滚的脚本发布版本（current=${CUR:-空}）" >&2
  exit 1
fi

say "选定回滚目标: ${TARGET}（current=${CUR:-无}）"

if [ "$DRY" -eq 1 ]; then
  say "[dry-run] 将由 $SWITCH 切换到 ${TARGET}，reason=$REASON"
  exit 0
fi

# 持发布锁：与 publish-web / install-release 互斥，避免切换交错。
if ! bash "$LOCK" acquire "rollback-web $TARGET" --pid "$$"; then
  echo "发布锁被占用，未做任何改动" >&2
  exit 3
fi
trap 'bash "$LOCK" release --pid "$$" >/dev/null 2>&1 || true' EXIT

bash "$SWITCH" "$TARGET" --reason "$REASON"

if [ -x "$DEPLOY_RECORD" ]; then
  bash "$DEPLOY_RECORD" --kind rollback --target "$TARGET" \
    --note "rollback-web 自愈/回滚（prev=${CUR:-无}，reason=${REASON}）" \
    --operator "${USER:-unknown}" >/dev/null 2>&1 || \
    log "deploy-registry 登记失败（不影响已切换版本，需人工补登记）"
fi

log "rollback done name=$TARGET prev=${CUR:-无}"
say "OK rolled back to $TARGET"
