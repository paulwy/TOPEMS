#!/usr/bin/env bash
# =============================================================================
# 把 origin/main 并入当前 PR 分支：有界、显式身份、拒绝「换身份推别人分支」。
#
# 为什么要有这个脚本（2026-12-29 实例，2026-12-31 按现状重述）：
#   PR #2503 由 topmap163 提交，分支是在另一台机器上用 paulwy 身份「并入最新
#   main」后推送的。当时 ruleset main-protect 还开着 require_last_push_approval
#   = true，于是：hbtykj 之前的批准被 dismiss_stale_reviews_on_push 作废，而
#   paulwy 不能批自己刚推的 head，topmap163 是作者也不能批 —— 三方都不成立，
#   白卡一轮。
#   该规则已于 2026-12-30 关闭（见 docs/developer/git-workflow.md 的变更记录），
#   「谁推的」不再决定「谁能批」。本脚本保留的约束来自三处仍然生效的事实：
#     1) dismiss_stale_reviews_on_push 仍开：任何 push 都作废已有批准；
#     2) 「作者不能批自己的 PR」是平台硬规则，与 ruleset 无关；
#     3) 多身份轮推会让「分支作者 / 本次推送者」在历史审计里失真。
#   另外分支保护已整体收进 ruleset：`branches/main/protection` 现在返回 404，
#   只能读 `gh api repos/paulwy/TOPEMS/rulesets/28758341`。
#
# 本脚本把这件事固化成机械约束：
#   1. 分支作者身份 = 本分支相对 origin/main 的**第一个自有提交**的 author。
#   2. 推送前用 gh api user 读当前 token 身份，与 (1) 不一致就拒绝。
#   3. 合并提交的 author/committer 都写成 (1)，不留「pw 推了 topmap163 的分支」。
#
# 用法：
#   bash scripts/dev/sync-main.sh            # 同步当前分支
#   bash scripts/dev/sync-main.sh --dry-run  # 只检查身份与落后提交，不改动
#   ALLOW_IDENTITY_MISMATCH=1 bash scripts/dev/sync-main.sh   # 明知身份不符仍推（需理由）
#
# 退出码：0 已同步或无需同步；1 前置条件不满足/身份不符/推送失败；2 参数错误
# =============================================================================
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"

DRY_RUN=0
for arg in "$@"; do
  case "$arg" in
    --dry-run) DRY_RUN=1 ;;
    -h|--help) sed -n '2,30p' "$0"; exit 0 ;;
    *) echo "未知参数：${arg}（见 --help）" >&2; exit 2 ;;
  esac
done

die() { echo "拒绝：$*" >&2; exit 1; }

BRANCH="$(git rev-parse --abbrev-ref HEAD)"
[ "$BRANCH" != "main" ] || die "当前在 main 上，本脚本只用于 PR 分支"
[ "$BRANCH" != "HEAD" ] || die "当前处于 detached HEAD，先切到 PR 分支"

if [ -n "$(git status --porcelain)" ]; then
  git status --short | head -10 >&2
  die "工作区有未提交改动，先提交或 stash 干净再同步"
fi

git fetch -q origin main || die "git fetch origin main 失败（先确认远端可达：git ls-remote origin HEAD）"

BEHIND="$(git rev-list --count HEAD..origin/main)"
if [ "$BEHIND" -eq 0 ]; then
  echo "无需同步：$BRANCH 已包含 origin/main（$(git rev-parse --short origin/main)）"
  exit 0
fi

# 分支作者身份：本分支相对 main 的第一个自有提交
BRANCH_AUTHOR="$(git log --reverse --format='%an' origin/main..HEAD | head -1)"
[ -n "$BRANCH_AUTHOR" ] || die "本分支相对 origin/main 没有自有提交，无法推导分支作者身份"
BRANCH_EMAIL="$(git log --reverse --format='%ae' origin/main..HEAD | head -1)"

# 便携小写化：macOS 自带 bash 3.2 不支持 ${VAR,,}（会直接 bad substitution 崩掉），
# 所以身份比较必须走 tr 而不是参数展开。2027-01-01 实测本机 /bin/bash 3.2.57。
lower() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }

# 当前 token 身份
LOGIN="$(gh api user --jq .login 2>/dev/null || true)"
if [ -z "$LOGIN" ]; then
  echo "提示：读不到 gh token 身份（gh auth status 可能失效），跳过身份一致性校验" >&2
elif [ "$(lower "$LOGIN")" != "$(lower "$BRANCH_AUTHOR")" ]; then
  if [ "${ALLOW_IDENTITY_MISMATCH:-0}" != "1" ]; then
    echo "分支作者= $BRANCH_AUTHOR <$BRANCH_EMAIL>" >&2
    echo "当前 token=$LOGIN" >&2
    die "推送身份与分支作者不一致。别用别人的身份推这个分支：这次 push 会作废该 PR 上已有的批准（dismiss_stale_reviews_on_push 仍开），并且让「分支作者 / 本次推送者」在审计里失真（#2503 就是这么白卡一轮的）。确实要推就显式 ALLOW_IDENTITY_MISMATCH=1 并在 PR 里说明理由"
  fi
  echo "警告：ALLOW_IDENTITY_MISMATCH=1，以 ${LOGIN} 推 ${BRANCH_AUTHOR} 的分支；推送后批准会作废，需要重新批一次" >&2
fi

echo "分支=$BRANCH  落后 origin/main $BEHIND 个提交  分支作者=$BRANCH_AUTHOR  推送身份=${LOGIN:-未知}"

if [ "$DRY_RUN" -eq 1 ]; then
  echo "--dry-run：将执行的合并提交（不落盘）"
  echo "  git merge --no-ff origin/main -m 'merge: 并入最新 main（$(date +%F)）'"
  exit 0
fi

export GIT_AUTHOR_NAME="$BRANCH_AUTHOR" GIT_AUTHOR_EMAIL="$BRANCH_EMAIL"
export GIT_COMMITTER_NAME="$BRANCH_AUTHOR" GIT_COMMITTER_EMAIL="$BRANCH_EMAIL"

if ! git merge --no-ff --no-edit origin/main -m "merge: 并入最新 main（$(date +%F)）"; then
  echo "合并冲突：解决后 git add -A && git commit，再重跑本脚本" >&2
  exit 1
fi

NEW_HEAD="$(git rev-parse --short HEAD)"
echo "合并完成：${NEW_HEAD}（author=${BRANCH_AUTHOR}）"

if ! git push origin "$BRANCH"; then
  cat >&2 <<'HINT'
推送失败。若失败来自 pre-push 钩子（已知问题，见 AGENTS.md 提交前自检第 5 条）：
  1) 先跑 bash scripts/ci/check-cargo-fmt.sh（全仓口径）
  2) 再用 git push --no-verify origin <branch>
HINT
  exit 1
fi

cat <<EOF
已推送 $BRANCH → $NEW_HEAD

注意：这次 push 会作废该 PR 上已有的批准（dismiss_stale_reviews_on_push 仍开）。
所以合并节奏是：推完 → 等 check 绿（head 不再变）→ 请**非作者**批 → 立刻合。
`require_last_push_approval` 已于 2026-12-30 关闭，推送者本人若是 CODEOWNERS 也可以批，
但「PR 作者不能批自己的 PR」仍是平台硬规则。
EOF
