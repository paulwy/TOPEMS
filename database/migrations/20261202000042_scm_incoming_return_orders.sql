-- T76 来料退货单：不合格退货从"只记处置结论"升级为可跟进的退货单
-- 状态：pending（已生成待发运）→ shipped（已发运）→ completed（已办结）

CREATE TABLE IF NOT EXISTS scm.incoming_return_orders (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL DEFAULT '00000000-0000-0000-0000-000000000001'::uuid,
    return_number text NOT NULL,
    inspection_id uuid,
    inspection_number text,
    notice_id uuid,
    notice_number text,
    purchase_order_number text,
    supplier_id uuid,
    supplier_name text,
    warehouse_id uuid,
    warehouse_name text,
    material_code text,
    material_name text,
    specification text,
    unit text,
    batch_number text,
    return_quantity numeric(15, 3) NOT NULL DEFAULT 0,
    reason text,
    status varchar(20) NOT NULL DEFAULT 'pending',
    shipped_at timestamptz,
    completed_at timestamptz,
    remark text,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE UNIQUE INDEX IF NOT EXISTS ux_scm_incoming_return_tenant_number
    ON scm.incoming_return_orders (tenant_id, return_number)
    WHERE deleted_at IS NULL;

CREATE UNIQUE INDEX IF NOT EXISTS ux_scm_incoming_return_inspection
    ON scm.incoming_return_orders (tenant_id, inspection_id)
    WHERE deleted_at IS NULL AND inspection_id IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_scm_incoming_return_status
    ON scm.incoming_return_orders (tenant_id, status)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_scm_incoming_return_supplier
    ON scm.incoming_return_orders (tenant_id, supplier_id)
    WHERE deleted_at IS NULL;

ALTER TABLE scm.incoming_return_orders ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.incoming_return_orders FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON scm.incoming_return_orders;
CREATE POLICY rls_tenant_isolation ON scm.incoming_return_orders
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );
