-- T104 资质催办超期升级
-- T102/T103 能看出"催了 11 天没回音"，可催不动之后没有下一步：再催一遍没人记，
-- 升级冻结要人手动去冻结台账重填一遍，于是超期的催办单就一直挂在 open。
-- 这里把"再催一次"和"升级"都做成动作，升级冻结直接落冻结记录。

ALTER TABLE scm.supplier_certificate_requests
    ADD COLUMN IF NOT EXISTS remind_count INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS last_reminded_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS escalated_level VARCHAR(24);

COMMENT ON COLUMN scm.supplier_certificate_requests.remind_count IS '催了几回（T104）';
COMMENT ON COLUMN scm.supplier_certificate_requests.escalated_level IS '已升级到哪一档：freeze 冻结 / exit_review 退出评估';

CREATE TABLE IF NOT EXISTS scm.supplier_cert_escalations (
    id            UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id     UUID NOT NULL,
    supplier_id   UUID NOT NULL,
    supplier_no   VARCHAR(64),
    supplier_name VARCHAR(255),
    request_id    UUID NOT NULL,
    cert_type     VARCHAR(32),
    cert_name     VARCHAR(200),
    action        VARCHAR(16) NOT NULL,
    level         VARCHAR(24),
    overdue_days  INTEGER NOT NULL DEFAULT 0,
    remind_count  INTEGER NOT NULL DEFAULT 0,
    note          TEXT,
    acted_by      UUID,
    acted_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at    TIMESTAMPTZ
);

COMMENT ON TABLE scm.supplier_cert_escalations IS '资质催办升级留痕（T104）：remind=再催一次 escalate=升级冻结/退出评估';

CREATE INDEX IF NOT EXISTS idx_scm_cert_escalation_tenant
    ON scm.supplier_cert_escalations (tenant_id);
CREATE INDEX IF NOT EXISTS idx_scm_cert_escalation_request
    ON scm.supplier_cert_escalations (request_id, acted_at DESC);
CREATE INDEX IF NOT EXISTS idx_scm_cert_escalation_supplier
    ON scm.supplier_cert_escalations (supplier_id);

ALTER TABLE scm.supplier_cert_escalations ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON scm.supplier_cert_escalations;
CREATE POLICY rls_tenant_isolation ON scm.supplier_cert_escalations
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');

ALTER TABLE scm.supplier_cert_escalations FORCE ROW LEVEL SECURITY;
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.supplier_cert_escalations TO topems_app;
