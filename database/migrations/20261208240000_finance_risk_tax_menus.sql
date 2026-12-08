-- A3 风控 V59 / 税务 V56 + main 菜单基线补齐
-- 背景：前端 finance navItems 新增 finance-risk-control、finance-tax-v56，需在 core_menus 基线补记录。
-- 权限复用 finance:risk:read、finance:tax:read、mobile:approval:read（core_permissions 已存在，不新增权限码）。
-- 幂等：ON CONFLICT (tenant_id, code) DO UPDATE，重复执行无副作用。
SET LOCAL app.rls_system = 'on';

INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT '00000000-0000-0000-0000-000000000001', g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('风控中心', 'finance-risk-control', 'Shield', 103, '/finance/risk-control', 'finance:risk:read', 'finance_business'),
    ('税务合规中心', 'finance-tax-v56', 'FileText', 104, '/finance/tax-v56', 'finance:tax:read', 'finance_business'),
    ('移动端授权', 'mobile-delegations', 'UserCog', 105, '/mobile/delegations', 'mobile:approval:read', 'process')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id = '00000000-0000-0000-0000-000000000001'
ON CONFLICT (tenant_id, code) DO UPDATE
SET path = EXCLUDED.path,
    icon = EXCLUDED.icon,
    sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions,
    updated_at = now();
