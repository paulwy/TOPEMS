-- BUG-033 二期：费用限额管理入口与独立覆盖权限（2026-12-07）
--
-- 内容：
--   1) 新增权限码 finance:expense_approval:approve，作为限额硬拦截的“审批覆盖”权限；
--      覆盖判定改为只看该码（superuser 例外），不再依赖 tenant_admin/finance_manager 角色名。
--   2) 把该码授予 admin / tenant_admin / finance_manager / finance_approver / approver / superadmin。
--   3) 新增全局菜单 finance-expense-limits（费用限额），挂 finance_business 菜单组；
--      页面权限沿用 finance:expense_approval:read。
--
-- 幂等：权限码与菜单均 NOT EXISTS；角色绑定 NOT EXISTS。
-- ROLLBACK：见文件末注释。

INSERT INTO public.core_permissions (code, name, description, resource, action, level)
SELECT v.code, v.name, v.description, v.resource, v.action, 1
FROM (VALUES
    ('finance:expense_approval:approve',
     '费用限额覆盖',
     '费用报销超限时填写覆盖原因并提交；写 approval_note 留痕',
     'finance:expense_approval',
     'approve')
) AS v(code, name, description, resource, action)
WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

-- core_roles / core_role_permissions 为 FORCE RLS，必须显式打开系统通道。
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code = 'finance:expense_approval:approve'
WHERE r.name IN (
    'admin', 'tenant_admin', 'finance_manager', 'finance_approver', 'approver', 'superadmin'
)
  AND NOT EXISTS (
      SELECT 1 FROM public.core_role_permissions x
      WHERE x.role_id = r.id AND x.permission_id = p.id
  );

INSERT INTO public.core_menus
    (tenant_id, group_id, parent_id, name, code, path, icon, sort_order, status, permissions)
SELECT NULL, g.id, NULL, '费用限额', 'finance-expense-limits', '/finance/expense-limits',
       'SlidersHorizontal', 10, 'active', '{"permission": "finance:expense_approval:read"}'::jsonb
FROM public.core_menu_groups g
WHERE g.code = 'finance_business'
  AND NOT EXISTS (
      SELECT 1 FROM public.core_menus m
      WHERE m.code = 'finance-expense-limits' AND m.tenant_id IS NULL AND m.deleted_at IS NULL
  );

-- ROLLBACK（仅回滚本迁移新增对象）：
--   DELETE FROM public.core_role_permissions rp USING public.core_permissions p
--    WHERE rp.permission_id = p.id AND p.code = 'finance:expense_approval:approve';
--   DELETE FROM public.core_menus WHERE code = 'finance-expense-limits' AND tenant_id IS NULL;
--   DELETE FROM public.core_permissions WHERE code = 'finance:expense_approval:approve';
