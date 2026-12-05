-- T190 整改会议待办（scm.po_health_followups）
--
-- 背景：T185 的周报能一键生成纪要，但纪要是文本——发到群里就散了，
-- 谁答应哪天做什么没人跟。这里把「会上定的动作」落成可勾的待办：
--
-- 本表记一条会议待办：标题、责任人、可选的关联单号、承诺完成日、备注，
-- 状态 open/done；done 时回写完成时间与完成人。逾期由应用层按 due_date 判定。
--
-- 口径：
-- - 待办可以关联某张 PO（po_no 可空），关联后在整改跟踪里对得上；
-- - 只允许本人或主管勾完成（实现上沿用 scm:purchase-order:write）；
-- - 逾期不自动改状态，只在列表里标红，避免历史失真。
--
-- 幂等：CREATE TABLE / INDEX IF NOT EXISTS，策略先 DROP 再建。
--
-- ROLLBACK：
--   DROP TABLE IF EXISTS scm.po_health_followups;

CREATE TABLE IF NOT EXISTS scm.po_health_followups (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id   uuid NOT NULL,
    title       varchar(200) NOT NULL,
    owner_name  varchar(100) NOT NULL,
    po_no       varchar(64),
    due_date    date NOT NULL,
    note        text,
    status      varchar(16) NOT NULL DEFAULT 'open',
    done_at     timestamptz,
    done_by     uuid,
    done_name   varchar(100),
    done_note   text,
    created_by  uuid,
    created_at  timestamptz NOT NULL DEFAULT now()
);

COMMENT ON TABLE scm.po_health_followups IS '整改会议待办：会上定的动作落到人、期限与状态（T190）';
COMMENT ON COLUMN scm.po_health_followups.po_no IS '可选的关联 PO 号；为空表示部门级/流程级动作';
COMMENT ON COLUMN scm.po_health_followups.status IS 'open=待完成；done=已完成';

CREATE INDEX IF NOT EXISTS idx_scm_po_health_followups_status
    ON scm.po_health_followups (tenant_id, status, due_date);

CREATE INDEX IF NOT EXISTS idx_scm_po_health_followups_owner
    ON scm.po_health_followups (tenant_id, owner_name, created_at DESC);

GRANT SELECT, INSERT, UPDATE, DELETE ON scm.po_health_followups TO topems_app;

DO $t190$
BEGIN
    ALTER TABLE scm.po_health_followups ENABLE ROW LEVEL SECURITY;
    ALTER TABLE scm.po_health_followups FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS rls_tenant_isolation ON scm.po_health_followups;
    CREATE POLICY rls_tenant_isolation ON scm.po_health_followups FOR ALL TO PUBLIC
        USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
        WITH CHECK (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
END
$t190$;
