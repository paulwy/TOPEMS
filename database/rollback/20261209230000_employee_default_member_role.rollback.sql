-- 回滚：移除普通员工默认角色 employee 及其授权/成员绑定
--
-- 对应正向迁移：20261209230000_employee_default_member_role.sql
--
-- 说明：
--   - 仅删除 name='employee' 系统角色及其在 core_role_permissions /
--     core_user_roles 中的关联行；不触碰 admin/tenant_admin/manager 等其他角色。
--   - 若管理员在正向迁移后额外给 employee 授予过权限或绑定过成员，这些数据会一并删除
--     （回滚即恢复到迁移前状态）。
--   - 回滚后，普通成员将再次没有任何 IAM 角色，前端 im:read 门控会隐藏 IM 入口；
--     如需保留 IM 可用性，请先在前端门控收敛（见同批前端改动）或改用专用角色。

SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

DELETE FROM public.core_user_roles ur
USING public.core_roles r
WHERE ur.role_id = r.id
  AND r.name = 'employee';

DELETE FROM public.core_role_permissions rp
USING public.core_roles r
WHERE rp.role_id = r.id
  AND r.name = 'employee';

DELETE FROM public.core_roles
WHERE name = 'employee';
