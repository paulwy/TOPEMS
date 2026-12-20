#!/usr/bin/env bash
# [Gate INSERT] pre-push 触发器：
#   仅当本次推送涉及迁移相关路径时才执行 INSERT 列数/语义形态检查；
#   无关改动秒级跳过（git diff + grep，不读文件不连库）。
#   MIGRATION_INSERT_SHAPE_FORCE=1 可强制运行（用于本地手动验证）。
# 真正的检查在 scripts/migration/check-insert-column-shape.mjs（失败即非零退出）。
set -uo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR" || exit 1

RELEVANT_RE='^(database/(migrations|baseline)/|svc/[^/]+/migrations/|migrations/|scripts/migration/check-insert-column-shape|scripts/ci/check-migration-insert-shape)'

# 与 check-ledger-ddl-drift.sh 共用推送范围基线的解析：新分支首推没有 @{u} 时
# 走目标分支的 merge-base，不再把全史文件当成本次改动。
# shellcheck source=scripts/lib/git-push-base.sh
. "$ROOT_DIR/scripts/lib/git-push-base.sh"

# --selftest：既跑真实检查器的自测，也证「本 wrapper 的路径判据」不哑不误拦。
# 历史上这里踩过 `git diff | grep -q` 在 pipefail 下被 SIGPIPE 判成「无改动」→ 恒 SKIP，
# 所以自测用 here-string 直接喂路径，不经过管道。
if [ "${1:-}" = "--selftest" ]; then
  fail=0
  if ! node "$ROOT_DIR/scripts/migration/check-insert-column-shape.mjs" --selftest; then
    echo "[Gate INSERT] SELFTEST FAIL：检查器自测未通过"
    fail=1
  fi
  case_path() {
    if grep -Eq "$RELEVANT_RE" <<< "$1"; then echo hit; else echo miss; fi
  }
  check_path() { # path expect(label)
    local got; got="$(case_path "$1")"
    if [ "$got" != "$2" ]; then
      echo "[Gate INSERT] SELFTEST FAIL：路径 $1 判为 ${got}，期望 $2"
      fail=1
    fi
  }
  check_path "database/migrations/20261202000001_x.sql" hit
  check_path "svc/srm/migrations/20261202000002_y.sql" hit
  check_path "migrations/local/x.sql" hit
  check_path "apps/web/src/pages/dashboard.tsx" miss
  check_path "svc/srm/src/lib.rs" miss
  # 只改文档的 PR 不该被判「涉及迁移」
  check_path "AGENTS.md" miss
  check_path "docs/developer/git-workflow.md" miss
  if ! bash "$ROOT_DIR/scripts/lib/git-push-base.sh" --selftest; then
    echo "[Gate INSERT] SELFTEST FAIL：推送范围基线解析未通过自测"
    fail=1
  fi
  if [ "$fail" -ne 0 ]; then exit 1; fi
  echo "[Gate INSERT] SELFTEST PASS：检查器自测 + 路径判据（迁移命中 / 业务代码不误拦）"
  exit 0
fi

if [ -z "${MIGRATION_INSERT_SHAPE_FORCE:-}" ]; then
  upstream="$(git rev-parse --abbrev-ref --symbolic-full-name '@{u}' 2>/dev/null || true)"
  base="$(resolve_push_base "$upstream")"

  # 同 check-ledger-ddl-drift.sh：`git diff | grep -Eq` 在 set -o pipefail 下会被 SIGPIPE
  # 判成失败（grep -q 命中即退出 → git 141），导致「有迁移改动」被读成「没改动」→ 恒 SKIP。
  CHANGED="$(git diff --name-only "$base"...HEAD 2>/dev/null || true)"
  if ! grep -Eq "$RELEVANT_RE" <<< "$CHANGED"; then
    printf '\033[32m[Gate INSERT] SKIP\033[0m 本次推送未涉及迁移文件（database/migrations|svc/*/migrations|migrations）\n'
    exit 0
  fi
  printf '\033[36m[Gate INSERT]\033[0m 检测到迁移相关改动，执行 INSERT 列数/语义检查\n'
else
  printf '\033[36m[Gate INSERT]\033[0m MIGRATION_INSERT_SHAPE_FORCE=1，强制执行 INSERT 形态检查\n'
fi

if ! command -v node >/dev/null 2>&1; then
  printf '\033[31m[Gate INSERT] FAILED\033[0m 未找到 node（缺少运行环境，不允许静默跳过）\n'
  printf '  修复：安装 Node.js（brew install node）或确认 PATH 包含 node。\n'
  exit 1
fi

exec node scripts/migration/check-insert-column-shape.mjs
