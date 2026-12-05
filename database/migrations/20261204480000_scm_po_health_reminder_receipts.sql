-- T182 催办回执：记录每批催办有没有被接收人确认收到。
-- 催办本身只留了「发了什么」，没人认的时候没人知道——这张表补回执。
CREATE TABLE IF NOT EXISTS scm.po_health_reminder_receipts (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid NOT NULL,
    batch_no uuid NOT NULL,
    level varchar(16) NOT NULL,
    po_count integer NOT NULL DEFAULT 0,
    owner_text text,
    sent_at timestamptz NOT NULL,
    acked_at timestamptz,
    acked_by uuid,
    acked_name varchar(100),
    note text,
    created_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT uq_scm_po_health_reminder_receipts_batch UNIQUE (tenant_id, batch_no)
);

CREATE INDEX IF NOT EXISTS idx_scm_po_health_reminder_receipts_tenant
    ON scm.po_health_reminder_receipts (tenant_id, acked_at);

COMMENT ON TABLE scm.po_health_reminder_receipts IS 'T182 催办回执：每批催办一条，记录接收人是否确认收到';
COMMENT ON COLUMN scm.po_health_reminder_receipts.owner_text IS '发起时的接收人快照（逗号/斜杠分隔）';

GRANT SELECT, INSERT, UPDATE ON scm.po_health_reminder_receipts TO topems_app;

ALTER TABLE scm.po_health_reminder_receipts ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.po_health_reminder_receipts FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS p_scm_po_health_reminder_receipts_tenant ON scm.po_health_reminder_receipts;
CREATE POLICY p_scm_po_health_reminder_receipts_tenant ON scm.po_health_reminder_receipts
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid);

-- 回滚：DROP TABLE IF EXISTS scm.po_health_reminder_receipts;
