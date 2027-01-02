#!/usr/bin/env bash
# =============================================================================
# 初始化「CI 测试库」到当前迁移链最新状态（baseline 回放 + 前向迁移）。
#
# 为什么需要它：仓库里有一批直连数据库的用例（#[cfg(test)] + TEST_DATABASE_URL，
# 如 svc/finance 的 prepayment_voucher_db_tests）假定业务 schema、函数
# （finance.bootstrap_defaults）与权限/菜单等参考数据已存在。空库首条 INSERT 即
# `42P01 relation "public.core_tenants" does not exist`。
#
# 历史全量迁移链不闭合（有 <= 锚点的定向迁移），所以走 db-tests 已验证的路径：
# 1) anchors.json 取最大锚点 → baseline schema/ledger/data 三件套回放
# 2) 校验账本 max == 锚点（不一致直接失败，避免半截 schema 继续跑测试）
# 3) apply-forward.sh 按「> 锚点」前向迁移到最新
# 4) （可选）把对象授权/改属主给非超管测试角色
#
# 用法：
#   scripts/ci/init-test-db.sh --dsn <admin DSN> [--runtime-role <role>] [--create-roles]
#
#   --dsn           具备建库对象权限（superuser 或库属主）的 DSN，必填
#   --runtime-role  测试实际使用的角色（非超管）；给了才做 GRANT + ALTER OWNER
#   --create-roles  幂等创建 topems_app / topems_owner（NOLOGIN），迁移里的 GRANT/OWNER 依赖它
# =============================================================================
set -euo pipefail

DSN=""
RUNTIME_ROLE=""
CREATE_ROLES=0
MODE="apply"

usage() {
  sed -n '2,25p' "$0" | sed 's/^# \{0,1\}/ /'
  exit "${1:-0}"
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dsn) DSN="${2:-}"; shift 2 ;;
    --dsn=*) DSN="${1#*=}"; shift ;;
    --runtime-role) RUNTIME_ROLE="${2:-}"; shift 2 ;;
    --runtime-role=*) RUNTIME_ROLE="${1#*=}"; shift ;;
    --create-roles) CREATE_ROLES=1; shift ;;
    --selftest) MODE="selftest"; shift ;;
    -h|--help) usage 0 ;;
    *) echo "[init-test-db] 未知参数: $1" >&2; usage 1 ;;
  esac
done

# ── 判据拆成函数：--selftest 要能离线证明这些判据真的会判红 ─────────────────
# 只测「连库后」的行为没法离线跑（要真库），所以把可在本地验证的部分独立出来：
# 锚点解析、基线三件套存在性、runtime_role 标识符校验。参数契约用子进程反证。
resolve_anchor() {
  python3 -c "import json; d=json.load(open('database/baseline/anchors.json')); print(max(a['anchor_version'] for a in d['anchors']))"
}

baseline_assets() {
  local anchor="$1"
  printf '%s\n' \
    "database/baseline/prod_schema_${anchor}.sql.gz" \
    "database/baseline/prod_ledger_${anchor}.sql" \
    "database/baseline/baseline_${anchor}_data.sql.gz"
}

check_baseline_assets() {
  local anchor="$1" f missing=0
  while IFS= read -r f; do
    if [[ ! -f "$f" ]]; then echo "[init-test-db] 缺基线资产 $f" >&2; missing=1; fi
  done < <(baseline_assets "$anchor")
  return "$missing"
}

# 角色名要拼进 format('… OWNER TO %I', '<role>')，引号/分号会变成注入面。
valid_runtime_role() {
  [[ "$1" =~ ^[a-z_][a-z0-9_]*$ ]]
}

selftest() {
  local bad=0 rc out anchor

  # 1) -h 必须 exit 0（参数面板被 sed 切片，坏掉就会打空）
  if ! bash "$0" -h >/dev/null 2>&1; then
    echo "[selftest] FAIL: -h 未返回 0" >&2; bad=1
  fi

  # 2) 缺 --dsn 必须判红且给出可读原因
  out=$(bash "$0" 2>&1) && rc=0 || rc=$?
  if [[ $rc -eq 0 || "$out" != *"必须给 --dsn"* ]]; then
    echo "[selftest] FAIL: 缺 --dsn 未判红（rc=${rc}）" >&2; bad=1
  fi

  # 3) 未知参数必须判红（否则拼错 --runtime-role 会静默走成默认全权限路径）
  out=$(bash "$0" --bogus 2>&1) && rc=0 || rc=$?
  if [[ $rc -eq 0 || "$out" != *"未知参数"* ]]; then
    echo "[selftest] FAIL: 未知参数未判红（rc=${rc}）" >&2; bad=1
  fi

  # 4) 锚点可解析且是 14 位版本号；三件套齐备（缺一个就该在任何库上先红）
  anchor=$(resolve_anchor) || { echo "[selftest] FAIL: 锚点解析失败" >&2; bad=1; }
  if [[ -n "${anchor:-}" && ! "$anchor" =~ ^[0-9]{14}$ ]]; then
    echo "[selftest] FAIL: 锚点形态非法: $anchor" >&2; bad=1
  fi
  if [[ -n "${anchor:-}" ]] && ! check_baseline_assets "$anchor" 2>/dev/null; then
    echo "[selftest] FAIL: 基线三件套缺失（anchor=${anchor}）" >&2; bad=1
  fi
  # 反证：伪造一个不存在的锚点必须报缺资产，证明校验不是恒真
  if check_baseline_assets "19000101000000" >/dev/null 2>&1; then
    echo "[selftest] FAIL: 不存在的锚点未报缺资产（校验恒真）" >&2; bad=1
  fi

  # 5) 角色标识符校验双向：合法名通过、注入形态拒绝
  valid_runtime_role topems_app || { echo "[selftest] FAIL: 合法角色名被拒" >&2; bad=1; }
  if valid_runtime_role 'bad;role'; then
    echo "[selftest] FAIL: 非法角色名未被拒（注入面）" >&2; bad=1
  fi

  if [[ $bad -ne 0 ]]; then
    echo "[selftest] init-test-db 自证失败" >&2
    return 1
  fi
  echo "[selftest] init-test-db 自证通过：参数契约 3 项 + 锚点/资产 2 项 + 角色标识符 2 项"
  return 0
}

if [[ "$MODE" == "selftest" ]]; then
  selftest
  exit $?
fi

[[ -n "$DSN" ]] || { echo "[init-test-db] 必须给 --dsn" >&2; exit 1; }
command -v psql >/dev/null || { echo "[init-test-db] 缺 psql" >&2; exit 1; }

cd "$(git rev-parse --show-toplevel)"

ANCHOR="$(resolve_anchor)"
check_baseline_assets "$ANCHOR" || exit 1
echo "[init-test-db] anchor=${ANCHOR}"

SCHEMA="database/baseline/prod_schema_${ANCHOR}.sql.gz"
LEDGER="database/baseline/prod_ledger_${ANCHOR}.sql"
DATA="database/baseline/baseline_${ANCHOR}_data.sql.gz"

# 基线与 bootstrap_schemas.sql 的 schema 清单必须一致：dump 回放时 CREATE SCHEMA 被过滤，
# schema 只认 bootstrap 一个入口，漂移会在 CREATE TABLE <缺的 schema>.* 上以 42P01 暴露
# （K55：plugin_finance 漏建即此形态）。前置成毫秒级比对，不再等回放报错。
python3 scripts/db/check-baseline-schema-drift.py

if [[ "$CREATE_ROLES" == "1" ]]; then
  for r in topems_app topems_owner; do
    psql "$DSN" -v ON_ERROR_STOP=1 -q -c "SELECT 1 FROM pg_roles WHERE rolname='$r'" | grep -q 1 \
      || psql "$DSN" -v ON_ERROR_STOP=1 -q -c "CREATE ROLE $r NOLOGIN;"
  done
fi

# schema 唯一创建入口；基线 dump 重复 CREATE SCHEMA 会在 ON_ERROR_STOP 下中止。
psql "$DSN" -v ON_ERROR_STOP=1 -q -f database/scripts/bootstrap_schemas.sql
# 基线 dump 里的 CREATE EXTENSION 必须滤掉：扩展只能由 bootstrap_schemas.sql（超管身份）落，
# 而 topems_test 自 #2744 起是 NOSUPERUSER，回放 dump 时会以
# 「permission denied to create extension "pg_stat_statements" / Must be superuser」整步红。
# 只滤 CREATE 行、保留 COMMENT ON EXTENSION（后者对测试库无副作用且无需超管）。
gzip -dc "$SCHEMA" | grep -v -E '^(COMMENT ON EXTENSION |CREATE EXTENSION |SET transaction_timeout|CREATE SCHEMA )' \
  | psql "$DSN" -v ON_ERROR_STOP=1 -q
psql "$DSN" -v ON_ERROR_STOP=1 -q -f "$LEDGER"
gzip -dc "$DATA" | grep -v '^SET transaction_timeout' | psql "$DSN" -v ON_ERROR_STOP=1 -q

LEDGER_MAX="$(psql "$DSN" -Atc "SELECT max(version) FROM _sqlx_migrations WHERE success")"
test "$LEDGER_MAX" = "$ANCHOR" \
  || { echo "[init-test-db] FAIL: 账本 max=${LEDGER_MAX} 与锚点 ${ANCHOR} 不一致" >&2; exit 1; }

# 前向迁移到最新（隔离演练库自动注入闸门 GUC）。
psql "$DSN" -v ON_ERROR_STOP=1 -q -f database/scripts/bootstrap_schemas.sql
bash scripts/migration/apply-forward.sh --dsn "$DSN" --drill-gate-guc-auto

# 基线快照里残留 prod 侧 sqlx 测试框架数据（_sqlx_test.databases 表 + database_ids 序列），
# 属主是 prod 超级用户，测试角色无权改写，#[sqlx::test] 会以
# 「must be owner of table databases」失败。故在前向迁移之后清掉，让 sqlx 首次运行时
# 以测试角色自行重建。CI 库是一次性演练库。
psql "$DSN" -v ON_ERROR_STOP=1 -q -c "DROP SCHEMA IF EXISTS _sqlx_test CASCADE"

if [[ -n "$RUNTIME_ROLE" ]]; then
  # 角色名必须是合法标识符：后面要拼进 format('… OWNER TO %I', '<role>')，不能带引号/分号。
  valid_runtime_role "$RUNTIME_ROLE" \
    || { echo "[init-test-db] runtime_role 不是合法标识符: $RUNTIME_ROLE" >&2; exit 1; }
  # 授权给非超管测试角色：动态遍历 schema/表/序列 + 5 自愈 schema CREATE + 默认权限。
  psql "$DSN" -v ON_ERROR_STOP=1 -v runtime_role="$RUNTIME_ROLE" -f scripts/db/grant-topems-app.sql

  # 注意：psql 的 :'var' 变量替换在 dollar-quoted 函数体里不生效（本仓库 db-tests 因此
  # 直接写死角色名）。这里改为把角色字面量拼进临时 SQL 文件，保持单一实现又能参数化。
  ROLE_SQL="$(mktemp)"
  trap 'rm -f "$ROLE_SQL"' EXIT
  cat > "$ROLE_SQL" <<SQL
DO \$\$
DECLARE r RECORD;
BEGIN
  FOR r IN
    SELECT schemaname, tablename FROM pg_tables
    WHERE schemaname NOT IN ('pg_catalog','information_schema')
      AND schemaname NOT LIKE 'pg_toast%'
  LOOP
    EXECUTE format('ALTER TABLE %I.%I OWNER TO %I', r.schemaname, r.tablename, '${RUNTIME_ROLE}');
  END LOOP;
  FOR r IN
    SELECT sequence_schema, sequence_name FROM information_schema.sequences
    WHERE sequence_schema NOT IN ('pg_catalog','information_schema')
  LOOP
    EXECUTE format('ALTER SEQUENCE %I.%I OWNER TO %I', r.sequence_schema, r.sequence_name, '${RUNTIME_ROLE}');
  END LOOP;
END \$\$;
SQL
  # 夹具大量使用 TRUNCATE … RESTART IDENTITY（全仓上千处），该语法要求调用者是表/序列属主，
  # 只授 TRUNCATE 不够（会报 must be owner of table xxx）。把业务表与序列属主转给测试角色；
  # FORCE RLS 对属主同样生效，因此 RLS 验证语义不变（用例经 Db::scope_system() 走系统通道）。
  psql "$DSN" -v ON_ERROR_STOP=1 -q -f "$ROLE_SQL"

  cat > "$ROLE_SQL" <<SQL
DO \$\$
DECLARE r RECORD;
BEGIN
  FOR r IN
    SELECT table_schema, table_name FROM information_schema.tables
    WHERE table_type = 'BASE TABLE'
      AND table_schema NOT IN ('pg_catalog','information_schema')
      AND table_schema NOT LIKE 'pg_toast%'
  LOOP
    EXECUTE format('GRANT TRUNCATE ON %I.%I TO %I', r.table_schema, r.table_name, '${RUNTIME_ROLE}');
  END LOOP;
  FOR r IN
    SELECT n.nspname AS s, p.proname AS f,
           pg_get_function_identity_arguments(p.oid) AS a
    FROM pg_proc p
    JOIN pg_namespace n ON n.oid = p.pronamespace
    WHERE n.nspname NOT IN ('pg_catalog','information_schema')
  LOOP
    EXECUTE format('GRANT EXECUTE ON FUNCTION %I.%I(%s) TO %I', r.s, r.f, r.a, '${RUNTIME_ROLE}');
  END LOOP;
END \$\$;
SQL
  # 测试库专用补充：TRUNCATE 与函数 EXECUTE（生产运行角色口径不含 TRUNCATE；仅 CI 测试角色）。
  psql "$DSN" -v ON_ERROR_STOP=1 -q -f "$ROLE_SQL"
  echo "[init-test-db] ✅ 已初始化并授权（anchor=${ANCHOR}, runtime_role=${RUNTIME_ROLE}）"
else
  echo "[init-test-db] ✅ 已初始化（anchor=${ANCHOR}，未指定 runtime_role，测试以 DSN 自带角色连接）"
fi
