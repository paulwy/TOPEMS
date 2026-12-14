-- A2 结算 V55：结算中心菜单补种
-- 背景：前端 finance navItems 新增 finance-settlement-v55，需在 core_menus 基线补记录。
-- 权限复用 finance:settlement:read（core_permissions 已存在，不新增权限码）。
-- 幂等：ON CONFLICT (tenant_id, code) DO UPDATE，重复执行无副作用。
SET LOCAL app.rls_system = 'on';

INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT '00000000-0000-0000-0000-000000000001', g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('结算中心', 'finance-settlement-v55', 'Receipt', 102, '/finance/settlement-v55', 'finance:settlement:read', 'finance_business')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id = '00000000-0000-0000-0000-000000000001'
ON CONFLICT (tenant_id, code) DO UPDATE
SET path = EXCLUDED.path,
    icon = EXCLUDED.icon,
    sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions,
    updated_at = now();
