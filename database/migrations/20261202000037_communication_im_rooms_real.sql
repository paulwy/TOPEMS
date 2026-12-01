-- 2026-11-30 IM 聊天室接真：communication.im_rooms / im_room_members / im_messages
--
-- 背景：/api/communication/im/* 整组端点为桩实现（任何入参都返回 *_success 空信封），
-- 聊天室、成员、消息均无表。本迁移建立最小可用三表：房间、成员、消息。
-- 幂等：IF NOT EXISTS + DO $$ pg_policies 判重，可重复执行。

CREATE TABLE IF NOT EXISTS communication.im_rooms (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    name varchar(200) NOT NULL,
    room_type varchar(32) NOT NULL DEFAULT 'group',
    description text,
    avatar text,
    owner_id uuid,
    is_archived boolean NOT NULL DEFAULT false,
    last_message_at timestamptz,
    created_by varchar(120),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

COMMENT ON TABLE communication.im_rooms IS 'IM 聊天室（群/单聊/频道），按 tenant_id 隔离';

CREATE INDEX IF NOT EXISTS idx_im_rooms_tenant_active
    ON communication.im_rooms (tenant_id, last_message_at DESC NULLS LAST)
    WHERE deleted_at IS NULL;
CREATE INDEX IF NOT EXISTS idx_im_rooms_name
    ON communication.im_rooms (tenant_id, name)
    WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS communication.im_room_members (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    room_id uuid NOT NULL REFERENCES communication.im_rooms (id) ON DELETE CASCADE,
    user_id uuid NOT NULL,
    role varchar(32) NOT NULL DEFAULT 'member',
    is_muted boolean NOT NULL DEFAULT false,
    last_read_at timestamptz,
    joined_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT uq_im_room_members_room_user UNIQUE (room_id, user_id)
);

COMMENT ON TABLE communication.im_room_members IS 'IM 聊天室成员（角色/免打扰/已读位置）';

CREATE INDEX IF NOT EXISTS idx_im_room_members_user
    ON communication.im_room_members (tenant_id, user_id);

CREATE TABLE IF NOT EXISTS communication.im_messages (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    room_id uuid NOT NULL REFERENCES communication.im_rooms (id) ON DELETE CASCADE,
    sender_id uuid,
    sender_name varchar(120),
    content text NOT NULL,
    message_type varchar(32) NOT NULL DEFAULT 'text',
    is_pinned boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

COMMENT ON TABLE communication.im_messages IS 'IM 消息正文（软删，按 room 时间倒序读）';

CREATE INDEX IF NOT EXISTS idx_im_messages_room_time
    ON communication.im_messages (room_id, created_at DESC)
    WHERE deleted_at IS NULL;

-- ===== 租户 RLS（与 communication 既有表同口径）=====
ALTER TABLE communication.im_rooms ENABLE ROW LEVEL SECURITY;
ALTER TABLE communication.im_rooms FORCE ROW LEVEL SECURITY;
ALTER TABLE communication.im_room_members ENABLE ROW LEVEL SECURITY;
ALTER TABLE communication.im_room_members FORCE ROW LEVEL SECURITY;
ALTER TABLE communication.im_messages ENABLE ROW LEVEL SECURITY;
ALTER TABLE communication.im_messages FORCE ROW LEVEL SECURITY;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_policies
        WHERE schemaname = 'communication' AND tablename = 'im_rooms'
          AND policyname = 'rls_tenant_isolation'
    ) THEN
        CREATE POLICY rls_tenant_isolation ON communication.im_rooms
            USING (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            )
            WITH CHECK (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            );
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM pg_policies
        WHERE schemaname = 'communication' AND tablename = 'im_room_members'
          AND policyname = 'rls_tenant_isolation'
    ) THEN
        CREATE POLICY rls_tenant_isolation ON communication.im_room_members
            USING (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            )
            WITH CHECK (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            );
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM pg_policies
        WHERE schemaname = 'communication' AND tablename = 'im_messages'
          AND policyname = 'rls_tenant_isolation'
    ) THEN
        CREATE POLICY rls_tenant_isolation ON communication.im_messages
            USING (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            )
            WITH CHECK (
                COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
                OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
            );
    END IF;
END $$;

GRANT SELECT, INSERT, UPDATE, DELETE ON communication.im_rooms TO topems_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON communication.im_room_members TO topems_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON communication.im_messages TO topems_app;
