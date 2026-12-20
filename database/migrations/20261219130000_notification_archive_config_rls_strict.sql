-- ============================================================
-- 20261219130000_notification_archive_config_rls_strict.sql
--
-- 把 communication.notification_archive_config 的租户策略从 fail-open 收紧为
-- 与全库一致的 rls_tenant_isolation 形态。
--
-- 背景（2026-12-19）：
--   20261219043118 建表时把策略写成 fail-open：空串租户、未设租户、空租户列、全零 UUID 都放行，
--   注释自称「与 core_notifications 同形状」，但 core_notifications 早在
--   20261119131000_rls_normalize_batch2_rename_legacy 就被规范化成
--   「系统通道 on，或租户列等于当前会话租户」两分支，
--   所以这里复制到的是已经退役的 legacy 形状。
--   后果：scripts/ci/check-rls-policy-shape.sh 判红（严格扫描 >= 20261110100000），
--   而这会在下一个改动迁移的 PR 上暴露；写路径还能落进不带租户的行。
--
-- 变更内容（只动策略，不动表结构与数据）：
--   1. 删掉 20261219043118 建的 tenant_isolation_notification_archive_config；
--   2. 按规范化范式建 rls_tenant_isolation（AS PERMISSIVE FOR ALL）；
--   3. 幂等重述 ENABLE + FORCE ROW LEVEL SECURITY。
--   例外通道仍是 app.rls_system = 'on'（系统任务/迁移回放），与其它表一致。
--
-- 幂等性：两条 DROP POLICY IF EXISTS + CREATE POLICY，可安全重放。
-- 文件内不含 BEGIN/COMMIT：入口统一用 psql --single-transaction / sqlx 事务包裹。
-- 回滚：database/rollback/20261219130000_notification_archive_config_rls_strict.rollback.sql
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '30s';

ALTER TABLE communication.notification_archive_config ENABLE ROW LEVEL SECURITY;
ALTER TABLE communication.notification_archive_config FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS tenant_isolation_notification_archive_config
    ON communication.notification_archive_config;
DROP POLICY IF EXISTS rls_tenant_isolation
    ON communication.notification_archive_config;

CREATE POLICY rls_tenant_isolation
    ON communication.notification_archive_config
    AS PERMISSIVE FOR ALL
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );