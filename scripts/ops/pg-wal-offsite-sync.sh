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
# 本地 WAL 积压告警阈值（仅 WARN，不改变同步成败；异机长期不可用、段数/体积超阈值时提示人工处理磁盘）。
WAL_BACKLOG_MAX_GB="${TOPEMS_WAL_BACKLOG_MAX_GB:-50}"
WAL_BACKLOG_MAX_FILES="${TOPEMS_WAL_BACKLOG_MAX_FILES:-5000}"
LOG_FILE="$ARCHIVE_DIR/offsite-sync.log"
# offsite.state：最近一次“同步/预检失败”的运维状态（成功同步才写 OK）。
# offsite.check.state：仅 --check 环境探测结果，独立文件，避免一次只读预检把
# 此前 rsync 失败/僵死的 FAILED 状态洗成 OK（评审建议 #3）。
STATE_FILE="$ARCHIVE_DIR/offsite.state"
CHECK_STATE_FILE="$ARCHIVE_DIR/offsite.check.state"
LOCK_DIR="$ARCHIVE_DIR/.sync.lock"
PID_FILE="$LOCK_DIR/pid"

mkdir -p "$ARCHIVE_DIR"
log() { printf '%s %s\n' "$(date '+%Y-%m-%dT%H:%M:%S%z')" "$*" >>"$LOG_FILE"; }

write_state() {
  local status="$1" detail="$2" target="${3:-$STATE_FILE}"
  {
    printf 'status=%s\n' "$status"
    printf 'updated=%s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ')"
    printf 'detail=%s\n' "$detail"
  } >"$target" 2>/dev/null || true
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

# 限时执行：SMB 硬挂载在网络中断时，stat/df/mkdir 可能在内核态长时间阻塞，
# 用仓库统一口径（perl alarm + exec）给每个探测加超时；被 SIGALRM 杀死时退出码 142。
timed_run() {
  local t="$1"; shift
  perl -e 'my $t=shift; alarm $t; exec @ARGV' "$t" "$@"
}
is_timeout_rc() { [[ "$1" =~ ^[0-9]+$ ]] && (( $1 == 142 || $1 >= 128 )); }

# 关键预检：证明 OFFSITE_DIR 确实位于“独立挂载卷”，而不是 SMB 未挂载时在本机盘 mkdir 出来的假目录。
# 做法：从 OFFSITE_DIR 逐级向上找最近存在的祖先（未挂载时就是本机的 /Users/xingzhai/mnt/qnap），
# 比较其设备号(st_dev)与本地归档目录；相同即说明目标落在生产系统盘上，必须拒绝同步。
# 区分两类失败（评审建议）：
#   offsite-stalled      —— 挂载点无响应/探测超时（SMB 僵死），需先恢复挂载，与“未挂载”分开告警；
#   offsite-not-mounted  —— 目标确实落在本机盘（挂载缺失或路径错误）。
probe="$OFFSITE_DIR"
off_dev=""
off_source="unknown"
probe_found=""
probe_guard=0
while [[ "$probe" != "/" ]] && (( probe_guard < 12 )); do
  probe_guard=$((probe_guard + 1))
  if dev_out="$(timed_run 6 /usr/bin/stat -f '%d' "$probe" 2>/dev/null)"; then
    dev_rc=0
  else
    dev_rc=$?
  fi
  if is_timeout_rc "$dev_rc"; then
    log "FAILED: 异机挂载点探测超时（SMB 可能僵死）: $probe"
    write_state FAILED "offsite-stalled:${probe}"
    exit 1
  fi
  if [[ -n "$dev_out" ]]; then
    off_dev="$dev_out"
    probe_found="$probe"
    if df_out="$(timed_run 6 /bin/df -Pk "$probe" 2>/dev/null)"; then
      df_rc=0
    else
      df_rc=$?
    fi
    if is_timeout_rc "$df_rc"; then
      log "FAILED: 异机挂载点 df 超时（SMB 可能僵死）: $probe"
      write_state FAILED "offsite-stalled:${probe}"
      exit 1
    fi
    off_source="$(printf '%s\n' "$df_out" | awk 'NR==2{print $1}')"
    off_source="${off_source:-unknown}"
    break
  fi
  probe="$(dirname "$probe")"
done

if local_out="$(timed_run 6 /usr/bin/stat -f '%d' "$ARCHIVE_DIR" 2>/dev/null)"; then
  local_dev="$local_out"
else
  local_dev=""
fi
if [[ -z "$local_dev" || -z "$off_dev" || "$local_dev" == "$off_dev" ]]; then
  log "FAILED: 异机目录未落在独立挂载卷（疑似未挂载）: $OFFSITE_DIR probe=${probe_found:-none} source=$off_source"
  write_state FAILED "offsite-not-mounted:${probe_found:-none}:${off_source}"
  exit 1
fi

# 已确认是独立卷，再建子目录并做可写探测（同样限时，防僵死挂载阻塞 launchd）。
if write_out="$(timed_run 10 /bin/bash -c 'mkdir -p "$1" && touch "$1/.write-test"' _ "$OFFSITE_DIR" 2>&1)"; then
  write_rc=0
else
  write_rc=$?
fi
if (( write_rc != 0 )); then
  if is_timeout_rc "$write_rc"; then
    log "FAILED: 异机目录创建/写探测超时（SMB 可能僵死）: $OFFSITE_DIR"
    write_state FAILED "offsite-stalled:write:${OFFSITE_DIR}"
  else
    log "FAILED: 异机目录不可写: $OFFSITE_DIR ($write_out)"
    write_state FAILED "offsite-not-writable"
  fi
  exit 1
fi
rm -f "$OFFSITE_DIR/.write-test"

# 本地 WAL 积压统计：WAL 段/备份标签/时间线历史均以十六进制开头，日志/状态/锁不计入。
wal_files=0
wal_gb=0
wal_count_out="$(find "$ARCHIVE_DIR" -maxdepth 1 -type f -name '[0-9A-Fa-f]*' 2>/dev/null | wc -l | tr -d ' ' || true)"
[[ "$wal_count_out" =~ ^[0-9]+$ ]] && wal_files="$wal_count_out"
wal_kb="$(du -sk "$ARCHIVE_DIR" 2>/dev/null | awk '{print $1}' || true)"
[[ "$wal_kb" =~ ^[0-9]+$ ]] && wal_gb=$((wal_kb / 1024 / 1024))
backlog_flag="ok"
if (( wal_gb >= WAL_BACKLOG_MAX_GB )) || (( wal_files >= WAL_BACKLOG_MAX_FILES )); then
  backlog_flag="WARN"
  log "WARN: 本地 WAL 积压 ${wal_gb}G/${wal_files} 段（阈值 ${WAL_BACKLOG_MAX_GB}G/${WAL_BACKLOG_MAX_FILES}）；若异机长期不可用需人工处理磁盘"
fi

if [[ "${1:-}" == "--check" ]]; then
  # 只读环境探测：只写独立的 offsite.check.state，绝不覆写运维态 offsite.state
  # （否则上一轮 rsync 失败/挂载僵死留下的 FAILED 会被一次成功的 --check 洗成 OK）。
  last_op="none"
  if [[ -f "$STATE_FILE" ]]; then
    last_op="$(tr '\n' ' ' <"$STATE_FILE" | sed 's/[[:space:]]*$//')"
  fi
  echo "OK archive=$ARCHIVE_DIR offsite=$OFFSITE_DIR source=$off_source local_keep=${LOCAL_KEEP_DAYS}d free=${free_gb}G wal_files=$wal_files wal_size=${wal_gb}G backlog=$backlog_flag"
  echo "last_sync_state: ${last_op}"
  write_state OK "check-ok" "$CHECK_STATE_FILE"
  exit 0
fi

# 单实例锁：锁内写 pid，用 kill -0 判活；只有 pid 已死、或无 pid 的超龄旧锁才回收，
# 避免旧实现“-mmin +120 命中就 rmdir”抢走仍在运行的同步。
acquire_lock() {
  if mkdir "$LOCK_DIR" 2>/dev/null; then
    echo $$ >"$PID_FILE"
    return 0
  fi

  local oldpid=""
  if [[ -f "$PID_FILE" ]]; then
    oldpid="$(cat "$PID_FILE" 2>/dev/null || true)"
  fi
  if [[ "$oldpid" =~ ^[0-9]+$ ]] && kill -0 "$oldpid" 2>/dev/null; then
    log "SKIP: 另一轮同步仍在运行（pid=${oldpid}，${LOCK_DIR}）"
    return 1
  fi

  if [[ -n "$oldpid" ]]; then
    log "回收陈旧同步锁（pid=$oldpid 已不存在）"
  elif [[ -n "$(find "$LOCK_DIR" -maxdepth 0 -mmin +120 2>/dev/null)" ]]; then
    log "回收陈旧同步锁（无 pid 且超过 120 分钟）"
  else
    log "SKIP: 锁存在且无法确认属主（pid=${oldpid:-none}），不抢占"
    return 1
  fi

  # 原子改名移走旧锁，避免“判活后、rm -rf 前”的竞争窗口里删掉新持有者的锁目录。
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
  echo $$ >"$PID_FILE"
  return 0
}

if ! acquire_lock; then
  exit 0
fi
cleanup() {
  # 只删除属于本进程的 pid 文件，且仅 rmdir 空目录；绝不 rm -rf 整个锁目录，
  # 防止陈旧回收竞争中误删新持有者的锁。
  if [[ -f "$PID_FILE" ]] && [[ "$(cat "$PID_FILE" 2>/dev/null || true)" == "$$" ]]; then
    rm -f "$PID_FILE" 2>/dev/null || true
  fi
  rmdir "$LOCK_DIR" 2>/dev/null || true
}
trap cleanup EXIT

before="$(find "$ARCHIVE_DIR" -maxdepth 1 -type f 2>/dev/null | wc -l | tr -d ' ')"
log "START rsync $ARCHIVE_DIR -> $OFFSITE_DIR (files=$before)"

# -a 保留属性；--partial 断点续传；--timeout 避免 SMB 挂死；不带 --delete。
# 只同步 WAL 产物：本地日志/运维态/检查态/锁目录/未完成临时段不属于异机副本，排除掉，
# 避免把 offsite.state 等本地文件复制到 QNAP、或把 .sync.lock 当成 WAL。
# 注意：不能写 `if ! rsync ...; then rc=$?`——`!` 会把退出码取反，then 内 $? 恒为 0。
# 用正分支在 else 里捕获 rsync 真实退出码（set -e 下 if 条件中的失败不会退出）。
rsync_rc=0
if rsync -a --partial --timeout=180 \
  --exclude='/offsite-sync.log' \
  --exclude='/offsite.state' \
  --exclude='/offsite.check.state' \
  --exclude='/.sync.lock/' \
  --exclude='/*.tmp.*' \
  "$ARCHIVE_DIR/" "$OFFSITE_DIR/"; then
  :
else
  rsync_rc=$?
  log "FAILED: rsync 退出码 ${rsync_rc}（本地 WAL 保留，下轮重试）"
  write_state FAILED "rsync-failed:rc=${rsync_rc}"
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
