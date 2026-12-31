-- mes_oee_ratio_backfill：把设备 OEE 三率的历史「百分比」行换算成「0-1 比率」
--
-- 背景（#2563）：
--   四列的现网类型**并不一致**，换算后的落库形态也因此不同：
--   · `availability` / `performance` / `oee` 仍是 `double precision`
--     （`fixtures/full_schema_contract.sql` 12294 起的 CREATE TABLE；
--     `20260926120000` 的 `CREATE TABLE IF NOT EXISTS` 对已存在的表是空操作，
--     且其后没有任何迁移把这三列改成 numeric）；
--   · `quality_rate` 自**已应用**的 `20261221205000_data_layer_hardening_tx.sql:2714`
--     起是 `numeric(18,4)`（`ALTER COLUMN quality_rate TYPE numeric(18,4) USING round(...,4)`），
--     `fixtures/full_schema_contract.sql` 是迁移前快照，不能当现网依据。
--   旧实现 `calculate_oee` 返回「0-100 百分比」并原样写入这四列；
--   #2563 把写路径改成「0-1 比率」、读路径统一 ×100 展示（`quality_rate` 按列类型读 Decimal）。
--   若不做回填，历史行（0-100）会被读路径再乘 100，放大 100 倍。
--
-- 换算精度：`列 / 100.0` 在 double precision 列上是二进制浮点，落到 numeric(18,4) 的
--   `quality_rate` 则按 4 位小数舍入（PostgreSQL numeric 除法与赋值都是「半数远离零」，
--   例如 62.505 -> 0.6251，不是银行家舍入）。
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
    col_hit bigint := 0;
    col_amb bigint := 0;
BEGIN
    IF to_regclass('mes.equipment_oee') IS NULL THEN
        RAISE NOTICE 'mes_oee_ratio_backfill: skipped, mes.equipment_oee 不存在';
        RETURN;
    END IF;

    -- 逐列统计并换算：歧义与命中都按「列」判定，避免行级口径下
    -- 「同一条记录里 quality_rate 改了、availability 没改」这种半改状态被报告掩盖。
    FOR rec IN
        SELECT * FROM (VALUES
            ('availability'), ('performance'), ('quality_rate'), ('oee')
        ) AS t(col)
    LOOP
        EXECUTE format(
            'SELECT count(*) FROM mes.equipment_oee WHERE %I > 0 AND %I <= 1',
            rec.col, rec.col) INTO amb_cnt;
        EXECUTE format(
            'SELECT count(*) FROM mes.equipment_oee WHERE %I > 1', rec.col) INTO hit_cnt;

        IF hit_cnt > 0 THEN
            EXECUTE format(
                'UPDATE mes.equipment_oee SET %I = %I / 100.0, updated_at = NOW() WHERE %I > 1',
                rec.col, rec.col, rec.col);
            RAISE NOTICE 'mes_oee_ratio_backfill: % 换算 % 行（>1 的百分比存量）', rec.col, hit_cnt;
            col_hit := col_hit + 1;
        ELSE
            RAISE NOTICE 'mes_oee_ratio_backfill: % 无需换算（无 >1 的存量）', rec.col;
        END IF;

        IF amb_cnt > 0 THEN
            RAISE NOTICE 'mes_oee_ratio_backfill: % 有 % 行落在 (0,1] 歧义区，该列未换算，需人工确认口径',
                rec.col, amb_cnt;
            col_amb := col_amb + 1;
        END IF;
    END LOOP;

    RAISE NOTICE 'mes_oee_ratio_backfill: 完成，% 列发生换算，% 列存在歧义行未改（明细见上）',
        col_hit, col_amb;
END $$;
