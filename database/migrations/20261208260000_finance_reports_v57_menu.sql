-- A4 报表 V57：智能报表中心菜单补种
SET LOCAL app.rls_system = 'on';
INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT '00000000-0000-0000-0000-000000000001', g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('智能报表中心', 'finance-reports-v57', 'BarChart3', 107, '/finance/reports-v57', 'finance:report:read', 'finance_business')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id = '00000000-0000-0000-0000-000000000001'
ON CONFLICT (tenant_id, code) DO UPDATE
SET path = EXCLUDED.path, icon = EXCLUDED.icon, sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions, updated_at = now();
