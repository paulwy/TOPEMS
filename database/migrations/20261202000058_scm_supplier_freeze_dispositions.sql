-- T91 供应商冻结后的在途订单处置
-- 冻结只是把「新单」拦住了，手里还在跑的单子没人管：这批给每张在途单一个处置结论
-- （保留 / 转单 / 取消），并留下谁在什么时候做的决定。

CREATE TABLE IF NOT EXISTS scm.supplier_freeze_dispositions (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id             UUID NOT NULL,
    supplier_id           UUID NOT NULL,
    supplier_name         VARCHAR(255),
    order_id              UUID NOT NULL,
    po_no                 VARCHAR(64),
    order_amount          NUMERIC(18, 2) DEFAULT 0,
    order_status          VARCHAR(32),
    disposition           VARCHAR(16) NOT NULL DEFAULT 'pending',
    target_supplier_id    UUID,
    target_supplier_name  VARCHAR(255),
    remark                TEXT,
    owner                 VARCHAR(100),
    resolved_at           TIMESTAMPTZ,
    created_by            UUID,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at            TIMESTAMPTZ
);

COMMENT ON TABLE scm.supplier_freeze_dispositions IS '供应商冻结期间在途采购订单的处置记录（T91）';
COMMENT ON COLUMN scm.supplier_freeze_dispositions.disposition IS 'pending=待处置 keep=保留转收 transfer=转给其他供应商 cancel=取消订单';

CREATE INDEX IF NOT EXISTS idx_scm_freeze_disp_tenant
    ON scm.supplier_freeze_dispositions (tenant_id);
CREATE INDEX IF NOT EXISTS idx_scm_freeze_disp_supplier
    ON scm.supplier_freeze_dispositions (supplier_id);
CREATE UNIQUE INDEX IF NOT EXISTS uq_scm_freeze_disp_order
    ON scm.supplier_freeze_dispositions (order_id)
    WHERE deleted_at IS NULL;

ALTER TABLE scm.supplier_freeze_dispositions ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.supplier_freeze_dispositions FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON scm.supplier_freeze_dispositions;
CREATE POLICY rls_tenant_isolation ON scm.supplier_freeze_dispositions
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');

-- 2026-12-01 插队改号时补：应用角色需显式授权（ENABLE 只是开启策略，不给权限）
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.supplier_freeze_dispositions TO topems_app;
