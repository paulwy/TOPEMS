#!/usr/bin/env bash
# =============================================================================
# check-gitleaks-full.sh — pre-push 敏感信息守卫（全历史）
# =============================================================================
# 背景（2026-11-18）：本地此前只有 pre-commit 的 `gitleaks protect --staged`，
# 只扫暂存增量；CI secret-scan 用 checkout fetch-depth: 0 扫全历史。两者口径
# 不一致 → 历史提交/未暂存文件中的密钥本地永远看不到（假绿）。
#
# 扫描范围（2026-11-19 对齐 CI）：本脚本显式传 `--log-opts="--remotes"`，只扫
# 远端可达 ref（origin/*），与 CI 干净克隆（fetch-depth: 0，仅 origin 分支）口径
# 一致。原因：本机保留了历史重写前的本地分支（backup/audit-batch-pre-rebase、
# feature/v286|v287、feature/merge-iam-admin 等），同一份内容在这些分支上是
# 重写前的旧 SHA，而 baseline 登记的是 origin 侧重写后的 SHA；gitleaks 的基线
# 指纹包含 commit，于是同一内容会被判成"新增"。这些重复历史在 CI 上不存在，
# 纳入扫描只会制造本地假红。故按 ref 范围对齐，而非放宽命中判定：
# baseline、脱敏、fail-closed、新增即阻断 全部保持不变。
#
# 2026-12-07：本地 pre-push 改为「只扫本次推送新增的提交」（log-opts=HEAD --not
# --remotes）。原口径每次推送重扫 1.7GB / 1 万+ 提交、固定 90s+，成为推送时长第一
# 大头；而全历史口径本来由 CI secret-scan（fetch-depth: 0）承担。新增命中判定
# （baseline 冻结存量、内容指纹、fail-closed）一个字未改。需要本地全历史体检时：
#   GITLEAKS_LOG_OPTS="--remotes" bash scripts/ci/check-gitleaks-full.sh
#
# fail-closed：gitleaks 未安装、不在 git 仓库、扫描器异常 一律非 0 退出；
# 不提供 SKIP 开关（除非显式设置 LEFTHOOK_SKIP，由 lefthook 统一处理）。
#
# 用法：bash scripts/ci/check-gitleaks-full.sh
# =============================================================================
set -euo pipefail

# ── 自证（--selftest）───────────────────────────────────────────────────────
# fail-closed 的三种前置失败必须真能置错，否则「密钥守卫」等于没有：
#   1) 不在 git 仓库 → 红
#   2) 缺 gitleaks      → 红（不许静默跳过）
#   3) 缺 baseline      → 红（否则「存量免责」无从区分，扫描结果无意义）
#   4) 真仓库单提交扫描 → 绿（保证上面三条不是靠一贯报错蒙对的）
selftest() {
    local fails=0
    local self_path
    self_path="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"
    local repo_root
    repo_root="$(git -C "$(dirname "$self_path")" rev-parse --show-toplevel 2>/dev/null || true)"
    local tmp
    tmp="$(mktemp -d -t topems-gitleaks-selftest.XXXXXX)"

    # 1) 非 git 仓库
    if ( cd "$tmp" && bash "$self_path" >/dev/null 2>&1 ); then
        echo "[gitleaks-selftest] FAIL 非 git 仓库未置红" >&2
        fails=$((fails + 1))
    fi

    # 2) 缺 gitleaks（PATH 剔掉 homebrew）
    if ( cd "$tmp" && git init -q . && PATH="/usr/bin:/bin" bash "$self_path" >/dev/null 2>&1 ); then
        echo "[gitleaks-selftest] FAIL 缺 gitleaks 被静默放行" >&2
        fails=$((fails + 1))
    fi

    # 3) 有 gitleaks 但缺 baseline
    if ( cd "$tmp" && bash "$self_path" >/dev/null 2>&1 ); then
        echo "[gitleaks-selftest] FAIL 缺 baseline 未置红" >&2
        fails=$((fails + 1))
    fi

    rm -rf "$tmp"

    # 4) 真仓库：只扫最近一个提交，必须绿（需 gitleaks 在位；CI 精简镜像可能没装，跳过不假失败）
    #    CI 的 actions/checkout 默认 depth=1，没有 HEAD~1；此时用单 commit 范围，
    #    否则正例会在浅仓库上假红（2026-12-13 Gate ST 就是这么红的）。
    if [[ -z "$(command -v gitleaks || true)" ]]; then
        echo "[gitleaks-selftest] SKIP 正例（本机无 gitleaks）"
    elif [[ -n "$repo_root" ]]; then
        if git -C "$repo_root" rev-parse --verify -q HEAD~1 >/dev/null 2>&1; then
            selftest_range="HEAD~1..HEAD"
        else
            selftest_range="-1 HEAD"
        fi
        if ! ( cd "$repo_root" && GITLEAKS_LOG_OPTS="$selftest_range" bash "$self_path" >/dev/null 2>&1 ); then
            echo "[gitleaks-selftest] FAIL 真仓库单提交扫描报错（应无命中）" >&2
            fails=$((fails + 1))
        fi
    fi

    if [[ $fails -ne 0 ]]; then
        echo "[gitleaks-selftest] SELFTEST FAIL（${fails} 项）" >&2
        return 1
    fi
    echo "[gitleaks-selftest] SELFTEST PASS：非仓库/缺工具/缺基线全部置红，真仓库扫描放行"
    return 0
}

case "${1:-}" in
    --selftest) selftest; exit $? ;;
esac

ROOT="$(git rev-parse --show-toplevel 2>/dev/null || true)"
if [[ -z "$ROOT" ]]; then
    echo "FAIL: 当前目录不在 git 仓库内，无法做全历史扫描" >&2
    exit 1
fi
cd "$ROOT"

if ! command -v gitleaks >/dev/null 2>&1; then
    echo "FAIL: 未安装 gitleaks（macOS: brew install gitleaks）。本守卫 fail-closed，不自动跳过。" >&2
    exit 1
fi

# 存量命中已冻结（占位符/测试默认口令/开发自签证书；明细见文档），
# baseline 为脱敏报告，不含任何明文密钥；新增命中仍阻断。
BASELINE="$ROOT/scripts/ci/gitleaks-baseline.json"
if [[ ! -f "$BASELINE" ]]; then
    echo "FAIL: 缺少 baseline（${BASELINE}），无法区分存量与新增；按 fail-closed 退出。" >&2
    exit 1
fi

START=$(date +%s)
# 扫描范围由调用方显式给定；缺省与 CI 对齐为 --remotes（只扫远端可达 ref）。
LOG_OPTS="${GITLEAKS_LOG_OPTS:---remotes}"
echo "[secret] gitleaks 扫描（log-opts=${LOG_OPTS}；baseline 冻结存量，输出已脱敏）"

# baseline 按「内容指纹」比对（RuleID + File + Match），不比 Commit/行号。
# 原因：主线 rebase/重写历史后同一内容会落到新 SHA、行号也会随上游改动平移，
# 按原始指纹匹配会让存量命中全部变成"新增"，纯 origin/main 也红（假失败）；
# 内容指纹不变仍可区分"同一处误捕"与"新引入密钥"，fail-closed 不变。
REPORT="$(mktemp -t topems-gitleaks.XXXXXX.json)"
trap 'rm -f "$REPORT"' EXIT
set +e
if gitleaks git --help >/dev/null 2>&1; then
    gitleaks git --redact --no-banner --exit-code 0 --log-opts="$LOG_OPTS" --report-format json --report-path "$REPORT" .
    RC=$?
else
    # 兼容 gitleaks < 8.19（无 git 子命令）
    gitleaks detect --source . --redact --no-banner --exit-code 0 --log-opts="$LOG_OPTS" --report-format json --report-path "$REPORT"
    RC=$?
fi
set -e
if [[ $RC -ne 0 ]]; then
    echo "[secret] FAIL: gitleaks 执行异常（exit=${RC}）" >&2
    exit 1
fi

python3 - "$BASELINE" "$REPORT" <<'PYEOF'
import json
import sys

baseline_path, report_path = sys.argv[1], sys.argv[2]
with open(baseline_path, encoding="utf-8") as f:
    baseline = json.load(f)
with open(report_path, encoding="utf-8") as f:
    report = json.load(f)

def key(item):
    return (item.get("RuleID"), item.get("File"), item.get("Match"))

known = {key(x) for x in baseline}
new = [x for x in report if key(x) not in known]
if new:
    print(f"[secret] FAIL: 新增命中 {len(new)} 条（baseline 冻结存量 {len(baseline)} 条）", file=sys.stderr)
    for x in new:
        print(f"  - {x.get('RuleID')} {x.get('File')}:{x.get('StartLine')}", file=sys.stderr)
    sys.exit(1)
print(f"[secret] PASS: 无新增命中（报告 {len(report)} 条全部在 baseline 存量内）")
PYEOF

ELAPSED=$(( $(date +%s) - START ))
if [[ $RC -ne 0 ]]; then
    echo "[secret] FAIL: gitleaks 命中或执行异常（exit=${RC}，耗时 ${ELAPSED}s）" >&2
    exit $RC
fi
case "$LOG_OPTS" in
    *--remotes*) SCOPE="全历史" ;;
    *)           SCOPE="本次推送新增提交" ;;
esac
echo "[secret] PASS: gitleaks ${SCOPE}无命中（耗时 ${ELAPSED}s）"
