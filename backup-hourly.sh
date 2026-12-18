#!/usr/bin/env bash
# backup-hourly.sh — topems_prod 小时级逻辑备份（RPO 过渡方案，WAL/PITR 上线前使用）
#
# 与每日 backup-topems.sh 的区别：
#   - 独立目录 backups-hourly/，不与每日 backups/ 混放，避免每日保留策略与 ACASIS 归档误取；
#   - 只保留最近 RETAIN_HOURLY（默认 24）份，单份约 140MB，24 份约 3.4GB；
#   - 仅本机短周期 RPO（防误删/误更新/逻辑损坏），不替代每日异地副本；
#   - WAL 归档/PITR 上线后本任务可停用（见 docs/ops/prod-architecture-closed-loop-2026-12-15.md P1-2）。
#
# 连接方式与每日脚本一致：Unix socket + peer 认证（OS 用户 xingzhai ↔ 角色 xingzhai），
# 不传 -h/-U，launchd 下无口令也不会走 TCP scram 失败。
#
# 用法：
#   backup-hourly.sh            # 执行一次备份并清理超量旧份
#   backup-hourly.sh --check    # 只检查环境/目录/磁盘，不实际 dump
set -euo pipefail
export PATH="/opt/homebrew/opt/postgresql@18/bin:$PATH"

DB="${TOPEMS_DB:-topems_prod}"
BACKUP_DIR="${TOPEMS_HOURLY_DIR:-$HOME/topems/backups-hourly}"
RETAIN="${TOPEMS_HOURLY_KEEP:-24}"
MIN_SIZE_BYTES=1048576
MIN_FREE_GB="${TOPEMS_HOURLY_MIN_FREE_GB:-5}"
LOG_FILE="$BACKUP_DIR/hourly.log"
LOCK_DIR="$BACKUP_DIR/.run.lock"

mkdir -p "$BACKUP_DIR"
log() { printf '%s %s\n' "$(date '+%Y-%m-%dT%H:%M:%S%z')" "$*" >>"$LOG_FILE"; }

# 磁盘水位：不足则跳过本轮（不删旧份腾空间，避免误删唯一副本）
free_gb="$(df -g "$BACKUP_DIR" | awk 'NR==2{print $4}')"
if [ "${free_gb:-0}" -lt "$MIN_FREE_GB" ]; then
  log "SKIP: 可用 ${free_gb}G < ${MIN_FREE_GB}G，本轮不备份"
  exit 0
fi

if [ "${1:-}" = "--check" ]; then
  echo "OK dir=$BACKUP_DIR retain=$RETAIN free=${free_gb}G db=$DB"
  exit 0
fi

# 单实例锁（macOS 无 flock，用 mkdir；陈旧锁 >2h 回收）
if ! mkdir "$LOCK_DIR" 2>/dev/null; then
  if [ -n "$(find "$LOCK_DIR" -maxdepth 0 -mmin +120 2>/dev/null)" ]; then
    rmdir "$LOCK_DIR" 2>/dev/null || true
    mkdir "$LOCK_DIR"
    log "回收陈旧锁"
  else
    log "SKIP: 另一轮小时备份仍在运行（$LOCK_DIR）"
    exit 0
  fi
fi
TS="$(date +%Y%m%d-%H%M%S)"
OUT="$BACKUP_DIR/${DB}-hourly-${TS}.dump"
TMP="$OUT.partial"

# 单一 EXIT trap：清理半成品并释放单实例锁。
# 注意：bash 后设的 trap 会覆盖先设的，切勿把“释放锁”和“清临时文件”拆成两个 trap。
cleanup() {
  rm -f "${TMP:-}" 2>/dev/null || true
  rmdir "$LOCK_DIR" 2>/dev/null || true
}
trap cleanup EXIT

log "START $DB -> $(basename "$OUT")"
pg_dump -d "$DB" --no-owner --format=custom --file="$TMP"

if ! pg_restore --list "$TMP" >/dev/null 2>&1; then
  log "FAILED: dump 不可读（$(du -h "$TMP" 2>/dev/null | cut -f1)）"
  exit 1
fi

SIZE="$(stat -f%z "$TMP")"
if [ "$SIZE" -lt "$MIN_SIZE_BYTES" ]; then
  log "FAILED: dump 体积异常（${SIZE} bytes < 1 MiB）"
  exit 1
fi

mv "$TMP" "$OUT"
log "OK $(basename "$OUT") $(du -h "$OUT" | cut -f1)"

# 只保留最近 RETAIN 份（按文件名时间戳排序，等价于按 mtime）
# 用 while-read 而非 mapfile，兼容 macOS 自带 bash 3.2。
ls -1t "$BACKUP_DIR"/${DB}-hourly-*.dump 2>/dev/null | tail -n +$((RETAIN + 1)) | while IFS= read -r f; do
  [ -n "$f" ] || continue
  rm -f "$f"
  log "PRUNE $(basename "$f")"
done
