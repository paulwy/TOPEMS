#!/bin/bash
LOG=/var/log/codeload-mirror-guard.log
if ! systemctl is-active --quiet nginx; then
  systemctl start nginx 2>/dev/null
  sleep 2
fi
if systemctl is-active --quiet nginx; then
  exit 0
fi
# 三次尝试仍失败 → 撤掉 hosts 覆盖，退回直连（慢但能通）
if grep -q 'TOPEMS 本地 action 镜像' /etc/hosts; then
  sed -i '/TOPEMS 本地 action 镜像/d' /etc/hosts
  echo "[$(date '+%F %T')] nginx 不可用，已移除 codeload hosts 覆盖（退回直连）" >> "$LOG"
fi
