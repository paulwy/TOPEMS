-- T189 整改提醒定向到人（scm.po_health_owner_pings）
--
-- 背景：T188 的通知台解决「打开能看全」，但通知还是躺着等自投罗网——
-- 主管知道谁超期，责任人自己不开弹窗就永远不知道。
--
-- 本表记一次「定向提醒」的留痕：提醒谁、带了几张单（po_nos 快照）、
-- 话术原文、发出去的时间，以及对方是否确认（acked_at/acked_name/acked_note）。
-- 同一责任人可以在不同时间被多次提醒，按 created_at 叠加。
--
-- 口径：只提醒名下有未闭环单的责任人；po_nos 是发送当时的快照，
--   后续新增的单不会自动并进旧记录，需要重新发一次。
--
-- 幂等：CREATE TABLE / INDEX IF NOT EXISTS，策略先 DROP 再建。
--
-- ROLLBACK：
--   DROP TABLE IF EXISTS scm.po_health_owner_pings;

CREATE TABLE IF NOT EXISTS scm.po_health_owner_pings (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id    uuid NOT NULL,
    owner_name   varchar(100) NOT NULL,
    po_count     integer NOT NULL DEFAULT 0,
    po_nos       text[] NOT NULL DEFAULT '{}',
    message      text NOT NULL,
    status       varchar(16) NOT NULL DEFAULT 'sent',
    acked_at     timestamptz,
    acked_by     uuid,
    acked_name   varchar(100),
    acked_note   text,
    created_by   uuid,
    created_at   timestamptz NOT NULL DEFAULT now()
);

COMMENT ON TABLE scm.po_health_owner_pings IS '整改提醒定向到人：按责任人发提醒并记确认（T189）';
COMMENT ON COLUMN scm.po_health_owner_pings.po_nos IS '发送当时该责任人名下未闭环的 PO 号快照';
COMMENT ON COLUMN scm.po_health_owner_pings.status IS 'sent=已发出待确认；acked=责任人已确认收到';

CREATE INDEX IF NOT EXISTS idx_scm_po_health_owner_pings_owner
    ON scm.po_health_owner_pings (tenant_id, owner_name, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_scm_po_health_owner_pings_status
    ON scm.po_health_owner_pings (tenant_id, status, created_at DESC);

GRANT SELECT, INSERT, UPDATE, DELETE ON scm.po_health_owner_pings TO topems_app;

DO $t189$
BEGIN
    ALTER TABLE scm.po_health_owner_pings ENABLE ROW LEVEL SECURITY;
    ALTER TABLE scm.po_health_owner_pings FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS rls_tenant_isolation ON scm.po_health_owner_pings;
    CREATE POLICY rls_tenant_isolation ON scm.po_health_owner_pings FOR ALL TO PUBLIC
        USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
        WITH CHECK (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
END
$t189$;
