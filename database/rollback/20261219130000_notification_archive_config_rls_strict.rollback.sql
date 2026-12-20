-- ============================================================
-- 20261219130000_notification_archive_config_rls_strict.rollback.sql
--
-- 回滚 20261219130000：把 communication.notification_archive_config 的策略
-- 退回到 20261219043118 建表时的形状。仅在需要回退该收紧动作时使用。
--
-- 注意：退回后 fail-open 形态会重新出现，check-rls-policy-shape.sh 会判红；
-- 该文件本身位于 database/rollback/，不在策略静态扫描范围内。
-- ============================================================

SET lock_timeout = '5s';
SET statement_timeout = '30s';

DROP POLICY IF EXISTS rls_tenant_isolation
    ON communication.notification_archive_config;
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