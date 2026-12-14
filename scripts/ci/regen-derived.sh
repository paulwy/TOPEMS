#!/usr/bin/env bash
# =============================================================================
# 派生资产一键巡检 / 重生成（regen-derived）
#
# 解决的问题（§8.92）：openapi-gate 从「假绿」改成真阻断之后，main 上连续暴露三处
# 「代码先走、派生资产没跟上」的红：
#   * docs/api/openapi.json                    路由/处理器变了没重生成（check-openapi-coverage）
#   * docs/architecture/module-service-map.md  模块→表数量漂移（generate-module-service-map）
#   * database/migration_manifest.yaml + checksums.txt   迁移登记/校验和漂移（regen-assets）
# 每处都要人肉发现、人肉跑一条命令、人肉补登，且 pre-push 只在这些文件被「顺带推送」时
# 才拦——于是同一类红在一天内被撞了三次。
#
# 本脚本把它们收敛成一个入口，两种用法：
#   * 本地/CI 只读巡检（默认）：有漂移退 1，并打印该跑哪条 --write
#   * --write：按目标顺序重生成并复核
#
# 边界（为什么默认不整包写）：
#   * openapi 重生成要 `cargo run -p topems-server --bin openapi-gen`（cargo build 级耗时），
#     所以只在 --with-openapi 时处理；改路由的推送本来就由 openapi-gate 拦。
#   * status-vocab 由独立 step 巡检（--check 忽略生成时间戳，人工 note 走
#     status-vocab-notes.json 覆盖）；run_assets 只取 checksums/manifest，避免 --write 连带。
#   * 不碰生产库写入；manifest 追加条目仍带「待人工补写」标记，需人工复核 destructive_scan。
#
# 用法：
#   bash scripts/ci/regen-derived.sh                     # 只读巡检（assets + msmap + vocab）
#   bash scripts/ci/regen-derived.sh --with-openapi      # 连 spec 漂移一起巡检（慢，需 Rust）
#   bash scripts/ci/regen-derived.sh --write             # 重生成 assets + msmap + vocab 并复核
#   bash scripts/ci/regen-derived.sh --write --with-openapi
#   bash scripts/ci/regen-derived.sh --selftest          # 自检：假仓库里造漂移，断言 check 判红
#
# 退出码：0 一致/自检通过，1 有漂移或被改红，2 参数错误。
# =============================================================================

set -uo pipefail

SCRIPT_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
# selftest 用假仓库覆盖 ROOT（只此一处开关，生产路径不传）
ROOT="${TOPEMS_DERIVED_ROOT:-$SCRIPT_ROOT}"
cd "$ROOT" || exit 2

MODE="check"
WITH_OPENAPI=0
FAILED=()
PASSED=()

usage() {
  sed -n '1,30p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

while [ $# -gt 0 ]; do
  case "$1" in
    --check) MODE="check"; shift ;;
    --write) MODE="write"; shift ;;
    --with-openapi) WITH_OPENAPI=1; shift ;;
    --selftest) MODE="selftest"; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 2 ;;
  esac
done

step() {
  local label="$1"; shift
  if "$@"; then
    PASSED+=("$label")
    printf '\033[32m[derived] OK   %s\033[0m\n' "$label" >&2
    return 0
  fi
  FAILED+=("$label")
  printf '\033[31m[derived] RED  %s\033[0m\n' "$label" >&2
  return 1
}

# ---- 各目标 ----------------------------------------------------------------

# shellcheck disable=SC2329 # 经 step "<label>" run_assets 间接调用
run_assets() {
  if [ "$MODE" = "write" ]; then
    bash scripts/ci/regen-assets.sh --write checksums manifest
  else
    bash scripts/ci/regen-assets.sh checksums manifest
  fi
}

# shellcheck disable=SC2329 # 经 step "<label>" run_msmap 间接调用
run_msmap() {
  if [ "$MODE" = "write" ]; then
    node scripts/generate-module-service-map.mjs --write
  else
    node scripts/generate-module-service-map.mjs --check
  fi
}

# shellcheck disable=SC2329 # 经 step "<label>" run_vocab 间接调用
run_vocab() {
  if [ "$MODE" = "write" ]; then
    bash scripts/ci/regen-assets.sh vocab --write
  else
    bash scripts/ci/regen-assets.sh vocab
  fi
}

# shellcheck disable=SC2329 # 经 step "<label>" run_openapi 间接调用
run_openapi() {
  if [ "$MODE" = "write" ]; then
    cargo run -q -p topems-server --bin openapi-gen || return 1
  fi
  node scripts/ci/spec-floor-check.mjs && node scripts/ci/check-openapi-coverage.cjs
}

# ---- selftest --------------------------------------------------------------
# 在临时仓库里造一次「manifest 未登记 + 迁移文件被登记后再改」的漂移，
# 断言 check 模式判红（rc=1），证明本脚本不是恒绿壳子。
selftest() {
  local tmp rc
  tmp="$(mktemp -d)"
  # shellcheck disable=SC2064
  trap "rm -rf '$tmp'" RETURN
  mkdir -p "$tmp/scripts/ci" "$tmp/database/migrations" "$tmp/scripts/migration"
  printf 'select 1;\n' > "$tmp/database/migrations/20260101000000_probe.sql"
  # 假 gen-manifest：第一次（check）判漂移；--write 后判一致
  cat > "$tmp/scripts/migration/gen-manifest.sh" <<'SH'
set -uo pipefail
[ "${1:-}" = "--check" ] && { echo "[fake] drift"; exit 1; }
exit 0
SH
  cat > "$tmp/scripts/ci/regen-assets.sh" <<'SH'
set -uo pipefail
for a in "$@"; do [ "$a" = "--write" ] && exit 0; done
echo "[fake] drift"; exit 1
SH
  cat > "$tmp/scripts/generate-module-service-map.mjs" <<'JS'
process.exit(process.argv.includes('--write') ? 0 : 1);
JS
  cat > "$tmp/scripts/ci/spec-floor-check.mjs" <<'JS'
process.exit(0);
JS
  cat > "$tmp/scripts/ci/check-openapi-coverage.cjs" <<'JS'
process.exit(0);
JS

  ( cd "$tmp" && TOPEMS_DERIVED_ROOT="$tmp" bash "$SCRIPT_ROOT/scripts/ci/regen-derived.sh" ) >/dev/null 2>&1
  rc=$?
  if [ "$rc" -ne 1 ]; then
    echo "selftest FAIL：造漂移后 check 应退 1，实际 $rc" >&2
    return 1
  fi
  ( cd "$tmp" && TOPEMS_DERIVED_ROOT="$tmp" bash "$SCRIPT_ROOT/scripts/ci/regen-derived.sh" --write ) >/dev/null 2>&1
  rc=$?
  if [ "$rc" -ne 0 ]; then
    echo "selftest FAIL：--write 后应退 0，实际 $rc" >&2
    return 1
  fi
  echo "selftest OK：check 判红 → write 转绿"
  return 0
}

if [ "$MODE" = "selftest" ]; then
  selftest
  exit $?
fi

# ---- run -------------------------------------------------------------------
step "assets(checksums+manifest)" run_assets
step "module-service-map" run_msmap
step "status-vocab" run_vocab
if [ "$WITH_OPENAPI" = "1" ]; then
  step "openapi(spec 地板 + 覆盖)" run_openapi
fi

echo "" >&2
if [ ${#FAILED[@]} -gt 0 ]; then
  printf '\033[31m[derived] %d 项漂移：%s\033[0m\n' "${#FAILED[@]}" "${FAILED[*]}" >&2
  echo "[derived] 修法：bash scripts/ci/regen-derived.sh --write（改了路由再加 --with-openapi）" >&2
  exit 1
fi
printf '\033[32m[derived] PASS：%d 项一致（%s）\033[0m\n' "${#PASSED[@]}" "${PASSED[*]}" >&2
exit 0
