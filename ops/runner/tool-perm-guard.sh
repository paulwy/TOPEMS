#!/usr/bin/env bash
# TOPEMS runner 权限守卫（tool / actions / work）
# 目的：保证各 lane 的 _tool、_actions 归 tykj:tykj 且可写。
# 触发场景（踩过）：Actions 下发工具或解包后目录回到 root:root，作业直接死在
#   EACCES: permission denied, mkdir '/home/tykj/actions-runner-4/_work-4/_tool/sccache'
# 2026-12-12 04:54 这条在 runner-4 复发，手工 chown 能救，下次工具下发还会回来。
#
# 安装：/usr/local/bin/tool-perm-guard.sh + tool-perm-guard.timer（每 3 分钟）。
# 设计取舍：
#   1) 只 chown「属主不对的条目」，不做 chown -R 整个 lane —— _work 里有几十 G 构建产物，
#      全量递归每 3 分钟跑一次会打满 IO。
#   2) lane 根只扫 maxdepth 2，深度扫描只给 _tool / _actions（体积小、坏在这里）。
#   3) flock 串行，timer 与手工触发撞车时直接退出，不重复干活。
set -u
LOG=/var/log/tool-perm-guard.log
OWNER=tykj:tykj
LOCK=/run/tool-perm-guard.lock

log() { echo "$(date -Is) $*" >> "$LOG"; }

exec 9>"$LOCK" 2>/dev/null || exit 0
flock -n 9 || exit 0

# 日志兜底轮转：超过 2MB 留尾部 2000 行
if [ -f "$LOG" ] && [ "$(stat -c %s "$LOG" 2>/dev/null || echo 0)" -gt 2097152 ]; then
  tail -n 2000 "$LOG" > "$LOG.tmp" 2>/dev/null && mv -f "$LOG.tmp" "$LOG"
fi

fix() { # $1=目录  $2=find 深度参数
  local d="$1"; shift
  local n
  # -H：_work-N/_tool 往往是符号链接（WS04 指向 /home/tykj/toolcache，
  # 共享缓存被 root 写脏时所有 lane 一起坏），不跟进就永远扫不到。
  n=$(find -H "$d" "$@" -not -user tykj -exec chown -h "$OWNER" {} + -print 2>/dev/null | wc -l)
  if [ "${n:-0}" -gt 0 ]; then
    find -H "$d" "$@" -user tykj \( -type d -o -perm -u+x \) -exec chmod u+rwX {} + 2>/dev/null
    log "已修复 $n 个条目：$d"
    fixed=$((fixed + n))
  fi
}

fixed=0
for lane in /opt/gh/runner-* /home/tykj/actions-runner-*; do
  [ -d "$lane" ] || continue
  fix "$lane" -maxdepth 2
  for d in "$lane"/_work-*/_tool "$lane"/_work-*/_actions; do
    [ -d "$d" ] || continue
    fix "$d"
  done
done

# 扁平 work 布局：部分 lane 的 work 目录直接是 /home/tykj/_work-N（与
# actions-runner-N 平级，runner 配置了自定义 work 目录），上面的
# "$lane/_work-*" 匹配不到。2026-12-13 win-11 的 _actions 被 root 写脏，
# .completed 标记 EACCES，ci-fast 连挂两轮；win-02/06/07/10 也有同类条目。
for lane in /home/tykj/_work-*; do
  [ -d "$lane" ] || continue
  fix "$lane" -maxdepth 1
  for d in "$lane"/_tool "$lane"/_actions; do
    [ -d "$d" ] || continue
    fix "$d"
  done
done

[ "$fixed" -gt 0 ] && log "本轮共修复 $fixed 个条目"
exit 0