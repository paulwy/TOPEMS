-- ============================================================
-- B1 前端配套：预收台账菜单补种（finance-prepayments）
-- 来源：scripts/audit_menu_consistency.py 对账 orphan_FE 消除
-- 范围：finance_business 组新增「预收台账」入口，路径 /finance/prepayments，
--       权限 finance:receivable:read（与后端预收 list/create/apply 挂接权限一致）。
-- 幂等：ON CONFLICT (tenant_id, code) DO UPDATE，可重复执行。
-- ============================================================

INSERT INTO core_menus (id, tenant_id, group_id, name, code, path, icon, sort_order, status, permissions)
SELECT gen_random_uuid(), '00000000-0000-0000-0000-000000000001', g.id, v.name, v.code, v.path, v.icon, v.sort_order, 'active', json_build_object('permission', v.permission)
FROM (VALUES
    ('预收台账', 'finance-prepayments', 'AccountBalanceWallet', 4, '/finance/prepayments', 'finance:receivable:read', 'finance_business')
) AS v(name, code, icon, sort_order, path, permission, group_code)
JOIN core_menu_groups g ON g.code = v.group_code AND g.tenant_id = '00000000-0000-0000-0000-000000000001'
ON CONFLICT (tenant_id, code) DO UPDATE SET
    name = EXCLUDED.name,
    path = EXCLUDED.path,
    icon = EXCLUDED.icon,
    sort_order = EXCLUDED.sort_order,
    permissions = EXCLUDED.permissions;
