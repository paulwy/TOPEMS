-- T188 整改通知订阅：每人一套订阅类型 + 上次标记已读时间。
CREATE TABLE IF NOT EXISTS scm.po_health_alert_prefs (
    tenant_id uuid NOT NULL,
    user_id uuid NOT NULL,
    kinds text[] NOT NULL DEFAULT '{}',
    last_ack_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, user_id)
);

COMMENT ON TABLE scm.po_health_alert_prefs IS 'T188 整改通知订阅：kinds 为订阅类型，last_ack_at 用于算未读';
COMMENT ON COLUMN scm.po_health_alert_prefs.kinds IS 'overdue_action / pending_escalation / overdue_receipt / pending_due_request';

GRANT SELECT, INSERT, UPDATE ON scm.po_health_alert_prefs TO topems_app;

ALTER TABLE scm.po_health_alert_prefs ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.po_health_alert_prefs FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS p_scm_po_health_alert_prefs_tenant ON scm.po_health_alert_prefs;
CREATE POLICY p_scm_po_health_alert_prefs_tenant ON scm.po_health_alert_prefs
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid);

-- 回滚：DROP TABLE IF EXISTS scm.po_health_alert_prefs;
