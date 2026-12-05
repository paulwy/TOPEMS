-- ============================================================================
-- HRM 主数据只读对账（部门 / 员工 / 岗位）
--
-- 用法（只读事务，不写库）：
--   PGOPTIONS='-cdefault_transaction_read_only=on' \
--   psql -v ON_ERROR_STOP=1 -d <db> \
--     -f scripts/checks/hrm-master-data-reconcile.sql
--
-- 目的：为 P2-4（部门主数据脏 / 重复 / 编码不规范 / 层级未建立）与
--       P2-6（员工档案残缺 / 工号不规范）的归并回填提供**待改清单**。
-- 本脚本只 SELECT，结尾 ROLLBACK；FAIL/问题行不等于错误，需先区分
--   多租户自定义数据与历史脏数据，再决定归并映射。
--
-- 判定基线：
--   部门编码   `^DEPT-[A-Z]+(-[A-Z]+)?-\d{3}$`（对照 standard_departments.sql）
--   员工工号   `^EMP\d{4}$`；系统保留段 `EMP0000`（隔离账号），正式员工段 `EMP1001`+
--   岗位 level 1–5（1=基层 2=主管 3=经理 4=总监 5=高管，对照 standard_positions.sql）
-- ============================================================================

\pset pager off

BEGIN;
SELECT set_config('app.rls_system', 'on', true);

-- ──────────────────────────────────────────────────────────────────────────
-- 1. 部门问题清单（每部门一行，问题以 flag 标注）
-- ──────────────────────────────────────────────────────────────────────────
SELECT
    d.id,
    d.name,
    d.code,
    d.parent_id IS NULL                                        AS is_root,
    (d.name ILIKE '%请修改%' OR d.code = 'ROOT')              AS is_placeholder,
    (d.code IS NULL OR d.code !~ '^DEPT-[A-Z]+(-[A-Z]+)?-[0-9]{3}$') AS code_nonstandard,
    d.status,
    d.tenant_id,
    (SELECT count(*) FROM hrm.employees e WHERE e.department_id = d.id AND e.deleted_at IS NULL) AS employee_cnt
FROM hrm.departments d
WHERE d.deleted_at IS NULL
ORDER BY d.name;

-- ──────────────────────────────────────────────────────────────────────────
-- 2. 重名部门（同租户同名且未删，需归并保留其一）
-- ──────────────────────────────────────────────────────────────────────────
SELECT
    tenant_id,
    name,
    count(*) AS dup_cnt,
    array_agg(id ORDER BY code) AS dept_ids,
    array_agg(code ORDER BY code) AS codes
FROM hrm.departments
WHERE deleted_at IS NULL
GROUP BY tenant_id, name
HAVING count(*) > 1
ORDER BY name;

-- ──────────────────────────────────────────────────────────────────────────
-- 3. 员工档案 / 工号问题清单
-- ──────────────────────────────────────────────────────────────────────────
SELECT
    e.id,
    e.employee_number,
    e.name,
    COALESCE(d.name, '<无部门>') AS department,
    COALESCE(p.name, '<无岗位>') AS position,
    (e.employee_number !~ '^EMP[0-9]{4}$')                     AS empno_nonstandard,
    (e.employee_number = 'EMP0000')                            AS is_system_account,
    e.department_id IS NULL                                    AS no_department,
    e.position_id IS NULL                                      AS no_position,
    e.monthly_salary IS NULL                                   AS salary_missing,
    e.education IS NULL OR e.education = ''                  AS education_missing,
    e.hire_date IS NULL                                        AS hire_date_missing,
    e.joblevel IS NULL OR e.joblevel = ''                      AS level_missing,
    e.monthly_salary,
    e.status
FROM hrm.employees e
LEFT JOIN hrm.departments d ON e.department_id = d.id
LEFT JOIN hrm.positions  p ON e.position_id   = p.id
WHERE e.deleted_at IS NULL
ORDER BY e.employee_number;

-- ──────────────────────────────────────────────────────────────────────────
-- 4. 岗位问题清单（挂错部门 / level 越界 / 演示编码残留）
-- ──────────────────────────────────────────────────────────────────────────
SELECT
    p.id,
    p.name,
    p.code,
    p.level,
    COALESCE(d.name, '<无部门>') AS department,
    p.department_id IS NULL                          AS no_department,
    (p.level IS NULL OR p.level NOT BETWEEN 1 AND 5)  AS level_out_of_range,
    (p.code ILIKE 'DEMO-%')                           AS demo_residue,
    p.status
FROM hrm.positions p
LEFT JOIN hrm.departments d ON p.department_id = d.id
WHERE p.deleted_at IS NULL
ORDER BY d.name NULLS LAST, p.name;

-- ──────────────────────────────────────────────────────────────────────────
-- 5. 汇总计数（问题规模，供排期估算）
-- ──────────────────────────────────────────────────────────────────────────
SELECT
    (SELECT count(*) FROM hrm.departments WHERE deleted_at IS NULL) AS dept_total,
    (SELECT count(*) FROM hrm.departments
      WHERE deleted_at IS NULL AND parent_id IS NULL)               AS dept_root_flat,
    (SELECT count(*) FROM hrm.employees WHERE deleted_at IS NULL)  AS emp_total,
    (SELECT count(*) FROM hrm.employees
      WHERE deleted_at IS NULL AND department_id IS NULL)           AS emp_no_dept,
    (SELECT count(*) FROM hrm.employees
      WHERE deleted_at IS NULL AND monthly_salary IS NULL)          AS emp_salary_missing,
    (SELECT count(*) FROM hrm.positions WHERE deleted_at IS NULL)  AS pos_total,
    (SELECT count(*) FROM hrm.positions
      WHERE deleted_at IS NULL AND (level IS NULL OR level NOT BETWEEN 1 AND 5)) AS pos_level_out_of_range;

ROLLBACK;
