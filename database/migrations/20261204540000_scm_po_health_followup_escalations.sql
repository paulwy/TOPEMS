-- T196 会议待办逾期升级台账
--
-- 目的：待办逾期只会标红，没人兜底。把逾期 ≥2 天的待办升级给采购主管并留痕，
-- 主管确认后回写 acked，形成「逾期→升级→确认」闭环。
--
-- 幂等：CREATE TABLE / INDEX IF NOT EXISTS，策略先 DROP 再建。
--
-- ROLLBACK：
--   DROP TABLE IF EXISTS scm.po_health_followup_escalations;

CREATE TABLE IF NOT EXISTS scm.po_health_followup_escalations (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       uuid NOT NULL,
    followup_id     uuid NOT NULL,
    title           varchar(200) NOT NULL,
    owner_name      varchar(100),
    due_date        date,
    days_past       integer,
    tier            varchar(16)  NOT NULL DEFAULT 'yellow',
    escalate_to     varchar(128) NOT NULL,
    note            text,
    status          varchar(16)  NOT NULL DEFAULT 'sent',
    acked_at        timestamptz,
    acked_by        uuid,
    acked_name      varchar(128),
    acked_note      text,
    created_by      uuid,
    operator_name   varchar(128),
    created_at      timestamptz  NOT NULL DEFAULT now()
);

COMMENT ON TABLE scm.po_health_followup_escalations IS '会议待办逾期升级台账（T196）';
COMMENT ON COLUMN scm.po_health_followup_escalations.tier IS 'yellow=黄色预警；red=红色预警';
COMMENT ON COLUMN scm.po_health_followup_escalations.status IS 'sent=已升级待确认；acked=主管已确认';

CREATE INDEX IF NOT EXISTS idx_scm_po_health_followup_escalations_followup
    ON scm.po_health_followup_escalations (tenant_id, followup_id);

CREATE INDEX IF NOT EXISTS idx_scm_po_health_followup_escalations_status
    ON scm.po_health_followup_escalations (tenant_id, status);

GRANT SELECT, INSERT, UPDATE ON scm.po_health_followup_escalations TO topems_app;

ALTER TABLE scm.po_health_followup_escalations ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.po_health_followup_escalations FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS scm_po_health_followup_escalations_tenant_isolation
    ON scm.po_health_followup_escalations;

CREATE POLICY scm_po_health_followup_escalations_tenant_isolation
    ON scm.po_health_followup_escalations
    FOR ALL
    TO topems_app
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid);
