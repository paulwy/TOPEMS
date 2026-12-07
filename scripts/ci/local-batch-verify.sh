#!/usr/bin/env bash
# local-batch-verify.sh —— 本地批次收尾的一站式验证。
#
# 为什么需要它：glue 层的保真度分散在四个地方，单跑哪一个都不够——
#   1) 账本 --check / --selftest（自证是否真的存在、强度够不够）
#   2) mutation --env（需真实 DB 的 7 条 env-only 自证，CI runner 跑不了）
#   3) run-gate-selftests.sh（能进 runner 的 97 项）
#   4) 本机迁移基线（env 抽查的前置条件）
# 每批只跑其中一两项，就会漏掉 env 通道或漏掉账本自证。
#
# 用法：
#   bash scripts/ci/local-batch-verify.sh                # DSN 默认 dbname=topems_prod
#   bash scripts/ci/local-batch-verify.sh --dsn "dbname=topems_prod" --skip-runner
#
# 这**不是**门禁本身：它不挂 pre-push / CI（编排一份需要真实库的本地验证），
# 所以也不进覆盖率分母。失败即本批不可提交。
set -uo pipefail

cd "$(dirname "$0")/../.." || exit 2

DSN="dbname=topems_prod"
SKIP_RUNNER=0
while [ "$#" -gt 0 ]; do
  case "$1" in
    --dsn) DSN="$2"; shift 2 ;;
    --skip-runner) SKIP_RUNNER=1; shift ;;
    -h|--help) sed -n '2,18p' "$0"; exit 0 ;;
    *) echo "未知参数：$1" >&2; exit 2 ;;
  esac
done

fails=0
run_step() {
  local label="$1"; shift
  echo "── ${label}"
  if "$@"; then
    echo "   ✓ ${label}"
  else
    echo "   ✗ ${label}" >&2
    fails=$((fails + 1))
  fi
}

run_step "本机迁移基线（env 抽查前置）" \
  python3 scripts/audit_migration_state.py --gate --dsn "$DSN"
run_step "账本 --check" python3 scripts/ci/gate-selftest-coverage.py --check
run_step "账本 --selftest" python3 scripts/ci/gate-selftest-coverage.py --selftest
run_step "mutation --env（7 条 env-only 自证）" \
  python3 scripts/ci/mutation-spot-check.py --env --dsn "$DSN"

if [ "$SKIP_RUNNER" -eq 0 ]; then
  run_step "全量 runner（97 项）" bash scripts/ci/run-gate-selftests.sh
else
  echo "── 跳过全量 runner（--skip-runner）"
fi

if [ "$fails" -ne 0 ]; then
  echo "[local-batch] FAIL：${fails} 步未通过，本批不可提交" >&2
  exit 1
fi
echo "[local-batch] OK：迁移基线 + 账本 + env 抽查 + runner 全部通过"
