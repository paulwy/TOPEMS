-- T36：采购申请明细行
--
-- 背景：purchase_requisitions 只有表头（标题/金额/供应商），没有任何明细行。
--       申请写不出“买什么、买多少”，转出的采购订单也只能带一个表头金额，
--       采购员必须到订单页人工补行。scm.sales_order_items 式的死代码
--       （models::PurchaseRequisitionItem）从未落表。
--
-- 设计：
--   * 新建 scm.purchase_requisition_items：一行 = 申请的一条物料需求，
--     quantity 保留 3 位小数、unit_price 4 位，与订单明细同精度；
--   * 申请单金额由明细 SUM(total_price) 自动重算（无明细时保留原表头金额）；
--   * 转采购订单时把明细整套复制成订单明细，真正打通 PR → PO 带行；
--   * 软删除 + RLS，与 scm 其它表同口径。
--
-- 回滚：
--   DROP TABLE IF EXISTS scm.purchase_requisition_items;

CREATE TABLE IF NOT EXISTS scm.purchase_requisition_items (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    tenant_id uuid,
    requisition_id uuid NOT NULL REFERENCES scm.purchase_requisitions(id) ON DELETE CASCADE,
    line_no integer NOT NULL DEFAULT 1,
    product_code character varying(100),
    item_name character varying(200) NOT NULL,
    specification character varying(200),
    unit character varying(20),
    quantity numeric(15,3) NOT NULL,
    unit_price numeric(15,4),
    total_price numeric(15,2),
    remarks text,
    created_at timestamp with time zone NOT NULL DEFAULT now(),
    updated_at timestamp with time zone NOT NULL DEFAULT now(),
    deleted_at timestamp with time zone
);

CREATE INDEX IF NOT EXISTS idx_purchase_requisition_items_req
    ON scm.purchase_requisition_items (requisition_id)
    WHERE deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_purchase_requisition_items_tenant
    ON scm.purchase_requisition_items (tenant_id);

ALTER TABLE scm.purchase_requisition_items ENABLE ROW LEVEL SECURITY;
ALTER TABLE scm.purchase_requisition_items FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS rls_tenant_isolation ON scm.purchase_requisition_items;
CREATE POLICY rls_tenant_isolation ON scm.purchase_requisition_items
    USING (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    )
    WITH CHECK (
        COALESCE(current_setting('app.rls_system', true), 'off') = 'on'
        OR tenant_id = (NULLIF(current_setting('app.tenant_id', true), ''))::uuid
    );

COMMENT ON TABLE scm.purchase_requisition_items IS '采购申请明细行（T36 补齐，此前申请只有表头）';
