#!/bin/bash
# WSL2 挂起/恢复后时钟会漂移，导致 GitHub runner 建会话报 "registration has been deleted"
# 以 GitHub 服务器 Date 头为准，偏差超过 60 秒就校正
set -u
D=$(curl -sI --max-time 8 https://api.github.com/ 2>/dev/null | grep -i '^date:' | sed 's/^[Dd]ate: //' | tr -d '\r')
[ -z "$D" ] && exit 0
S=$(date -u -d "$D" +%s 2>/dev/null) || exit 0
L=$(date -u +%s)
DIFF=$(( S - L ))
[ "${DIFF#-}" -le 60 ] && exit 0
date -u -s "$D" >/dev/null 2>&1
echo "$(date -Is) clock skew ${DIFF}s corrected" >> /var/log/topems-timesync.log
