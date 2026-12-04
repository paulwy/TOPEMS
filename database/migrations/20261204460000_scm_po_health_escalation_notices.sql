-- T177 整改升级台账（scm.po_health_escalation_notices）
--
-- 背景：T176 已经把逾期分成红/黄/蓝档，但「红色预警要升级给主管」还只是弹窗里的
-- 一行建议文案——谁在什么时候把哪张单升级给了谁，事后一句都查不到。
--
-- 本表把每次升级留痕：单号、当时的档位与逾期天数、接收人、渠道、备注，
-- 以及主管确认（acked_at / acked_by / acked_note）。
-- 同一张单在 24 小时内若已有未确认的升级记录，不再重复发起，避免刷屏。
--
-- 幂等：CREATE TABLE / INDEX IF NOT EXISTS，策略先 DROP 再建。
--
-- ROLLBACK：
--   DROP TABLE IF EXISTS scm.po_health_escalation_notices;

CREATE TABLE IF NOT EXISTS scm.po_health_escalation_notices (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       uuid NOT NULL,
    po_no           varchar(64)  NOT NULL,
    tier            varchar(16)  NOT NULL,
    days_past       integer,
    owner_name      varchar(128),
    escalate_to     varchar(128) NOT NULL,
    channel         varchar(16)  NOT NULL DEFAULT 'in_app',
    note            text,
    status          varchar(16)  NOT NULL DEFAULT 'sent',
    acked_at        timestamptz,
    acked_by        uuid,
    acked_note      text,
    created_by      uuid,
    operator_name   varchar(128),
    created_at      timestamptz  NOT NULL DEFAULT now()
);

COMMENT ON TABLE scm.po_health_escalation_notices IS '订单整改升级台账：每次把逾期单升级给主管的留痕与确认（T177）';
COMMENT ON COLUMN scm.po_health_escalation_notices.tier IS 'red=红色预警；yellow=黄色预警；blue=临期盯办';
COMMENT ON COLUMN scm.po_health_escalation_notices.channel IS 'in_app=站内；email=邮件；meeting=例会';
COMMENT ON COLUMN scm.po_health_escalation_notices.status IS 'sent=已升级待确认；acked=主管已确认';

CREATE INDEX IF NOT EXISTS idx_scm_po_health_escalation_notices_po
    ON scm.po_health_escalation_notices (tenant_id, po_no, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_scm_po_health_escalation_notices_status
    ON scm.po_health_escalation_notices (tenant_id, status, created_at DESC);

-- 服务连接用 topems_app（DATABASE_URL），与既有 scm 业务表同口径授权。
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.po_health_escalation_notices TO topems_app;

-- 与 20261112104000_w7_b2_scm_rls_fail_closed.sql 同形状：fail-closed + 系统通道放行。
DO $t177$
BEGIN
    ALTER TABLE scm.po_health_escalation_notices ENABLE ROW LEVEL SECURITY;
    ALTER TABLE scm.po_health_escalation_notices FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS rls_tenant_isolation ON scm.po_health_escalation_notices;
    CREATE POLICY rls_tenant_isolation ON scm.po_health_escalation_notices FOR ALL TO PUBLIC
        USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
        WITH CHECK (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
END
$t177$;
