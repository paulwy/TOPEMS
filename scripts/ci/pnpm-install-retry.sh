#!/usr/bin/env bash
# pnpm install 的 store 自愈包装（K62 后续）
#
# 背景：pnpm store 被并发写坏时 install 会以 `ERR_PNPM_READ_FROM_STORE`
# （`Unexpected end of JSON input`）失败，看起来像业务代码红，实际是缓存坏了。
# 共享 store 会放大这个概率（多个 runner 同时写同一份），所以这里补一层：
# 失败且输出命中 store 损坏特征 → 降级到 per-runner 私有 store → 重试一次。
#
# 不再「清空共享 store」（2027-01-01 修正）：同一宿主会并行跑多个前端 job
# （实测 WS10 上 ws10-09/13/14 同时在 install），`rm -rf $STORE` 会把别的 job
# 正在 copyfile 的 blob 抽走，对方拿到 `ERR_PNPM_ENOENT: … copyfile
# '/opt/gh/pnpm-store/v3/files/…'` 被判红——一次自愈变成别人的故障（job
# 164551228243 即此例，且它自己又被误判成「与 store 无关」）。隔离到私有 store
# 才是「只影响自己」。
#
# 第二种失败：共享 store 目录不可写（跨机属主不一致，例如 /opt/gh/pnpm-store
# 属 root:root 而 job 以 tykj 跑）→ 同样降级到 runner 私有
# store（$RUNNER_TEMP/pnpm-store）重试一次，让环境问题不再把业务 PR 判红。
#
# 用法：pnpm-install-retry.sh [pnpm install 的参数...]
#   bash scripts/ci/pnpm-install-retry.sh --frozen-lockfile
#   bash scripts/ci/pnpm-install-retry.sh --selftest   # Gate ST 自证
#
# 退出码：仍是 pnpm install 的退出码；重试也只允许一次，避免掩盖真实失败。
set -uo pipefail

# ── 自证（scripts/ci/run-gate-selftests.sh 调用）────────────────────────────
# 用假 pnpm 造五条支路，验「该重试的会重试、不该重试的不会被重试掩盖」：
#   A) 首次报 ERR_PNPM_READ_FROM_STORE → 降级私有 store 后第二次成功 → rc=0
#   B) 业务错误（TS2307）             → 不重试，rc=1 原样返回
#   C) 共享 store 不可写（EACCES）     → 降级私有 store 后第二次成功 → rc=0
#   D) 共享 store 的 blob 缺失（ERR_PNPM_ENOENT 且带 pnpm-store 路径）→ 同上重试
#   E) 与 store 无关的 ENOENT（缺 package.json）→ 不重试，rc=1 原样返回
if [ "${1:-}" = "--selftest" ]; then
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  self="$(cd "$(dirname "$0")" && pwd)/$(basename "$0")"
  mkdir -p "$tmp/bin" "$tmp/store"
  cat > "$tmp/bin/pnpm" <<'FAKE'
#!/usr/bin/env bash
st="${FAKE_PNPM_STATE:?}"
if [ "${1:-}" = "store" ]; then printf '%s\n' "${FAKE_PNPM_STORE:-/nonexistent-store}"; exit 0; fi
n=$(( $(cat "$st/calls" 2>/dev/null || echo 0) + 1 ))
printf '%s\n' "$n" > "$st/calls"
case "$(cat "$st/mode" 2>/dev/null || echo ok)" in
  store)  # 第 1 次坏；降级私有 store 后（第 2 次）恢复
    if [ "$n" -le 1 ]; then
      echo " ERR_PNPM_READ_FROM_STORE  Unexpected end of JSON input" >&2; exit 1
    fi
    echo "deps ok"; exit 0 ;;
  enoent) # 共享 store 的 blob 被抽走（同宿主并行 job 互踩），降级私有 store 后恢复
    if [ "$n" -le 1 ]; then
      echo " ERR_PNPM_ENOENT  ENOENT: no such file or directory, copyfile '/opt/gh/pnpm-store/v3/files/4b/blob' -> '/w/node_modules/.pnpm/x/esm/CSSTransition.js'" >&2; exit 1
    fi
    echo "deps ok"; exit 0 ;;
  enoentbiz) # 与 store 无关的 ENOENT（缺 package.json）→ 必须原样红
    echo " ERR_PNPM_ENOENT  ENOENT: no such file or directory, open '/w/packages/x/package.json'" >&2; exit 1 ;;
  perm)   # 第 1 次不可写；降级到私有 store 后（第 2 次）恢复
    if [ "$n" -le 1 ]; then
      echo "pnpm: EACCES: permission denied, mkdir '/opt/gh/pnpm-store/v3'" >&2; exit 243
    fi
    echo "deps ok store=${npm_config_store_dir:-unset}"; exit 0 ;;
  biz)
    echo "src/x.ts(1,1): error TS2307: Cannot find module 'y'" >&2; exit 1 ;;
esac
echo "deps ok"; exit 0
FAKE
  chmod +x "$tmp/bin/pnpm"
  fails=0

  mkdir -p "$tmp/st1"; echo store > "$tmp/st1/mode"
  out=$(PATH="$tmp/bin:$PATH" FAKE_PNPM_STATE="$tmp/st1" FAKE_PNPM_STORE="$tmp/store" \
        bash "$self" --frozen-lockfile 2>&1); rc=$?
  calls=$(cat "$tmp/st1/calls" 2>/dev/null || echo 0)
  if [ "$rc" -eq 0 ] && [ "$calls" -eq 2 ] && grep -q '降级到 per-runner 私有 store' <<<"$out"; then
    echo "[selftest] 探针A 坏 store → 降级私有 store 重试一次后成功 rc=0 calls=2 ✓"
  else
    echo "[selftest] 探针A 失败 rc=$rc calls=$calls" >&2; printf '%s\n' "$out" | tail -5 >&2
    fails=$((fails + 1))
  fi

  mkdir -p "$tmp/st2"; echo biz > "$tmp/st2/mode"
  out=$(PATH="$tmp/bin:$PATH" FAKE_PNPM_STATE="$tmp/st2" FAKE_PNPM_STORE="$tmp/store" \
        bash "$self" --frozen-lockfile 2>&1); rc=$?
  calls=$(cat "$tmp/st2/calls" 2>/dev/null || echo 0)
  if [ "$rc" -eq 1 ] && [ "$calls" -eq 1 ] && grep -q '与 store 无关' <<<"$out"; then
    echo "[selftest] 探针B 业务红（TS2307）→ 不重试、原样 rc=1 calls=1 ✓"
  else
    echo "[selftest] 探针B 失败 rc=$rc calls=$calls" >&2; printf '%s\n' "$out" | tail -5 >&2
    fails=$((fails + 1))
  fi

  mkdir -p "$tmp/st3" "$tmp/runner-temp"; echo perm > "$tmp/st3/mode"
  out=$(PATH="$tmp/bin:$PATH" FAKE_PNPM_STATE="$tmp/st3" FAKE_PNPM_STORE="$tmp/store" \
        RUNNER_TEMP="$tmp/runner-temp" \
        bash "$self" --frozen-lockfile 2>&1); rc=$?
  calls=$(cat "$tmp/st3/calls" 2>/dev/null || echo 0)
  if [ "$rc" -eq 0 ] && [ "$calls" -eq 2 ] \
     && grep -q '共享 store 不可写' <<<"$out" \
     && grep -q "store=$tmp/runner-temp/pnpm-store" <<<"$out"; then
    echo "[selftest] 探针C 共享 store 不可写（EACCES）→ 降级私有 store 重试成功 rc=0 calls=2 ✓"
  else
    echo "[selftest] 探针C 失败 rc=$rc calls=$calls" >&2; printf '%s\n' "$out" | tail -5 >&2
    fails=$((fails + 1))
  fi

  mkdir -p "$tmp/st4" "$tmp/runner-temp4"; echo enoent > "$tmp/st4/mode"
  out=$(PATH="$tmp/bin:$PATH" FAKE_PNPM_STATE="$tmp/st4" FAKE_PNPM_STORE="$tmp/store" \
        RUNNER_TEMP="$tmp/runner-temp4" \
        bash "$self" --frozen-lockfile 2>&1); rc=$?
  calls=$(cat "$tmp/st4/calls" 2>/dev/null || echo 0)
  if [ "$rc" -eq 0 ] && [ "$calls" -eq 2 ] \
     && grep -q 'blob 缺失' <<<"$out" \
     && grep -q "store=$tmp/runner-temp4/pnpm-store" <<<"$out"; then
    echo "[selftest] 探针D 共享 store blob 缺失（ERR_PNPM_ENOENT）→ 降级私有 store 重试成功 rc=0 calls=2 ✓"
  else
    echo "[selftest] 探针D 失败 rc=$rc calls=$calls" >&2; printf '%s\n' "$out" | tail -5 >&2
    fails=$((fails + 1))
  fi

  mkdir -p "$tmp/st5"; echo enoentbiz > "$tmp/st5/mode"
  out=$(PATH="$tmp/bin:$PATH" FAKE_PNPM_STATE="$tmp/st5" FAKE_PNPM_STORE="$tmp/store" \
        bash "$self" --frozen-lockfile 2>&1); rc=$?
  calls=$(cat "$tmp/st5/calls" 2>/dev/null || echo 0)
  if [ "$rc" -eq 1 ] && [ "$calls" -eq 1 ] && grep -q '与 store 无关' <<<"$out"; then
    echo "[selftest] 探针E 与 store 无关的 ENOENT（缺 package.json）→ 不重试、原样 rc=1 calls=1 ✓"
  else
    echo "[selftest] 探针E 失败 rc=$rc calls=$calls" >&2; printf '%s\n' "$out" | tail -5 >&2
    fails=$((fails + 1))
  fi

  mkdir -p "$tmp/st6"; echo ok > "$tmp/st6/mode"
  out=$(PATH="$tmp/bin:$PATH" FAKE_PNPM_STATE="$tmp/st6" FAKE_PNPM_STORE="$tmp/store" \
        bash "$self" 2>&1); rc=$?
  calls=$(cat "$tmp/st6/calls" 2>/dev/null || echo 0)
  if [ "$rc" -eq 0 ] && [ "$calls" -eq 1 ] && ! grep -q 'unbound variable' <<<"$out"; then
    echo "[selftest] 探针F 不带参数调用（bash 3.2 + set -u 空数组）→ rc=0 calls=1 ✓"
  else
    echo "[selftest] 探针F 失败 rc=$rc calls=$calls" >&2; printf '%s\n' "$out" | tail -5 >&2
    fails=$((fails + 1))
  fi

  [ "$fails" -eq 0 ] && echo "[selftest] 判红双向验证通过（该自愈的绿、不该自愈的红）"
  exit "$([ "$fails" -eq 0 ] && echo 0 || echo 1)"
fi

ARGS=("$@")
LOG="$(mktemp -t pnpm-install-XXXXXX.log)"
trap 'rm -f "$LOG"' EXIT

run_install() {
  # bash 3.2（macOS 自带 /bin/bash）在 `set -u` 下展开空数组会直接报
  # `ARGS[@]: unbound variable`，而多数调用点（Desktop Build 等）本来就不带参数，
  # 于是 pnpm 还没跑就红（job 164580932568）。空/非空分开写，两种 bash 都安全。
  if [ "${#ARGS[@]}" -gt 0 ]; then
    pnpm install "${ARGS[@]}" 2>&1 | tee "$LOG"
  else
    pnpm install 2>&1 | tee "$LOG"
  fi
  return "${PIPESTATUS[0]}"
}

run_install
rc=$?
if [ "$rc" -eq 0 ]; then
  exit 0
fi

# 判据必须窄：只有「确实是 store 的问题」才重试，业务/依赖解析失败原样红，不能重试掩盖。
#   ① 共享 store 不可写（权限/只读）        ③ store 内容损坏（READ_FROM_STORE 等）
#   ② 共享 store 的 blob 缺失（ENOENT+store 路径，同宿主并行 install 互踩/被清理）
REASON=""
if grep -qE 'EACCES|EPERM|EROFS|read-only file system' "$LOG" && grep -q 'pnpm-store' "$LOG"; then
  REASON="共享 store 不可写"
elif grep -qE 'ERR_PNPM_READ_FROM_STORE|Unexpected end of JSON input|ERR_PNPM_BAD_PM_VERSION|ERR_PNPM_UNEXPECTED_STORE' "$LOG"; then
  REASON="pnpm store 内容损坏"
elif grep -q 'ERR_PNPM_ENOENT' "$LOG" && grep -q 'pnpm-store' "$LOG"; then
  REASON="共享 store 的 blob 缺失（同宿主并行 install 互踩或被清理）"
fi

if [ -z "$REASON" ]; then
  echo "[store-selfheal] 失败与 store 无关，按原样返回 rc=$rc" >&2
  exit "$rc"
fi

# 只隔离自己：绝不 rm -rf 宿主共享 store —— 同宿主并行 job 会因此拿到
# ERR_PNPM_ENOENT（copyfile 的 blob 被抽走），一次自愈变成别人的故障。
PRIV="${RUNNER_TEMP:-/tmp}/pnpm-store"
echo "[store-selfheal] ${REASON}（rc=${rc}），降级到 per-runner 私有 store=$PRIV 重试一次（不动共享 store）" >&2
mkdir -p "$PRIV" 2>/dev/null || true
export npm_config_store_dir="$PRIV"

run_install
rc2=$?
[ "$rc2" -eq 0 ] && echo "[store-selfheal] 降级后成功（共享 store 需另行修：${REASON}）" >&2
exit "$rc2"
