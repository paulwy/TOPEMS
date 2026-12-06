#!/bin/bash
# backup-to-acasis.sh — 生产 dump 异地归档到 TC（Apple）上外接的 ACASIS USB 硬盘
#
# 目标：~/mnt/ACASIS/topems-archive（SMB 共享，TC 主机 192.168.110.200）
# 保留：最近 RETAIN_DAYS 天（默认 30）
# 校验：源与目标 sha256 一致才删源侧旧份；目标侧每月抽查可读性
#
# 用法：
#   backup-to-acasis.sh            归档最新 dump（幂等）
#   backup-to-acasis.sh --check    只做前置检查（挂载/可写/容量）
#   backup-to-acasis.sh --verify   对目标目录全部归档做 sha256 复核
#
# 设计要点：
#   - 卷健康三层探测：SMB 445 端口 → 挂载条目 → 25s 内目录可列举
#   - 所有 SMB 操作经 with_timeout 包裹：TC 休眠导致内核态挂起时快速失败（exit 3），不阻塞 launchd
#   - 挂载不在先：调用 scripts/ops/tc-mount.sh 自愈后再判断
#   - 用 .part + mv，远端不会出现半份文件
#   - 归档前后各校验一次 sha256
#   - 本地备份目录本身只留 2 份，历史靠 ACASIS 承担
set -uo pipefail
export PATH="/opt/homebrew/opt/postgresql@18/bin:/usr/bin:/bin:/usr/sbin:/sbin"

BASE="${TOPEMS_BASE:-/Users/xingzhai/TOPEMS}"
SRC_DIR="$BASE/backups"
# ACASIS 由本任务自建 SMB 会话（同一共享全机只允许一个会话，用户会话的挂载对其他进程不可访问）
MOUNT_DIR="${ACASIS_MOUNT:-/Users/xingzhai/mnt/acasis-root}"
DEST_DIR="$MOUNT_DIR/topems-archive"
MOUNT_SCRIPT="$BASE/scripts/ops/tc-mount.sh"
LOG="$BASE/ops/backup-acasis.log"
RETAIN_DAYS="${RETAIN_DAYS:-30}"
SMB_HOST="${SMB_HOST:-192.168.110.200}"
MODE="${1:-copy}"

mkdir -p "$SRC_DIR" "$(dirname "$LOG")"
log() { printf '%s %s\n' "$(date '+%F %T')" "$*" >>"$LOG"; }
fail() { log "FAILED: $*"; echo "FAILED: $*" >&2; exit 1; }

# 卷挂起/不可达：快速失败，区别于普通错误（exit 3）
vol_dead() { log "ABORT: $*"; echo "ABORT: $*" >&2; exit 3; }

# 通用超时包装：$1=秒，其余=命令；超时返回 124 且不阻塞调用方
with_timeout() {
  local t="$1"; shift
  "$@" &
  local pid=$! i=0
  while kill -0 "$pid" 2>/dev/null; do
    if [ "$i" -ge "$t" ]; then
      # 内核态阻塞（如挂起的 smbfs）无法被 kill 终止，绝不能在超时后 wait
      kill -9 "$pid" 2>/dev/null
      return 124
    fi
    sleep 1; i=$((i + 1))
  done
  wait "$pid"
}

smb_port_open() { nc -z -G 3 -w 4 "$SMB_HOST" 445 >/dev/null 2>&1; }
is_mounted() { mount | grep -q "on $MOUNT_DIR (smbfs"; }
volume_ok() {
  is_mounted || return 1
  with_timeout 10 /bin/test -d "$DEST_DIR" || return 1
  with_timeout 15 /bin/ls "$DEST_DIR" >/dev/null 2>&1 || return 1
  return 0
}

# 自建 SMB 会话：先清掉用户会话残留挂载（同共享只允许一个会话），再以本进程身份挂载
ensure_mount() {
  volume_ok && return 0
  smb_port_open || return 2
  for m in /Users/xingzhai/mnt/ACASIS /Users/xingzhai/mnt/ACASIS.fallback "$MOUNT_DIR"; do
    if mount | grep -q " on $m "; then
      log "清理残留挂载 ${m}"
      with_timeout 15 /sbin/umount -f "$m" >/dev/null 2>&1
    fi
  done
  with_timeout 10 /bin/mkdir -p "$MOUNT_DIR" || return 1
  if [ -f "$BASE/.secrets/tc.env" ]; then
    # shellcheck disable=SC1091
    . "$BASE/.secrets/tc.env"
    out=$(with_timeout 30 mount_smbfs "//${TC_USER:-xingzhai}:${TC_PASS}@${SMB_HOST}/ACASIS" "$MOUNT_DIR" 2>&1)
    printf '%s\n' "$out" | sed -E 's#//[^@]*@#//***@#g' >>"$LOG"
    [ -n "$(mount | grep " on $MOUNT_DIR ")" ] && log "已自建 SMB 会话 ${MOUNT_DIR}"
  fi
  volume_ok && return 0
  return 1
}

smb_port_open || vol_dead "TC $SMB_HOST:445 不可达（设备休眠或共享服务停止），本次跳过归档；本地 dump 保留"
if ! is_mounted && [ -x "$MOUNT_SCRIPT" ]; then
  with_timeout 30 bash "$MOUNT_SCRIPT" >>"$LOG" 2>&1 || true
fi

rc=0; ensure_mount || rc=$?
case "$rc" in
  0) ;;
  2) vol_dead "TC $SMB_HOST:445 不可达，本次跳过归档；本地 dump 保留" ;;
  *) vol_dead "ACASIS 卷无响应（SMB 会话挂起），请重启 TC 电源后重试；本地 dump 保留" ;;
esac

with_timeout 15 /bin/mkdir -p "$DEST_DIR" 2>/dev/null || vol_dead "无法创建归档目录 ${DEST_DIR}（卷无响应）"

# 容量：至少保留 5 GB 余量
AVAIL_KB=$(with_timeout 15 df -k "$DEST_DIR" 2>/dev/null | awk 'NR==2{print $4}')
[ -n "${AVAIL_KB:-}" ] || vol_dead "df 读取超时，卷疑似挂起"
[ "$AVAIL_KB" -gt 5242880 ] || fail "ACASIS 可用空间不足 5 GB（${AVAIL_KB:-unknown} KB）"

if [ "$MODE" = "--check" ]; then
  echo "OK mount=$MOUNT_DIR dest=$DEST_DIR avail=$((AVAIL_KB / 1024 / 1024))GB"
  exit 0
fi

if [ "$MODE" = "--verify" ]; then
  n=0; bad=0
  for f in "$DEST_DIR"/*.dump; do
    [ -f "$f" ] || continue
    n=$((n + 1))
    exp=$(with_timeout 15 cat "$f.sha256" 2>/dev/null | awk '{print $1}')
    if [ -z "$exp" ]; then log "WARN 缺 sha256：$(basename "$f")"; bad=$((bad + 1)); continue; fi
    act=$(with_timeout 60 shasum -a 256 "$f" 2>/dev/null | awk '{print $1}')
    [ "$exp" = "$act" ] || { log "FAIL sha256 不符：$(basename "$f")"; bad=$((bad + 1)); }
  done
  log "verify done files=$n bad=$bad"
  [ "$bad" -eq 0 ] || exit 1
  echo "OK verified=$n"
  exit 0
fi

# 取最新一份 dump
LATEST=$(ls -t "$SRC_DIR"/topems_prod-*.dump 2>/dev/null | head -1)
[ -n "$LATEST" ] || fail "源目录没有可归档的 dump：$SRC_DIR"

NAME=$(basename "$LATEST")
DEST="$DEST_DIR/$NAME"

if with_timeout 15 /bin/test -f "$DEST"; then
  SRC_SUM=$(shasum -a 256 "$LATEST" | awk '{print $1}')
  DST_SUM=$(with_timeout 60 shasum -a 256 "$DEST" 2>/dev/null | awk '{print $1}')
  if [ "$SRC_SUM" = "$DST_SUM" ]; then
    log "已存在且校验一致，跳过：$NAME"
    echo "SKIP $NAME"
  else
    log "已存在但校验不符，重新覆盖：$NAME"
    with_timeout 120 cp "$LATEST" "$DEST.part" || vol_dead "覆盖拷贝超时 $NAME"
    with_timeout 20 mv "$DEST.part" "$DEST" || vol_dead "覆盖 mv 超时 $NAME"
    shasum -a 256 "$DEST" | awk '{print $1"  '"$NAME"'"}' >"$DEST.sha256"
    echo "REPLACED $NAME"
  fi
else
  log "归档开始：$NAME ($(du -h "$LATEST" | awk '{print $1}'))"
  with_timeout 300 cp "$LATEST" "$DEST.part" || vol_dead "拷贝超时 $NAME"
  SRC_SUM=$(shasum -a 256 "$LATEST" | awk '{print $1}')
  DST_SUM=$(with_timeout 120 shasum -a 256 "$DEST.part" 2>/dev/null | awk '{print $1}')
  [ "$SRC_SUM" = "$DST_SUM" ] || { with_timeout 10 rm -f "$DEST.part"; fail "sha256 不一致 $NAME"; }
  with_timeout 20 mv "$DEST.part" "$DEST" || vol_dead "mv 超时 $NAME"
  printf '%s  %s\n' "$SRC_SUM" "$NAME" >"$DEST.sha256"
  log "归档完成并校验通过：$NAME"
  echo "ARCHIVED $NAME"
fi

# 保留策略：按文件名日期滚动，超过 RETAIN_DAYS 的删除
CUTOFF=$(date -v-"${RETAIN_DAYS}"d +%Y%m%d 2>/dev/null || date -d "-${RETAIN_DAYS} days" +%Y%m%d)
for f in "$DEST_DIR"/topems_prod-*.dump; do
  [ -f "$f" ] || continue
  d=$(basename "$f" | sed -E 's/topems_prod-([0-9]{8})-.*/\1/')
  [ -n "$d" ] && [ "$d" -lt "$CUTOFF" ] && { with_timeout 10 rm -f "$f" "$f.sha256"; log "过期删除：$(basename "$f")"; }
done

COUNT=$(with_timeout 20 /bin/ls "$DEST_DIR"/*.dump 2>/dev/null | wc -l | tr -d ' ')
SIZE=$(with_timeout 20 du -sh "$DEST_DIR" 2>/dev/null | awk '{print $1}')
log "完成 archives=$COUNT size=$SIZE"
echo "OK archives=$COUNT size=$SIZE"
# root 运行时把产物交还用户，避免后续用户态运行无写权限
if [ "$(id -u)" = "0" ]; then
  /usr/sbin/chown -R xingzhai:staff "$LOG" 2>/dev/null || true
  /usr/sbin/chown -R xingzhai:staff "$DEST_DIR" 2>/dev/null || true
  /usr/sbin/chown xingzhai:staff "$MOUNT_DIR" 2>/dev/null || true
fi
