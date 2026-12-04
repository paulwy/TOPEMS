#!/bin/bash
# TC 共享自动挂载：开机 + 每 5 分钟检查，断线自愈
# 凭证来源（按序）：.secrets/tc.env（TC_USER/TC_PASS）→ 登录钥匙串
# 落盘状态：ops/tc-mount.state（供 health-gate 判定，避免"静默跳过"）
set -u

HOST="192.168.110.200"
USER_NAME="xingzhai"
SHARES="TC ACASIS"
LOG="/Users/xingzhai/TOPEMS/ops/tc-mount.log"
STATE="/Users/xingzhai/TOPEMS/ops/tc-mount.state"
ENVF="/Users/xingzhai/TOPEMS/.secrets/tc.env"

mkdir -p "$(dirname "$LOG")"
log() { printf '%s %s\n' "$(date '+%F %T')" "$*" >> "$LOG"; }
state() { printf '%s %s\n' "$(date '+%F %T')" "$*" > "$STATE"; }

# 等网络就绪（最多 10s）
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

# 取密码：先环境文件，再钥匙串（acct 可能是 xingzhai 或中文"星斋"）
PW=""
PW_USER="$USER_NAME"
if [ -f "$ENVF" ]; then
  # shellcheck disable=SC1090
  . "$ENVF"
  PW="${TC_PASS:-}"
  PW_USER="${TC_USER:-$USER_NAME}"
  [ -n "$PW" ] && log "凭证来源：.secrets/tc.env"
fi

if [ -z "$PW" ]; then
  # 注意：不再用 `security find-internet-password -w` 读钥匙串。
  # 该条目的 ACL 只授权 Finder/AirPort Utility，security 调用会弹授权框并阻塞，
  # 由 launchd 每 5 分钟触发时等于反复弹窗。改为一律走 .secrets/tc.env。
  log "WARN 无 TC 凭证（缺 .secrets/tc.env 或 TC_PASS 为空），跳过"
  state "no-credential"
  exit 0
fi

# URL 编码，防止密码含 @ / : 等字符
PW_ENC=$(python3 -c 'import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1],safe=""))' "$PW")

mounted=0
for S in $SHARES; do
  MP="/Volumes/$S"
  if mount | grep -q " on $MP "; then
    mounted=$((mounted+1))
    continue
  fi
  mkdir -p "$MP" 2>/dev/null
  if mount_smbfs "//${PW_USER}:${PW_ENC}@${HOST}/${S}" "$MP" 2>>"$LOG"; then
    log "已挂载 $S -> $MP"
    mounted=$((mounted+1))
  else
    log "WARN 挂载 $S 失败"
  fi
done

if mount | grep -q " on /Volumes/TC "; then
  state "mounted"
else
  state "mount-failed"
fi
