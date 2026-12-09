#!/usr/bin/env bash
# =============================================================================
# diff-base.sh — 「本次变更」的文件清单（merge commit 上不把上游当新增）
# =============================================================================
# 问题：pre-commit 钩子里常见 `git diff --cached --name-only`。在 merge commit 上，
# 暂存区相对第一个父提交包含了整批上游文件，于是 check-tenant-context / menu 这类
# 「按 changed 判」的门禁会把上游代码当成本次新增，报出与本次改动无关的红。
#
# 口径（有 MERGE_HEAD 时），取两侧并集：
#   ① 本分支自有改动：`git diff <merge-base> HEAD`（已提交部分，不含上游）；
#   ② 合并结果里与两个父提交都不相同的文件（`--cached HEAD` ∩ `--cached MERGE_HEAD`）。
#      这一类覆盖「冲突人工处置」与「两侧改同一文件但自动合并成功」的混合结果——
#      它们既不是纯 ours 也不是纯 theirs，属本次合并引入、必须重新过门禁的内容。
# 普通提交仍按暂存区。
#
# 说明：冲突若原样采纳某一侧，合并结果与该侧父提交相同，②里会缺席；该文件仍由①
#       覆盖（冲突的前提是本分支自己改过它），不会漏审。
#
# 用法：
#   bash scripts/ci/diff-base.sh            # 一行一个文件
#   bash scripts/ci/diff-base.sh --filter '^svc/.*\.rs$'
# =============================================================================
set -euo pipefail

FILTER=""
[[ "${1:-}" == "--filter" ]] && FILTER="${2:-}"

GITDIR="$(git rev-parse --git-dir)"
if [[ -f "$GITDIR/MERGE_HEAD" ]]; then
  MB="$(git merge-base MERGE_HEAD HEAD 2>/dev/null || true)"
else
  MB=""
fi

if [[ -n "$MB" ]]; then
  # ① 本分支相对分叉点的自有改动（已提交部分）
  OURS="$(git diff --name-only --diff-filter=ACMRD "$MB" HEAD || true)"
  # ② 合并结果与两侧父提交都不相同 → 冲突处置 / 双侧混合改动
  VS_HEAD="$(git diff --cached --name-only --diff-filter=ACMRD HEAD || true)"
  VS_THEIRS="$(git diff --cached --name-only --diff-filter=ACMRD MERGE_HEAD || true)"
  BOTH="$(comm -12 \
            <(printf '%s\n' "$VS_HEAD" | sed '/^$/d' | sort -u) \
            <(printf '%s\n' "$VS_THEIRS" | sed '/^$/d' | sort -u) || true)"
  CHANGED="$(printf '%s\n%s\n' "$OURS" "$BOTH" | sed '/^$/d' | sort -u)"
else
  CHANGED="$(git diff --cached --name-only --diff-filter=ACMRD)"
fi

if [[ -n "$FILTER" ]]; then
  printf '%s\n' "$CHANGED" | grep -E "$FILTER" || true
else
  printf '%s\n' "$CHANGED"
fi
