-- ============================================================
-- HRM 员工档案规范字段补录（可推导项回填 + 隔离/待核实标记）
--
-- 生成日期：2026-12-04　批次：hrm-employee-enrichment-20261204
-- 依据：docs/audit/2026-12/2026-12-04-hrm-主数据存量快照与归并对账.md 第 7.4 节
-- 前置：已执行 20261204-hrm-master-data-consolidation.sql（标准部门/岗位在位）
--
-- 口径（一步到位、通用、典型、统一；事实不编造）：
--   · 只回填可由标准岗位/在职状态推导的规范字段：冗余岗位名（position/job_title）、
--     用工类型（employee_type）。
--   · 个人事实字段无真实来源一律留空，不填虚构值：月薪、学历、性别、生日、
--     入职日期、工作地点、联系方式、住址、银行账户、紧急联系人、身份证号。
--   · 职级档位码（joblevel：P/M 档）映射规则尚未拍板，留空待规则确定后统一回填。
--   · 系统账号（Administrator）隔离标注；残缺记录（王建国）标注待核实；不删除档案。
--   · 工号为业务标识，关联历史单据/考勤/薪资，本脚本不重排，避免断链。
--
-- 幂等：字段为空才补；remark 仅在空时写入，不覆盖人工备注；重复执行不改值。
-- 回滚：由前置备份恢复；本脚本不提供反向改写。
-- ============================================================

\pset pager off

BEGIN;
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000001', true);

-- ════════════════════════════════════════════════════════════════════════
-- 段 A · 回填已挂标准岗位的冗余岗位名（position / job_title）
-- ════════════════════════════════════════════════════════════════════════
UPDATE hrm.employees e
SET position  = p.name,
    job_title = p.name,
    updated_at = now()
FROM hrm.positions p
WHERE e.position_id = p.id
  AND e.deleted_at IS NULL
  AND (e.position IS DISTINCT FROM p.name OR e.job_title IS DISTINCT FROM p.name);

-- ════════════════════════════════════════════════════════════════════════
-- 段 B · 用工类型：编制内在职（有部门）且未填的，统一为 full-time
--         系统账号 / 待核实记录无部门，不设业务用工类型。
-- ════════════════════════════════════════════════════════════════════════
UPDATE hrm.employees e
SET employee_type = 'full-time',
    updated_at = now()
WHERE e.deleted_at IS NULL
  AND e.department_id IS NOT NULL
  AND e.employee_type IS DISTINCT FROM 'full-time'
  AND e.employee_type IS NULL;

-- ════════════════════════════════════════════════════════════════════════
-- 段 C · 隔离 / 待核实标记（remark 为空才写入，不覆盖人工备注）
-- ════════════════════════════════════════════════════════════════════════
UPDATE hrm.employees
SET remark = '系统账号：不挂业务部门/岗位，不纳入人力统计。',
    updated_at = now()
WHERE deleted_at IS NULL
  AND name = 'Administrator'
  AND department_id IS NULL AND position_id IS NULL
  AND remark IS NULL;

UPDATE hrm.employees
SET remark = '档案残缺：部门/岗位/入职日期/联系方式缺失，待人工核实后补录。',
    updated_at = now()
WHERE deleted_at IS NULL
  AND employee_number = 'EMP001'
  AND department_id IS NULL AND position_id IS NULL
  AND remark IS NULL;

-- ════════════════════════════════════════════════════════════════════════
-- 段 D · 事实字段缺口清单（只读，供人工按真实档案补录；脚本不写这些字段）
-- ════════════════════════════════════════════════════════════════════════
SELECT
    e.employee_number,
    e.name,
    CASE WHEN e.department_id IS NULL THEN '<空>'  ELSE d.name END AS dept,
    CASE WHEN e.position_id   IS NULL THEN '<空岗>' ELSE p.name END AS pos,
    (e.monthly_salary IS NULL)   AS salary_missing,
    (e.education      IS NULL OR e.education = '') AS education_missing,
    (e.hire_date      IS NULL)   AS hire_date_missing,
    (e.work_location  IS NULL OR e.work_location = '') AS location_missing,
    COALESCE(e.remark, '')       AS remark
FROM hrm.employees e
LEFT JOIN hrm.departments d ON e.department_id = d.id
LEFT JOIN hrm.positions   p ON e.position_id   = p.id
WHERE e.deleted_at IS NULL
ORDER BY e.employee_number;

-- ════════════════════════════════════════════════════════════════════════
-- 段 E · 尾部断言
-- ════════════════════════════════════════════════════════════════════════
DO $$
DECLARE
    pos_mismatch INTEGER; bad_type INTEGER;
    admin_orphan  INTEGER; wang_orphan INTEGER;
    allowed_types TEXT[] := ARRAY['full-time','part-time','contractor','intern'];
BEGIN
    -- 已挂岗位者，冗余岗位名必须与标准岗位名一致
    SELECT count(*) INTO pos_mismatch FROM hrm.employees e
    JOIN hrm.positions p ON e.position_id = p.id
    WHERE e.deleted_at IS NULL
      AND (e.position IS DISTINCT FROM p.name OR e.job_title IS DISTINCT FROM p.name);

    -- 用工类型只能是标准枚举或空
    SELECT count(*) INTO bad_type FROM hrm.employees e
    WHERE e.deleted_at IS NULL
      AND e.employee_type IS NOT NULL
      AND e.employee_type <> ALL (allowed_types);

    -- 系统账号 / 待核实记录仍保持无部门岗位
    SELECT count(*) INTO admin_orphan FROM hrm.employees
    WHERE deleted_at IS NULL AND name = 'Administrator'
      AND (department_id IS NOT NULL OR position_id IS NOT NULL);
    SELECT count(*) INTO wang_orphan FROM hrm.employees
    WHERE deleted_at IS NULL AND employee_number = 'EMP001'
      AND (department_id IS NOT NULL OR position_id IS NOT NULL);

    IF pos_mismatch <> 0 THEN RAISE EXCEPTION '岗位名冗余列与标准岗位不一致：%', pos_mismatch; END IF;
    IF bad_type      <> 0 THEN RAISE EXCEPTION '存在非标准用工类型：%', bad_type; END IF;
    IF admin_orphan <> 0 THEN RAISE EXCEPTION '系统账号不应挂业务部门/岗位：%', admin_orphan; END IF;
    IF wang_orphan  <> 0 THEN RAISE EXCEPTION '待核实记录不应自动挂部门/岗位：%', wang_orphan; END IF;

    RAISE NOTICE '员工档案补录断言通过：岗位名一致、用工类型标准、隔离标记就位';
END $$;

COMMIT;
