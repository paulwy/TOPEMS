-- T82：按供应商配额拆分采购订单。
-- allocation_group 把同一次拆分生成的多张订单串起来，便于回查"应下多少 / 实下多少"；
-- allocation_material_code 记录被拆分的物料编码（采购明细只有物料名称，编码放在订单头）。
ALTER TABLE scm.purchase_orders
    ADD COLUMN IF NOT EXISTS allocation_group uuid,
    ADD COLUMN IF NOT EXISTS allocation_material_code text;

COMMENT ON COLUMN scm.purchase_orders.allocation_group IS '配额分单批次：同一次按配额拆分生成的多张订单共享同一 UUID';
COMMENT ON COLUMN scm.purchase_orders.allocation_material_code IS '配额分单来源物料编码';

CREATE INDEX IF NOT EXISTS idx_scm_purchase_orders_allocation_group
    ON scm.purchase_orders (tenant_id, allocation_group)
    WHERE allocation_group IS NOT NULL;
