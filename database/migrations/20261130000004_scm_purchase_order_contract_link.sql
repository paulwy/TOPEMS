-- T50：采购订单关联采购合同 + 清理重复死菜单
--
-- 1) 订单与合同此前毫无关联：合同签完只能人工记，订单看不出是哪份合同的履约单。
--    加 contract_id 外键（合同软删时置空，不连坐删订单）。
ALTER TABLE scm.purchase_orders
    ADD COLUMN IF NOT EXISTS contract_id uuid REFERENCES scm.purchase_contracts (id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_scm_purchase_orders_contract
    ON scm.purchase_orders (contract_id)
    WHERE contract_id IS NOT NULL AND deleted_at IS NULL;

-- 2) 菜单里「合同管理 /scm/contracts」与「采购合同 /scm/purchase-contract」重复，
--    前端 SCM_PATHS 只有后者有路由，前者点了必然白屏。软删保留可回溯。
UPDATE public.core_menus
SET deleted_at = now(), updated_at = now()
WHERE path = '/scm/contracts'
  AND deleted_at IS NULL;
