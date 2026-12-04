#!/bin/bash
# =====================================================================
# restic-backup.sh — TOPEMS 主备份（TC 近线仓）
# =====================================================================
# 仓库：/Volumes/TC/backup-topems/restic（可用 RESTIC_REPOSITORY 覆盖）
# 密码：.secrets/restic-pass（600，必须另行离线保存）
# 内容：PG dump、.secrets、ops、scripts/ops、launchd、nginx、cloudflared
#      周日额外打 git bundle（--all）
# 用法：
#   ./restic-backup.sh           日常
#   ./restic-backup.sh --check   额外校验 10% 数据（建议每周日）
# =====================================================================
set -uo pipefail

BASE="/Users/xingzhai/TOPEMS"
ROOTF="$BASE/ops/tc-mount.root"
TCROOT=$(cat "$ROOTF" 2>/dev/null || echo /Volumes)
REPO="${RESTIC_REPOSITORY:-$TCROOT/TC/backup-topems/restic}"
PASSF="${RESTIC_PASSWORD_FILE:-$BASE/.secrets/restic-pass}"
LOG="$BASE/ops/restic.log"
STATE="$BASE/ops/backup-state.json"

export RESTIC_REPOSITORY="$REPO"
export RESTIC_PASSWORD_FILE="$PASSF"
export PATH="/opt/homebrew/bin:/opt/homebrew/opt/postgresql@18/bin:/usr/bin:/bin:/usr/sbin:/sbin"

mkdir -p "$BASE/ops"
log() { printf '%s %s\n' "$(date '+%F %T')" "$*" | tee -a "$LOG" >/dev/null; printf '%s\n' "$*"; }

write_state() { # $1=status $2=message $3=snapshot
  python3 - "$STATE" "$1" "$2" "${3:-}" <<'PY'
import json,sys,datetime
p,status,msg,snap=sys.argv[1:5]
now=datetime.datetime.now().astimezone().isoformat(timespec='seconds')
d={"status":status,"message":msg,"snapshot":snap,"updated_at":now}
if status=="ok": d["last_success_at"]=now
open(p,"w",encoding="utf-8").write(json.dumps(d,ensure_ascii=False,indent=2))
PY
}

notify_fail() {
  osascript -e "display notification \"$1\" with title \"TOPEMS 备份失败\"" >/dev/null 2>&1 || true
}

fail() { log "FAILED: $*"; write_state "failed" "$*" ""; notify_fail "$*"; exit 1; }

# 1) 主仓（TC）在线性：不可用不再整体失败，降级跑第二仓
TCSTATUS="ok"
if ! mount | grep -q " on $TCROOT/TC "; then
  log "TC 未挂载，尝试自动挂载"
  bash "$BASE/scripts/ops/tc-mount.sh" >/dev/null 2>&1 || true
  sleep 2
  if mount | grep -q " on $TCROOT/TC "; then
    log "TC 自动挂载成功"
  else
    TCSTATUS="unavailable"
    log "WARN TC 挂载不可用，本轮跳过主仓（降级到第二仓）"
  fi
fi
[ -f "$PASSF" ] || fail "缺少 restic 密码文件 $PASSF"

# 2) 确认最新 dump 年龄
DUMP=$(ls -t "$BASE"/backups/topems_prod-*.dump 2>/dev/null | head -1)
if [ -z "$DUMP" ]; then
  fail "backups/ 下没有 topems_prod dump"
fi
AGE_H=$(( ( $(date +%s) - $(stat -f %m "$DUMP") ) / 3600 ))
[ "$AGE_H" -le 26 ] || log "WARN 最新 dump 已 ${AGE_H}h，超过 26h"

# 3) 备份集
PATHS=(
  "$BASE/backups"
  "$BASE/.secrets"
  "$BASE/ops"
  "$BASE/scripts/ops"
  "$HOME/Library/LaunchAgents"
  "/opt/homebrew/etc/nginx"
  "$HOME/.cloudflared"
)
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT

if [ "$(date +%u)" = "7" ]; then
  log "周日：生成 git bundle"
  if ( cd "$BASE" && git bundle create "$TMP/topems.bundle" --all >/dev/null 2>&1 ); then
    PATHS+=("$TMP/topems.bundle")
  else
    log "WARN git bundle 失败，跳过"
  fi
fi

# 4) restic backup（主仓，仅 TC 可用时）
SNAP=""
if [ "$TCSTATUS" = "ok" ]; then
  log "restic backup 开始（dump ${AGE_H}h，路径 ${#PATHS[@]} 个）"
  OUT=$(restic backup "${PATHS[@]}" --tag topems --host xingzhai 2>&1 | tee -a "$LOG")
  RC=$?
  [ $RC -eq 0 ] || { TCSTATUS="failed"; log "WARN 主仓 restic backup 失败（exit ${RC}）"; }
  SNAP=$(printf '%s\n' "$OUT" | grep -oE 'snapshot [0-9a-f]{8,}' | tail -1 | awk '{print $2}')

  # 5) 保留策略
  if [ "$TCSTATUS" = "ok" ]; then
    restic forget --keep-daily 14 --keep-weekly 8 --keep-monthly 6 --prune >>"$LOG" 2>&1 \
      || log "WARN 主仓 forget/prune 失败"
  fi

  # 6) 可选校验
  if [ "${1:-}" = "--check" ] && [ "$TCSTATUS" = "ok" ]; then
    log "restic check（抽样 10%）"
    restic check --read-data-subset=10% >>"$LOG" 2>&1 || log "WARN 主仓 restic check 失败"
  fi
fi

# 5b) 第二仓：air（可选，离线只告警不阻断）
OFFREPO="${RESTIC_OFFSITE_REPOSITORY:-sftp:air:/Users/air/TOPEMS-BACKUP/restic}"
OFFSTATUS="skip"
if ssh -o BatchMode=yes -o ConnectTimeout=6 air true >/dev/null 2>&1; then
  log "air 第二仓备份开始"
  if RESTIC_REPOSITORY="$OFFREPO" restic backup "${PATHS[@]}" --tag topems --host xingzhai >>"$LOG" 2>&1; then
    RESTIC_REPOSITORY="$OFFREPO" restic forget --keep-daily 7 --keep-weekly 4 --keep-monthly 3 --prune >>"$LOG" 2>&1 || true
    OFFSTATUS="ok"
    log "air 第二仓 OK"
  else
    OFFSTATUS="failed"
    log "WARN air 第二仓备份失败"
  fi
else
  OFFSTATUS="offline"
  log "WARN air 不可达，跳过第二仓"
fi

# 结果判定：两仓有其一可恢复即不算全灭
if [ "$TCSTATUS" = "ok" ] && [ "${OFFSTATUS:-}" = "ok" ]; then
  write_state "ok" "双仓成功，dump ${AGE_H}h，main=ok offsite=ok" "$SNAP"
  log "OK snapshot=${SNAP:0:8} dump=${AGE_H}h（双仓）"
elif [ "${OFFSTATUS:-}" = "ok" ]; then
  write_state "degraded" "主仓=${TCSTATUS}，仅第二仓成功（dump ${AGE_H}h）" "$SNAP"
  log "DEGRADED 主仓=${TCSTATUS}，第二仓 ok"
  notify_fail "备份降级：主仓 ${TCSTATUS}，仅 air 仓可用"
elif [ "$TCSTATUS" = "ok" ]; then
  write_state "degraded" "主仓成功，第二仓=${OFFSTATUS}（dump ${AGE_H}h）" "$SNAP"
  log "DEGRADED 主仓 ok，第二仓=${OFFSTATUS}"
  notify_fail "备份降级：第二仓 ${OFFSTATUS}，仅主仓可用"
else
  fail "双仓均不可用（主仓=${TCSTATUS}，第二仓=${OFFSTATUS:-offline}）"
fi
