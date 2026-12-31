-- 回滚：20261231020000_mes_oee_ratio_backfill
--
-- 这是纯数据换算，没有任何结构变更，所以「回滚」就是把 0-1 比率乘回 0-100 百分比。
--
-- 前置条件 1 **由脚本断言**（不再只写在注释里）：
--   回填之后不得有新代码按 0-1 口径写入过这些列，否则回滚会把新数据放大 100 倍。
--   执行时把回填时刻通过 GUC 传入，脚本对 `updated_at > 该时刻` 的行数做硬拦截：
--     SET app.backfill_executed_at = '2026-12-31 12:00:00+08';
--     \i database/rollback/20261231020000_mes_oee_ratio_backfill.rollback.sql
--   GUC 未设置时脚本只告警不拦截（存量演练/离线环境），日志里必须留痕；
--   传了值且命中新写入行时直接 RAISE EXCEPTION，不做部分回滚。
--
-- 前置条件 2 无法用 SQL 断言，仍需人工确认：
--   回填之前那批处于 (0,1] 歧义区的行没有被人工处理过——否则它们会被再乘 100 放大。
--
-- 换算判据与前进方向对称：只把 `<= 1 且 > 0` 的行乘回 100，`> 1` 的行本来就是百分比、不动。
-- 两个脚本都逐列统计/更新，回滚日志同样按列给出命中条数。

DO $$
DECLARE
    rec record;
    hit_cnt bigint;
    v_ts_text text := current_setting('app.backfill_executed_at', true);
    v_ts timestamptz;
    v_after bigint;
BEGIN
    IF to_regclass('mes.equipment_oee') IS NULL THEN
        RAISE NOTICE 'skip: mes.equipment_oee 不存在';
        RETURN;
    END IF;

    IF v_ts_text IS NULL OR btrim(v_ts_text) = '' THEN
        RAISE WARNING 'mes_oee_ratio_backfill rollback: 未设置 app.backfill_executed_at，跳过「回填后是否已有 0-1 新写入」的前置校验，执行前请人工确认';
    ELSE
        v_ts := v_ts_text::timestamptz;
        EXECUTE format(
            'SELECT count(*) FROM mes.equipment_oee WHERE updated_at > %L', v_ts) INTO v_after;
        IF v_after > 0 THEN
            RAISE EXCEPTION 'mes_oee_ratio_backfill rollback 中止：回填时刻 % 之后有 % 行被更新，口径已混合，先人工盘点再执行',
                v_ts, v_after;
        END IF;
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
        ELSE
            RAISE NOTICE 'mes_oee_ratio_backfill rollback: % 无 0-1 行，无需处理', rec.col;
        END IF;
    END LOOP;
END $$;
