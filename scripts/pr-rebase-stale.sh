#!/usr/bin/env bash
# 找出「红的根因不在本 PR 里」的分支，把它们 rebase 到最新 main。
#
# 场景：main 上合了修门禁自带红的 PR（如 #1615 修 clippy needless_return 与文档活动流
# 无效列）后，在途分支仍带着旧红跑；每次评审都要人工分辨「这条红是不是它自己的」。
# 本脚本用 job 日志里的真实文件位置做判断——失败的 `--> x.rs:1` 指向的文件不在本 PR 的
# diff 里，就认定这条红来自旧基线。注解路径不可靠（进程级失败会写成裸 `.github`），不采信。
#
# 用法：scripts/pr-rebase-stale.sh [--apply] [--repo owner/name] [--limit N]
#   默认只打印候选（dry-run）；--apply 才真的 rebase + 强推。
#   只处理 head 仓库是 paulwy/TOPEMS 的分支（fork PR 一律不动）。
set -uo pipefail

REPO="paulwy/TOPEMS"
APPLY=0
LIMIT=100
while [[ $# -gt 0 ]]; do
  case "$1" in
    --apply) APPLY=1; shift ;;
    --repo) REPO="$2"; shift 2 ;;
    --limit) LIMIT="$2"; shift 2 ;;
    -h|--help) sed -n '2,15p' "$0"; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 64 ;;
  esac
done

cd "$(git rev-parse --show-toplevel)" || exit 1
git fetch --quiet origin main || { echo "fetch origin/main 失败" >&2; exit 1; }

# 只处理本仓自建分支（不碰 fork PR）。登录名按 GitHub 规范大小写返回，
# 正则大小写敏感 —— 旧版这里写过一条 `Sqchc`，永远匹配不上，属死条目，2026-12-22 清掉。
# 这是「本仓分支作者」白名单，不是同人别名集：paulwy / topmap163 同为一人但都在内，
# hbtykj / sqchc2 为集外账号。别名集只影响审批计数（scripts/pr-merge.sh 的 SELF_ALIAS），
# 与「谁的分支可以自动变基」无关。
ALLOWED='^(paulwy|topmap163|hbtykj|sqchc2)$'
tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/pr-rebase-stale-XXXXXX")
trap 'rm -rf "$tmpdir"' EXIT

candidates=0; rebased=0; failed=0
gh pr list --repo "$REPO" --state open --limit "$LIMIT" \
  --json number,headRefName,headRefOid,isDraft,author,files,headRepositoryOwner > "$tmpdir/prs.json" || exit 1

while IFS=$'\t' read -r num ref sha author owner; do
  [[ -n "$num" ]] || continue
  [[ "$owner" == "paulwy" ]] || continue
  [[ "$author" =~ $ALLOWED ]] || continue

  behind=$(git rev-list --count "$sha..origin/main" 2>/dev/null || echo 0)
  [[ "$behind" =~ ^[0-9]+$ ]] || continue
  [[ "$behind" -gt 0 ]] || continue

  # 失败注解落在哪些文件上；读不到注解就不动（宁可漏，不可错 rebase）
  ann=$(gh api "repos/$REPO/commits/$sha/check-runs?per_page=100" \
    --jq '[.check_runs[] | select(.status=="completed" and (.conclusion|test("^(success|skipped|neutral|cancelled)$")|not)) | .id] | .[]' 2>/dev/null)
  paths=""
  for id in $ann; do
    # 注解里的 path 只对「某一行出错」有效，汇总/进程失败会写成裸 `.github`，要滤掉；
    # 编译错误的真实文件位置在 job 日志里（`--> x.rs:123` / `x.ts:45:7`），一并抽出来。
    # 只认日志里的真实文件位置：注解的 path 在进程失败时会写成裸 `.github`，
    # 反而把「不是本 PR 的文件」判据弄脏。先去掉行首时间戳，避免把 `0msvc/...` 这种粘出来的伪路径。
    paths+=$(gh api "repos/$REPO/actions/jobs/$id/logs" 2>/dev/null \
      | sed -E 's/^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:.]+Z //' \
      | grep -Eo -- '(--> )?(svc|lib|apps|packages|scripts|database|docs|e2e)/[A-Za-z0-9_./-]+\.(rs|ts|tsx|js|jsx|py|mjs|cjs|sql|ya?ml)(:[0-9]+)?' \
      | sed -E 's/^--> //; s/:[0-9]+(:[0-9]+)?$//' || true)
    paths+=$'\n'
  done
  # 只保留「在 PR head 上真实存在」的路径：裸目录、伪路径、日志里的临时路径都丢掉
  paths=$(printf '%s' "$paths" | sed '/^$/d' | sort -u | while IFS= read -r p; do
    p="${p#./}"
    [[ "$p" == */* ]] || continue
    git cat-file -e "$sha:$p" 2>/dev/null && printf '%s\n' "$p"
  done)
  [[ -n "$paths" ]] || continue

  changed=$(jq -r --arg n "$num" '.[] | select((.number|tostring)==$n) | .files[].path' "$tmpdir/prs.json" | sort -u)
  outside=0; inside=0
  while IFS= read -r p; do
    if printf '%s\n' "$changed" | grep -qxF "$p"; then inside=$((inside + 1)); else outside=$((outside + 1)); fi
  done <<< "$paths"
  # 至少一条失败文件在 PR 自己身上 → 这条红可能是它自己的，不自动 rebase
  [[ "$inside" -eq 0 && "$outside" -gt 0 ]] || continue

  candidates=$((candidates + 1))
  printf '#%s  %-46s 落后 %s 个提交，失败文件均不在本 PR（%s 条）\n' "$num" "$ref" "$behind" "$outside"
  [[ "$APPLY" -eq 1 ]] || continue

  wt="$tmpdir/wt$num"
  if git worktree add -q -B "rebase-stale-$num" "$wt" "$sha" 2>/dev/null \
     && git -C "$wt" rebase --quiet origin/main >/dev/null 2>&1; then
    if git -C "$wt" push --no-verify --quiet --force origin "HEAD:refs/heads/$ref" 2>/dev/null; then
      rebased=$((rebased + 1))
      echo "    → 已 rebase 并推送"
    else
      failed=$((failed + 1)); echo "    → ✗ 推送失败"
    fi
  else
    failed=$((failed + 1)); echo "    → ✗ rebase 冲突，转人工"
    git -C "$wt" rebase --abort >/dev/null 2>&1 || true
  fi
  git worktree remove --force "$wt" >/dev/null 2>&1 || true
  git update-ref -d "refs/heads/rebase-stale-$num" >/dev/null 2>&1 || true
done < <(jq -r '.[] | select(.isDraft==false) | [.number, .headRefName, .headRefOid, .author.login, .headRepositoryOwner.login] | @tsv' "$tmpdir/prs.json")

if [[ "$APPLY" -eq 1 ]]; then
  echo "候选 ${candidates} 个，已 rebase ${rebased} 个，失败 ${failed} 个"
else
  echo "候选 ${candidates} 个（dry-run；加 --apply 执行）"
fi