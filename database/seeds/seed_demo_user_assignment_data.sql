-- ============================================================================
-- 演示种子数据：演示用户租户归属（core_tenant_users）
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等可重放：归属按 (tenant_id, user_id) 判重；默认租户行缺失才兜底补插。
-- 租户：00000000-0000-0000-0000-000000000001（RLS 租户标识）
--
-- 前置：seed_demo_users_data.sql 已执行（演示用户基线）。
--   · u1 c1000000-0000-4000-8000-000000000001  zhangwei   张伟  部门经理（群主）
--   · u2 c1000000-0000-4000-8000-000000000002  lina       李娜  成员
--   · u3 c1000000-0000-4000-8000-000000000003  wangqiang 王强  成员
--
-- 覆盖：public.core_tenant_users 3 条租户归属（role 文本对齐生产既有口径 admin/member）。
--
-- 范围说明（2026-12-04 核对生产库后定稿）：
--   · 本脚本只落“用户 ↔ 租户”归属；core_user_roles（用户 ↔ 角色）本轮不写。
--   · 原因：生产 core_roles 既有角色为 admin / tenant_admin / 各 <module>_manager，
--     与 default_roles.sql 的 super_admin / dept_manager / employee 口径不一致；
--     演示用户到角色的映射需先统一基线角色口径后单列批次绑定（FK role_id → core_roles）。
--   · core_tenant_users.role 为独立文本字段（非 core_roles.name 外键），按生产既有
--     admin / member 取值，不依赖角色基线。
--
-- 执行顺序：seed_demo_users_data → 本脚本。
--   psql -v ON_ERROR_STOP=1 -d topems_test_runner \
--     -f database/seeds/seed_demo_user_assignment_data.sql
-- ============================================================================

BEGIN;

DO $$
BEGIN
    IF current_database() ~* '(prod|production)' THEN
        RAISE EXCEPTION '演示种子禁止在生产库 "%" 执行（请改用测试/演示库）', current_database();
    END IF;
END $$;

SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000001', true);

-- ── 0. 兜底：默认租户行（正常部署路径由迁移 20261021000005_seed_default_tenant.sql 播种；
--       此处仅在缺行时按同口径幂等补插，不覆盖既有租户）──
INSERT INTO public.core_tenants (id, name, code, tenant_type, plan, status, created_at, updated_at)
SELECT '00000000-0000-0000-0000-000000000001',
       '默认租户', 'default', 'shared', 'basic', 'active', NOW(), NOW()
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_tenants WHERE id = '00000000-0000-0000-0000-000000000001'
);

-- ── 1. 张伟：部门经理 / 群主 → 租户角色 admin ──
INSERT INTO public.core_tenant_users (tenant_id, user_id, email, role, status)
SELECT '00000000-0000-0000-0000-000000000001',
       'c1000000-0000-4000-8000-000000000001',
       'zhangwei@demo.topems.local', 'admin', 'active'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_tenant_users
    WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
      AND user_id = 'c1000000-0000-4000-8000-000000000001'
);

-- ── 2. 李娜：成员 → member ──
INSERT INTO public.core_tenant_users (tenant_id, user_id, email, role, status)
SELECT '00000000-0000-0000-0000-000000000001',
       'c1000000-0000-4000-8000-000000000002',
       'lina@demo.topems.local', 'member', 'active'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_tenant_users
    WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
      AND user_id = 'c1000000-0000-4000-8000-000000000002'
);

-- ── 3. 王强：成员 → member ──
INSERT INTO public.core_tenant_users (tenant_id, user_id, email, role, status)
SELECT '00000000-0000-0000-0000-000000000001',
       'c1000000-0000-4000-8000-000000000003',
       'wangqiang@demo.topems.local', 'member', 'active'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_tenant_users
    WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
      AND user_id = 'c1000000-0000-4000-8000-000000000003'
);

-- ── 校验：3 条归属、归属默认租户、邮箱非空、无孤儿租户 ──
DO $$
DECLARE
    assign_cnt  INTEGER;
    orphan_tenant INTEGER;
    empty_email  INTEGER;
BEGIN
    SELECT count(*) INTO assign_cnt FROM public.core_tenant_users
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND user_id IN (
        'c1000000-0000-4000-8000-000000000001',
        'c1000000-0000-4000-8000-000000000002',
        'c1000000-0000-4000-8000-000000000003'
       );
    SELECT count(*) INTO orphan_tenant FROM public.core_tenant_users tu
     WHERE tu.tenant_id = '00000000-0000-0000-0000-000000000001'
       AND NOT EXISTS (SELECT 1 FROM public.core_tenants t WHERE t.id = tu.tenant_id);
    SELECT count(*) INTO empty_email FROM public.core_tenant_users
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND (email IS NULL OR email = '');

    IF assign_cnt < 3 THEN
        RAISE EXCEPTION '演示用户租户归属不完整（期望 3，实际 %）', assign_cnt;
    END IF;
    IF orphan_tenant > 0 THEN
        RAISE EXCEPTION '存在孤儿租户归属（% 条）', orphan_tenant;
    END IF;
    IF empty_email > 0 THEN
        RAISE EXCEPTION '存在归属邮箱为空（% 条）', empty_email;
    END IF;

    RAISE NOTICE '用户归属 seed 校验通过（归属 %）', assign_cnt;
END $$;

COMMIT;
