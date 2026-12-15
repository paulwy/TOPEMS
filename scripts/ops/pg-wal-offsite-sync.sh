#!/usr/bin/env bash
# pg-wal-offsite-sync.sh — 把本地 WAL 归档增量同步到异机副本（QNAP/TC），并清理本地暂存。
#
# 安全策略（v2）：
#   - 异机目录只做增量复制（rsync -a，不带 --delete），绝不因本地清理而删除异机副本；
#   - 本地暂存 WAL 在“成功同步之后”才按 LOCAL_KEEP_DAYS 清理（默认 3 天）；
#   - 异机保留策略待观测 WAL 增长后再定（见 docs/ops/runbooks/postgres-pitr-wal.md）；
#   - 单实例锁，避免 launchd 重叠运行；
#   - 挂载/磁盘不可用一律写 offsite.state=FAILED 并非零退出，绝不把 WAL 写进本机盘后假装成功。
#
# 重要：QNAP/TC 与生产机同在 192.168.110.0/24 同一场地，这里是“异机副本”，不是“异地容灾”。
#
# 用法：
#   pg-wal-offsite-sync.sh            # 预检 + 同步 + 本地清理
#   pg-wal-offsite-sync.sh --check    # 只做环境/挂载/可写性检查（不满足时非零退出）
set -euo pipefail

export PATH="/opt/homebrew/opt/postgresql@18/bin:$PATH"

ARCHIVE_DIR="${TOPEMS_WAL_ARCHIVE_DIR:-/Users/xingzhai/topems/pg-wal-archive}"
# 异机目标：默认 QNAP（share/home）。可用 TOPEMS_WAL_OFFSITE_DIR 覆盖为 TC/ACASIS。
OFFSITE_DIR="${TOPEMS_WAL_OFFSITE_DIR:-/Users/xingzhai/mnt/qnap/topems-pg-wal}"
LOCAL_KEEP_DAYS="${TOPEMS_WAL_LOCAL_KEEP_DAYS:-3}"
MIN_FREE_GB="${TOPEMS_WAL_MIN_FREE_GB:-2}"
LOG_FILE="$ARCHIVE_DIR/offsite-sync.log"
STATE_FILE="$ARCHIVE_DIR/offsite.state"
LOCK_DIR="$ARCHIVE_DIR/.sync.lock"

mkdir -p "$ARCHIVE_DIR"
log() { printf '%s %s\n' "$(date '+%Y-%m-%dT%H:%M:%S%z')" "$*" >>"$LOG_FILE"; }

write_state() {
  local status="$1" detail="$2"
  {
    printf 'status=%s\n' "$status"
    printf 'updated=%s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ')"
    printf 'detail=%s\n' "$detail"
  } >"$STATE_FILE" 2>/dev/null || true
}

# df -Pk：POSIX 单行输出、1K 块，避免设备名过长换行导致 NR==2 取错列；再做数值校验。
free_kb="$(df -Pk "$ARCHIVE_DIR" | awk 'NR==2{print $4}')"
if ! [[ "$free_kb" =~ ^[0-9]+$ ]]; then
  log "FAILED: 无法判定本地可用空间（df 输出异常: ${free_kb:-empty}）"
  write_state FAILED "df-unparseable"
  exit 1
fi
free_gb=$((free_kb / 1024 / 1024))
if (( free_gb < MIN_FREE_GB )); then
  log "FAILED: 本地可用 ${free_gb}G < ${MIN_FREE_GB}G，跳过同步（WAL 仍在本地暂存，需人工处理磁盘）"
  write_state FAILED "local-disk-low:${free_gb}G"
  exit 1
fi

# 关键预检：证明 OFFSITE_DIR 确实位于“独立挂载卷”，而不是 SMB 未挂载时在本机盘 mkdir 出来的假目录。
# 做法：取 OFFSITE_DIR 最近的已存在祖先（未挂载时就是本机的 /Users/xingzhai/mnt/qnap），
# 比较其设备号(st_dev)与本地归档目录；相同即说明目标落在生产系统盘上，必须拒绝同步。
probe="$OFFSITE_DIR"
while [[ ! -e "$probe" && "$probe" != "/" ]]; do
  probe="$(dirname "$probe")"
done
local_dev="$(stat -f '%d' "$ARCHIVE_DIR" 2>/dev/null || echo "")"
off_dev="$(stat -f '%d' "$probe" 2>/dev/null || echo "")"
# df 第一列是文件系统源（SMB 为 //user@host/share，本地为 /dev/disk...），便于日志定位。
off_source="$(df -Pk "$probe" 2>/dev/null | awk 'NR==2{print $1}')"
off_source="${off_source:-unknown}"
if [[ -z "$local_dev" || -z "$off_dev" || "$local_dev" == "$off_dev" ]]; then
  log "FAILED: 异机目录未落在独立挂载卷（疑似未挂载）: $OFFSITE_DIR probe=$probe source=$off_source"
  write_state FAILED "offsite-not-mounted:${probe}:${off_source}"
  exit 1
fi

# 已确认是独立卷，再建子目录并做可写探测。
if ! mkdir -p "$OFFSITE_DIR" 2>/dev/null || ! touch "$OFFSITE_DIR/.write-test" 2>/dev/null; then
  log "FAILED: 异机目录不可写: $OFFSITE_DIR"
  write_state FAILED "offsite-not-writable"
  exit 1
fi
rm -f "$OFFSITE_DIR/.write-test"

if [[ "${1:-}" == "--check" ]]; then
  echo "OK archive=$ARCHIVE_DIR offsite=$OFFSITE_DIR source=$off_source local_keep=${LOCAL_KEEP_DAYS}d free=${free_gb}G"
  write_state OK "check-ok"
  exit 0
fi

if ! mkdir "$LOCK_DIR" 2>/dev/null; then
  if [[ -n "$(find "$LOCK_DIR" -maxdepth 0 -mmin +120 2>/dev/null)" ]]; then
    rmdir "$LOCK_DIR" 2>/dev/null || true
    mkdir "$LOCK_DIR"
    log "回收陈旧同步锁"
  else
    log "SKIP: 另一轮同步仍在运行（$LOCK_DIR）"
    exit 0
  fi
fi
cleanup() { rmdir "$LOCK_DIR" 2>/dev/null || true; }
trap cleanup EXIT

before="$(find "$ARCHIVE_DIR" -maxdepth 1 -type f 2>/dev/null | wc -l | tr -d ' ')"
log "START rsync $ARCHIVE_DIR -> $OFFSITE_DIR (files=$before)"

# -a 保留属性；--partial 断点续传；--timeout 避免 SMB 挂死；不带 --delete。
if ! rsync -a --partial --timeout=180 "$ARCHIVE_DIR/" "$OFFSITE_DIR/"; then
  log "FAILED: rsync 退出码 $?（本地 WAL 保留，下轮重试）"
  write_state FAILED "rsync-failed"
  exit 1
fi

after="$(find "$OFFSITE_DIR" -maxdepth 1 -type f 2>/dev/null | wc -l | tr -d ' ')"
log "OK rsync done, offsite_files=$after"
write_state OK "synced:files=${after}"

# 仅在同步成功后清理本地过期暂存。
# WAL 段为 24 位十六进制；备份标签为 <24hex>[.<8hex>].backup（备份历史文件带偏移量）；
# 时间线历史为 <8hex>.history。用严格正则逐名校验，避免旧实现“首字符落在十六进制区间即命中”误删。
is_wal_name() {
  local n="$1"
  [[ "$n" =~ ^[0-9A-Fa-f]{24}$ ]] \
    || [[ "$n" =~ ^[0-9A-Fa-f]{24}(\.[0-9A-Fa-f]{8})?\.backup$ ]] \
    || [[ "$n" =~ ^[0-9A-Fa-f]{8}\.history$ ]]
}

deleted=0
while IFS= read -r -d '' f; do
  base="${f##*/}"
  if is_wal_name "$base"; then
    rm -f "$f" && deleted=$((deleted + 1))
  fi
done < <(find "$ARCHIVE_DIR" -maxdepth 1 -type f -mtime "+$LOCAL_KEEP_DAYS" -print0 2>/dev/null)
if [[ "$deleted" -gt 0 ]]; then
  log "PRUNE local older than ${LOCAL_KEEP_DAYS}d: $deleted files"
fi

exit 0
