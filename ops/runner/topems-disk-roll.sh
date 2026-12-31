#!/bin/bash
# ============================================================
# TOPEMS 磁盘滚动清理
# 部署: /usr/local/bin/topems-disk-roll.sh
# 调用: /etc/cron.d/topems-disk-roll (每天 03:30)
# 用法: topems-disk-roll.sh [--dry-run]
#
# 核心结论: runner 工作区膨胀的主因是 .git 里 pack 文件堆积
# (每个 runner 40~60 个 pack)，而非构建产物。git gc 可压缩 85%+。
# ============================================================
set -u

DRY=0
[ "${1:-}" = "--dry-run" ] && DRY=1

if [ $DRY -eq 1 ]; then
  LOG="/tmp/topems-disk-roll-dryrun.$(id -u).log"
  : > "$LOG"
else
  LOG=/var/log/topems-disk-roll.log
  [ -f "$LOG" ] && [ "$(stat -c %s "$LOG")" -gt 5242880 ] && mv -f "$LOG" "$LOG.1"
fi

log() { echo "$(date '+%F %H:%M:%S') $*" >> "$LOG"; }

run() {
  if [ $DRY -eq 1 ]; then
    echo "  -> DRY-RUN: $*" >> "$LOG"
  else
    eval "$*" >> "$LOG" 2>&1
  fi
}

# 判断某个 runner 是否有作业在跑（Worker 进程的 cwd 落在该目录）
is_busy() {
  local n=$1 pid cwd
  for pid in $(pgrep -f "Runner.Worker" 2>/dev/null || true); do
    cwd=$(readlink "/proc/$pid/cwd" 2>/dev/null || true)
    case "$cwd" in *"/actions-runner-$n/"*) return 0 ;; esac
  done
  return 1
}

log "========== 开始 (dry-run=$DRY) =========="

# ---------- 1. 压缩 runner 仓库 .git ----------
for n in 1 2 3 4 5; do
  repo="/home/tykj/actions-runner-$n/_work-$n/TOPEMS/TOPEMS"
  [ -d "$repo/.git" ] || continue

  if is_busy "$n"; then
    log "[跳过] runner-$n: 有作业正在运行"
    continue
  fi

  size_mb=$(du -sm "$repo/.git" 2>/dev/null | cut -f1)
  size_mb=${size_mb:-0}
  packs=$(ls "$repo/.git/objects/pack"/*.pack 2>/dev/null | wc -l)

  if [ "$size_mb" -lt 500 ] && [ "$packs" -le 3 ]; then
    log "[跳过] runner-$n: .git 仅 ${size_mb}MB / ${packs} 个 pack，无需压缩"
    continue
  fi

  log "[压缩] runner-$n: .git ${size_mb}MB / ${packs} 个 pack"
  if [ $DRY -eq 1 ]; then
    log "  -> DRY-RUN: git gc --prune=now"
  else
    t0=$(date +%s)
    runuser -u tykj -- /usr/bin/git -C "$repo" gc --prune=now --quiet >> "$LOG" 2>&1
    ok=$?
    new_mb=$(du -sm "$repo/.git" 2>/dev/null | cut -f1)
    log "  -> 完成 ${size_mb}MB -> ${new_mb}MB, pack ${packs} -> $(ls "$repo/.git/objects/pack"/*.pack 2>/dev/null | wc -l), 耗时 $(( $(date +%s) - t0 ))s, 退出码 $ok"
  fi
done

# ---------- 1b. 遗留工作区（若存在且无进程占用）----------
legacy=/home/tykj/_work-1/TOPEMS/TOPEMS
if [ -d "$legacy/.git" ]; then
  if pgrep -f "Runner.Worker" >/dev/null 2>&1 && [ "$(readlink "/proc/$(pgrep -f 'Runner.Worker' | head -1)/cwd" 2>/dev/null)" = "/home/tykj/_work-1" ]; then
    log "[跳过] 遗留 _work-1: 正在被使用"
  else
    size_mb=$(du -sm "$legacy/.git" 2>/dev/null | cut -f1)
    size_mb=${size_mb:-0}
    packs=$(ls "$legacy/.git/objects/pack"/*.pack 2>/dev/null | wc -l)
    if [ "$size_mb" -ge 500 ] || [ "$packs" -gt 3 ]; then
      log "[压缩] 遗留 _work-1: .git ${size_mb}MB / ${packs} 个 pack"
      if [ $DRY -eq 1 ]; then
        log "  -> DRY-RUN: git gc --prune=now"
      else
        runuser -u tykj -- /usr/bin/git -C "$legacy" gc --prune=now --quiet >> "$LOG" 2>&1
        log "  -> 完成 ${size_mb}MB -> $(du -sm "$legacy/.git" 2>/dev/null | cut -f1)MB"
      fi
    fi
  fi
fi

# ---------- 1c. 人工工作副本 /home/tykj/work/* 的 .git ----------
# gc 只重写对象库，不动工作树和未提交改动，安全
for gitdir in /home/tykj/work/*/.git; do
  [ -d "$gitdir" ] || continue
  repo=$(dirname "$gitdir")
  size_mb=$(du -sm "$gitdir" 2>/dev/null | cut -f1)
  size_mb=${size_mb:-0}
  packs=$(ls "$gitdir/objects/pack"/*.pack 2>/dev/null | wc -l)

  if [ "$size_mb" -lt 500 ] && [ "$packs" -le 3 ]; then
    continue
  fi

  log "[压缩] work/$(basename "$repo"): .git ${size_mb}MB / ${packs} 个 pack"
  if [ $DRY -eq 1 ]; then
    log "  -> DRY-RUN: git gc --prune=now"
  else
    runuser -u tykj -- /usr/bin/git -C "$repo" gc --prune=now --quiet >> "$LOG" 2>&1
    ok=$?
    log "  -> 完成 ${size_mb}MB -> $(du -sm "$gitdir" 2>/dev/null | cut -f1)MB, 退出码 $ok"
  fi
done

# ---------- 2. 旧部署备份 pre-YYYYMMDD（只认目录，保留最新 3 个）----------
n_pre=0
while IFS= read -r d; do
  [ -z "$d" ] && continue
  n_pre=$((n_pre+1))
  [ $n_pre -le 2 ] && continue
  sz=$(du -sh "$d" 2>/dev/null | cut -f1)
  log "[备份] 清理旧部署备份: $(basename "$d") ($sz)"
  run "rm -rf '$d'"
done < <(find /opt/topems-backup -maxdepth 1 -type d -name 'pre-[0-9]*' 2>/dev/null | sort -r)

# ---------- 3. 旧数据库 dump（保留最新 7 个，baseline 永不删）----------
n_d=0
while IFS= read -r f; do
  [ -z "$f" ] && continue
  n_d=$((n_d+1))
  [ $n_d -le 5 ] && continue
  sz=$(du -sh "$f" 2>/dev/null | cut -f1)
  log "[dump] 清理旧数据库备份: $(basename "$f") ($sz)"
  run "rm -f '$f'"
done < <(find /opt/topems-backup -maxdepth 1 -type f -name 'topems-[0-9]*.dump' -print0 2>/dev/null | xargs -0 -r ls -1t 2>/dev/null)

# ---------- 4. 旧更新包目录（保留最新 2 个）----------
n_u=0
while IFS= read -r d; do
  [ -z "$d" ] && continue
  n_u=$((n_u+1))
  [ $n_u -le 1 ] && continue
  sz=$(du -sh "$d" 2>/dev/null | cut -f1)
  log "[更新包] 清理: $(basename "$d") ($sz)"
  run "rm -rf '$d'"
done < <(find /opt/topems-update -maxdepth 1 -type d -name '2026*' 2>/dev/null | sort -r)

# ---------- 4b. 升级前回滚快照 *-proupdate（保留最新 2 个）----------
n_p=0
while IFS= read -r d; do
  [ -z "$d" ] && continue
  n_p=$((n_p+1))
  [ $n_p -le 1 ] && continue
  sz=$(du -sh "$d" 2>/dev/null | cut -f1)
  log "[回滚点] 清理旧升级快照: $(basename "$d") ($sz)"
  run "rm -rf '$d'"
done < <(find /opt/topems-backup -maxdepth 1 -type d -name '*-proupdate' 2>/dev/null | sort -r)

# ---------- 6. 构建产物 target（仅空闲 lane，按容量分级）----------
# target 是 Rust 增量编译缓存，删除代价是下次全量重编，
# 所以只在 >=8GB 时清 incremental，仍 >=12GB 才整体删除。
for n in 1 2 3 4 5; do
  tgt="/home/tykj/actions-runner-$n/_work-$n/TOPEMS/TOPEMS/target"
  [ -d "$tgt" ] || continue

  if is_busy "$n"; then
    log "[跳过] runner-$n target: 有作业正在运行"
    continue
  fi

  size_mb=$(du -sm "$tgt" 2>/dev/null | cut -f1)
  size_mb=${size_mb:-0}
  [ "$size_mb" -lt 8000 ] && continue

  inc_mb=$(du -sm "$tgt/debug/incremental" 2>/dev/null | cut -f1)
  inc_mb=${inc_mb:-0}
  log "[target] runner-$n: ${size_mb}MB (incremental ${inc_mb}MB)"

  if [ $DRY -eq 1 ]; then
    log "  -> DRY-RUN: 清 incremental；若仍 >=12GB 整体删除 target"
  else
    if [ "$inc_mb" -gt 0 ]; then
      rm -rf "$tgt/debug/incremental" 2>/dev/null
      mkdir -p "$tgt/debug/incremental" 2>/dev/null || true
      after=$(du -sm "$tgt" 2>/dev/null | cut -f1)
      log "  -> 清 incremental 后 ${after:-?}MB"
    fi
    after=$(du -sm "$tgt" 2>/dev/null | cut -f1)
    if [ "${after:-0}" -ge 12000 ]; then
      rm -rf "$tgt" 2>/dev/null
      log "  -> 仍 ${after}MB，整体删除 target（下次构建全量）"
    fi
  fi
done


# ---------- 6b. 开发工作区 incremental（超 2GB 清，本地构建进行中跳过）----------
dev_busy() {
  local base="$1" p cwd
  for p in $(pgrep -f 'cargo|rustc' 2>/dev/null); do
    cwd=$(readlink /proc/$p/cwd 2>/dev/null) || continue
    case "$cwd" in "$base"*) return 0 ;; esac
  done
  return 1
}

for base in /home/tykj/work/*/; do
  [ -d "$base" ] || continue
  if dev_busy "$base"; then
    log "[跳过] ${base} incremental: 本地构建进行中"
    continue
  fi
  for inc in "${base}target/debug/incremental" "${base}target-web-smoke/debug/incremental"; do
    [ -d "$inc" ] || continue
    dev_inc_mb=$(du -sm "$inc" 2>/dev/null | cut -f1)
    dev_inc_mb=${dev_inc_mb:-0}
    [ "$dev_inc_mb" -lt 2048 ] && continue
    log "[开发区] incremental ${dev_inc_mb}MB: $inc"
    if [ $DRY -eq 1 ]; then
      log "  -> DRY-RUN: 将删除"
    else
      rm -rf "$inc" 2>/dev/null && log "  -> 已删除"
    fi
  done
done

# ---------- 7. runner _diag 日志（保留 2 天 + 最多 300 个文件）----------
# 注意: -mtime +N 表示"满 N+1 天"，所以保留 2 天要用 +1
for n in 1 2 3 4 5; do
  d="/home/tykj/actions-runner-$n/_diag"
  [ -d "$d" ] || continue

  by_age=$(find "$d" -maxdepth 1 -type f -mtime +1 2>/dev/null | wc -l)
  total=$(find "$d" -maxdepth 1 -type f 2>/dev/null | wc -l)
  over=$(( total - by_age - 300 ))
  [ "$over" -lt 0 ] && over=0

  if [ $DRY -eq 1 ]; then
    [ "$by_age" -gt 0 ] && log "[日志] runner-$n _diag: DRY-RUN 将按 2 天清理 ${by_age} 个，超 300 上限再删 ${over} 个"
    continue
  fi

  before=$(du -sm "$d" 2>/dev/null | cut -f1)
  [ "$by_age" -gt 0 ] && find "$d" -maxdepth 1 -type f -mtime +1 -delete 2>/dev/null
  # 仍超过 300 个则按时间从旧到新删
  cur=$(find "$d" -maxdepth 1 -type f 2>/dev/null | wc -l)
  if [ "$cur" -gt 300 ]; then
    find "$d" -maxdepth 1 -type f -printf '%T@ %p\n' 2>/dev/null \
      | sort -n | head -n $(( cur - 300 )) | cut -d' ' -f2- \
      | while IFS= read -r f; do rm -f "$f"; done
  fi
  after=$(du -sm "$d" 2>/dev/null | cut -f1)
  if [ "${before:-0}" -ne "${after:-0}" ]; then
    log "[日志] runner-$n _diag: ${before}MB -> ${after}MB（删 ${by_age} 个过期 + 裁到 300 个）"
  fi
done

# ---------- 7b. _diag 子目录（pages/blocks）+ /tmp 旧备份 ----------
for n in 1 2 3 4 5; do
  for sub in pages blocks; do
    d="/home/tykj/actions-runner-$n/_diag/$sub"
    [ -d "$d" ] || continue
    if [ $DRY -eq 1 ]; then
      c=$(find "$d" -type f -mtime +2 2>/dev/null | wc -l)
      [ "$c" -gt 0 ] && log "[日志] runner-$n _diag/$sub: DRY-RUN 将清理 $c 个"
    else
      b=$(du -sm "$d" 2>/dev/null | cut -f1)
      find "$d" -type f -mtime +2 -delete 2>/dev/null
      a=$(du -sm "$d" 2>/dev/null | cut -f1)
      [ "${b:-0}" -ne "${a:-0}" ] && log "[日志] runner-$n _diag/$sub: ${b}MB -> ${a}MB"
    fi
  done
done

# /tmp 里 runner 升级留下的 bin 备份、旧安装包
if [ $DRY -eq 1 ]; then
  c=$(ls -d /tmp/runner-*-bin.bak.* /tmp/actions-runner-*.tar.gz 2>/dev/null | wc -l)
  [ "$c" -gt 0 ] && log "[临时] /tmp: DRY-RUN 将清理 $c 项"
else
  freed=0
  for f in /tmp/runner-*-bin.bak.* /tmp/actions-runner-*.tar.gz; do
    [ -e "$f" ] || continue
    sz=$(du -sm "$f" 2>/dev/null | cut -f1)
    rm -rf "$f" && freed=$((freed + sz))
  done
  [ "$freed" -gt 0 ] && log "[临时] /tmp: 清理 ${freed}MB"
fi

# ---------- 5. 保护项自检 ----------
for keep in /opt/topems-backup/auto-pre /opt/topems-backup/monthly /opt/topems /var/lib/postgresql/18/main /home/tykj/.cache/sccache; do
  [ -e "$keep" ] || log "[警告] 保护项缺失: $keep"
done

log "========== 结束 根分区已用 $(df -h / | awk 'NR==2{print $3"/"$2}') =========="