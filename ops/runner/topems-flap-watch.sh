#!/bin/bash
# topems-flap-watch.sh — 记录 runner 在 GitHub 侧的「非 online」事件，用于量化在线抖动
# 每 2 分钟由 systemd timer 触发；只在发现非 online 时写事件行，另有每 30 分钟一条心跳行
LOG=/var/log/topems-flap-watch.log
STATE=/var/lib/topems-flap-watch.last-heartbeat
mkdir -p /var/lib
GH=/usr/local/bin/gh
TOK=$(sudo -u tykj -H $GH auth token 2>/dev/null)
[ -z "$TOK" ] && { echo "$(date '+%F %T') ERR no-token" >> "$LOG"; exit 0; }

json=$(GH_TOKEN="$TOK" $GH api 'repos/paulwy/TOPEMS/actions/runners?per_page=100' 2>/dev/null)
[ -z "$json" ] && { echo "$(date '+%F %T') ERR api-fail" >> "$LOG"; exit 0; }

ev=$(echo "$json" | jq -r '.runners[] | select(.status != "online") | "\(.name) \(.status) busy=\(.busy)"' 2>/dev/null)
now=$(date '+%F %T')
if [ -n "$ev" ]; then
  while read -r line; do
    [ -n "$line" ] && echo "$now FLAP $line" >> "$LOG"
  done <<< "$ev"
else
  last=$(cat "$STATE" 2>/dev/null || echo 0)
  cur=$(date +%s)
  if [ $((cur - last)) -ge 1800 ]; then
    echo "$now ALL-ONLINE $(echo "$json" | jq -r '[.runners[].status]|group_by(.)|map("\(.[0])=\(length)")|join(",")')" >> "$LOG"
    echo "$cur" > "$STATE"
  fi
fi

# 日志超 5 MB 时截断保留最近 20000 行
sz=$(stat -c %s "$LOG" 2>/dev/null || echo 0)
[ "$sz" -gt 5242880 ] && tail -20000 "$LOG" > "$LOG.tmp" && mv "$LOG.tmp" "$LOG"
exit 0
