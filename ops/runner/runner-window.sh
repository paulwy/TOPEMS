#!/bin/bash
# runner-window.sh — 八台宿主的「停机窗口」统一开关。任务名不猜，全部从清单读。
#
# 用法：
#   runner-window.sh status [--hosts WS03,WS07] [--lanes nm1,nm2]
#   runner-window.sh open   [--hosts ...] [--lanes ...] [--stop-wsl]
#   runner-window.sh close  [--hosts ...] [--lanes ...]
#
# open：按 runner-window-blockers.tsv 关掉该台 keepalive / watchdog 计划任务；
#       给了 --lanes 就把 lane 写进 <宿主>/etc/topems/lane-hold，再 systemctl stop 对应 unit
#       —— 守卫读 hold 后不会拉回；--stop-wsl 再加一步 wsl --shutdown。
# close：从 lane-hold 摘掉这些 lane → Enable 计划任务 → **Start-ScheduledTask 让 keepalive 在
#       S4U 会话里把发行版拉起来**（见下）→ 复验任务状态与 WSL 内 active lane 数。
#
# 为什么不由本工具直接 `wsl -d …` 起发行版（2027-01-02 实测事故）：
#   SSH 会话里调 wsl.exe 会另起一个 WSL 实例去挂同一份 ext4.vhdx，报
#   `Wsl/Service/CreateInstance/MountDisk/HCS/ERROR_SHARING_VIOLATION`，本次把 WS03 的发行版
#   打成 Stopped、8 个 lane 全离线，最后靠重启宿主才解开锁。发行版一律交给 keepalive 计划任务
#   在它自己的 S4U 会话里起，本工具只 Start-ScheduledTask + 轮询状态。
#
# 数据来源（与工具同机，随 systemd-manifest.tsv 分发）：
#   /etc/topems/host-ip.tsv                host  ip  distro  auth
#   /etc/topems/runner-window-blockers.tsv host  keepalive_task  watchdog_task  distro_override  note
set -uo pipefail

CTL=/etc/topems
HOSTS_TSV=$CTL/host-ip.tsv
BLK_TSV=$CTL/runner-window-blockers.tsv
HOLD=$CTL/lane-hold
KEY=/home/tykj/.ssh/id_ws_pool
LOG=${LOG:-/var/log/runner-window.log}
PW=$(cat "$CTL/ssh-pw" 2>/dev/null); PW=${PW#*:}
RUNNER_PREFIX=actions.runner.paulwy-TOPEMS.

[ -r "$HOSTS_TSV" ] || { echo "缺 $HOSTS_TSV" >&2; exit 2; }
[ -r "$BLK_TSV" ]   || { echo "缺 $BLK_TSV（先分发清单）" >&2; exit 2; }

log() { echo "$(date '+%F %T') $*" | tee -a "$LOG" >&2; }

host_col() { awk -F'\t' -v h="$1" -v c="$2" '$1==h{print $c; exit}' "$HOSTS_TSV"; }
blk_col()  { awk -F'\t' -v h="$1" -v c="$2" '$1==h{print $c; exit}' "$BLK_TSV"; }
all_hosts(){ awk -F'\t' '/^WS[0-9]/{print $1}' "$HOSTS_TSV" | grep -vx WS04 | tr '\n' ' '; }

ssh_do() {  # $1=host  $2=远程命令行；stdin 透传
  local h=$1 ip a
  ip=$(host_col "$h" 2); a=$(host_col "$h" 4)
  if [ "$a" = key ]; then
    ssh -i "$KEY" -o BatchMode=yes -o ConnectTimeout=8 -o StrictHostKeyChecking=no "admin@$ip" "$2"
  else
    sshpass -p "$PW" ssh -o ConnectTimeout=8 -o StrictHostKeyChecking=no "admin@$ip" "$2"
  fi 2>/dev/null
}

ps_do() {   # $1=host $2=PowerShell 脚本（编码传，避免远端剥引号；不带 stdin）
  local enc
  enc=$(printf '%s' "$2" | iconv -f UTF-8 -t UTF-16LE | base64 -w0)
  ssh_do "$1" "powershell -NoProfile -EncodedCommand $enc" < /dev/null | tr -d '\r'
}

wsl_do() {  # $1=host $2=bash 脚本（stdin 喂给 wsl -e bash -s）
  local distro
  distro=$(host_col "$1" 3)
  printf '%s\n' "$2" | ssh_do "$1" "wsl -d $distro -u root -e bash -s"
}

wait_task() {  # $1=host $2=任务名 $3=期望状态  $4=超时秒
  local i=0
  while [ "$i" -lt "${4:-30}" ]; do
    [ "$(ps_do "$1" "(Get-ScheduledTask -TaskName '$2' -ErrorAction SilentlyContinue).State")" = "$3" ] && return 0
    sleep 3; i=$((i+3))
  done
  return 1
}

distro_state() { ps_do "$1" "((& wsl -l -v) -join ' ') -replace '\\s+',' '" | tr -d '\000'; }

runner_count() {  # WSL 内 active runner 数
  wsl_do "$1" "systemctl list-units --type=service --state=active '${RUNNER_PREFIX}*' --no-legend | wc -l"
}

MODE=${1:-status}; shift || true
HOSTS=""; LANES=""; STOP_WSL=0
while [ $# -gt 0 ]; do
  case "$1" in
    --hosts) HOSTS=${2//,/ }; shift 2;;
    --lanes) LANES=${2//,/ }; shift 2;;
    --stop-wsl) STOP_WSL=1; shift;;
    *) echo "未知参数 $1" >&2; exit 2;;
  esac
done
[ -z "$HOSTS" ] && HOSTS=$(all_hosts)

do_status() {
  local h ka wd
  for h in $HOSTS; do
    ka=$(blk_col "$h" 2); wd=$(blk_col "$h" 3)
    echo "--- $h ($(host_col "$h" 2), $(host_col "$h" 3)) ---"
    ps_do "$h" "foreach (\$n in @('$ka','$wd')) { if (\$n -ne '-' -and \$n -ne '') { \$t = Get-ScheduledTask -TaskName \$n -ErrorAction SilentlyContinue; if (\$t) { \$n + ' = ' + \$t.State } else { \$n + ' = MISSING' } } }"
    echo "distro: $(distro_state "$h")"
    echo "runners active=$(runner_count "$h")  hold=$(wsl_do "$h" "grep -cvE '^[[:space:]]*(#|$)' $HOLD 2>/dev/null || echo 0")"
  done
}

do_open() {
  local h ka wd
  for h in $HOSTS; do
    ka=$(blk_col "$h" 2); wd=$(blk_col "$h" 3)
    echo "--- open $h" >&2
    log "open $h distro=$(distro_state "$h")"
    if [ "$ka" != "-" ] && [ -n "$ka" ]; then
      ps_do "$h" "Stop-ScheduledTask -TaskName '$ka' -ErrorAction SilentlyContinue; Disable-ScheduledTask -TaskName '$ka' -ErrorAction SilentlyContinue | Out-Null" >/dev/null
      wait_task "$h" "$ka" Disabled 30 && log "  disabled $ka" || log "  WARN $ka 未到 Disabled"
    fi
    if [ "$wd" != "-" ] && [ -n "$wd" ]; then
      ps_do "$h" "Stop-ScheduledTask -TaskName '$wd' -ErrorAction SilentlyContinue; Disable-ScheduledTask -TaskName '$wd' -ErrorAction SilentlyContinue | Out-Null" >/dev/null
      wait_task "$h" "$wd" Disabled 30 && log "  disabled $wd" || log "  WARN $wd 未到 Disabled"
    fi
    if [ -n "$LANES" ]; then
      wsl_do "$h" "touch $HOLD
for l in $LANES; do grep -qxF \"\$l\" $HOLD || echo \"\$l\" >> $HOLD; done
for l in $LANES; do systemctl stop \"${RUNNER_PREFIX}\$l.service\" 2>/dev/null; done
sleep 1
for l in $LANES; do printf '%s=%s\n' \"\$l\" \"\$(systemctl is-active \"${RUNNER_PREFIX}\$l.service\")\"; done" | tr -d '\r' | sed "s/^/  $h /"
    fi
    if [ "$STOP_WSL" = 1 ]; then
      ps_do "$h" "if (Test-Path 'C:\\Program Files\\WSL\\wsl.exe') { & 'C:\\Program Files\\WSL\\wsl.exe' --shutdown } else { wsl --shutdown }" >/dev/null
      sleep 3
      log "  wsl --shutdown 已发（$h）→ distro=$(distro_state "$h")"
    fi
  done
}

do_close() {
  local h ka wd i
  for h in $HOSTS; do
    ka=$(blk_col "$h" 2); wd=$(blk_col "$h" 3)
    echo "--- close $h" >&2
    if [ -n "$LANES" ]; then
      wsl_do "$h" "if [ -f $HOLD ]; then cp -a $HOLD $HOLD.bak.\$(date +%Y%m%d%H%M%S); for l in $LANES; do sed -i \"/^\${l}\$/d\" $HOLD; done; fi
printf 'hold 现有 %s 行\n' \"\$(grep -cvE '^[[:space:]]*(#|$)' $HOLD 2>/dev/null || echo 0)\"" | tr -d '\r' | sed "s/^/  $h /"
    fi
    if [ "$ka" != "-" ] && [ -n "$ka" ]; then
      ps_do "$h" "Enable-ScheduledTask -TaskName '$ka' -ErrorAction SilentlyContinue | Out-Null" >/dev/null
      wait_task "$h" "$ka" Ready 30 && log "  enabled $ka" || log "  WARN $ka 未到 Ready"
    fi
    if [ "$wd" != "-" ] && [ -n "$wd" ]; then
      ps_do "$h" "Enable-ScheduledTask -TaskName '$wd' -ErrorAction SilentlyContinue | Out-Null" >/dev/null
      wait_task "$h" "$wd" Ready 30 && log "  enabled $wd" || log "  WARN $wd 未到 Ready"
    fi
    # 起发行版：只按 keepalive 任务的按钮，绝不在 SSH 会话里 wsl -d（见文件头事故说明）
    if [ "$ka" != "-" ] && [ -n "$ka" ]; then
      case "$(distro_state "$h")" in
        *Running*) log "  distro 已在 Running，跳过拉起";;
        *) ps_do "$h" "Start-ScheduledTask -TaskName '$ka'" >/dev/null; log "  Start-ScheduledTask $ka（拉起发行版）";;
      esac
    fi
  done
  # 复验：最多等 90s，要求每台 WSL 内都被拉起且 active lane 数与台账一致（不强制相等，只报数）
  for h in $HOSTS; do
    for i in $(seq 1 18); do
      case "$(distro_state "$h")" in *Running*) break;; esac
      sleep 5
    done
    log "  $h distro=$(distro_state "$h") runners=$(runner_count "$h")"
  done
  do_status
}

case "$MODE" in
  status) do_status;;
  open)   do_open;;
  close)  do_close;;
  *) sed -n '2,24p' "$0"; exit 2;;
esac
