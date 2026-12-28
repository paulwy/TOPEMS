#!/usr/bin/env bash
# 自托管 runner 在线状态巡检（#1255）。
#
# 背景：runner 的 Listener 会因 SocketException(125) 退出；systemd 单元已配
# Restart=always + StartLimitIntervalSec=0（见 docs/ci/runner-hardening.md），
# 本脚本只负责「发现异常 + 可选远程重启」，不替代 systemd 自愈。
#
# 用法：
#   bash scripts/ci/runner-health-guard.sh                 # 只巡检，掉线即退出 1
#   bash scripts/ci/runner-health-guard.sh --quiet         # 只在异常时输出
#   RUNNER_SSH_HOST=admin@192.168.110.127 \
#     bash scripts/ci/runner-health-guard.sh --restart    # 对离线单元执行 systemctl restart
#
# 依赖：gh（已登录）、ssh（--restart 时需要）。
# 退出码：0 全部 online；1 存在 offline；2 环境不满足（缺 gh / 无 runner 数据）。
set -euo pipefail

REPO="${REPO:-paulwy/TOPEMS}"
QUIET=0
RESTART=0
for arg in "$@"; do
  case "$arg" in
    --quiet) QUIET=1 ;;
    --restart) RESTART=1 ;;
    -h|--help) sed -n '2,16p' "$0"; exit 0 ;;
    *) echo "未知参数: $arg" >&2; exit 2 ;;
  esac
done

command -v gh >/dev/null 2>&1 || { echo "需要 gh CLI" >&2; exit 2; }
command -v jq >/dev/null 2>&1 || { echo "需要 jq" >&2; exit 2; }

json=$(gh api "repos/$REPO/actions/runners?per_page=100" 2>/dev/null) || {
  echo "无法读取 runner 列表（gh 未登录或无权限）" >&2; exit 2;
}

total=$(printf '%s' "$json" | jq '.runners | length')
offline=$(printf '%s' "$json" | jq -r '[.runners[] | select(.status != "online") | .name] | join(" ")')
busy=$(printf '%s' "$json" | jq '[.runners[] | select(.busy == true)] | length')

[ "$QUIET" -eq 1 ] || echo "runner: total=$total busy=$busy offline=[${offline:-none}]"

if [ -z "$offline" ]; then
  exit 0
fi

echo "OFFLINE: $offline" >&2

if [ "$RESTART" -eq 1 ]; then
  host="${RUNNER_SSH_HOST:-}"
  if [ -z "$host" ]; then
    echo "--restart 需要 RUNNER_SSH_HOST（如 admin@192.168.110.127）" >&2
    exit 1
  fi
  for name in $offline; do
    unit="actions.runner.${REPO/\//-}.${name}.service"
    echo "restart $name ..."
    ssh -o BatchMode=yes -o ConnectTimeout=8 "$host" \
      "wsl -d Ubuntu -- bash -lc 'sudo -n /usr/local/bin/runner-safe-restart.sh $unit && systemctl is-active $unit'" || true
  done
fi

exit 1
