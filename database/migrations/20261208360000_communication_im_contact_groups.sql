-- 2026-12-08 方案 B（个人好友关系链）B2a：好友分组 + 分组成员
--
-- 背景：B1a（20261208290000）已建立好友关系 im_friends（含备注）。本迁移补齐“自定义分组”：
--   1) im_contact_groups：属主的好友分组（name/sort，软删）；
--   2) im_contact_group_members：分组-好友多对多关联（一个好友可属于多个分组）。
-- 备注仍存于 im_friends.remark，不在此冗余；成员关联为纯关系数据，移除成员/删除分组时
-- 由后端物理删除对应 member 行（不删 im_friends 好友关系）。
--
-- 隔离口径：与 communication.im_rooms / im_friends 一致——租户 RLS（tenant_id）兜底；
-- 分组与成员均为“属主数据”，应用层必须按当前登录用户 user_id 过滤（租户中间件不注入
-- app.user_id，故不额外建 user 级 RLS policy，避免 GUC 缺失导致误拒）。members 冗余
-- user_id（分组属主），使“我的分组成员”可直接按 user_id 过滤，无需 join 分组表。
--
-- 幂等：IF NOT EXISTS + DO $$ pg_policies 判重，可重复执行。
-- 无 DELETE/TRUNCATE/DROP，仅 CREATE TABLE/INDEX/POLICY/COMMENT。

CREATE TABLE IF NOT EXISTS communication.im_contact_groups (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    user_id uuid NOT NULL,
    name varchar(50) NOT NULL,
    sort integer NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    CONSTRAINT chk_im_contact_groups_name_nonempty CHECK (btrim(name) <> '')
);

COMMENT ON TABLE communication.im_contact_groups IS 'IM 好友自定义分组（属主维度，软删）';
COMMENT ON COLUMN communication.im_contact_groups.user_id IS '分组属主 IAM user_id';
COMMENT ON COLUMN communication.im_contact_groups.name IS '分组名称（同属主活跃分组内唯一）';
COMMENT ON COLUMN communication.im_contact_groups.sort IS '展示排序，越小越靠前';

-- 同属主的活跃分组名称唯一（软删后可重建同名分组）
CREATE UNIQUE INDEX IF NOT EXISTS uq_im_contact_groups_name_active
    ON communication.im_contact_groups (tenant_id, user_id, name)
    WHERE deleted_at IS NULL;
-- 分组列表：属主 + 未删除 + 排序
CREATE INDEX IF NOT EXISTS idx_im_contact_groups_user
    ON communication.im_contact_groups (tenant_id, user_id, sort, created_at)
    WHERE deleted_at IS NULL;

CREATE TABLE IF NOT EXISTS communication.im_contact_group_members (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    user_id uuid NOT NULL,
    group_id uuid NOT NULL,
    friend_user_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT chk_im_contact_group_members_not_self CHECK (friend_user_id <> user_id)
);

COMMENT ON TABLE communication.im_contact_group_members IS 'IM 分组成员关联（多对多）；移除成员/删组时物理删除本行，不影响好友关系';
COMMENT ON COLUMN communication.im_contact_group_members.user_id IS '分组属主（冗余，便于应用层按 user_id 过滤）';
COMMENT ON COLUMN communication.im_contact_group_members.group_id IS '所属分组 im_contact_groups.id';
COMMENT ON COLUMN communication.im_contact_group_members.friend_user_id IS '好友 IAM user_id';

-- 同一分组内同一好友仅一条成员关联（成员行为物理删除，无需部分唯一索引）
CREATE UNIQUE INDEX IF NOT EXISTS uq_im_contact_group_members_group_friend
    ON communication.im_contact_group_members (tenant_id, group_id, friend_user_id);
-- 按好友反查其所在分组
CREATE INDEX IF NOT EXISTS idx_im_contact_group_members_friend
    ON communication.im_contact_group_members (tenant_id, user_id, friend_user_id);
-- 按分组列成员
CREATE INDEX IF NOT EXISTS idx_im_contact_group_members_group
    ON communication.im_contact_group_members (tenant_id, group_id);

-- ===== 租户 RLS（与 communication 既有表同口径）=====
ALTER TABLE communication.im_contact_groups ENABLE ROW LEVEL SECURITY;
ALTER TABLE communication.im_contact_groups FORCE ROW LEVEL SECURITY;
ALTER TABLE communication.im_contact_group_members ENABLE ROW LEVEL SECURITY;
ALTER TABLE communication.im_contact_group_members FORCE ROW LEVEL SECURITY;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_policies
        WHERE schemaname = 'communication' AND tablename = 'im_contact_groups'
          AND policyname = 'rls_tenant_isolation'
    ) THEN
        CREATE POLICY rls_tenant_isolation ON communication.im_contact_groups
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
        WHERE schemaname = 'communication' AND tablename = 'im_contact_group_members'
          AND policyname = 'rls_tenant_isolation'
    ) THEN
        CREATE POLICY rls_tenant_isolation ON communication.im_contact_group_members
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
