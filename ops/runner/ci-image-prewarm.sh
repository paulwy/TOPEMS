#!/bin/bash
# CI 依赖镜像预热：确保 workflows 里 services: 用到的镜像在本地 docker 已存在
set -u
IMAGES="pgvector/pgvector:pg18 redis:7-alpine postgres:18-alpine postgres:18"
LOG=/var/log/ci-image-prewarm.log
ts() { date '+%F %T'; }
echo "$(ts) start" >> "$LOG"
miss=0
for img in $IMAGES; do
  if docker image inspect "$img" >/dev/null 2>&1; then
    echo "$(ts) have $img" >> "$LOG"
  else
    miss=$((miss+1))
    echo "$(ts) pull $img ..." >> "$LOG"
    if timeout 600 docker pull -q "$img" >>"$LOG" 2>&1; then
      echo "$(ts) pulled $img" >> "$LOG"
    else
      echo "$(ts) FAILED $img" >> "$LOG"
    fi
  fi
done
echo "$(ts) done (pulled=$miss)" >> "$LOG"
exit 0
