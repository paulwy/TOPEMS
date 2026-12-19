-- ============================================================
-- 20261219043118_notification_archive_config.sql
--
-- 通知归档配置持久化 + 归档时间戳
--
-- 背景（2026-12-19 裁决）：
--   1. `notification.archive_config` 在 20260908000012_dead_tables_cleanup 被删后，
--      `GET/PUT /notifications/archive/config` 长期只回 501，前端归档设置弹窗成为死 UI；
--      自动归档天数/保留天数无处可配，`run_auto_archive` 只能写死 30 天。
--   2. `run_auto_archive` 的软删除条件与归档条件同窗口（都是 created_at < NOW()-30d），
--      刚被归档的通知在同一次执行里就被软删除，归档形同虚设。
--      修正需要「归档时间」列 + 「保留天数」配置，两处条件才能分开。
--   3. `public.core_notifications` 没有 archived_at，但归档列表接口与前端详情都在读它。
--
-- 变更内容：
--   1. public.core_notifications 增加 archived_at timestamptz（可空）；
--      存量已归档行以 created_at 回填，避免历史数据详情里显示空归档时间。
--   2. 新建 communication.notification_archive_config（一租户一行）：
--      enabled / auto_archive_days / retention_days / updated_by / 时间戳。
--      取值域：1..3650 天；retention_days 语义是「归档后再保留多少天」。
--   3. 唯一索引 uq_notification_archive_config_tenant (tenant_id)。
--   4. ENABLE + FORCE RLS + tenant_isolation 策略（与 core_notifications 同形状）。
--   5. 为归档清理扫描建部分索引 (user_id, archived_at)。
--
-- 幂等性：ADD COLUMN IF NOT EXISTS / CREATE TABLE IF NOT EXISTS /
--   CREATE INDEX IF NOT EXISTS / 策略先 DROP 再 CREATE，可安全重放。
-- 文件内不含 BEGIN/COMMIT：入口统一用 psql --single-transaction / sqlx 事务包裹。
-- 回滚：database/rollback/20261219043118_notification_archive_config.rollback.sql
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

-- ------------------------------------------------------------
-- 1. 归档时间列 + 存量回填
-- ------------------------------------------------------------
ALTER TABLE public.core_notifications
    ADD COLUMN IF NOT EXISTS archived_at timestamp with time zone;

COMMENT ON COLUMN public.core_notifications.archived_at IS
    '归档时间：is_archived 置 true 时写入，取消归档时清空；自动清理按此列计算保留期';

-- 存量已归档行：没有更准确的依据，用创建时间回填（语义上只填 NULL 空值、不改
-- is_archived/deleted_at；带 SET 的 UPDATE 按破坏性门禁口径仍登记豁免标记）
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 存量已归档通知回填 archived_at = created_at，只填空值，不动 is_archived/deleted_at
-- destructive-owner: communication
-- destructive-ticket: NOTIF-ARCHIVE-20261219
-- destructive-expires: 2027-05-31
-- destructive-max-rows: 500000
-- destructive-backup: 迁移前 pg_dump -t public.core_notifications（仅需 archived_at 列做恢复对照）
UPDATE public.core_notifications
SET archived_at = COALESCE(archived_at, created_at)
WHERE is_archived = TRUE
  AND archived_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_core_notifications_user_archived_at
    ON public.core_notifications (user_id, archived_at)
    WHERE is_archived = TRUE AND deleted_at IS NULL;

-- ------------------------------------------------------------
-- 2. 归档配置表（communication 模块自有 schema）
-- ------------------------------------------------------------
CREATE TABLE IF NOT EXISTS communication.notification_archive_config (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    enabled boolean NOT NULL DEFAULT false,
    auto_archive_days integer NOT NULL DEFAULT 30
        CONSTRAINT ck_notification_archive_config_auto_days
        CHECK (auto_archive_days BETWEEN 1 AND 3650),
    retention_days integer NOT NULL DEFAULT 90
        CONSTRAINT ck_notification_archive_config_retention_days
        CHECK (retention_days BETWEEN 1 AND 3650),
    updated_by character varying(128),
    created_at timestamp with time zone NOT NULL DEFAULT now(),
    updated_at timestamp with time zone NOT NULL DEFAULT now()
);

COMMENT ON TABLE communication.notification_archive_config IS
    '通知归档配置：按租户一行，未建行时服务端按默认值（未启用/30 天/保留 90 天）返回';
COMMENT ON COLUMN communication.notification_archive_config.auto_archive_days IS
    '自动归档天数：未读且创建超过该天数的通知置为已归档';
COMMENT ON COLUMN communication.notification_archive_config.retention_days IS
    '保留天数：归档后超过该天数的通知被软删除（按 archived_at 计算）';

CREATE UNIQUE INDEX IF NOT EXISTS uq_notification_archive_config_tenant
    ON communication.notification_archive_config (tenant_id);

-- ------------------------------------------------------------
-- 3. RLS：与 public.core_notifications 同形状（租户隔离 + 空租户放行）
-- ------------------------------------------------------------
ALTER TABLE communication.notification_archive_config ENABLE ROW LEVEL SECURITY;
ALTER TABLE communication.notification_archive_config FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS tenant_isolation_notification_archive_config
    ON communication.notification_archive_config;

CREATE POLICY tenant_isolation_notification_archive_config
    ON communication.notification_archive_config
    USING (
        COALESCE(current_setting('app.tenant_id'::text, true), ''::text) = '00000000-0000-0000-0000-000000000000'::text
        OR current_setting('app.tenant_id'::text, true) IS NULL
        OR current_setting('app.tenant_id'::text, true) = ''::text
        OR tenant_id IS NULL
        OR (tenant_id)::text = NULLIF(current_setting('app.tenant_id'::text, true), ''::text)
    )
    WITH CHECK (
        COALESCE(current_setting('app.tenant_id'::text, true), ''::text) = '00000000-0000-0000-0000-000000000000'::text
        OR current_setting('app.tenant_id'::text, true) IS NULL
        OR current_setting('app.tenant_id'::text, true) = ''::text
        OR tenant_id IS NULL
        OR (tenant_id)::text = NULLIF(current_setting('app.tenant_id'::text, true), ''::text)
    );
