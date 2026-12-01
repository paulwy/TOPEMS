#!/usr/bin/env bash
# 插队巡检（建议 30 分钟一次）：migration-order + status-vocab + 远端未合并插队扫描
# ---------------------------------------------------------------------------
# 背景：同事本地账本 max 落后是常态，2026-12-01 一天内出现 8 批插队迁移，
# 共同缺陷是「只有 ENABLE RLS + policy，缺 FORCE + topems_app 授权」。
# 看板绿灯有时效：它复跑的是那一刻的工作区，同事一 push，绿就变红。
#
# 判据（任一命中即 RED）：
#   1. check-migration-order.py 非 0（本地磁盘上有 < 账本 max 且未应用的版本）
#   2. audit-status-vocabulary.mjs --gate 非 0（出现未登记状态字面量）
#   3. origin/main 上有、账本里没有、且版本号 < 账本 max（已进远端仓库的插队，
#      本地还没 pull 也能发现）
#
# 输出契约（给定时任务的 AI 读）：
#   绿：PATROL_RESULT=GREEN <摘要>
#   红：PATROL_RESULT=RED，随后每个红因一行 `REASON: ...`
#
# 用法：bash scripts/ci/patrol-migration-drift.sh [--no-fetch]
set -uo pipefail

cd "$(dirname "$0")/../.." || exit 2
DSN="${TOPEMS_AUDIT_DSN:-dbname=topems_prod}"
NO_FETCH=0
[ "${1:-}" = "--no-fetch" ] && NO_FETCH=1

REASONS=""
add_reason() { REASONS="${REASONS}REASON: $1
"; }

# ---------- 1. 本地迁移版本顺序 ----------
MO_OUT="$(TOPEMS_AUDIT_DSN="$DSN" python3 scripts/ci/check-migration-order.py 2>&1)"
MO_RC=$?
if [ "$MO_RC" -ne 0 ]; then
  HITS="$(printf '%s\n' "$MO_OUT" | grep -vE '^(说明|修法)(（[^）]*）)?：' | grep -v '^$' | head -6)"
  if [ -n "$HITS" ]; then
    while IFS= read -r line; do add_reason "MIG-ORDER $(printf '%s' "$line" | sed 's/^[[:space:]]*//')"; done <<< "$HITS"
  else
    add_reason "MIG-ORDER rc=$MO_RC（跑 check-migration-order.py 看详情）"
  fi
fi

# ---------- 2. 状态词表 ----------
SV_OUT="$(node scripts/audit-status-vocabulary.mjs --gate 2>&1)"
SV_RC=$?
if [ "$SV_RC" -ne 0 ]; then
  HITS="$(printf '%s\n' "$SV_OUT" | grep -E '未登记状态字面量|^ *\+ ' | head -8)"
  if [ -n "$HITS" ]; then
    while IFS= read -r line; do add_reason "STATUS-VOCAB $(printf '%s' "$line" | sed 's/^[[:space:]]*//')"; done <<< "$HITS"
  else
    add_reason "STATUS-VOCAB rc=$SV_RC（跑 audit-status-vocabulary.mjs --gate 看详情）"
  fi
fi

# ---------- 3. 远端未合并插队 ----------
REMOTE_CHECK="skipped"
if [ "$NO_FETCH" -eq 0 ]; then
  if git fetch --quiet origin main 2>/dev/null; then REMOTE_CHECK="ok"; else REMOTE_CHECK="fetch-failed"; fi
fi

LEDGER_MAX="$(psql "$DSN" -tAc "select coalesce(max(version),0) from public._sqlx_migrations" 2>/dev/null | tr -d ' ')"
LEDGER_ALL="$(psql "$DSN" -tAc "select version::text from public._sqlx_migrations" 2>/dev/null | sort -u)"

if [ -n "$LEDGER_MAX" ] && [ "$REMOTE_CHECK" = "ok" ]; then
  REMOTE_VERS="$(git ls-tree -r --name-only origin/main -- database/migrations 2>/dev/null \
    | sed -n 's#^database/migrations/\([0-9]\{14\}\)_.*#\1#p' | sort -u)"
  if [ -n "$REMOTE_VERS" ]; then
    INSERTED="$(comm -23 <(printf '%s\n' "$REMOTE_VERS") <(printf '%s\n' "$LEDGER_ALL") | awk -v m="$LEDGER_MAX" 'NF && $1 < m')"
    if [ -n "$INSERTED" ]; then
      while IFS= read -r v; do
        [ -n "$v" ] && add_reason "REMOTE-INSERTED $v 已进 origin/main、账本无、且 < max $LEDGER_MAX（pull 后会插队）"
      done <<< "$INSERTED"
    fi
  fi
fi

# ---------- 输出 ----------
TS="$(date '+%Y-%m-%d %H:%M:%S')"
if [ -n "$REASONS" ]; then
  echo "PATROL_RESULT=RED at $TS"
  printf '%s' "$REASONS"
  echo "HINT: 改号到 > ${LEDGER_MAX:-?}；补 FORCE ROW LEVEL SECURITY + GRANT SELECT,INSERT,UPDATE,DELETE ... TO topems_app；apply-forward --only 后登记 manifest；status-vocab 用 --write-report"
  exit 1
fi
echo "PATROL_RESULT=GREEN at $TS | ledger_max=${LEDGER_MAX:-?} remote=$REMOTE_CHECK status_vocab=pass migration_order=pass"
exit 0
