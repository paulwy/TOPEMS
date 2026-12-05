#!/bin/bash
# =====================================================================
# release-lock.sh — 单机发布互斥锁（install-release / switch-db-env 共用）
# =====================================================================
# 背景（2026-12-05）：同一个 launchd 单元 com.topems.server 与同一个
# bin/topems-server 会被多个入口同时写——本地部署脚本、并行 agent 会话、
# 环境切换脚本。两次替换交错会互相覆盖二进制，也会让回滚锚点 .prev 失去意义。
# 该锁把这些入口串起来：拿不到锁就退出，不排队、不重试。
#
# 用法（调用方必须把自己的 PID 传进来，锁由调用方持有，不由本脚本持有）：
#   bash release-lock.sh acquire "<入口名/原因>" --pid "$BASHPID" || exit 3
#   trap 'bash release-lock.sh release --pid "'"$BASHPID"'"' EXIT
#
#   release-lock.sh status            # 打印持有者；空闲 exit 0，占用 exit 3
#
# 陈旧锁回收：持有进程已不存在，或锁目录 mtime 超过 TOPEMS_LOCK_TTL_MIN（默认 60）
# 分钟，视为陈旧并回收——避免一次崩溃把后续发布永久挡住。
# =====================================================================
set -euo pipefail

LOCK_DIR="${TOPEMS_RELEASE_LOCK_DIR:-$HOME/.topems-release.lock}"
TTL_MIN="${TOPEMS_LOCK_TTL_MIN:-60}"

cmd="${1:-}"
shift || true
reason=""
owner_pid=""
force=0
while [ $# -gt 0 ]; do
  case "$1" in
    --pid) owner_pid="${2:-}"; shift 2 || shift ;;
    --force) force=1; shift ;;
    *) [ -z "$reason" ] && reason="$1"; shift ;;
  esac
done

holder_field() { sed -n "s/^$1=//p" "$LOCK_DIR/owner" 2>/dev/null | head -1; }

is_stale() {
  local pid started now age_min
  pid="$(holder_field pid)"
  [ -n "$pid" ] || return 0
  if kill -0 "$pid" 2>/dev/null; then
    now="$(date +%s)"
    started="$(holder_field started)"
    [ -n "$started" ] || return 0
    age_min=$(( (now - started) / 60 ))
    [ "$age_min" -ge "$TTL_MIN" ]
    return $?
  fi
  return 0
}

case "$cmd" in
  acquire)
    [ -n "$owner_pid" ] || owner_pid="$PPID"
    reason="${reason:-unspecified}"
    if mkdir "$LOCK_DIR" 2>/dev/null; then
      {
        echo "pid=$owner_pid"
        echo "started=$(date +%s)"
        echo "host=$(hostname -s)"
        echo "reason=$reason"
      } > "$LOCK_DIR/owner"
      echo "lock acquired: $reason (pid $owner_pid)"
      exit 0
    fi
    if is_stale; then
      echo "stale lock detected (pid $(holder_field pid || true), reason $(holder_field reason || true)), reclaiming" >&2
      rm -rf "$LOCK_DIR"
      exec "$0" acquire "$reason" --pid "$owner_pid"
    fi
    echo "lock busy: pid=$(holder_field pid || true) reason=$(holder_field reason || true) since=$(holder_field started || true)" >&2
    exit 3
    ;;
  release)
    [ -n "$owner_pid" ] || owner_pid="$PPID"
    [ -d "$LOCK_DIR" ] || exit 0
    if [ "$(holder_field pid)" = "$owner_pid" ] || [ "$force" -eq 1 ]; then
      rm -rf "$LOCK_DIR"
      echo "lock released"
    else
      echo "lock held by pid=$(holder_field pid || true); not releasing" >&2
      exit 3
    fi
    ;;
  status)
    if [ -d "$LOCK_DIR" ]; then
      echo "busy: pid=$(holder_field pid || true) reason=$(holder_field reason || true)"
      exit 3
    fi
    echo "free"
    ;;
  *)
    echo "用法: $0 acquire <reason> [--pid N] | release [--pid N] [--force] | status" >&2
    exit 2
    ;;
esac
