-- T84：采购申请「能不能转单」体检与补价
--
-- MRP 建议转出来的申请常常「有明细、无单价、无供应商」，金额 0 也能一路转成
-- 0 元采购订单。补价需要留下凭证：这行价是从哪来的（供应商报价 / 任意报价 /
-- 最近成交价），以及这一单什么时候被补过，日后追账、审计都要看。
ALTER TABLE scm.purchase_requisition_items
    ADD COLUMN IF NOT EXISTS price_source VARCHAR(32);

COMMENT ON COLUMN scm.purchase_requisition_items.price_source IS
    'T84 补价来源：supplier_product / any_quote / last_purchase';

ALTER TABLE scm.purchase_requisitions
    ADD COLUMN IF NOT EXISTS pricing_backfilled_at TIMESTAMPTZ;

COMMENT ON COLUMN scm.purchase_requisitions.pricing_backfilled_at IS
    'T84 最近一次补价时间：null 表示从未补过价';

-- 体检按「未转单的申请」扫，按状态 + 租户走索引
CREATE INDEX IF NOT EXISTS idx_scm_purchase_requisitions_open_status
    ON scm.purchase_requisitions (tenant_id, status, created_at DESC)
    WHERE deleted_at IS NULL;
