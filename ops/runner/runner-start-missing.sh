#!/usr/bin/env bash
# 补启动：把「该在跑却不在跑」的 runner 监听进程拉起来。
#
# 为什么单独一个脚本：宿主上原来的 /opt/gh/keepalive.sh 写死了
#   for i in 1 2 3 4 5 6 7 8
# 而 ws10 已经扩到 12 条 lane（/opt/gh/runner-1..12）。于是 runner-9..12 一旦
# 进程掉光就没人补，现象是「某条 lane 长时间不出队，日志里也没报错」。这与
# runner-health.sh 写死 1..8 是同一类缺陷（见 docs/ci/runner-hardening.md §十），
# 区别在于分工：
#   - 本脚本：systemd 认为单元该活着、但监听进程不在（进程被 OOM/kill 掉）→ 补起；
#   - runner-health.sh：单元 `is-active` 为假（进程退出后 systemd 放弃）→ restart。
# 两者都按「目录/单元实际存在的东西」枚举，不写死数量，新增 lane 自动纳入。
#
# 纪律：只补「没有监听进程」的那些，已经在跑的一律不碰（重启会 SIGTERM 在跑的
# 作业，GitHub 侧记 cancelled，聚合门禁按「过半 cancelled」判红）。
#
# 用法：
#   runner-start-missing.sh [--dry-run]
# 环境变量：
#   RUNNER_ROOT=/opt/gh               runner 安装目录的父目录（内含 runner-N）
#   RUNNER_START_LOG_DIR=/tmp         每个 lane 的 stdout 日志目录
set -uo pipefail

RUNNER_ROOT="${RUNNER_ROOT:-/opt/gh}"
RUNNER_START_LOG_DIR="${RUNNER_START_LOG_DIR:-/tmp}"
DRY_RUN=0
[ "${1:-}" = "--dry-run" ] && DRY_RUN=1

started=0
missing=0

shopt -s nullglob
for dir in "$RUNNER_ROOT"/runner-*; do
  [ -d "$dir" ] || continue
  name=${dir##*/runner-}
  # 匹配该 lane 自己的监听进程。`runner-1/bin/...` 不会误匹配 runner-10..12，
  # 因为整段路径都参与匹配。
  if pgrep -f "runner-${name}/bin/Runner.Listener" >/dev/null 2>&1; then
    continue
  fi
  missing=$((missing + 1))
  if [ "$DRY_RUN" -eq 1 ]; then
    echo "[dry-run] would start runner-${name} (${dir})"
    continue
  fi
  if [ ! -x "$dir/run.sh" ]; then
    echo "[warn] runner-${name}: 缺可执行的 run.sh，跳过" >&2
    continue
  fi
  # setsid + nohup：脱离当前会话，避免会话回收时被一起 SIGTERM（§七 那个坑）。
  ( cd "$dir" && setsid nohup ./run.sh >>"${RUNNER_START_LOG_DIR}/runner-${name}.log" 2>&1 </dev/null & )
  echo "[start] runner-${name}"
  started=$((started + 1))
done

if [ "$DRY_RUN" -eq 1 ]; then
  echo "[dry-run] ${missing} 条缺监听进程"
elif [ "$started" -eq 0 ]; then
  echo "[ok] 全部 lane 都有监听进程，未做改动"
fi
exit 0