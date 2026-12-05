-- T198 供应商协同回执台账
--
-- 目的：催办、提醒发出去就断了——供应商到底看没看、什么时候回，台账里看不出来。
-- 这里给每次对外发起留一条回执：发起→响应/超时未响应，形成可考核的响应率与首次响应时长。
--
-- 幂等：CREATE TABLE / INDEX IF NOT EXISTS，策略先 DROP 再建。
--
-- ROLLBACK：
--   DROP TABLE IF EXISTS scm.po_health_supplier_receipts;

CREATE TABLE IF NOT EXISTS scm.po_health_supplier_receipts (
    id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id         uuid NOT NULL,
    po_no             varchar(64) NOT NULL,
    supplier_name     varchar(200),
    channel           varchar(16)  NOT NULL DEFAULT 'followup',
    request_title     varchar(200) NOT NULL,
    sent_day          date NOT NULL,
    sent_at           timestamptz NOT NULL DEFAULT now(),
    status            varchar(16)  NOT NULL DEFAULT 'pending',
    responded_at      timestamptz,
    response_note     text,
    responded_by      varchar(128),
    created_by        uuid,
    operator_name     varchar(128),
    created_at        timestamptz NOT NULL DEFAULT now(),
    updated_at        timestamptz NOT NULL DEFAULT now()
);

COMMENT ON TABLE scm.po_health_supplier_receipts IS '供应商协同回执台账（T198）';
COMMENT ON COLUMN scm.po_health_supplier_receipts.channel IS 'followup=催办；reminder=提醒；escalation=升级通知';
COMMENT ON COLUMN scm.po_health_supplier_receipts.status IS 'pending=待响应；responded=已响应';

CREATE INDEX IF NOT EXISTS idx_scm_po_health_supplier_receipts_po
    ON scm.po_health_supplier_receipts (tenant_id, po_no);

CREATE INDEX IF NOT EXISTS idx_scm_po_health_supplier_receipts_status
    ON scm.po_health_supplier_receipts (tenant_id, status);

GRANT SELECT, INSERT, UPDATE ON scm.po_health_supplier_receipts TO topems_app;

ALTER TABLE scm.po_health_supplier_receipts ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.po_health_supplier_receipts FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS scm_po_health_supplier_receipts_tenant_isolation
    ON scm.po_health_supplier_receipts;

CREATE POLICY scm_po_health_supplier_receipts_tenant_isolation
    ON scm.po_health_supplier_receipts
    FOR ALL
    TO topems_app
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid)
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid);
