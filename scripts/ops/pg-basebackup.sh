#!/usr/bin/env bash
# pg-basebackup.sh — 每周物理基础备份（pg_basebackup）+ pg_verifybackup 校验。
#
# 与每日/每小时逻辑 pg_dump 的区别：
#   - 物理拷贝整个数据目录，配合 WAL 归档可做 PITR（时间点恢复）；
#   - 不触碰在线数据目录，输出到独立的 BASE_DIR；
#   - 默认只新增备份、不删除旧备份；加 --prune 才按 KEEP 清理（删除前打印）。
#
# 可靠性约定（v2）：
#   - 预检（磁盘/PG 可达/目录可写/容量估算）任一不满足都非零退出，--check 同样返回非零；
#   - 只有 pg_verifybackup 通过才写 .verified 标记；
#   - --prune 只轮转带 .verified 的备份，失败/半成品目录改名 *.FAILED 并保留、只告警，
#     绝不允许半成品凭“最新时间戳”占掉 KEEP 名额、把最老的好备份删掉。
#
# 连接：本地 Unix socket + peer 超管 xingzhai（/tmp），无需口令；
#       超级用户天然具备 REPLICATION 权限，可直接 pg_basebackup。
#
# 用法：
#   pg-basebackup.sh             # 执行一次基础备份并校验（不删旧份）
#   pg-basebackup.sh --prune     # 备份+校验成功后，按 KEEP 清理旧的已验证备份
#   pg-basebackup.sh --check     # 只检查环境/磁盘/PG/可写/容量（不满足时非零退出）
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
err() { log "$*"; echo "FAIL: $*" >&2; }

# 数值环境变量兜底，避免非法值让算术展开静默失败。
[[ "$KEEP" =~ ^[0-9]+$ ]] || KEEP=8
[[ "$MIN_FREE_GB" =~ ^[0-9]+$ ]] || MIN_FREE_GB=20

# 预检：返回 0=可备份；非 0=本轮应跳过（原因已写日志/stderr）。
preflight() {
  local free_kb free_gb size_bytes size_gb need_gb

  # 1) 磁盘可用空间（df -Pk 单行、1K 块；数值校验）。
  free_kb="$(df -Pk "$BASE_DIR" | awk 'NR==2{print $4}')"
  if ! [[ "$free_kb" =~ ^[0-9]+$ ]]; then
    err "无法判定磁盘可用空间（df 输出异常: ${free_kb:-empty}）"
    return 1
  fi
  free_gb=$((free_kb / 1024 / 1024))

  # 2) PG 可达 + 估算集群总大小（pg_database_size 求和）。
  if ! pg_isready -h "$PGHOST" -U "$PGUSER" -q; then
    err "PostgreSQL 不可达（host=$PGHOST user=$PGUSER），无法备份"
    return 1
  fi
  size_bytes="$(psql -h "$PGHOST" -U "$PGUSER" -d postgres -Atc \
    "SELECT coalesce(sum(pg_database_size(datname)),0) FROM pg_database;" 2>>"$LOG_FILE" || echo 0)"
  if ! [[ "$size_bytes" =~ ^[0-9]+$ ]]; then
    err "无法估算数据库大小（pg_database_size 查询失败）"
    return 1
  fi
  size_gb=$((size_bytes / 1024 / 1024 / 1024))
  # 物理备份约等于数据目录大小，另留 20% 给 WAL/临时文件，并与硬下限取大。
  need_gb=$((size_gb * 12 / 10 + 2))
  if (( need_gb < MIN_FREE_GB )); then
    need_gb="$MIN_FREE_GB"
  fi
  if (( free_gb < need_gb )); then
    err "可用 ${free_gb}G < 估算需求 ${need_gb}G（数据约 ${size_gb}G，硬下限 ${MIN_FREE_GB}G）"
    return 1
  fi

  # 3) 目标目录可写。
  if ! touch "$BASE_DIR/.write-test" 2>/dev/null; then
    err "BASE_DIR 不可写: $BASE_DIR"
    return 1
  fi
  rm -f "$BASE_DIR/.write-test"

  echo "preflight ok: free=${free_gb}G need=${need_gb}G data≈${size_gb}G db=$DB"
  return 0
}

if [[ "${1:-}" == "--check" ]]; then
  if preflight; then
    echo "OK dir=$BASE_DIR keep=$KEEP db=$DB"
    exit 0
  fi
  echo "CHECK FAILED（详见 $LOG_FILE）" >&2
  exit 1
fi

if ! preflight; then
  log "FAILED: 预检未通过，本轮不执行备份"
  exit 1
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
  log "FAILED: pg_basebackup 失败，改名保留现场供排查: $DST"
  mv "$DST" "${DST}.FAILED" 2>/dev/null || true
  exit 1
fi

# PG18 自带 pg_verifybackup；校验备份完整性（含 backup_manifest）。
if ! pg_verifybackup "$DST" >>"$LOG_FILE" 2>&1; then
  log "FAILED: pg_verifybackup 未通过，改名保留现场: $DST"
  mv "$DST" "${DST}.FAILED" 2>/dev/null || true
  exit 1
fi

# 只有校验通过才打标记；prune 只认带标记的目录。
touch "$DST/.verified"
SIZE="$(du -sh "$DST" 2>/dev/null | cut -f1)"
log "OK basebackup $(basename "$DST") size=$SIZE verified"

# 仅在显式 --prune 时清理：只在“已验证”备份里按时间戳（目录名）排序，保留最新 KEEP 份。
# 用 NUL 分隔 + 数组，兼容 macOS 自带 bash 3.2（无 mapfile）。
if [[ "${1:-}" == "--prune" ]]; then
  verified=()
  while IFS= read -r -d '' d; do
    verified+=("$d")
  done < <(
    find "$BASE_DIR" -maxdepth 1 -type d \
      -name "${DB}-base-*" ! -name "*.FAILED" \
      -exec test -f '{}/.verified' \; -print0 2>/dev/null \
      | sort -z
  )
  n="${#verified[@]}"
  if (( n > KEEP )); then
    for ((i = 0; i < n - KEEP; i++)); do
      log "PRUNE $(basename "${verified[i]}")"
      rm -rf "${verified[i]}"
    done
  fi

  # 失败/半成品目录永不自动删除，只告警，避免占 KEEP 名额或被误清。
  failed_count="$(find "$BASE_DIR" -maxdepth 1 -type d -name "${DB}-base-*.FAILED" 2>/dev/null | wc -l | tr -d ' ')"
  if (( failed_count > 0 )); then
    log "WARN: ${failed_count} 个失败/未校验目录（*.FAILED）保留待人工处理，不参与 KEEP 轮转"
  fi
fi

exit 0
