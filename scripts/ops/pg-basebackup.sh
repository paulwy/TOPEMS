#!/usr/bin/env bash
# pg-basebackup.sh — 每周物理基础备份（pg_basebackup）+ pg_verifybackup 校验。
#
# 与每日/每小时逻辑 pg_dump 的区别：
#   - 物理拷贝整个数据目录，配合 WAL 归档可做 PITR（时间点恢复）；
#   - 不触碰在线数据目录，输出到独立的 BASE_DIR（默认 TC SMB 卷 ~/mnt/TC，
#     未挂载时拒绝在系统盘挂载点写假备份；可用 TOPEMS_BASEBACKUP_DIR 覆盖）；
#   - 默认只新增备份、不删除旧备份；加 --prune 才轮转（删除前打印）。
#
# 容量与轮转（v4，回应 topmap163 阻断 2 与 hbtykj 容量/告警建议）：
#   - 预检估算单份大小 PER_COPY_GB（数据量*1.2+2，且不低于 MIN_FREE_GB），
#     并按「总盘 - 保留余量 - 非备份占用」算出磁盘实际能容纳的份数，
#     有效保留数 EFFECTIVE_KEEP = min(KEEP, 容量上限)，避免“定了 8 份但第二周起永久 SKIP”。
#   - 保留安全下限 MIN_KEEP（默认 2，TOPEMS_BASEBACKUP_MIN_KEEP=1 可恢复旧的“只留最新”）：
#     --prune 备份前回收只删到 MIN_KEEP 份；若到下限仍放不下新备份，本轮放弃并告警，
#     不把恢复点压成单点。新备份校验失败也不会删掉既有的好备份。
#   - 备份校验通过后按 max(EFFECTIVE_KEEP, MIN_KEEP) 轮转。
#   - 失败/半成品目录改名 *.FAILED 并保留、绝不参与 KEEP 名额或被自动删除；
#     数量/最老年龄超阈值（FAILED_MAX/FAILED_AGE_DAYS）时升 ALERT，每次运行都报告。
#
# 锁（v4）：LOCK_DIR 内写 pid，抢锁时用 kill -0 判活；pid 已死或无 pid 的超龄锁才回收，
# 回收走原子改名（mv 到 .stale）并二次确认 pid，退出 trap 只删本进程 pid + rmdir 空目录，
# 避免旧版“-mmin 命中就 rmdir / 无条件 rm -rf”抢走或误删新持有者的锁。
#
# 连接：本地 Unix socket + peer 超管 xingzhai（/tmp），无需口令；
#       超级用户天然具备 REPLICATION 权限，可直接 pg_basebackup。
#
# 用法：
#   pg-basebackup.sh             # 执行一次基础备份并校验（不删旧份）
#   pg-basebackup.sh --prune     # 备份前按需回收 + 校验成功后按有效 KEEP 轮转
#   pg-basebackup.sh --check     # 只检查环境/磁盘/PG/可写/容量（不满足时非零退出，不删任何文件）
set -euo pipefail

export PATH="/opt/homebrew/opt/postgresql@18/bin:$PATH"

DB="${TOPEMS_DB:-topems_prod}"
PGHOST="${TOPEMS_PGHOST:-/tmp}"
PGUSER="${TOPEMS_PGUSER:-xingzhai}"
# 默认落到 TC SMB 卷（930Gi，2026-12 实测可用约 426Gi）；用 ~/mnt/TC 而非 /Volumes/TC，
# 与 qnap-mount 一致、避免 agent/launchd 对 /Volumes 的 TCC 限制。
BASE_DIR="${TOPEMS_BASEBACKUP_DIR:-/Users/xingzhai/mnt/TC/topems-basebackups}"
KEEP="${TOPEMS_BASEBACKUP_KEEP:-8}"
MIN_FREE_GB="${TOPEMS_BASEBACKUP_MIN_FREE_GB:-20}"
# 保留份数安全下限：备份前回收/备份后轮转都不会把“已验证历史”压到低于该值。
# 默认 2：容量只够 1 份时宁可本轮放弃并告警（扩容/人工清理），也不把历史压成单点。
# 若确需恢复旧的“只留最新一份”激进策略，显式 TOPEMS_BASEBACKUP_MIN_KEEP=1。
MIN_KEEP="${TOPEMS_BASEBACKUP_MIN_KEEP:-2}"
# *.FAILED 残留告警阈值：数量达到或最老目录超过天数即升 ALERT（仍不自动删除）。
FAILED_MAX="${TOPEMS_BASEBACKUP_FAILED_MAX:-5}"
FAILED_AGE_DAYS="${TOPEMS_BASEBACKUP_FAILED_AGE_DAYS:-7}"
LOG_FILE="$BASE_DIR/basebackup.log"
LOCK_DIR="$BASE_DIR/.run.lock"
PID_FILE="$LOCK_DIR/pid"

PRUNE=0
CHECK=0
for arg in "$@"; do
  case "$arg" in
    --prune) PRUNE=1 ;;
    --check) CHECK=1 ;;
  esac
done

# 限时执行：SMB 硬挂载僵死时 stat 可能在内核态阻塞，用仓内统一口径（perl alarm+exec）。
timed_run() {
  local t="$1"; shift
  perl -e 'my $t=shift; alarm $t; exec @ARGV' "$t" "$@"
}
is_timeout_rc() { [[ "$1" =~ ^[0-9]+$ ]] && (( $1 == 142 || $1 >= 128 )); }

# 已知网络挂载根（/Volumes、~/mnt）下的目标必须确实是独立挂载卷：
# 若 TC/QNAP 未挂载，~/mnt/TC 只是系统盘上的普通目录，此时拒绝备份，避免把“备份”
# 静默写进系统盘挂载点、还误以为已异机。本地路径（/tmp、~/topems 等）不校验；
# 显式 TOPEMS_BASEBACKUP_ALLOW_LOCAL=1 可在本地演练时关闭。
ensure_target_mounted() {
  case "$BASE_DIR" in
    /Volumes/*|"$HOME"/mnt/*) ;;
    *) return 0 ;;
  esac
  if [[ "${TOPEMS_BASEBACKUP_ALLOW_LOCAL:-0}" == "1" ]]; then
    return 0
  fi

  local probe="$BASE_DIR" out="" rc=0 root_dev
  # 逐级向上找最近存在的祖先（不使用可能在死挂载上阻塞的 [[ -e ]]）。
  while [[ "$probe" != "/" ]]; do
    if out="$(timed_run 6 /usr/bin/stat -f '%d' "$probe" 2>/dev/null)"; then
      rc=0
    else
      rc=$?
    fi
    if is_timeout_rc "$rc"; then
      echo "FAIL: 备份目标挂载点探测超时（SMB 可能僵死）: $probe" >&2
      return 1
    fi
    if [[ -n "$out" ]]; then
      break
    fi
    probe="$(dirname "$probe")"
  done

  root_dev="$(/usr/bin/stat -f '%d' / 2>/dev/null || true)"
  if [[ -z "$out" || -z "$root_dev" || "$out" == "$root_dev" ]]; then
    echo "FAIL: 备份目标 ${BASE_DIR} 未落在独立挂载卷（${probe} 疑似未挂载）；拒绝写入系统盘挂载点。" >&2
    echo "      请先挂载 TC（scripts/ops/tc-mount.sh），或本地演练时显式 TOPEMS_BASEBACKUP_ALLOW_LOCAL=1。" >&2
    return 1
  fi
  return 0
}

# 挂载守卫必须在 mkdir 之前：未挂载时不要在系统盘创建假的挂载点子目录。
if ! ensure_target_mounted; then
  exit 1
fi

mkdir -p "$BASE_DIR"
log() { printf '%s %s\n' "$(date '+%Y-%m-%dT%H:%M:%S%z')" "$*" >>"$LOG_FILE"; }
err() { log "$*"; echo "FAIL: $*" >&2; }

# 数值环境变量兜底，避免非法值让算术展开静默失败。
[[ "$KEEP" =~ ^[0-9]+$ ]] || KEEP=8
[[ "$MIN_FREE_GB" =~ ^[0-9]+$ ]] || MIN_FREE_GB=20
[[ "$MIN_KEEP" =~ ^[0-9]+$ ]] || MIN_KEEP=2
(( MIN_KEEP >= 1 )) || MIN_KEEP=1
[[ "$FAILED_MAX" =~ ^[0-9]+$ ]] || FAILED_MAX=5
[[ "$FAILED_AGE_DAYS" =~ ^[0-9]+$ ]] || FAILED_AGE_DAYS=7

# 预检填充的容量变量。
FREE_GB=0
TOTAL_GB=0
PER_COPY_GB=0
EFFECTIVE_KEEP=0

df_available_kb() { df -Pk "$BASE_DIR" | awk 'NR==2{print $4}'; }
df_total_kb() { df -Pk "$BASE_DIR" | awk 'NR==2{print $2}'; }

# 列出全部“已验证”备份目录（最老在前），用 NUL 分隔兼容空格/特殊字符。
# 结果写入全局数组 VERIFIED（macOS 自带 bash 3.2，无 mapfile）。
list_verified() {
  VERIFIED=()
  while IFS= read -r -d '' d; do
    VERIFIED+=("$d")
  done < <(
    find "$BASE_DIR" -maxdepth 1 -type d \
      -name "${DB}-base-*" ! -name "*.FAILED" \
      -exec test -f '{}/.verified' \; -print0 2>/dev/null \
      | sort -z
  )
}

# 统计失败/半成品目录数量与最老年龄（天）。失败目录永不自动删除，只做告警。
FAILED_COUNT=0
FAILED_OLDEST_DAYS=""
failed_stats() {
  FAILED_COUNT=0
  FAILED_OLDEST_DAYS=""
  local oldest="" mt now
  while IFS= read -r -d '' d; do
    FAILED_COUNT=$((FAILED_COUNT + 1))
    if [[ -z "$oldest" ]]; then oldest="$d"; fi
  done < <(
    find "$BASE_DIR" -maxdepth 1 -type d -name "${DB}-base-*.FAILED" -print0 2>/dev/null \
      | sort -z
  )
  if [[ -n "$oldest" ]]; then
    mt="$(stat -f '%m' "$oldest" 2>/dev/null || echo 0)"
    now="$(date +%s)"
    if [[ "$mt" =~ ^[0-9]+$ ]] && (( mt > 0 )); then
      FAILED_OLDEST_DAYS=$(( (now - mt) / 86400 ))
    fi
  fi
}

# 失败目录告警：超数量/超龄升 ALERT；同时写日志和 stdout（launchd 捕获）。
report_failed() {
  (( FAILED_COUNT > 0 )) || return 0
  local level="WARN"
  if (( FAILED_COUNT >= FAILED_MAX )) \
     || { [[ -n "$FAILED_OLDEST_DAYS" ]] && (( FAILED_OLDEST_DAYS >= FAILED_AGE_DAYS )); }; then
    level="ALERT"
  fi
  local msg="$level: ${FAILED_COUNT} 个 *.FAILED 目录保留待人工处理（最老约 ${FAILED_OLDEST_DAYS:-unknown} 天；阈值 count=${FAILED_MAX}/age=${FAILED_AGE_DAYS}d），不参与 KEEP 轮转、不会自动删除"
  log "$msg"
  echo "$msg"
}

# 预检：返回 0=可备份（或 --prune 可在备份前回收）；非 0=本轮应跳过（原因已写日志/stderr）。
preflight() {
  local free_kb total_kb size_bytes size_gb base_used_kb other_used_gb capacity_gb max_copies

  # 1) 磁盘可用/总量（df -Pk 单行、1K 块；数值校验）。
  free_kb="$(df_available_kb)"
  total_kb="$(df_total_kb)"
  if ! [[ "$free_kb" =~ ^[0-9]+$ ]] || ! [[ "$total_kb" =~ ^[0-9]+$ ]]; then
    err "无法判定磁盘空间（df 输出异常: free=${free_kb:-empty} total=${total_kb:-empty}）"
    return 1
  fi
  FREE_GB=$((free_kb / 1024 / 1024))
  TOTAL_GB=$((total_kb / 1024 / 1024))

  # 2) PG 可达 + 估算集群总大小（pg_database_size 求和）。
  if ! pg_isready -h "$PGHOST" -U "$PGUSER" -q; then
    err "PostgreSQL 不可达（host=${PGHOST} user=${PGUSER}），无法备份"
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
  PER_COPY_GB=$((size_gb * 12 / 10 + 2))
  if (( PER_COPY_GB < MIN_FREE_GB )); then
    PER_COPY_GB="$MIN_FREE_GB"
  fi

  # 3) 容量账：非备份占用 = 总盘 - 可用 - 现有备份目录占用（du 失败按 0，保守不高估）。
  base_used_kb="$(du -sk "$BASE_DIR" 2>/dev/null | awk '{print $1}')"
  [[ "$base_used_kb" =~ ^[0-9]+$ ]] || base_used_kb=0
  other_used_gb=$(( TOTAL_GB - FREE_GB - base_used_kb / 1024 / 1024 ))
  if (( other_used_gb < 0 )); then other_used_gb=0; fi
  # 保留 MIN_FREE_GB 余量后，能容纳多少份单份大小的备份。
  capacity_gb=$(( TOTAL_GB - MIN_FREE_GB - other_used_gb ))
  if (( capacity_gb < 0 )); then capacity_gb=0; fi
  max_copies=$(( capacity_gb / PER_COPY_GB ))
  if (( max_copies < 1 )); then max_copies=1; fi
  if (( KEEP < max_copies )); then EFFECTIVE_KEEP="$KEEP"; else EFFECTIVE_KEEP="$max_copies"; fi

  # 4) 目标目录可写。
  if ! touch "$BASE_DIR/.write-test" 2>/dev/null; then
    err "BASE_DIR 不可写: $BASE_DIR"
    return 1
  fi
  rm -f "$BASE_DIR/.write-test"

  # 5) 空间是否够新备份。不够时，仅 --prune 且存在“超过安全下限 MIN_KEEP”的已验证旧份，
  #    才允许进入“备份前回收”；否则直接失败，绝不把历史压到 MIN_KEEP 份以下。
  if (( FREE_GB < PER_COPY_GB )); then
    if (( PRUNE == 1 )); then
      list_verified
      if (( ${#VERIFIED[@]} > MIN_KEEP )); then
        log "preflight: free=${FREE_GB}G < 单份需求 ${PER_COPY_GB}G；--prune 将在备份前回收最老旧份（至少保留 ${MIN_KEEP} 份）"
        echo "preflight ok(需回收): free=${FREE_GB}G need=${PER_COPY_GB}G data≈${size_gb}G effective_keep=$EFFECTIVE_KEEP min_keep=$MIN_KEEP"
        return 0
      fi
    fi
    err "可用 ${FREE_GB}G < 估算需求 ${PER_COPY_GB}G（数据约 ${size_gb}G，硬下限 ${MIN_FREE_GB}G）；未启用 --prune，或可回收旧份已达安全下限 MIN_KEEP=${MIN_KEEP}（为避免把恢复点压成单点，本轮不删旧份、不备份；请扩容或人工清理）"
    return 1
  fi

  echo "preflight ok: free=${FREE_GB}G total=${TOTAL_GB}G need=${PER_COPY_GB}G data≈${size_gb}G keep_target=$KEEP effective_keep=$EFFECTIVE_KEEP db=$DB"
  return 0
}

if (( CHECK == 1 )); then
  failed_stats
  if preflight; then
    echo "OK dir=$BASE_DIR keep_target=$KEEP effective_keep=$EFFECTIVE_KEEP min_keep=$MIN_KEEP per_copy≈${PER_COPY_GB}G db=$DB failed_dirs=$FAILED_COUNT oldest_failed_days=${FAILED_OLDEST_DAYS:-na}"
    report_failed
    exit 0
  fi
  echo "CHECK FAILED（详见 ${LOG_FILE}）" >&2
  report_failed
  exit 1
fi

if ! preflight; then
  log "FAILED: 预检未通过，本轮不执行备份"
  exit 1
fi

# 抢锁：pid 存活则视为另一轮在跑；pid 已死或无 pid 的超龄锁才回收。
acquire_lock() {
  if mkdir "$LOCK_DIR" 2>/dev/null; then
    echo "$$" >"$PID_FILE"
    return 0
  fi

  local oldpid=""
  if [[ -f "$PID_FILE" ]]; then
    oldpid="$(cat "$PID_FILE" 2>/dev/null || true)"
  fi

  if [[ "$oldpid" =~ ^[0-9]+$ ]] && kill -0 "$oldpid" 2>/dev/null; then
    log "SKIP: 另一轮基础备份仍在运行（pid=${oldpid}，${LOCK_DIR}）"
    return 1
  fi

  if [[ -n "$oldpid" ]]; then
    log "回收陈旧锁（pid=$oldpid 已不存在）"
  elif [[ -n "$(find "$LOCK_DIR" -maxdepth 0 -mmin +360 2>/dev/null)" ]]; then
    log "回收陈旧锁（无 pid 且超过 360 分钟）"
  else
    log "SKIP: 锁存在且无法确认属主（pid=${oldpid:-none}），不抢占"
    return 1
  fi

  # 原子改名移走旧锁，避免“判活后、rm -rf 前”竞争窗口删掉新持有者的锁。
  local stale
  stale="${LOCK_DIR}.stale.$(date +%s).$$"
  if ! mv "$LOCK_DIR" "$stale" 2>/dev/null; then
    log "SKIP: 无法原子移走陈旧锁（可能已被接管），不抢占"
    return 1
  fi
  local sp=""
  if [[ -f "$stale/pid" ]]; then
    sp="$(cat "$stale/pid" 2>/dev/null || true)"
  fi
  if [[ "$sp" =~ ^[0-9]+$ ]] && kill -0 "$sp" 2>/dev/null; then
    log "SKIP: 移走的锁在回收瞬间被 pid=$sp 接管，恢复原锁并放弃本轮"
    mv "$stale" "$LOCK_DIR" 2>/dev/null || true
    return 1
  fi
  rm -rf "$stale" 2>/dev/null || true

  mkdir "$LOCK_DIR"
  echo "$$" >"$PID_FILE"
  return 0
}

if ! acquire_lock; then
  exit 0
fi
cleanup() {
  # 只删属于本进程的 pid 文件，且仅 rmdir 空目录；绝不 rm -rf 整个锁目录，
  # 防止陈旧回收竞争中误删新持有者的锁。
  if [[ -f "$PID_FILE" ]] && [[ "$(cat "$PID_FILE" 2>/dev/null || true)" == "$$" ]]; then
    rm -f "$PID_FILE" 2>/dev/null || true
  fi
  rmdir "$LOCK_DIR" 2>/dev/null || true
}
trap cleanup EXIT

# 备份前回收：仅 --prune，且只删最老的已验证份，直到空间够或已到安全下限 MIN_KEEP。
# 到达下限仍不够时放弃本轮（保留现有恢复点），绝不把历史压到 MIN_KEEP 份以下。
reclaim_before_backup() {
  (( PRUNE == 1 )) || return 0
  list_verified
  local n="${#VERIFIED[@]}"
  while (( FREE_GB < PER_COPY_GB )) && (( n > MIN_KEEP )); do
    local oldest="${VERIFIED[0]}"
    log "PRUNE(before) $(basename "$oldest") 以腾出备份空间（保留下限 ${MIN_KEEP} 份）"
    rm -rf "$oldest"
    local fk
    fk="$(df_available_kb)"
    if [[ "$fk" =~ ^[0-9]+$ ]]; then FREE_GB=$((fk / 1024 / 1024)); fi
    list_verified
    n="${#VERIFIED[@]}"
  done
  if (( FREE_GB < PER_COPY_GB )); then
    err "回收至安全下限 ${MIN_KEEP} 份后仍不足（free=${FREE_GB}G need=${PER_COPY_GB}G，现有 ${n} 份）；本轮不备份、不删旧份，请扩容或人工清理"
    return 1
  fi
  return 0
}

if ! reclaim_before_backup; then
  exit 1
fi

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

# 仅在显式 --prune 时清理：按有效 KEEP（容量上限与目标 KEEP 取小）保留最新已验证份，
# 但不低于安全下限 MIN_KEEP（容量估算偏紧时也不把历史压成单点）。
# 用 NUL 分隔 + 数组，兼容 macOS 自带 bash 3.2（无 mapfile）。
if (( PRUNE == 1 )); then
  list_verified
  n="${#VERIFIED[@]}"
  prune_keep="$EFFECTIVE_KEEP"
  if (( prune_keep < MIN_KEEP )); then prune_keep="$MIN_KEEP"; fi
  if (( n > prune_keep )); then
    for ((i = 0; i < n - prune_keep; i++)); do
      log "PRUNE(after) $(basename "${VERIFIED[i]}")"
      rm -rf "${VERIFIED[i]}"
    done
  fi
fi

# 失败/半成品目录永不自动删除，只告警（无论是否 --prune），避免占 KEEP 名额或被误清。
failed_stats
report_failed

exit 0
