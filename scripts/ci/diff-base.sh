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

SELF="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"

# -----------------------------------------------------------------------------
# --selftest：用临时 git 仓反证四种形态。判据算错会让三条门禁静默 PASS，
#             所以这里只信跑出来的输出，不做任何「应该对」的推断。
# -----------------------------------------------------------------------------
if [[ "${1:-}" == "--selftest" ]]; then
  TMP="$(mktemp -d)"
  trap 'rm -rf "$TMP"' EXIT
  export GIT_AUTHOR_NAME=selftest GIT_AUTHOR_EMAIL=selftest@local \
         GIT_COMMITTER_NAME=selftest GIT_COMMITTER_EMAIL=selftest@local \
         GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null

  FAILED=0
  new_repo() { git init -q -b main "$1"; }
  show()      { printf '%s\n' "$2" | sed 's/^/      | /'; }
  check_eq()  { # name expected actual
    if [[ "$3" == "$2" ]]; then
      printf '  ✅ %s\n' "$1"; show "$1" "$3"
    else
      printf '  ❌ %s\n      期望：[%s]\n      实得：[%s]\n' "$1" "$2" "$3"
      FAILED=1
    fi
  }
  check_has() { # name needle actual
    if printf '%s\n' "$3" | grep -qx -- "$2"; then
      printf '  ✅ %s（出现 %s）\n' "$1" "$2"
    else
      printf '  ❌ %s（缺 %s）\n' "$1" "$2"; show "$1" "$3"; FAILED=1
    fi
  }
  check_not() { # name needle actual
    if printf '%s\n' "$3" | grep -qx -- "$2"; then
      printf '  ❌ %s（不该出现 %s）\n' "$1" "$2"; show "$1" "$3"; FAILED=1
    else
      printf '  ✅ %s（未出现 %s）\n' "$1" "$2"
    fi
  }

  echo "① 普通提交：按暂存区"
  R="$TMP/a"; new_repo "$R"; cd "$R"
  printf 'base\n' > base.txt; git add base.txt; git commit -qm base
  printf 'new\n' > staged_only.txt; git add staged_only.txt
  out="$(bash "$SELF")"
  check_eq "普通提交只出暂存区文件" "staged_only.txt" "$out"

  echo "② merge commit：只出本分支自有改动，不把上游当新增"
  R="$TMP/b"; new_repo "$R"; cd "$R"
  printf 'f1\n' > f1.txt; git add f1.txt; git commit -qm base
  git checkout -q -b feature
  printf 'ours\n' > feature.txt; git add feature.txt; git commit -qm "feat: own"
  git checkout -q main
  printf 'up\n' > upstream.txt; git add upstream.txt; git commit -qm "up: theirs"
  git checkout -q feature
  git merge -q --no-commit --no-ff main >/dev/null 2>&1
  out="$(bash "$SELF")"
  check_has "出本分支改动" "feature.txt" "$out"
  check_not "不出上游改动" "upstream.txt" "$out"
  git merge --abort >/dev/null 2>&1 || true

  echo "③ 冲突人工处置：处置过的文件必须出现"
  R="$TMP/c"; new_repo "$R"; cd "$R"
  printf 'base\n' > conflict.txt; git add conflict.txt; git commit -qm base
  git checkout -q -b feature
  printf 'ours\n' > conflict.txt; git add conflict.txt; git commit -qm "feat: ours"
  git checkout -q main
  printf 'theirs\n' > conflict.txt; git add conflict.txt; git commit -qm "up: theirs"
  git checkout -q feature
  git merge --no-commit --no-ff main >/dev/null 2>&1 || true
  printf 'resolved by hand\n' > conflict.txt; git add conflict.txt
  out="$(bash "$SELF")"
  check_has "冲突处置文件出现" "conflict.txt" "$out"
  git merge --abort >/dev/null 2>&1 || true

  echo "④ 空暂存区：输出为空"
  R="$TMP/d"; new_repo "$R"; cd "$R"
  printf 'base\n' > base.txt; git add base.txt; git commit -qm base
  out="$(bash "$SELF")"
  check_eq "空暂存区无输出" "" "$out"

  echo "⑤ --filter 与全量口径一致（只筛不减项）"
  cd "$TMP/a"
  filtered="$(bash "$SELF" --filter '^staged.*\.txt$')"
  check_eq "--filter 命中" "staged_only.txt" "$filtered"
  none="$(bash "$SELF" --filter '^svc/.*\.rs$')"
  check_eq "--filter 无命中为空" "" "$none"

  echo
  if [[ "$FAILED" -ne 0 ]]; then
    echo "SELFTEST FAILED"
    exit 1
  fi
  echo "SELFTEST PASS（5 态）"
  exit 0
fi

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
