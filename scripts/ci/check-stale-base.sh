#!/usr/bin/env bash
# [2026-10-02] stale-base 守卫：拒绝基于落后 base 的推送（pre-push 第一道门禁）
# 背景：多机协作事故（TRAE 机）——基于过时 origin/main 开发后推送，门禁编译的
#       是旧 base 代码，报错无法区分「你的改动」与「base 自带」，且 push 会被
#       远端 non-fast-forward rejected。本脚本在 cargo 门禁前先拦截旧 base。
# 行为：fetch 最新远端 refs → 校验 origin/main 是 HEAD 的祖先 → 落后即拒绝。
# 边界：fetch 失败（离线/网络）放行；origin/main 不存在（新仓库首推）放行。
# 用法：
#   bash scripts/ci/check-stale-base.sh            # 门禁本体
#   bash scripts/ci/check-stale-base.sh --selftest  # 四态自证（假 git 注入）
set -u

GIT="${GIT_BIN:-git}"

# 自证：用假 git 注入四种分支，证明「该放行的放行、该拦截的拦截」。
# 断言四态：① fetch 失败→放行 ② origin/main 缺失→放行 ③ 是祖先→放行 ④ 落后→拦截。
selftest() {
  local tmp mode fails=0
  tmp="$(mktemp -d)"
  mkdir -p "$tmp/bin"
  cat >"$tmp/bin/git" <<'EOS'
#!/usr/bin/env bash
case "${1:-}" in
  fetch)
    [ "${FAKE_GIT_MODE:-}" = "fetch-fail" ] && exit 1
    exit 0
    ;;
  rev-parse)
    [ "${FAKE_GIT_MODE:-}" = "no-origin" ] && exit 1
    exit 0
    ;;
  merge-base)
    [ "${FAKE_GIT_MODE:-}" = "behind" ] && exit 1
    exit 0
    ;;
esac
exit 1
EOS
  chmod +x "$tmp/bin/git"

  check_case() {
    local desc="$1" want="$2" input="${3:-}" got
    if [ -n "$input" ]; then
      printf '%s\n' "$input" | FAKE_GIT_MODE="$mode" PATH="$tmp/bin:$PATH" "$BASH" "$0" >/dev/null 2>&1
    else
      FAKE_GIT_MODE="$mode" PATH="$tmp/bin:$PATH" "$BASH" "$0" >/dev/null 2>&1
    fi
    got=$?
    if [ "$got" -eq "$want" ]; then
      printf '  ok   %s（rc=%s）\n' "$desc" "$got"
    else
      printf '  FAIL %s（期望 rc=%s，实际 rc=%s）\n' "$desc" "$want" "$got"
      fails=$((fails + 1))
    fi
  }

  mode="fetch-fail"; check_case "fetch 失败 → 放行" 0
  mode="no-origin";  check_case "origin/main 缺失 → 放行" 0
  mode="ok";         check_case "origin/main 是祖先 → 放行" 0
  mode="behind";     check_case "落后 base 且推 main → 拦截" 1
  mode="behind";     check_case "落后 base 但推 feature 分支 → 放行" 0 \
    "refs/heads/gov/audit 1111111111111111111111111111111111111111 refs/heads/gov/audit 2222222222222222222222222222222222222222"

  rm -rf "$tmp"
  if [ "$fails" -ne 0 ]; then
    printf 'SELFTEST FAIL（%s 项）\n' "$fails"
    return 1
  fi
  printf 'SELFTEST PASS（五态：fetch 失败 / 无 origin / 祖先 / 落后推 main 拦 / 落后但推 feature 放行）\n'
  return 0
}

if [ "${1:-}" = "--selftest" ]; then
  BASH="${BASH:-bash}"
  selftest
  exit $?
fi

# 0) 推送目标判定：stale-base 的伤害只在「往 main 推」时成立。
#    git pre-push 通过 stdin 逐行给出 <local ref> <local sha> <remote ref> <remote sha>。
#    若本次推送的目标 ref 全部不是 refs/heads/main，落后 base 不会把 main 历史叉开
#    （feature 分支 rebase 后 force-with-lease 是正常协作方式），此时放行。
#    stdin 拿不到目标（非 git 调用、或被上游消费）→ 保持原严格行为，不放松。
#    [2026-12-01] 起因：并行会话高频推 main，门禁单次耗时可达 8 分钟（drill-anchor），
#    rebase 完到 push 结束必然过期，导致「推自己的 gov/audit 分支」被永久误拦。
PUSH_TARGETS=""
if [ ! -t 0 ]; then
  # -t 1：非 git 调用时 stdin 可能是不会 EOF 的管道，必须限时，不能把门禁挂死。
  while IFS=' ' read -r -t 1 _lref _lsha rref _rsha; do
    [ -n "${rref:-}" ] && PUSH_TARGETS="$PUSH_TARGETS $rref"
  done || true
fi
case " $PUSH_TARGETS " in
  *" refs/heads/main "*|"  ")
    # 拿不到目标 ref（lefthook 会消费 stdin）→ 回落用 upstream 判定
    if [ -z "$PUSH_TARGETS" ]; then
      UPSTREAM="$("$GIT" rev-parse --abbrev-ref --symbolic-full-name '@{u}' 2>/dev/null || true)"
      case "$UPSTREAM" in
        ""|"origin/main"|*":refs/heads/main")
          ;;  # 无 upstream / 跟踪 main → 严格检查（可能是往 main 推）
        *)
          echo "[stale-base] upstream=${UPSTREAM} 非 main，跳过（feature 分支不会叉开 main 历史）"
          exit 0
          ;;
      esac
    fi
    ;;
  *)
    echo "[stale-base] 推送目标${PUSH_TARGETS} 不含 refs/heads/main，跳过（feature 分支不会叉开 main 历史）"
    exit 0
    ;;
esac

# 1) 刷新远端 refs（只读，不影响工作区）；失败不阻断（离线场景放行）
if ! "$GIT" fetch origin --quiet 2>/dev/null; then
  echo "[stale-base] fetch origin 失败（离线？），跳过检查"
  exit 0
fi

# 2) origin/main 不存在（新仓库首次推送）→ 放行
if ! "$GIT" rev-parse --verify origin/main >/dev/null 2>&1; then
  exit 0
fi

# 3) 校验：origin/main 必须是 HEAD 的祖先（HEAD 包含远端全部提交）→ 放行
if "$GIT" merge-base --is-ancestor origin/main HEAD 2>/dev/null; then
  exit 0
fi

# 4) 落后 → 拒绝并给出修复路径
echo "✋ [stale-base] 推送被拦截：你的提交基于落后于 origin/main 的 base"
echo ""
echo "   远端已有你本地没有的提交（可能来自其他机器），在旧 base 上推送会："
echo "     • 门禁编译的是旧 base 代码，错误无法区分『你的改动』与『base 自带』"
echo "     • push 大概率被远端 rejected（non-fast-forward），历史被叉开"
echo ""
echo "   修复（二选一）："
echo "     a) git pull --rebase origin main        # 推荐：重放你的提交到最新 base"
echo "     b) bash scripts/sync_base.sh             # 同步 + 编译快验"
echo ""
echo "   注：若本地有未提交改动，先 git stash 再 rebase，完成后 git stash pop。"
exit 1
