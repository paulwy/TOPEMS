#!/usr/bin/env bash
# =============================================================================
# migrate-local.sh — psql 直连重放，显式打开 RLS 系统通道
# =============================================================================
#
# 为什么需要这个入口：
#   `core_roles` 是 FORCE RLS 表，策略 `rls_tenant_isolation` 为
#       (COALESCE(current_setting('app.rls_system', true), 'off') = 'on')
#       OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
#   非 BYPASSRLS 账号（topems_owner）连上去默认读 0 行，所有「从 core_roles 取角色
#   再插 core_role_permissions」的历史迁移会静默 INSERT 0 行 —— 账本 success，
#   授权缺失，不报警（2026-12-04 查实，2026-12-09 离线对照量化：438 条）。
#
#   apply-forward.sh 已经在会话开头注入 SET app.rls_system = 'on'；
#   本脚本给「不用 apply-forward 的直连重放」补同一件事：每个文件执行前设置
#   app.rls_system 与系统租户 app.tenant_id。
#
# 严禁的做法（会反向破隔离）：
#     ALTER DATABASE <db> SET app.rls_system = 'on';   # ❌ 库级默认，所有连接都绕过租户隔离
#   注入必须落在「跑迁移的这个会话」里，不能落到库上。
#
# 用法：
#   bash scripts/migration/migrate-local.sh --db topems_scratch_tmp
#   bash scripts/migration/migrate-local.sh --db topems_scratch_tmp --no-context   # 复现空转（对照用）
#   bash scripts/migration/migrate-local.sh --db x --role topems_owner --stop-on-error
#
# 退出码：0 完成；1 参数/环境错误；2 psql 不可用
# =============================================================================
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
DB=""
ROLE="topems_owner"
TENANT="00000000-0000-0000-0000-000000000000"
WITH_CONTEXT=1
STOP_ON_ERROR=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --db) DB="$2"; shift 2 ;;
    --role) ROLE="$2"; shift 2 ;;
    --tenant) TENANT="$2"; shift 2 ;;
    --no-context) WITH_CONTEXT=0; shift ;;
    --stop-on-error) STOP_ON_ERROR=1; shift ;;
    -h|--help) sed -n '1,30p' "$0"; exit 0 ;;
    *) echo "未知参数: $1" >&2; exit 1 ;;
  esac
done

[[ -z "$DB" ]] && { echo "错误: 需要 --db <库名>" >&2; exit 1; }
command -v psql >/dev/null || { echo "错误: 未找到 psql" >&2; exit 2; }

ERRLOG="${MIGRATE_ERRLOG:-}"
if [[ -z "$ERRLOG" ]]; then
  ERRLOG="$(mktemp -t migrate-local.XXXXXX)"
  trap 'rm -f "$ERRLOG"' EXIT
else
  : > "$ERRLOG"
fi
# 允许替换迁移目录（负控时用被改写的副本）
MIG_DIR="${MIGRATE_DIR:-$ROOT/database/migrations}"

echo "== 直连重放 =="
echo "  库: $DB   角色: $ROLE   RLS 上下文: $([[ $WITH_CONTEXT == 1 ]] && echo '注入' || echo '不注入（对照）')"
if [[ "$WITH_CONTEXT" == 0 ]]; then
  echo "  ⚠️  --no-context 只在做对照实验时使用；这种模式下历史授权迁移会静默空转。"
fi

runfile() {
  local f="$1"
  local txn_args=()
  # 语义对齐：sqlx 与 apply-forward 都是「一个文件一个事务」，因此文件内
  # set_config(..., true)（is_local）的作用域覆盖整个文件，回填这类迁移能落库。
  # 裸 psql 默认逐语句自动提交，会让 set_config(true) 在语句结束时失效，
  # 于是 A/B 对照里的 A 侧少一大截——那不是「依赖外部注入」，是重放语义差。
  #
  # 但只有「自己写了 set_config(..., true)」的文件才套事务：存量链里有 341 条
  # 可容忍的 ERROR（如 public.vector 扩展未装），套上外层事务后第一条错误就会
  # 把该文件剩余语句全部作废（transaction is aborted），把 1636 个码打成 642。
  # 自带 BEGIN/COMMIT 的文件（三条存量告警）也不能套，否则文件内 COMMIT 会提前
  # 结掉外层事务。
  if head -20 "$f" | grep -qE '^[[:space:]]*BEGIN[[:space:]]*;'; then
    txn_args=()
  elif grep -qE "set_config\(.*,[[:space:]]*true[[:space:]]*\)" "$f"; then
    txn_args=(--single-transaction)
  fi
  # 注意 set -u 下空数组展开会报 unbound，必须用 ${arr[@]+...} 形式。
  local args=(${txn_args[@]+"${txn_args[@]}"} -q -v "ON_ERROR_STOP=$STOP_ON_ERROR" -d "$DB" -c "SET ROLE $ROLE;")
  # MIGRATE_NO_TENANT=1：完全不给 tenant 上下文（用于「硬依赖外部 tenant_id」的分类统计）
  [[ "${MIGRATE_NO_TENANT:-0}" == "1" ]] || args+=(-c "SET app.tenant_id = '$TENANT';")
  [[ "$WITH_CONTEXT" == 1 ]] && args+=(-c "SET app.rls_system = 'on';")
  # MIGRATE_TRACE=1：逐文件记录 core_role_permissions 的增量，用于「授权落在哪个文件」的路径矩阵
  if [[ -n "${MIGRATE_TRACE:-}" ]]; then
    local before after
    before="$(psql -q -d "$DB" -t -A -c "SELECT CASE WHEN to_regclass('public.core_role_permissions') IS NULL THEN 0 ELSE (SELECT count(*) FROM core_role_permissions) END" 2>/dev/null || echo 0)"
    psql "${args[@]}" -f "$f" >/dev/null 2>>"$ERRLOG"
    after="$(psql -q -d "$DB" -t -A -c "SELECT CASE WHEN to_regclass('public.core_role_permissions') IS NULL THEN 0 ELSE (SELECT count(*) FROM core_role_permissions) END" 2>/dev/null || echo 0)"
    printf '%s %s %s\n' "$(basename "$f")" "${before:-0}" "${after:-0}" >> "$MIGRATE_TRACE"
    return 0
  fi
  psql "${args[@]}" -f "$f" >/dev/null 2>>"$ERRLOG"
}

count=0
for f in "$MIG_DIR"/*.sql; do
  runfile "$f"
  count=$((count + 1))
done

ERRS="$(grep -c 'ERROR' "$ERRLOG" 2>/dev/null || echo 0)"
GRANTS="$(psql -q -d "$DB" -t -A -c 'SELECT count(*) FROM core_role_permissions' 2>/dev/null || echo 'n/a')"
PERMS="$(psql -q -d "$DB" -t -A -c 'SELECT count(*) FROM core_permissions' 2>/dev/null || echo 'n/a')"

echo "  文件: $count   ERROR: $ERRS"
echo "  core_permissions: $PERMS    core_role_permissions: $GRANTS"
if [[ "$ERRS" != "0" ]]; then
  echo "  错误明细（前 5 条）:"
  grep 'ERROR' "$ERRLOG" | head -5 | sed 's/^/    /'
fi

# 结论只对「带上下文」的重放有意义：为 0 说明注入没生效或链路本身断了
if [[ "$WITH_CONTEXT" == 1 && "$GRANTS" == "0" ]]; then
  echo "❌ 带上下文重放后 core_role_permissions 仍为 0，请检查 SET ROLE / GUC 是否生效" >&2
  exit 1
fi
exit 0
