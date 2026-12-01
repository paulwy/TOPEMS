-- T86：采购订单履约台账 —— 订单量 / 已到货 / 已入库 / 尾量
--
-- 订单执行到后面，四个数经常对不上：订了 500，到货 300，入库 280，剩下 220 谁去追？
-- 系统里没有任何一页把这四个数摆在一起；订单"部分交货后怎么收尾"也没有出口
-- （T70 的终止只允许一张都没收的情况）。
ALTER TABLE scm.purchase_orders
    ADD COLUMN IF NOT EXISTS short_closed_quantity NUMERIC(15,3);

COMMENT ON COLUMN scm.purchase_orders.short_closed_quantity IS
    'T86 部分交货结案时放弃的未交量：结案后不再追这批货，台账显示「少交 N」';

CREATE INDEX IF NOT EXISTS idx_scm_purchase_orders_fulfillment
    ON scm.purchase_orders (tenant_id, status, order_date DESC)
    WHERE deleted_at IS NULL;
