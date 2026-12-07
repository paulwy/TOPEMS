-- P1（列表性能）：工单列表「租户 + 计划开始日期区间」覆盖索引
--
-- 实测背景（生产 topems_prod，2026-12-07，tenant 2029d3a7… 共 10 万行工单）：
--   带日期区间 COUNT：冷态 483ms / 热态 8.4ms；计划为 Parallel Seq Scan on work_orders，
--   Rows Removed by Filter 48056 —— 现有索引只有 (tenant_id, created_at DESC)，
--   plan_start_date 区间条件无索引可用，只能全表过滤。
-- 新索引设计：
--   tenant_id 前缀定位租户；plan_start_date 紧随其后直接产出区间扫描；
--   created_at DESC 让「区间内按创建时间倒序」的列表排序在索引内完成；
--   INCLUDE(status) 让 COUNT(*)（tenant + 日期 + status 谓词）可走 index-only scan；
--   WHERE deleted_at IS NULL 与查询谓词一致，索引更小。
-- 幂等：IF NOT EXISTS；重复执行无副作用。ANALYZE 刷新统计以免计划退化。
CREATE INDEX IF NOT EXISTS idx_work_orders_tenant_plan_start
    ON mes.work_orders (tenant_id, plan_start_date, created_at DESC)
    INCLUDE (status)
    WHERE deleted_at IS NULL;

ANALYZE mes.work_orders;
