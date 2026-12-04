-- ============================================================================
-- 演示种子数据：IM 项目群（群 / 成员 / 消息）
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等可重放：
--   · 群按 (tenant_id, name) 判重；成员按 (room_id, user_id) 判重；
--   · 消息按 (room_id, sender_id, content) 判重。
-- 租户：00000000-0000-0000-0000-000000000001（RLS 租户标识）
--
-- 前置：seed_demo_users_data.sql 已执行（演示用户基线）。
--   · u1 c1000000-0000-4000-8000-000000000001  zhangwei   张伟  群主
--   · u2 c1000000-0000-4000-8000-000000000002  lina       李娜  成员
--   · u3 c1000000-0000-4000-8000-000000000003  wangqiang 王强  成员
--
-- 覆盖：
--   · communication.im_rooms         1 个项目群（group）
--   · communication.im_room_members   3 名成员（1 owner + 2 member）
--   · communication.im_messages      3 条文本消息
--
-- 枚举口径：
--   · room_type    : group / direct
--   · message_type : text（其余 image/file/system 见后端字典）
--   · member role  : owner / admin / member
--
-- 依赖：communication.im_rooms / im_room_members / im_messages 表已由迁移链创建。
-- 执行顺序：seed_demo_users_data → 本脚本。
--   psql -v ON_ERROR_STOP=1 -d topems_test_runner \
--     -f database/seeds/seed_demo_im_data.sql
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

-- 群（固定 UUID，便于成员/消息稳定关联）
INSERT INTO communication.im_rooms
    (id, tenant_id, name, room_type, description, owner_id, created_by, is_archived)
SELECT 'c2000000-0000-4000-8000-000000000001',
       '00000000-0000-0000-0000-000000000001',
       '协同办公项目组', 'group', '协同办公模块演示与协作群',
       'c1000000-0000-4000-8000-000000000001', 'zhangwei', false
WHERE NOT EXISTS (
    SELECT 1 FROM communication.im_rooms
    WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
      AND name = '协同办公项目组'
);

-- 成员：张伟 owner，李娜 / 王强 member
INSERT INTO communication.im_room_members (tenant_id, room_id, user_id, role)
SELECT '00000000-0000-0000-0000-000000000001',
       'c2000000-0000-4000-8000-000000000001',
       'c1000000-0000-4000-8000-000000000001', 'owner'
WHERE NOT EXISTS (
    SELECT 1 FROM communication.im_room_members
    WHERE room_id = 'c2000000-0000-4000-8000-000000000001'
      AND user_id = 'c1000000-0000-4000-8000-000000000001'
);

INSERT INTO communication.im_room_members (tenant_id, room_id, user_id, role)
SELECT '00000000-0000-0000-0000-000000000001',
       'c2000000-0000-4000-8000-000000000001',
       'c1000000-0000-4000-8000-000000000002', 'member'
WHERE NOT EXISTS (
    SELECT 1 FROM communication.im_room_members
    WHERE room_id = 'c2000000-0000-4000-8000-000000000001'
      AND user_id = 'c1000000-0000-4000-8000-000000000002'
);

INSERT INTO communication.im_room_members (tenant_id, room_id, user_id, role)
SELECT '00000000-0000-0000-0000-000000000001',
       'c2000000-0000-4000-8000-000000000001',
       'c1000000-0000-4000-8000-000000000003', 'member'
WHERE NOT EXISTS (
    SELECT 1 FROM communication.im_room_members
    WHERE room_id = 'c2000000-0000-4000-8000-000000000001'
      AND user_id = 'c1000000-0000-4000-8000-000000000003'
);

-- 消息（文本；按时间顺序）
INSERT INTO communication.im_messages
    (tenant_id, room_id, sender_id, sender_name, content, message_type, created_at)
SELECT '00000000-0000-0000-0000-000000000001',
       'c2000000-0000-4000-8000-000000000001',
       'c1000000-0000-4000-8000-000000000001', '张伟',
       '各位，本周协同办公演示数据已整理完毕，请抽查。', 'text',
       NOW() - interval '6 hours'
WHERE NOT EXISTS (
    SELECT 1 FROM communication.im_messages
    WHERE room_id = 'c2000000-0000-4000-8000-000000000001'
      AND sender_id = 'c1000000-0000-4000-8000-000000000001'
      AND content = '各位，本周协同办公演示数据已整理完毕，请抽查。'
);

INSERT INTO communication.im_messages
    (tenant_id, room_id, sender_id, sender_name, content, message_type, created_at)
SELECT '00000000-0000-0000-0000-000000000001',
       'c2000000-0000-4000-8000-000000000001',
       'c1000000-0000-4000-8000-000000000002', '李娜',
       '收到，我来核对文档库目录与文档。', 'text',
       NOW() - interval '5 hours 30 minutes'
WHERE NOT EXISTS (
    SELECT 1 FROM communication.im_messages
    WHERE room_id = 'c2000000-0000-4000-8000-000000000001'
      AND sender_id = 'c1000000-0000-4000-8000-000000000002'
      AND content = '收到，我来核对文档库目录与文档。'
);

INSERT INTO communication.im_messages
    (tenant_id, room_id, sender_id, sender_name, content, message_type, created_at)
SELECT '00000000-0000-0000-0000-000000000001',
       'c2000000-0000-4000-8000-000000000001',
       'c1000000-0000-4000-8000-000000000003', '王强',
       '会议安排我已同步到日程。', 'text',
       NOW() - interval '5 hours'
WHERE NOT EXISTS (
    SELECT 1 FROM communication.im_messages
    WHERE room_id = 'c2000000-0000-4000-8000-000000000001'
      AND sender_id = 'c1000000-0000-4000-8000-000000000003'
      AND content = '会议安排我已同步到日程。'
);

-- 回写群最后消息时间
UPDATE communication.im_rooms
SET last_message_at = (
        SELECT max(created_at) FROM communication.im_messages
        WHERE room_id = 'c2000000-0000-4000-8000-000000000001'
    ),
    updated_at = NOW()
WHERE id = 'c2000000-0000-4000-8000-000000000001'
  AND tenant_id = '00000000-0000-0000-0000-000000000001';

-- 校验：1 群 / 3 成员 / 3 消息；成员不得孤儿
DO $$
DECLARE
    room_cnt   INTEGER;
    member_cnt INTEGER;
    msg_cnt    INTEGER;
    orphan_mem INTEGER;
BEGIN
    SELECT count(*) INTO room_cnt FROM communication.im_rooms
     WHERE id = 'c2000000-0000-4000-8000-000000000001';
    SELECT count(*) INTO member_cnt FROM communication.im_room_members
     WHERE room_id = 'c2000000-0000-4000-8000-000000000001';
    SELECT count(*) INTO msg_cnt FROM communication.im_messages
     WHERE room_id = 'c2000000-0000-4000-8000-000000000001';
    SELECT count(*) INTO orphan_mem FROM communication.im_room_members m
     WHERE m.room_id = 'c2000000-0000-4000-8000-000000000001'
       AND NOT EXISTS (SELECT 1 FROM communication.im_rooms r WHERE r.id = m.room_id);

    IF room_cnt < 1 OR member_cnt < 3 OR msg_cnt < 3 THEN
        RAISE EXCEPTION 'IM 演示数据不完整（群=% 成员=% 消息=%）',
            room_cnt, member_cnt, msg_cnt;
    END IF;
    IF orphan_mem > 0 THEN
        RAISE EXCEPTION '存在孤儿群成员（% 条）', orphan_mem;
    END IF;

    RAISE NOTICE 'IM seed 校验通过（群 % / 成员 % / 消息 %）',
        room_cnt, member_cnt, msg_cnt;
END $$;

COMMIT;
