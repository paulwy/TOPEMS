-- mes_oee_ratio_backfill：把设备 OEE 三率的历史「百分比」行换算成「0-1 比率」
--
-- 背景（#2563）：
--   `mes.equipment_oee` 的 `availability / performance / quality_rate / oee`
--   在现网是 `double precision`（`fixtures/full_schema_contract.sql` 12294 起的
--   CREATE TABLE；`20260926120000` 的 `CREATE TABLE IF NOT EXISTS` 对已存在的表是空操作，
--   所以列类型不会因为初始化脚本改成 numeric 而变化）。
--   旧实现 `calculate_oee` 返回「0-100 百分比」并原样写入这四列；
--   #2563 把写路径改成「0-1 比率」、读路径统一 ×100 展示。
--   若不做回填，历史行（0-100）会被读路径再乘 100，放大 100 倍。
--
-- 判据（宁可漏改、不可错改）：
--   · 只有 `> 1` 的值才必然是百分比（比率定义域是 [0,1]，不可能出现 > 1）；
--   · `0 < 值 <= 1` 属于两种口径都合法的歧义区（例如百分比口径下的 0.8%），
--     本迁移**不改**这些行，只把命中条数 RAISE NOTICE 出来，交人工判断；
--   · 值 <= 0 一律不动（0 在两种口径下都是 0）。
--
-- 幂等：换算后值必然 <= 1，重放不会再命中同一行；`UPDATE` 带 `WHERE 列 > 1` 兜底。
-- 可观测：每列分别输出「命中条数 / 歧义条数」，跑完在 `scripts/migrate.sh` 日志里可查。
--
-- 影响面：只做数据换算，不改表结构、不改列类型、不加约束。

DO $$
DECLARE
    rec record;
    hit_cnt bigint;
    amb_cnt bigint;
    total_hit bigint := 0;
    total_amb bigint := 0;
BEGIN
    IF to_regclass('mes.equipment_oee') IS NULL THEN
        RAISE NOTICE 'mes_oee_ratio_backfill: skipped, mes.equipment_oee 不存在';
        RETURN;
    END IF;

    -- 1. 先把歧义行报出来（不改），避免「看起来改完了其实留了个坑」。
    SELECT count(*) INTO amb_cnt
      FROM mes.equipment_oee
     WHERE (availability > 0 AND availability <= 1)
        OR (performance  > 0 AND performance  <= 1)
        OR (quality_rate > 0 AND quality_rate <= 1)
        OR (oee          > 0 AND oee          <= 1);
    total_amb := amb_cnt;
    IF amb_cnt > 0 THEN
        RAISE NOTICE 'mes_oee_ratio_backfill: % 行落在 (0,1] 歧义区，未自动换算，需人工确认口径', amb_cnt;
    END IF;

    -- 2. 逐列换算 > 1 的行（必然是按百分比写入的存量）。
    FOR rec IN
        SELECT * FROM (VALUES
            ('availability'), ('performance'), ('quality_rate'), ('oee')
        ) AS t(col)
    LOOP
        EXECUTE format(
            'SELECT count(*) FROM mes.equipment_oee WHERE %I > 1', rec.col)
            INTO hit_cnt;
        IF hit_cnt > 0 THEN
            EXECUTE format(
                'UPDATE mes.equipment_oee SET %I = %I / 100.0, updated_at = NOW() WHERE %I > 1',
                rec.col, rec.col, rec.col);
            RAISE NOTICE 'mes_oee_ratio_backfill: % 换算 % 行（>1 的百分比存量）', rec.col, hit_cnt;
            total_hit := total_hit + hit_cnt;
        ELSE
            RAISE NOTICE 'mes_oee_ratio_backfill: % 无需换算（无 >1 的存量）', rec.col;
        END IF;
    END LOOP;

    RAISE NOTICE 'mes_oee_ratio_backfill: 完成，共换算 % 列命中合计 % 行，歧义区 % 行未改',
        (SELECT count(*) FROM (VALUES ('availability'),('performance'),('quality_rate'),('oee')) AS t(col)),
        total_hit, total_amb;
END $$;
