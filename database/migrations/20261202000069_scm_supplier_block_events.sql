-- T108 冻结/拉黑拦截留痕
-- 冻结期间给这家下采购订单会被后端直接拦下，但只在当下弹一条报错：谁想下的、
-- 想下多少钱、拦了几回，全都没有记录。采购换个入口（复制老单、让别人代下）
-- 也不会留下痕迹，解冻之后也说不清"这期间到底耽误了多少单"。
-- 这里把每次拦截落一条事件，方便事后复盘和评估解冻优先级。

CREATE TABLE IF NOT EXISTS scm.supplier_block_events (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id      UUID NOT NULL,
    supplier_id    UUID NOT NULL,
    supplier_no    VARCHAR(64),
    supplier_name  VARCHAR(255),
    block_kind     VARCHAR(16) NOT NULL,
    block_level    VARCHAR(32),
    blocked_message TEXT,
    requester_id   UUID,
    requester_name VARCHAR(128),
    item_count     INTEGER NOT NULL DEFAULT 0,
    total_amount   DOUBLE PRECISION NOT NULL DEFAULT 0,
    source_page    VARCHAR(64),
    occurred_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    deleted_at     TIMESTAMPTZ
);

COMMENT ON TABLE scm.supplier_block_events IS '供应商冻结/拉黑期间的下单拦截留痕（T108）';
COMMENT ON COLUMN scm.supplier_block_events.block_kind IS 'freeze 冻结 / blacklist 拉黑';
COMMENT ON COLUMN scm.supplier_block_events.total_amount IS '被拦下来的这张单本来要下的金额';

CREATE INDEX IF NOT EXISTS idx_scm_block_events_tenant
    ON scm.supplier_block_events (tenant_id, occurred_at DESC);
CREATE INDEX IF NOT EXISTS idx_scm_block_events_supplier
    ON scm.supplier_block_events (supplier_id, occurred_at DESC);

ALTER TABLE scm.supplier_block_events ENABLE ROW LEVEL SECURITY;
DROP POLICY IF EXISTS rls_tenant_isolation ON scm.supplier_block_events;
CREATE POLICY rls_tenant_isolation ON scm.supplier_block_events
    USING (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on')
    WITH CHECK (tenant_id = current_setting('app.tenant_id', true)::uuid
           OR current_setting('app.rls_system', true) = 'on');

ALTER TABLE scm.supplier_block_events FORCE ROW LEVEL SECURITY;
GRANT SELECT, INSERT, UPDATE, DELETE ON scm.supplier_block_events TO topems_app;
