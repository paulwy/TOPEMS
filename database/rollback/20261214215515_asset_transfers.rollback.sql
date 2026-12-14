-- 回滚：资产调拨单升级（20261214215515）
-- 只撤销本迁移新增的列/索引/约束，**不 DROP 表**——表与历史台账由
-- 20261214133900 建立，属于既有数据。
-- 注意：审批通过时已回写的 erp.assets 部门/位置/责任人不在回滚范围内，
--   那属于业务既有状态；需要更正请补一张反向调拨单。
SET lock_timeout = '5s';
SET statement_timeout = '120s';

DROP INDEX IF EXISTS erp.uq_asset_transfers_no;
DROP INDEX IF EXISTS erp.idx_asset_transfers_tenant_status;
DROP INDEX IF EXISTS erp.idx_asset_transfers_pending;

ALTER TABLE erp.asset_transfers
    DROP CONSTRAINT IF EXISTS ck_asset_transfers_status,
    DROP CONSTRAINT IF EXISTS ck_asset_transfers_changed,
    DROP CONSTRAINT IF EXISTS ck_asset_transfers_reject_reason,
    DROP CONSTRAINT IF EXISTS ck_asset_transfers_reason;

ALTER TABLE erp.asset_transfers
    DROP COLUMN IF EXISTS transfer_no,
    DROP COLUMN IF EXISTS status,
    DROP COLUMN IF EXISTS from_responsible_id,
    DROP COLUMN IF EXISTS to_responsible_id,
    DROP COLUMN IF EXISTS approver_id,
    DROP COLUMN IF EXISTS approved_at,
    DROP COLUMN IF EXISTS reject_reason;
