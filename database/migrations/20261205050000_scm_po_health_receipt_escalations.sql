-- T200 供应商回执超时升级台账
--
-- 目的：回执超时未回只是界面上标红，没人真正去催。
-- 把超过 3 天未回的发起升级给采购主管并留痕，主管确认后回写 acked，
-- 形成「发起→超时→升级→确认」的完整闭环。
--
-- 幂等：CREATE TABLE / INDEX IF NOT EXISTS，策略先 DROP 再建。
--
-- ROLLBACK：
--   DROP TABLE IF EXISTS scm.po_health_receipt_escalations;

CREATE TABLE IF NOT EXISTS scm.po_health_receipt_escalations (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       uuid NOT NULL,
    receipt_id      uuid NOT NULL,
    po_no           varchar(64) NOT NULL,
    supplier_name   varchar(200),
    request_title   varchar(200) NOT NULL,
    sent_day        date,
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

COMMENT ON TABLE scm.po_health_receipt_escalations IS '供应商回执超时升级台账（T200）';
COMMENT ON COLUMN scm.po_health_receipt_escalations.tier IS 'yellow=黄色预警；red=红色预警';
COMMENT ON COLUMN scm.po_health_receipt_escalations.status IS 'sent=已升级待确认；acked=主管已确认';

CREATE INDEX IF NOT EXISTS idx_scm_po_health_receipt_escalations_receipt
    ON scm.po_health_receipt_escalations (tenant_id, receipt_id);

CREATE INDEX IF NOT EXISTS idx_scm_po_health_receipt_escalations_status
    ON scm.po_health_receipt_escalations (tenant_id, status);

GRANT SELECT, INSERT, UPDATE ON scm.po_health_receipt_escalations TO topems_app;

ALTER TABLE scm.po_health_receipt_escalations ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.po_health_receipt_escalations FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS scm_po_health_receipt_escalations_tenant_isolation
    ON scm.po_health_receipt_escalations;

CREATE POLICY scm_po_health_receipt_escalations_tenant_isolation
    ON scm.po_health_receipt_escalations
    FOR ALL
    TO topems_app
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid);
