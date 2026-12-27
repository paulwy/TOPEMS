#!/usr/bin/env bash
# topems-owner-fix.sh — 只修属主，不删任何文件。
#
# 背景（2026-12-27/28 实测）：部分 job 会在 workspace / 持久 target 里留下 root 属主的
# 产物（docker run 挂载 workspace、以 root 写文件的步骤），下一个 job 用 tykj 跑 cargo 时
# 写 dep-info 直接 `Permission denied (os error 13)` 退出 101，现象是 Rust Lint / Gate L
# 这类编译门禁「无故变红」。当天在 ws03(83 个)、ws10(6 个)、ws09(4 个) 各清过一次。
#
# 本脚本由 root timer 每 10 分钟跑一次，把 workspace / target-cache 里非 tykj 的文件改回
# tykj:tykj。只 chown，不 touch 内容、不删文件，所以在跑 job 期间也安全。
set -uo pipefail
TAG=topems-owner-fix
total=0
for d in /opt/gh/runner-*/_work* /home/tykj/actions-runner-*/_work* /opt/gh/target-cache /home/tykj/target-cache; do
  [ -d "$d" ] || continue
  n=$(find "$d" -xdev ! -user tykj 2>/dev/null | wc -l)
  [ "$n" -eq 0 ] && continue
  find "$d" -xdev ! -user tykj -exec chown tykj:tykj {} + 2>/dev/null
  left=$(find "$d" -xdev ! -user tykj 2>/dev/null | wc -l)
  echo "$TAG: $d before=$n left=$left"
  total=$((total + n))
done
echo "$TAG: total_fixed=$total"
