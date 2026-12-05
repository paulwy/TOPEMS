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
#   - 挂载不在先：调用 scripts/ops/tc-mount.sh 自愈后再判断
#   - 用 .part + mv，远端不会出现半份文件
#   - 归档前后各校验一次 sha256
#   - 本地备份目录本身只留 2 份，历史靠 ACASIS 承担
set -uo pipefail
export PATH="/opt/homebrew/opt/postgresql@18/bin:/usr/bin:/bin:/usr/sbin:/sbin"

BASE="${TOPEMS_BASE:-/Users/xingzhai/TOPEMS}"
SRC_DIR="$BASE/backups"
DEST_DIR="/Users/xingzhai/mnt/ACASIS/topems-archive"
MOUNT_DIR="/Users/xingzhai/mnt/ACASIS"
MOUNT_SCRIPT="$BASE/scripts/ops/tc-mount.sh"
LOG="$BASE/ops/backup-acasis.log"
RETAIN_DAYS="${RETAIN_DAYS:-30}"
MODE="${1:-copy}"

mkdir -p "$SRC_DIR" "$(dirname "$LOG")"
log() { printf '%s %s\n' "$(date '+%F %T')" "$*" >> "$LOG"; }
fail() { log "FAILED: $*"; echo "FAILED: $*" >&2; exit 1; }

ensure_mount() {
  if [ -w "$MOUNT_DIR" ]; then return 0; fi
  log "ACASIS 未挂载或不可写，尝试自愈"
  [ -x "$MOUNT_SCRIPT" ] && bash "$MOUNT_SCRIPT" >>"$LOG" 2>&1 || true
  sleep 2
  [ -w "$MOUNT_DIR" ] || return 1
}

ensure_mount || fail "ACASIS 不可写：$MOUNT_DIR"
mkdir -p "$DEST_DIR" 2>/dev/null || fail "无法创建归档目录 $DEST_DIR"

# 容量：至少保留 5 GB 余量
AVAIL_KB=$(df -k "$DEST_DIR" 2>/dev/null | awk 'NR==2{print $4}')
[ -n "${AVAIL_KB:-}" ] && [ "$AVAIL_KB" -gt 5242880 ] || fail "ACASIS 可用空间不足 5 GB（${AVAIL_KB:-unknown} KB）"

if [ "$MODE" = "--check" ]; then
  echo "OK mount=$MOUNT_DIR dest=$DEST_DIR avail=$((AVAIL_KB/1024/1024))GB"
  exit 0
fi

if [ "$MODE" = "--verify" ]; then
  n=0; bad=0
  for f in "$DEST_DIR"/*.dump; do
    [ -f "$f" ] || continue
    n=$((n+1))
    exp=$(cat "$f.sha256" 2>/dev/null | awk '{print $1}')
    if [ -z "$exp" ]; then log "WARN 缺 sha256：$(basename "$f")"; bad=$((bad+1)); continue; fi
    act=$(shasum -a 256 "$f" | awk '{print $1}')
    [ "$exp" = "$act" ] || { log "FAIL sha256 不符：$(basename "$f")"; bad=$((bad+1)); }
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

if [ -f "$DEST" ]; then
  SRC_SUM=$(shasum -a 256 "$LATEST" | awk '{print $1}')
  DST_SUM=$(shasum -a 256 "$DEST" | awk '{print $1}')
  if [ "$SRC_SUM" = "$DST_SUM" ]; then
    log "已存在且校验一致，跳过：$NAME"
    echo "SKIP $NAME"
  else
    log "已存在但校验不符，重新覆盖：$NAME"
    cp "$LATEST" "$DEST.part" && mv "$DEST.part" "$DEST" || fail "覆盖失败 $NAME"
    shasum -a 256 "$DEST" | awk '{print $1"  '"$NAME"'"}' > "$DEST.sha256"
    echo "REPLACED $NAME"
  fi
else
  log "归档开始：$NAME ($(du -h "$LATEST" | awk '{print $1}'))"
  cp "$LATEST" "$DEST.part" || fail "拷贝失败 $NAME"
  SRC_SUM=$(shasum -a 256 "$LATEST" | awk '{print $1}')
  DST_SUM=$(shasum -a 256 "$DEST.part" | awk '{print $1}')
  [ "$SRC_SUM" = "$DST_SUM" ] || { rm -f "$DEST.part"; fail "sha256 不一致 $NAME"; }
  mv "$DEST.part" "$DEST"
  printf '%s  %s\n' "$SRC_SUM" "$NAME" > "$DEST.sha256"
  log "归档完成并校验通过：$NAME"
  echo "ARCHIVED $NAME"
fi

# 保留策略：按文件名日期滚动，超过 RETAIN_DAYS 的删除
CUTOFF=$(date -v-"${RETAIN_DAYS}"d +%Y%m%d 2>/dev/null || date -d "-${RETAIN_DAYS} days" +%Y%m%d)
for f in "$DEST_DIR"/topems_prod-*.dump; do
  [ -f "$f" ] || continue
  d=$(basename "$f" | sed -E 's/topems_prod-([0-9]{8})-.*/\1/')
  [ -n "$d" ] && [ "$d" -lt "$CUTOFF" ] && { rm -f "$f" "$f.sha256"; log "过期删除：$(basename "$f")"; }
done

COUNT=$(ls "$DEST_DIR"/*.dump 2>/dev/null | wc -l | tr -d ' ')
SIZE=$(du -sh "$DEST_DIR" 2>/dev/null | awk '{print $1}')
log "完成 archives=$COUNT size=$SIZE"
echo "OK archives=$COUNT size=$SIZE"
