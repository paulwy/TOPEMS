#!/usr/bin/env bash
# pg-basebackup.sh — 每周物理基础备份（pg_basebackup）+ pg_verifybackup 校验。
#
# 与每日/每小时逻辑 pg_dump 的区别：
#   - 物理拷贝整个数据目录，配合 WAL 归档可做 PITR（时间点恢复）；
#   - 不触碰在线数据目录，输出到独立的 BASE_DIR；
#   - 默认只新增备份、不删除旧备份；加 --prune 才按 KEEP 清理（删除前打印）。
#
# 连接：本地 Unix socket + peer 超管 xingzhai（/tmp），无需口令；
#       超级用户天然具备 REPLICATION 权限，可直接 pg_basebackup。
#
# 用法：
#   pg-basebackup.sh             # 执行一次基础备份并校验（不删旧份）
#   pg-basebackup.sh --prune     # 备份+校验成功后，按 KEEP 清理旧基础备份
#   pg-basebackup.sh --check     # 只检查环境/磁盘/目标可写
set -euo pipefail

export PATH="/opt/homebrew/opt/postgresql@18/bin:$PATH"

DB="${TOPEMS_DB:-topems_prod}"
PGHOST="${TOPEMS_PGHOST:-/tmp}"
PGUSER="${TOPEMS_PGUSER:-xingzhai}"
BASE_DIR="${TOPEMS_BASEBACKUP_DIR:-/Users/xingzhai/topems/basebackups}"
KEEP="${TOPEMS_BASEBACKUP_KEEP:-8}"
MIN_FREE_GB="${TOPEMS_BASEBACKUP_MIN_FREE_GB:-20}"
LOG_FILE="$BASE_DIR/basebackup.log"
LOCK_DIR="$BASE_DIR/.run.lock"

mkdir -p "$BASE_DIR"
log() { printf '%s %s\n' "$(date '+%Y-%m-%dT%H:%M:%S%z')" "$*" >>"$LOG_FILE"; }

free_gb="$(df -g "$BASE_DIR" | awk 'NR==2{print $4}')"
if [[ "${free_gb:-0}" -lt "$MIN_FREE_GB" ]]; then
  log "SKIP: 可用 ${free_gb}G < ${MIN_FREE_GB}G"
  exit 0
fi

if [[ "${1:-}" == "--check" ]]; then
  echo "OK dir=$BASE_DIR keep=$KEEP free=${free_gb}G db=$DB"
  exit 0
fi

if ! mkdir "$LOCK_DIR" 2>/dev/null; then
  if [[ -n "$(find "$LOCK_DIR" -maxdepth 0 -mmin +360 2>/dev/null)" ]]; then
    rmdir "$LOCK_DIR" 2>/dev/null || true
    mkdir "$LOCK_DIR"
    log "回收陈旧锁"
  else
    log "SKIP: 另一轮基础备份仍在运行（$LOCK_DIR）"
    exit 0
  fi
fi
cleanup() { rmdir "$LOCK_DIR" 2>/dev/null || true; }
trap cleanup EXIT

TS="$(date +%Y%m%d-%H%M%S)"
DST="$BASE_DIR/${DB}-base-$TS"

if [[ -e "$DST" ]]; then
  log "FAILED: 目标已存在: $DST"
  exit 1
fi

log "START pg_basebackup -> $(basename "$DST")"
# -Fp 普通文件格式；-Xs 备份期间流式拉取 WAL；-v 输出进度到日志。
if ! pg_basebackup -h "$PGHOST" -U "$PGUSER" -D "$DST" -Fp -Xs -v >>"$LOG_FILE" 2>&1; then
  log "FAILED: pg_basebackup 失败，保留现场目录供排查: $DST"
  exit 1
fi

# PG18 自带 pg_verifybackup；校验备份完整性（含 backup_manifest）。
if ! pg_verifybackup "$DST" >>"$LOG_FILE" 2>&1; then
  log "FAILED: pg_verifybackup 未通过: $DST"
  exit 1
fi

SIZE="$(du -sh "$DST" 2>/dev/null | cut -f1)"
log "OK basebackup $(basename "$DST") size=$SIZE verified"

# 仅在显式 --prune 时清理：按目录名时间戳排序，保留最新 KEEP 份。
# 用管道 while-read 而非 mapfile，兼容 macOS 自带 bash 3.2。
if [[ "${1:-}" == "--prune" ]]; then
  ls -1dt "$BASE_DIR"/${DB}-base-* 2>/dev/null | tail -n +$((KEEP + 1)) | while IFS= read -r d; do
    [[ -n "$d" ]] || continue
    log "PRUNE $(basename "$d")"
    rm -rf "$d"
  done
fi

exit 0
