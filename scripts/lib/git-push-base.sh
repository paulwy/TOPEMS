#!/usr/bin/env bash
# 推送范围基线：算出「本次推送真正带去的改动」的起点提交，供 pre-push 门禁做路径过滤。
#
# 优先级：
#   1) 上游（`@{u}` 的短名）与 HEAD 的 merge-base —— 已跟踪分支再推的常规情况；
#   2) 目标分支（origin/main → origin/HEAD → main）与 HEAD 的 merge-base —— 新分支首推、尚无 `@{u}`；
#   3) 仓库首提交 —— 仅当连目标分支都解析不到（无 origin、离线裸库）时兜底。
#
# 为什么第 2 档不能省：新分支首推时 `@{u}` 还不存在，若直接回退到首提交，
# `git diff <首提交>...HEAD` 会把全史文件都算成本次改动，任何分支都会被判成
# 「涉及迁移」而被强制连库。2026-12-15 推 #1813（只改两个 .md）时就因此被
# check-ledger-ddl-drift.sh 拦下，推送中止。

# resolve_push_base [upstream]
#   upstream 省略或为空：自行按第 2、3 档回退
#   返回一行提交 SHA；仓库没有任何提交时返回空串
resolve_push_base() {
  local upstream="${1-}" base="" ref

  if [ -n "$upstream" ]; then
    base="$(git merge-base HEAD "$upstream" 2>/dev/null || true)"
  fi

  if [ -z "$base" ]; then
    for ref in origin/main origin/HEAD main; do
      git rev-parse --verify --quiet "$ref" >/dev/null 2>&1 || continue
      base="$(git merge-base HEAD "$ref" 2>/dev/null || true)"
      [ -n "$base" ] && break
    done
  fi

  if [ -z "$base" ]; then
    base="$(git rev-list --max-parents=0 HEAD 2>/dev/null | tail -n 1)"
  fi

  printf '%s\n' "$base"
}

# --selftest：三个反证——上游存在时用上游；上游缺失时不再回退首提交，而是目标分支的
# merge-base；连目标分支都没有时仍然回退首提交（不把兜底写丢）。
_gpb_selftest() {
  local fail=0 tmp work root got expect_up with_up
  tmp="$(mktemp -d)"

  git init -q "$tmp/origin.git" --bare
  git init -q "$tmp/work"
  cd "$tmp/work" || return 1

  git config user.email "selftest@local"
  git config user.name "selftest"
  git commit -q --allow-empty -m c1
  root="$(git rev-list --max-parents=0 HEAD)"
  git commit -q --allow-empty -m c2
  git branch -m main
  git remote add origin "$tmp/origin.git"
  git push -q origin main
  git fetch -q origin
  git switch -q -c feature
  git commit -q --allow-empty -m c3
  expect_up="$(git merge-base HEAD origin/main)"

  got="$(resolve_push_base "origin/main")"
  if [ "$got" != "$expect_up" ]; then
    echo "[push-base] SELFTEST FAIL：给了上游时未用上游 merge-base（got=${got:-空}）"
    fail=1
  fi

  got="$(resolve_push_base "")"
  if [ "$got" != "$expect_up" ]; then
    echo "[push-base] SELFTEST FAIL：无上游时未回退到目标分支 merge-base（got=${got:-空}，期望 ${expect_up}）"
    fail=1
  fi

  if [ "$got" = "$root" ]; then
    echo "[push-base] SELFTEST FAIL：无上游时仍回退到首提交（全史 diff 的老问题）"
    fail=1
  fi

  got="$(resolve_push_base "no-such-upstream-xyz")"
  if [ "$got" != "$expect_up" ]; then
    echo "[push-base] SELFTEST FAIL：上游名无效时未继续回退目标分支（got=${got:-空}）"
    fail=1
  fi

  # 无 origin：兜底仍要回退首提交，且不许崩
  git init -q "$tmp/bare"
  work="$tmp/bare"
  cd "$work" || return 1
  got="$(resolve_push_base "")"
  if [ -n "$got" ]; then
    echo "[push-base] SELFTEST FAIL：空仓库应返回空串（got=${got}）"
    fail=1
  fi
  git config user.email "selftest@local"
  git config user.name "selftest"
  git commit -q --allow-empty -m only
  with_up="$(git rev-list --max-parents=0 HEAD)"
  got="$(resolve_push_base "")"
  if [ "$got" != "$with_up" ]; then
    echo "[push-base] SELFTEST FAIL：无目标分支时未回退首提交（got=${got:-空}，期望 ${with_up}）"
    fail=1
  fi

  cd / || true
  rm -rf "$tmp"

  if [ "$fail" -ne 0 ]; then
    echo "[push-base] SELFTEST FAIL"
    return 1
  fi
  echo "[push-base] SELFTEST PASS：上游优先 / 无上游走目标分支 merge-base / 无目标分支回退首提交 / 空仓库返回空"
  return 0
}

if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  case "${1:-}" in
    --selftest) _gpb_selftest ;;
    *) echo "用法：bash scripts/lib/git-push-base.sh --selftest" >&2; exit 2 ;;
  esac
fi
