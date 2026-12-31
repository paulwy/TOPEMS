-- 回滚：20261231020000_mes_oee_ratio_backfill
--
-- 这是纯数据换算，没有任何结构变更，所以「回滚」就是把 0-1 比率乘回 0-100 百分比。
--
-- 使用前提（务必逐条确认，否则回滚本身会制造错数据）：
--   1. 回填之后**没有**新代码按 0-1 口径写入过这些列。判断方法：
--        SELECT count(*) FROM mes.equipment_oee WHERE updated_at > '<回填执行时刻>';
--      有结果说明混合了口径，本脚本不得执行，必须先人工盘点。
--   2. 回填之前那批处于 (0,1] 歧义区的行没有被人工处理过——否则它们会被再乘 100 放大。
--
-- 换算判据与前进方向对称：只把 `<= 1 且 > 0` 的行乘回 100，`> 1` 的行本来就是百分比、不动。

DO $$
DECLARE
    rec record;
    hit_cnt bigint;
BEGIN
    IF to_regclass('mes.equipment_oee') IS NULL THEN
        RAISE NOTICE 'skip: mes.equipment_oee 不存在';
        RETURN;
    END IF;

    FOR rec IN
        SELECT * FROM (VALUES
            ('availability'), ('performance'), ('quality_rate'), ('oee')
        ) AS t(col)
    LOOP
        EXECUTE format(
            'SELECT count(*) FROM mes.equipment_oee WHERE %I > 0 AND %I <= 1', rec.col, rec.col)
            INTO hit_cnt;
        IF hit_cnt > 0 THEN
            EXECUTE format(
                'UPDATE mes.equipment_oee SET %I = %I * 100.0, updated_at = NOW() WHERE %I > 0 AND %I <= 1',
                rec.col, rec.col, rec.col, rec.col);
            RAISE NOTICE 'mes_oee_ratio_backfill rollback: % 乘回 100，% 行', rec.col, hit_cnt;
        END IF;
    END LOOP;
END $$;
