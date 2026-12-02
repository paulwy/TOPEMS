-- 20261128005800 回滚：按 archive.rls_failclose_before_20261127 快照还原策略
--
-- 范围：batch = 'RLS-FAILCLOSE-WAVE6-CATALOG-20261129'
--   - action = 'dropped_public_read'  → 重建被废弃的公有行 SELECT 策略
--   - action = 'split_catalog'        → 先删本迁移新建的两条策略，再重建原 tenant_isolation_*
--   - action = 'tightened'            → 删新建的租户严格策略，再重建原策略
--
-- 数据侧：doc_service.files / templates 的空租户行归一化**不回滚**（与 B2 口径一致：
--   数据归一化属前向修复，快照 archive.rls_zero_tenant_backfill_before_20261129 可追溯）。
--
-- 事务：由 apply-forward.sh 单事务执行，本文件不含 BEGIN/COMMIT。

SET LOCAL search_path = pg_catalog, public, pg_temp;

DO $$
DECLARE
    r record;
    roles_txt text;
    sql text;
    n_restored int := 0;
BEGIN
    -- 1) 先移除本迁移新建的派生策略，避免与还原后的原策略叠加
    FOR r IN
        SELECT DISTINCT schemaname, tablename
        FROM archive.rls_failclose_before_20261127
        WHERE batch = 'RLS-FAILCLOSE-WAVE6-CATALOG-20261129'
          AND action IN ('split_catalog', 'tightened')
    LOOP
        EXECUTE format('DROP POLICY IF EXISTS %I ON %I.%I', 'rls_platform_read', r.schemaname, r.tablename);
        EXECUTE format('DROP POLICY IF EXISTS %I ON %I.%I', 'tenant_isolation_' || r.tablename, r.schemaname, r.tablename);
    END LOOP;

    -- 2) 按快照逐条还原
    FOR r IN
        SELECT *
        FROM archive.rls_failclose_before_20261127
        WHERE batch = 'RLS-FAILCLOSE-WAVE6-CATALOG-20261129'
        ORDER BY schemaname, tablename, policyname
    LOOP
        SELECT string_agg(CASE WHEN role_name = 'PUBLIC' THEN 'PUBLIC'
                               ELSE quote_ident(role_name) END, ', ')
          INTO roles_txt
          FROM unnest(r.roles) AS role_name;

        EXECUTE format('DROP POLICY IF EXISTS %I ON %I.%I', r.policyname, r.schemaname, r.tablename);

        sql := format('CREATE POLICY %I ON %I.%I AS %s FOR %s',
                      r.policyname, r.schemaname, r.tablename,
                      CASE WHEN r.permissive THEN 'PERMISSIVE' ELSE 'RESTRICTIVE' END,
                      r.polcmd);
        IF roles_txt IS NOT NULL AND roles_txt <> '' THEN
            sql := sql || format(' TO %s', roles_txt);
        END IF;
        IF r.qual_before IS NOT NULL THEN
            sql := sql || format(' USING (%s)', r.qual_before);
        END IF;
        IF r.with_check_before IS NOT NULL THEN
            sql := sql || format(' WITH CHECK (%s)', r.with_check_before);
        END IF;

        EXECUTE sql;
        n_restored := n_restored + 1;
    END LOOP;

    RAISE NOTICE '回滚完成：还原 % 条策略（batch=RLS-FAILCLOSE-WAVE6-CATALOG-20261129）', n_restored;
END $$;
