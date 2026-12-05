-- =============================================================================
-- 20261204 HRM 员工工号存量一次性规整（号段统一）
--
-- 背景：工号仅存于 hrm.employees.employee_number；合同/考勤/薪资/绩效/培训等
--       历史单据全部通过 employee_id（UUID）外键关联，不冗余工号，因此规整工号
--       不切断历史关联。本脚本一次性把存量非规范工号归入规范号段。
--
-- 号段分层（与 svc/hrm/src/shared/grade.rs 单一映射源一致）：
--   - 系统保留段 EMP0000：系统账号隔离，不占员工段、不进人力/薪资统计。
--   - 正式员工段 EMP1001+：在职员工连续递增。
--   - 已归档（软删）记录工号保持原样、不回收不重排。
--
-- 执行前务必备份：
--   pg_dump -d <db> --data-only --schema=hrm > hrm-before-empno-normalize.sql
-- 生产顺序：备份 → 本段 A dry-run 核对 → 执行段 B/C → 部署后 API 复核。
-- =============================================================================

-- -----------------------------------------------------------------------------
-- 段 A：dry-run 预览（不写库）。列出存活的非规范工号与系统账号，人工核对映射。
-- -----------------------------------------------------------------------------
SELECT
    e.employee_number        AS 当前工号,
    e.name,
    CASE
        WHEN e.employee_type IS NULL AND e.remark LIKE '%系统账号%' THEN '系统账号 → EMP0000'
        ELSE '正式员工 → 员工段续号'
    END AS 规整去向
FROM hrm.employees e
WHERE e.deleted_at IS NULL
  AND (
        e.employee_number !~ '^EMP[0-9]{4}$'
        OR e.employee_number = 'EMP0001'
  )
ORDER BY e.name;

-- =============================================================================
-- 段 B：事务内规整
-- =============================================================================
BEGIN;

-- B1 系统账号规整到保留段 EMP0000（识别：无用工类型 + 备注含“系统账号”）。
UPDATE hrm.employees
SET employee_number = 'EMP0000',
    updated_at      = now()
WHERE deleted_at IS NULL
  AND employee_type IS NULL
  AND remark LIKE '%系统账号%'
  AND employee_number <> 'EMP0000';

-- B2 非规范正式员工：在员工段（序号 ≥1001）取当前最大号 +1 起连续续号。
WITH seg_max AS (
    SELECT COALESCE(MAX(CAST(SUBSTRING(employee_number FROM 4) AS BIGINT)), 1000) AS max_no
    FROM hrm.employees
    WHERE deleted_at IS NULL
      AND employee_number ~ '^EMP[0-9]{4}$'
      AND CAST(SUBSTRING(employee_number FROM 4) AS BIGINT) >= 1001
),
bad AS (
    SELECT id,
           ROW_NUMBER() OVER (ORDER BY name) AS rn
    FROM hrm.employees
    WHERE deleted_at IS NULL
      AND NOT (employee_type IS NULL AND remark LIKE '%系统账号%')
      AND employee_number !~ '^EMP[0-9]{4}$'
)
UPDATE hrm.employees e
SET employee_number = 'EMP' || lpad((s.max_no + b.rn)::text, 4, '0'),
    updated_at      = now()
FROM bad b, seg_max s
WHERE e.id = b.id;

-- -----------------------------------------------------------------------------
-- 段 C：断言。任一不满足则整体回滚。
-- -----------------------------------------------------------------------------
DO $$
DECLARE
    bad_count  INT;
    dup_count  INT;
    sys_count  INT;
BEGIN
    -- C1 除系统保留号外，存活工号必须全部匹配 EMPdddd。
    SELECT count(*) INTO bad_count
    FROM hrm.employees
    WHERE deleted_at IS NULL
      AND employee_number <> 'EMP0000'
      AND employee_number !~ '^EMP[0-9]{4}$';
    IF bad_count > 0 THEN
        RAISE EXCEPTION '规整后仍有 % 个非规范工号', bad_count;
    END IF;

    -- C2 存活工号不得重复（唯一索引兜底，脚本再断言一次）。
    SELECT count(*) INTO dup_count
    FROM (
        SELECT employee_number
        FROM hrm.employees
        WHERE deleted_at IS NULL
        GROUP BY employee_number
        HAVING count(*) > 1
    ) d;
    IF dup_count > 0 THEN
        RAISE EXCEPTION '规整后存在 % 组重复工号', dup_count;
    END IF;

    -- C3 系统保留号最多一条。
    SELECT count(*) INTO sys_count
    FROM hrm.employees
    WHERE deleted_at IS NULL AND employee_number = 'EMP0000';
    IF sys_count > 1 THEN
        RAISE EXCEPTION '系统保留号 EMP0000 被 % 条记录占用', sys_count;
    END IF;
END $$;

COMMIT;

-- =============================================================================
-- 段 D：规整后核对视图
-- =============================================================================
SELECT employee_number, name,
       COALESCE(employee_type, '<系统账号>') AS employee_type
FROM hrm.employees
WHERE deleted_at IS NULL
ORDER BY employee_number;
