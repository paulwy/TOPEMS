-- B2-1b pm 切门：补 pm 子域读码（2026-12-04）
--
-- 背景：
--   `20261204180000` 为 pm 的 17 个资源域补了写码，但只建了写动作。门禁
--   `resource-read-gaps` 要求「凡声明 resource 的域必须有 `:read`」——否则该域在
--   列表页无法表达「只看不改」，前端只能回落到模块读码，等于把资源域又摊平成模块级。
--
-- 处理：补 14 条读码，授 pm_manager / tenant_admin / admin。
--   task / report / template / project / contract / resource 的 read 码已存在，不重复建。
--
-- 幂等：NOT EXISTS(code) / NOT EXISTS(role_id, permission_id)。
--
-- ROLLBACK：
--   DELETE FROM public.core_role_permissions WHERE permission_id IN (
--     SELECT id FROM public.core_permissions WHERE code IN (...下方 14 条...));
--   DELETE FROM public.core_permissions WHERE code IN (...下方 14 条...);

INSERT INTO public.core_permissions (code, name, resource, action, level)
SELECT v.code, v.name, v.resource, v.action, 1
FROM (VALUES
    ('pm:acceptance:read',          '项目验收-读（验收计划与记录查询）',  'pm_acceptance',          'read'),
    ('pm:benefit:read',             '项目收益-读',                      'pm_benefit',             'read'),
    ('pm:budget:read',              '项目预算-读',                      'pm_budget',              'read'),
    ('pm:defect:read',              '项目缺陷-读',                      'pm_defect',              'read'),
    ('pm:document:read',            '项目文档-读',                      'pm_document',            'read'),
    ('pm:expense:read',             '项目费用-读',                      'pm_expense',             'read'),
    ('pm:folder:read',              '项目文档目录-读',                  'pm_folder',              'read'),
    ('pm:member:read',              '项目成员-读',                      'pm_member',              'read'),
    ('pm:notification:read',        '项目通知-读',                      'pm_notification',        'read'),
    ('pm:phase:read',               '项目阶段-读',                      'pm_phase',               'read'),
    ('pm:quality:read',             '项目质检-读',                      'pm_quality',             'read'),
    ('pm:risk:read',                '项目风险-读',                      'pm_risk',                'read'),
    ('pm:service_integration:read', '项目服务集成-读',                  'pm_service_integration', 'read'),
    ('pm:settlement:read',          '项目结算-读',                      'pm_settlement',          'read')
) AS v(code, name, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code LIKE 'pm:%'
WHERE r.name IN ('pm_manager', 'tenant_admin', 'admin')
  AND p.code IN (
    'pm:acceptance:read', 'pm:benefit:read', 'pm:budget:read', 'pm:defect:read',
    'pm:document:read', 'pm:expense:read', 'pm:folder:read', 'pm:member:read',
    'pm:notification:read', 'pm:phase:read', 'pm:quality:read', 'pm:risk:read',
    'pm:service_integration:read', 'pm:settlement:read'
  )
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
       WHERE x.role_id = r.id AND x.permission_id = p.id
  );
