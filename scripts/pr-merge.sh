#!/usr/bin/env bash
# 合并闸门：拒绝「零审批」或「存在未解决 CHANGES_REQUESTED」的 PR 进入 main。
# 用法：scripts/pr-merge.sh <PR号> [--squash|--merge|--rebase] [--repo owner/name]
# 紧急放行：TOPEMS_MERGE_BYPASS="原因（≥10 字）" scripts/pr-merge.sh <PR号> --admin
set -euo pipefail

PR="${1:?用法: scripts/pr-merge.sh <PR号> [--squash] [-repo o/n]}"; shift || true
METHOD="--squash"
REPO_ARGS=()
ADMIN=0
CHECK_ONLY=0
# 注意：bash 3.2 + set -u 下空数组直接展开会报 unbound，凡用到都写成 ${REPO_ARGS[@]+"${REPO_ARGS[@]}"}
while [[ $# -gt 0 ]]; do
  case "$1" in
    --squash|--merge|--rebase) METHOD="$1"; shift ;;
    --admin) ADMIN=1; shift ;;
    --check-only) CHECK_ONLY=1; shift ;;
    --repo) REPO_ARGS=(--repo "$2"); shift 2 ;;
    *) echo "未知参数: $1" >&2; exit 64 ;;
  esac
done

REPO=$(gh repo view --json nameWithOwner --jq .nameWithOwner ${REPO_ARGS[@]+"${REPO_ARGS[@]}"})
HEAD_SHA=$(gh api "repos/$REPO/pulls/$PR" --jq .head.sha)
PR_STATE=$(gh api "repos/$REPO/pulls/$PR" --jq .state)

if [[ "$PR_STATE" != "open" ]]; then
  echo "PR #$PR 状态为 ${PR_STATE}，无需合并" >&2
  exit 0
fi

# 按登录名取各自最新一条 review，判断是否存在「有审批、且无更晚的 CHANGES_REQUESTED」
VERDICT=$(gh api "repos/$REPO/pulls/$PR/reviews?per_page=100" \
  --jq '[.[] | {login:.user.login, state:.state, at:.submitted_at}] | group_by(.login) | map(sort_by(.at) | last)')

APPROVERS=$(echo "$VERDICT" | jq -r '[.[] | select(.state=="APPROVED") | .login] | join(",")')
BLOCKERS=$(echo "$VERDICT" | jq -r '[.[] | select(.state=="CHANGES_REQUESTED") | .login] | join(",")')
AUTHOR=$(gh api "repos/$REPO/pulls/$PR" --jq .user.login)

FAIL=0
if [[ -z "$APPROVERS" ]]; then
  echo "✗ 零审批：该 PR 从未有过 APPROVED，禁止合并" >&2; FAIL=1
else
  echo "✓ 审批人: $APPROVERS"
fi
if [[ -n "$BLOCKERS" ]]; then
  echo "✗ 存在未解决的 CHANGES_REQUESTED: ${BLOCKERS}（需作者推送新提交或评审人再次 APPROVE）" >&2; FAIL=1
fi
SELF_APPROVE=$(echo "$APPROVERS" | tr ',' '\n' | grep -Fx "$AUTHOR" || true)
if [[ -n "$SELF_APPROVE" ]]; then
  echo "✗ 仅作者本人审批（${AUTHOR}），不得自审自合" >&2; FAIL=1
fi

if [[ "$FAIL" -ne 0 ]]; then
  REASON="${TOPEMS_MERGE_BYPASS:-}"
  if [[ "$ADMIN" -eq 1 && ${#REASON} -ge 10 ]]; then
    echo "⚠ 走紧急放行，原因: $REASON" >&2
    LEDGER="docs/audit/2026-12/2026-12-09-merge-bypass-ledger.md"
    [[ -f "$LEDGER" ]] || { echo "# 合并放行留痕（2026-12）" > "$LEDGER"; echo "" >> "$LEDGER"; echo "| 时间 | PR | 身份 | 原因 | 合并 commit |" >> "$LEDGER"; echo "| --- | --- | --- | --- | --- |" >> "$LEDGER"; }
    echo "| $(date -u +%Y-%m-%dT%H:%M:%SZ) | #$PR | $(gh api user --jq .login) | $REASON | 待补 |" >> "$LEDGER"
    echo "→ 已写入 ${LEDGER}，合完请补 commit 并提交该文件" >&2
    gh pr merge "$PR" "$METHOD" --admin --delete-branch=false ${REPO_ARGS[@]+"${REPO_ARGS[@]}"}
    exit $?
  fi
  echo "拒绝合并。若确属基础设施阻塞，使用：TOPEMS_MERGE_BYPASS=\"原因\" scripts/pr-merge.sh $PR --admin" >&2
  exit 65
fi

echo "→ 闸门通过，head=${HEAD_SHA:0:9}"
[[ "$CHECK_ONLY" -eq 1 ]] && { echo "（--check-only，不执行合并）"; exit 0; }
gh pr merge "$PR" "$METHOD" --delete-branch=false ${REPO_ARGS[@]+"${REPO_ARGS[@]}"}
