-- Web Push 端到端持久层（B416）
--
-- 背景：/push-config 系列此前在 communication crate 是 comm_stub（200 空数据），
-- 前端 /push-config/test 打不出任何真通知；浏览器端也没有订阅链路。
-- 本迁移落两张表，把「VAPID 密钥」与「浏览器 PushSubscription」变成可持久化的事实：
--
--   communication.web_push_settings          每租户一对 VAPID 密钥（首次使用时惰性生成）
--   communication.notification_push_subscriptions  浏览器订阅（endpoint 是能力 URL，按用户隔离）
--
-- 安全口径：
--   * 两张表都 ENABLE + FORCE ROW LEVEL SECURITY，策略 = 系统通道 OR 本租户；
--   * subscription.endpoint 等价于 bearer 凭证，API 只返回 origin 掩码，不返回原文；
--   * 私钥不经 API 暴露，只有服务端在同一事务内读取。
--
-- 幂等：CREATE TABLE/INDEX IF NOT EXISTS；策略先 DROP IF EXISTS 再建；GRANT 可重复执行。
-- 无显式 BEGIN/COMMIT（执行器负责事务）。
-- 回滚见 database/rollback/20261204090000_web_push_subscriptions.rollback.sql

CREATE TABLE IF NOT EXISTS communication.web_push_settings (
    tenant_id         uuid PRIMARY KEY,
    vapid_public_key  text NOT NULL,
    vapid_private_key text NOT NULL,
    subject           text NOT NULL DEFAULT 'mailto:ops@topems.local',
    created_at        timestamptz NOT NULL DEFAULT NOW(),
    rotated_at        timestamptz,
    CONSTRAINT chk_web_push_settings_public_key CHECK (char_length(vapid_public_key) BETWEEN 80 AND 120),
    CONSTRAINT chk_web_push_settings_private_key CHECK (char_length(vapid_private_key) BETWEEN 30 AND 80),
    CONSTRAINT chk_web_push_settings_subject CHECK (subject LIKE 'mailto:%' OR subject LIKE 'https://%')
);

CREATE TABLE IF NOT EXISTS communication.notification_push_subscriptions (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id     uuid NOT NULL,
    user_id       uuid NOT NULL,
    endpoint      text NOT NULL,
    p256dh        text NOT NULL,
    auth          text NOT NULL,
    locale        text,
    user_agent    text,
    enabled       boolean NOT NULL DEFAULT true,
    failure_count int NOT NULL DEFAULT 0,
    last_error    text,
    created_at    timestamptz NOT NULL DEFAULT NOW(),
    last_seen_at  timestamptz NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_notification_push_subscriptions_endpoint UNIQUE (tenant_id, endpoint),
    CONSTRAINT chk_notification_push_subscriptions_endpoint CHECK (char_length(endpoint) BETWEEN 20 AND 2048),
    CONSTRAINT chk_notification_push_subscriptions_p256dh CHECK (char_length(p256dh) BETWEEN 80 AND 120),
    CONSTRAINT chk_notification_push_subscriptions_auth CHECK (char_length(auth) BETWEEN 20 AND 40),
    CONSTRAINT chk_notification_push_subscriptions_failures CHECK (failure_count >= 0)
);

CREATE INDEX IF NOT EXISTS idx_push_subscriptions_user
    ON communication.notification_push_subscriptions (tenant_id, user_id)
    WHERE enabled;

ALTER TABLE communication.web_push_settings ENABLE ROW LEVEL SECURITY;
ALTER TABLE communication.web_push_settings FORCE ROW LEVEL SECURITY;
ALTER TABLE communication.notification_push_subscriptions ENABLE ROW LEVEL SECURITY;
ALTER TABLE communication.notification_push_subscriptions FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS web_push_settings_tenant_isolation ON communication.web_push_settings;
CREATE POLICY web_push_settings_tenant_isolation
    ON communication.web_push_settings
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );

DROP POLICY IF EXISTS push_subscriptions_tenant_isolation ON communication.notification_push_subscriptions;
CREATE POLICY push_subscriptions_tenant_isolation
    ON communication.notification_push_subscriptions
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );

GRANT SELECT, INSERT, UPDATE, DELETE ON communication.web_push_settings TO topems_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON communication.notification_push_subscriptions TO topems_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON communication.web_push_settings TO topems_owner;
GRANT SELECT, INSERT, UPDATE, DELETE ON communication.notification_push_subscriptions TO topems_owner;
