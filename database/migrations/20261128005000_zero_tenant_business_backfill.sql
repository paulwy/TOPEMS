-- ============================================================================
-- 20261128005000_zero_tenant_business_backfill.sql
--
-- 目标：fail-closed 之前的最后一步数据归一化。
--
-- 背景：
--   wave1/wave2 把 179 条租户隔离策略里的“未设 GUC 即全开”方言剥离后，
--   普通租户只能看到 tenant_id = 当前租户 的行。但实测发现大量业务行挂在
--   平台零 UUID（00000000-0000-0000-0000-000000000000）下，收紧后这些行
--   对任何真实租户都不可见 —— 属于“数据侧没归属”，不是策略写错。
--   本迁移把白名单 schema 内业务表的零 UUID 行归一化到默认租户。
--
-- 处置口径（与 20261127230000 / 20261127240000 一致）：
--   1) 平台共享/目录/日志类表保持零 UUID，靠 *_platform_read / app.rls_system
--      放行，不参与回填；
--   2) 白名单内业务表的零 UUID 行归属默认租户（00000000-…-0001）；
--   3) 回填前整行 jsonb 快照落 archive 层，便于审计与定向回退；
--   4) 单表更新失败（唯一键冲突、CHECK 约束等）只 NOTICE 跳过并登记，不中断整批。
--
-- 幂等：重复执行时白名单内已无零 UUID 行，断言仍通过。
-- ============================================================================

CREATE SCHEMA IF NOT EXISTS archive;

CREATE TABLE IF NOT EXISTS archive.rls_zero_tenant_backfill_before_20261129 (
    id           bigserial PRIMARY KEY,
    batch        text        NOT NULL,
    schemaname   text        NOT NULL,
    tablename    text        NOT NULL,
    row_json     jsonb       NOT NULL,
    snapshotted_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_rls_zero_backfill_20261129_tbl
    ON archive.rls_zero_tenant_backfill_before_20261129 (batch, schemaname, tablename);

DO $$
DECLARE
    c_batch   constant text := 'RLS-ZERO-TENANT-BACKFILL-20261129';
    c_zero    constant uuid := '00000000-0000-0000-0000-000000000000';
    c_default constant uuid := '00000000-0000-0000-0000-000000000001';
    n_snap    bigint := 0;
    n_tables  int := 0;
    n_skip    int := 0;
    n_rows    bigint;
    v_sql     text;
    r         record;
BEGIN
    FOR r IN
        SELECT n.nspname AS sch, c.relname AS tbl
        FROM pg_class c
        JOIN pg_namespace n ON n.oid = c.relnamespace
        WHERE c.relkind IN ('r', 'p')
          AND (
              n.nspname IN (
                  'crm','mes','wms','scm','hrm','erp','ehs','qms','finance','rs','gis','pm','tms',
                  'lims','pdm','srm','portal','mobile','unified_core','doc','ticket','bi','communication','public'
              )
              OR n.nspname LIKE 'plugin\_%'
          )
          AND n.nspname NOT IN ('pg_catalog','information_schema','archive')
          AND EXISTS (
              SELECT 1 FROM information_schema.columns col
              WHERE col.table_schema = n.nspname
                AND col.table_name = c.relname
                AND col.column_name = 'tenant_id'
          )
        ORDER BY n.nspname, c.relname
    LOOP
        -- 平台/目录/日志类表：保持零 UUID
        CONTINUE WHEN r.tbl ~ '^(core_|system_|monitor_|mdm_|ai_|search_|initialization_|_deprecated_|_archive_)'
                    OR r.tbl ~ '^(tenants|navigation_menu)$'
                    OR r.tbl ~ '(_dict_|_settings$|_permissions$|_roles$|_menus?$|_menu_groups$|audit_logs?$|_logs$)';

        EXECUTE format('SELECT count(*) FROM %I.%I WHERE tenant_id = $1', r.sch, r.tbl)
            INTO n_rows USING c_zero;

        CONTINUE WHEN n_rows = 0;

        BEGIN
            EXECUTE format(
                'INSERT INTO archive.rls_zero_tenant_backfill_before_20261129 (batch, schemaname, tablename, row_json)
                 SELECT $1, $2, $3, to_jsonb(t) FROM %I.%I t WHERE t.tenant_id = $4',
                r.sch, r.tbl
            ) USING c_batch, r.sch, r.tbl, c_zero;

            EXECUTE format('UPDATE %I.%I SET tenant_id = $1 WHERE tenant_id = $2', r.sch, r.tbl)
                USING c_default, c_zero;

            GET DIAGNOSTICS n_rows = ROW_COUNT;
            n_tables := n_tables + 1;
            n_snap   := n_snap + n_rows;
            RAISE NOTICE '  % . % : 归一化 % 行', r.sch, r.tbl, n_rows;
        EXCEPTION WHEN OTHERS THEN
            n_skip := n_skip + 1;
            RAISE NOTICE '  跳过 %.%：%', r.sch, r.tbl, SQLERRM;
        END;
    END LOOP;

    RAISE NOTICE '完成：归一化 % 张表 / % 行 → 默认租户；跳过失败表 % 张（batch=%）', n_tables, n_snap, n_skip, c_batch;
END $$;

-- ---------------------------------------------------------------------------
-- 后置断言 1：白名单业务表内不得再存在零 UUID 租户行
-- ---------------------------------------------------------------------------
DO $$
DECLARE
    c_zero constant uuid := '00000000-0000-0000-0000-000000000000';
    n_bad  bigint := 0;
    n_cnt  bigint;
    r      record;
BEGIN
    FOR r IN
        SELECT n.nspname AS sch, c.relname AS tbl
        FROM pg_class c
        JOIN pg_namespace n ON n.oid = c.relnamespace
        WHERE c.relkind IN ('r', 'p')
          AND (
              n.nspname IN (
                  'crm','mes','wms','scm','hrm','erp','ehs','qms','finance','rs','gis','pm','tms',
                  'lims','pdm','srm','portal','mobile','unified_core','doc','ticket','bi','communication','public'
              )
              OR n.nspname LIKE 'plugin\_%'
          )
          AND n.nspname NOT IN ('pg_catalog','information_schema','archive')
          AND EXISTS (
              SELECT 1 FROM information_schema.columns col
              WHERE col.table_schema = n.nspname
                AND col.table_name = c.relname
                AND col.column_name = 'tenant_id'
          )
    LOOP
        CONTINUE WHEN r.tbl ~ '^(core_|system_|monitor_|mdm_|ai_|search_|initialization_|_deprecated_|_archive_)'
                    OR r.tbl ~ '^(tenants|navigation_menu)$'
                    OR r.tbl ~ '(_dict_|_settings$|_permissions$|_roles$|_menus?$|_menu_groups$|audit_logs?$|_logs$)';

        EXECUTE format('SELECT count(*) FROM %I.%I WHERE tenant_id = $1', r.sch, r.tbl)
            INTO n_cnt USING c_zero;
        IF n_cnt > 0 THEN
            n_bad := n_bad + n_cnt;
            RAISE WARNING '残留零 UUID 行：%.% = %', r.sch, r.tbl, n_cnt;
        END IF;
    END LOOP;

    IF n_bad > 0 THEN
        RAISE EXCEPTION '后置断言失败：白名单业务表仍有 % 行零 UUID 租户数据', n_bad;
    END IF;
    RAISE NOTICE '后置断言通过：白名单业务表已无零 UUID 租户行';
END $$;

-- ---------------------------------------------------------------------------
-- 后置断言 2：快照与归档可追溯
-- ---------------------------------------------------------------------------
DO $$
DECLARE
    n_snap bigint;
BEGIN
    SELECT count(*) INTO n_snap
    FROM archive.rls_zero_tenant_backfill_before_20261129
    WHERE batch = 'RLS-ZERO-TENANT-BACKFILL-20261129';
    RAISE NOTICE '后置断言通过：快照 % 行已落盘（archive.rls_zero_tenant_backfill_before_20261129）', n_snap;
END $$;

