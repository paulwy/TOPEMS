-- ============================================================================
-- 20261224150300 — wms.wms_approval_events 补 created_at（审批事件时间与顺序）
-- ============================================================================
-- 背景（TOPEMS-仓储模块代码缺陷清单-20261224.md 7.6）：
--   该表由 20260725000000_business_base_tables.sql:3465 只建了 id 一列，
--   20261029173000_schema_defense_columns_misc.sql:190-197 补了 action/comment/
--   entity_id/entity_type/operator/status_from/status_to/tenant_id 8 个业务列，
--   但**没有时间列**（created_at 只加在 public.wms_approval_events 上，是另一张表）。
--   后果：审批事件既不能按时间排序，也无法回答「审批中」是什么时候提交的——
--   outbound_order.rs 的审批状态判定只能退化成「事件计数」，审批记录也没法
--   按时间展示。
--
-- 本迁移只补一列 + 一个实体维度索引，不重建表、不动历史数据：
--   1. ADD COLUMN IF NOT EXISTS created_at TIMESTAMPTZ（无默认值）——
--      历史行保持 NULL，不把迁移时刻伪造成事件时刻；
--   2. 再单独 SET DEFAULT NOW()，只对后续 INSERT 生效；
--   3. 建 idx_wms_approval_events_entity_time (tenant_id, entity_type,
--      entity_id, created_at DESC)，供「取某单据最近一条审批事件」使用。
--
-- 幂等：ADD COLUMN / SET DEFAULT / CREATE INDEX 全部 IF NOT EXISTS 语义可重放。
-- 回滚：database/rollback/20261224150300_wms_approval_events_created_at.rollback.sql
--   只删本迁移新增的索引与列（删列会丢事件时间，属可接受的信息回退）。
-- ============================================================================

SET lock_timeout = '5s';
SET statement_timeout = '60s';

-- 1) 补列（历史行为 NULL，不伪造时间） --------------------------------------
ALTER TABLE IF EXISTS wms.wms_approval_events
    ADD COLUMN IF NOT EXISTS created_at TIMESTAMPTZ;

-- 2) 默认值只对后续插入生效 ---------------------------------------------------
ALTER TABLE IF EXISTS wms.wms_approval_events
    ALTER COLUMN created_at SET DEFAULT NOW();

COMMENT ON COLUMN wms.wms_approval_events.created_at IS
    '审批事件发生时间；本迁移之前的历史行为 NULL（当时无该列，无法追溯真实时间）';

-- 3) 「某单据最近一条审批事件」索引 ------------------------------------------
CREATE INDEX IF NOT EXISTS idx_wms_approval_events_entity_time
    ON wms.wms_approval_events (tenant_id, entity_type, entity_id, created_at DESC);

COMMENT ON INDEX wms.idx_wms_approval_events_entity_time IS
    '按租户 + 实体取最近审批事件；created_at 可空，读取侧须 NULLS LAST（缺陷清单 7.6）';