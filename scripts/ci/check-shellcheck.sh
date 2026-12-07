#!/bin/bash
# ──────────────────────────────────────────────────────────────────────────
# TOPEMS shellcheck 回归防线（P1-1 清零 195→0 后固化，防告警回潮）
#
# 模式：
#   bash scripts/ci/check-shellcheck.sh                # 全量：所有 git 跟踪 *.sh
#   bash scripts/ci/check-shellcheck.sh --changed-only # 暂存区变更的 *.sh
#
# 接入点：
#   - pre-commit:  --changed-only（秒级，无 .sh 变更即跳过）
#   - pre-push:    全量（秒级，置于 cargo 门禁之前快速失败）
#   - CI ci.yml:   全量（ubuntu runner，apt 安装 shellcheck）
#
# 退出码：0 = 全部通过；1 = 存在告警或 shellcheck 缺失
# ──────────────────────────────────────────────────────────────────────────
set -uo pipefail

# ── 自证（--selftest）───────────────────────────────────────────────────────
# 反证三条判据本身，而不是只证明「脚本能跑」：
#   1) 缺 shellcheck → 必须红（否则回归防线静默失效，假绿）
#   2) 干净 .sh → 必须绿（否则误报让门禁被整体忽略）
#   3) 有告警 .sh → 必须红（否则告警回潮没人拦）
selftest() {
    local fails=0
    local self_dir
    self_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    local tmp
    tmp="$(mktemp -d -t topems-shellcheck-selftest.XXXXXX)"

    local bash_bin
    bash_bin="$(command -v bash)"
    # 1) 缺 shellcheck：PATH 置空后重跑 --changed-only（避免真扫全仓）。
    #    不能只把 PATH 缩成 /usr/bin:/bin：ubuntu runner 的 shellcheck 恰在 /usr/bin，
    #    那样仍能找到工具，自证会一直假红。
    if ( cd "$tmp" && PATH="/nonexistent" "$bash_bin" "$self_dir/check-shellcheck.sh" --changed-only >/dev/null 2>&1 ); then
        echo "[shellcheck-selftest] FAIL 缺 shellcheck 未置红（假绿风险）" >&2
        fails=$((fails + 1))
    fi

    # 2)/3) 干净与告警脚本（需 shellcheck 在位；CI 精简镜像可能没装，跳过而不假失败）
    if ! command -v shellcheck >/dev/null 2>&1; then
        echo "[shellcheck-selftest] SKIP 正例（本机无 shellcheck）"
    elif ( cd "$tmp" && git init -q . && printf '#!/bin/bash\necho hello\n' > ok.sh && git add ok.sh \
         && bash "$self_dir/check-shellcheck.sh" --changed-only >/dev/null 2>&1 ); then
        :
    else
        echo "[shellcheck-selftest] FAIL 干净脚本被判红（误报）" >&2
        fails=$((fails + 1))
    fi

    if command -v shellcheck >/dev/null 2>&1; then
      if ( cd "$tmp" && printf '#!/bin/bash\necho "$undefined_var_x"\n' > bad.sh && git add bad.sh \
         && bash "$self_dir/check-shellcheck.sh" --changed-only >/dev/null 2>&1 ); then
        echo "[shellcheck-selftest] FAIL 有告警脚本未被拦下（SC2154 应置红）" >&2
        fails=$((fails + 1))
      fi
    fi

    rm -rf "$tmp"
    if [ "$fails" -ne 0 ]; then
        echo "[shellcheck-selftest] SELFTEST FAIL（$fails 项）" >&2
        return 1
    fi
    echo "[shellcheck-selftest] SELFTEST PASS：缺工具置红 / 干净放行 / 告警置红"
    return 0
}

case "${1:-}" in
    --selftest) selftest; exit $? ;;
esac

if ! command -v shellcheck >/dev/null 2>&1; then
    echo "❌ [shellcheck] 未安装，回归防线失效。请先安装："
    echo "   macOS:  brew install shellcheck"
    echo "   Ubuntu: apt-get install shellcheck"
    echo "   或下载: https://github.com/koalaman/shellcheck/releases"
    exit 1
fi

MODE="${1:-all}"
FILES=()

if [ "$MODE" = "--changed-only" ]; then
    while IFS= read -r line; do
        FILES+=("$line")
    done < <(git diff --cached --name-only --diff-filter=ACM | grep -E '\.sh$' || true)
    if [ "${#FILES[@]}" -eq 0 ]; then
        echo "✅ [shellcheck] 无暂存 .sh 变更，跳过"
        exit 0
    fi
    echo "🔍 [shellcheck] 暂存 ${#FILES[@]} 个脚本变更，逐一扫描"
else
    while IFS= read -r line; do
        FILES+=("$line")
    done < <(git ls-files '*.sh' || true)
    echo "🔍 [shellcheck] 全量扫描 ${#FILES[@]} 个 git 跟踪脚本"
fi

rc=0
checked=0

# 并行扫描：201 个脚本逐个起 shellcheck 进程，串行固定 110s+（2026-12-07 实测），
# 成为 pre-push 最大项。按 CPU 数并行，单文件输出按文件名落文件后统一汇总，
# 判据不变（-S warning、有输出即失败）。
JOBS="${SHELLCHECK_JOBS:-$( { nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo 4; } )}"
[ "$JOBS" -gt 8 ] && JOBS=8
TMPD="$(mktemp -d -t topems-shellcheck.XXXXXX)"
export TMPD
trap 'rm -rf "$TMPD"' EXIT

printf '%s\0' "${FILES[@]}" | xargs -0 -n 1 -P "$JOBS" bash -c '
    f="$1"
    [ -f "$f" ] || exit 0
    out=$(shellcheck -S warning -f gcc "$f" 2>&1)
    if [ -n "$out" ]; then
        printf "%s\n" "$out" > "$TMPD/$(printf %s "$f" | tr "/" "_").out"
    fi
' _ 2>/dev/null || true

for f in "${FILES[@]}"; do
    [ -f "$f" ] || continue
    checked=$((checked + 1))
done

found=0
while IFS= read -r out_file; do
    [ -s "$out_file" ] || continue
    found=1
    cat "$out_file"
done < <(find "$TMPD" -name '*.out' -type f 2>/dev/null | sort)

[ "$found" -eq 1 ] && rc=1

if [ "$rc" -eq 0 ]; then
    echo "✅ [shellcheck] ${checked} 个脚本 0 告警 0 语法错误"
else
    echo "❌ [shellcheck] 存在告警/语法错误，请修复后重新提交（参照 P1-1 清零经验）"
fi
exit "$rc"
