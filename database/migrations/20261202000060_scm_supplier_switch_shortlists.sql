-- T93 换供候选锁定
-- 复盘结论为「考虑换供」时，先从能供同物料、状态正常、未被冻结的供应商里挑出候选并锁定，
-- 后续真正转单（T91）时按锁定结果执行。

CREATE TABLE IF NOT EXISTS scm.supplier_switch_shortlists (
    id                   UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id            UUID NOT NULL,
    supplier_id          UUID NOT NULL,
    supplier_name        VARCHAR(255),
    target_supplier_id   UUID NOT NULL,
    target_supplier_name VARCHAR(255),
    shared_materials     INTEGER DEFAULT 0,
    coverage_pct         NUMERIC(6, 2) DEFAULT 0,
    score                NUMERIC(6, 2) DEFAULT 0,
    note                 TEXT,
    owner                VARCHAR(100),
    status               VARCHAR(16) NOT NULL DEFAULT 'shortlisted',
    created_by           UUID,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at           TIMESTAMPTZ
);

COMMENT ON TABLE scm.supplier_switch_shortlists IS '换供候选锁定（T93）：shortlisted=已锁定 converted=已转单 dropped=已放弃';

CREATE INDEX IF NOT EXISTS idx_scm_switch_shortlist_tenant
    ON scm.supplier_switch_shortlists (tenant_id);
CREATE INDEX IF NOT EXISTS idx_scm_switch_shortlist_supplier
    ON scm.supplier_switch_shortlists (supplier_id);
CREATE UNIQUE INDEX IF NOT EXISTS uq_scm_switch_shortlist_pair
    ON scm.supplier_switch_shortlists (supplier_id, target_supplier_id)
    WHERE deleted_at IS NULL;

ALTER TABLE scm.supplier_switch_shortlists ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.supplier_switch_shortlists FORCE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON scm.supplier_switch_shortlists;
CREATE POLICY rls_tenant_isolation ON scm.supplier_switch_shortlists
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');

-- 应用角色授权：ENABLE/FORCE 只开策略，不授予表权限（topems_app 需显式 GRANT）
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.supplier_switch_shortlists TO topems_app;
