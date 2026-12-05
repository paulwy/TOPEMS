-- ============================================================
-- HRM 残缺记录清除 + 空占位事实字段归一
--
-- 生成日期：2026-12-04　批次：hrm-stale-record-purge-20261204
-- 依据：docs/audit/2026-12/2026-12-04-hrm-主数据存量快照与归并对账.md 第 7.4 节
-- 前置：已执行归并清洗、员工档案补录脚本；标准部门/岗位在位。
--
-- 口径（用户拍板：列入人工补录清单的缺失字段直接清除，不留空占位）：
--   · 档案残缺、无部门岗位、无子表单据引用的无效员工记录，软删归档
--     （deleted_at 留痕，可由备份回滚；不做物理硬删）。
--   · 有效员工清单内事实字段：空串/空值统一归一为 NULL；已有非空事实一律保留，
--     不覆盖、不编造。
--   · 系统账号 Administrator 保留隔离，不删除、不清隔离备注。
--   · 岗位名/用工类型等已规范回填的列不在本轮清空范围。
--
-- 幂等：空值归一重复执行不改值；软删仅作用于未归档目标记录。
-- 回滚：由前置备份恢复。
-- ============================================================

\pset pager off

BEGIN;
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000001', true);

-- ════════════════════════════════════════════════════════════════════════
-- 段 A · dry-run：未归档员工现状（缺失标记，只读）
-- ════════════════════════════════════════════════════════════════════════
SELECT
    e.employee_number, e.name,
    CASE WHEN e.department_id IS NULL THEN '<空>' ELSE d.name END AS dept,
    CASE WHEN e.position_id   IS NULL THEN '<空岗>' ELSE p.name END AS pos,
    (e.monthly_salary IS NULL) AS salary_missing,
    (e.education      IS NULL OR e.education = '') AS education_missing,
    (e.hire_date      IS NULL) AS hire_date_missing,
    (e.work_location  IS NULL OR e.work_location = '') AS location_missing,
    COALESCE(e.remark, '') AS remark
FROM hrm.employees e
LEFT JOIN hrm.departments d ON e.department_id = d.id
LEFT JOIN hrm.positions   p ON e.position_id   = p.id
WHERE e.deleted_at IS NULL
ORDER BY e.employee_number;

-- ════════════════════════════════════════════════════════════════════════
-- 段 B · 保护断言：残缺记录必须无子表单据引用，否则中止不删
-- ════════════════════════════════════════════════════════════════════════
DO $$
DECLARE
    v_target UUID; v_ref INTEGER;
BEGIN
    SELECT id INTO v_target FROM hrm.employees
     WHERE employee_number = 'EMP001' AND deleted_at IS NULL;
    IF v_target IS NULL THEN
        RAISE NOTICE '待删残缺记录不存在（可能已归档），跳过段 B';
        RETURN;
    END IF;

    SELECT count(*) INTO v_ref FROM (
        SELECT 1 FROM hrm.contracts            WHERE employee_id = v_target
        UNION ALL SELECT 1 FROM hrm.leave_records      WHERE employee_id = v_target
        UNION ALL SELECT 1 FROM hrm.attendance_records WHERE employee_id = v_target
        UNION ALL SELECT 1 FROM hrm.payroll_items      WHERE employee_id = v_target
        UNION ALL SELECT 1 FROM hrm.performance_goals  WHERE employee_id = v_target
        UNION ALL SELECT 1 FROM hrm.performance_reviews WHERE employee_id = v_target
        UNION ALL SELECT 1 FROM hrm.salary_adjustments WHERE employee_id = v_target
        UNION ALL SELECT 1 FROM hrm.training_records  WHERE employee_id = v_target
    ) r;

    IF v_ref <> 0 THEN
        RAISE EXCEPTION '残缺记录存在 % 条子表引用，中止删除：EMP001', v_ref;
    END IF;
END $$;

-- 段 B2 · 软删残缺记录（留痕归档）
UPDATE hrm.employees
SET deleted_at = now(), updated_at = now()
WHERE employee_number = 'EMP001'
  AND deleted_at IS NULL
  AND department_id IS NULL AND position_id IS NULL;

-- ════════════════════════════════════════════════════════════════════════
-- 段 C · 空占位事实字段归一为 NULL（已有非空值保留；空串/NULL 归一）
--         不触及 position / job_title / employee_type / remark 等已规范列。
-- ════════════════════════════════════════════════════════════════════════
UPDATE hrm.employees SET
    gender                  = CASE WHEN gender                  IS NULL OR gender                  = '' THEN NULL ELSE gender END,
    birth_date              = CASE WHEN birth_date              IS NULL                          THEN NULL ELSE birth_date END,
    hire_date               = CASE WHEN hire_date               IS NULL                          THEN NULL ELSE hire_date END,
    regular_date            = CASE WHEN regular_date            IS NULL                          THEN NULL ELSE regular_date END,
    leave_date              = CASE WHEN leave_date              IS NULL                          THEN NULL ELSE leave_date END,
    id_card_number          = CASE WHEN id_card_number          IS NULL OR id_card_number          = '' THEN NULL ELSE id_card_number END,
    joblevel                = CASE WHEN joblevel                IS NULL OR joblevel                = '' THEN NULL ELSE joblevel END,
    work_location           = CASE WHEN work_location           IS NULL OR work_location           = '' THEN NULL ELSE work_location END,
    report_to_name          = CASE WHEN report_to_name          IS NULL OR report_to_name          = '' THEN NULL ELSE report_to_name END,
    email                   = CASE WHEN email                   IS NULL OR email                   = '' THEN NULL ELSE email END,
    phone                   = CASE WHEN phone                   IS NULL OR phone                   = '' THEN NULL ELSE phone END,
    emergency_contact_name  = CASE WHEN emergency_contact_name  IS NULL OR emergency_contact_name  = '' THEN NULL ELSE emergency_contact_name END,
    emergency_contact_phone = CASE WHEN emergency_contact_phone IS NULL OR emergency_contact_phone = '' THEN NULL ELSE emergency_contact_phone END,
    emergency_relation      = CASE WHEN emergency_relation      IS NULL OR emergency_relation      = '' THEN NULL ELSE emergency_relation END,
    hukou_location          = CASE WHEN hukou_location          IS NULL OR hukou_location          = '' THEN NULL ELSE hukou_location END,
    address                 = CASE WHEN address                 IS NULL OR address                 = '' THEN NULL ELSE address END,
    education               = CASE WHEN education               IS NULL OR education               = '' THEN NULL ELSE education END,
    marital_status          = CASE WHEN marital_status          IS NULL OR marital_status          = '' THEN NULL ELSE marital_status END,
    nationality             = CASE WHEN nationality             IS NULL OR nationality             = '' THEN NULL ELSE nationality END,
    bank_account            = CASE WHEN bank_account            IS NULL OR bank_account            = '' THEN NULL ELSE bank_account END,
    bank_name               = CASE WHEN bank_name               IS NULL OR bank_name               = '' THEN NULL ELSE bank_name END,
    monthly_salary          = CASE WHEN monthly_salary          IS NULL                          THEN NULL ELSE monthly_salary END,
    probation_period        = CASE WHEN probation_period        IS NULL                          THEN NULL ELSE probation_period END,
    name_en                 = CASE WHEN name_en                 IS NULL OR name_en                 = '' THEN NULL ELSE name_en END,
    updated_at = now()
WHERE deleted_at IS NULL;

-- ════════════════════════════════════════════════════════════════════════
-- 段 D · 尾部断言
-- ════════════════════════════════════════════════════════════════════════
DO $$
DECLARE
    alive INTEGER; stale_orphan INTEGER; admin_kept INTEGER; admin_biz INTEGER;
BEGIN
    SELECT count(*) INTO alive FROM hrm.employees WHERE deleted_at IS NULL;

    -- 未归档记录中不应再有“无部门且无岗位”的残缺记录（系统账号除外）
    SELECT count(*) INTO stale_orphan FROM hrm.employees
    WHERE deleted_at IS NULL AND department_id IS NULL AND position_id IS NULL
      AND name <> 'Administrator';

    -- 系统账号必须保留且仍不挂业务部门/岗位
    SELECT count(*) INTO admin_kept FROM hrm.employees
    WHERE deleted_at IS NULL AND name = 'Administrator';
    SELECT count(*) INTO admin_biz FROM hrm.employees
    WHERE deleted_at IS NULL AND name = 'Administrator'
      AND (department_id IS NOT NULL OR position_id IS NOT NULL);

    IF stale_orphan <> 0 THEN RAISE EXCEPTION '仍有无归属残缺记录：%', stale_orphan; END IF;
    IF admin_kept  <> 1 THEN RAISE EXCEPTION '系统账号未按预期保留：%', admin_kept; END IF;
    IF admin_biz   <> 0 THEN RAISE EXCEPTION '系统账号不应挂业务部门/岗位：%', admin_biz; END IF;

    RAISE NOTICE '残缺记录清除断言通过：未归档员工 % 人，无残缺孤行，系统账号隔离在位', alive;
END $$;

COMMIT;
