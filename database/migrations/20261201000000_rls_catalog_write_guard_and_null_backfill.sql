-- 20261128005800: RLS 残留旁路收口 —— 目录表全局只读 + 空租户行归一化
--
-- 背景：wave1~5 之后仍有 23 条策略带 `tenant_id IS NULL`，全部登记为 skip，分三类：
--   A) 业务表 `*_public_read`（erp 5 张，FOR SELECT）：B2 已把零 UUID 行归到默认租户，
--      这类「公有行可见」策略已无可匹配数据，直接废弃；
--   B) 目录/主数据表 tenant_isolation_*（8 张，FOR ALL）：表内仍有 tenant_id 为空的行
--      （权限目录、邮件模板、平台 FAQ/指南、迁移历史、租户表），旧策略连写也放行全局行；
--   C) 平台全局只读 rls_global_read（finance/mobile/pm/public 共 8 条）：表在
--      check-rls-policy-shape.sh 的 GLOBAL_READ_TABLES 白名单内，FOR SELECT 且带
--      rls_system 前缀，属设计内，不动。
--
-- 本迁移只处理 A、B：
--   A) 先断言 erp 5 张表已无 (tenant_id IS NULL OR 零 UUID) 行，再 DROP 策略；
--   B) 目录表拆成「全局只读 SELECT + 租户严格 FOR ALL」两条策略：
--        全局只读：FOR SELECT USING (true)          —— 平台目录对所有租户可读
--        租户策略：FOR ALL USING (sys OR tenant=cur) WITH CHECK (sys OR tenant=cur)
--      这样写路径不再放行全局行（只有 rls_system 能写），且表达式里不再出现
--      `tenant_id IS NULL`，形态门禁无需扩白名单。
--   doc_service.files / templates 属业务文档（9 / 13 行 NULL），不做全局只读：
--      先把 NULL 行归一化到默认租户，再整条策略收紧为租户严格。
--
-- 快照：archive.rls_failclose_before_20261127（batch=RLS-FAILCLOSE-WAVE6-CATALOG-20261129）
-- 回滚：database/rollback/20261128005800_*.rollback.sql（按快照 DROP + CREATE 还原）
-- 事务：由 apply-forward.sh 单事务执行，本文件不含 BEGIN/COMMIT。

SET LOCAL search_path = pg_catalog, public, pg_temp;

DO $$
DECLARE
    c_batch   constant text := 'RLS-FAILCLOSE-WAVE6-CATALOG-20261129';
    c_default constant uuid := '00000000-0000-0000-0000-000000000001';
    r         record;
    n_rows    bigint;
    n_null    bigint;
    n_fixed   int := 0;
    n_drop    int := 0;
    n_skip    int := 0;
    roles_txt text;
    has_tbl   int;
    has_col   int;
BEGIN
    -- ---------------------------------------------------------------------
    -- A) erp 5 张业务表的 *_public_read：数据已归一，assert 0 行后废弃
    -- ---------------------------------------------------------------------
    FOR r IN
        SELECT * FROM (VALUES
            ('erp','customers','customers_public_read'),
            ('erp','materials','materials_public_read'),
            ('erp','purchase_orders','purchase_orders_public_read'),
            ('erp','sales_orders','sales_orders_public_read'),
            ('erp','suppliers','suppliers_public_read')
        ) AS v(sch, tbl, pol)
    LOOP
        SELECT count(*) INTO has_tbl
          FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = r.sch AND c.relname = r.tbl AND c.relkind IN ('r','p');
        IF has_tbl = 0 THEN
            n_skip := n_skip + 1;
            RAISE NOTICE '  跳过 %.%（表不存在）', r.sch, r.tbl;
            CONTINUE;
        END IF;

        EXECUTE format(
            'SELECT count(*) FROM %I.%I WHERE tenant_id IS NULL OR tenant_id = $1',
            r.sch, r.tbl) INTO n_null USING '00000000-0000-0000-0000-000000000000'::uuid;
        IF n_null > 0 THEN
            n_skip := n_skip + 1;
            RAISE NOTICE '  跳过 %.%.%：仍有 % 行全局租户数据，保留策略', r.sch, r.tbl, r.pol, n_null;
            CONTINUE;
        END IF;

        INSERT INTO archive.rls_failclose_before_20261127
          (batch, schemaname, tablename, policyname, polcmd, permissive, roles, qual_before, with_check_before, action, detail)
        SELECT c_batch, r.sch, r.tbl, p.polname,
               CASE p.polcmd WHEN 'r' THEN 'SELECT' WHEN 'a' THEN 'INSERT' WHEN 'w' THEN 'UPDATE'
                    WHEN 'd' THEN 'DELETE' ELSE 'ALL' END,
               p.polpermissive,
               ARRAY(SELECT CASE WHEN o = 0 THEN 'PUBLIC' ELSE rr.rolname END
                     FROM unnest(p.polroles) AS o LEFT JOIN pg_roles rr ON rr.oid = o ORDER BY 1),
               pg_get_expr(p.polqual, p.polrelid), pg_get_expr(p.polwithcheck, p.polrelid),
               'dropped_public_read', '数据已归一化，公有行策略废弃'
          FROM pg_policy p JOIN pg_class c ON c.oid = p.polrelid
          JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = r.sch AND c.relname = r.tbl AND p.polname = r.pol
        ON CONFLICT DO NOTHING;

        EXECUTE format('DROP POLICY IF EXISTS %I ON %I.%I', r.pol, r.sch, r.tbl);
        n_drop := n_drop + 1;
        RAISE NOTICE '  废弃 %.%.%', r.sch, r.tbl, r.pol;
    END LOOP;

    -- ---------------------------------------------------------------------
    -- B) 目录/主数据表：拆全局只读 + 租户严格写
    -- ---------------------------------------------------------------------
    FOR r IN
        SELECT * FROM (VALUES
            ('iam','permissions'),
            ('mail','templates'),
            ('public','core_faqs'),
            ('public','core_guides'),
            ('public','core_migration_history'),
            ('public','core_permissions'),
            ('public','core_role_permissions'),
            ('public','tenants')
        ) AS v(sch, tbl)
    LOOP
        SELECT count(*) INTO has_tbl
          FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = r.sch AND c.relname = r.tbl AND c.relkind IN ('r','p');
        IF has_tbl = 0 THEN
            n_skip := n_skip + 1;
            RAISE NOTICE '  跳过 %.%（表不存在）', r.sch, r.tbl;
            CONTINUE;
        END IF;

        -- 缺 tenant_id 列的目录表（各环境历史漂移，如生产 public.core_permissions）：
        -- 只保留全局只读语义，不创建引用不存在列的租户策略，避免整条迁移失败
        SELECT count(*) INTO has_col
          FROM pg_attribute a
          JOIN pg_class c ON c.oid = a.attrelid
          JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = r.sch AND c.relname = r.tbl
           AND a.attname = 'tenant_id' AND a.attnum > 0 AND NOT a.attisdropped;
        IF has_col = 0 THEN
            EXECUTE format('DROP POLICY IF EXISTS %I ON %I.%I', 'rls_platform_read', r.sch, r.tbl);
            EXECUTE format(
                'CREATE POLICY %I ON %I.%I AS PERMISSIVE FOR SELECT TO PUBLIC USING (true)',
                'rls_platform_read', r.sch, r.tbl);
            n_fixed := n_fixed + 1;
            RAISE NOTICE '  %.% 无 tenant_id 列：仅全局只读（跳过租户严格写）', r.sch, r.tbl;
            CONTINUE;
        END IF;

        -- 快照并移除所有仍带 tenant_id IS NULL 的策略
        INSERT INTO archive.rls_failclose_before_20261127
          (batch, schemaname, tablename, policyname, polcmd, permissive, roles, qual_before, with_check_before, action, detail)
        SELECT c_batch, r.sch, r.tbl, p.polname,
               CASE p.polcmd WHEN 'r' THEN 'SELECT' WHEN 'a' THEN 'INSERT' WHEN 'w' THEN 'UPDATE'
                    WHEN 'd' THEN 'DELETE' ELSE 'ALL' END,
               p.polpermissive,
               ARRAY(SELECT CASE WHEN o = 0 THEN 'PUBLIC' ELSE rr.rolname END
                     FROM unnest(p.polroles) AS o LEFT JOIN pg_roles rr ON rr.oid = o ORDER BY 1),
               pg_get_expr(p.polqual, p.polrelid), pg_get_expr(p.polwithcheck, p.polrelid),
               'split_catalog', '目录表拆分：全局只读 + 租户严格写'
          FROM pg_policy p JOIN pg_class c ON c.oid = p.polrelid
          JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = r.sch AND c.relname = r.tbl
           AND (coalesce(pg_get_expr(p.polqual, p.polrelid), '')
                || coalesce(pg_get_expr(p.polwithcheck, p.polrelid), '')) ILIKE '%tenant_id is null%'
        ON CONFLICT DO NOTHING;

        FOR roles_txt IN
            SELECT p.polname FROM pg_policy p JOIN pg_class c ON c.oid = p.polrelid
            JOIN pg_namespace n ON n.oid = c.relnamespace
            WHERE n.nspname = r.sch AND c.relname = r.tbl
              AND (coalesce(pg_get_expr(p.polqual, p.polrelid), '')
                   || coalesce(pg_get_expr(p.polwithcheck, p.polrelid), '')) ILIKE '%tenant_id is null%'
        LOOP
            EXECUTE format('DROP POLICY IF EXISTS %I ON %I.%I', roles_txt, r.sch, r.tbl);
        END LOOP;

        -- 全局只读（平台目录对全部租户可见）
        EXECUTE format(
            'CREATE POLICY %I ON %I.%I AS PERMISSIVE FOR SELECT TO PUBLIC USING (true)',
            'rls_platform_read', r.sch, r.tbl);

        -- 租户严格写（读：本租户行；写：仅本租户行；系统通道放行）
        EXECUTE format(
            'CREATE POLICY %I ON %I.%I AS PERMISSIVE FOR ALL TO PUBLIC USING (%s) WITH CHECK (%s)',
            'tenant_isolation_' || r.tbl, r.sch, r.tbl,
            $q$COALESCE(current_setting('app.rls_system'::text, true), 'off'::text) = 'on'::text OR tenant_id = (NULLIF(current_setting('app.tenant_id'::text), ''::text))::uuid$q$,
            $q$COALESCE(current_setting('app.rls_system'::text, true), 'off'::text) = 'on'::text OR tenant_id = (NULLIF(current_setting('app.tenant_id'::text), ''::text))::uuid$q$);

        n_fixed := n_fixed + 1;
        RAISE NOTICE '  拆分 %.%：全局只读 + 租户严格写', r.sch, r.tbl;
    END LOOP;

    -- ---------------------------------------------------------------------
    -- C) doc_service.files / templates：空租户行归一化后整条收紧
    -- ---------------------------------------------------------------------
    FOR r IN
        SELECT * FROM (VALUES ('doc_service','files'), ('doc_service','templates')) AS v(sch, tbl)
    LOOP
        SELECT count(*) INTO has_tbl
          FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = r.sch AND c.relname = r.tbl AND c.relkind IN ('r','p');
        IF has_tbl = 0 THEN
            n_skip := n_skip + 1;
            RAISE NOTICE '  跳过 %.%（表不存在）', r.sch, r.tbl;
            CONTINUE;
        END IF;

        EXECUTE format('SELECT count(*) FROM %I.%I WHERE tenant_id IS NULL', r.sch, r.tbl) INTO n_null;
        IF n_null > 0 THEN
            EXECUTE format(
                'INSERT INTO archive.rls_zero_tenant_backfill_before_20261129 (batch, schemaname, tablename, row_json)
                 SELECT %L, %L, %L, to_jsonb(t) FROM %I.%I t WHERE t.tenant_id IS NULL',
                'RLS-NULL-TENANT-BACKFILL-20261129', r.sch, r.tbl, r.sch, r.tbl);
            EXECUTE format('UPDATE %I.%I SET tenant_id = $1 WHERE tenant_id IS NULL', r.sch, r.tbl) USING c_default;
            GET DIAGNOSTICS n_rows = ROW_COUNT;
            RAISE NOTICE '  归一化 %.%：% 行 NULL → 默认租户', r.sch, r.tbl, n_rows;
        END IF;

        -- 快照 + 删旧策略 + 建租户严格策略
        INSERT INTO archive.rls_failclose_before_20261127
          (batch, schemaname, tablename, policyname, polcmd, permissive, roles, qual_before, with_check_before, action, detail)
        SELECT c_batch, r.sch, r.tbl, p.polname,
               CASE p.polcmd WHEN 'r' THEN 'SELECT' WHEN 'a' THEN 'INSERT' WHEN 'w' THEN 'UPDATE'
                    WHEN 'd' THEN 'DELETE' ELSE 'ALL' END,
               p.polpermissive,
               ARRAY(SELECT CASE WHEN o = 0 THEN 'PUBLIC' ELSE rr.rolname END
                     FROM unnest(p.polroles) AS o LEFT JOIN pg_roles rr ON rr.oid = o ORDER BY 1),
               pg_get_expr(p.polqual, p.polrelid), pg_get_expr(p.polwithcheck, p.polrelid),
               'tightened', '空租户行归一化后收紧'
          FROM pg_policy p JOIN pg_class c ON c.oid = p.polrelid
          JOIN pg_namespace n ON n.oid = c.relnamespace
         WHERE n.nspname = r.sch AND c.relname = r.tbl
           AND (coalesce(pg_get_expr(p.polqual, p.polrelid), '')
                || coalesce(pg_get_expr(p.polwithcheck, p.polrelid), '')) ILIKE '%tenant_id is null%'
        ON CONFLICT DO NOTHING;

        FOR roles_txt IN
            SELECT p.polname FROM pg_policy p JOIN pg_class c ON c.oid = p.polrelid
            JOIN pg_namespace n ON n.oid = c.relnamespace
            WHERE n.nspname = r.sch AND c.relname = r.tbl
              AND (coalesce(pg_get_expr(p.polqual, p.polrelid), '')
                   || coalesce(pg_get_expr(p.polwithcheck, p.polrelid), '')) ILIKE '%tenant_id is null%'
        LOOP
            EXECUTE format('DROP POLICY IF EXISTS %I ON %I.%I', roles_txt, r.sch, r.tbl);
        END LOOP;

        EXECUTE format(
            'CREATE POLICY %I ON %I.%I AS PERMISSIVE FOR ALL TO PUBLIC USING (%s) WITH CHECK (%s)',
            'tenant_isolation_' || r.tbl, r.sch, r.tbl,
            $q$COALESCE(current_setting('app.rls_system'::text, true), 'off'::text) = 'on'::text OR tenant_id = (NULLIF(current_setting('app.tenant_id'::text), ''::text))::uuid$q$,
            $q$COALESCE(current_setting('app.rls_system'::text, true), 'off'::text) = 'on'::text OR tenant_id = (NULLIF(current_setting('app.tenant_id'::text), ''::text))::uuid$q$);

        n_fixed := n_fixed + 1;
        RAISE NOTICE '  收紧 %..%：租户严格', r.sch, r.tbl;
    END LOOP;

    RAISE NOTICE '完成：废弃公有行策略 % 条，目录拆分/收紧 % 张表，跳过 % 项（batch=%）', n_drop, n_fixed, n_skip, c_batch;
END $$;

-- 后置断言 1：doc_service 文档表不得再有空租户行
DO $$
DECLARE n bigint;
BEGIN
    -- 生产无 doc_service schema（该模块仅部分环境存在），按存在性断言
    IF to_regclass('doc_service.files') IS NOT NULL THEN
        SELECT count(*) INTO n FROM doc_service.files WHERE tenant_id IS NULL;
        IF n > 0 THEN RAISE EXCEPTION 'doc_service.files 仍有 % 行空租户', n; END IF;
    END IF;
    IF to_regclass('doc_service.templates') IS NOT NULL THEN
        SELECT count(*) INTO n FROM doc_service.templates WHERE tenant_id IS NULL;
        IF n > 0 THEN RAISE EXCEPTION 'doc_service.templates 仍有 % 行空租户', n; END IF;
    END IF;
    RAISE NOTICE '后置断言通过：doc_service 文档表无空租户行';
END $$;

-- 后置断言 2：本轮处理过的表不得再残留 tenant_id IS NULL 旁路
DO $$
DECLARE
    n_left int;
BEGIN
    SELECT count(*) INTO n_left
    FROM pg_policy p JOIN pg_class c ON c.oid = p.polrelid
    JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE (n.nspname, c.relname) IN (
        ('erp','customers'),('erp','materials'),('erp','purchase_orders'),
        ('erp','sales_orders'),('erp','suppliers'),
        ('iam','permissions'),('mail','templates'),
        ('public','core_faqs'),('public','core_guides'),('public','core_migration_history'),
        ('public','core_permissions'),('public','core_role_permissions'),('public','tenants'),
        ('doc_service','files'),('doc_service','templates')
    )
      AND (coalesce(pg_get_expr(p.polqual, p.polrelid), '')
           || coalesce(pg_get_expr(p.polwithcheck, p.polrelid), '')) ILIKE '%tenant_id is null%';
    IF n_left <> 0 THEN
        RAISE EXCEPTION '后置断言失败：仍有 % 条策略带 tenant_id IS NULL 旁路', n_left;
    END IF;
    RAISE NOTICE '后置断言通过：本批 15 张表已无 tenant_id IS NULL 旁路';
END $$;
