-- T172 体检整改催办（scm.po_health_reminders）
--
-- 背景：T171 把问题单挂上了责任人和承诺日期，但没人会天天守着那个窗口。
-- 承诺日期悄悄过期、临期的也没人提醒，闭环率不会自己往上走。
--
-- 本表记一次「催办」的留痕：哪一批（batch_no）、催的哪张单、当时是什么级别
-- （overdue=已逾期 / due_soon=临期 / unplanned=高危但没约定日期）、
-- 催给谁、话术原文。同一张单可以被多次催办，按 created_at 叠加次数。
--
-- 口径：催办必须落到具体责任人，没指派责任人的单不进本表（前端会提示先指派）；
--   登记催办时若处置状态还是 open，顺带推到 notified——催过就是通知过了。
--
-- 幂等：CREATE TABLE / INDEX IF NOT EXISTS，策略先 DROP 再建。
--
-- ROLLBACK：
--   DROP TABLE IF EXISTS scm.po_health_reminders;

CREATE TABLE IF NOT EXISTS scm.po_health_reminders (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       uuid NOT NULL,
    po_no           varchar(64)  NOT NULL,
    batch_no        uuid         NOT NULL,
    level           varchar(16)  NOT NULL,
    owner_name      varchar(100),
    due_date        date,
    risk_score      integer      NOT NULL DEFAULT 0,
    flags           text,
    message         text         NOT NULL,
    note            text,
    created_by      uuid,
    created_at      timestamptz  NOT NULL DEFAULT now()
);

COMMENT ON TABLE scm.po_health_reminders IS '订单体检整改催办留痕：按批次+单号记级别、责任人、话术（T172）';
COMMENT ON COLUMN scm.po_health_reminders.level IS 'overdue=已逾期；due_soon=临期；unplanned=高危未约定关闭日期';
COMMENT ON COLUMN scm.po_health_reminders.flags IS '催办时的命中项快照（| 分隔）';

CREATE INDEX IF NOT EXISTS idx_scm_po_health_reminders_po
    ON scm.po_health_reminders (tenant_id, po_no, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_scm_po_health_reminders_batch
    ON scm.po_health_reminders (tenant_id, batch_no);

-- 服务连接用 topems_app（DATABASE_URL），与既有 scm 业务表同口径授权。
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.po_health_reminders TO topems_app;

-- 与 20261112104000_w7_b2_scm_rls_fail_closed.sql 同形状：fail-closed + 系统通道放行。
DO $t172$
BEGIN
    ALTER TABLE scm.po_health_reminders ENABLE ROW LEVEL SECURITY;
    ALTER TABLE scm.po_health_reminders FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS rls_tenant_isolation ON scm.po_health_reminders;
    CREATE POLICY rls_tenant_isolation ON scm.po_health_reminders FOR ALL TO PUBLIC
        USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
        WITH CHECK (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
END
$t172$;
