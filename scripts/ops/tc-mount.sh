#!/bin/bash
# TC 共享自动挂载：开机 + 每 5 分钟检查，断线自愈
# 凭证只从登录钥匙串读取，不落盘
set -u

HOST="192.168.110.200"
USER_NAME="xingzhai"
SHARES="TC ACASIS"
LOG="/Users/xingzhai/TOPEMS/ops/tc-mount.log"

mkdir -p "$(dirname "$LOG")"
log() { printf '%s %s\n' "$(date '+%F %T')" "$*" >> "$LOG"; }

# 等网络就绪（最多 10s）
reachable=0
for _ in $(seq 1 10); do
  if ping -c1 -W1 "$HOST" >/dev/null 2>&1; then reachable=1; break; fi
  sleep 1
done
if [ "$reachable" -eq 0 ]; then
  log "TC $HOST 不可达，跳过本轮"
  exit 0
fi

# 从钥匙串取密码（兼容不同 srvr 写法）
get_pw() {
  for srv in "$HOST" "Apple.local" "Apple"; do
    pw=$(security find-internet-password -s "$srv" -a "$USER_NAME" -w 2>/dev/null) || continue
    [ -n "$pw" ] && { printf '%s' "$pw"; return 0; }
  done
  return 1
}

PW=$(get_pw) || PW=""
if [ -z "$PW" ]; then
  log "钥匙串中无 TC 凭证（srvr=$HOST, acct=$USER_NAME），跳过"
  exit 0
fi
# URL 编码，防止密码含 @ / : 等字符
PW_ENC=$(python3 -c 'import sys,urllib.parse;print(urllib.parse.quote(sys.argv[1],safe=""))' "$PW")

for S in $SHARES; do
  MP="/Volumes/$S"
  if mount | grep -q " on $MP "; then
    continue
  fi
  mkdir -p "$MP" 2>/dev/null
  if mount_smbfs "//${USER_NAME}:${PW_ENC}@${HOST}/${S}" "$MP" 2>>"$LOG"; then
    log "已挂载 $S -> $MP"
  else
    log "挂载 $S 失败"
  fi
done
