-- ============================================================
-- HRM 职级档位（joblevel）存量回填
--
-- 生成日期：2026-12-04　批次：hrm-grade-backfill-20261204
-- 规则：svc/hrm/src/shared/grade.rs（level → 档位码单一映射源）
--   level 1→P5，2→P6，3→M1，4→M2，5→M2；无岗位/档位映射为空。
--
-- 口径：
--   · 仅回填有标准岗位、且 joblevel 为空/空串的在职员工；已有档位不覆盖。
--   · 岗位置空的员工、系统账号 joblevel 保持空。
--   · 档位码与后端 shared::grade 保持一致；改映射须先改 grade.rs 再同步本脚本。
--
-- 幂等：重复执行不二次改写已有档位；前置备份由 /tmp/topems-pre-grade/ 提供。
-- ============================================================

\pset pager off

BEGIN;
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000001', true);

-- 段 A · 回填：岗位 level → 档位码
UPDATE hrm.employees e
SET joblevel = CASE p.level
        WHEN 1 THEN 'P5'
        WHEN 2 THEN 'P6'
        WHEN 3 THEN 'M1'
        WHEN 4 THEN 'M2'
        WHEN 5 THEN 'M2'
    END,
    updated_at = now()
FROM hrm.positions p
WHERE e.position_id = p.id
  AND e.deleted_at IS NULL
  AND (e.joblevel IS NULL OR e.joblevel = '');

-- 段 B · 复核视图
SELECT e.employee_number, e.name, p.name AS pos, p.level, e.joblevel
FROM hrm.employees e
LEFT JOIN hrm.positions p ON e.position_id = p.id
WHERE e.deleted_at IS NULL
ORDER BY e.employee_number;

-- 段 C · 尾部断言
DO $$
DECLARE
    bad_grade INTEGER; missing_grade INTEGER;
    valid TEXT[] := ARRAY['P5','P6','P7','P8','M1','M2'];
BEGIN
    -- 已挂岗位者档位必须合法
    SELECT count(*) INTO bad_grade FROM hrm.employees e
    WHERE e.deleted_at IS NULL AND e.position_id IS NOT NULL
      AND e.joblevel IS NOT NULL AND e.joblevel <> ''
      AND e.joblevel <> ALL (valid);

    -- 已挂岗位且能映射 level 者档位不能为空
    SELECT count(*) INTO missing_grade FROM hrm.employees e
    JOIN hrm.positions p ON e.position_id = p.id
    WHERE e.deleted_at IS NULL
      AND p.level IN (1,2,3,4,5)
      AND (e.joblevel IS NULL OR e.joblevel = '');

    IF bad_grade <> 0 THEN RAISE EXCEPTION '存在非法档位码：%', bad_grade; END IF;
    IF missing_grade <> 0 THEN RAISE EXCEPTION '可映射岗位仍缺档位：%', missing_grade; END IF;

    RAISE NOTICE '档位回填断言通过：挂岗员工档位合法且无缺失';
END $$;

COMMIT;
