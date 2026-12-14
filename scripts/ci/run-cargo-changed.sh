#!/usr/bin/env bash
# [2026-11-05] 增量 rust 门禁：只 check/clippy/test/fmt 本次 push 变更的 crate（替代全 workspace）
# 背景：全量 cargo check 被 utoipa-swagger-ui build.rs 网络下载失败（curl HTTP2 framing）
#       恒阻断 + RUSTFLAGS=-D warnings 使编译缓存失效 → 每次 push 冷编译且必失败，
#       "卡住/恒红"表象 → 团队长期 --no-verify 绕过门禁。
#       增量后：无 .rs 变更跳过；变更 crate 独立编译/测试，绕开无关 crate 的失败源，
#       门禁恢复可用；RUSTFLAGS=-D warnings 仅作用于变更 crate（存量 warning 不误伤）。
# 语义（test 模式）：有 .rs 变更 → 变更 crate 的 --lib 单元测试必跑；
#                   无 .rs 变更 → 才允许 SKIP；不得以“检测不到变更”为由放过 .rs 改动。
# 用法: run-cargo-changed.sh <check|clippy|test|fmt>（由 lefthook pre-push 调用）
# fmt 模式：无 .rs 变更跳过；变更 crate 跑 `cargo fmt --check -p <pkg>`；
#           WORKSPACE 归属全量 `cargo fmt --all --check` 兜底。全仓 fmt 兜底由 CI rust-lint job 承担。
set -u
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=../lib/swagger-ui.sh
source "$SCRIPT_DIR/../lib/swagger-ui.sh"
# 自证：用假 git + 假 cargo 跑完整判定链，证明「该 SKIP 的 SKIP、该跑的跑对 crate、
# 该拦的拦」。断言三态：① 非 .rs 变更→SKIP ② 变更 crate 交付给 cargo 且成功→0
# ③ cargo 非零→1。假 cargo 会记录收到的参数，用于确认增量分支真的传了 `-p <crate>`。
selftest() {
  local tmp fails=0 repo_root self out rc log
  tmp="$(mktemp -d)"
  repo_root="$(cd "$SCRIPT_DIR/../.." && pwd)"
  self="$SCRIPT_DIR/$(basename "${BASH_SOURCE[0]}")"
  mkdir -p "$tmp/bin"

  cat >"$tmp/bin/git" <<'EOS'
#!/usr/bin/env bash
if [ "${1:-}" = "rev-parse" ]; then
  if [ "${2:-}" = "--verify" ]; then
    if [ "${4:-}" = "HEAD~1" ]; then echo "1111111111111111111111111111111111111111"; exit 0; fi
    exit 1
  fi
  if [ "${2:-}" = "HEAD~1" ]; then echo "1111111111111111111111111111111111111111"; exit 0; fi
  exit 1
fi
if [ "${1:-}" = "merge-base" ]; then exit 1; fi
if [ "${1:-}" = "diff" ]; then printf '%s\n' "${FAKE_DIFF:-svc/scm/src/main.rs}"; exit 0; fi
exit 1
EOS

  # 假 cargo 支持「按次返回不同 rc / 输出」：用于自证 clippy 陈旧诊断重跑分支。
  #   FAKE_CARGO_RC       固定 rc（旧用例）
  #   FAKE_CARGO_RC_LIST  逐行 rc，第 N 次调用取第 N 行（不足则沿用最后一行）
  #   FAKE_CARGO_OUT      每次调用前 cat 该文件到 stdout（模拟诊断输出）
  #   FAKE_CARGO_COUNT    调用次数计数器文件
  cat >"$tmp/bin/cargo" <<'EOS'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"${FAKE_CARGO_LOG:-/dev/null}"
n=0
if [ -n "${FAKE_CARGO_COUNT:-}" ]; then
  [ -f "$FAKE_CARGO_COUNT" ] && n="$(cat "$FAKE_CARGO_COUNT")"
  n=$((n + 1))
  echo "$n" >"$FAKE_CARGO_COUNT"
fi
if [ -n "${FAKE_CARGO_OUT:-}" ] && [ -f "$FAKE_CARGO_OUT" ]; then cat "$FAKE_CARGO_OUT"; fi
rc="${FAKE_CARGO_RC:-0}"
if [ -n "${FAKE_CARGO_RC_LIST:-}" ]; then
  rc="$(printf '%s\n' "$FAKE_CARGO_RC_LIST" | sed -n "${n}p")"
  [ -z "$rc" ] && rc="$(printf '%s\n' "$FAKE_CARGO_RC_LIST" | tail -1)"
fi
exit "${rc:-0}"
EOS
  chmod +x "$tmp/bin/git" "$tmp/bin/cargo"

  run_self() {
    local diff="$1" cargo_rc="$2" mode="${3:-check}"
    log="$tmp/cargo.log"
    : >"$log"
    out="$( cd "$repo_root" && FAKE_DIFF="$diff" FAKE_CARGO_RC="$cargo_rc" FAKE_CARGO_LOG="$log" \
      FAKE_CARGO_OUT="" FAKE_CARGO_RC_LIST="" FAKE_CARGO_COUNT="" \
      SWAGGER_UI_DOWNLOAD_URL="http://selftest.invalid" PATH="$tmp/bin:$PATH" \
      "${BASH:-bash}" "$self" "$mode" 2>&1 )"
    rc=$?
  }

  # 同一入口，跑 clippy 模式，可控 rc 序列与诊断输出
  run_self_clippy() {
    local diff="$1" rc_list="$2" out_file="$3"
    log="$tmp/cargo.log"
    : >"$log"
    : >"$tmp/cargo.count"
    out="$( cd "$repo_root" && FAKE_DIFF="$diff" FAKE_CARGO_RC_LIST="$rc_list" \
      FAKE_CARGO_OUT="$out_file" FAKE_CARGO_COUNT="$tmp/cargo.count" FAKE_CARGO_LOG="$log" \
      SWAGGER_UI_DOWNLOAD_URL="http://selftest.invalid" PATH="$tmp/bin:$PATH" \
      "${BASH:-bash}" "$self" clippy 2>&1 )"
    rc=$?
  }

  assert_case() {
    local desc="$1" want="$2" got="$3" extra="${4:-}"
    if [ "$got" -eq "$want" ] && { [ -z "$extra" ] || grep -q -- "$extra" <<<"$out"; }; then
      printf '  ok   %s（rc=%s）\n' "$desc" "$got"
    else
      printf '  FAIL %s（期望 rc=%s%s，实际 rc=%s）\n' "$desc" "$want" "${extra:+ 且输出含 $extra}" "$got"
      fails=$((fails + 1))
    fi
  }

  run_self "docs/README.md" 0
  assert_case "非 .rs 变更 → SKIP" 0 "$rc" "SKIP"

  run_self "svc/scm/src/main.rs" 0
  assert_case "变更 crate 增量执行 → 通过" 0 "$rc" ""
  if grep -q -- "-p topems-scm" "$log"; then
    printf '  ok   增量分支把变更 crate 交给 cargo（-p topems-scm）\n'
  else
    printf '  FAIL 增量分支未把变更 crate 交给 cargo（实际参数：%s）\n' "$(tr '\n' ' ' <"$log")"
    fails=$((fails + 1))
  fi

  run_self "svc/scm/src/main.rs" 1
  assert_case "cargo 失败 → 门禁拦截" 1 "$rc" ""

  # fmt 增量三态：非 .rs → SKIP；变更 crate → 增量传 -p；fmt 失败 → 拦截。
  run_self "docs/README.md" 0 fmt
  assert_case "fmt 非 .rs 变更 → SKIP" 0 "$rc" "SKIP"

  run_self "svc/scm/src/main.rs" 0 fmt
  assert_case "fmt 变更 crate 增量执行 → 通过" 0 "$rc" ""
  if grep -q -- "-p topems-scm" "$log"; then
    printf '  ok   fmt 增量分支把变更 crate 交给 cargo（-p topems-scm）\n'
  else
    printf '  FAIL fmt 增量分支未把变更 crate 交给 cargo（实际参数：%s）\n' "$(tr '\n' ' ' <"$log")"
    fails=$((fails + 1))
  fi

  run_self "svc/scm/src/main.rs" 1 fmt
  assert_case "fmt 失败 → 门禁拦截" 1 "$rc" ""

  # 陈旧诊断自证：cargo 依据 mtime/fingerprint 判定 crate 无需重编，把上一次的
  # diagnostics 原样重放 → 「报错行号与源码对不上」。脚本应 touch 报错位置后重跑一次：
  #   重跑通过 = 陈旧诊断（放行，rc=0）；重跑仍失败 = 真红（rc=1）。
  printf 'fn main() {}\n' >"$tmp/fake.rs"
  printf 'error: fake stale diagnostic\n  --> %s/fake.rs:1:1\n' "$tmp" >"$tmp/diag.txt"

  run_self_clippy "svc/scm/src/main.rs" "1
0" "$tmp/diag.txt"
  assert_case "clippy 首跑失败+重跑通过 → 判陈旧诊断放行" 0 "$rc" "陈旧诊断"

  run_self_clippy "svc/scm/src/main.rs" "1
1" "$tmp/diag.txt"
  assert_case "clippy 两次都失败 → 判真实告警拦截" 1 "$rc" "重跑仍失败"

  rm -rf "$tmp"
  if [ "$fails" -ne 0 ]; then
    printf 'SELFTEST FAIL（%s 项）\n' "$fails"
    return 1
  fi
  printf 'SELFTEST PASS（SKIP / 增量通过 / 增量失败拦截 / 增量把 -p 传给 cargo / 陈旧诊断重跑放行 / 真实告警两次都拦；fmt 同口径三态）\n'
  return 0
}

if [ "${1:-}" = "--selftest" ]; then
  selftest
  exit $?
fi

MODE="${1:-check}"
case "$MODE" in
  check|clippy|test|fmt) ;;
  *)
    echo "[cargo-changed] 非法 MODE：'$MODE'（仅支持 check|clippy|test|fmt）" >&2
    exit 2
    ;;
esac
# fmt 不参与编译，不需要离线环境与 -D warnings；SQLX/RUSTFLAGS 仅对编译类模式生效。
if [ "$MODE" != fmt ]; then
  export SQLX_OFFLINE=true
  export RUSTFLAGS="-D warnings"
fi

# 1) 本次 push 变更文件。基线用 merge-base(远端, HEAD)：只算本地新增提交，
#    不会把远端已并入的历史算进来；origin/main 不可用时依次尝试 @{upstream}、HEAD~1。
#    HEAD~1 仅覆盖最后一笔提交，多提交 push 会漏检，故显式告警。
BASE=""
BASE_SRC=""
resolve_base() {
  local ref mb
  for ref in origin/main '@{upstream}'; do
    git rev-parse --verify -q "$ref" >/dev/null 2>&1 || continue
    if mb="$(git merge-base "$ref" HEAD 2>/dev/null)"; then
      BASE="$mb"
      BASE_SRC="$ref"
      return 0
    fi
  done
  if git rev-parse --verify -q 'HEAD~1' >/dev/null 2>&1; then
    BASE="$(git rev-parse HEAD~1)"
    BASE_SRC="HEAD~1"
    echo "[cargo-changed] 警告：origin/main 与 @{upstream} 均不可用，回退 HEAD~1（仅覆盖最后一笔提交，多提交 push 可能漏检）" >&2
    return 0
  fi
  return 1
}
if ! resolve_base; then
  echo "[cargo-changed] 无法确定变更基线（origin/main / @{upstream} / HEAD~1 均不可用），门禁失败" >&2
  exit 1
fi
if ! FILES="$(git diff --name-only "$BASE" HEAD)"; then
  echo "[cargo-changed] git diff 失败（${BASE_SRC} ${BASE:0:12}..HEAD），门禁失败" >&2
  exit 1
fi
if [ -z "$FILES" ]; then
  echo "[cargo-changed] 无变更（${BASE_SRC} ${BASE:0:12}..HEAD）→ SKIP（${MODE}）"
  exit 0
fi

RS_FILES="$(printf '%s\n' "$FILES" | grep -E '\.rs$' || true)"
if [ -z "$RS_FILES" ]; then
  echo "[cargo-changed] 无 .rs 变更 → SKIP（${MODE}）"
  exit 0
fi

run_full() {
  echo "[cargo-changed] workspace 级变更 → 全量 ${MODE}"
  if [ "$MODE" != fmt ]; then
    topems_ensure_swagger_ui_archive || exit 1
  fi
  case "$MODE" in
    clippy) "${CARGO:-cargo}" clippy --workspace --all-targets -- -D warnings ;;
    test)   "${CARGO:-cargo}" test --workspace --lib ;;
    fmt)    "${CARGO:-cargo}" fmt --all --check ;;
    *)      "${CARGO:-cargo}" check --workspace ;;
  esac
}

# clippy 增量会重放陈旧诊断：cargo 按 mtime/fingerprint 认定 crate 无需重编，
# 直接把上一次（源码尚未修好时）保存的 diagnostics 原样吐出来。表现是
# 「报错行号上的代码根本不是报的那种写法」——照着它改代码会改错方向。
# 处置（只读 + 触 mtime，不改内容）：失败后按诊断里的 `--> path:line:col`
# touch 相关 .rs 再重跑一次。重跑通过 → 陈旧诊断，放行并说明；重跑仍失败 → 真红。
# 只在失败路径多跑一次，正常路径成本为零。
clippy_with_stale_diag_retry() {
  local log rc path touched
  log="$(mktemp "${TMPDIR:-/tmp}/topems-clippy.XXXXXX")"
  "${CARGO:-cargo}" clippy $PKGS --all-targets -- -D warnings 2>&1 | tee "$log"
  rc=${PIPESTATUS[0]}
  if [ "$rc" -eq 0 ]; then
    rm -f "$log"
    return 0
  fi

  touched=""
  while IFS= read -r path; do
    [ -n "$path" ] || continue
    case "$path" in *.rs) ;; *) continue ;; esac
    [ -f "$path" ] || continue
    touch "$path"
    touched="$touched $path"
  done < <(sed -nE 's/^[[:space:]]*--> ([^:]+):[0-9]+:[0-9]+.*/\1/p' "$log" | sort -u)

  if [ -z "$touched" ]; then
    echo "[cargo-changed] clippy 失败且诊断不带文件位置，无法排除陈旧诊断 → 按真实失败处理" >&2
    rm -f "$log"
    return "$rc"
  fi

  echo "[cargo-changed] clippy 首跑失败，已 touch 诊断涉及文件后重跑一次（排除 cargo 增量缓存重放的陈旧诊断）：$touched" >&2
  "${CARGO:-cargo}" clippy $PKGS --all-targets -- -D warnings
  rc=$?
  if [ "$rc" -eq 0 ]; then
    echo "[cargo-changed] 重跑通过 → 首跑是陈旧诊断（源码中没有该告警），放行。若怀疑判据，删除对应 target 产物后重跑复核。" >&2
  else
    echo "[cargo-changed] 重跑仍失败 → 真实 clippy 告警，请按本次输出修复。" >&2
  fi
  rm -f "$log"
  return "$rc"
}

# 2) 归属：svc/<dir> 或 lib/<dir>；lib 根 crate 的 src/tests/examples 归到 lib；
#    其他路径视为 workspace 级（触发全量兜底）。
#    注：不能用正则字面量 [^/]，macOS/BSD awk 的词法在转义外的 / 处截断正则，
#        导致 "nonterminated character class"，包名列表为空而退化为全量。改用字段判定。
if ! CRATE_DIRS="$(printf '%s\n' "$RS_FILES" | awk -F/ '
  $1=="svc"||$1=="lib" {
    if ($1=="lib" && ($2=="src"||$2=="tests"||$2=="examples")) { print "lib"; next }
    if (NF>=3 && $2!="") { print $1"/"$2; next }
    print "WORKSPACE"; next
  }
  { print "WORKSPACE" }
')"; then
  echo "[cargo-changed] .rs 归属解析失败（awk 异常）→ 显式全量 ${MODE}" >&2
  run_full
  exit $?
fi
if [ -z "$CRATE_DIRS" ]; then
  echo "[cargo-changed] 警告：变更 .rs 未解析出任何 crate 归属 → 显式全量 ${MODE}" >&2
  run_full
  exit $?
fi

if printf '%s\n' "$CRATE_DIRS" | grep -qx WORKSPACE; then
  run_full
  exit $?
fi

# 3) 收集变更 crate 的包名（读各目录 Cargo.toml，读不到则全量兜底）
PKGS=""
for d in $(printf '%s\n' "$CRATE_DIRS" | sort -u); do
  if [ ! -f "$d/Cargo.toml" ]; then
    echo "[cargo-changed] $d 缺少 Cargo.toml → 全量 ${MODE}"
    run_full
    exit $?
  fi
  n="$(sed -nE 's/^name[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' "$d/Cargo.toml" | head -1)"
  if [ -z "$n" ]; then
    echo "[cargo-changed] $d 读不到包名 → 全量 ${MODE}"
    run_full
    exit $?
  fi
  PKGS="$PKGS -p $n"
done

echo "[cargo-changed] 增量 ${MODE}: ${PKGS}"
if [ "$MODE" != fmt ]; then
  topems_ensure_swagger_ui_archive || exit 1
fi
if [ "$MODE" = clippy ]; then
  clippy_with_stale_diag_retry
  exit $?
elif [ "$MODE" = test ]; then
  if "${CARGO:-cargo}" test $PKGS --lib; then
    :
  else
    rc=$?
    echo "[cargo-changed] FAILED：上述变更 crate 的 --lib 单元测试未通过（见上方 cargo 输出的首个 failure 与文件:行）。" >&2
    echo "  修复：定位并修复该测试/断言后，重跑 bash scripts/ci/run-cargo-changed.sh test；" >&2
    echo "        需要全量回归时用 LEFTHOOK_RUN_HEAVY=1 bash scripts/ci/run-cargo-changed.sh test。" >&2
    exit "$rc"
  fi
elif [ "$MODE" = fmt ]; then
  # 硬门禁：显式 exit 透传 rc，杜绝将来在此分支追加命令（如 `|| true`、tee、清理）把失败吞成 0。
  "${CARGO:-cargo}" fmt --check $PKGS
  exit $?
else
  "${CARGO:-cargo}" check $PKGS
fi
