-- ============================================================================
-- database/seeds/default_roles.sql
--
-- 默认角色 seed（3 个系统内置角色）
--
-- 权威表口径（2026-12-01 重写）：
--   · 授权链的权威表是 public.core_roles / core_role_permissions / core_user_roles；
--   · iam.roles 是空壳旧表（迁移 20261126170000 已定性），不再写入；
--   · iam.users.role_id 单角色外键列已被删除，不再引用；
--   · core_roles 无 code 列，角色名按「平台 + 每租户」作用域唯一
--     （20261230142139 起为唯一索引 uq_core_roles_name_scope，替代原全局 core_roles_name_key），
--     系统角色用 nil 租户。
--
-- 角色说明：
--   super_admin  超级管理员 - 全部已登记权限
--   dept_manager 部门经理   - 本部门数据管理权限
--   employee     普通员工   - 基础查看权限
--
-- 幂等性：
--   · 角色按 (name, 平台作用域) 先 UPDATE（软删行会被恢复）再补 INSERT，
--     不再用 ON CONFLICT (name)（该全局唯一键已由 20261230142139 拆除）；
--   · 权限绑定 INSERT ... ON CONFLICT (role_id, permission_id) DO NOTHING；
--   · 权限码缺失只告警不阻断（权限字典会随版本收敛），但角色零绑定会阻断。
--
-- 前置：core_permissions 已由迁移链播种；core_roles 已存在（001_iam）。
-- 用法：psql -v ON_ERROR_STOP=1 -U topems_prod -d topems_prod \
--         -f database/seeds/default_roles.sql
-- ============================================================================

BEGIN;

-- 系统通道：core_roles/core_role_permissions 均已 FORCE RLS，种子以系统身份写入，
-- 不依赖执行账号是否为 superuser。
SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000001', true);

-- ── 1. 三个系统内置角色（nil 租户，对齐 admin/manager 系统角色约定）──
-- 角色名自 20261230142139 起是「平台 + 每租户」各自命名空间，不再有全局 UNIQUE(name)，
-- 所以这里不能再用 ON CONFLICT (name)：改成「先按 (name, 平台作用域) 定向更新（含恢复软删行），
-- 缺失再插入」，既保持幂等，也不会误改其他租户的同名角色。
UPDATE public.core_roles r
   SET description = v.description,
       deleted_at  = NULL,
       updated_at  = NOW()
  FROM (VALUES
        ('super_admin',  '拥有系统全部权限，可管理所有模块和用户'),
        ('dept_manager', '管理本部门员工、审批本部门业务流程'),
        ('employee',     '基础自助权限：查看个人信息、申请请假、查看工资条')
       ) AS v(name, description)
 WHERE r.name = v.name
   AND COALESCE(r.tenant_id, '00000000-0000-0000-0000-000000000000'::uuid)
       = '00000000-0000-0000-0000-000000000000'::uuid;

INSERT INTO public.core_roles (name, description, tenant_id)
SELECT v.name, v.description, '00000000-0000-0000-0000-000000000000'::uuid
  FROM (VALUES
        ('super_admin',  '拥有系统全部权限，可管理所有模块和用户'),
        ('dept_manager', '管理本部门员工、审批本部门业务流程'),
        ('employee',     '基础自助权限：查看个人信息、申请请假、查看工资条')
       ) AS v(name, description)
 WHERE NOT EXISTS (
        SELECT 1 FROM public.core_roles r
         WHERE r.name = v.name
           AND COALESCE(r.tenant_id, '00000000-0000-0000-0000-000000000000'::uuid)
               = '00000000-0000-0000-0000-000000000000'::uuid
       );

-- ── 2. super_admin ← 全部已登记权限 ──
-- 三条授权都按 (name + 平台作用域) 定位：租户可以自建同名角色（跨租户不再冲突），
-- 但绝不能因此把系统角色的权限授给某个租户的自定义角色。
INSERT INTO public.core_role_permissions (role_id, permission_id)
SELECT r.id, p.id
FROM public.core_roles r
CROSS JOIN public.core_permissions p
WHERE r.name = 'super_admin'
  AND COALESCE(r.tenant_id, '00000000-0000-0000-0000-000000000000'::uuid)
      = '00000000-0000-0000-0000-000000000000'::uuid
  AND r.deleted_at IS NULL
ON CONFLICT (role_id, permission_id) DO NOTHING;

-- ── 3. dept_manager ← 部门管理权限（按已定义三段码绑定，缺失码只告警）──
INSERT INTO public.core_role_permissions (role_id, permission_id)
SELECT r.id, p.id
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN (
    'hrm:read', 'hrm:write',
    'hrm:attendance:read', 'hrm:leave:read', 'hrm:leave:update',
    'hrm:recruitment:read', 'hrm:recruitment:create', 'hrm:recruitment:update'
)
WHERE r.name = 'dept_manager'
  AND COALESCE(r.tenant_id, '00000000-0000-0000-0000-000000000000'::uuid)
      = '00000000-0000-0000-0000-000000000000'::uuid
  AND r.deleted_at IS NULL
ON CONFLICT (role_id, permission_id) DO NOTHING;

-- ── 4. employee ← 基础自助/查看权限 ──
INSERT INTO public.core_role_permissions (role_id, permission_id)
SELECT r.id, p.id
FROM public.core_roles r
JOIN public.core_permissions p ON p.code IN (
    'hrm:read', 'hrm:dashboard:read', 'hrm:employee:read',
    'hrm:attendance:read', 'hrm:leave:read', 'hrm:payroll:read'
)
WHERE r.name = 'employee'
  AND COALESCE(r.tenant_id, '00000000-0000-0000-0000-000000000000'::uuid)
      = '00000000-0000-0000-0000-000000000000'::uuid
  AND r.deleted_at IS NULL
ON CONFLICT (role_id, permission_id) DO NOTHING;

-- ── 5. 校验：角色存在；dept_manager/employee 至少绑定 1 条权限；缺失码告警 ──
DO $$
DECLARE
    missing TEXT;
    role_cnt INTEGER;
    mgr_cnt  INTEGER;
    emp_cnt  INTEGER;
BEGIN
    SELECT string_agg(DISTINCT v.code, ', ' ORDER BY v.code)
      INTO missing
      FROM (VALUES
            ('hrm:read'), ('hrm:write'),
            ('hrm:attendance:read'), ('hrm:leave:read'), ('hrm:leave:update'),
            ('hrm:recruitment:read'), ('hrm:recruitment:create'), ('hrm:recruitment:update'),
            ('hrm:dashboard:read'), ('hrm:employee:read'), ('hrm:payroll:read')
           ) AS v(code)
     WHERE NOT EXISTS (SELECT 1 FROM public.core_permissions p WHERE p.code = v.code);

    IF missing IS NOT NULL THEN
        RAISE NOTICE '默认角色引用了未登记的权限码（已跳过绑定）: %', missing;
    END IF;

    SELECT count(*) INTO role_cnt
      FROM public.core_roles
     WHERE name IN ('super_admin', 'dept_manager', 'employee')
       AND COALESCE(tenant_id, '00000000-0000-0000-0000-000000000000'::uuid)
           = '00000000-0000-0000-0000-000000000000'::uuid
       AND deleted_at IS NULL;
    IF role_cnt < 3 THEN
        RAISE EXCEPTION '默认角色未全部落到 core_roles（期望 3，实际 %）', role_cnt;
    END IF;

    SELECT count(*) INTO mgr_cnt
      FROM public.core_role_permissions rp
      JOIN public.core_roles r ON r.id = rp.role_id
     WHERE r.name = 'dept_manager'
       AND COALESCE(r.tenant_id, '00000000-0000-0000-0000-000000000000'::uuid)
           = '00000000-0000-0000-0000-000000000000'::uuid
       AND r.deleted_at IS NULL;
    SELECT count(*) INTO emp_cnt
      FROM public.core_role_permissions rp
      JOIN public.core_roles r ON r.id = rp.role_id
     WHERE r.name = 'employee'
       AND COALESCE(r.tenant_id, '00000000-0000-0000-0000-000000000000'::uuid)
           = '00000000-0000-0000-0000-000000000000'::uuid
       AND r.deleted_at IS NULL;

    IF mgr_cnt = 0 OR emp_cnt = 0 THEN
        RAISE EXCEPTION '默认角色权限绑定为空（dept_manager=%，employee=%）', mgr_cnt, emp_cnt;
    END IF;

    RAISE NOTICE '默认角色 seed 校验通过（dept_manager=% 条，employee=% 条）', mgr_cnt, emp_cnt;
END $$;

COMMIT;

-- 验证（psql 直接执行时可见；失败时上面的事务已整体回滚）
SELECT r.name, count(rp.permission_id) AS perm_count
FROM public.core_roles r
LEFT JOIN public.core_role_permissions rp ON rp.role_id = r.id
WHERE r.name IN ('super_admin', 'dept_manager', 'employee')
  AND r.deleted_at IS NULL
GROUP BY r.name
ORDER BY r.name;
