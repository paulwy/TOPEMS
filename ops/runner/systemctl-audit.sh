#!/bin/bash
# systemctl 审计 + 闸门包装层（v2，2026-12-27 纳入 systemd-manifest 管理）。
#
# 背景：WS04 上 2026-12-18 23:13 有一次对九个 runner 单元的滚动重启，把在跑的 job 打成
# 143/Canceled，事后查不到调用者（WSL 内无日志、无 ssh、auditd 未装、systemd journal
# 不记录调用者、system bus 策略禁止 eavesdrop 监听）。
#
# 本包装做两件事，然后原样 exec 真身（不改变行为与退出码）：
#   1) 审计：所有改状态的动词（含 daemon-reload / daemon-reexec / set-property）把
#      「谁、从哪、什么命令」落盘，不再只盯 runner/topems/sccache —— 2026-12-27 复盘
#      10:51–10:59 那批 timer 起停时发现，非白名单单元的动作根本没留痕，等于盲区；
#   2) 硬拦：runner 单元的 restart 类动词（restart/try-restart/reload-or-restart/kill）
#      一律拒绝，唯一入口是 /usr/local/bin/runner-safe-restart.sh（它会先查有没有在跑的
#      job，并通过 RUNNER_RESTART_OK=1 放行到这里）。start/stop/enable/disable 不拦，但记审计。
#
# 安装/自愈：/usr/local/bin/systemctl-audit-install.sh（本文件由 systemd-manifest 管，
#   apt 升级 systemd 会把 /usr/bin/systemctl 换成真身 → drift 立刻变红，跑安装脚本即恢复）
# 日志：/var/log/runner-restart-audit.log（超过 5MB 自动截尾到最近 20000 行）
# 还原：cp -a /usr/bin/systemctl.real /usr/bin/systemctl
REAL=/usr/bin/systemctl.real
LOG=/var/log/runner-restart-audit.log

verb=${1:-}
case "$verb" in
  start|stop|restart|try-restart|reload-or-restart|reload-or-try-restart|kill|mask|unmask|enable|disable|reenable|preset|link|unlink|reset-failed|set-property|daemon-reload|daemon-reexec) ;;
  *) exec "$REAL" "$@" ;;
esac

# 真身不在就别 exec 自己（会无限递归），直接报错退出
if [ ! -x "$REAL" ]; then
  echo "systemctl-audit: 缺少真身 $REAL，拒绝继续（请跑 systemctl-audit-install.sh）" >&2
  exit 5
fi

p=$PPID
cmd=$(tr '\0\n\t' '   ' < "/proc/$p/cmdline" 2>/dev/null | cut -c1-200)
cwd=$(readlink "/proc/$p/cwd" 2>/dev/null)
if grep -qa WSL_INTEROP "/proc/$p/environ" 2>/dev/null; then interop=wsl; else interop=-; fi
gp=$(awk '{print $4}' "/proc/$p/stat" 2>/dev/null)
if [ -n "${gp:-}" ] && [ "$gp" -gt 1 ] 2>/dev/null; then
  gcmd=$(tr '\0\n\t' '   ' < "/proc/$gp/cmdline" 2>/dev/null | cut -c1-120)
else
  gcmd=-
fi
printf '%s\tuid=%s\tinterop=%s\tppid=%s\tcwd=%s\tcaller=%s\tparent=%s\targs=%s\n' \
  "$(date '+%Y-%m-%dT%H:%M:%S%z')" "$EUID" "$interop" "$p" "${cwd:-?}" "${cmd:-?}" "${gcmd:--}" "$*" \
  >> "$LOG" 2>/dev/null

# 硬拦：runner 单元的 restart 类操作，只放行闸门
case " $* " in
  *actions.runner.*)
    case "$verb" in
      restart|try-restart|reload-or-restart|reload-or-try-restart|kill)
        if [ "${RUNNER_RESTART_OK:-0}" != "1" ]; then
          printf '%s\tREFUSED_DIRECT\t%s\tinterop=%s\tcaller=%s\tcwd=%s\n' \
            "$(date '+%Y-%m-%dT%H:%M:%S%z')" "$*" "$interop" "${cmd:-?}" "${cwd:-?}" >> "$LOG" 2>/dev/null
          {
            echo "拒绝：runner 单元不允许直接 $verb。"
            echo "  请用 /usr/local/bin/runner-safe-restart.sh <unit|--all>（会先检查有没有在跑的 job）"
            echo "  确实要强行越过：RUNNER_RESTART_OK=1 systemctl $*"
          } >&2
          exit 4
        fi;;
    esac;;
esac

# 日志滚动：>5MB 截尾（审计写盘不能无限涨，也不能拖慢每次 systemctl）
if [ -f "$LOG" ]; then
  sz=$(stat -c %s "$LOG" 2>/dev/null || echo 0)
  if [ "${sz:-0}" -gt 5242880 ]; then
    tail -n 20000 "$LOG" > "$LOG.tmp" 2>/dev/null && mv -f "$LOG.tmp" "$LOG"
  fi
fi

exec "$REAL" "$@"
