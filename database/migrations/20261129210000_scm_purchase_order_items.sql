-- T33：采购订单明细 + 询价定标生成订单
--
-- 背景：scm.purchase_orders 只有表头（供应商/金额/状态），没有任何明细行——
--       采购订单在系统里是一张空壳单，既不能核对买了什么，也无法从定标报价
--       直接下单，询价 → 报价 → 定标 → 订单的最后一公里只能人工重录。
--
-- 设计：
--   * 新建 scm.purchase_order_items：一行 = 订单一条物料，quantity/unit_price
--     保留 3/4 位小数（询价数量与报价单价原样落库，不再四舍五入丢精度）；
--   * purchase_orders 加 inquiry_id / quote_id 记录来源（询价单 + 中标报价单），
--     同一询价单只允许生成一张有效订单（部分唯一索引），避免重复下单；
--   * 软删除 + RLS，与 scm 其它表同口径。
--
-- 回滚：
--   DROP TABLE IF EXISTS scm.purchase_order_items;
--   ALTER TABLE scm.purchase_orders DROP COLUMN IF EXISTS inquiry_id, DROP COLUMN IF EXISTS quote_id;

CREATE TABLE IF NOT EXISTS scm.purchase_order_items (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid,
    order_id uuid NOT NULL REFERENCES scm.purchase_orders(id) ON DELETE CASCADE,
    line_no integer NOT NULL DEFAULT 1,
    item_name character varying(200) NOT NULL,
    specification character varying(200),
    unit character varying(20),
    quantity numeric(15,3) NOT NULL,
    unit_price numeric(15,4),
    total_price numeric(15,2),
    lead_time_days integer,
    inquiry_item_id uuid,
    remarks text,
    created_at timestamp with time zone NOT NULL DEFAULT now(),
    updated_at timestamp with time zone NOT NULL DEFAULT now(),
    deleted_at timestamp with time zone
);

CREATE INDEX IF NOT EXISTS idx_purchase_order_items_order
    ON scm.purchase_order_items (order_id)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_purchase_order_items_tenant
    ON scm.purchase_order_items (tenant_id);

ALTER TABLE scm.purchase_order_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.purchase_order_items FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON scm.purchase_order_items;
CREATE POLICY rls_tenant_isolation ON scm.purchase_order_items
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );

ALTER TABLE scm.purchase_orders
    ADD COLUMN IF NOT EXISTS inquiry_id uuid,
    ADD COLUMN IF NOT EXISTS quote_id uuid;

-- 一张询价单只落一张有效订单
CREATE UNIQUE INDEX IF NOT EXISTS uq_purchase_orders_inquiry
    ON scm.purchase_orders (tenant_id, inquiry_id)
    WHERE inquiry_id IS NOT NULL AND deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_purchase_orders_quote
    ON scm.purchase_orders (tenant_id, quote_id)
    WHERE quote_id IS NOT NULL;

COMMENT ON TABLE scm.purchase_order_items IS '采购订单明细行（T33 补齐，此前订单只有表头）';
COMMENT ON COLUMN scm.purchase_orders.inquiry_id IS '来源询价单（定标下单写入）';
COMMENT ON COLUMN scm.purchase_orders.quote_id IS '来源中标报价单（定标下单写入）';
