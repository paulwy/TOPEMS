#!/usr/bin/env bash
# =============================================================================
# diff-base.sh — 「本次变更」的文件清单（merge commit 上不把上游当新增）
# =============================================================================
# 问题：pre-commit 钩子里常见 `git diff --cached --name-only`。在 merge commit 上，
# 暂存区相对第一个父提交包含了整批上游文件，于是 check-tenant-context / menu 这类
# 「按 changed 判」的门禁会把上游代码当成本次新增，报出与本次改动无关的红。
#
# 口径：有 MERGE_HEAD 时，取 `git diff --cached <merge-base(MERGE_HEAD, HEAD)>`，
#       即只算「合并冲突处置 + 本分支自身」引入的变化；普通提交仍按暂存区。
#
# 用法：
#   bash scripts/ci/diff-base.sh            # 一行一个文件
#   bash scripts/ci/diff-base.sh --filter '^svc/.*\.rs$'
# =============================================================================
set -euo pipefail

FILTER=""
[[ "${1:-}" == "--filter" ]] && FILTER="${2:-}"

if [[ -f "$(git rev-parse --git-dir)/MERGE_HEAD" ]]; then
  MB="$(git merge-base MERGE_HEAD HEAD 2>/dev/null || true)"
else
  MB=""
fi

if [[ -n "$MB" ]]; then
  # 有 merge：只取「本分支相对分叉点的自有改动」，不把上游那侧当新增。
  CHANGED="$(git diff --name-only --diff-filter=ACMRD "$MB" HEAD)"
else
  CHANGED="$(git diff --cached --name-only --diff-filter=ACMRD)"
fi

if [[ -n "$FILTER" ]]; then
  printf '%s\n' "$CHANGED" | grep -E "$FILTER" || true
else
  printf '%s\n' "$CHANGED"
fi
