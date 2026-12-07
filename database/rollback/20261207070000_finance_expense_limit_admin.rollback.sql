-- 回滚：费用限额管理入口与独立覆盖权限（20261207070000）
--
-- 仅删除本迁移新增对象；不删除 expense_limits 表或已有授权。
-- 回滚前需确认没有角色仍依赖 finance:expense_approval:approve 做覆盖提交。

DELETE FROM public.core_role_permissions rp
USING public.core_permissions p
WHERE rp.permission_id = p.id
  AND p.code = 'finance:expense_approval:approve';

DELETE FROM public.core_menus
WHERE code = 'finance-expense-limits' AND tenant_id IS NULL;

DELETE FROM public.core_permissions
WHERE code = 'finance:expense_approval:approve';
