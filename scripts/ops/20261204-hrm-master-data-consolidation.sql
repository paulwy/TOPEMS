-- ============================================================
-- HRM 主数据归并清洗（部门 / 岗位对齐标准基线，存量冲突归档）
--
-- 生成日期：2026-12-04　批次：hrm-master-data-consolidation-20261204
-- 依据：docs/audit/2026-12/2026-12-04-hrm-主数据存量快照与归并对账.md
-- 基线：database/seeds/standard_departments.sql（23）、standard_positions.sql（20）
--
-- 口径（用户拍板：冲突存量一律删除/归档，以标准录入为准）：
--   · 组织主数据（部门/岗位）以标准 seed 为准；存量重复、占位、错名、无标准
--     对应的部门/岗位在切走员工与岗位引用后软删归档（deleted_at）。
--   · 员工个人档案不删除；仅把部门/岗位外键切到标准条目；标准无对应岗位的
--     员工岗位置空，个人事实字段（薪资/学历/入职日期）不编造、留待人工补录。
--   · 系统/管理员账号（Administrator）不挂业务部门与岗位，保留记录并隔离标注。
--
-- 前置条件：
--   1. 已执行 standard_departments.sql、standard_positions.sql（23 部门 / 20 岗位在位）。
--   2. 已 pg_dump 备份 hrm schema（演练库：/tmp/topems-pre-mrd-cleanup/）。
--   3. 在预发/演练库先跑段 A（dry-run 视图）核对映射，再放开段 B/C 写操作。
--
-- 幂等：标准条目按固定 UUID 在位即跳过；归档只作用于非标准段（1111…/2222…）
--       且已无未归档引用的存量条目；重复执行不会二次归档标准条目。
-- 回滚：由前置备份恢复；本脚本不提供反向改写（归档条目可由备份按 id 还原）。
-- ============================================================

\pset pager off

BEGIN;
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000001', true);

-- 部门映射：存量名称 → 标准部门 UUID
CREATE TEMP TABLE tmp_dept_map (old_name text, std_id uuid);
INSERT INTO tmp_dept_map (old_name, std_id) VALUES
  ('人事部',         '11111111-1111-1111-1111-111111111002'), -- 人力资源部
  ('工程部',         '11111111-1111-1111-1111-111111111012'), -- 设备维护部
  ('总经办',         '11111111-1111-1111-1111-111111111001'), -- 总裁办公室
  ('技术部',         '11111111-1111-1111-1111-111111111004'), -- 信息技术部
  ('数据部',         '11111111-1111-1111-1111-111111111011'), -- 研发部
  ('生产部',         '11111111-1111-1111-1111-111111111008'), -- 生产部
  ('研发中心',       '11111111-1111-1111-1111-111111111011'), -- 研发部
  ('设备工程部',     '11111111-1111-1111-1111-111111111012'), -- 设备维护部
  ('财务部',         '11111111-1111-1111-1111-111111111003'), -- 财务部
  ('质量部',         '11111111-1111-1111-1111-111111111009'), -- 质量管理部
  ('软件研发部',     '11111111-1111-1111-1111-111111111011'), -- 研发部
  ('采购供应链部',   '11111111-1111-1111-1111-111111111010'), -- 供应链部
  ('销售市场部',     '11111111-1111-1111-1111-111111111006'); -- 销售市场部

-- 岗位映射：存量名称 → 标准岗位 UUID
CREATE TEMP TABLE tmp_pos_map (old_name text, std_id uuid);
INSERT INTO tmp_pos_map (old_name, std_id) VALUES
  ('人事专员',   '22222222-2222-2222-2222-222222222004'), -- 招聘专员
  ('总经理',     '22222222-2222-2222-2222-222222222001'), -- 首席执行官
  ('前端工程师', '22222222-2222-2222-2222-222222222009'), -- 前端工程师
  ('助理工程师', '22222222-2222-2222-2222-222222222010'), -- 后端工程师
  ('工程师',     '22222222-2222-2222-2222-222222222010'), -- 后端工程师
  ('财务专员',   '22222222-2222-2222-2222-222222222006'); -- 会计

-- ════════════════════════════════════════════════════════════════════════
-- 段 A · DRY-RUN 视图（只读，先核对映射命中与置空项；不写库）
-- ════════════════════════════════════════════════════════════════════════
-- A1. 员工归并后落点（new_dept / new_pos 为空 = 标准无对应，部门保留现状或岗位置空）
SELECT
    e.employee_number,
    e.name,
    d.name  AS old_dept,
    dm.std_id::text AS new_dept,
    p.name  AS old_pos,
    pm.std_id::text AS new_pos
FROM hrm.employees e
LEFT JOIN hrm.departments d ON e.department_id = d.id
LEFT JOIN hrm.positions  p ON e.position_id   = p.id
LEFT JOIN tmp_dept_map dm ON d.name = dm.old_name
LEFT JOIN tmp_pos_map  pm ON p.name = pm.old_name
WHERE e.deleted_at IS NULL
ORDER BY e.employee_number;

-- A2. 存量岗位归并落点（std_id 为空 = 标准无对应，归档后置空引用）
SELECT
    p.name AS old_pos,
    p.code,
    d.name AS old_dept,
    pm.std_id::text AS new_pos,
    dm.std_id::text AS new_dept
FROM hrm.positions p
LEFT JOIN hrm.departments d ON p.department_id = d.id
LEFT JOIN tmp_pos_map  pm ON p.name = pm.old_name
LEFT JOIN tmp_dept_map dm ON d.name = dm.old_name
WHERE p.deleted_at IS NULL
  AND p.id::text NOT LIKE '22222222-2222-2222-2222-222222222%'
ORDER BY p.name;

-- ════════════════════════════════════════════════════════════════════════
-- 段 B · 切外键（写操作；dry-run 核对无误后放开本段与段 C）
-- ════════════════════════════════════════════════════════════════════════
-- B1. 员工部门 → 标准部门（命中映射才切；无映射保留原值，交人工复核）
UPDATE hrm.employees e
SET department_id = dm.std_id, updated_at = now()
FROM tmp_dept_map dm, hrm.departments d
WHERE d.id = e.department_id AND d.name = dm.old_name
  AND e.deleted_at IS NULL;

-- B2. 员工岗位 → 标准岗位（命中映射才切）
UPDATE hrm.employees e
SET position_id = pm.std_id, updated_at = now()
FROM tmp_pos_map pm, hrm.positions p
WHERE p.id = e.position_id AND p.name = pm.old_name
  AND e.deleted_at IS NULL;

-- B3. 员工挂在“标准无对应”存量岗位上的，岗位引用置空（避免悬挂到归档岗位）
UPDATE hrm.employees e
SET position_id = NULL, updated_at = now()
WHERE e.deleted_at IS NULL
  AND e.position_id IS NOT NULL
  AND e.position_id::text NOT LIKE '22222222-2222-2222-2222-222222222%'
  AND NOT EXISTS (
      SELECT 1 FROM tmp_pos_map pm JOIN hrm.positions p ON p.id = e.position_id
      WHERE p.name = pm.old_name
  );

-- B4. 存量岗位部门 → 标准部门
UPDATE hrm.positions p
SET department_id = dm.std_id, updated_at = now()
FROM tmp_dept_map dm, hrm.departments d
WHERE d.id = p.department_id AND d.name = dm.old_name
  AND p.deleted_at IS NULL;

-- ════════════════════════════════════════════════════════════════════════
-- 段 C · 归档存量冲突部门 / 岗位（软删，切走引用后执行）
-- ════════════════════════════════════════════════════════════════════════
-- C1. 归档存量岗位：非标准段、且无未归档员工引用
UPDATE hrm.positions p
SET deleted_at = now(), updated_at = now()
WHERE p.deleted_at IS NULL
  AND p.id::text NOT LIKE '22222222-2222-2222-2222-222222222%'
  AND NOT EXISTS (
      SELECT 1 FROM hrm.employees e
      WHERE e.position_id = p.id AND e.deleted_at IS NULL
  );

-- C2. 归档存量部门：非标准段、且无未归档员工 / 岗位引用
UPDATE hrm.departments d
SET deleted_at = now(), updated_at = now()
WHERE d.deleted_at IS NULL
  AND d.id::text NOT LIKE '11111111-1111-1111-1111-111111111%'
  AND NOT EXISTS (
      SELECT 1 FROM hrm.employees e
      WHERE e.department_id = d.id AND e.deleted_at IS NULL
  )
  AND NOT EXISTS (
      SELECT 1 FROM hrm.positions p
      WHERE p.department_id = d.id AND p.deleted_at IS NULL
  );

-- ════════════════════════════════════════════════════════════════════════
-- 段 D · 尾部断言
-- ════════════════════════════════════════════════════════════════════════
DO $$
DECLARE
    std_dept INTEGER; std_pos INTEGER;
    orphan_emp_dept INTEGER; orphan_emp_pos INTEGER;
BEGIN
    SELECT count(*) INTO std_dept FROM hrm.departments
     WHERE id::text LIKE '11111111-1111-1111-1111-111111111%' AND deleted_at IS NULL;
    SELECT count(*) INTO std_pos FROM hrm.positions
     WHERE id::text LIKE '22222222-2222-2222-2222-222222222%' AND deleted_at IS NULL;

    SELECT count(*) INTO orphan_emp_dept FROM hrm.employees e
     WHERE e.deleted_at IS NULL AND e.department_id IS NOT NULL
       AND e.department_id::text NOT LIKE '11111111-1111-1111-1111-111111111%';
    SELECT count(*) INTO orphan_emp_pos FROM hrm.employees e
     WHERE e.deleted_at IS NULL AND e.position_id IS NOT NULL
       AND e.position_id::text NOT LIKE '22222222-2222-2222-2222-222222222%';

    IF std_dept < 23 THEN RAISE EXCEPTION '标准部门缺失：期望 23，实际 %', std_dept; END IF;
    IF std_pos  < 20 THEN RAISE EXCEPTION '标准岗位缺失：期望 20，实际 %', std_pos;  END IF;
    IF orphan_emp_dept <> 0 THEN RAISE EXCEPTION '仍有员工挂在非标准部门：%', orphan_emp_dept; END IF;
    IF orphan_emp_pos  <> 0 THEN RAISE EXCEPTION '仍有员工挂在非标准岗位：%', orphan_emp_pos; END IF;

    RAISE NOTICE '归并清洗断言通过：标准部门 %、标准岗位 %', std_dept, std_pos;
END $$;

COMMIT;
