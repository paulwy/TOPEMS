#!/usr/bin/env bash
# runner-safe-restart.sh —— WS 集群上唯一被推荐的 runner 重启入口
#
# 为什么要它：2026-12-18 23:13 有一次对 WS04 九个单元按 01→09 的滚动 restart，
# 把在跑的 job（db-tests 的 baseline 导入完成后）打成 143/Canceled，且事后查不到调用者
# （WSL 内无日志、无 ssh、auditd 未装）。现在：
#   1) 重启前检查单元 cgroup 里是否有 Runner.Worker，有活就直接拒绝（可用 --force 越过）；
#   2) 每次调用都把「谁、从哪、重启了谁、当时在跑什么 job」写进审计日志。
#
# 用法：
#   runner-safe-restart.sh --all              # 本机全部 runner，逐个检查后重启空闲的
#   runner-safe-restart.sh <unit> [<unit>...] # 指定单元（可写短名 01/02/…）
#   runner-safe-restart.sh --all --wait 600   # 忙就等，最多 600 秒
#   runner-safe-restart.sh --all --dry-run    # 只报告，不动手
# 选项：--force 无视在跑 job 强制重启；--wait N 等待空闲；--dry-run 只检查
# 退出码：0 全部成功；3 有单元因在跑 job 被拒；1 有单元重启失败
set -u
PREFIX="actions.runner.paulwy-TOPEMS."
TAG=$(hostname | tr '[:upper:]' '[:lower:]')
AUDIT=/var/log/runner-restart-audit.log

FORCE=0; WAIT=0; DRYRUN=0; ALL=0; UNITS=()
while [ $# -gt 0 ]; do
  case "$1" in
    --all) ALL=1;;
    --force) FORCE=1;;
    --dry-run) DRYRUN=1;;
    --wait) WAIT=${2:-0}; shift;;
    -h|--help) sed -n '2,20p' "$0"; exit 0;;
    *) UNITS+=("$1");;
  esac
  shift
done

audit() { printf '%s\t%s\n' "$(date '+%Y-%m-%dT%H:%M:%S%z')" "$*" >> "$AUDIT"; }

# 调用者溯源：本脚本可能是 shell / 别的脚本 / 另一个 agent 会话的 PowerShell 调起来的
caller_signature() {
  local p=$PPID g="" cmd cwd interop="-"
  cmd=$(tr '\0' ' ' < "/proc/$p/cmdline" 2>/dev/null | cut -c1-160)
  cwd=$(readlink "/proc/$p/cwd" 2>/dev/null)
  grep -qa WSL_INTEROP "/proc/$p/environ" 2>/dev/null && interop="wsl"
  local gp; gp=$(awk '{print $4}' "/proc/$p/stat" 2>/dev/null)
  [ -n "${gp:-}" ] && [ "$gp" -gt 1 ] 2>/dev/null && g=$(tr '\0' ' ' < "/proc/$gp/cmdline" 2>/dev/null | cut -c1-80)
  printf 'caller_pid=%s interop=%s cwd=%s cmd=%s parent=%s' "$p" "$interop" "${cwd:-?}" "${cmd:-?}" "${g:-?}"
}

# 单元 cgroup 里是否有 worker 在跑
unit_busy() {
  local u=$1 pid
  for pid in $(pgrep -f 'Runner\.Worker' 2>/dev/null); do
    grep -qa "$u" "/proc/$pid/cgroup" 2>/dev/null && return 0
  done
  return 1
}

# 日志兜底：worker 进程可能刚起/刚退，最后一条 Running job 之后没有 completed 就算还在跑
log_running() {
  local wd w line
  wd=$(systemctl show -p WorkingDirectory --value "$1" 2>/dev/null)
  [ -z "$wd" ] && return 1
  w=$(ls -t "$wd"/_diag/Runner_*.log 2>/dev/null | head -1)
  [ -z "$w" ] && return 1
  line=$(grep -an 'Running job:' "$w" 2>/dev/null | tail -1 | cut -d: -f1)
  [ -z "$line" ] && return 1
  tail -n +"$line" "$w" 2>/dev/null | grep -qa 'Job .* completed' && return 1
  return 0
}

is_busy() { unit_busy "$1" || log_running "$1"; }

job_name() {
  local u=$1 wd w
  wd=$(systemctl show -p WorkingDirectory --value "$u" 2>/dev/null)
  [ -z "$wd" ] && { echo "-"; return; }
  w=$(ls -t "$wd"/_diag/Runner_*.log 2>/dev/null | head -1)
  [ -z "$w" ] && { echo "-"; return; }
  local j
  j=$(grep -a 'Running job: ' "$w" 2>/dev/null | tail -1 | sed 's/.*Running job: //' | cut -c1-60)
  [ -z "$j" ] && j="-"
  echo "$j"
}

resolve() {  # 短名 01 -> 完整单元名
  local s=$1
  case "$s" in
    actions.runner.*) echo "$s";;
    [0-9]|[0-9][0-9]) echo "${PREFIX}topems-${TAG}-$(printf '%02d' "$s").service";;
    *) echo "${PREFIX}${s}.service";;
  esac
}

if [ "$ALL" = 1 ] || [ ${#UNITS[@]} -eq 0 ]; then
  mapfile -t FOUND < <(systemctl list-unit-files "${PREFIX}topems-${TAG}-*.service" --no-legend 2>/dev/null | awk '{print $1}' | sort)
  if [ ${#FOUND[@]} -eq 0 ]; then echo "本机没有匹配 ${PREFIX}topems-${TAG}-* 的 runner 单元" >&2; exit 1; fi
  UNITS=("${FOUND[@]}")
fi

rc=0
audit "SAFE_RESTART_BEGIN\tunits=${#UNITS[@]}\tforce=$FORCE\twait=$WAIT\tdryrun=$DRYRUN\t$(caller_signature)"
for raw in "${UNITS[@]}"; do
  u=$(resolve "$raw")
  if ! systemctl cat "$u" >/dev/null 2>&1; then
    echo "[跳过] $u 不存在"; audit "MISSING\t$u\t$(caller_signature)"; continue
  fi
  waited=0
  while is_busy "$u"; do
    if [ "$FORCE" = 1 ]; then break; fi
    if [ "$waited" -ge "$WAIT" ]; then
      j=$(job_name "$u")
      echo "[拒绝] $u 正在跑 job（$j），未重启。等它跑完再来，或用 --force。"
      audit "REFUSED_BUSY\t$u\tjob=$j\t$(caller_signature)"
      rc=3; continue 2
    fi
    sleep 10; waited=$((waited+10))
  done
  j=$(job_name "$u")
  if [ "$DRYRUN" = 1 ]; then
    echo "[dry-run] $u 可重启（当前 job=$j）"; audit "DRYRUN_OK\t$u\tjob=$j\t$(caller_signature)"; continue
  fi
  RUNNER_RESTART_OK=1 systemctl restart "$u" >/dev/null 2>&1; s=$?
  sleep 3
  act=$(systemctl is-active "$u" 2>/dev/null)
  if [ "$s" -eq 0 ] && [ "$act" = "active" ]; then
    echo "[完成] $u 已重启（原 job=$j），现 $act"
    audit "RESTARTED\t$u\tjob=$j\tforce=$FORCE\tresult=active\t$(caller_signature)"
  else
    echo "[失败] $u 重启异常 rc=$s state=$act"
    audit "RESTART_FAILED\t$u\tjob=$j\trc=$s\tstate=$act\t$(caller_signature)"
    rc=1
  fi
done
audit "SAFE_RESTART_END\trc=$rc\t$(caller_signature)"
exit $rc
