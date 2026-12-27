#!/usr/bin/env bash
# =============================================================
# 批 C-1：full-route-smoke 一键后端栈 + 真 token 化
# -------------------------------------------------------------
# 目标：起 8099 模块化单体（含全部嵌入服务）+ 校验真账号登录，
#       使 e2e smoke 走真 JWT，杜绝 mock token → 401 假失败。
#
# 用法：
#   ./scripts/dev/run-e2e-stack.sh up        # 起栈 + 健康校验
#   ./scripts/dev/run-e2e-stack.sh smoke     # 起栈后跑 full-route-smoke
#   ./scripts/dev/run-e2e-stack.sh login     # 仅校验真登录（需显式 E2E_USER/E2E_PASS）
#   ./scripts/dev/run-e2e-stack.sh stop      # 停 8099
#
# 复用：scripts/run_monolith.sh（8099 单体）、start-local.sh 默认账号。
# =============================================================
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$(dirname "$SCRIPT_DIR")")"
cd "$PROJECT_ROOT"

PORT="${PORT:-8099}"
API_URL="${API_URL:-http://localhost:$PORT}"
E2E_USER="${E2E_USER:-admin}"
E2E_PASS="${E2E_PASS:-}"
LOG="${LOG:-/tmp/topems_monolith_e2e.log}"

info() { echo -e "\033[0;36m[e2e-stack]\033[0m $*"; }
ok()   { echo -e "\033[0;32m[✓]\033[0m $*"; }
warn() { echo -e "\033[0;33m[!]\033[0m $*"; }
die()  { echo -e "\033[0;31m[✗]\033[0m $*" >&2; exit 1; }

[ -f .env ] && { set -a; . ./.env; set +a; }

check_port() { lsof -Pi ":$1" -sTCP:LISTEN -t >/dev/null 2>&1; }

# 从 DATABASE_URL 提取连接（供 psql 种子用）
db_dsn() {
  local pw; pw="$(echo "${DATABASE_URL:-}" | sed -E 's#.*:([^:@]+)@.*#\1#')"
  local host; host="$(echo "${DATABASE_URL:-}" | sed -E 's#.*@([^:/]+).*#\1#')"
  local db; db="$(echo "${DATABASE_URL:-}" | sed -E 's#.*/([^/?]+)(\?.*)?$#\1#')"
  echo "${pw}|${host}|${db}"
}

# 种子 e2e 账号 test_admin（复制 admin 凭据哈希，幂等）。
# 密码必须由 E2E_PASS 显式提供，不再内置默认弱口令。
seed_e2e_account() {
  IFS='|' read -r pw host db <<<"$(db_dsn)"
  if [ -z "${pw:-}" ]; then warn "未取到 DATABASE_URL，跳过 test_admin 种子"; return 0; fi
  # 生产库护栏：本函数把 admin 的 password_hash 复制给 e2e 账号，跑在生产库等于造出持有 admin 凭据的账号
  if [ "${db:-}" = "topems_prod" ] && [ "${E2E_ALLOW_PROD:-0}" != "1" ]; then
    die "拒绝向生产库 ${db} 种子 e2e 账号（会复制 admin 凭据）。改用测试库，或显式设置 E2E_ALLOW_PROD=1"
  fi
  # 部分数据流 spec（scm/srm/pm/gis/finance）用 admin + 固定开发口令真登录；dev 库里
  # admin 的口令与 E2E_PASS 不一致时，这些用例在登录阶段就红。默认同步（仅非生产库），
  # 想保留库里原口令时显式 E2E_SYNC_ADMIN=0。
  if [ "${E2E_SYNC_ADMIN:-1}" = "1" ] && [ -n "${E2E_PASS:-}" ]; then
    local ahash
    ahash=$(python3 -c "import bcrypt,sys;print(bcrypt.hashpw(sys.argv[1].encode(),bcrypt.gensalt(10)).decode())" "$E2E_PASS" 2>/dev/null || true)
    if [ -z "$ahash" ]; then
      warn "未装 python bcrypt，跳过 admin 口令同步（固定开发口令类 spec 仍会红）"
    else
      PGPASSWORD="$pw" psql -h "${host:-127.0.0.1}" -U topems_app -d "${db:-topems}" -q -v ON_ERROR_STOP=1 \
        -c "UPDATE iam.users SET password_hash='${ahash}' WHERE username='admin' AND deleted_at IS NULL;" >/dev/null 2>&1 \
        && ok "admin 口令已同步为 E2E_PASS（dev 专用，E2E_SYNC_ADMIN=0 可关）" \
        || warn "admin 口令同步失败"
    fi
  fi

  info "种子 e2e 账号 test_admin / employee（复制 admin 凭据哈希 + 租户成员关系）..."
  # 三处 schema 漂移是这里踩过的坑，改动前先看：
  #   1) 部署库 iam.users 没有 role_id 列（权限走 core_* 关联表；canonical
  #      database/init/06_iam_schema.sql 仍保留该列，属 init↔部署库的 schema 漂移，
  #      这里只写部署库真实存在的列，不依赖它）；
  #   2) iam.users.username 没有唯一约束，不能 ON CONFLICT (username)，只能 DELETE + INSERT；
  #   3) core_tenant_users 是 FORCE RLS，必须在一个事务里先 set_config('app.rls_system','on',true)
  #      才写得到；同时**超管也要有成员行**，否则 shared-auth 的 ensure_superuser_tenant_membership
  #      会判定「无权访问该租户」返 403（b3-list-render 等 spec 用 test_admin 正是踩这个）。
  local tenant="${DEFAULT_TENANT_ID:-00000000-0000-0000-0000-000000000001}"
  PGPASSWORD="$pw" psql -h "${host:-127.0.0.1}" -U topems_app -d "${db:-topems}" -q -v ON_ERROR_STOP=1 \
    -v tenant="$tenant" <<'SQL' >/dev/null 2>&1 \
    && ok "e2e 账号就绪（test_admin=超管 / employee=普通成员，密码同 admin）" \
    || warn "e2e 账号种子失败（admin 不存在或表结构变更）——b3/iam 类 spec 会失败"
BEGIN;
SELECT set_config('app.rls_system','on',true);
-- 先删成员行再删用户：core_tenant_users.user_id 外键若不带级联，顺序反了会因外键约束整段回滚
DELETE FROM public.core_tenant_users
 WHERE user_id IN (SELECT id FROM iam.users WHERE username IN ('test_admin','employee'));
DELETE FROM iam.users WHERE username = 'test_admin';
INSERT INTO iam.users (username,email,password_hash,full_name,status,email_verified,is_superuser)
SELECT 'test_admin','test_admin@test.local',password_hash,'E2E 管理员','active',true,true
  FROM iam.users WHERE username='admin' AND deleted_at IS NULL;
DELETE FROM iam.users WHERE username = 'employee';
INSERT INTO iam.users (username,email,password_hash,full_name,status,email_verified,is_superuser)
SELECT 'employee','employee@test.local',password_hash,'E2E 普通员工','active',true,false
  FROM iam.users WHERE username='admin' AND deleted_at IS NULL;
INSERT INTO public.core_tenant_users (tenant_id,user_id,email,role,status)
SELECT :'tenant', u.id, u.email,
       CASE WHEN u.username='test_admin' THEN 'owner' ELSE 'member' END, 'active'
  FROM iam.users u
 WHERE u.username IN ('test_admin','employee') AND u.deleted_at IS NULL;
COMMIT;
SQL
}

wait_health() {
  local tries="${1:-60}"
  info "等待 $API_URL/health ..."
  for ((i=1; i<=tries; i++)); do
    if curl -sf "$API_URL/health" >/dev/null 2>&1; then
      ok "$API_URL 健康（${i}/${tries}）"
      return 0
    fi
    sleep 2
  done
  die "$API_URL 未在 $((tries*2))s 内就绪，日志：$LOG"
}

up() {
  if check_port "$PORT"; then
    ok "8099 已在运行，跳过启动"
  else
    # debug 二进制缺失检测：run_monolith.sh 依赖 target/debug/topems-server
    if [ ! -x "$PROJECT_ROOT/target/debug/topems-server" ]; then
      warn "未找到 target/debug/topems-server，自动 cargo build（首次约 10+ 分钟）..."
      # shellcheck source=../lib/swagger-ui.sh
      source "$PROJECT_ROOT/scripts/lib/swagger-ui.sh"
      topems_ensure_swagger_ui_archive || exit 1
      SQLX_OFFLINE=true cargo build -p topems-server
    fi
    info "启动模块化单体（后台，日志 ${LOG}）..."
    nohup ./scripts/run_monolith.sh --daemon >"${LOG}" 2>&1 &
  fi
  wait_health 120
}

login() {
  [ -n "$E2E_PASS" ] || die "缺少 E2E_PASS：请显式设置测试账号密码（不再内置默认弱口令）"
  up
  seed_e2e_account
  info "校验真登录 ${E2E_USER}@$API_URL ..."
  local body
  body=$(curl -sf -X POST "$API_URL/api/core/iam/auth/login" \
    -H 'Content-Type: application/json' \
    -d "{\"username\":\"$E2E_USER\",\"password\":\"$E2E_PASS\"}" || true)
  local token
  token=$(echo "$body" | python3 -c "import sys,json;
try:
 d=json.load(sys.stdin); print((d.get('data') or {}).get('access_token') or (d.get('data') or {}).get('token') or '')
except Exception: print('')" 2>/dev/null || true)
  [ -n "$token" ] || die "真登录失败——IAM 不可用或账号未种子化。响应：${body:-<空>}。请先跑 DB 迁移并用 E2E_USER/E2E_PASS 显式提供账号。"
  ok "真登录成功（token 长度 ${#token}）——不会触发 mock fallback"
}

smoke() {
  login
  info "运行 full-route-smoke（API_URL=${API_URL}）..."
  ( cd apps/web && API_URL="$API_URL" pnpm exec playwright test e2e/ui/full-route-smoke.spec.ts --project=chromium --workers=1 --retries=0 )
}

stop() {
  if check_port "$PORT"; then
    local pid; pid=$(lsof -Pi ":$PORT" -sTCP:LISTEN -t | head -1)
    info "停止 8099 PID=$pid"; kill "$pid" 2>/dev/null || true
  else
    info "8099 未运行"
  fi
}

case "${1:-up}" in
  up) up;;
  login) login;;
  smoke) smoke;;
  stop) stop;;
  *) die "未知命令: $1（up|login|smoke|stop）";;
esac
