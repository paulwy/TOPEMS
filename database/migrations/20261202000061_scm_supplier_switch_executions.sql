-- T94 换供执行
-- T93 锁定了「换成谁」，这里把锁定真正落地：在途订单批量转给候选，配额一并交接。

CREATE TABLE IF NOT EXISTS scm.supplier_switch_executions (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id           UUID NOT NULL,
    supplier_id         UUID NOT NULL,
    supplier_name       VARCHAR(255),
    target_supplier_id  UUID NOT NULL,
    target_supplier_name VARCHAR(255),
    transferred_orders  INTEGER NOT NULL DEFAULT 0,
    transferred_amount  NUMERIC(18, 2) NOT NULL DEFAULT 0,
    quota_materials     INTEGER NOT NULL DEFAULT 0,
    handover_quota      BOOLEAN NOT NULL DEFAULT false,
    note                TEXT,
    owner               VARCHAR(100),
    status              VARCHAR(16) NOT NULL DEFAULT 'done',
    detail              JSONB,
    created_by          UUID,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at          TIMESTAMPTZ
);

COMMENT ON TABLE scm.supplier_switch_executions IS '换供执行记录（T94）：一次执行 = 转 N 张在途单 + 可选的配额交接';

CREATE INDEX IF NOT EXISTS idx_scm_switch_exec_tenant
    ON scm.supplier_switch_executions (tenant_id);
CREATE INDEX IF NOT EXISTS idx_scm_switch_exec_supplier
    ON scm.supplier_switch_executions (supplier_id);

ALTER TABLE scm.supplier_switch_executions ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.supplier_switch_executions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON scm.supplier_switch_executions;
CREATE POLICY rls_tenant_isolation ON scm.supplier_switch_executions
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');

-- 应用角色授权：ENABLE/FORCE 只开策略，不授予表权限（topems_app 需显式 GRANT）
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.supplier_switch_executions TO topems_app;
