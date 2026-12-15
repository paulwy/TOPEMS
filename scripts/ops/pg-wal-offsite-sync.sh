#!/usr/bin/env bash
# pg-wal-offsite-sync.sh — 把本地 WAL 归档增量同步到异地（QNAP/TC），并清理本地暂存。
#
# 安全策略（v1，保守）：
#   - 异地目录只做增量复制（rsync -a，不带 --delete），绝不因本地清理而删除异地副本；
#   - 本地暂存 WAL 在“成功同步之后”才按 LOCAL_KEEP_DAYS 清理（默认 3 天）；
#   - 异地保留策略待观测 WAL 增长后再定（见 docs/ops/runbooks/postgres-pitr-wal.md）；
#   - 单实例锁，避免 launchd 重叠运行；磁盘/挂载不可用则跳过并记录，不删任何数据。
#
# 用法：
#   pg-wal-offsite-sync.sh            # 预检 + 同步 + 本地清理
#   pg-wal-offsite-sync.sh --check    # 只做环境/挂载/可写性检查
set -euo pipefail

export PATH="/opt/homebrew/opt/postgresql@18/bin:$PATH"

ARCHIVE_DIR="${TOPEMS_WAL_ARCHIVE_DIR:-/Users/xingzhai/topems/pg-wal-archive}"
# 异地目标：默认 QNAP（share/home）。可用 TOPEMS_WAL_OFFSITE_DIR 覆盖为 TC/ACASIS。
OFFSITE_DIR="${TOPEMS_WAL_OFFSITE_DIR:-/Users/xingzhai/mnt/qnap/topems-pg-wal}"
LOCAL_KEEP_DAYS="${TOPEMS_WAL_LOCAL_KEEP_DAYS:-3}"
MIN_FREE_GB="${TOPEMS_WAL_MIN_FREE_GB:-2}"
LOG_FILE="$ARCHIVE_DIR/offsite-sync.log"
LOCK_DIR="$ARCHIVE_DIR/.sync.lock"

mkdir -p "$ARCHIVE_DIR"
log() { printf '%s %s\n' "$(date '+%Y-%m-%dT%H:%M:%S%z')" "$*" >>"$LOG_FILE"; }

free_gb="$(df -g "$ARCHIVE_DIR" | awk 'NR==2{print $4}')"
if [[ "${free_gb:-0}" -lt "$MIN_FREE_GB" ]]; then
  log "SKIP: 本地可用 ${free_gb}G < ${MIN_FREE_GB}G"
  exit 0
fi

# 异地挂载/可写预检（不依赖 rsync 报错才发现掉线）。
if ! mkdir -p "$OFFSITE_DIR" 2>/dev/null || ! touch "$OFFSITE_DIR/.write-test" 2>/dev/null; then
  log "SKIP: 异地目录不可写或未挂载: $OFFSITE_DIR"
  exit 0
fi
rm -f "$OFFSITE_DIR/.write-test"

if [[ "${1:-}" == "--check" ]]; then
  echo "OK archive=$ARCHIVE_DIR offsite=$OFFSITE_DIR local_keep=${LOCAL_KEEP_DAYS}d free=${free_gb}G"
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
  exit 1
fi

after="$(find "$OFFSITE_DIR" -maxdepth 1 -type f 2>/dev/null | wc -l | tr -d ' ')"
log "OK rsync done, offsite_files=$after"

# 仅在同步成功后清理本地过期暂存：WAL 段为 24 位十六进制，另含 .backup/.history。
# 用 -mtime +N（按天），且限定文件名形态，避免误删其它文件。
deleted=0
while IFS= read -r -d '' f; do
  rm -f "$f" && deleted=$((deleted + 1))
done < <(find "$ARCHIVE_DIR" -maxdepth 1 -type f \
  \( -name '[0-9A-Fa-f]*' -o -name '*.backup' -o -name '*.history' \) \
  -mtime "+$LOCAL_KEEP_DAYS" -print0 2>/dev/null)
if [[ "$deleted" -gt 0 ]]; then
  log "PRUNE local older than ${LOCAL_KEEP_DAYS}d: $deleted files"
fi

exit 0
