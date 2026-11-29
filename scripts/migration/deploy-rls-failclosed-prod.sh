#!/usr/bin/env bash
# =============================================================================
# deploy-rls-failclosed-prod.sh —— RLS fail-closed 生产一键发布
#
# 目的：生产恢复可达后，一条命令按既定顺序投放 B2 + wave1~6 + 结构收敛，
#       并在每步之后做前置/后置校验；任何一步失败立即停止并打印回滚命令。
#
# 顺序（不要调换）：
#   1) 20261128005000  B2 零 UUID 租户业务行归一化（数据先行）
#   2) 20261127260000  wave1 mes/erp        —— 版本低于水位，走 --apply-deferred 补投
#   3) 20261127270000  wave2 crm/qms/finance/hrm —— 同上
#   4) 20261128005500  wave3 public
#   5) 20261128005600  wave4 其余业务 schema
#   6) 20261128005700  wave5 iam/core
#   7) 20261201000000  wave6 目录表全局只读 + 空租户归一（含 DROP POLICY，需 --allow-destructive）
#   8) 20261201001000  public.search_recent 结构对齐
#
# 用法（在 prod 机器上，仓库 ~/topems）：
#   bash scripts/migration/deploy-rls-failclosed-prod.sh --plan      # 只打印计划
#   bash scripts/migration/deploy-rls-failclosed-prod.sh             # 正式投放
#   bash scripts/migration/deploy-rls-failclosed-prod.sh --verify    # 只做验收
#
# 约定：
#   - 迁移入口只走 scripts/migration/apply-forward.sh，不裸 psql 写账本；
#   - 生产必须带 PROD_CHANGE_TICKET；本脚本按版本给票；
#   - 幂等：已成功的版本自动跳过。
# =============================================================================
set -Eeuo pipefail

DB="${DB:-topems_prod}"
HEALTH_URL="${HEALTH_URL:-http://127.0.0.1:8099/health}"
LOGIN_URL="${LOGIN_URL:-http://127.0.0.1:8099/api/core/iam/auth/login}"
ADMIN_USER="${ADMIN_USER:-admin}"
ADMIN_PASS="${ADMIN_PASS:-Topems@2026}"
MODE="${1:-deploy}"

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$REPO_ROOT"

export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$PATH"
export PGHOST="${PGHOST:-/tmp}"
export PGUSER="${PGUSER:-xingzhai}"

PSQL=(psql -X -AqtF'|' "postgresql:///${DB}")

ticket_for() {
  case "$1" in
    20261128005000) echo "RLS-BACKFILL-20261127" ;;
    20261127260000|20261127270000|20261128005500|20261128005600|20261128005700) echo "RLS-FAILCLOSE-20261127" ;;
    20261201000000) echo "RLS-CATALOG-20261129" ;;
    20261201001000) echo "RLS-STRUCT-20261129" ;;
    *) echo "RLS-UNKNOWN" ;;
  esac
}

WATERMARK() { "${PSQL[@]}" -c "select coalesce(max(version),0) from public._sqlx_migrations where success"; }
APPLIED()   { "${PSQL[@]}" -c "select count(*) from public._sqlx_migrations where version=$1 and success"; }

ALL_VERSIONS=(20261128005000 20261127260000 20261127270000 20261128005500 20261128005600 20261128005700 20261201000000 20261201001000)

# 与本批无关的 pending 版本统一显式 defer：按仓库实际文件动态计算，
# 避免并行分支新增迁移后硬编码清单失效（apply-forward 遇到清单外 pending 会硬失败）。
compute_other_pending() {
  local exclude="$1" wm applied_file out=() v f
  wm="$(WATERMARK)"
  applied_file="$(mktemp)"
  "${PSQL[@]}" -c "select version from public._sqlx_migrations where success" > "$applied_file"
  for f in "$REPO_ROOT"/database/migrations/2*.sql; do
    v="$(basename "$f" | cut -c1-14)"
    [ "$v" \> "$wm" ] || continue
    grep -qx "$v" "$applied_file" && continue
    [ "$v" = "$exclude" ] && continue
    out+=("$v")
  done
  rm -f "$applied_file"
  if [ ${#out[@]} -eq 0 ]; then echo ""; else (IFS=,; echo "${out[*]}"); fi
}
# 每步单独计算：把「除当前目标外」的所有 pending 显式 defer，避免清单外 pending 硬失败
OTHER_PENDING=""

print_plan() {
  local wm; wm="$(WATERMARK)"
  echo "== 目标库：$DB  账本水位：$wm"
  for v in "${ALL_VERSIONS[@]}"; do
    local applied; applied="$(APPLIED "$v")"
    if [ "$applied" = "1" ]; then
      echo "   [已应用] $v"
    elif [ "$v" -lt "$wm" ] 2>/dev/null; then
      echo "   [补投]   $v  (低于水位，走 --apply-deferred，票 $(ticket_for "$v"))"
    else
      echo "   [正向]   $v  (票 $(ticket_for "$v"))"
    fi
  done
}

fail_stop() {
  local v="$1"
  echo "!! $v 投放失败，已停止后续步骤。" >&2
  echo "   回滚：先按 apply-forward 输出确认账本状态，再执行 database/rollback/${v}_*.rollback.sql" >&2
  exit 1
}

preflight() {
  echo "== 前置检查"
  local env_file="$REPO_ROOT/.env"
  if [ ! -f "$env_file" ]; then
    echo "!! 缺少 $env_file，无法确认租户上下文开关" >&2; exit 2
  fi
  if ! grep -qE '^TOPEMS_RLS_CTX=(1|true)$' "$env_file"; then
    echo "!! .env 未开启 TOPEMS_RLS_CTX=1。策略收口后旧二进制会把业务表读成 0 行。" >&2
    echo "   先发布新二进制：bash scripts/deploy/build-prod-mac.sh build && bash scripts/deploy/build-prod-mac.sh deploy" >&2
    exit 2
  fi
  echo "   TOPEMS_RLS_CTX=1 已配置"
  local code; code="$(curl -s -o /dev/null -w '%{http_code}' -m 8 "$HEALTH_URL" || true)"
  if [ "$code" != "200" ]; then
    echo "!! health 非 200（${code:-000}），服务未就绪，停止" >&2; exit 2
  fi
  echo "   health 200"
}

verify() {
  echo "== 验收"
  local code; code="$(curl -s -o /dev/null -w '%{http_code}' -m 10 "$HEALTH_URL" || true)"
  echo "   health: ${code:-000}"
  local body; body="$(curl -s -m 15 -X POST "$LOGIN_URL" -H 'Content-Type: application/json' \
        -d "{\"username\":\"$ADMIN_USER\",\"password\":\"$ADMIN_PASS\"}" || true)"
  if echo "$body" | grep -q '"access_token"'; then echo "   login: OK"; else echo "   login: FAIL ${body:0:120}"; fi
  echo "   零 UUID 业务行残留（crm.customers）：$("${PSQL[@]}" -c "select count(*) from crm.customers where tenant_id='00000000-0000-0000-0000-000000000000'" 2>/dev/null || echo 'n/a')"
  echo "   tenant_id IS NULL 旁路条数：$("${PSQL[@]}" -c "
      select count(*) from pg_policy p join pg_class c on c.oid=p.polrelid join pg_namespace n on n.oid=c.relnamespace
       where (coalesce(pg_get_expr(p.polqual,p.polrelid),'')||coalesce(pg_get_expr(p.polwithcheck,p.polrelid),'')) ilike '%tenant_id is null%'" 2>/dev/null || echo 'n/a')"
}

case "$MODE" in
  --plan|plan)
    print_plan
    ;;
  --verify|verify)
    verify
    ;;
  *)
    preflight
    print_plan
    read -r -p "确认按上述顺序投放？输入 YES 继续：" ok
    [ "$ok" = "YES" ] || { echo "已取消"; exit 1; }

    # 1) B2（正向）
    if [ "$(APPLIED 20261128005000)" != "1" ]; then
      OTHER_PENDING="$(compute_other_pending 20261128005000)"
      PROD_CHANGE_TICKET="$(ticket_for 20261128005000)" bash scripts/migration/apply-forward.sh \
        --db "$DB" --prod --only 20261128005000 --defer "$OTHER_PENDING" || fail_stop 20261128005000
    fi

    # 2)-3) wave1/2（补投，版本低于 B2 水位）
    for v in 20261127260000 20261127270000; do
      if [ "$(APPLIED "$v")" != "1" ]; then
        PROD_CHANGE_TICKET="$(ticket_for "$v")" bash scripts/migration/apply-forward.sh \
          --db "$DB" --prod --apply-deferred "$v" --ticket "$(ticket_for "$v")" || fail_stop "$v"
      fi
    done

    # 4)-6) wave3~5（正向）
    for v in 20261128005500 20261128005600 20261128005700; do
      if [ "$(APPLIED "$v")" != "1" ]; then
        OTHER_PENDING="$(compute_other_pending "$v")"
        PROD_CHANGE_TICKET="$(ticket_for "$v")" bash scripts/migration/apply-forward.sh \
          --db "$DB" --prod --only "$v" --defer "$OTHER_PENDING" || fail_stop "$v"
      fi
    done

    # 7)-8) wave6 + 结构收敛（wave6 含 DROP POLICY，需 allow-destructive）
    for v in 20261201000000 20261201001000; do
      if [ "$(APPLIED "$v")" != "1" ]; then
        OTHER_PENDING="$(compute_other_pending "$v")"
        args=(--db "$DB" --prod --only "$v" --defer "$OTHER_PENDING")
        [ "$v" = "20261201000000" ] && args+=(--allow-destructive="$v")
        PROD_CHANGE_TICKET="$(ticket_for "$v")" bash scripts/migration/apply-forward.sh "${args[@]}" || fail_stop "$v"
      fi
    done

    verify
    ;;
esac
