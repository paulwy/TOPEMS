#!/usr/bin/env bash
# 给 lefthook 钩子套一层「有界失败」的入口：超时就判未验证，不留孤儿 runner。
#
# 背景（2026-12-29 定性）：本机（air）上 `lefthook run pre-commit` 会父子互等
# （父等 kqueue、子等 pipe），进程活 6 小时不退出、日志 mtime 停住；同一批改动的
# 手动等价门禁却都是秒级全绿。根因在 runner 内部，外部只能截断、不能诊断，
# 所以唯一可靠的兜底是硬超时。定性记录见 docs/ci/lefthook-hang-diagnosis-20261229.md。
#
# 用法：
#   bash scripts/dev/hooks.sh pre-commit                 # 跑 pre-commit
#   bash scripts/dev/hooks.sh pre-push origin <url>      # 跑 pre-push（钩子实参原样透传）
#   HOOKS_TIMEOUT=300 bash scripts/dev/hooks.sh pre-push # 改超时（默认 900s）
#
# 退出码语义（务必照此读）：
#   0   门禁通过
#   124 超时 —— 判为「未验证」，不是通过。按 docs 里的等价门禁清单手动补跑并留证据
#   其他 lefthook 原退出码（门禁真红）
#
# 本脚本不改任何钩子判据，只负责：超时截断、清进程组、回放日志尾部。
set -uo pipefail

usage() {
  cat <<'TXT'
用法：
  bash scripts/dev/hooks.sh <hook> [lefthook run 的其余参数]
例：
  bash scripts/dev/hooks.sh pre-commit
  bash scripts/dev/hooks.sh pre-push origin git@github.com:paulwy/TOPEMS.git
环境变量：
  HOOKS_TIMEOUT  超时秒数，默认 900
  HOOKS_LOG_DIR  日志目录，默认 /tmp
退出码：
  0 通过 / 124 超时未验证 / 其他=lefthook 原码
TXT
}

hook="${1:-}"
if [ -z "$hook" ] || [ "$hook" = "-h" ] || [ "$hook" = "--help" ]; then
  usage
  exit 0
fi
shift

case "$hook" in
  pre-commit|pre-push|commit-msg|post-merge) ;;
  *)
    printf '[hooks] 未知 hook：%s（只接受 pre-commit / pre-push / commit-msg / post-merge）\n' "$hook" >&2
    exit 2
    ;;
esac

timeout="${HOOKS_TIMEOUT:-900}"
case "$timeout" in
  ''|*[!0-9]*)
    printf '[hooks] HOOKS_TIMEOUT 必须是正整数秒，当前为 %s\n' "$timeout" >&2
    exit 2
    ;;
esac

log_dir="${HOOKS_LOG_DIR:-/tmp}"
log="$log_dir/hooks-$hook-$(date +%Y%m%d-%H%M%S).log"
mkdir -p "$log_dir" 2>/dev/null || true

ROOT="$(git rev-parse --show-toplevel 2>/dev/null)" || {
  printf '[hooks] 不在 git 仓库里，无法定位 lefthook.yml\n' >&2
  exit 2
}
cd "$ROOT" || exit 2

command -v lefthook >/dev/null 2>&1 || {
  printf '[hooks] 未找到 lefthook，无法跑钩子；请先 lefthook install 或 brew install lefthook\n' >&2
  exit 2
}

# 起 lefthook，用主 shell 轮询看门：到点整组清掉再收尸。
# 不用「另起 watchdog 子 shell + 事后 kill 它」的写法——2026-12-30 实测，
# watchdog 里的 sleep 在部分壳层里收不干净，会把脚本自己多拖一个超时周期。
lefthook run "$hook" "$@" >"$log" 2>&1 </dev/null &
pid=$!

timed_out=0
elapsed=0
while kill -0 "$pid" 2>/dev/null; do
  sleep 1
  elapsed=$((elapsed + 1))
  if [ "$elapsed" -ge "$timeout" ]; then
    timed_out=1
    pkill -f "lefthook run $hook" >/dev/null 2>&1
    sleep 2
    pkill -9 -f "lefthook run $hook" >/dev/null 2>&1
    break
  fi
done

wait "$pid" 2>/dev/null
rc=$?
[ "$timed_out" = "1" ] && rc=124

if [ "$timed_out" = "1" ]; then
  printf '\033[31m[hooks] 超时 %ss，判为未验证（不是通过）\033[0m\n' "$timeout"
  printf '[hooks] 日志：%s\n' "$log"
  printf '[hooks] 按 docs/developer/lefthook-guide.md 的等价门禁清单手动补跑并留证据\n'
  tail -30 "$log" 2>/dev/null
  exit 124
fi

if [ "$rc" -ne 0 ]; then
  printf '\033[31m[hooks] %s 失败（rc=%s）\033[0m\n' "$hook" "$rc"
  printf '[hooks] 日志：%s\n' "$log"
  tail -30 "$log" 2>/dev/null
  exit "$rc"
fi

printf '\033[32m[hooks] %s 通过\033[0m（日志：%s）\n' "$hook" "$log"
exit 0
