-- wms.transfers / wms.transfer_items 补租户隔离 RLS（2026-12-10）
--
-- 背景：rls-coverage 门禁报"新增 2 张有租户列却无策略的表"：
--   + wms.transfer_items
--   + wms.transfers
--   两张表都是 relrowsecurity=f / 策略 0 条，本地库各 0 行。
--
-- 来源：这两张表由调拨（transfer）功能引入，建表时只带了 tenant_id 列，
--   没有跟同域其它 40 张表一起挂 rls_tenant_isolation —— 同域 alerts / inventory /
--   discrepancy_records 全是 ENABLE + FORCE + rls_tenant_isolation，这里补齐到同一口径。
--
-- 策略表达式与同域一致：系统通道（app.rls_system='on'）放行，否则按 app.tenant_id 过滤。
-- 两张表都是 0 行，补策略不涉及历史数据回填。
--
-- 幂等：ENABLE/FORCE 可重复执行；策略先 DROP IF EXISTS 再建。

ALTER TABLE wms.transfers ENABLE ROW LEVEL SECURITY;
ALTER TABLE wms.transfers FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON wms.transfers;
CREATE POLICY rls_tenant_isolation ON wms.transfers
    FOR ALL
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );

ALTER TABLE wms.transfer_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE wms.transfer_items FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON wms.transfer_items;
CREATE POLICY rls_tenant_isolation ON wms.transfer_items
    FOR ALL
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );