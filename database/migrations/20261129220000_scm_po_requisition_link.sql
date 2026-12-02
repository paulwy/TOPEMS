-- T35: 采购申请 → 采购订单 真实落库
-- 此前 convert-to-order 只把申请状态改成 converted，不生成任何订单（假实现）。
-- 这里给 purchase_orders 加 requisition_id 做来源回链与幂等约束。

ALTER TABLE scm.purchase_orders
    ADD COLUMN IF NOT EXISTS requisition_id uuid;

COMMENT ON COLUMN scm.purchase_orders.requisition_id IS '来源采购申请（PR 转单写入，用于幂等与追溯）';

-- 一张采购申请最多落一张有效订单；软删后可重建
CREATE UNIQUE INDEX IF NOT EXISTS uq_purchase_orders_requisition
    ON scm.purchase_orders (tenant_id, requisition_id)
    WHERE requisition_id IS NOT NULL AND deleted_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_purchase_orders_requisition
    ON scm.purchase_orders (requisition_id);
