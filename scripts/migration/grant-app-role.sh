#!/usr/bin/env bash
# grant-app-role.sh — 把新对象的权限补给应用角色（2026-11-30 事故防线）
#
# 背景：
#   生产迁移由超管 xingzhai 通过本地 socket 执行（apply-forward 的 PGUSER 默认值），
#   新建的表/序列属主是 xingzhai。而 pg_default_acl 只给 topems_owner 配了
#   「建对象自动授权给 topems_app」——于是 xingzhai 建出来的表 topems_app 没有权限：
#   /api/mes/anomaly/rules 直接 500 `permission denied for table anomaly_rules`。
#
# 处置：
#   1) 对所有业务 schema 做一次 GRANT（幂等，可反复跑）；
#   2) 给 xingzhai 补上同样的 ALTER DEFAULT PRIVILEGES，之后新对象自动授权；
#   3) 只动授权，不动 RLS 策略——越权数据仍由策略拦截。
#
# 用法：
#   bash scripts/migration/grant-app-role.sh                       # 默认 topems_prod / topems_app / xingzhai
#   DB=topems bash scripts/migration/grant-app-role.sh             # 本地 dev
#   DB=topems_prod APP_ROLE=topems_app OWNER_ROLE=xingzhai bash ...
set -euo pipefail

# 非交互 ssh / launchd 的 PATH 不含 brew（psql 会 not found）
export PATH="/opt/homebrew/bin:/usr/local/bin:${PATH}"

DB="${DB:-topems_prod}"
APP_ROLE="${APP_ROLE:-topems_app}"
OWNER_ROLE="${OWNER_ROLE:-xingzhai}"
PSQL=(psql -X -q -v ON_ERROR_STOP=1 "postgresql:///${DB}")

before="$("${PSQL[@]}" -Aqt -c "select count(*) from pg_class c join pg_namespace n on n.oid=c.relnamespace
  where n.nspname not like 'pg\_%' and n.nspname<>'information_schema' and c.relkind in ('r','p','v','m')
    and not has_table_privilege('${APP_ROLE}', c.oid, 'SELECT')")"
echo "[grant] 授权前，${APP_ROLE} 无 SELECT 权限的对象：${before}"

"${PSQL[@]}" <<SQL
DO \$\$
DECLARE s text;
BEGIN
  FOR s IN SELECT nspname FROM pg_namespace
            WHERE nspname NOT LIKE 'pg\_%' AND nspname <> 'information_schema'
  LOOP
    BEGIN
      EXECUTE format('GRANT USAGE ON SCHEMA %I TO ${APP_ROLE}', s);
      EXECUTE format('GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA %I TO ${APP_ROLE}', s);
      EXECUTE format('GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA %I TO ${APP_ROLE}', s);
      EXECUTE format('GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA %I TO ${APP_ROLE}', s);
      EXECUTE format('ALTER DEFAULT PRIVILEGES FOR ROLE ${OWNER_ROLE} IN SCHEMA %I GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO ${APP_ROLE}', s);
      EXECUTE format('ALTER DEFAULT PRIVILEGES FOR ROLE ${OWNER_ROLE} IN SCHEMA %I GRANT USAGE, SELECT ON SEQUENCES TO ${APP_ROLE}', s);
      EXECUTE format('ALTER DEFAULT PRIVILEGES FOR ROLE ${OWNER_ROLE} IN SCHEMA %I GRANT EXECUTE ON FUNCTIONS TO ${APP_ROLE}', s);
    EXCEPTION WHEN others THEN
      RAISE NOTICE 'skip %: %', s, SQLERRM;
    END;
  END LOOP;
END \$\$;
SQL

after="$("${PSQL[@]}" -Aqt -c "select count(*) from pg_class c join pg_namespace n on n.oid=c.relnamespace
  where n.nspname not like 'pg\_%' and n.nspname<>'information_schema' and c.relkind in ('r','p','v','m')
    and not has_table_privilege('${APP_ROLE}', c.oid, 'SELECT')")"
echo "[grant] 授权后仍无权限的对象：${after}（0 为正常）"
[ "${after}" = "0" ] || { echo "[grant] ❌ 仍有对象缺权限，需人工核对" >&2; exit 1; }
