#!/usr/bin/env bash
# pnpm install 的 store 自愈包装（K62 后续）
#
# 背景：pnpm store 被并发写坏时 install 会以 `ERR_PNPM_READ_FROM_STORE`
# （`Unexpected end of JSON input`）失败，看起来像业务代码红，实际是缓存坏了。
# 共享 store 会放大这个概率（多个 runner 同时写同一份），所以这里补一层：
# 失败且输出命中 store 损坏特征 → 清空 store（纯缓存，可重建）→ 重试一次。
#
# 用法：pnpm-install-retry.sh [pnpm install 的参数...]
#   bash scripts/ci/pnpm-install-retry.sh --frozen-lockfile
#
# 退出码：仍是 pnpm install 的退出码；重试也只允许一次，避免掩盖真实失败。
set -uo pipefail

ARGS=("$@")
LOG="$(mktemp -t pnpm-install-XXXXXX.log)"
trap 'rm -f "$LOG"' EXIT

run_install() {
  pnpm install "${ARGS[@]}" 2>&1 | tee "$LOG"
  return "${PIPESTATUS[0]}"
}

run_install
rc=$?
if [ "$rc" -eq 0 ]; then
  exit 0
fi

# 只有「store 坏了」这一类才自愈；业务/依赖解析失败必须原样红，不能重试掩盖。
if ! grep -qE 'ERR_PNPM_READ_FROM_STORE|Unexpected end of JSON input|ERR_PNPM_BAD_PM_VERSION|ERR_PNPM_UNEXPECTED_STORE' "$LOG"; then
  echo "[store-selfheal] 失败与 store 无关，按原样返回 rc=$rc" >&2
  exit "$rc"
fi

STORE="$(pnpm store path 2>/dev/null || true)"
echo "[store-selfheal] 检测到 pnpm store 损坏（rc=$rc），store=${STORE:-未知}，清空后重试一次" >&2
if [ -n "$STORE" ] && [ -d "$STORE" ]; then
  rm -rf -- "$STORE" 2>/dev/null || sudo -n rm -rf -- "$STORE" 2>/dev/null || true
fi

run_install
exit $?
