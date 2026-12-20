#!/usr/bin/env bash
# [Gate DRIFT] pre-push 触发器：
#   仅当本次推送涉及迁移相关路径时才执行 ledger-vs-DDL 漂移检查；
#   无关改动秒级跳过（git diff + grep，不连库）。
#   MIGRATION_DRIFT_FORCE=1 可强制运行（用于本地手动验证）。
# 真正的结构断言在 scripts/migration/check-ledger-ddl-drift.mjs（失败即非零退出）。
set -uo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR" || exit 1

RELEVANT_RE='^(database/(migrations|baseline|postgres|init)/|database/checksums\.txt|database/migration_drift_assertions\.json|scripts/migration/|scripts/ci/check-ledger-ddl-drift)'

# 推送范围基线统一走 scripts/lib/git-push-base.sh：新分支首推时没有 @{u}，
# 直接回退首提交会把全史文件都算成本次改动（#1813 只改两个 .md 也被判「涉及迁移」而强制连库）。
# shellcheck source=scripts/lib/git-push-base.sh
. "$ROOT_DIR/scripts/lib/git-push-base.sh"

# --selftest：跑检查器自测 + 验本 wrapper 的路径判据。用 here-string 而非管道，
# 避免 `git diff | grep -q` 在 pipefail 下被 SIGPIPE 判成「无改动」（恒 SKIP 的老病）。
if [ "${1:-}" = "--selftest" ]; then
  fail=0
  if ! node "$ROOT_DIR/scripts/migration/check-ledger-ddl-drift.mjs" --selftest; then
    echo "[Gate DRIFT] SELFTEST FAIL：检查器自测未通过"
    fail=1
  fi
  expect_path() { # path expect
    local got
    if grep -Eq "$RELEVANT_RE" <<< "$1"; then got=hit; else got=miss; fi
    if [ "$got" != "$2" ]; then
      echo "[Gate DRIFT] SELFTEST FAIL：路径 $1 判为 ${got}，期望 $2"
      fail=1
    fi
  }
  expect_path "database/migrations/20261202000001_x.sql" hit
  expect_path "database/checksums.txt" hit
  expect_path "database/migration_drift_assertions.json" hit
  expect_path "scripts/migration/check-ledger-ddl-drift.mjs" hit
  expect_path "apps/web/src/pages/orders.tsx" miss
  expect_path "svc/srm/src/lib.rs" miss
  # 只改文档的 PR 不该被判「涉及迁移」（#1813 误触发的现场就是这种改动面）
  expect_path "AGENTS.md" miss
  expect_path "docs/developer/git-workflow.md" miss
  if ! bash "$ROOT_DIR/scripts/lib/git-push-base.sh" --selftest; then
    echo "[Gate DRIFT] SELFTEST FAIL：推送范围基线解析未通过自测"
    fail=1
  fi
  if [ "$fail" -ne 0 ]; then exit 1; fi
  echo "[Gate DRIFT] SELFTEST PASS：检查器判据 12 态 + 路径过滤（迁移/清单命中，业务代码不误拦）"
  exit 0
fi

if [ -z "${MIGRATION_DRIFT_FORCE:-}" ]; then
  upstream="$(git rev-parse --abbrev-ref --symbolic-full-name '@{u}' 2>/dev/null || true)"
  base="$(resolve_push_base "$upstream")"

  # 注意：不能写成 `git diff ... | grep -Eq`。本脚本开了 set -o pipefail，
  # grep -q 命中即退出会让 git 收到 SIGPIPE（退出码 141），整条管道判失败，
  # 于是「有迁移变更」也被读成「没变更」→ 恒 SKIP。2026-12-01 实测复现：
  # 1243 个变更文件、其中 46 个迁移文件，仍打印 SKIP。必须先落地成变量再匹配。
  CHANGED="$(git diff --name-only "$base"...HEAD 2>/dev/null || true)"
  if ! grep -Eq "$RELEVANT_RE" <<< "$CHANGED"; then
    printf '\033[32m[Gate DRIFT] SKIP\033[0m 本次推送未涉及迁移/结构相关路径（database/migrations|baseline|checksums|scripts/migration|断言清单）\n'
    exit 0
  fi
  printf '\033[36m[Gate DRIFT]\033[0m 检测到迁移相关改动，执行 ledger-vs-DDL 漂移检查\n'
else
  printf '\033[36m[Gate DRIFT]\033[0m MIGRATION_DRIFT_FORCE=1，强制执行漂移检查\n'
fi

if ! command -v node >/dev/null 2>&1; then
  printf '\033[31m[Gate DRIFT] FAILED\033[0m 未找到 node（缺少运行环境，不允许静默跳过）\n'
  printf '  修复：安装 Node.js（brew install node）或确认 PATH 包含 node。\n'
  exit 1
fi

exec node scripts/migration/check-ledger-ddl-drift.mjs
