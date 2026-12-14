-- 普通员工默认角色 employee：IM 基础协作 + 通知只读 + HRM 自助
--
-- 背景（B4 好友申请角标验收遗留）：
--   生产此前只有 admin/tenant_admin 与各域 manager 系统角色，没有低权普通员工
--   角色；普通成员（core_tenant_users.role='member'）登录后 roles/permissions 为空，
--   前端按 im:read 隐藏通讯录/角标，而后端个人 IM 路由是「认证+租户+RLS」自助资源，
--   形成「后端放行、前端无码」的口径差，验收只能临时建 b4_im_test 专用角色。
--
-- 本迁移：
--   1) 幂等创建系统内置 employee 角色（nil 租户；core_roles.name 全局唯一）；
--   2) 授予基础协作/自助权限包（与 database/seeds/default_roles.sql 对齐，
--      并补 im:read/im:write/notification:read）；缺失权限码跳过、不阻断；
--   3) 给所有 active 的普通租户成员（role='member'）幂等叠加 employee 角色。
--      已绑 manager/admin 等角色的成员只增不减（employee 只读自助作为兜底），
--      不降级；admin/tenant_admin/superadmin 不处理（本就是超集/超管）。
--
-- 幂等：角色 ON CONFLICT(name) 恢复软删；授权/绑定均 NOT EXISTS，可重复执行。
-- 仅 INSERT ... SELECT，无 UPDATE/DELETE/DROP；不写业务数据。
-- 回滚：database/rollback/20261209230000_employee_default_member_role.rollback.sql

-- 不使用显式 BEGIN/COMMIT：SQLx 迁移自身在单事务内执行。
-- set_config(..., true) 为事务局部设置，同一事务内后续语句可见。
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000000', true);

-- 1) 系统内置 employee 角色（nil 租户，对齐 admin/tenant_admin 系统角色约定）
INSERT INTO public.core_roles (name, description, tenant_id, created_at, updated_at)
VALUES (
    'employee',
    '普通员工：IM 好友/通知等基础协作，以及考勤/请假/工资条等 HRM 自助只读',
    '00000000-0000-0000-0000-000000000000',
    now(),
    now()
)
ON CONFLICT (name) DO UPDATE
SET description = EXCLUDED.description,
    deleted_at  = NULL,
    updated_at  = now();

-- 2) employee 基础权限包。权限码缺失时 JOIN 自然跳过（不阻断迁移），
--    与 database/seeds/default_roles.sql 的 employee 包保持一致并补 IM/通知。
INSERT INTO public.core_role_permissions (role_id, permission_id, created_at)
SELECT r.id, p.id, now()
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN (
    'im:read',
    'im:write',
    'notification:read',
    'hrm:read',
    'hrm:dashboard:read',
    'hrm:employee:read',
    'hrm:attendance:read',
    'hrm:leave:read',
    'hrm:payroll:read'
)
WHERE r.name = 'employee'
  AND r.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1
      FROM public.core_role_permissions x
      WHERE x.role_id = r.id
        AND x.permission_id = p.id
  );

-- 3) 存量回填：所有 active 普通成员幂等绑定 employee（含已绑其他角色者，叠加不降级）。
INSERT INTO public.core_user_roles (user_id, role_id, created_at)
SELECT t.user_id, e.id, now()
FROM public.core_tenant_users t
CROSS JOIN public.core_roles e
WHERE t.role = 'member'
  AND t.status = 'active'
  AND t.deleted_at IS NULL
  AND e.name = 'employee'
  AND e.deleted_at IS NULL
  AND NOT EXISTS (
      SELECT 1
      FROM public.core_user_roles ur
      WHERE ur.user_id = t.user_id
        AND ur.role_id = e.id
  );
