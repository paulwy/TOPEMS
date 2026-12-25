#!/bin/bash
# topems-runner-sync.sh —— 保活 enabled 的 lane；enabled/disabled 是团队约定的开关，本脚本绝不改动它
# 规则（与 runner-health.sh v3 一致）：
#   1) active 的单元一律不碰（restart 会 SIGTERM 正在跑的作业，GitHub 记 cancelled）
#   2) 被显式 disable 的单元视为"有意下线/缩容"，永不拉起、永不 enable
#   3) 只对 enabled 且非 active 的单元做 start
#   4) COUNT 只用于告警：enabled 数低于 COUNT 时记 WARN，不改状态
CONF=/etc/topems-runner-sync.conf
LOG=/var/log/topems-runner-sync.log
# shellcheck source=/dev/null
[ -r "$CONF" ] && . "$CONF"
COUNT=${COUNT:-0}
host=$(hostname | tr 'A-Z' 'a-z')
say(){ echo "$(date '+%F %T') [$host] $*" >> "$LOG"; }
enabled=0; started=0
for unit in $(systemctl list-unit-files --no-legend "actions.runner.paulwy-TOPEMS.topems-${host}-*.service" 2>/dev/null | awk '{print $1}'); do
  systemctl is-enabled --quiet "$unit" 2>/dev/null || continue
  enabled=$((enabled+1))
  systemctl is-active --quiet "$unit" && continue
  if systemctl start "$unit" 2>/dev/null; then say "STARTED $unit"; started=$((started+1)); else say "START_FAIL $unit"; fi
done
if [ "$COUNT" -gt 0 ] 2>/dev/null && [ "$enabled" -lt "$COUNT" ]; then
  say "WARN enabled=$enabled < COUNT=$COUNT（有 lane 被显式 disable，需人工确认是否缩容）"
fi
[ "$(( started ))" -gt 0 ] && say "tick done: enabled=$enabled started=$started"
exit 0
