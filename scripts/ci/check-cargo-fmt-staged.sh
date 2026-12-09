#!/usr/bin/env bash
# =============================================================================
# [Gate CARGO-FMT-STAGED] pre-commit 逐文件 rustfmt 硬门禁
#
# 为什么在 pre-commit 再拦一次
# -------------------------
# pre-push 的 `cargo-fmt-check`（run-cargo-changed.sh fmt）已经是硬门禁，但它
# 只在 push 时按 crate 检查：一批 nullable 收口用 `--no-verify` 推入时整条链路
# 被绕过，格式违规沉淀进 main（#1091/#1095 两轮才收口完）。fmt 是纯排版问题，
# 让它在提交时以「秒级、逐文件」的价格被拦下，比 push 时按 crate 全扫再返工便宜。
#
# 判据与 `cargo fmt --check -p <crate>` 完全同源：同一个 rustfmt 二进制、同一
# 个 edition（读 Cargo.toml 的 `[workspace.package] edition`）、同一份配置
# （仓库根无 rustfmt.toml 时即 rustfmt 默认）。所以这里红 == push 那条也会红，
# 不会出现「commit 拦了但 push 放行」的口径分叉。
#
# 只查暂存（git diff --cached），不碰工作区未暂存内容；无 .rs 变更直接 SKIP。
#
# 用法：
#   bash scripts/ci/check-cargo-fmt-staged.sh              # 门禁
#   bash scripts/ci/check-cargo-fmt-staged.sh --selftest   # 自证（假 git + 假 rustfmt）
#
# 退出码：0 合规或不涉及 .rs / 1 有违规 / 2 环境错误（rustfmt 缺失、edition 读不到）
# =============================================================================
set -u

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
RUSTFMT_BIN="${RUSTFMT_BIN:-rustfmt}"
CARGO_MANIFEST="${CARGO_MANIFEST:-$ROOT/Cargo.toml}"

log_info() { printf '\033[36m[Gate CARGO-FMT-STAGED] %s\033[0m\n' "$*"; }
log_err() { printf '\033[31m[Gate CARGO-FMT-STAGED] %s\033[0m\n' "$*" >&2; }
log_ok() { printf '\033[32m[Gate CARGO-FMT-STAGED] %s\033[0m\n' "$*"; }

# 读 workspace edition：cargo fmt 用各 crate 的 edition，这里只允许全 workspace 同值；
# 出现分叉就 fail-closed（不要猜，猜错就是误报或漏报）。
read_edition() {
  sed -n '/^\[workspace\.package\]/,/^\[/p' "$CARGO_MANIFEST" 2>/dev/null \
    | sed -nE 's/^[[:space:]]*edition[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' \
    | head -1
}

selftest() {
  local fails=0 rc out
  tmp="$(mktemp -d "${TMPDIR:-/tmp}/topems_fmt_staged.XXXXXX")" || exit 2
  trap 'rm -rf "$tmp"' EXIT
  mkdir -p "$tmp/bin"

  cat >"$tmp/bin/git" <<'EOS'
#!/usr/bin/env bash
if [ "${1:-}" = "diff" ] && [ "${2:-}" = "--cached" ]; then
  printf '%s\n' "${FAKE_STAGED:-}"
  exit 0
fi
exit 1
EOS
  cat >"$tmp/bin/rustfmt" <<'EOS'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"${FAKE_RUSTFMT_LOG:-/dev/null}"
for f in "$@"; do :; done
exit "${FAKE_RUSTFMT_RC:-0}"
EOS
  chmod +x "$tmp/bin/git" "$tmp/bin/rustfmt"

  run_self() {
    local staged="$1" fmt_rc="$2"
    : >"$tmp/fmt.log"
    out="$( cd "$ROOT" && FAKE_STAGED="$staged" FAKE_RUSTFMT_RC="$fmt_rc" \
      FAKE_RUSTFMT_LOG="$tmp/fmt.log" PATH="$tmp/bin:$PATH" \
      "${BASH:-bash}" "$0" 2>&1 )"
    rc=$?
  }

  assert() {
    local desc="$1" want="$2" got="$3" extra="${4:-}"
    if [ "$got" -eq "$want" ] && { [ -z "$extra" ] || grep -q -- "$extra" <<<"$out"; }; then
      printf '  ok   %s（rc=%s）\n' "$desc" "$got"
    else
      printf '  FAIL %s（期望 rc=%s%s，实际 rc=%s）\n' "$desc" "$want" "${extra:+ 且输出含 $extra}" "$got"
      fails=$((fails + 1))
    fi
  }

  run_self "" 0
  assert "无暂存 .rs → SKIP" 0 "$rc" "SKIP"

  run_self "svc/scm/src/main.rs" 0
  assert "暂存 .rs 合规 → 放行" 0 "$rc" ""
  if grep -q -- "--edition" "$tmp/fmt.log"; then
    printf '  ok   rustfmt 收到 --edition（与 cargo fmt 同口径）\n'
  else
    printf '  FAIL rustfmt 未收到 --edition（实际参数：%s）\n' "$(tr '\n' ' ' <"$tmp/fmt.log")"
    fails=$((fails + 1))
  fi

  run_self "svc/scm/src/main.rs" 1
  assert "暂存 .rs 违规 → 硬拦" 1 "$rc" "svc/scm/src/main.rs"

  printf ''
  if [ "$fails" -ne 0 ]; then
    printf 'SELFTEST FAIL（%s 项）\n' "$fails"
    return 1
  fi
  printf 'SELFTEST PASS（无 .rs SKIP / 合规放行 / 违规硬拦 / edition 传递）\n'
  return 0
}

if [ "${1:-}" = "--selftest" ]; then
  selftest
  exit $?
fi

if ! command -v "$RUSTFMT_BIN" >/dev/null 2>&1; then
  log_err "FAIL：找不到 rustfmt（${RUSTFMT_BIN}）。本仓库 Rust 由 rust-toolchain.toml 锁定，请用 rustup 的 nightly-2026-07-01。"
  exit 2
fi

EDITION="$(read_edition)"
if [ -z "$EDITION" ]; then
  log_err "FAIL：读不到 $CARGO_MANIFEST 的 [workspace.package] edition，无法保证与 cargo fmt 同口径。"
  exit 2
fi

FILES="$(cd "$ROOT" && git diff --cached --name-only --diff-filter=ACMR -- '*.rs')" || {
  log_err "FAIL：git diff --cached 失败，无法确定暂存范围。"
  exit 2
}

if [ -z "$FILES" ]; then
  log_info "SKIP：本次暂存无 .rs 变更"
  exit 0
fi

VIOLATIONS=""
DIFF_LOG="$(mktemp "${TMPDIR:-/tmp}/topems_fmt_staged_diff.XXXXXX")" || exit 2
trap 'rm -f "$DIFF_LOG"' EXIT
while IFS= read -r f; do
  [ -n "$f" ] || continue
  [ -f "$ROOT/$f" ] || continue
  # 每文件只跑一次 rustfmt：失败时把该次输出留到 DIFF_LOG，避免为了打印再跑第二遍。
  if ! ( cd "$ROOT" && "$RUSTFMT_BIN" --edition "$EDITION" --check "$f" ) >"$DIFF_LOG" 2>&1; then
    VIOLATIONS="$VIOLATIONS $f"
    cat "$DIFF_LOG" >&2
  fi
done <<<"$FILES"

if [ -z "$VIOLATIONS" ]; then
  log_ok "PASS：暂存 .rs 全部符合 rustfmt（edition ${EDITION}）"
  exit 0
fi

log_err "FAIL：以下暂存文件格式不合规（判据与 cargo fmt --check -p <crate> 相同）："
for f in $VIOLATIONS; do
  log_err "  - $f"
done
log_err "修法：cargo fmt --all 后重新 git add（或对单个文件 rustfmt --edition $EDITION <file>）。"
log_err "本门禁是硬门禁：不修就挡在 commit，不再留到 push / CI 才返工。"
exit 1
