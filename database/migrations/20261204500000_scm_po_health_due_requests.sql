-- T187 整改承诺日改期申请：把「偷偷改 due_date」变成可审的申请。
CREATE TABLE IF NOT EXISTS scm.po_health_due_requests (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    po_no varchar(64) NOT NULL,
    owner_name varchar(100),
    old_due date,
    new_due date NOT NULL,
    days_pushed integer NOT NULL DEFAULT 0,
    reason text NOT NULL,
    status varchar(16) NOT NULL DEFAULT 'pending',
    decided_by uuid,
    decided_name varchar(100),
    decided_at timestamptz,
    decision_note text,
    created_by uuid,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_scm_po_health_due_requests_tenant
    ON scm.po_health_due_requests (tenant_id, status, created_at DESC);

CREATE UNIQUE INDEX IF NOT EXISTS uq_scm_po_health_due_requests_pending
    ON scm.po_health_due_requests (tenant_id, po_no)
    WHERE status = 'pending';

COMMENT ON TABLE scm.po_health_due_requests IS 'T187 整改承诺日改期申请：主管批准后才回写 due_date';
COMMENT ON COLUMN scm.po_health_due_requests.days_pushed IS '新承诺日 - 原承诺日（天），原值缺失时为 0';
COMMENT ON COLUMN scm.po_health_due_requests.status IS 'pending / approved / rejected';

GRANT SELECT, INSERT, UPDATE ON scm.po_health_due_requests TO topems_app;

ALTER TABLE scm.po_health_due_requests ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.po_health_due_requests FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS p_scm_po_health_due_requests_tenant ON scm.po_health_due_requests;
CREATE POLICY p_scm_po_health_due_requests_tenant ON scm.po_health_due_requests
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid);

-- 回滚：DROP TABLE IF EXISTS scm.po_health_due_requests;
