#!/usr/bin/env bash
# [2026-10-02] stale-base 守卫：拒绝基于落后 base 的推送（pre-push 第一道门禁）
# 背景：多机协作事故（TRAE 机）——基于过时 origin/main 开发后推送，门禁编译的
#       是旧 base 代码，报错无法区分「你的改动」与「base 自带」，且 push 会被
#       远端 non-fast-forward rejected。本脚本在 cargo 门禁前先拦截旧 base。
# 行为：fetch 最新远端 refs → 校验 origin/main 是 HEAD 的祖先 → 落后即拒绝。
# 边界：fetch 失败（离线/网络）放行；origin/main 不存在（新仓库首推）放行；
#       本次推送目标不含 refs/heads/main 放行（feature 分支 rebase 不会叉开 main 历史）。
# [2027-01-02] stdin 不可用时的兜底判据从 `@{u}` 换成「当前分支名」：全新 feature 分支的
#       remote-tracking 就是 origin/main，用 upstream 判会把每个新分支都当成「可能在推 main」，
#       落后一点就被拦，只能 LEFTHOOK_EXCLUDE=cargo-check-workspace 绕过去（见 PR #2752）。
# 用法：
#   bash scripts/ci/check-stale-base.sh            # 门禁本体
#   bash scripts/ci/check-stale-base.sh --selftest  # 八态自证（假 git 注入）
set -u

GIT="${GIT_BIN:-git}"

# 自证：用假 git 注入四种分支，证明「该放行的放行、该拦截的拦截」。
# 断言八态：① fetch 失败→放行 ② origin/main 缺失→放行 ③ 是祖先→放行 ④ 落后推 main→拦截
#          ⑤ 落后但推 feature→放行 ⑥ 无 stdin·当前 main 落后→拦截 ⑦ 无 stdin·当前 feature→放行
#          ⑧ 无 stdin·detached→拦截。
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
  symbolic-ref)
    # 模拟 `symbolic-ref --short -q HEAD`：FAKE_BRANCH 为空时按 detached（rc=1、无输出）
    if [ -n "${FAKE_BRANCH:-}" ]; then
      printf '%s\n' "$FAKE_BRANCH"
      exit 0
    fi
    exit 1
    ;;
esac
exit 1
EOS
  chmod +x "$tmp/bin/git"

  check_case() {
    local desc="$1" want="$2" input="${3:-}" br="${4-main}" got
    if [ -n "$input" ]; then
      printf '%s\n' "$input" | FAKE_GIT_MODE="$mode" FAKE_BRANCH="$br" PATH="$tmp/bin:$PATH" "$BASH" "$0" >/dev/null 2>&1
    else
      FAKE_GIT_MODE="$mode" FAKE_BRANCH="$br" PATH="$tmp/bin:$PATH" "$BASH" "$0" >/dev/null 2>&1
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
  mode="behind";     check_case "落后 base 且推 main（stdin 给了目标）→ 拦截" 1 \
    "refs/heads/main 1111111111111111111111111111111111111111 refs/heads/main 2222222222222222222222222222222222222222"
  mode="behind";     check_case "落后 base 但推 feature 分支（stdin 给了目标）→ 放行" 0 \
    "refs/heads/gov/audit 1111111111111111111111111111111111111111 refs/heads/gov/audit 2222222222222222222222222222222222222222"
  # stdin 被上游（lefthook）消费的三种情形 —— 2027-01-02 的修法就落在这三条上
  mode="behind";     check_case "stdin 空 + 落后 + 当前分支是 main → 拦截" 1 "" "main"
  mode="behind";     check_case "stdin 空 + 落后 + 当前是全新 feature 分支 → 放行" 0 "" "ci/stale-base-new-branch"
  mode="behind";     check_case "stdin 空 + 落后 + detached HEAD → 保持严格拦截" 1 "" ""

  rm -rf "$tmp"
  if [ "$fails" -ne 0 ]; then
    printf 'SELFTEST FAIL（%s 项）\n' "$fails"
    return 1
  fi
  printf 'SELFTEST PASS（八态：fetch 失败 / 无 origin / 祖先 / 推 main 拦 / 推 feature 放 / stdin 空·main 拦 / stdin 空·feature 放 / stdin 空·detached 拦）\n'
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

if [ -n "$PUSH_TARGETS" ]; then
  # ① stdin 可用：这是精确判据，本次推的远端 ref 一目了然。
  case " $PUSH_TARGETS " in
    *" refs/heads/main "*)
      ;;  # 确实要推 main → 严格检查
    *)
      echo "[stale-base] 推送目标${PUSH_TARGETS} 不含 refs/heads/main，跳过（feature 分支不会叉开 main 历史）"
      exit 0
      ;;
  esac
else
  # ② stdin 不可用（lefthook 在调用钩子前就把 pre-push 的 stdin 读走了）→ 用「当前分支名」兜底。
  #
  # 为什么不再用 @{u}（2027-01-02 修）：`git checkout -b feat origin/main` 这类新分支的
  # remote-tracking 就是 origin/main，于是**每个全新 feature 分支**都被判成「可能往 main 推」，
  # main 前进快的时候必然落后，拦死 —— 实际处置只能是 LEFTHOOK_EXCLUDE 跳过这条钩子，
  # 等于门禁在它最该放行的场景上恒红。分支名才是「这次推哪个远端 ref」的自然代理：
  # 在 main 上推 → 严格；在其它分支上推（含 push -u 首次推送）→ 放行。
  # detached HEAD 无法判定 → 保持严格（宁可多拦一次，也不放过真往 main 推的竞态）。
  CUR_BRANCH="$("$GIT" symbolic-ref --short -q HEAD 2>/dev/null || true)"
  case "$CUR_BRANCH" in
    main) ;;  # 在 main 上推 → 严格检查
    "")
      echo "[stale-base] 拿不到推送目标且当前是 detached HEAD，无法判定 → 保持严格检查"
      ;;
    *)
      echo "[stale-base] 当前分支 ${CUR_BRANCH} 不是 main（stdin 被上游消费，按分支名兜底判定），跳过（feature 分支不会叉开 main 历史）"
      exit 0
      ;;
  esac
fi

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
