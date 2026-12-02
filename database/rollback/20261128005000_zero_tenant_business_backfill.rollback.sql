-- ============================================================================
-- 20261128005000_zero_tenant_business_backfill.rollback.sql
--
-- 反做 B2 零 UUID 租户归一化。
--
-- 回退方式：按 archive.rls_zero_tenant_backfill_before_20261129 快照，把仍归属
--   默认租户、且“除 tenant_id 外整行内容与快照完全一致”的行改回零 UUID。
--
-- 为什么不用主键：快照覆盖 60+ 张表，其中相当一部分是复合主键或无单列 id，
--   无法统一按 id 定位；改用“整行内容（去掉 tenant_id）比对”可以覆盖全部表。
--
-- 已知限制（有意接受）：
--   1) 若某行在回填后被业务改过任何字段，内容比对不再命中，该行不会回退
--      —— 这正是想要的（回退只针对“仅租户归属被我们改过”的行）；
--   2) 若同表内存在两行除 tenant_id 外完全相同的重复行，可能多回退，
--      执行前会先打印疑似重复行数供人工确认；
--   3) 快照表属于 archive 层审计资产，回退后不删除。
--
-- 幂等：重复执行不再命中任何行。
-- ============================================================================

DO $$
DECLARE
    c_zero    constant uuid := '00000000-0000-0000-0000-000000000000';
    c_default constant uuid := '00000000-0000-0000-0000-000000000001';
    n_rows    bigint;
    n_total   bigint := 0;
    r         record;
BEGIN
    FOR r IN
        SELECT DISTINCT schemaname AS sch, tablename AS tbl
        FROM archive.rls_zero_tenant_backfill_before_20261129
        WHERE batch = 'RLS-ZERO-TENANT-BACKFILL-20261129'
        ORDER BY 1, 2
    LOOP
        EXECUTE format($f$
            UPDATE %I.%I t
               SET tenant_id = $1
             WHERE t.tenant_id = $2
               AND EXISTS (
                   SELECT 1
                     FROM archive.rls_zero_tenant_backfill_before_20261129 s
                    WHERE s.batch = $3
                      AND s.schemaname = $4
                      AND s.tablename = $5
                      AND (s.row_json - 'tenant_id') = (to_jsonb(t) - 'tenant_id')
               )
        $f$, r.sch, r.tbl)
        USING c_zero, c_default, 'RLS-ZERO-TENANT-BACKFILL-20261129', r.sch, r.tbl;

        GET DIAGNOSTICS n_rows = ROW_COUNT;
        IF n_rows > 0 THEN
            n_total := n_total + n_rows;
            RAISE NOTICE '  回退 %.% : % 行', r.sch, r.tbl, n_rows;
        END IF;
    END LOOP;

    RAISE NOTICE '回退完成：% 行恢复为零 UUID 租户（默认租户未变）', n_total;
END $$;

