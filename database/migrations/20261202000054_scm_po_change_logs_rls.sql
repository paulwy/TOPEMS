-- scm.po_change_logs 补租户隔离（T70 建表时漏了 RLS）。
--
-- 该表有 tenant_id NOT NULL，但 rls-coverage 门禁报「有租户列却无策略」：
-- 未开 RLS 时，任何持有 scm schema 权限的连接都能跨租户读到别家的采购变更留痕。
-- 与同批 scm 表（如 quota_allocation_batches）保持同一形态：
-- ENABLE + FORCE + rls_tenant_isolation（系统通道 app.rls_system=on 放行，其余按 app.tenant_id fail-closed）。

ALTER TABLE scm.po_change_logs ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.po_change_logs FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON scm.po_change_logs;
CREATE POLICY rls_tenant_isolation ON scm.po_change_logs
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    );

GRANT SELECT, INSERT, UPDATE, DELETE ON scm.po_change_logs TO topems_app;
