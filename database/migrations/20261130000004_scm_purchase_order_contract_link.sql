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
-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 软删指向死路由 /scm/contracts 的重复菜单，保留行可回溯，生产实测 0 行
-- destructive-owner: scm
-- destructive-ticket: PROD-BACKLOG-20261130
-- destructive-expires: 2027-05-20
-- destructive-max-rows: 0
-- destructive-backup: 生产每日 pg_dump（backups/，2026-11-30 一份含 public schema）
UPDATE public.core_menus
SET deleted_at = now(), updated_at = now()
WHERE path = '/scm/contracts'
  AND deleted_at IS NULL;
