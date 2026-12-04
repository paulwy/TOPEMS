#!/bin/bash
# TC 共享自动挂载：开机 + 每 5 分钟检查，断线自愈
# 凭证来源：.secrets/tc.env（TC_USER/TC_PASS），不再走钥匙串
# 挂载根：优先 /Volumes（需 root 建目录），不可写则退到 ~/mnt
#   => 解析结果写入 ops/tc-mount.root，供 restic-backup / health-gate 读取
# 落盘状态：ops/tc-mount.state
set -u

HOST="192.168.110.200"
USER_NAME="xingzhai"
SHARES="TC ACASIS"
BASE="${TOPEMS_BASE:-/Users/xingzhai/TOPEMS}"
LOG="$BASE/ops/tc-mount.log"
STATE="$BASE/ops/tc-mount.state"
ROOTF="$BASE/ops/tc-mount.root"
ENVF="$BASE/.secrets/tc.env"

mkdir -p "$(dirname "$LOG")"
log() { printf "%s %s\n" "$(date "+%F %T")" "$*" >> "$LOG"; }
state() { printf "%s %s\n" "$(date "+%F %T")" "$*" > "$STATE"; }

# 选挂载根：能建目录就用 /Volumes，否则退到 ~/mnt（后者无需 sudo）
pick_root() {
  if mkdir -p /Volumes/TC 2>/dev/null; then
    printf "/Volumes"
  else
    mkdir -p "$HOME/mnt" 2>/dev/null || return 1
    printf "%s" "$HOME/mnt"
  fi
}
ROOT=$(pick_root) || { log "FATAL 无可用挂载根"; state "no-mount-root"; exit 1; }
printf "%s\n" "$ROOT" > "$ROOTF"

reachable=0
for _ in $(seq 1 10); do
  if ping -c1 -W1 "$HOST" >/dev/null 2>&1; then reachable=1; break; fi
  sleep 1
done
if [ "$reachable" -eq 0 ]; then
  log "TC $HOST 不可达，跳过本轮"
  state "unreachable"
  exit 0
fi

PW=""
PW_USER="$USER_NAME"
if [ -f "$ENVF" ]; then
  # shellcheck source=/dev/null  # 凭证文件运行时生成，非仓库内脚本
  . "$ENVF"
  PW="${TC_PASS:-}"
  PW_USER="${TC_USER:-$USER_NAME}"
  [ -n "$PW" ] && log "凭证来源：.secrets/tc.env"
fi

if [ -z "$PW" ]; then
  log "WARN 无 TC 凭证（缺 .secrets/tc.env 或 TC_PASS 为空），跳过"
  state "no-credential"
  exit 0
fi

PW_ENC=$(python3 -c "import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1],safe=''))" "$PW")

mounted=0
for S in $SHARES; do
  MP="$ROOT/$S"
  if mount | grep -q " on $MP "; then
    mounted=$((mounted+1))
    continue
  fi
  if ! mkdir -p "$MP" 2>/dev/null; then
    log "WARN 建挂载点失败 $MP"
    continue
  fi
  if mount_smbfs "//${PW_USER}:${PW_ENC}@${HOST}/${S}" "$MP" 2>>"$LOG"; then
    log "已挂载 $S -> $MP"
    mounted=$((mounted+1))
  else
    log "WARN 挂载 $S 失败 -> $MP"
  fi
done

if mount | grep -q " on $ROOT/TC "; then
  state "mounted $ROOT/TC"
else
  state "mount-failed root=$ROOT"
fi
