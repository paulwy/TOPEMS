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
#      例外：已登记 database/baseline/post-anchor-frozen.json 的冻结迁移只出
#      NOTE: REMOTE-FROZEN，不计 RED（与 check-migration-order.py 的 R2 WARN 同口径）
#
# 输出契约（给定时任务的 AI 读）：
#   绿：PATROL_RESULT=GREEN <摘要>，退出码 0（摘要里 frozen=N 表示命中 N 条冻结迁移）
#   红：PATROL_RESULT=RED，随后每个红因一行 `REASON: ...`，退出码 1
#   错：PATROL_RESULT=ERROR，随后 `REASON: DB-UNREACHABLE ...`，退出码 3
#       —— 库连不上 / 正在启动不是迁移插队，不得记成 RED
#       （2026-12-02 22:49 Postgres 重启撞上巡检窗口，误报过一次 MIG-ORDER RED）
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

# 只提示、不判红的条目（如已登记的锚点前冻结迁移）
NOTES=""
add_note() { NOTES="${NOTES}NOTE: $1
"; }

CONN_ERR=""
add_conn_err() { CONN_ERR="${CONN_ERR}REASON: DB-UNREACHABLE $1
"; }
# psql 输出命中这些就是在说"库不可达"，不是判据命中
looks_like_conn_err() {
  grep -qiE 'could not connect|connection to server|the database system is (starting up|shutting down)|FATAL:|No such file or directory.*PGSQL|Connection refused|timeout expired' <<< "$1"
}

# ---------- 0. 账本预检（连不上 ≠ 迁移插队；PG 重启撞窗口时退避重试） ----------
export PGCONNECT_TIMEOUT="${PGCONNECT_TIMEOUT:-5}"
LEDGER_MAX=""
DB_ERR=""
for attempt in 1 2 3 4; do
  DB_OUT="$(psql "$DSN" -tAc "select coalesce(max(version),0) from public._sqlx_migrations" 2>&1)"
  if [ $? -eq 0 ]; then
    LEDGER_MAX="$(printf '%s' "$DB_OUT" | tr -d ' ')"
    break
  fi
  DB_ERR="$(printf '%s' "$DB_OUT" | tr '\n' ' ' | cut -c1-300)"
  [ "$attempt" -lt 4 ] && sleep $(( attempt * 3 ))
done
if [ -z "$LEDGER_MAX" ]; then
  TS="$(date '+%Y-%m-%d %H:%M:%S')"
  echo "PATROL_RESULT=ERROR at $TS | db=unreachable ledger_max=? remote=? status_vocab=? migration_order=? snapshot=skipped"
  add_conn_err "账本查询失败（退避重试 4 次仍失败）：${DB_ERR:-psql 无输出}"
  printf '%s' "$CONN_ERR"
  echo "HINT: 这不是迁移插队。先确认 Postgres 是否在运行或重启中（pg_isready、brew services list | grep postgres），库恢复后重跑本脚本"
  exit 3
fi

# ---------- 0b. 账本快照（供没有 psql 的评审机离线对账） ----------
# 为什么：I1(immutability)/R2(order) 两条门禁要 DSN 才真跑、CI 里没有接线，于是「改号」
# 「改已应用迁移的字节 + 同步改 checksums.txt」对 CI 完全不可见（checksums 由 PR 自己改，
# 校验是自证闭环）。这里把账本导成 JSON，评审侧读快照判「版本号是否已 applied / checksum 是否
# 与磁盘一致」。#2740（20261228154651→20270102081600）就是这类改动被静态判据整条放行的例子。
#
# 契约：本地始终写 ${TOPEMS_PATROL_SNAPSHOT_DIR:-ops/patrol}/ledger-latest.json（该目录已 gitignore）；
# TOPEMS_LEDGER_SNAPSHOT_PUBLISH=1 时再发布到 ops/ledger-snapshot 分支（单文件分支，永不碰 main）。
# 失败一律只提示（SNAPSHOT-WARN 行）不改 rc —— 快照是给评审用的旁证，不能反过来把巡检判红。
SNAPSHOT_STATE="skipped"
SNAP_WARN=""
SNAPSHOT_DIR="${TOPEMS_PATROL_SNAPSHOT_DIR:-ops/patrol}"
SNAPSHOT_OUT="${SNAPSHOT_DIR}/ledger-latest.json"
SNAPSHOT_RAW="$(mktemp 2>/dev/null || printf '/tmp/patrol-ledger.%s' "$$")"
if mkdir -p "$SNAPSHOT_DIR" 2>/dev/null; then
  psql "$DSN" -tA -F'|' -c \
    "select version::text, encode(checksum,'hex'), success::text, coalesce(installed_on::text,'') from public._sqlx_migrations order by version" \
    > "$SNAPSHOT_RAW" 2>&1
  SNAP_RC=$?
  if [ "$SNAP_RC" -eq 0 ] && python3 scripts/ci/export-migration-ledger.py \
       --in "$SNAPSHOT_RAW" --source "${TOPEMS_PATROL_DSN_LABEL:-prod}" --out "$SNAPSHOT_OUT" >/dev/null 2>&1; then
    SNAPSHOT_STATE="ok"
    cp -f "$SNAPSHOT_OUT" "${SNAPSHOT_DIR}/ledger-$(date '+%Y%m%d%H%M').json" 2>/dev/null || true
    # 只留最近 24 期（30 分钟一轮 ≈ 12 小时），避免把跑批机器的盘吃满
    # 保留最近 24 期（用 python 排序删除：patrol 跑在 macOS，BSD find 没有 -printf）
    python3 -c 'import glob,os,sys;d=sys.argv[1];fs=sorted(glob.glob(os.path.join(d,"ledger-[0-9]*.json")),key=os.path.getmtime,reverse=True);[os.remove(p) for p in fs[24:] if os.path.exists(p)]' "$SNAPSHOT_DIR" >/dev/null 2>&1 || true
    if [ "${TOPEMS_LEDGER_SNAPSHOT_PUBLISH:-0}" = "1" ]; then
      if python3 scripts/ci/publish-ledger-snapshot.py --file "$SNAPSHOT_OUT" >/dev/null 2>&1; then
        SNAPSHOT_STATE="ok+pushed"
      else
        SNAP_WARN="SNAPSHOT-WARN 本地快照已写，但发布到 ops/ledger-snapshot 失败（检查该机 gh 登录态与网络）"
      fi
    fi
  else
    SNAPSHOT_STATE="failed"
    SNAP_WARN="SNAPSHOT-WARN 账本快照导出失败（只提示，不影响结论）：$(tail -3 "$SNAPSHOT_RAW" 2>/dev/null | tr '\n' ' ' | cut -c1-200)"
  fi
  rm -f "$SNAPSHOT_RAW" 2>/dev/null || true
else
  SNAPSHOT_STATE="dir-failed"
  SNAP_WARN="SNAPSHOT-WARN 快照目录不可写：${SNAPSHOT_DIR}（只提示）"
fi

# ---------- 1. 本地迁移版本顺序 ----------
MO_OUT="$(TOPEMS_AUDIT_DSN="$DSN" python3 scripts/ci/check-migration-order.py 2>&1)"
MO_RC=$?
if [ "$MO_RC" -ne 0 ]; then
  if looks_like_conn_err "$MO_OUT"; then
    add_conn_err "check-migration-order.py 连库失败：$(printf '%s\n' "$MO_OUT" | grep -iE 'could not connect|connection to server|FATAL|starting up|Connection refused|timeout' | head -1 | sed 's/^[[:space:]]*//')"
  else
    HITS="$(printf '%s\n' "$MO_OUT" | grep -vE '^(说明|修法)(（[^）]*）)?：' | grep -v '^$' | head -6)"
    if [ -n "$HITS" ]; then
      while IFS= read -r line; do add_reason "MIG-ORDER $(printf '%s' "$line" | sed 's/^[[:space:]]*//')"; done <<< "$HITS"
    else
      add_reason "MIG-ORDER rc=${MO_RC}（跑 check-migration-order.py 看详情）"
    fi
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
    add_reason "STATUS-VOCAB rc=${SV_RC}（跑 audit-status-vocabulary.mjs --gate 看详情）"
  fi
fi

# ---------- 3. 远端未合并插队 ----------
REMOTE_CHECK="skipped"
if [ "$NO_FETCH" -eq 0 ]; then
  if git fetch --quiet origin main 2>/dev/null; then REMOTE_CHECK="ok"; else REMOTE_CHECK="fetch-failed"; fi
fi

LEDGER_ALL=""
if [ "$REMOTE_CHECK" = "ok" ]; then
  LEDGER_ALL_OUT="$(psql "$DSN" -tAc "select version::text from public._sqlx_migrations" 2>&1)"
  if [ $? -ne 0 ] || looks_like_conn_err "$LEDGER_ALL_OUT"; then
    add_conn_err "远端比对时账本查询失败：$(printf '%s' "$LEDGER_ALL_OUT" | tr '\n' ' ' | cut -c1-300)"
  else
    LEDGER_ALL="$(printf '%s\n' "$LEDGER_ALL_OUT" | sort -u)"
    [ -z "$LEDGER_ALL" ] && add_reason "LEDGER-EMPTY public._sqlx_migrations 无记录，远端比对无法进行"
  fi
fi

if [ -n "$LEDGER_MAX" ] && [ "$REMOTE_CHECK" = "ok" ] && [ -n "$LEDGER_ALL" ]; then
  REMOTE_VERS="$(git ls-tree -r --name-only origin/main -- database/migrations 2>/dev/null \
    | sed -n 's#^database/migrations/\([0-9]\{14\}\)_.*#\1#p' | sort -u)"
  if [ -n "$REMOTE_VERS" ]; then
    INSERTED="$(comm -23 <(printf '%s\n' "$REMOTE_VERS") <(printf '%s\n' "$LEDGER_ALL") | awk -v m="$LEDGER_MAX" 'NF && $1 < m')"
    if [ -n "$INSERTED" ]; then
      FROZEN_VERS=""
      if [ -f database/baseline/post-anchor-frozen.json ]; then
        FROZEN_VERS="$(sed -n 's/^[[:space:]]*"file":[[:space:]]*"\([0-9]\{14\}\)_.*/\1/p' database/baseline/post-anchor-frozen.json | sort -u)"
      fi
      while IFS= read -r v; do
        [ -z "$v" ] && continue
        if [ -n "$FROZEN_VERS" ] && grep -qx "$v" <<< "$FROZEN_VERS"; then
          add_note "REMOTE-FROZEN $v 已进 origin/main、账本无，但已在 database/baseline/post-anchor-frozen.json 登记（锚点前顺序迁移，仅提示，不阻断）"
        else
          add_reason "REMOTE-INSERTED $v 已进 origin/main、账本无、且 < max ${LEDGER_MAX}（pull 后会插队）"
        fi
      done <<< "$INSERTED"
    fi
  fi
fi

# ---------- 输出 ----------
TS="$(date '+%Y-%m-%d %H:%M:%S')"
FROZEN_HIT="$(printf '%s' "$NOTES" | grep -c '^NOTE:' || true)"
if [ -n "$CONN_ERR" ]; then
  echo "PATROL_RESULT=ERROR at $TS | db=unreachable ledger_max=${LEDGER_MAX:-?} remote=$REMOTE_CHECK status_vocab=unknown migration_order=unknown"
  printf '%s' "$CONN_ERR"
  [ -n "$REASONS" ] && printf '%s' "$REASONS"
  [ -n "$NOTES" ] && printf '%s' "$NOTES"
  echo "HINT: 这是连接/运行态问题，不是迁移插队，别去改号。确认 Postgres 在跑（pg_isready）后重跑本脚本"
  exit 3
fi
if [ -n "$REASONS" ]; then
  echo "PATROL_RESULT=RED at $TS | frozen=${FROZEN_HIT} snapshot=${SNAPSHOT_STATE}"
  [ -n "$SNAP_WARN" ] && printf '%s\n' "$SNAP_WARN"
  printf '%s' "$REASONS"
  [ -n "$NOTES" ] && printf '%s' "$NOTES"
  echo "HINT: 改号到 > ${LEDGER_MAX:-?}；补 FORCE ROW LEVEL SECURITY + GRANT SELECT,INSERT,UPDATE,DELETE ... TO topems_app；apply-forward --only 后登记 manifest；status-vocab 用 --write-report"
  exit 1
fi
echo "PATROL_RESULT=GREEN at $TS | ledger_max=${LEDGER_MAX:-?} remote=$REMOTE_CHECK status_vocab=pass migration_order=pass frozen=${FROZEN_HIT} snapshot=${SNAPSHOT_STATE}"
[ -n "$SNAP_WARN" ] && printf '%s\n' "$SNAP_WARN"
[ -n "$NOTES" ] && printf '%s' "$NOTES"
exit 0
