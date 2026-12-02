-- IM 实时通道端到端联调种子（scratch 库 topems_im_test，幂等可重复执行）
--
-- 固定身份（hex uuid）：
--   租户 TENANT = 00000000-0000-0000-0000-000000000001（基线默认租户）
--   用户 A（owner） = 00000000-0000-0000-0000-0000000000a1
--   用户 B（member）= 00000000-0000-0000-0000-0000000000b2
--   用户 C（非成员，用于拒订验证）= 00000000-0000-0000-0000-0000000000c3
--   房间 ROOM = 00000000-0000-0000-0000-0000000000aa
--
-- 说明：core_sessions.user_id 外键引用 iam.users(id)，故 A/B 先落用户行；
--       C 不登记会话、不插用户行（仅走 WS 非成员拒订链路）。

\set tenant  '00000000-0000-0000-0000-000000000001'
\set user_a '00000000-0000-0000-0000-0000000000a1'
\set user_b '00000000-0000-0000-0000-0000000000b2'
\set room   '00000000-0000-0000-0000-0000000000aa'

INSERT INTO iam.users (id, username, email, password_hash, full_name, status, email_verified, is_superuser, must_change_password)
VALUES (:'user_a', 'e2e_a', 'e2e_a@e2e.local', 'e2e-placeholder-not-a-real-hash', 'E2E A', 'active', true, true, false)
ON CONFLICT (id) DO NOTHING;

INSERT INTO iam.users (id, username, email, password_hash, full_name, status, email_verified, is_superuser, must_change_password)
VALUES (:'user_b', 'e2e_b', 'e2e_b@e2e.local', 'e2e-placeholder-not-a-real-hash', 'E2E B', 'active', true, true, false)
ON CONFLICT (id) DO NOTHING;

INSERT INTO communication.im_rooms (id, tenant_id, name, room_type, description, owner_id, created_by, is_archived)
VALUES (:'room', :'tenant', 'E2E 联调群', 'group', 'IM 实时通道端到端联调专用房间', :'user_a', 'e2e-seed', false)
ON CONFLICT (id) DO NOTHING;

INSERT INTO communication.im_room_members (tenant_id, room_id, user_id, role)
VALUES (:'tenant', :'room', :'user_a', 'owner')
ON CONFLICT (room_id, user_id) DO NOTHING;

INSERT INTO communication.im_room_members (tenant_id, room_id, user_id, role)
VALUES (:'tenant', :'room', :'user_b', 'member')
ON CONFLICT (room_id, user_id) DO NOTHING;
