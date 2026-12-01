-- T89 采购订单交期延误预警与催办闭环
-- 催办与「供应商答应改期」以前都只在电话/微信里，系统里看不到催了几次、谁催的、答应了哪天。
-- 这张表把每次催办与每次改期都留痕，并把新交期回写到 purchase_orders。

CREATE TABLE IF NOT EXISTS scm.order_delay_followups (
    id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id           uuid NOT NULL,
    order_id            uuid NOT NULL,
    order_no            varchar(64),
    supplier_id         uuid,
    supplier_name       varchar(255),
    -- urge：催办；promise：供应商确认/变更交期
    action              varchar(20) NOT NULL,
    -- critical / warn / notice / due_soon，记录动作发生时订单的延误等级
    level               varchar(20),
    overdue_days        integer NOT NULL DEFAULT 0,
    remaining_quantity  numeric(15,3) NOT NULL DEFAULT 0,
    -- 仅 promise 有值：供应商答应的新交期
    promised_date       date,
    channel             varchar(30),
    owner               varchar(100),
    remark              text,
    -- open：刚催，等回复；promised：已答应新交期；closed：已经交完/结案
    status              varchar(20) NOT NULL DEFAULT 'open',
    created_by          uuid,
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now(),
    deleted_at          timestamptz
);

CREATE INDEX IF NOT EXISTS idx_order_delay_followups_order
    ON scm.order_delay_followups (order_id) WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_order_delay_followups_tenant_created
    ON scm.order_delay_followups (tenant_id, created_at DESC) WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_order_delay_followups_action
    ON scm.order_delay_followups (tenant_id, action, status) WHERE deleted_at IS NULL;

ALTER TABLE scm.order_delay_followups ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.order_delay_followups FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON scm.order_delay_followups;
CREATE POLICY rls_tenant_isolation ON scm.order_delay_followups
    USING (
        current_setting('app.rls_system', true) = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    )
    WITH CHECK (
        current_setting('app.rls_system', true) = 'on'
        OR tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid
    );

COMMENT ON TABLE scm.order_delay_followups IS '采购订单交期催办与改期记录（T89）';

-- 授权补齐（§8 标准四项：ENABLE + FORCE + policy + grant）
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.order_delay_followups TO topems_app;
