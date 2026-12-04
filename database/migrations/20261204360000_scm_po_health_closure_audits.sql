-- T173 闭环复核（scm.po_health_closure_audits）
--
-- 背景：T171 的「已闭环」只是一个状态标记，点一下就闭环了，没人复核整改到底做没做。
-- 「未挂合同」的单标了闭环，合同可能压根没补；闭环率于是变成自说自话。
--
-- 本表记每次复核的结论：拿当前体检结果反查已闭环的单——
--   当前已无此单            → pass（问题已消除）
--   同类命中项仍在（有交集） → suspect（疑似未整改，打回重新处置）
--   命中项变了但不再重叠     → changed（情况变化，需人工看一眼）
--
-- 幂等：CREATE TABLE / INDEX IF NOT EXISTS，策略先 DROP 再建。
--
-- ROLLBACK：
--   DROP TABLE IF EXISTS scm.po_health_closure_audits;

CREATE TABLE IF NOT EXISTS scm.po_health_closure_audits (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       uuid NOT NULL,
    po_no           varchar(64)  NOT NULL,
    verdict         varchar(16)  NOT NULL,
    flags_before    text,
    flags_now       text,
    note            text,
    created_by      uuid,
    created_at      timestamptz  NOT NULL DEFAULT now()
);

COMMENT ON TABLE scm.po_health_closure_audits IS '订单体检闭环复核留痕：每次复核的结论与前后命中项（T173）';
COMMENT ON COLUMN scm.po_health_closure_audits.verdict IS 'pass=问题已消除；suspect=同类问题仍在（打回）；changed=命中项变化';

CREATE INDEX IF NOT EXISTS idx_scm_po_health_closure_audits_po
    ON scm.po_health_closure_audits (tenant_id, po_no, created_at DESC);

-- 服务连接用 topems_app（DATABASE_URL），与既有 scm 业务表同口径授权。
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.po_health_closure_audits TO topems_app;

-- 与 20261112104000_w7_b2_scm_rls_fail_closed.sql 同形状：fail-closed + 系统通道放行。
DO $t173$
BEGIN
    ALTER TABLE scm.po_health_closure_audits ENABLE ROW LEVEL SECURITY;
    ALTER TABLE scm.po_health_closure_audits FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS rls_tenant_isolation ON scm.po_health_closure_audits;
    CREATE POLICY rls_tenant_isolation ON scm.po_health_closure_audits FOR ALL TO PUBLIC
        USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
        WITH CHECK (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
END
$t173$;
