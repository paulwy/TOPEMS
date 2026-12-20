#!/bin/bash
# =====================================================================
# qnap-mount.sh — QNAP(hbtykj 192.168.110.41) 私有 home 共享自动挂载
# =====================================================================
# 开机 + 每 5 分钟由 com.topems.qnap-mount 调起，断线/死挂载自愈。
#
# 凭据策略（2026-12-16 生产实测后定稿，取代 12-15 “一律钥匙串”口径）：
#   默认 auto：.secrets/qnap.env 配置了 QNAP_PASS 时，运行时用 URL 内嵌口令
#   （mount_smbfs //user:enc@host/share），这是本机 launchd 已长期验证的路径；
#   未配置 QNAP_PASS 时才尝试钥匙串 mount_smbfs -N。
#   QNAP_CREDENTIAL_MODE 可强制：
#     auto（默认） 有口令走 URL，无口令走钥匙串；
#     url          仅 URL（缺 QNAP_PASS 直接失败，不做无谓的 -N 认证尝试）；
#     keychain     先 -N，失败但有 QNAP_PASS 时自动回退 URL，避免备份盘掉线。
#   实测：即便在 Finder 交互“记住密码”（条目 path=share 名、无前导 /）并给
#   /sbin/mount_smbfs、/usr/bin/security 补 -T ACL，无头 launchd/非交互会话里
#   mount_smbfs -N 仍返回 Authentication error(rc77)；读取授权还可能需要在交互
#   终端执行 `security set-key-partition-list -S apple-tool:,apple: -s <login.keychain>`
#   （Mac 登录密码）。因此钥匙串仅为可选增强，不能作为唯一凭据来源。
#   --install-keychain 仍可把 QNAP_PASS 写入钥匙串（path 对齐 Finder 的 share 名），
#   但它是可选的一次性操作；QNAP_PASS 应保留在 600 的 .secrets/qnap.env 中供 URL
#   主路径使用，不要在导入后删除。
#   导入时默认用 -T 授权可无头写入的 mount_smbfs/security；NetAuthSysAgent 需交互
#   授权（--with-netauth），security_authtrampoline 因 setuid 无法作为 -T 目标。
#   改完用 launchctl kickstart 真实触发并核对 state。
#
# 状态：ops/qnap-mount.state（挂载）；ops/qnap-keychain.state（钥匙串导入）；实际挂载点：ops/qnap-mount.root
# 设计与 tc-mount.sh 一致：ping 可达性、SMB 内核态挂起限时探测、死挂载强制卸载。
set -u

BASE="/Users/xingzhai/TOPEMS"
ENVF="$BASE/.secrets/qnap.env"
LOG="$BASE/ops/qnap-mount.log"
STATE="$BASE/ops/qnap-mount.state"
ROOTF="$BASE/ops/qnap-mount.root"
LOCKDIR="$BASE/ops/qnap-mount.lock.d"
# 钥匙串导入是独立的一次性动作，结果不能写进 $STATE（挂载状态）——否则一次失败的
# --install-keychain 会把正常的 "mounted ..." 覆盖成失败态，health-gate/巡检读到的
# 挂载状态就与真实挂载不一致。单独落 qnap-keychain.state。
KSTATE="$BASE/ops/qnap-keychain.state"

mkdir -p "$BASE/ops"
log()  { printf '%s %s\n' "$(date '+%F %T')" "$*" >>"$LOG"; }
state(){ printf '%s %s\n' "$(date '+%F %T')" "$*" >"$STATE"; }
kstate(){ printf '%s %s\n' "$(date '+%F %T')" "$*" >"$KSTATE"; }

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
# 凭据模式（见文件头）。非法值回退 auto，避免拼错导致静默走错路径。
case "${QNAP_CREDENTIAL_MODE:-auto}" in
  auto|url|keychain) CRED_MODE="${QNAP_CREDENTIAL_MODE:-auto}" ;;
  *)
    log "WARN 未知 QNAP_CREDENTIAL_MODE='${QNAP_CREDENTIAL_MODE:-}'，回退 auto"
    CRED_MODE=auto
    ;;
esac
# 注意：ROOTF 只在真正执行挂载的分支写入（见下方 case），--install-keychain/--help
# 等只读/一次性操作不应改写挂载点文件（回应 hbtykj 建议 5）。

# mount_smbfs 统一使用绝对路径：launchd 环境的 PATH 可能不含 /sbin，避免对 PATH
# 做猜测；-T 授权与实际挂载调用都用同一个变量（回应 hbtykj 阻断 1）。
MOUNT_SMBFS_BIN="$(command -v mount_smbfs 2>/dev/null || echo /sbin/mount_smbfs)"

# 钥匙串读取者（2026-12-16 在生产机实测，回应 hbtykj 阻断 2）：
#   - /sbin/mount_smbfs 与 /usr/bin/security 可在无头（launchd/非交互）会话里用
#     `security add-internet-password -T` 正常授权；
#   - NetAuthSysAgent 加入 -T 会触发登录钥匙串授权框（SecKeychainItemSetAccess:
#     User canceled），无头会话无法点“允许”，因此只在显式 --with-netauth 且在
#     交互终端时尝试；
#   - /usr/libexec/security_authtrampoline 是 setuid root，
#     SecTrustedApplicationCreateFromPath 直接 Permission denied，无法作为 -T 目标，
#     强行加入会让整条 add 失败，故不纳入。
# 最稳妥的仍是先在终端交互挂载一次，由系统为“实际读取者”自动建条目并授权；
# --install-keychain 默认只做“不删除旧条目”的更新/新建，删除重建需显式 --rebuild。
KEYCHAIN_READERS_SAFE=()
for _cand in "$MOUNT_SMBFS_BIN" /usr/bin/security; do
  [ -x "$_cand" ] && KEYCHAIN_READERS_SAFE+=(-T "$_cand")
done
KEYCHAIN_READERS_NETAUTH=()
for _cand in \
  /System/Library/CoreServices/NetAuthAgent.app/Contents/MacOS/NetAuthSysAgent \
  /System/Library/Extensions/smbfs.kext/Contents/Resources/NetAuthSysAgent; do
  [ -x "$_cand" ] && KEYCHAIN_READERS_NETAUTH+=(-T "$_cand")
done
unset _cand

# 可选：把 .secrets/qnap.env 里的 QNAP_PASS 写入登录钥匙串（SMB internet password）。
# 注意：2026-12-16 实测无头 mount_smbfs -N 即使条目 path/ACL 正确也可能 rc77，
# 因此本函数只是增强项；launchd 主路径仍依赖 QNAP_PASS 的 URL 挂载（见文件头）。
#
# 安全说明（回应 hbtykj 评审建议 1）：
#   -w "$QNAP_PASS" 会让口令在 security 进程的 argv 中短暂可见（ps/spindump），
#   窗口仅为一次本地写入。请在无人值守挂载窗口之外执行，执行后用
#   `ps aux | grep -F "$QNAP_PASS"` 确认无残留；更稳妥的替代是先在终端交互挂载一次
#   （mount_smbfs //share@host/home /tmp/x），由系统把 SMB 口令写入钥匙串并授权，
#   本命令仅用于已存在条目的更新。
#
# ACL 与写入顺序（回应 hbtykj 阻断 2、建议 4；2026-12-16 实测修正）：
#   - 默认只 -T 无头可授权的 mount_smbfs/security；NetAuthSysAgent 需交互授权，
#     仅 --with-netauth 时加入；security_authtrampoline 无法作为 -T 目标（见上）。
#   - 已存在条目一律用 -U 原地更新，绝不先 delete；只有显式 --rebuild 才删除重建。
#   - add 失败重试一次；若带 NetAuth 失败（授权框被取消），自动退回安全集合重试。
#   - 最终失败写 ops/qnap-keychain.state=keychain-install-failed；成功写 installed，
#     绝不碰 ops/qnap-mount.state。默认路径下旧条目保持不动，可直接重跑。
install_keychain() {
  local rebuild=0 with_netauth=0 a
  for a in "$@"; do
    case "$a" in
      --rebuild) rebuild=1 ;;
      --with-netauth) with_netauth=1 ;;
      *) echo "未知参数: ${a}（支持 --rebuild / --with-netauth）" >&2; return 2 ;;
    esac
  done
  if [ -z "${QNAP_PASS:-}" ]; then
    log "ERROR --install-keychain 需要 QNAP_PASS（在 $ENVF 中配置）"
    echo "ERROR: QNAP_PASS 未配置，无法导入钥匙串" >&2
    return 2
  fi
  if [ ! -x "$MOUNT_SMBFS_BIN" ]; then
    echo "ERROR: 找不到可执行的 mount_smbfs（${MOUNT_SMBFS_BIN}）" >&2
    return 1
  fi

  local readers=("${KEYCHAIN_READERS_SAFE[@]}")
  local readers_desc
  readers_desc="$(printf '%s ' "${readers[@]/#-T /}")"
  if [ "$with_netauth" -eq 1 ]; then
    if [ "${#KEYCHAIN_READERS_NETAUTH[@]}" -gt 0 ]; then
      readers+=("${KEYCHAIN_READERS_NETAUTH[@]}")
      readers_desc="${readers_desc}$(printf '%s ' "${KEYCHAIN_READERS_NETAUTH[@]/#-T /}")"
    else
      echo "WARN: 未找到 NetAuthSysAgent，跳过该授权" >&2
    fi
  fi

  # Finder 图形认证保存的 SMB 条目 path 是 share 名（如 "home"，无前导 /），
  # 这里用 -p "$SHARE" 对齐；旧的 path=NULL 条目保留不动（默认不删）。
  local exists=0
  if security find-internet-password -a "$USER_NAME" -s "$HOST" -r "smb " \
       -p "$SHARE" >/dev/null 2>&1; then
    exists=1
  fi

  # 仅显式 --rebuild 才先删除；默认路径绝不删除既有可用条目。
  if [ "$rebuild" -eq 1 ] && [ "$exists" -eq 1 ]; then
    security delete-internet-password \
      -a "$USER_NAME" -s "$HOST" -r "smb " -p "$SHARE" >/dev/null 2>&1 || true
    exists=0
  fi

  local attempt rc use_u
  for attempt in 1 2; do
    use_u=0
    [ "$exists" -eq 1 ] && use_u=1
    if [ "$use_u" -eq 1 ]; then
      security add-internet-password -U \
        -a "$USER_NAME" -s "$HOST" -r "smb " -p "$SHARE" \
        "${readers[@]+"${readers[@]}"}" -w "$QNAP_PASS" >/dev/null 2>&1
    else
      security add-internet-password \
        -a "$USER_NAME" -s "$HOST" -r "smb " -p "$SHARE" \
        "${readers[@]+"${readers[@]}"}" -w "$QNAP_PASS" >/dev/null 2>&1
    fi
    rc=$?
    if [ "$rc" -eq 0 ]; then
      log "已写入/更新钥匙串 SMB 凭据 ${USER_NAME}@${HOST}（授权：${readers_desc}）"
      kstate "installed ${USER_NAME}@${HOST} path=${SHARE}"
      echo "OK: 已写入钥匙串 ${USER_NAME}@${HOST} (smb)，授权读取者：${readers_desc}"
      echo "下一步：launchctl kickstart -k gui/$(id -u)/com.topems.qnap-mount 后检查 $STATE"
      return 0
    fi
    # 带 NetAuth 时最常见失败是交互授权被取消：退回无头安全集合再试一次。
    if [ "$with_netauth" -eq 1 ] && [ "$attempt" -eq 1 ]; then
      readers=("${KEYCHAIN_READERS_SAFE[@]}")
      readers_desc="$(printf '%s ' "${readers[@]/#-T /}")"
      log "WARN NetAuthSysAgent 授权失败（可能未在交互终端确认），退回 mount_smbfs/security 集合重试"
      continue
    fi
    [ "$attempt" -eq 1 ] && sleep 2
  done

  kstate "keychain-install-failed"
  if [ "$rebuild" -eq 1 ]; then
    log "ERROR 写入钥匙串失败 ${USER_NAME}@${HOST}（--rebuild 已删除旧条目；QNAP_PASS 仍在 ${ENVF}，可重跑）"
    echo "ERROR: security add-internet-password 失败；旧条目已被 --rebuild 删除，QNAP_PASS 仍在 $ENVF" >&2
  else
    log "ERROR 写入钥匙串失败 ${USER_NAME}@${HOST}（未删除既有条目；可在终端交互挂载一次，或加 --rebuild 重建）"
    echo "ERROR: security add-internet-password 失败；既有条目未被删除。建议先在终端交互挂载一次，或用 --rebuild 显式重建" >&2
  fi
  return 1
}

case "${1:-mount}" in
  --install-keychain|install-keychain)
    shift
    install_keychain "$@"
    exit $?
    ;;
  mount|"")
    # 仅真实挂载分支写 ROOTF（回应 hbtykj 建议 5）。
    printf '%s\n' "$MP" >"$ROOTF"
    ;;
  -h|--help)
    cat <<EOF
usage: $0 [--install-keychain [--rebuild] [--with-netauth]]

  (默认)            探测并挂载 QNAP home 共享
                    凭据顺序由 QNAP_CREDENTIAL_MODE 控制：
                      auto(默认) 有 QNAP_PASS 走 env URL，否则钥匙串 -N
                      url        仅 env URL（缺 QNAP_PASS 即失败）
                      keychain   先钥匙串 -N，失败回退 env URL
  --install-keychain  可选：从 $ENVF 的 QNAP_PASS 写入/更新钥匙串（path=${SHARE}，
                      默认不删除既有条目）；无头 -N 不保证可用，QNAP_PASS 仍需保留
    --rebuild       显式删除该 share 路径条目后重建（仅在 ACL 确实需要重置时使用）
    --with-netauth  额外授权 NetAuthSysAgent（需在交互终端运行，可能弹钥匙串授权）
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

# 4) 凭据准备。钥匙串条目存在性仅作 DEBUG（回应 hbtykj 建议 3）：security 自执行
#    对自己创建的条目有 ACL 天然放行，“find 成功”证明不了 mount_smbfs 能读取；
#    条目若记在别的 server/path 名下也会误报缺失。真正成败以挂载结果为准。
if [ -z "${QNAP_PASS:-}" ] || [ "$CRED_MODE" = "keychain" ]; then
  if ! security find-internet-password -s "$HOST" -a "$USER_NAME" -r "smb " >/dev/null 2>&1; then
    log "DEBUG 未在 $HOST 下找到 $USER_NAME 的 SMB 钥匙串条目（可能在别的 server/path 名下）；继续尝试，失败以 mount-failed 为准"
  fi
fi

USER_ENC=$(python3 -c "import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1],safe=''))" "$USER_NAME")
SHARE_ENC=$(python3 -c "import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1],safe=''))" "$SHARE")
# 口令走 stdin，不进 argv：`python3 -c ... "$QNAP_PASS"` 会让明文在 python3 进程的
# argv 里停留数十毫秒（ps/spindump 可读），而 URL 内嵌口令的窗口只在 mount_smbfs
# 一次调用内。用户名/共享名不敏感，仍走 argv。
PW_ENC=""
if [ -n "${QNAP_PASS:-}" ]; then
  PW_ENC=$(printf '%s' "$QNAP_PASS" | python3 -c 'import sys,urllib.parse;print(urllib.parse.quote(sys.stdin.read(),safe=""))')
fi

# 5) 挂载候选。统一用 $MOUNT_SMBFS_BIN 绝对路径（回应 hbtykj 阻断 1）。
#    mount_smbfs 的认证错误文本不含口令；这里也不回显完整 URL。
mkdir -p "$MP" 2>/dev/null
mount_url() {
  [ -n "$PW_ENC" ] || return 2
  "$MOUNT_SMBFS_BIN" "//${USER_ENC}:${PW_ENC}@${HOST}/${SHARE_ENC}" "$MP" 2>>"$LOG"
}
mount_keychain() {
  # -N：不交互、从钥匙串取口令；无头会话可能因 ACL/分区授权失败而 rc77。
  "$MOUNT_SMBFS_BIN" -N "//${USER_ENC}@${HOST}/${SHARE_ENC}" "$MP" 2>>"$LOG"
}

mount_ok=0
used=""
case "$CRED_MODE" in
  url)
    if mount_url && probe_usable "$MP"; then
      mount_ok=1; used="url"
    fi
    ;;
  keychain)
    if mount_keychain && probe_usable "$MP"; then
      mount_ok=1; used="keychain"
    elif [ -n "$PW_ENC" ] && mount_url && probe_usable "$MP"; then
      mount_ok=1; used="url-fallback"
    fi
    ;;
  auto|*)
    if [ -n "$PW_ENC" ]; then
      if mount_url && probe_usable "$MP"; then
        mount_ok=1; used="url"
      fi
    elif mount_keychain && probe_usable "$MP"; then
      mount_ok=1; used="keychain"
    fi
    ;;
esac

if [ "$mount_ok" -eq 1 ]; then
  case "$used" in
    url) log "已挂载 ${SHARE} -> ${MP}（env URL 凭据，mode=${CRED_MODE}）" ;;
    url-fallback)
      log "WARN 钥匙串 -N 失败，已回退 env URL 凭据挂载 ${SHARE} -> ${MP}（mode=${CRED_MODE}）"
      ;;
    keychain) log "已挂载 ${SHARE} -> ${MP}（钥匙串凭据，mode=${CRED_MODE}）" ;;
  esac
  state "mounted $MP"
else
  log "WARN 挂载 ${SHARE} 失败或不可用 -> ${MP}（mode=${CRED_MODE}，详见 ${LOG}）"
  state "mount-failed"
  exit 1
fi
