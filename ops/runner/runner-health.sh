#!/usr/bin/env bash
# TOPEMS 自建 runner 的健康兜底：把「inactive」的单元重新拉起，其他一概不碰。
#
# 触发场景（踩过）：ws10-04 会自行退出（listener 以 0 退出 → 单元 stop），
#   队列里该 lane 的 job 一直 pending，直到有人手工 restart。
#
# 2026-12-14 修掉的真缺陷：旧版本把单元名硬编码成 `for i in 1..8`，
#   而 ws10 已经扩到 12 条 lane（ws10-09..12）。多出来的 4 条死了没人救，
#   日志上表现为「某条 lane 长时间不出队」而不是报错。硬编码任何数字都会再犯，
#   所以这里按 `systemctl list-units` 的单元名枚举，单元增删不用改脚本。
#
# 设计取舍：
#   1) 只对 `is-active` 为假的单元动手。运行中的单元一律不 restart —— 一次
#      `systemctl restart` 会 SIGTERM 掉正在跑的作业，GitHub 侧记成 cancelled
#      （见 docs/ci/runner-hardening.md §七、§九）。
#   2) 一轮最多救 MAX_PER_RUN 条，避免整机同时重启把在跑的 job 全打断；
#      剩下的下一轮（timer 每 5 分钟）继续。
#   3) flock 串行，timer 与手工触发撞车时直接退出。
#   4) 日志留在 /var/log/runner-health.log，超过 2000 行只留尾部 500 行。
#
# 安装：/usr/local/bin/runner-health.sh + runner-health.{service,timer}（每 5 分钟）。
#
# 用法：
#   runner-health.sh            # 正常兜底
#   runner-health.sh --dry-run  # 只打印会救哪些单元
#   RUNNER_UNIT_PREFIX=actions.runner.paulwy-TOPEMS. runner-health.sh
set -u

PREFIX="${RUNNER_UNIT_PREFIX:-actions.runner.paulwy-TOPEMS.}"
LOG="${RUNNER_HEALTH_LOG:-/var/log/runner-health.log}"
LOCK="${RUNNER_HEALTH_LOCK:-/run/runner-health.lock}"
MAX_PER_RUN="${RUNNER_HEALTH_MAX_PER_RUN:-1}"
DRY_RUN=0
[ "${1:-}" = "--dry-run" ] && DRY_RUN=1

log() { echo "$(date -Is) $*" >> "$LOG" 2>/dev/null || echo "$(date -Is) $*"; }

# 枚举：单元名以 PREFIX 开头、类型为 service 的已加载单元。
# 用 list-units 而不是 list-unit-files：只看实际加载的，避免读到没 enabled 的残留文件。
units() {
  systemctl list-units --type=service --all --no-legend --plain --no-pager \
    | awk '{print $1}' | grep -F "$PREFIX" || true
}

exec 9>"$LOCK" 2>/dev/null || true
flock -n 9 || exit 0

fixed=0
seen=0
for svc in $(units); do
  [ -n "$svc" ] || continue
  seen=$((seen + 1))
  systemctl is-active --quiet "$svc" && continue
  if [ "$fixed" -ge "$MAX_PER_RUN" ]; then
    log "defer $svc (已达本轮上限 $MAX_PER_RUN)"
    continue
  fi
  if [ "$DRY_RUN" = "1" ]; then
    echo "would restart $svc"
  else
    systemctl restart "$svc" 2>/dev/null && log "restarted $svc" || log "restart FAILED $svc"
  fi
  fixed=$((fixed + 1))
done

# 一条单元都没看到 = 前缀配错或 systemd 没起来，比「全健康」更值得记一笔
[ "$seen" -eq 0 ] && log "WARN 未匹配到任何单元（prefix=$PREFIX）"

if [ -f "$LOG" ]; then
  n=$(wc -l < "$LOG" 2>/dev/null || echo 0)
  if [ "$n" -gt 2000 ]; then tail -500 "$LOG" > "$LOG.tmp" && mv -f "$LOG.tmp" "$LOG"; fi
fi