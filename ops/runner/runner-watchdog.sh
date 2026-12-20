#!/bin/bash
# TOPEMS runner 看门狗（v3：阈值分档 + webhook 走 EnvironmentFile；v2：HOME 兜底 + 日志 0644）：job 卡死 / 单元无 listener / 磁盘水位
set -uo pipefail
CONF=/etc/topems-runner-watchdog.conf
# shellcheck source=/dev/null  # 配置文件路径运行时决定（宿主各机不同），壳层无法静态跟随
[ -r "$CONF" ] && . "$CONF"
WARN_MIN=${WARN_MIN:-150}
KILL_MIN=${KILL_MIN:-240}
WEBHOOK=${WEBHOOK:-${TOPEMS_WEBHOOK:-}}   # 优先 conf，其次 systemd EnvironmentFile（/etc/topems-webhook.env）
HEAVY_HOSTS=${HEAVY_HOSTS:-ws10 ws09}
HEAVY_WARN_MIN=${HEAVY_WARN_MIN:-180}
HEAVY_KILL_MIN=${HEAVY_KILL_MIN:-300}
DISK_WARN=${DISK_WARN:-85}
LANE_WARN_GB=${LANE_WARN_GB:-20}
LOG=/var/log/topems-runner-watchdog.log
STATE=/var/lib/topems-runner-watchdog.state
mkdir -p "$(dirname "$LOG")" 2>/dev/null
touch "$LOG" 2>/dev/null
chmod 0644 "$LOG" 2>/dev/null
HOST=$(hostname -s 2>/dev/null || echo host)
# 分档：heavy 宿主的长 gate（ws10/ws09）不该按通用阈值判卡死
for hh in $HEAVY_HOSTS; do
  [ "$(printf '%s' "$hh" | tr 'a-z' 'A-Z')" = "$(printf '%s' "$HOST" | tr 'a-z' 'A-Z')" ] && { WARN_MIN=$HEAVY_WARN_MIN; KILL_MIN=$HEAVY_KILL_MIN; }
done

say(){ echo "$(date '+%F %T') [$HOST] $*" >> "$LOG"; }
alert(){
  say "ALERT $*"
  if [ -n "$WEBHOOK" ]; then
    curl -s -m 8 -H 'Content-Type: application/json' \
      -d "{\"msg_type\":\"text\",\"content\":{\"text\":\"[TOPEMS CI][$HOST] $*\"}}" \
      "$WEBHOOK" >/dev/null 2>&1 || say "webhook 发送失败"
  fi
}
restart_unit(){
  local u=$1 why=$2
  say "RESTART $u （$why）"
  systemctl restart "$u" 2>/dev/null
  sleep 4
  systemctl is-active "$u" >/dev/null 2>&1 || say "重启后仍非 active：$u"
}

# 1) 单 job 跑超时
for pid in $(pgrep -f 'Runner.Worker' 2>/dev/null); do
  et=$(ps -o etimes= -p "$pid" 2>/dev/null | tr -d ' ')
  [ -z "${et:-}" ] && continue
  u=$(grep -o 'actions\.runner\.[^/]*\.service' /proc/$pid/cgroup 2>/dev/null | head -1)
  dir=$(tr '\0' ' ' < /proc/$pid/cmdline 2>/dev/null | grep -o '/[^ ]*/bin/Runner.Worker' | head -1 | sed 's#/bin/Runner.Worker##')
  [ -z "$u" ] && { say "INFO ${dir:-?} worker=$pid 无 systemd 归属（孤儿），跳过"; continue; }
  if [ "$et" -gt $((KILL_MIN*60)) ]; then
    alert "lane $(basename "${dir:-?}") 单 job 已跑 $((et/60)) 分钟（>${KILL_MIN}min），重启单元"
    restart_unit "$u" "job 超时 $((et/60))min"
  elif [ "$et" -gt $((WARN_MIN*60)) ]; then
    say "WARN lane $(basename "${dir:-?}") 单 job 已跑 $((et/60)) 分钟（>${WARN_MIN}min），先告警不重启"
  fi
done

# 2) 单元 active 但没有 listener
for u in $(systemctl list-units --no-legend 'actions.runner*' 2>/dev/null | awk '{print $1}'); do
  wd=$(systemctl show -p WorkingDirectory --value "$u" 2>/dev/null)
  if [ -z "$wd" ] || [ "$wd" = "-" ]; then continue; fi
  n=$(pgrep -fc "$wd/bin/Runner.Listener run" 2>/dev/null || true)
  if [ "${n:-0}" -eq 0 ]; then
    alert "单元 $u 是 active 但没有 listener 进程，重启"
    restart_unit "$u" "无 listener"
  fi
done

# 3) 根分区水位（每轮）
use=$(df --output=pcent / 2>/dev/null | tail -1 | tr -dc '0-9')
if [ -n "${use:-}" ] && [ "$use" -ge "$DISK_WARN" ]; then
  top=$(du -sh /var/lib/docker /var/log 2>/dev/null | tr '\n' ' ')
  alert "根分区已用 ${use}%（阈值 ${DISK_WARN}%），大目录：${top}"
fi

# 4) 单 lane 工作区体积（每小时最多一次，du 有 IO 成本）
now=$(date +%s)
last=0
[ -f "$STATE" ] && last=$(cat "$STATE" 2>/dev/null || echo 0)
if [ $((now - last)) -ge ${LANE_CHECK_SEC:-86400} ]; then
  echo "$now" > "$STATE" 2>/dev/null || sudo sh -c "mkdir -p /var/lib && echo $now > $STATE"
  for d in /opt/gh/runner-* "${HOME:-/root}"/actions-runner-*; do
    [ -d "$d" ] || continue
    case "$d" in *.disabled|*.old*) continue;; esac
    [ -f "$d/.runner" ] || continue
    mb=$(du -sm "$d" 2>/dev/null | cut -f1)
    [ -z "${mb:-}" ] && continue
    if [ "$mb" -ge $((LANE_WARN_GB*1024)) ]; then
      alert "lane $(basename "$d") 目录 ${mb}MB（>${LANE_WARN_GB}G），检查 _work / target 残留"
    fi
  done
fi
exit 0
