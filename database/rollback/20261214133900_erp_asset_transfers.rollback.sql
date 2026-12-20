-- ============================================================================
-- 回滚：20261214133900 erp.asset_transfers（固定资产调拨台账）
-- ============================================================================
-- 仅删除调拨台账表及其索引/RLS 策略（DROP TABLE 级联）。
-- 注意：正向迁移在同一事务内 UPDATE 了 erp.assets 的
--   department / department_id / location / responsible_id，
-- 这些“资产当前归属”的变更不会随 DROP TABLE 自动还原。
-- 如需还原，应依据台账 from_department_id/from_department_name/from_location/
-- responsible_id 逐笔回写 erp.assets（调拨一经提交即生效，回滚仅用于
-- 迁移本身失败或需要整体下线该功能的场景）。
-- ============================================================================

SET lock_timeout = '5s';
SET statement_timeout = '120s';

DROP TABLE IF EXISTS erp.asset_transfers;
