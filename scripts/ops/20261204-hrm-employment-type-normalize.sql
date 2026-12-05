-- =============================================================================
-- 20261204 HRM 用工类型枚举值归一（kebab-case）
--
-- 规范：用工类型取值统一为 kebab-case；员工表 `employee_type` 与招聘职位
-- `employment_type` 同口径。下划线历史值一次性归一：
--   full_time  -> full-time
--   part_time  -> part-time
-- 其余取值（contractor / intern / contract / temporary 等）保持不变。
-- 幂等：重复执行不会二次改写；尾部断言不得残留下划线历史值。
--
-- 执行前备份：pg_dump -d <db> --data-only --schema=hrm > hrm-before-emptype.sql
-- =============================================================================

BEGIN;

-- 招聘职位用工类型
UPDATE hrm.job_openings
SET employment_type = CASE employment_type
        WHEN 'full_time' THEN 'full-time'
        WHEN 'part_time' THEN 'part-time'
        ELSE employment_type
    END,
    updated_at = NOW()
WHERE deleted_at IS NULL
  AND employment_type IN ('full_time', 'part_time');

-- 员工用工类型
UPDATE hrm.employees
SET employee_type = CASE employee_type
        WHEN 'full_time' THEN 'full-time'
        WHEN 'part_time' THEN 'part-time'
        ELSE employee_type
    END,
    updated_at = NOW()
WHERE deleted_at IS NULL
  AND employee_type IN ('full_time', 'part_time');

-- 断言：不得残留下划线历史取值
DO $$
DECLARE
    bad_openings INT;
    bad_employees INT;
BEGIN
    SELECT count(*) INTO bad_openings
    FROM hrm.job_openings
    WHERE deleted_at IS NULL AND employment_type IN ('full_time', 'part_time');
    IF bad_openings > 0 THEN
        RAISE EXCEPTION '招聘职位仍有 % 条下划线用工类型', bad_openings;
    END IF;

    SELECT count(*) INTO bad_employees
    FROM hrm.employees
    WHERE deleted_at IS NULL AND employee_type IN ('full_time', 'part_time');
    IF bad_employees > 0 THEN
        RAISE EXCEPTION '员工仍有 % 条下划线用工类型', bad_employees;
    END IF;
END $$;

COMMIT;

-- 核对视图
SELECT 'job_openings' AS src, employment_type AS type, count(*)
FROM hrm.job_openings WHERE deleted_at IS NULL GROUP BY employment_type
UNION ALL
SELECT 'employees', employee_type, count(*)
FROM hrm.employees WHERE deleted_at IS NULL GROUP BY employee_type
ORDER BY src, type;
