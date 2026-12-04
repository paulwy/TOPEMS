#!/bin/bash
# =====================================================================
# disk-guard.sh — xingzhai 磁盘守护（launchd: com.topems.disk-guard，每小时）
# 原则：只在低水位才行动；只清可再生缓存；发布链路相关目录一律不碰。
# 用法: disk-guard.sh [--dry-run] [--force]
# =====================================================================
set -uo pipefail

REPO="/Users/xingzhai/topems"
RELEASES="$REPO/releases"
TARGET="$REPO/target"
CARGO_CACHE="/Users/xingzhai/.cargo/registry/cache"
LOG_DIR="/Users/xingzhai/TOPEMS/ops"

# 水位门限（GB）：高于此值不动手
FREE_GATE=20
# target/debug 单独门限（GB）：超过且无构建进程时才清
DEBUG_GATE=25
# 保留的发布包个数
KEEP_PKGS=2

DRY=0
FORCE=0
for a in "$@"; do
  case "$a" in
    --dry-run) DRY=1 ;;
    --force)   FORCE=1 ;;
    *) echo "未知参数: $a" >&2; exit 2 ;;
  esac
done

mkdir -p "$LOG_DIR"
ts() { date '+%Y-%m-%d %H:%M:%S'; }
log() { echo "[$(ts)] $*"; }
run() { if [ "$DRY" = 1 ]; then log "[dry] $*"; else "$@" ; fi; }

# ---- 4b. bin 历史二进制：只留最近 5 份（每份约 280M，曾堆到 77 份 / 19G）
# 常驻卫生，与磁盘水位无关，故放在水位判断之前。
BAKDIR="$REPO/bin"
if [ -d "$BAKDIR" ]; then
  bak_list=$(ls -t "$BAKDIR"/topems-server.bak-* 2>/dev/null | tail -n +6)
  if [ -n "$bak_list" ]; then
    n=$(printf '%s\n' "$bak_list" | grep -c .)
    printf '%s\n' "$bak_list" | while IFS= read -r f; do run rm -f "$f"; done
    log "清理旧 bin 备份 ${n} 份（保留最近 5）"
  fi
fi

free_gb=$(df -g /Users/xingzhai | awk 'NR==2 {print $4}')
log "可用 ${free_gb}G（门限 ${FREE_GATE}G）"

if [ "$FORCE" = 0 ] && [ "$free_gb" -ge "$FREE_GATE" ]; then
  log "水位充足，跳过"
  exit 0
fi

# ---- 1. cargo 下载缓存（可重下，最安全）----
if [ -d "$CARGO_CACHE" ]; then
  before=$(du -sg "$CARGO_CACHE" 2>/dev/null | awk '{print $1}')
  run find "$CARGO_CACHE" -type f -atime +30 -delete 2>/dev/null
  after=$(du -sg "$CARGO_CACHE" 2>/dev/null | awk '{print $1}')
  log "cargo cache: ${before:-?}G → ${after:-?}G"
fi

# ---- 2. 旧发布包（保留最新 KEEP_PKGS 个）----
if [ -d "$RELEASES" ]; then
  keep=$(ls -t "$RELEASES"/topems-server-*.tar.gz 2>/dev/null | head -n "$KEEP_PKGS")
  for f in "$RELEASES"/topems-server-*.tar.gz; do
    [ -f "$f" ] || continue
    echo "$keep" | grep -qxF "$f" && continue
    run rm -f "$f"
    log "删旧包: $(basename "$f")"
  done
  # 解包残留目录（与包同名）
  for d in "$RELEASES"/topems-server-*-[0-9]*; do
    [ -d "$d" ] || continue
    run rm -rf "$d"
    log "删解包目录: $(basename "$d")"
  done
fi

# ---- 3. /tmp 中 7 天以上的自有产物 ----
run find /tmp -maxdepth 1 -user xingzhai -mtime +7 -name 'build-*.log' -delete 2>/dev/null

# ---- 4. target/debug（最后手段：超门限且无构建进程）----
if [ -d "$TARGET/debug" ]; then
  dbg_gb=$(du -sg "$TARGET/debug" 2>/dev/null | awk '{print $1}')
  if [ "${dbg_gb:-0}" -ge "$DEBUG_GATE" ]; then
    if pgrep -f 'cargo (build|check|clippy|test)' >/dev/null 2>&1; then
      log "target/debug ${dbg_gb}G 超限，但有构建在跑，跳过"
    else
      run rm -rf "$TARGET/debug"
      log "清 target/debug（${dbg_gb}G）"
    fi
  else
    log "target/debug ${dbg_gb:-0}G 未超 ${DEBUG_GATE}G，保留"
  fi
fi

# 保护声明（永不进入清理范围）：target/release / bin/topems-server / backups / topems-build
log "保护: target/release、$REPO/bin/topems-server、/Users/xingzhai/TOPEMS/backups、构建树 topems-build"

free_after=$(df -g /Users/xingzhai | awk 'NR==2 {print $4}')
log "结束，可用 ${free_after}G（回收 $((free_after - free_gb))G）"
