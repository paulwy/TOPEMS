#!/bin/bash
# WS07 WSL 保活：从 WS04 侧长连 ssh，使 WS07 的 Ubuntu-26.04 distro 保持一个常驻会话，
# 否则最后一个会话退出即回收实例，WS07 上 4 台 runner 会集体掉线。
# 由 systemd 单元 ws07-keepalive.service 托管（Restart=always）。
# 2026-12-24 统一口径：会话改为 -u tykj + exec tail -f /dev/null（root 常驻 sleep 会 SIGTERM runner）
LOG=/var/log/ws07-keepalive.log
SSH_PW=$(cat /etc/topems/ssh-pw 2>/dev/null)
[ -z "$SSH_PW" ] && SSH_PW="${TOPEMS_SSH_PW:-}"
echo "$(date '+%F %T') loop start" >> "$LOG"
while true; do
  SSHPASS="$SSH_PW" sshpass -e ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null \
    -o PreferredAuthentications=password -o ConnectTimeout=10 -o ServerAliveInterval=30 \
    -o ServerAliveCountMax=3 \
    admin@192.168.130.9 "wsl.exe -d Ubuntu-26.04 -u tykj -- bash -c 'exec tail -f /dev/null'" >/dev/null 2>&1
  echo "$(date '+%F %T') session dropped, retry in 15s" >> "$LOG"
  sleep 15
done