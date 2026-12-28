#!/bin/bash
# ws07 worker 启动卡死取证看门狗（只读，不改任何状态）
# 逻辑：某单元 cgroup 里存在 Runner.Worker 且已存活 >25s、CPU 时间 <1s（说明没在干活），
#       判定为启动期卡死，抓取 wchan/stack/io/压力现场到 $LOG（每个 pid 只抓一次）。
set -u
export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
LOG=/var/log/ws07-worker-stall.log
SEEN=/var/lib/ws07-worker-stall
mkdir -p "$SEEN"
[ -f "$LOG" ] || : > "$LOG"

while :; do
  for i in 1 2 3 4; do
    u="actions.runner.paulwy-TOPEMS.topems-ws07-0$i.service"
    cg=$(systemctl show -p ControlGroup --value "$u" 2>/dev/null)
    [ -n "${cg:-}" ] || continue
    [ -r "/sys/fs/cgroup$cg/cgroup.procs" ] || continue
    for pid in $(cat "/sys/fs/cgroup$cg/cgroup.procs" 2>/dev/null); do
      cmd=$(tr '\0' ' ' < "/proc/$pid/cmdline" 2>/dev/null) || continue
      case "$cmd" in *Runner.Worker*) ;; *) continue ;; esac
      [ -f "$SEEN/$pid" ] && continue
      et=$(ps -o etimes= -p "$pid" 2>/dev/null | tr -d ' ')
      [ -z "${et:-}" ] && continue
      [ "$et" -gt 25 ] || continue
      cpu=$(awk '{print int($14+$15)}' "/proc/$pid/stat" 2>/dev/null)
      [ -z "${cpu:-}" ] && continue
      [ "$cpu" -lt 100 ] || continue
      : > "$SEEN/$pid"
      {
        echo "==================== $(date '+%F %T') 启动卡死 pid=$pid unit=ws07-0$i"
        echo "--- cmdline: $cmd"
        echo "--- 存活 ${et}s   CPU ticks=${cpu}"
        echo "--- state/stat: $(ps -o stat= -p $pid 2>/dev/null | tr -d ' ')  wchan=$(cat /proc/$pid/wchan 2>/dev/null)"
        echo "--- /proc/$pid/stack:"; cat "/proc/$pid/stack" 2>/dev/null | head -8
        echo "--- /proc/$pid/io:"; cat "/proc/$pid/io" 2>/dev/null
        echo "--- /proc/$pid/status(关键项):"; grep -E 'State|VmRSS|Threads|voluntary' "/proc/$pid/status" 2>/dev/null
        echo "--- io 压力:"; cat /proc/pressure/io 2>/dev/null
        echo "--- cpu 压力:"; cat /proc/pressure/cpu 2>/dev/null
        echo "--- D 状态进程:"; ps -eo state,pid,etimes,comm | awk '$1=="D"' | head -10
        echo "--- 磁盘读带宽（2 秒采样）:"; vmstat 2 2 | tail -1
        echo "--- 该 runner 最近 worker 日志:"; ls -t "/opt/gh/runner-$i"/_diag/Worker_*.log 2>/dev/null | head -1
        echo
      } >> "$LOG" 2>/dev/null
    done
  done
  # 清理已消失 pid 的标记
  for f in "$SEEN"/*; do
    [ -e "$f" ] || continue
    p=$(basename "$f")
    [ -d "/proc/$p" ] || rm -f "$f"
  done
  sleep 2
done
