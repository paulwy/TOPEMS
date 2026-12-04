-- ============================================================
-- F-R3 前端配套：原路退款菜单补种（finance-refunds）
-- 来源：scripts/audit_menu_consistency.py 对账 orphan_FE 消除
-- 范围：finance_business 组新增「原路退款」入口，路径 /finance/refunds，
--       权限 finance:receivable:read（与后端退款 list/get 挂接 read 权限一致；
--       create 走 finance:receivable:create，approve/reject/execute/cancel 走 update）。
-- 幂等：ON CONFLICT (tenant_id, code) DO UPDATE，可重复执行。
-- ============================================================

INSERT INTO core_menus (id, tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT gen_random_uuid(), '00000000-0000-0000-0000-000000000001', g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active', json_build_object('permission', v.permission)
FROM (VALUES
    ('原路退款', 'finance-refunds', 'RotateCcw', 10, '/finance/refunds', 'finance:receivable:read', 'finance_business')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id = '00000000-0000-0000-0000-000000000001'
ON CONFLICT (tenant_id, code) DO UPDATE SET
    name = EXCLUDED.name,
    path = EXCLUDED.path,
    icon = EXCLUDED.icon,
    sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions;
