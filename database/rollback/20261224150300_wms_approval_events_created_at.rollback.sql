-- 回滚 20261224150300_wms_approval_events_created_at.sql
-- 只删本迁移新增的索引与列；删列会丢审批事件时间，属可接受的信息回退
-- （回滚后审批状态判定退回「事件计数」口径仍可工作）。

DROP INDEX IF EXISTS wms.idx_wms_approval_events_entity_time;

ALTER TABLE IF EXISTS wms.wms_approval_events
    DROP COLUMN IF EXISTS created_at;