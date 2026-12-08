-- A1 司库 V58：现金池 / 流动性看板菜单补种
-- 背景：前端 finance navItems 新增 finance-cash-pools、finance-liquidity，
--       需在 core_menus 基线补对应记录，否则 menu-consistency 门禁 orphan_FE 置红。
-- 权限复用 finance:treasury:read（core_permissions 已存在，不新增权限码）。
-- 幂等：ON CONFLICT (tenant_id, code) DO UPDATE，重复执行无副作用。
SET LOCAL app.rls_system = 'on';

INSERT INTO core_menus (tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT '00000000-0000-0000-0000-000000000001', g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active',
       json_build_object('permission', v.permission)
FROM (VALUES
    ('现金池', 'finance-cash-pools', 'Wallet', 100, '/finance/cash-pools', 'finance:treasury:read', 'finance_business'),
    ('流动性看板', 'finance-liquidity', 'Gauge', 101, '/finance/liquidity', 'finance:treasury:read', 'finance_business')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id = '00000000-0000-0000-0000-000000000001'
ON CONFLICT (tenant_id, code) DO UPDATE
SET path = EXCLUDED.path,
    icon = EXCLUDED.icon,
    sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions,
    updated_at = now();
