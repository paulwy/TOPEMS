#!/bin/bash
set -u
M=/home/tykj/gh-mirror/TOPEMS.git
L=/home/tykj/gh-mirror/.sync.lock
exec 9>"$L"
flock -n 9 || exit 0
timeout 600 git -C "$M" fetch --prune --no-tags origin "+refs/*:refs/*" >>/home/tykj/gh-mirror/sync.log 2>&1
echo "$(date -Is) sync rc=$?" >>/home/tykj/gh-mirror/sync.log
