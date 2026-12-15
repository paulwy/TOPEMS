#!/bin/bash
# =====================================================================
# qnap-mount.sh — QNAP(hbtykj 192.168.110.41) 私有 home 共享自动挂载
# =====================================================================
# 开机 + 每 5 分钟由 com.topems.qnap-mount 调起，断线/死挂载自愈。
# 凭证：.secrets/qnap.env（QNAP_HOST/USER/PASS/SHARE/MOUNT，600，不入库）
# 状态：ops/qnap-mount.state；实际挂载点：ops/qnap-mount.root
# 设计与 tc-mount.sh 一致：ping 可达性、SMB 内核态挂起限时探测、死挂载强制卸载。
set -u

BASE="/Users/xingzhai/TOPEMS"
ENVF="$BASE/.secrets/qnap.env"
LOG="$BASE/ops/qnap-mount.log"
STATE="$BASE/ops/qnap-mount.state"
ROOTF="$BASE/ops/qnap-mount.root"

mkdir -p "$BASE/ops"
log()  { printf '%s %s\n' "$(date '+%F %T')" "$*" >>"$LOG"; }
state(){ printf '%s %s\n' "$(date '+%F %T')" "$*" >"$STATE"; }

HOST="192.168.110.41"
USER_NAME="share"
SHARE="home"
MP="$HOME/mnt/qnap"

if [ -f "$ENVF" ]; then
  # shellcheck source=/dev/null
  . "$ENVF"
fi
HOST="${QNAP_HOST:-$HOST}"
USER_NAME="${QNAP_USER:-$USER_NAME}"
SHARE="${QNAP_SHARE:-$SHARE}"
MP="${QNAP_MOUNT:-$MP}"
printf '%s\n' "$MP" >"$ROOTF"

# 1) 网络可达性（最多 ~6s）
reachable=0
for _ in $(seq 1 6); do
  if ping -c1 -W1 "$HOST" >/dev/null 2>&1; then reachable=1; break; fi
  sleep 1
done
if [ "$reachable" -ne 1 ]; then
  log "QNAP $HOST 不可达，跳过本轮"
  state "unreachable"
  exit 0
fi

PW="${QNAP_PASS:-}"
if [ -z "$PW" ]; then
  log "WARN 无 QNAP_PASS（缺 .secrets/qnap.env），跳过"
  state "no-credential"
  exit 0
fi

PW_ENC=$(python3 -c "import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1],safe=''))" "$PW")
SHARE_ENC=$(python3 -c "import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1],safe=''))" "$SHARE")

# 2) 挂载点可用性探测（限时，防 SMB 内核态挂起）
probe_usable() { perl -e 'alarm 6; exec @ARGV' /bin/ls -1 "$1" >/dev/null 2>&1; }
try_umount() {
  ( /sbin/umount -f "$1" >/dev/null 2>&1 & )
  sleep 6
  ! mount | grep -q " on $1 "
}

# 3) 已挂载且可用 → 直接成功
if mount | grep -q " on $MP "; then
  if probe_usable "$MP"; then
    log "已挂载可用 $MP"
    state "mounted $MP"
    exit 0
  fi
  log "已挂载但不可用（死挂载）${MP}，尝试卸载"
  if try_umount "$MP"; then
    log "已卸载死挂载 $MP"
  else
    MP="$MP.fallback"
    printf '%s\n' "$MP" >"$ROOTF"
    log "死挂载无法卸载，改用备用挂载点 ${MP}（旧点重启后自动消失）"
  fi
fi

# 4) 重新挂载
mkdir -p "$MP" 2>/dev/null
if mount_smbfs "//${USER_NAME}:${PW_ENC}@${HOST}/${SHARE_ENC}" "$MP" 2>>"$LOG" \
   && probe_usable "$MP"; then
  log "已挂载 $SHARE -> $MP"
  state "mounted $MP"
else
  log "WARN 挂载 $SHARE 失败或不可用 -> $MP"
  state "mount-failed"
  exit 1
fi
