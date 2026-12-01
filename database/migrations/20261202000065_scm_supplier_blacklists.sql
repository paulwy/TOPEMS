-- T97 供应商黑名单与恢复
-- 冻结是临时的，退出是终局的，中间缺一层"明确禁止合作"的记录：
-- 谁在哪天因为什么被拉黑、几级、到期日、谁解的黑，都要能查。
-- 之前散落在 srm 的 status 里，scm 这边下单入口完全不看。

CREATE TABLE IF NOT EXISTS scm.supplier_blacklists (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       UUID NOT NULL,
    supplier_id     UUID NOT NULL,
    supplier_no     VARCHAR(64),
    supplier_name   VARCHAR(255),
    reason_category VARCHAR(32) NOT NULL DEFAULT 'other',
    severity        VARCHAR(16) NOT NULL DEFAULT 'soft',
    reason          TEXT,
    effective_from  TIMESTAMPTZ NOT NULL DEFAULT now(),
    effective_to    TIMESTAMPTZ,
    status          VARCHAR(16) NOT NULL DEFAULT 'active',
    evidence        JSONB,
    released_at     TIMESTAMPTZ,
    released_by     VARCHAR(100),
    release_reason  TEXT,
    created_by      UUID,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at      TIMESTAMPTZ,
    CONSTRAINT ck_supplier_blacklist_severity CHECK (severity IN ('hard', 'soft')),
    CONSTRAINT ck_supplier_blacklist_status CHECK (status IN ('active', 'released', 'expired')),
    CONSTRAINT ck_supplier_blacklist_category CHECK (
        reason_category IN ('quality', 'delivery', 'compliance', 'finance', 'fraud', 'other')
    )
);

COMMENT ON TABLE scm.supplier_blacklists IS '供应商黑名单（T97）：severity=hard 长期禁入需人工解除，soft 到期自动失效；解除后状态 released';

CREATE INDEX IF NOT EXISTS idx_scm_supplier_blacklist_tenant
    ON scm.supplier_blacklists (tenant_id);
CREATE INDEX IF NOT EXISTS idx_scm_supplier_blacklist_supplier
    ON scm.supplier_blacklists (supplier_id);
CREATE INDEX IF NOT EXISTS idx_scm_supplier_blacklist_status
    ON scm.supplier_blacklists (tenant_id, status);

ALTER TABLE scm.supplier_blacklists ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON scm.supplier_blacklists;
CREATE POLICY rls_tenant_isolation ON scm.supplier_blacklists
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');

-- 补齐 owner/授权收口（与 60–64 同型）：只 ENABLE 不 FORCE 时表 owner 绕过策略；
-- 应用角色 topems_app 无 GRANT 时策略再严也读不到本租户数据。
ALTER TABLE scm.supplier_blacklists FORCE ROW LEVEL SECURITY;
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.supplier_blacklists TO topems_app;
