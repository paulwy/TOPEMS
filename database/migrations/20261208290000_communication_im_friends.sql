-- 2026-12-08 方案 B（个人好友关系链）B1a：好友申请 + 好友关系
--
-- 背景：方案 A（企业只读目录，#712/#726/#740）只解决“按企业组织架构查找同事”，
-- 不维护个人好友关系。本迁移为方案 B 建立最小关系模型：
--   1) im_friend_requests：双向好友申请（pending/accepted/rejected/cancelled）；
--   2) im_friends：已建立的好友关系，接受申请时写入双向两行（user_id / friend_user_id）。
-- 分组（contact_groups / members）与备注扩展在后续 B2 迁移处理。
--
-- 隔离口径：与 communication.im_rooms 一致——租户 RLS（tenant_id）兜底；
-- 好友/申请是“属主数据”，应用层必须按当前登录用户 user_id 过滤（租户中间件不注入
-- app.user_id，故不额外建 user 级 RLS policy，避免 GUC 缺失导致误拒）。
--
-- 幂等：IF NOT EXISTS + DO $$ pg_policies / pg_indexes 判重，可重复执行。
-- 无 DELETE/TRUNCATE/DROP，仅 CREATE TABLE/INDEX/POLICY/COMMENT。

CREATE TABLE IF NOT EXISTS communication.im_friend_requests (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    from_user_id uuid NOT NULL,
    to_user_id uuid NOT NULL,
    message varchar(200),
    status varchar(16) NOT NULL DEFAULT 'pending',
    responded_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT chk_im_friend_requests_self CHECK (from_user_id <> to_user_id),
    CONSTRAINT chk_im_friend_requests_status
        CHECK (status IN ('pending', 'accepted', 'rejected', 'cancelled'))
);

COMMENT ON TABLE communication.im_friend_requests IS 'IM 好友申请（双向确认）；同一对用户仅允许一条 pending';
COMMENT ON COLUMN communication.im_friend_requests.from_user_id IS '申请人 IAM user_id';
COMMENT ON COLUMN communication.im_friend_requests.to_user_id IS '被申请人 IAM user_id';
COMMENT ON COLUMN communication.im_friend_requests.status IS 'pending/accepted/rejected/cancelled';

-- 收到的申请（待办）：to_user + status + 时间倒序
CREATE INDEX IF NOT EXISTS idx_im_friend_requests_incoming
    ON communication.im_friend_requests (tenant_id, to_user_id, status, created_at DESC);
-- 发出的申请：from_user + status
CREATE INDEX IF NOT EXISTS idx_im_friend_requests_outgoing
    ON communication.im_friend_requests (tenant_id, from_user_id, status, created_at DESC);
-- 同一对用户（A→B）同时只允许一条待处理申请
CREATE UNIQUE INDEX IF NOT EXISTS uq_im_friend_requests_pending
    ON communication.im_friend_requests (tenant_id, from_user_id, to_user_id)
    WHERE status = 'pending';

CREATE TABLE IF NOT EXISTS communication.im_friends (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    user_id uuid NOT NULL,
    friend_user_id uuid NOT NULL,
    remark varchar(100),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    CONSTRAINT chk_im_friends_self CHECK (user_id <> friend_user_id)
);

COMMENT ON TABLE communication.im_friends IS 'IM 好友关系（接受申请后双向两行）；软删表示解除好友';
COMMENT ON COLUMN communication.im_friends.user_id IS '关系属主（这一行属于谁）';
COMMENT ON COLUMN communication.im_friends.friend_user_id IS '好友 IAM user_id';
COMMENT ON COLUMN communication.im_friends.remark IS '好友备注名（仅属主可见）';

-- 我的好友列表：属主 + 未删除
CREATE INDEX IF NOT EXISTS idx_im_friends_user_active
    ON communication.im_friends (tenant_id, user_id, created_at DESC)
    WHERE deleted_at IS NULL;
-- 反向查询（谁把我加为好友 / 解除时双向定位）
CREATE INDEX IF NOT EXISTS idx_im_friends_friend
    ON communication.im_friends (tenant_id, friend_user_id)
    WHERE deleted_at IS NULL;
-- 同一属主对同一好友仅一条有效关系（解除后可重新添加）
CREATE UNIQUE INDEX IF NOT EXISTS uq_im_friends_active
    ON communication.im_friends (tenant_id, user_id, friend_user_id)
    WHERE deleted_at IS NULL;

-- ===== 租户 RLS（与 communication 既有表同口径）=====
ALTER TABLE communication.im_friend_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE communication.im_friend_requests FORCE ROW LEVEL SECURITY;
ALTER TABLE communication.im_friends ENABLE ROW LEVEL SECURITY;
ALTER TABLE communication.im_friends FORCE ROW LEVEL SECURITY;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_policies
        WHERE schemaname = 'communication' AND tablename = 'im_friend_requests'
          AND policyname = 'rls_tenant_isolation'
    ) THEN
        CREATE POLICY rls_tenant_isolation ON communication.im_friend_requests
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
        WHERE schemaname = 'communication' AND tablename = 'im_friends'
          AND policyname = 'rls_tenant_isolation'
    ) THEN
        CREATE POLICY rls_tenant_isolation ON communication.im_friends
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
