#!/bin/bash
# =====================================================================
# qnap-mount.sh — QNAP(hbtykj 192.168.110.41) 私有 home 共享自动挂载
# =====================================================================
# 开机 + 每 5 分钟由 com.topems.qnap-mount 调起，断线/死挂载自愈。
#
# 凭据（2026-12-15 整改，回应 hbtykj 阻断）：
#   运行时一律走 macOS 登录钥匙串，mount_smbfs -N 不把口令放进 argv，
#   也不写日志。.secrets/qnap.env 仅保留 HOST/USER/SHARE/MOUNT 等非密
#   配置；其中 QNAP_PASS 只在一次性导入钥匙串时使用：
#       scripts/ops/qnap-mount.sh --install-keychain
#   导入成功后可从 .secrets/qnap.env 删除 QNAP_PASS。
#
# 状态：ops/qnap-mount.state；实际挂载点：ops/qnap-mount.root
# 设计与 tc-mount.sh 一致：ping 可达性、SMB 内核态挂起限时探测、死挂载强制卸载。
set -u

BASE="/Users/xingzhai/TOPEMS"
ENVF="$BASE/.secrets/qnap.env"
LOG="$BASE/ops/qnap-mount.log"
STATE="$BASE/ops/qnap-mount.state"
ROOTF="$BASE/ops/qnap-mount.root"
LOCKDIR="$BASE/ops/qnap-mount.lock.d"

mkdir -p "$BASE/ops"
log()  { printf '%s %s\n' "$(date '+%F %T')" "$*" >>"$LOG"; }
state(){ printf '%s %s\n' "$(date '+%F %T')" "$*" >"$STATE"; }

# 单实例锁：5 分钟 timer 与后台 umount 叠加时，后到者直接退出。
# macOS 无 flock，用 mkdir 原子锁；正常一轮 <30s，超过 5 分钟视为上次异常退出的陈旧锁。
acquire_lock() {
  if mkdir "$LOCKDIR" 2>/dev/null; then
    trap 'rmdir "$LOCKDIR" 2>/dev/null' EXIT
    return 0
  fi
  local now mtime age
  now=$(date +%s)
  mtime=$(stat -f %m "$LOCKDIR" 2>/dev/null || echo 0)
  age=$(( now - mtime ))
  if [ "$age" -gt 300 ]; then
    log "WARN 清理陈旧挂载锁（${age}s）后继续"
    rmdir "$LOCKDIR" 2>/dev/null
    if mkdir "$LOCKDIR" 2>/dev/null; then
      trap 'rmdir "$LOCKDIR" 2>/dev/null' EXIT
      return 0
    fi
  fi
  exit 0
}
acquire_lock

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

# 一次性把 .secrets/qnap.env 里的 QNAP_PASS 写入登录钥匙串（SMB internet password）。
install_keychain() {
  if [ -z "${QNAP_PASS:-}" ]; then
    log "ERROR --install-keychain 需要 QNAP_PASS（在 $ENVF 中配置）"
    echo "ERROR: QNAP_PASS 未配置，无法导入钥匙串" >&2
    return 2
  fi
  # -U 已存在则更新；协议固定为 SMB（4 字符 'smb '）。
  if security add-internet-password \
       -a "$USER_NAME" -s "$HOST" -r "smb " -U -w "$QNAP_PASS" >/dev/null 2>&1; then
    log "已写入/更新钥匙串 SMB 凭据 $USER_NAME@$HOST"
    echo "OK: 已写入钥匙串 $USER_NAME@$HOST (smb)"
    return 0
  fi
  log "ERROR 写入钥匙串失败 $USER_NAME@$HOST"
  echo "ERROR: security add-internet-password 失败" >&2
  return 1
}

case "${1:-mount}" in
  --install-keychain|install-keychain)
    install_keychain
    exit $?
    ;;
  mount|"")
    ;;
  -h|--help)
    cat <<EOF
usage: $0 [--install-keychain]

  (默认)            探测并挂载 QNAP home 共享，凭据取自登录钥匙串
  --install-keychain  从 $ENVF 的 QNAP_PASS 一次性导入钥匙串
EOF
    exit 0
    ;;
  *)
    echo "unknown argument: $1" >&2
    exit 2
    ;;
esac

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

# 2) 挂载点可用性探测（限时，防 SMB 内核态挂起）
probe_usable() { perl -e 'alarm 6; exec @ARGV' /bin/ls -1 "$1" >/dev/null 2>&1; }
try_umount() {
  ( /sbin/umount -f "$1" >/dev/null 2>&1 & )
  sleep 6
  ! mount | grep -q " on $1 "
}

# 3) 已挂载且可用 → 直接成功（无需钥匙串）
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

# 4) 钥匙串凭据前置检查（运行时不读取/传递 QNAP_PASS）
if ! security find-internet-password -s "$HOST" -a "$USER_NAME" -r "smb " >/dev/null 2>&1; then
  log "WARN 钥匙串缺少 $USER_NAME@$HOST 的 SMB 凭据；请先运行: $0 --install-keychain"
  state "no-keychain-credential"
  exit 0
fi

USER_ENC=$(python3 -c "import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1],safe=''))" "$USER_NAME")
SHARE_ENC=$(python3 -c "import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1],safe=''))" "$SHARE")

# 5) 重新挂载：-N 表示不交互、从钥匙串取口令；URL 中不含密码。
mkdir -p "$MP" 2>/dev/null
if mount_smbfs -N "//${USER_ENC}@${HOST}/${SHARE_ENC}" "$MP" 2>>"$LOG" \
   && probe_usable "$MP"; then
  log "已挂载 $SHARE -> $MP（钥匙串凭据）"
  state "mounted $MP"
else
  log "WARN 挂载 $SHARE 失败或不可用 -> $MP（详见 $LOG）"
  state "mount-failed"
  exit 1
fi
