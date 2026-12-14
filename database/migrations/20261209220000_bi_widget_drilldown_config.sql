-- 图表组件下钻配置列（bi.analytics_widgets.drilldown_config）
--
-- 背景：GET /widgets/{id}/drilldown 与 PUT /widgets/{id}/drilldown 此前是假成功桩
--       （读取回空配置、写入无条件成功），零存储。本迁移给组件加一列承载下钻配置，
--       与 svc/analytics 的 handler 改造同批上线。
--
-- 为什么挂在组件上而不是复用 bi.analytics_drilldown_paths：
--   下钻路径（paths）是数据源级的能力定义（levels/measures），一个数据源下多个组件可以共用；
--   但「这个组件是否允许下钻、用哪条路径」是组件级开关与引用。两张表职责不同，不合并。
--   配置里只存 path_id 引用，不复制 levels，避免路径改了组件侧看到旧副本。
--
-- 结构（handler 校验，库层只保证是 jsonb 对象）：
--   { "enabled": boolean,
--     "path_id": uuid 字符串 | null,
--     "levels": [ { "name": string, "field": string|null }, ... ] }   -- 最多 8 层
--
-- 锁影响：ADD COLUMN 带常量默认值，PG11+ 走元数据变更，不重写表；秒级。
-- RLS：analytics_widgets 既有策略（tenant_isolation_analytics_widgets）不变。
--
-- 回滚：database/rollback/20261209220000_bi_widget_drilldown_config.rollback.sql
--
-- destructive-gate: allow
-- ticket: BI-DRILL-20261209

ALTER TABLE bi.analytics_widgets
    ADD COLUMN IF NOT EXISTS drilldown_config jsonb NOT NULL DEFAULT '{}'::jsonb;

COMMENT ON COLUMN bi.analytics_widgets.drilldown_config IS
    '组件级下钻配置（enabled / path_id 引用 / levels 展示层），由 PUT /widgets/{id}/drilldown 整体写入';
