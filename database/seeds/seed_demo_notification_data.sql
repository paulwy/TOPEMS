-- ============================================================================
-- 演示种子数据：通知（协同沟通域）
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等可重放：通知按 (user_id, title) 判重，重复执行不产生重复行。
-- 租户：00000000-0000-0000-0000-000000000001（RLS 租户标识）
--
-- 前置：seed_demo_users_data.sql 已执行（演示用户基线）。
--   · u1 c1000000-0000-4000-8000-000000000001  zhangwei   张伟
--   · u2 c1000000-0000-4000-8000-000000000002  lina       李娜
--   · u3 c1000000-0000-4000-8000-000000000003  wangqiang 王强
--
-- 覆盖：public.core_notifications 6 条（info/success/warning，含已读/未读）。
-- 枚举口径：notification_type ∈ info / success / warning / error。
--
-- 执行顺序：seed_demo_users_data → 本脚本。
--   psql -v ON_ERROR_STOP=1 -d topems_test_runner \
--     -f database/seeds/seed_demo_notification_data.sql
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

-- 张伟：待办审批（未读，info）
INSERT INTO public.core_notifications
    (tenant_id, user_id, title, content, notification_type, is_read, is_archived,
     priority, data, created_at)
SELECT '00000000-0000-0000-0000-000000000001',
       'c1000000-0000-4000-8000-000000000001',
       '待办：审批本周报销申请', '有 2 条报销申请待你审批。', 'info', false, false,
       1, '{"source":"demo"}'::jsonb, NOW() - interval '2 hours'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_notifications
    WHERE user_id = 'c1000000-0000-4000-8000-000000000001'
      AND title = '待办：审批本周报销申请'
);

-- 张伟：审批通过（已读，success）
INSERT INTO public.core_notifications
    (tenant_id, user_id, title, content, notification_type, is_read, is_archived,
     priority, data, created_at, read_at)
SELECT '00000000-0000-0000-0000-000000000001',
       'c1000000-0000-4000-8000-000000000001',
       '审批已通过', '你的请假申请已通过。', 'success', true, false,
       0, '{"source":"demo"}'::jsonb, NOW() - interval '1 day', NOW() - interval '20 hours'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_notifications
    WHERE user_id = 'c1000000-0000-4000-8000-000000000001'
      AND title = '审批已通过'
);

-- 李娜：工单待处理（未读，warning）
INSERT INTO public.core_notifications
    (tenant_id, user_id, title, content, notification_type, is_read, is_archived,
     priority, data, created_at)
SELECT '00000000-0000-0000-0000-000000000001',
       'c1000000-0000-4000-8000-000000000002',
       '工单待处理', '工单 TK202612040001 需要跟进。', 'warning', false, false,
       2, '{"source":"demo","ticket_no":"TK202612040001"}'::jsonb, NOW() - interval '5 hours'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_notifications
    WHERE user_id = 'c1000000-0000-4000-8000-000000000002'
      AND title = '工单待处理'
);

-- 李娜：新公告（已读，info）
INSERT INTO public.core_notifications
    (tenant_id, user_id, title, content, notification_type, is_read, is_archived,
     priority, data, created_at, read_at)
SELECT '00000000-0000-0000-0000-000000000001',
       'c1000000-0000-4000-8000-000000000002',
       '新公告发布', '《信息安全管理制度（试行）》已发布。', 'info', true, false,
       0, '{"source":"demo"}'::jsonb, NOW() - interval '2 days', NOW() - interval '1 day'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_notifications
    WHERE user_id = 'c1000000-0000-4000-8000-000000000002'
      AND title = '新公告发布'
);

-- 王强：会议提醒（未读，info）
INSERT INTO public.core_notifications
    (tenant_id, user_id, title, content, notification_type, is_read, is_archived,
     priority, data, created_at)
SELECT '00000000-0000-0000-0000-000000000001',
       'c1000000-0000-4000-8000-000000000003',
       '会议提醒', '部门周例会将于明天 10:00 开始。', 'info', false, false,
       1, '{"source":"demo"}'::jsonb, NOW() - interval '3 hours'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_notifications
    WHERE user_id = 'c1000000-0000-4000-8000-000000000003'
      AND title = '会议提醒'
);

-- 王强：文档已发布（已读，success）
INSERT INTO public.core_notifications
    (tenant_id, user_id, title, content, notification_type, is_read, is_archived,
     priority, data, created_at, read_at)
SELECT '00000000-0000-0000-0000-000000000001',
       'c1000000-0000-4000-8000-000000000003',
       '文档已发布', '《系统架构设计文档》已发布到文档库。', 'success', true, false,
       0, '{"source":"demo"}'::jsonb, NOW() - interval '3 days', NOW() - interval '2 days'
WHERE NOT EXISTS (
    SELECT 1 FROM public.core_notifications
    WHERE user_id = 'c1000000-0000-4000-8000-000000000003'
      AND title = '文档已发布'
);

-- 校验：≥6 条；类型合法；归属演示用户
DO $$
DECLARE
    notif_cnt  INTEGER;
    bad_type   INTEGER;
    orphan_user INTEGER;
BEGIN
    SELECT count(*) INTO notif_cnt FROM public.core_notifications
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND user_id IN (
        'c1000000-0000-4000-8000-000000000001',
        'c1000000-0000-4000-8000-000000000002',
        'c1000000-0000-4000-8000-000000000003'
     );
    SELECT count(*) INTO bad_type FROM public.core_notifications
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND notification_type NOT IN ('info', 'success', 'warning', 'error');
    SELECT count(*) INTO orphan_user FROM public.core_notifications n
     WHERE n.tenant_id = '00000000-0000-0000-0000-000000000001'
       AND NOT EXISTS (
           SELECT 1 FROM iam.users u WHERE u.id = n.user_id
       );

    IF notif_cnt < 6 THEN
        RAISE EXCEPTION '通知演示数据不完整（期望 ≥6，实际 %）', notif_cnt;
    END IF;
    IF bad_type > 0 OR orphan_user > 0 THEN
        RAISE EXCEPTION '通知存在非法类型或孤儿用户（类型=% 孤儿=%）', bad_type, orphan_user;
    END IF;

    RAISE NOTICE '通知 seed 校验通过（通知 %）', notif_cnt;
END $$;

COMMIT;
