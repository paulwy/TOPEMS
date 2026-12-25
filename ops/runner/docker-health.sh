#!/usr/bin/env bash
# docker-health.sh —— 保证 WSL 冷启动后 docker 与 runner 监听进程一定起来
# 背景：ws10 的 WSL 在 2026-12-21 重启后 docker.service 虽为 enabled 却停在 inactive，
#       14 条 lane 全掉线；runner-health 只管 runner 单元，没人管 docker。
set -u
LOG=/var/log/docker-health.log
note() { echo "$(date '+%F %T') $*" >> "$LOG"; }

if ! docker info >/dev/null 2>&1; then
  note "docker down, starting"
  systemctl start docker 2>>"$LOG"
  for i in $(seq 1 30); do docker info >/dev/null 2>&1 && break; sleep 1; done
  if docker info >/dev/null 2>&1; then
    note "docker up: $(docker info --format '{{.ServerVersion}}')"
  else
    note "docker still down, giving up this round"
    exit 1
  fi
fi

# docker 起来后补齐 runner 单元（只补 enabled 且 inactive 的，不动在跑的）
started=0
for svc in $(systemctl list-unit-files --no-legend 'actions.runner.*.service' | awk '{print $1}'); do
  systemctl is-active --quiet "$svc" && continue
  systemctl is-enabled --quiet "$svc" || continue
  systemctl start "$svc" 2>/dev/null && started=$((started+1))
done
[ "$started" -gt 0 ] && note "started $started runner units"

# 日志滚动
if [ -f "$LOG" ]; then
  c=$(wc -l < "$LOG"); [ "$c" -gt 2000 ] && { tail -500 "$LOG" > "$LOG.tmp"; mv "$LOG.tmp" "$LOG"; }
fi
exit 0
