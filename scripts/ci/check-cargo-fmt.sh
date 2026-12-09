#!/usr/bin/env bash
# =============================================================================
# cargo fmt 门禁（全仓，手动复核 / 兜底口径）
#
# [2026-12-06] push 链路已改增量：lefthook `cargo-fmt-check` 现调用
#   run-cargo-changed.sh fmt（无 .rs 变更跳过，变更 crate 增量 -p 检查）。
#   本脚本保留为全仓 `cargo fmt --all --check` 手动复核与归属上报入口，
#   全仓兜底由 CI rust-lint job 承担；不再作为 pre-push 拦截链路。
#
# 判红口径与 `cargo fmt --all --check` 完全一致：这里不改变任何结论，
# 只改变「红的时候说什么」。153 处违规时原始输出是几百行 `Diff in <path>:<line>`，
# 推送者看不出哪一条是自己的、也不知道该不该修；改为输出归属摘要
# （svc/<服务> / lib/<crate> × 已 staged / 已暂存 / 已提交），并保留前若干行原始 diff 供定位。
#
# 用法：
#   bash scripts/ci/check-cargo-fmt.sh              # 门禁（pre-push）
#   bash scripts/ci/check-cargo-fmt.sh --selftest   # 编排自证：合规则 PASS、违规必红且带归属
#
# 退出码：0 合规 / 1 有违规 / 2 用法或环境错误
# =============================================================================
set -o pipefail

CARGO_BIN="${CARGO_FMT_CARGO_BIN:-cargo}"
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
REPORT="$ROOT/scripts/ci/report-fmt-ownership.py"

log_info() { printf '\033[36m[Gate CARGO-FMT] %s\033[0m\n' "$*"; }
log_err() { printf '\033[31m[Gate CARGO-FMT] %s\033[0m\n' "$*" >&2; }
log_ok() { printf '\033[32m[Gate CARGO-FMT] %s\033[0m\n' "$*"; }

run_gate() { # $1=输出文件；返回 cargo 的退出码
  local out="$1"
  ( cd "$ROOT" && "$CARGO_BIN" fmt --all --check ) > "$out" 2>&1
}

report_failure() { # $1=输出文件
  local out="$1"
  local head
  head="$( cd "$ROOT" && git rev-parse --short HEAD 2>/dev/null || echo '?')"
  log_err "FAIL：全仓存在格式违规（判红口径未变：cargo fmt --all --check）"
  log_info "口径：本次检查的提交是 ${head}；归属摘要只覆盖这一次 check 上报的文件，主干若在你修的过程中前进，请在新 tip 上复核"
  if [[ -f "$REPORT" ]] && python3 "$REPORT" --input "$out"; then
    :
  else
    log_err "归属上报失败，退回原始输出（前 40 行）："
    sed -n '1,40p' "$out" >&2
  fi
  printf '\n' >&2
  log_err "修法：只修「已提交（HEAD 内）」的文件；staged / 未暂存的属作者，随其提交一并解决。"
  log_err "快照：python3 scripts/ci/report-fmt-ownership.py --md docs/audit/2026-11/fmt-ownership-2026-12-01.md"
}

selftest() {
  local st_fail=0
  local tmp
  tmp="$(mktemp -d "${TMPDIR:-/tmp}/topems_cargo_fmt_st.XXXXXX")" || exit 2
  trap 'rm -rf "$tmp"' EXIT

  local sample
  sample="$( cd "$ROOT" && git ls-files '*.rs' 2>/dev/null | head -1 )"
  if [[ -z "$sample" ]]; then
    log_info "SKIP：仓库内没有 .rs 文件，无法构造归属样本"
    return 0
  fi

  # 1) 合规：假 cargo 返回 0，门禁必须 PASS
  cat > "$tmp/cargo_ok" <<'EOS'
#!/usr/bin/env bash
exit 0
EOS
  chmod +x "$tmp/cargo_ok"
  local rc=0
  CARGO_FMT_CARGO_BIN="$tmp/cargo_ok" bash "$0" > "$tmp/ok.log" 2>&1 || rc=$?
  if [[ "$rc" -ne 0 ]] || ! grep -q "PASS" "$tmp/ok.log"; then
    log_err "SELFTEST FAIL：合规场景 rc=${rc}（期望 0 且输出 PASS）"
    st_fail=1
  fi

  # 2) 违规：假 cargo 输出一条真实路径的 diff 并返回 1，门禁必须红且带归属
  cat > "$tmp/cargo_bad" <<EOS
#!/usr/bin/env bash
printf 'Diff in $ROOT/$sample:3:\\n'
exit 1
EOS
  chmod +x "$tmp/cargo_bad"
  rc=0
  CARGO_FMT_CARGO_BIN="$tmp/cargo_bad" bash "$0" > "$tmp/bad.log" 2>&1 || rc=$?
  if [[ "$rc" -ne 1 ]]; then
    log_err "SELFTEST FAIL：违规场景 rc=${rc}（期望 1）"
    st_fail=1
  fi
  if ! grep -q "归属\|处格式违规" "$tmp/bad.log"; then
    log_err "SELFTEST FAIL：违规场景输出里没有归属摘要"
    st_fail=1
  fi

  if [[ "$st_fail" -ne 0 ]]; then
    exit 1
  fi
  log_ok "SELFTEST PASS：合规放行 / 违规必红且带归属（样本文件已用于构造 diff）"
  exit 0
}

if [[ "${1:-}" == "--selftest" ]]; then
  selftest
fi

TMP_OUT="$(mktemp "${TMPDIR:-/tmp}/topems_cargo_fmt.XXXXXX")" || exit 2
trap 'rm -f "$TMP_OUT"' EXIT

if run_gate "$TMP_OUT"; then
  log_ok "PASS：cargo fmt --all --check 全仓通过"
  exit 0
fi

report_failure "$TMP_OUT"
exit 1
