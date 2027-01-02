#!/bin/bash
# TOPEMS runner 看门狗 v4：告警优先 + 只重启「确实没 listener 且没作业在跑」的单元
# 变更（2026-12-22）：
#   - 单 job 跑超时 一律只告警，不再 systemctl restart（重启会给正在跑的作业发 SIGTERM，
#     GitHub 侧记 cancelled，与「长作业能跑完」「状态变更只有一条路」两条铁律冲突）
#   - 「active 但无 listener」仍允许重启，但重启前先确认该单元 cgroup 内没有 Runner.Worker
# v3：阈值分档 + webhook 走 EnvironmentFile；v2：HOME 兜底 + 日志 0644
set -uo pipefail
CONF=/etc/topems-runner-watchdog.conf
# shellcheck source=/dev/null  # 配置路径运行时决定（各机不同）
[ -r "$CONF" ] && . "$CONF"
WARN_MIN=${WARN_MIN:-150}
KILL_MIN=${KILL_MIN:-240}
WEBHOOK=${WEBHOOK:-${TOPEMS_WEBHOOK:-}}
HEAVY_HOSTS=${HEAVY_HOSTS:-ws10 ws09}
HEAVY_WARN_MIN=${HEAVY_WARN_MIN:-180}
HEAVY_KILL_MIN=${HEAVY_KILL_MIN:-300}
DISK_WARN=${DISK_WARN:-85}
LANE_WARN_GB=${LANE_WARN_GB:-20}
LOG=/var/log/topems-runner-watchdog.log
STATE=/var/lib/topems-runner-watchdog.state

# 人工 hold（2027-01-02 加）：与 runner-lane-guard.sh 同一份 /etc/topems/lane-hold。
# 被 hold 的 lane 视为「有意下线」——不重启、不告警；否则看门狗 5 分钟一轮会把窗口里
# 手工停掉的 lane 拉回来，逃生口等于没有。
HOLD=/etc/topems/lane-hold
declare -A HELD=()
if [ -r "$HOLD" ]; then
  while IFS= read -r h; do
    [ -n "$h" ] && HELD["$h"]=1
  done < <(awk '{ sub(/\r$/, ""); sub(/#.*/, ""); sub(/^[[:space:]]+/, ""); sub(/[[:space:]]+$/, ""); if ($0 != "") print }' "$HOLD" 2>/dev/null)
fi
in_hold() { [ -n "${HELD[$1]:-}" ]; }
lane_of() { local n=${1#actions.runner.paulwy-TOPEMS.}; printf '%s' "${n%.service}"; }
mkdir -p "$(dirname "$LOG")" 2>/dev/null
touch "$LOG" 2>/dev/null
chmod 0644 "$LOG" 2>/dev/null
HOST=$(hostname -s 2>/dev/null || echo host)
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
unit_workers(){  # 该单元 cgroup 内 Runner.Worker 数量
  local u=$1 cg n=0 p
  cg=$(systemctl show -p ControlGroup --value "$u" 2>/dev/null)
  [ -z "$cg" ] && { echo 0; return; }
  for p in $(cat "/sys/fs/cgroup$cg/cgroup.procs" 2>/dev/null); do
    tr '\0' ' ' < "/proc/$p/cmdline" 2>/dev/null | grep -q 'Runner\.Worker' && n=$((n+1))
  done
  echo $n
}

# 1) 单 job 跑超时 —— 只告警，不重启
for pid in $(pgrep -f 'Runner.Worker' 2>/dev/null); do
  et=$(ps -o etimes= -p "$pid" 2>/dev/null | tr -d ' ')
  [ -z "${et:-}" ] && continue
  u=$(grep -o 'actions\.runner\.[^/]*\.service' /proc/$pid/cgroup 2>/dev/null | head -1)
  dir=$(tr '\0' ' ' < /proc/$pid/cmdline 2>/dev/null | grep -o '/[^ ]*/bin/Runner.Worker' | head -1 | sed 's#/bin/Runner.Worker##')
  [ -z "$u" ] && { say "INFO ${dir:-?} worker=$pid 无 systemd 归属（孤儿），跳过"; continue; }
  if [ "$et" -gt $((KILL_MIN*60)) ]; then
    alert "lane $(basename "${dir:-?}") 单 job 已跑 $((et/60)) 分钟（>${KILL_MIN}min），仅告警不重启（请人工判断是真卡死还是长 gate）"
  elif [ "$et" -gt $((WARN_MIN*60)) ]; then
    say "WARN lane $(basename "${dir:-?}") 单 job 已跑 $((et/60)) 分钟（>${WARN_MIN}min），先告警不重启"
  fi
done

# 2) 单元 active 但没有 listener —— 只在确认没有作业在跑时重启
for u in $(systemctl list-units --no-legend 'actions.runner*' 2>/dev/null | awk '{print $1}'); do
  wd=$(systemctl show -p WorkingDirectory --value "$u" 2>/dev/null)
  if [ -z "$wd" ] || [ "$wd" = "-" ]; then continue; fi
  if in_hold "$(lane_of "$u")"; then
    say "SKIP $u 在 lane-hold 中（有意下线，不重启、不告警）"
    continue
  fi
  n=$(pgrep -fc "$wd/bin/Runner.Listener run" 2>/dev/null || true)
  if [ "${n:-0}" -eq 0 ]; then
    w=$(unit_workers "$u")
    if [ "${w:-0}" -gt 0 ]; then
      say "SKIP $u 无 listener 但仍有 $w 个 Worker 在跑，不重启（避免 SIGTERM 作业）"
      continue
    fi
    alert "单元 $u 是 active 但没有 listener 进程且无作业在跑，重启"
    say "RESTART $u （无 listener 且空闲）"
    # 2026-12-27：systemctl 已换成「取证 + 闸门」壳，对 actions.runner.* 的 restart 要求
    # RUNNER_RESTART_OK=1；不带就被拒（exit 4），重启根本没发生，而下一行只记
    # 「重启后仍非 active」——把闸门拦截误写成自愈失败（WS10 实测被拦 32 次）。
    # 已在本分支上确认「无 listener 且无 Worker」，属计划内单点自愈，故显式放行；闸门仍记审计。
    RUNNER_RESTART_OK=1 systemctl restart "$u" 2>/dev/null
    sleep 4
    systemctl is-active "$u" >/dev/null 2>&1 || say "重启后仍非 active：$u"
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
