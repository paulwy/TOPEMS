-- T96 供应商退出交接
-- 停用/归档以前改个状态就完事，但在途单、未结扣款、未闭环退货还挂着。
-- 这里做退出体检：blocker 不清零不许归档，warning 允许带说明归档，全过程留痕。

CREATE TABLE IF NOT EXISTS scm.supplier_exits (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id     UUID NOT NULL,
    supplier_id   UUID NOT NULL,
    supplier_name VARCHAR(255),
    action        VARCHAR(16) NOT NULL DEFAULT 'archive',
    from_status   VARCHAR(32),
    to_status     VARCHAR(32),
    blockers      INTEGER NOT NULL DEFAULT 0,
    warnings      INTEGER NOT NULL DEFAULT 0,
    note          TEXT,
    owner         VARCHAR(100),
    snapshot      JSONB,
    created_by    UUID,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at    TIMESTAMPTZ
);

COMMENT ON TABLE scm.supplier_exits IS '供应商退出交接（T96）：action=archive 归档 / deactivate 停用；blockers>0 时不允许执行';

CREATE INDEX IF NOT EXISTS idx_scm_supplier_exit_tenant
    ON scm.supplier_exits (tenant_id);
CREATE INDEX IF NOT EXISTS idx_scm_supplier_exit_supplier
    ON scm.supplier_exits (supplier_id);

ALTER TABLE scm.supplier_exits ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON scm.supplier_exits;
CREATE POLICY rls_tenant_isolation ON scm.supplier_exits
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');

-- 补齐 owner/授权收口（与 60/61 同型）：只 ENABLE 不 FORCE 时表 owner 绕过策略；
-- 应用角色 topems_app 无 GRANT 时 RLS 策略再严也读不到自己的租户数据。
ALTER TABLE scm.supplier_exits FORCE ROW LEVEL SECURITY;
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.supplier_exits TO topems_app;
