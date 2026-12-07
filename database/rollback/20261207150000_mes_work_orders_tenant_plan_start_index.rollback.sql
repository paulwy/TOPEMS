-- 回滚：删除工单列表「租户 + 计划开始日期」覆盖索引
-- 对应正向迁移：20261207150000_mes_work_orders_tenant_plan_start_index.sql（#405）
--
-- 该索引为纯性能索引（CREATE INDEX IF NOT EXISTS ... INCLUDE(status) WHERE deleted_at IS NULL），
-- DROP INDEX 不影响任何业务数据；IF EXISTS 保证重复执行幂等。
-- 回滚后如需刷新统计信息，可由人工执行 ANALYZE mes.work_orders;（非必需，规划器会在下次
-- 自动 ANALYZE 时更新）。
DROP INDEX IF EXISTS mes.idx_work_orders_tenant_plan_start;
