-- T171 体检整改跟踪（scm.po_health_actions）
--
-- 背景：T166 订单综合体检 / T170 清单导出只解决「发现问题」。
-- 检出 18 张单有问题以后，谁在跟、跟到哪一步、承诺哪天关，全在群聊和表格里，
-- 下次体检还是同一批单报同样的命中项。
--
-- 本表按「租户 + 单号」记一条处置记录：状态（open/notified/closed）、责任人、
-- 承诺关闭日期、备注。看板每次体检时把当前命中项与这张表合并，
-- 给出处置状态与逾期未闭环的单子。
--
-- 口径：以 po_no 为键（不依赖 order_id，删单重建后单号仍是原来的单号）。
--   同一租户同一单号只保留一条未删除记录；重新打开用 UPSERT。
--
-- 幂等：CREATE TABLE / INDEX IF NOT EXISTS，策略先 DROP 再建。
--
-- ROLLBACK：
--   DROP TABLE IF EXISTS scm.po_health_actions;

CREATE TABLE IF NOT EXISTS scm.po_health_actions (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id       uuid NOT NULL,
    po_no           varchar(64)  NOT NULL,
    order_id        uuid,
    supplier_name   varchar(200),
    risk_score      integer      NOT NULL DEFAULT 0,
    flags           text,
    status          varchar(16)  NOT NULL DEFAULT 'open',
    owner_name      varchar(100),
    due_date        date,
    note            text,
    created_by      uuid,
    updated_by      uuid,
    created_at      timestamptz  NOT NULL DEFAULT now(),
    updated_at      timestamptz  NOT NULL DEFAULT now(),
    deleted_at      timestamptz
);

COMMENT ON TABLE scm.po_health_actions IS '订单体检整改跟踪：按单号记处置状态/责任人/承诺日期（T171）';
COMMENT ON COLUMN scm.po_health_actions.status IS 'open=待处置；notified=已通知供应商；closed=已闭环';
COMMENT ON COLUMN scm.po_health_actions.flags IS '登记时的命中项快照（| 分隔），用于对比问题是否复发';

CREATE UNIQUE INDEX IF NOT EXISTS uq_scm_po_health_actions_po
    ON scm.po_health_actions (tenant_id, po_no)
    WHERE deleted_at IS NULL;

-- 服务连接用 topems_app（DATABASE_URL），与既有 scm 业务表同口径授权。
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.po_health_actions TO topems_app;

CREATE INDEX IF NOT EXISTS idx_scm_po_health_actions_status
    ON scm.po_health_actions (tenant_id, status)
    WHERE deleted_at IS NULL;

-- 与 20261112104000_w7_b2_scm_rls_fail_closed.sql 同形状：fail-closed + 系统通道放行。
DO $t171$
BEGIN
    ALTER TABLE scm.po_health_actions ENABLE ROW LEVEL SECURITY;
    ALTER TABLE scm.po_health_actions FORCE ROW LEVEL SECURITY;
    DROP POLICY IF EXISTS rls_tenant_isolation ON scm.po_health_actions;
    CREATE POLICY rls_tenant_isolation ON scm.po_health_actions FOR ALL TO PUBLIC
        USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
        WITH CHECK (COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
               OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
END
$t171$;
