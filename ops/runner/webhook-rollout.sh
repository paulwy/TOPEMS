#!/bin/bash
# 把飞书 webhook 一次性下发到 8 台宿主的看门狗配置，并逐台做真实联通自检。
#   用法： webhook-rollout.sh https://open.feishu.cn/open-apis/bot/v2/hook/<id>
#   纪律： 先把「群里有反应」验证掉（curl 返回 code=0），再落配置；任一台失败不影响其余台。
#          URL 只写 /etc/topems-runner-watchdog.conf（0640 root:root），不进 git、不进日志。
set -uo pipefail

push_one(){                      # push_one <url>
  local W=$1 conf=/etc/topems-runner-watchdog.conf h resp
  h=$(hostname -s)
  sudo -n test -f "$conf" || { echo "$h: 缺 $conf"; return 2; }
  resp=$(curl -s -m 10 -H 'Content-Type: application/json' \
    -d "{\"msg_type\":\"text\",\"content\":{\"text\":\"[TOPEMS CI][$h] webhook 联通自检 $(date '+%F %T')\"}}" "$W")
  case "$resp" in
    *'"code":0'*) : ;;
    *) echo "$h: FAIL 未发出去，配置不改 resp=$resp"; return 1 ;;
  esac
  if sudo -n grep -q '^WEBHOOK=' "$conf"; then
    sudo -n sed -i "s#^WEBHOOK=.*#WEBHOOK=$W#" "$conf"
  else
    printf 'WEBHOOK=%s\n' "$W" | sudo -n tee -a "$conf" >/dev/null
  fi
  sudo -n chown root:root "$conf"; sudo -n chmod 0640 "$conf"
  echo "$h: OK mode=$(sudo -n stat -c %a "$conf")"
}

# 远程分支：ssh 时以 --push-one <url> 调用（stdin 传脚本，避免在对面落文件）
if [ "${1:-}" = "--push-one" ]; then push_one "$2"; exit $?; fi

[ $# -eq 1 ] || { echo "usage: $0 <feishu-webhook-url>"; exit 2; }
W=$1
case "$W" in https://open.feishu.cn/open-apis/bot/v2/hook/*) : ;; *) echo "URL 形态不对"; exit 2 ;; esac
KEY=/home/tykj/.ssh/id_ws_pool
SELF=$(readlink -f "$0")
LOCAL=$(hostname -s | tr 'a-z' 'A-Z')
HOSTS=$(printf '%s\n' ws01 ws03 ws04 ws06 ws07 ws08 ws09 ws10 | awk '!seen[$0]++')

rc=0
for h in $HOSTS; do
  up=$(printf '%s' "$h" | tr 'a-z' 'A-Z')
  printf '== %s ==\n' "$h"
  if [ "$up" = "$LOCAL" ]; then
    push_one "$W" || rc=1
  else
    timeout 45 ssh -i "$KEY" -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=8 \
      "admin@$h" "bash -s -- --push-one '$W'" < "$SELF" 2>&1 | tail -2 || rc=1
  fi
done
echo "rollout rc=$rc"
exit $rc
