-- T95 供应商资质到期预警
-- 准入时录的营业执照、体系认证都有有效期，过期了没人提醒等于准入形同虚设。
-- 这里把资质单独建表管起来：到期前 60/30 天预警，续证留痕。

CREATE TABLE IF NOT EXISTS scm.supplier_certificates (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id      UUID NOT NULL,
    supplier_id    UUID NOT NULL,
    supplier_name  VARCHAR(255),
    cert_type      VARCHAR(32) NOT NULL DEFAULT 'other',
    cert_name      VARCHAR(200) NOT NULL,
    cert_no        VARCHAR(120),
    issuer         VARCHAR(200),
    valid_from     DATE,
    valid_to       DATE NOT NULL,
    status         VARCHAR(16) NOT NULL DEFAULT 'valid',
    owner          VARCHAR(100),
    note           TEXT,
    created_by     UUID,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at     TIMESTAMPTZ
);

COMMENT ON TABLE scm.supplier_certificates IS '供应商资质证照（T95）：valid=有效 expiring=临期 expired=已过期 renewed=已续证 revoked=已吊销';
COMMENT ON COLUMN scm.supplier_certificates.cert_type IS 'business_license 营业执照 / quality_system 质量体系 / environmental 环境体系 / safety 安全生产 / other 其他';

CREATE INDEX IF NOT EXISTS idx_scm_supplier_cert_tenant
    ON scm.supplier_certificates (tenant_id);
CREATE INDEX IF NOT EXISTS idx_scm_supplier_cert_supplier
    ON scm.supplier_certificates (supplier_id);
CREATE INDEX IF NOT EXISTS idx_scm_supplier_cert_valid_to
    ON scm.supplier_certificates (valid_to);
CREATE UNIQUE INDEX IF NOT EXISTS uq_scm_supplier_cert_active
    ON scm.supplier_certificates (supplier_id, cert_type, cert_no)
    WHERE deleted_at IS NULL AND status IN ('valid', 'expiring', 'expired');

ALTER TABLE scm.supplier_certificates ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON scm.supplier_certificates;
CREATE POLICY rls_tenant_isolation ON scm.supplier_certificates
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');

-- 补齐 owner/授权收口（与 60/61 同型）：只 ENABLE 不 FORCE 时表 owner 绕过策略；
-- 应用角色 topems_app 无 GRANT 时 RLS 策略再严也读不到自己的租户数据。
ALTER TABLE scm.supplier_certificates FORCE ROW LEVEL SECURITY;
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.supplier_certificates TO topems_app;
