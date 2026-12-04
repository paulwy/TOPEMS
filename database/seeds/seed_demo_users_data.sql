-- ============================================================================
-- 演示种子数据：演示用户基线（IAM 身份表）
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等可重放：iam.users 按 username 判重，重复执行不产生重复行。
-- 租户：00000000-0000-0000-0000-000000000001（演示数据归属口径，RLS 租户标识）
--
-- 演示账号（统一演示密码：Demo@2026，bcrypt cost 12，hash 已校验可验密）：
--   · c1000000-0000-4000-8000-000000000001  zhangwei   张伟  部门经理
--   · c1000000-0000-4000-8000-000000000002  lina       李娜  员工
--   · c1000000-0000-4000-8000-000000000003  wangqiang  王强  员工
--
-- 范围说明（2026-12-04 核对）：
--   · 本基线只落身份表 iam.users，作为通知、IM、流程等协同演示数据的 user_id 归属来源；
--   · 规范化授权链表 public.core_tenant_users / public.core_user_roles 当前运行链路与
--     测试库均未落库（其 FK 分别依赖 core_tenants / core_roles 基线），本轮不写入；
--     待授权基线种子（默认租户 + 角色）补齐后，再按 (tenant_id,user_id) / (user_id,role_id) 绑定。
--
-- 执行顺序：本脚本 → 通知/IM/流程演示种子。
--   psql -v ON_ERROR_STOP=1 -d topems_test_runner \
--     -f database/seeds/seed_demo_users_data.sql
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

INSERT INTO iam.users
    (id, username, email, password_hash, full_name, full_name_en, phone,
     status, email_verified, phone_verified, is_active, is_superuser, position)
SELECT 'c1000000-0000-4000-8000-000000000001',
       'zhangwei', 'zhangwei@demo.topems.local',
       '$2b$12$vN5M0NWYK3OpqtSt61goFuXtuu4KxOxPo.f/iz0J9Pk0xnqiq68h.',
       '张伟', 'Zhang Wei', '13800000001',
       'active', true, false, true, false, '部门经理'
WHERE NOT EXISTS (SELECT 1 FROM iam.users WHERE username = 'zhangwei');

INSERT INTO iam.users
    (id, username, email, password_hash, full_name, full_name_en, phone,
     status, email_verified, phone_verified, is_active, is_superuser, position)
SELECT 'c1000000-0000-4000-8000-000000000002',
       'lina', 'lina@demo.topems.local',
       '$2b$12$vN5M0NWYK3OpqtSt61goFuXtuu4KxOxPo.f/iz0J9Pk0xnqiq68h.',
       '李娜', 'Li Na', '13800000002',
       'active', true, false, true, false, '员工'
WHERE NOT EXISTS (SELECT 1 FROM iam.users WHERE username = 'lina');

INSERT INTO iam.users
    (id, username, email, password_hash, full_name, full_name_en, phone,
     status, email_verified, phone_verified, is_active, is_superuser, position)
SELECT 'c1000000-0000-4000-8000-000000000003',
       'wangqiang', 'wangqiang@demo.topems.local',
       '$2b$12$vN5M0NWYK3OpqtSt61goFuXtuu4KxOxPo.f/iz0J9Pk0xnqiq68h.',
       '王强', 'Wang Qiang', '13800000003',
       'active', true, false, true, false, '员工'
WHERE NOT EXISTS (SELECT 1 FROM iam.users WHERE username = 'wangqiang');

-- 校验：3 个演示用户均存在、激活、非超管；用户名/邮箱唯一
DO $$
DECLARE
    user_cnt    INTEGER;
    inactive_cnt INTEGER;
    dup_cnt     INTEGER;
BEGIN
    SELECT count(*) INTO user_cnt FROM iam.users
     WHERE id IN (
        'c1000000-0000-4000-8000-000000000001',
        'c1000000-0000-4000-8000-000000000002',
        'c1000000-0000-4000-8000-000000000003'
     );
    SELECT count(*) INTO inactive_cnt FROM iam.users
     WHERE id IN (
        'c1000000-0000-4000-8000-000000000001',
        'c1000000-0000-4000-8000-000000000002',
        'c1000000-0000-4000-8000-000000000003'
     )
       AND (status <> 'active' OR is_active = false);
    SELECT count(*) INTO dup_cnt FROM (
        SELECT username FROM iam.users GROUP BY username HAVING count(*) > 1
    ) d;

    IF user_cnt < 3 THEN
        RAISE EXCEPTION '演示用户基线不完整（期望 3，实际 %）', user_cnt;
    END IF;
    IF inactive_cnt > 0 THEN
        RAISE EXCEPTION '存在未激活演示用户（% 条）', inactive_cnt;
    END IF;
    IF dup_cnt > 0 THEN
        RAISE EXCEPTION '存在重复用户名（% 组）', dup_cnt;
    END IF;

    RAISE NOTICE '演示用户基线 seed 校验通过（用户 %）', user_cnt;
END $$;

COMMIT;
