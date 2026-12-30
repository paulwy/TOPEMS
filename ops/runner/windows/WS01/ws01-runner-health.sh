#!/bin/bash
# ws01 WSL 侧：保活 + 卡死看门狗（每 5 分钟，由 Windows 计划任务 TOPEMS-WS01-Runner-Health 调用）
LOG=/mnt/c/ProgramData/topems/log/ws01-runner-health.wsl.log
say(){ echo "$(date '+%F %T') $*" >> $LOG; }
WEBHOOK=""   # 填飞书群机器人地址即推送
WARN_MIN=90
KILL_MIN=120

alert(){
  say "ALERT $*"
  if [ -n "$WEBHOOK" ]; then
    curl -s -m 8 -H 'Content-Type: application/json' \
      -d "{\"msg_type\":\"text\",\"content\":{\"text\":\"[TOPEMS CI][ws01] $*\"}}" "$WEBHOOK" >/dev/null 2>&1 || say "webhook 发送失败"
  fi
}

watchdog(){
  local found=0 maxet=0 sample_unit="" p0=""
  for pid in $(pgrep -f 'Runner.Worker' 2>/dev/null); do
    found=$((found+1))
    et=$(ps -o etimes= -p "$pid" 2>/dev/null | tr -d ' ')
    [ -z "${et:-}" ] && continue
    [ "$et" -gt "$maxet" ] && { maxet=$et; p0=$pid; }
  done
  [ -n "$p0" ] && sample_unit=$(grep -o 'actions\.runner\.[^/]*\.service' /proc/$p0/cgroup 2>/dev/null | head -1)
  WD_SUMMARY="workers=${found} max=$((maxet/60))min unit=${sample_unit:-none}"
  for pid in $(pgrep -f 'Runner.Worker' 2>/dev/null); do
    u=$(grep -o 'actions\.runner\.[^/]*\.service' /proc/$pid/cgroup 2>/dev/null | head -1)
    d=$(tr '\0' ' ' < /proc/$pid/cmdline 2>/dev/null | grep -o '/[^ ]*/bin/Runner.Worker' | head -1 | sed 's#/bin/Runner.Worker##')
    if [ -z "$u" ]; then
      say "WARN lane $(basename "${d:-?}") worker=$pid 无 systemd 归属（可能是 run.sh 起的孤儿），仅记录"
    elif [ "$et" -gt $((KILL_MIN*60)) ]; then
      alert "lane $(basename "${d:-?}") 单 job 已跑 $((et/60)) 分钟（>${KILL_MIN}min），重启 $u"
      systemctl restart "$u" >>$LOG 2>&1
      sleep 4
      systemctl is-active "$u" >/dev/null 2>&1 || say "重启后仍非 active：$u"
    elif [ "$et" -gt $((WARN_MIN*60)) ]; then
      say "WARN lane $(basename "${d:-?}") 单 job 已跑 $((et/60)) 分钟（>${WARN_MIN}min），先告警不重启"
    fi
  done
  [ "$found" -eq 0 ] && say "INFO 当前无 job 在跑"
}

watchdog

if pgrep -f 'Runner.Listener' >/dev/null 2>&1; then say "OK listener alive pid=$(pgrep -f Runner.Listener | head -1) $WD_SUMMARY"; exit 0; fi
say "listener missing; probing layout"
units=$(systemctl list-unit-files --no-legend 2>/dev/null | awk '{print $1}' | grep -iE 'runner|topems' | grep -vE '@|\.timer')
dirs=$(ls -d /home/*/actions-runner*/ /opt/gh/runner-*/ /opt/actions-runner/ 2>/dev/null)
say "units=[$(echo $units)] dirs=[$(echo $dirs)]"
for u in $units; do systemctl start "$u" >>$LOG 2>&1; say "tried start $u"; done
if [ -n "$units" ]; then sleep 8; if pgrep -f Runner.Listener >/dev/null 2>&1; then say "recovered via systemd"; exit 0; fi; fi
for d in $dirs; do
  if [ -x "$d/run.sh" ]; then
    ( cd "$d" && setsid nohup ./run.sh >>/mnt/c/ProgramData/topems/log/ws01-runner.out 2>&1 </dev/null & )
    say "launched run.sh in $d"; break
  fi
done
sleep 8
if pgrep -f Runner.Listener >/dev/null 2>&1; then say "recovered via run.sh"; exit 0; fi
say "STILL DOWN"
exit 1
