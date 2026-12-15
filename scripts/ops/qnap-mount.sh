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
#   导入时会用 -T 授权所有可能读取该条目的进程（mount_smbfs、security、
#   NetAuthSysAgent、security_authtrampoline；仅授权本机实际存在的路径），否则
#   launchd 无人值守挂载会被钥匙串 ACL 弹窗拦住。-w 传口令仅在该次导入的 argv
#   短暂可见，详见函数注释。改完必须用 launchctl kickstart 真实触发并核对 state。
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
# macOS 无 flock，用 mkdir 原子锁；锁目录内写 pid/started（对齐 release-lock.sh）。
# 回收判据（回应 hbtykj 建议 1）：持有者进程已死才回收；只要 pid 还活着（哪怕因
# SMB 内核态挂起超过 5 分钟）就绝不按时间抢锁——并发 umount/mount 同一挂载点更危险。
# EXIT trap 只在锁仍属于本进程时删除，避免陈旧回收后旧进程退出时误删新持有者的锁。
# 注意：锁在参数解析之后才获取——--install-keychain 是一次性钥匙串写入，不应被
# 正在运行的挂载轮次阻塞（否则会静默 exit 0，让人误以为导入成功）。
lock_owner_pid() { [ -f "$LOCKDIR/pid" ] && cat "$LOCKDIR/pid" 2>/dev/null || true; }

release_lock_if_owned() {
  local p
  p="$(lock_owner_pid)"
  if [ -z "$p" ] || [ "$p" = "$$" ]; then
    rm -rf "$LOCKDIR" 2>/dev/null
  fi
}

acquire_lock() {
  if mkdir "$LOCKDIR" 2>/dev/null; then
    echo "$$" > "$LOCKDIR/pid"
    date +%s > "$LOCKDIR/started"
    trap release_lock_if_owned EXIT
    return 0
  fi
  local pid started age now
  pid="$(lock_owner_pid)"
  if [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null; then
    started="$(cat "$LOCKDIR/started" 2>/dev/null || echo 0)"
    now="$(date +%s)"; age=$(( now - started ))
    log "另一轮 qnap-mount 仍在运行（pid=${pid}，已 ${age}s），本轮跳过"
    exit 0
  fi
  # 持有者已退出，或为旧版只写 mtime 的残留锁（无 pid）：回收。
  log "清理陈旧挂载锁（持有者 pid=${pid:-unknown} 已退出）后继续"
  rm -rf "$LOCKDIR" 2>/dev/null
  if mkdir "$LOCKDIR" 2>/dev/null; then
    echo "$$" > "$LOCKDIR/pid"
    date +%s > "$LOCKDIR/started"
    trap release_lock_if_owned EXIT
    return 0
  fi
  log "无法获取挂载锁（$LOCKDIR 被占用且清理失败），本轮跳过"
  exit 0
}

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
# 注意：ROOTF 只在真正执行挂载的分支写入（见下方 case），--install-keychain/--help
# 等只读/一次性操作不应改写挂载点文件（回应 hbtykj 建议 5）。

# mount_smbfs 统一使用绝对路径：launchd 环境的 PATH 可能不含 /sbin，避免对 PATH
# 做猜测；-T 授权与实际挂载调用都用同一个变量（回应 hbtykj 阻断 1）。
MOUNT_SMBFS_BIN="$(command -v mount_smbfs 2>/dev/null || echo /sbin/mount_smbfs)"

# 钥匙串条目的潜在读取者：macOS 上 SMB 口令可能由 mount_smbfs 自身、security，
# 或 NetAuthSysAgent / security_authtrampoline 读取。只把本机实际存在的可执行
# 路径加入 -T，避免对不存在路径授权（回应 hbtykj 阻断 2）。
KEYCHAIN_READERS=()
for _cand in "$MOUNT_SMBFS_BIN" /usr/bin/security \
  /System/Library/CoreServices/NetAuthAgent.app/Contents/MacOS/NetAuthSysAgent \
  /System/Library/Extensions/smbfs.kext/Contents/Resources/NetAuthSysAgent \
  /usr/libexec/security_authtrampoline; do
  if [ -x "$_cand" ]; then KEYCHAIN_READERS+=(-T "$_cand"); fi
done
unset _cand

# 一次性把 .secrets/qnap.env 里的 QNAP_PASS 写入登录钥匙串（SMB internet password）。
#
# 安全说明（回应 hbtykj 评审建议 1）：
#   -w "$QNAP_PASS" 会让口令在 security 进程的 argv 中短暂可见（ps/spindump），
#   窗口仅为一次本地写入。请在无人值守挂载窗口之外执行，执行后用
#   `ps aux | grep -F "$QNAP_PASS"` 确认无残留；更稳妥的替代是先在终端交互挂载一次
#   （mount_smbfs //share@host/home /tmp/x），由系统把 SMB 口令写入钥匙串并授权，
#   本命令仅用于已存在条目的更新。
#
# ACL（回应 hbtykj 阻断 2）：security add-internet-password 默认只授权创建它的
# security 二进制；真正读取 SMB 口令的可能是 mount_smbfs / NetAuthSysAgent /
# security_authtrampoline，launchd 无人值守读取时会弹授权框并失败。这里把本机
# 实际存在的读取者全部 -T 授权（见 KEYCHAIN_READERS）。
#
# 写入顺序（回应 hbtykj 建议 4：先 delete 再 add 失败会毁掉原本可用的条目）：
#   1) 优先 -U 原地更新（不删除旧条目，失败也不影响既有凭据）；
#   2) -U 失败（如条目属性不匹配）才 delete 后 add，并对 add 做一次重试；
#   3) 若 delete 后 add 仍失败，写 keychain-install-failed 状态并返回非零，
#      旧条目虽已删除，但 QNAP_PASS 仍在 .secrets/qnap.env，可立即重跑本命令恢复。
install_keychain() {
  if [ -z "${QNAP_PASS:-}" ]; then
    log "ERROR --install-keychain 需要 QNAP_PASS（在 $ENVF 中配置）"
    echo "ERROR: QNAP_PASS 未配置，无法导入钥匙串" >&2
    return 2
  fi
  if [ ! -x "$MOUNT_SMBFS_BIN" ]; then
    echo "ERROR: 找不到可执行的 mount_smbfs（${MOUNT_SMBFS_BIN}）" >&2
    return 1
  fi
  local readers_desc
  readers_desc="$(printf '%s ' "${KEYCHAIN_READERS[@]+"${KEYCHAIN_READERS[@]/#-T /}"}")"

  # 1) 原地更新：-U 对已存在条目更新口令；多数情况下也会带上本次 -T 信任列表。
  if security add-internet-password -U \
       -a "$USER_NAME" -s "$HOST" -r "smb " \
       "${KEYCHAIN_READERS[@]+"${KEYCHAIN_READERS[@]}"}" -w "$QNAP_PASS" >/dev/null 2>&1; then
    log "已更新钥匙串 SMB 凭据 ${USER_NAME}@${HOST}（授权：${readers_desc}）"
    echo "OK: 已更新钥匙串 ${USER_NAME}@${HOST} (smb)，授权读取者：${readers_desc}"
    echo "下一步：launchctl kickstart -k gui/$(id -u)/com.topems.qnap-mount 后检查 $STATE"
    return 0
  fi

  # 2) -U 不适用（条目不存在或属性冲突）：删除旧条目后重建，add 失败重试一次。
  security delete-internet-password \
       -a "$USER_NAME" -s "$HOST" -r "smb " >/dev/null 2>&1 || true
  local attempt
  for attempt in 1 2; do
    if security add-internet-password \
         -a "$USER_NAME" -s "$HOST" -r "smb " \
         "${KEYCHAIN_READERS[@]+"${KEYCHAIN_READERS[@]}"}" -w "$QNAP_PASS" >/dev/null 2>&1; then
      log "已重建钥匙串 SMB 凭据 ${USER_NAME}@${HOST}（第 ${attempt} 次尝试，授权：${readers_desc}）"
      echo "OK: 已重建钥匙串 ${USER_NAME}@${HOST} (smb)，授权读取者：${readers_desc}"
      echo "下一步：launchctl kickstart -k gui/$(id -u)/com.topems.qnap-mount 后检查 $STATE"
      return 0
    fi
    [ "$attempt" = "1" ] && sleep 2
  done

  # 3) 重建失败：明确落状态，避免运维只看到日志、误以为导入成功。
  log "ERROR 写入钥匙串失败 ${USER_NAME}@${HOST}（已删除旧条目，QNAP_PASS 仍在 ${ENVF}，可重跑）"
  state "keychain-install-failed"
  echo "ERROR: security add-internet-password 失败；已写状态 keychain-install-failed" >&2
  return 1
}

case "${1:-mount}" in
  --install-keychain|install-keychain)
    install_keychain
    exit $?
    ;;
  mount|"")
    # 仅真实挂载分支写 ROOTF（回应 hbtykj 建议 5）。
    printf '%s\n' "$MP" >"$ROOTF"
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

# 仅挂载路径需要单实例锁；--install-keychain/--help 已在上面退出。
acquire_lock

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
  # -F 把挂载点当固定字符串，避免备用点里的 “.” 被当正则（回应 hbtykj 建议 2）。
  ! mount | grep -qF " on $1 "
}

# 3) 已挂载且可用 → 直接成功（无需钥匙串）
if mount | grep -qF " on $MP "; then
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

# 4) 钥匙串条目存在性仅作 DEBUG 提示，不写 state、不提前退出（回应 hbtykj 建议 3）：
#    - security 自执行时对自己创建的条目有 ACL 天然放行，“find 成功”证明不了
#      mount_smbfs/NetAuthSysAgent 能读取；
#    - 条目若记在别的 server 名下，这里会误报“缺失”。
#    真正的凭据/ACL 失败统一由第 5 步挂载失败表达为 mount-failed。
if ! security find-internet-password -s "$HOST" -a "$USER_NAME" -r "smb " >/dev/null 2>&1; then
  log "DEBUG 未在 $HOST 下找到 $USER_NAME 的 SMB 钥匙串条目（可能在别的 server 名下）；继续尝试挂载，失败以 mount-failed 为准"
fi

USER_ENC=$(python3 -c "import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1],safe=''))" "$USER_NAME")
SHARE_ENC=$(python3 -c "import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1],safe=''))" "$SHARE")

# 5) 重新挂载：-N 表示不交互、从钥匙串取口令；URL 中不含密码。
#    统一用 $MOUNT_SMBFS_BIN 绝对路径（回应 hbtykj 阻断 1），与 -T 授权同一变量。
mkdir -p "$MP" 2>/dev/null
if "$MOUNT_SMBFS_BIN" -N "//${USER_ENC}@${HOST}/${SHARE_ENC}" "$MP" 2>>"$LOG" \
   && probe_usable "$MP"; then
  log "已挂载 ${SHARE} -> ${MP}（钥匙串凭据）"
  state "mounted $MP"
else
  log "WARN 挂载 ${SHARE} 失败或不可用 -> ${MP}（详见 ${LOG}）"
  state "mount-failed"
  exit 1
fi
