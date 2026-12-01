-- T102 供应商资质催办
-- 资质台账能看出"30 家一条资质都没登记"，但那只是个数；谁在催、催到哪天、
-- 催了几回没回音，全在采购的微信里。这里把催办做成可查的待办。

CREATE TABLE IF NOT EXISTS scm.supplier_certificate_requests (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id      UUID NOT NULL,
    supplier_id    UUID NOT NULL,
    supplier_no    VARCHAR(64),
    supplier_name  VARCHAR(255),
    cert_type      VARCHAR(32) NOT NULL DEFAULT 'business_license',
    cert_name      VARCHAR(200) NOT NULL,
    owner          VARCHAR(100),
    due_date       DATE,
    status         VARCHAR(16) NOT NULL DEFAULT 'open',
    note           TEXT,
    requested_by   UUID,
    requested_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    closed_at      TIMESTAMPTZ,
    closed_by      UUID,
    close_note     TEXT,
    certificate_id UUID,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at     TIMESTAMPTZ
);

COMMENT ON TABLE scm.supplier_certificate_requests IS '供应商资质催办（T102）：open=催办中 done=已补齐 waived=不催了';
COMMENT ON COLUMN scm.supplier_certificate_requests.cert_type IS 'business_license 营业执照 / quality_system 质量体系 / environmental 环境体系 / safety 安全生产 / other 其他';

CREATE INDEX IF NOT EXISTS idx_scm_supplier_cert_req_tenant
    ON scm.supplier_certificate_requests (tenant_id);
CREATE INDEX IF NOT EXISTS idx_scm_supplier_cert_req_supplier
    ON scm.supplier_certificate_requests (supplier_id);
CREATE INDEX IF NOT EXISTS idx_scm_supplier_cert_req_due
    ON scm.supplier_certificate_requests (due_date);
-- 同一家同一类资质只留一条在催的，避免点两下建出两条待办
CREATE UNIQUE INDEX IF NOT EXISTS uq_scm_supplier_cert_req_open
    ON scm.supplier_certificate_requests (supplier_id, cert_type)
    WHERE deleted_at IS NULL AND status = 'open';

ALTER TABLE scm.supplier_certificate_requests ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON scm.supplier_certificate_requests;
CREATE POLICY rls_tenant_isolation ON scm.supplier_certificate_requests
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');

ALTER TABLE scm.supplier_certificate_requests FORCE ROW LEVEL SECURITY;
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.supplier_certificate_requests TO topems_app;
