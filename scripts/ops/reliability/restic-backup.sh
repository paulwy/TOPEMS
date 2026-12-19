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

# --retry-lock 需 restic >= 0.16；旧版不识别该 flag，直接传会让 forget/init 失败，
# 而失败常被 `|| true` 吞掉导致仓库无声膨胀。按本机版本条件启用。
# 版本串可能带 -dev/-rc 后缀（如 0.16.4-dev），这里用 awk 取前导数字段比较，
# 不依赖 python3：macOS 无 CLT 时 /usr/bin/python3 是桩程序，会让判定静默失效
# （回应 hbtykj 二轮建议 7）。退出码：0=>=0.16，1=<0.16，2=无法解析。
RESTIC_RETRY_LOCK=()
if ! RESTIC_VER=$(restic version 2>/dev/null | awk '{print $2}'); then
  log "WARN 取不到 restic 版本，本次不启用 --retry-lock"
else
  printf '%s' "$RESTIC_VER" | awk '
    {
      if (match($0, /^[0-9]+\.[0-9]+(\.[0-9]+)?/)) {
        v = substr($0, RSTART, RLENGTH)
        split(v, a, ".")
        maj = a[1] + 0
        min = a[2] + 0
        if (maj > 0 || (maj == 0 && min >= 16)) exit 0
        exit 1
      }
      exit 2
    }'
  VER_RC=$?
  if [ "$VER_RC" -eq 0 ]; then
    RESTIC_RETRY_LOCK=(--retry-lock 60s)
  elif [ "$VER_RC" -eq 2 ]; then
    log "WARN 无法解析 restic 版本 '$RESTIC_VER'，本次不启用 --retry-lock"
  fi
  # VER_RC=1：版本低于 0.16，正常不启用，不刷日志
fi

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

# 流式备份：restic 输出实时追加到 LOG（SMB 卡死时也能看到中间进度），同时写入
# $2 临时文件供失败时提取错误行。脚本 set -o pipefail，返回 restic 真实退出码。
backup_stream() { # $1=repo $2=outfile
  local repo="$1" out="$2"
  RESTIC_REPOSITORY="$repo" restic backup "${PATHS[@]}" --tag topems --host xingzhai 2>&1 \
    | tee "$out" >>"$LOG"
}

# 从备份输出中提取一行关键错误（截断到 200 字符）；无匹配则空串。
extract_backup_error() { # $1=outfile
  grep -iE 'error|fatal|unable|lock|permission|denied|timeout|no space' "$1" 2>/dev/null \
    | tail -1 | cut -c1-200
}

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
    restic "${RESTIC_RETRY_LOCK[@]+"${RESTIC_RETRY_LOCK[@]}"}" forget --keep-daily 14 --keep-weekly 8 --keep-monthly 6 --prune >>"$LOG" 2>&1 \
      || log "WARN 主仓 forget/prune 失败"
  fi

  # 6) 可选校验
  if [ "${1:-}" = "--check" ] && [ "$TCSTATUS" = "ok" ]; then
    log "restic check（抽样 10%）"
    restic check --read-data-subset=10% >>"$LOG" 2>&1 || log "WARN 主仓 restic check 失败"
  fi
fi

# 5b) 第二仓（异机/异地）：优先 QNAP 局域网 NAS（SMB，私有 home 共享），
#     air SFTP 作为可选兜底。任一成功即 OFFSTATUS=ok；全部不可达/失败只告警不阻断主仓。
OFFSTATUS="offline"
OFFTARGET=""
OFFREPO=""
OFF_DETAIL=""

# 5b-1) QNAP：挂载点由 qnap-mount.sh 自愈维护，仓库位于 <mount>/TOPEMS-BACKUP/restic
QMP=""
if [ -f "$BASE/ops/qnap-mount.root" ]; then
  QMP=$(cat "$BASE/ops/qnap-mount.root" 2>/dev/null || true)
fi
QNAP_REPO="${RESTIC_QNAP_REPOSITORY:-${QMP:+$QMP/TOPEMS-BACKUP/restic}}"
if [ -n "$QNAP_REPO" ] && [ -d "$QMP" ] \
   && perl -e 'alarm 6; exec @ARGV' /bin/ls -1 "$QMP" >/dev/null 2>&1; then
  QNAP_INIT_OK=0
  QNAP_INIT_ERR=""
  # 目录存在不代表仓库完好：先用 cat config 验证可解密/可读（全版本支持，
  # 不依赖 snapshots --latest，旧版 restic 也不会误判）。
  if [ -d "$QNAP_REPO" ]; then
    if QNAP_CFG_ERR=$(RESTIC_REPOSITORY="$QNAP_REPO" restic cat config 2>&1); then
      QNAP_INIT_OK=1
    else
      # 目录已存在但 cat config 失败：可能是 init 中断残骸、目录损坏、口令不符或
      # 非 restic 仓。此时绝不能自动 init——那会新建一个空仓，随后备份“成功”，
      # 旧增量历史却已被覆盖/孤立（回应 hbtykj 二轮建议 8）。只告警，交人工处置。
      QNAP_INIT_ERR="仓库目录已存在但 cat config 失败（疑似损坏/非 restic 仓/口令不符），未自动 init，请人工检查: ${QNAP_CFG_ERR:-详见 $LOG}"
      log "WARN QNAP $QNAP_INIT_ERR"
    fi
  else
    # 目录不存在：属于正常首次初始化，init 建仓（含锁等待）。
    if RESTIC_REPOSITORY="$QNAP_REPO" restic "${RESTIC_RETRY_LOCK[@]+"${RESTIC_RETRY_LOCK[@]}"}" init >>"$LOG" 2>&1; then
      QNAP_INIT_OK=1
    else
      QNAP_INIT_ERR=$(RESTIC_REPOSITORY="$QNAP_REPO" restic cat config 2>&1 | tail -2 | tr '\n' ' ' | cut -c1-200)
      log "WARN QNAP 首次 init 失败：${QNAP_INIT_ERR:-详见 $LOG}"
    fi
  fi

  if [ "$QNAP_INIT_OK" = 1 ]; then
    log "QNAP 第二仓备份开始（${QNAP_REPO}）"
    # 输出落 $TMP（EXIT trap 统一清理）：fail() 会直接 exit，若用独立 mktemp 文件，
    # 失败路径会把它留在 /tmp。这里复用已受 trap 保护的临时目录。
    QOUT_TMP="$TMP/qnap-backup.out"
    if backup_stream "$QNAP_REPO" "$QOUT_TMP"; then
      RESTIC_REPOSITORY="$QNAP_REPO" restic "${RESTIC_RETRY_LOCK[@]+"${RESTIC_RETRY_LOCK[@]}"}" forget --keep-daily 7 --keep-weekly 4 --keep-monthly 3 --prune >>"$LOG" 2>&1 || true
      OFFSTATUS="ok"; OFFTARGET="qnap"; OFFREPO="$QNAP_REPO"
      log "QNAP 第二仓 OK"
    else
      OFFSTATUS="failed"
      OFF_DETAIL=$(extract_backup_error "$QOUT_TMP")
      log "WARN QNAP 第二仓备份失败：${OFF_DETAIL:-详见 $LOG}"
    fi
    rm -f "$QOUT_TMP"
  else
    OFFSTATUS="failed"
    OFF_DETAIL="QNAP 仓初始化/可读性失败：${QNAP_INIT_ERR:-详见 $LOG}"
  fi
else
  log "WARN QNAP 未挂载或不可用（QMP=${QMP:-空}），跳过 QNAP 第二仓"
fi

# 5b-2) air 兜底：仅当 QNAP 未成功时尝试，避免重复搬运整库
if [ "$OFFSTATUS" != "ok" ]; then
  AIRREPO="${RESTIC_OFFSITE_REPOSITORY:-sftp:air:/Users/air/TOPEMS-BACKUP/restic}"
  if ! ssh -o BatchMode=yes -o ConnectTimeout=6 air true >/dev/null 2>&1; then
    log "WARN air 不可达，跳过第二仓"
  elif ! ssh -o BatchMode=yes -o ConnectTimeout=6 air 'test -f /Users/air/TOPEMS-BACKUP/restic/config' >/dev/null 2>&1; then
    # 2026-12-15 为腾 air 空间已删除该仓；QNAP 正常时不会走到这里
    log "air 备份仓已移除（腾空间），跳过 air 兜底"
  else
    log "air 第二仓备份开始"
    AOUT_TMP="$TMP/air-backup.out"
    if backup_stream "$AIRREPO" "$AOUT_TMP"; then
      RESTIC_REPOSITORY="$AIRREPO" restic "${RESTIC_RETRY_LOCK[@]+"${RESTIC_RETRY_LOCK[@]}"}" forget --keep-daily 7 --keep-weekly 4 --keep-monthly 3 --prune >>"$LOG" 2>&1 || true
      OFFSTATUS="ok"; OFFTARGET="air"; OFFREPO="$AIRREPO"
      log "air 第二仓 OK"
    else
      OFFSTATUS="failed"
      OFF_DETAIL=$(extract_backup_error "$AOUT_TMP")
      log "WARN air 第二仓备份失败：${OFF_DETAIL:-详见 $LOG}"
    fi
    rm -f "$AOUT_TMP"
  fi
fi

# 5c) 可选：对成功的第二仓做抽样完整性校验（每周 com.topems.restic-check 传 --check）
if [ "${1:-}" = "--check" ] && [ "$OFFSTATUS" = "ok" ] && [ -n "$OFFREPO" ]; then
  log "第二仓抽样校验开始（${OFFTARGET}: ${OFFREPO}）"
  RESTIC_REPOSITORY="$OFFREPO" restic check --read-data-subset=10% >>"$LOG" 2>&1 \
    || log "WARN 第二仓（${OFFTARGET}）restic check 失败"
fi

# 结果判定：两仓有其一可恢复即不算全灭
OFFNAME="${OFFTARGET:-第二仓}"
DETAIL_SUFFIX=""
[ -n "$OFF_DETAIL" ] && DETAIL_SUFFIX="；${OFF_DETAIL}"
if [ "$TCSTATUS" = "ok" ] && [ "${OFFSTATUS:-}" = "ok" ]; then
  write_state "ok" "双仓成功（${OFFNAME}），dump ${AGE_H}h，main=ok offsite=ok" "$SNAP"
  log "OK snapshot=${SNAP:0:8} dump=${AGE_H}h（主仓+${OFFNAME}: ${OFFREPO}）"
elif [ "${OFFSTATUS:-}" = "ok" ]; then
  write_state "degraded" "主仓=${TCSTATUS}，仅${OFFNAME}成功（dump ${AGE_H}h）" "$SNAP"
  log "DEGRADED 主仓=${TCSTATUS}，${OFFNAME} ok"
  notify_fail "备份降级：主仓 ${TCSTATUS}，仅 ${OFFNAME} 可用"
elif [ "$TCSTATUS" = "ok" ]; then
  write_state "degraded" "主仓成功，第二仓=${OFFSTATUS}（dump ${AGE_H}h）${DETAIL_SUFFIX}" "$SNAP"
  log "DEGRADED 主仓 ok，第二仓=${OFFSTATUS}${DETAIL_SUFFIX}"
  notify_fail "备份降级：第二仓 ${OFFSTATUS}，仅主仓可用"
else
  fail "双仓均不可用（主仓=${TCSTATUS}，第二仓=${OFFSTATUS:-offline}）${DETAIL_SUFFIX}"
fi
