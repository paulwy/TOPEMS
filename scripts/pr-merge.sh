#!/usr/bin/env bash
# 合并闸门：拒绝「零审批」「存在未解决 CHANGES_REQUESTED」「CI 红」「CI 未完成且本地等价门禁未过」的 PR 进入 main。
# 用法：scripts/pr-merge.sh <PR号> [--squash|--merge|--rebase] [--repo owner/name] [--require-ci] [--check-only]
# 紧急放行：TOPEMS_MERGE_BYPASS="原因（≥10 字）" scripts/pr-merge.sh <PR号> --admin
#
# CI 语义：
#   - 有失败检查        → 拒绝
#   - 全部完成且绿      → 放行
#   - queued/pending    → 跑「本地等价门禁」，全过才放行，并在 PR 上留证据评论
#   - --require-ci      → 不允许本地替代，CI 没跑完就拒绝
# 本地等价门禁只覆盖能真出结论的面：文档 / 迁移台账 / i18n 资源 / Rust crate。
# 越界路径（apps/web 业务代码、packages、scripts、.github、Cargo.toml 等）一律拒绝替代。
set -euo pipefail

PR="${1:?用法: scripts/pr-merge.sh <PR号> [--squash] [-repo o/n]}"; shift || true
METHOD="--squash"
REPO_ARGS=()
ADMIN=0
CHECK_ONLY=0
REQUIRE_CI=0
# 注意：bash 3.2 + set -u 下空数组直接展开会报 unbound，凡用到都写成 ${REPO_ARGS[@]+"${REPO_ARGS[@]}"}
while [[ $# -gt 0 ]]; do
  case "$1" in
    --squash|--merge|--rebase) METHOD="$1"; shift ;;
    --admin) ADMIN=1; shift ;;
    --check-only) CHECK_ONLY=1; shift ;;
    --require-ci) REQUIRE_CI=1; shift ;;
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

# ─────────────────────────────────────────────────────────────────────────────
# 本地等价门禁
# ─────────────────────────────────────────────────────────────────────────────
ROOT=$(git rev-parse --show-toplevel)
WORKTREE=""
GATE_FAILED=0
LOCAL_GATES_USED=0
GATE_LOG=()
COMMENT_FILE=""

cleanup() {
  if [[ -n "$COMMENT_FILE" && -f "$COMMENT_FILE" ]]; then rm -f "$COMMENT_FILE"; fi
  if [[ -n "$WORKTREE" && -d "$WORKTREE" ]]; then
    cd "$ROOT" >/dev/null 2>&1 || true
    git -C "$ROOT" worktree remove --force "$WORKTREE" >/dev/null 2>&1 || rm -rf "$WORKTREE"
  fi
  WORKTREE=""
}

run_gate() {  # run_gate <显示名> <命令...>
  local name="$1"; shift
  local log
  log=$(mktemp "${TMPDIR:-/tmp}/topems-gate-XXXXXX")
  printf '  · %s ... ' "$name"
  if "$@" >"$log" 2>&1; then
    echo "PASS"
    GATE_LOG+=("$name: PASS")
  else
    echo "FAIL"
    tail -25 "$log" | sed 's/^/      /' >&2
    GATE_FAILED=1
    GATE_LOG+=("$name: FAIL")
  fi
  rm -f "$log"
}

resolve_python() {
  local cand
  for cand in "${TOPEMS_PYTHON:-}" python3 python; do
    if [[ -z "$cand" ]]; then continue; fi
    if ! command -v "$cand" >/dev/null 2>&1; then continue; fi
    if "$cand" -c 'import yaml' >/dev/null 2>&1; then echo "$cand"; return 0; fi
  done
  return 1
}

dedupe() {  # 参数去重后逐行输出（bash 3.2 无关联数组）
  local x y seen
  for x in "$@"; do
    seen=0
    for y in "${DEDUPED[@]+"${DEDUPED[@]}"}"; do
      if [[ "$y" == "$x" ]]; then seen=1; fi
    done
    if [[ "$seen" -eq 0 ]]; then DEDUPED+=("$x"); echo "$x"; fi
  done
}

run_local_gates() {
  local files="" f need_migration=0 need_i18n=0 c
  local -a uncovered=() crates=() uniq_crates=()
  files=$(gh api "repos/$REPO/pulls/$PR/files?per_page=100" --paginate --jq '.[].filename' 2>/dev/null || echo "")

  while IFS= read -r f; do
    if [[ -z "$f" ]]; then continue; fi
    case "$f" in
      database/migrations/*|database/rollback/*|database/migration_manifest.yaml|database/checksums.txt) need_migration=1 ;;
      apps/web/src/i18n/*) need_i18n=1 ;;
      svc/*/*) crates+=("topems-$(printf '%s' "${f#svc/}" | cut -d/ -f1)") ;;
      lib/*/*) crates+=("topems-$(printf '%s' "${f#lib/}" | cut -d/ -f1)") ;;
      docs/*|*.md|*.mdx) ;;
      *) uncovered+=("$f") ;;
    esac
  done <<< "$files"

  if [[ ${#uncovered[@]} -gt 0 ]]; then
    echo "✗ 改动面超出本地门禁覆盖范围，CI 未完成前不允许替代：" >&2
    printf '    %s\n' "${uncovered[@]:0:8}" >&2
    if [[ ${#uncovered[@]} -gt 8 ]]; then
      echo "    …（共 ${#uncovered[@]} 个文件）" >&2
    fi
    echo "  覆盖范围：docs / database 迁移台账 / apps/web/src/i18n / svc|lib 的 Rust 源码。" >&2
    return 1
  fi

  if [[ ${#crates[@]} -gt 0 ]]; then
    DEDUPED=()
    while IFS= read -r c; do uniq_crates+=("$c"); done < <(dedupe "${crates[@]}")
  fi

  if [[ "$need_migration" -eq 0 && "$need_i18n" -eq 0 && ${#uniq_crates[@]} -eq 0 ]]; then
    echo "  · 改动面只有文档，无可执行门禁"
    LOCAL_GATES_USED=1
    return 0
  fi

  echo "→ 建立干净 worktree（head ${HEAD_SHA:0:9}）执行本地等价门禁"
  WORKTREE=$(mktemp -d "${TMPDIR:-/tmp}/topems-merge-XXXXXX")
  trap cleanup EXIT INT TERM
  git -C "$ROOT" fetch --no-tags --quiet origin "refs/pull/$PR/head" >/dev/null 2>&1 || true
  local wt_err=""
  if ! wt_err=$(git -C "$ROOT" worktree add --detach --quiet "$WORKTREE" "$HEAD_SHA" 2>&1); then
    # 钩子（如 Git LFS）失败会让 worktree add 返回非 0，但只要 HEAD 已就位就继续
    if [[ "$(git -C "$WORKTREE" rev-parse HEAD 2>/dev/null || true)" != "$HEAD_SHA" ]]; then
      echo "✗ 无法为 head $HEAD_SHA 建立 worktree：$wt_err" >&2
      return 1
    fi
    echo "  · worktree add 退出码非 0（钩子失败），但 HEAD 已就位，继续：$(printf '%s' "$wt_err" | tr '\n' ' ')"
  fi
  cd "$WORKTREE"
  export SQLX_OFFLINE="${SQLX_OFFLINE:-true}"
  export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"

  run_gate "glossary 术语一致性" node scripts/ci/verify-glossary.cjs --strict

  if [[ "$need_migration" -eq 1 ]]; then
    local py=""
    if py=$(resolve_python); then
      run_gate "migration validate --check" bash scripts/migration/validate.sh --check
      run_gate "manifest yaml" "$py" scripts/ci/check-manifest-yaml.py
      run_gate "migration txn blocks" "$py" scripts/ci/check-migration-txn-blocks.py
    else
      echo "  · 迁移类门禁 ... FAIL（找不到带 PyYAML 的 python；可用 TOPEMS_PYTHON 指定解释器）" >&2
      GATE_FAILED=1
      GATE_LOG+=("migration 类门禁: FAIL(缺 PyYAML)")
    fi
  fi

  if [[ "$need_i18n" -eq 1 ]]; then
    run_gate "i18n 7-in-1" node scripts/ci/check-i18n.cjs --mode=quality --strict
  fi

  for c in "${uniq_crates[@]+"${uniq_crates[@]}"}"; do
    run_gate "cargo check -p $c" cargo check -p "$c"
  done

  LOCAL_GATES_USED=1
  [[ "$GATE_FAILED" -eq 0 ]]
}

# ─────────────────────────────────────────────────────────────────────────────
# CI 状态判定
# ─────────────────────────────────────────────────────────────────────────────
CI_JSON=$(gh api "repos/$REPO/commits/$HEAD_SHA/check-runs?per_page=100" \
  --jq '[.check_runs[] | {name:.name, status:.status, conclusion:(.conclusion // "")}]' 2>/dev/null || echo '[]')
CI_TOTAL=$(printf '%s' "$CI_JSON" | jq -r 'length')
CI_PENDING=$(printf '%s' "$CI_JSON" | jq -r '[.[] | select(.status != "completed")] | length')
CI_FAILS=$(printf '%s' "$CI_JSON" | jq -r '[.[] | select(.status == "completed" and (.conclusion | test("^(success|skipped|neutral)$") | not)) | "\(.name)[\(.conclusion)]"] | join("，")')

if [[ -n "$CI_FAILS" ]]; then
  echo "✗ CI 存在失败检查：$CI_FAILS" >&2; FAIL=1
elif [[ "$CI_TOTAL" -eq 0 ]]; then
  echo "⚠ 该 head 没有任何 CI 检查记录，按未验证处理" >&2
  if [[ "$REQUIRE_CI" -eq 1 ]]; then
    echo "✗ --require-ci：拒绝在没有 CI 证据的情况下合并" >&2; FAIL=1
  elif ! run_local_gates; then
    FAIL=1
  fi
elif [[ "$CI_PENDING" -gt 0 ]]; then
  echo "⚠ CI 未完成（$CI_PENDING/$CI_TOTAL 项 queued/pending），改用本地等价门禁" >&2
  if [[ "$REQUIRE_CI" -eq 1 ]]; then
    echo "✗ --require-ci：拒绝在 CI 未完成时合并" >&2; FAIL=1
  elif ! run_local_gates; then
    FAIL=1
  fi
else
  echo "✓ CI 全绿（$CI_TOTAL 项）"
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
  echo "拒绝合并（审批或门禁未过）。若确属基础设施阻塞，使用：TOPEMS_MERGE_BYPASS=\"原因\" scripts/pr-merge.sh $PR --admin" >&2
  exit 65
fi

echo "→ 闸门通过，head=${HEAD_SHA:0:9}"
if [[ "$CHECK_ONLY" -eq 1 ]]; then
  if [[ "$LOCAL_GATES_USED" -eq 1 ]]; then
    for l in "${GATE_LOG[@]+"${GATE_LOG[@]}"}"; do echo "  本地门禁 $l"; done
  fi
  echo "（--check-only，不执行合并）"
  exit 0
fi

gh pr merge "$PR" "$METHOD" --delete-branch=false ${REPO_ARGS[@]+"${REPO_ARGS[@]}"}

# CI 卡住时靠本地门禁放的，把证据留在 PR 上，避免「合并即无门禁」无据可查
if [[ "$LOCAL_GATES_USED" -eq 1 && ${#GATE_LOG[@]} -gt 0 ]]; then
  COMMENT_FILE=$(mktemp "${TMPDIR:-/tmp}/topems-merge-comment-XXXXXX")
  {
    echo "## 合并前门禁（CI 未完成，本地等价执行）"
    echo ""
    echo "- head: \`$HEAD_SHA\`"
    echo "- 执行人: $(gh api user --jq .login)"
    echo "- 环境: 干净 worktree（\`git worktree add\` 到该 head），非评审人工作区"
    echo ""
    for l in "${GATE_LOG[@]+"${GATE_LOG[@]}"}"; do echo "- $l"; done
  } > "$COMMENT_FILE"
  gh pr comment "$PR" --body-file "$COMMENT_FILE" ${REPO_ARGS[@]+"${REPO_ARGS[@]}"} >/dev/null 2>&1 || true
fi