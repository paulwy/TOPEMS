-- B2-1b：hrm 子域写门补码（2026-12-04）
--
-- 背景：
--   hrm 切门前写门是 `require_module_write("hrm")`——只认 `hrm:admin` /
--   `hrm:write` / `hrm:delete` 三个伞码，61 条细码里 18 个域齐备却全部沉睡。
--   101 条路由的缺口：
--     · attendance 只有 read，却有 POST / PUT / DELETE
--     · training_plans 只有 read，却有 POST / PUT / DELETE
--     · roles / settings / setup 完全没有码，均有写端点（setup 5 个 POST）
--     · audit-logs 只有读，也没有码
--
-- 处理：补 15 条码，授 hrm_manager / tenant_admin / admin。
--   招聘链（candidates / job-openings / interviews）归 `hrm:recruitment:*`；
--   合同续签归 `hrm:contract:*`；薪酬四个视图归 `hrm:payroll:*`——均已有码，
--   只补缺口，不重复建域。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    -- 考勤（原仅 read）
    ('hrm:attendance:create',    '考勤-登记/补卡',                 'hrm_attendance',      'create'),
    ('hrm:attendance:update',    '考勤-更新（改班次/确认）',        'hrm_attendance',      'update'),
    ('hrm:attendance:delete',    '考勤-删除',                       'hrm_attendance',      'delete'),
    -- 培训计划（原仅 read）
    ('hrm:training_plan:create', '培训计划-创建',                   'hrm:training_plan',   'create'),
    ('hrm:training_plan:update', '培训计划-更新',                   'hrm:training_plan',   'update'),
    ('hrm:training_plan:delete', '培训计划-删除',                   'hrm:training_plan',   'delete'),
    -- 角色
    ('hrm:role:read',            'HR 角色-读',                      'hrm:role',            'read'),
    ('hrm:role:create',          'HR 角色-创建',                    'hrm:role',            'create'),
    ('hrm:role:update',          'HR 角色-更新',                    'hrm:role',            'update'),
    ('hrm:role:delete',          'HR 角色-删除',                    'hrm:role',            'delete'),
    -- 设置
    ('hrm:settings:read',        'HRM 设置-读',                     'hrm:settings',        'read'),
    ('hrm:settings:update',      'HRM 设置-更新',                   'hrm:settings',        'update'),
    -- 初始化引导
    ('hrm:setup:read',           'HRM 初始化-读（引导状态）',        'hrm:setup',           'read'),
    ('hrm:setup:write',          'HRM 初始化-执行（建组织/岗位/规则）', 'hrm:setup',         'write'),
    -- 审计
    ('hrm:audit:read',           'HRM 审计日志-读',                 'hrm:audit',           'read')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code LIKE 'hrm:%'
WHERE r.name IN ('hrm_manager', 'tenant_admin', 'admin')
  AND p.code IN (
    'hrm:attendance:create', 'hrm:attendance:update', 'hrm:attendance:delete',
    'hrm:training_plan:create', 'hrm:training_plan:update', 'hrm:training_plan:delete',
    'hrm:role:read', 'hrm:role:create', 'hrm:role:update', 'hrm:role:delete',
    'hrm:settings:read', 'hrm:settings:update',
    'hrm:setup:read', 'hrm:setup:write',
    'hrm:audit:read'
  )
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
