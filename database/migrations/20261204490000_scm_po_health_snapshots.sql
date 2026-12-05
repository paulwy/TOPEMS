-- T184 整改健康度趋势：每天留一条分数快照，才答得了「在变好还是变差」。
CREATE TABLE IF NOT EXISTS scm.po_health_snapshots (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    snapshot_date date NOT NULL,
    score integer NOT NULL,
    grade varchar(16) NOT NULL,
    actions_overdue integer NOT NULL DEFAULT 0,
    notices_pending integer NOT NULL DEFAULT 0,
    receipts_overdue integer NOT NULL DEFAULT 0,
    behind_owners integer NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT uq_scm_po_health_snapshots_day UNIQUE (tenant_id, snapshot_date)
);

CREATE INDEX IF NOT EXISTS idx_scm_po_health_snapshots_tenant
    ON scm.po_health_snapshots (tenant_id, snapshot_date DESC);

COMMENT ON TABLE scm.po_health_snapshots IS 'T184 整改健康度按天快照：分数 + 四个关键扣分项';
COMMENT ON COLUMN scm.po_health_snapshots.grade IS 'healthy / watch / alert';

GRANT SELECT, INSERT, UPDATE ON scm.po_health_snapshots TO topems_app;

ALTER TABLE scm.po_health_snapshots ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.po_health_snapshots FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS p_scm_po_health_snapshots_tenant ON scm.po_health_snapshots;
CREATE POLICY p_scm_po_health_snapshots_tenant ON scm.po_health_snapshots
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid);

-- 回滚：DROP TABLE IF EXISTS scm.po_health_snapshots;
