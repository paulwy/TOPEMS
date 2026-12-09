-- 回滚：移除 bi.analytics_widgets.drilldown_config
--
-- 对应正向迁移：20261209220000_bi_widget_drilldown_config.sql
--
-- 说明：
--   - 该列在正向迁移时才加。回滚直接 DROP COLUMN。
--   - 会丢弃已保存的组件级下钻配置（此时 GET/PUT /widgets/{id}/drilldown 会因缺列报错，
--     需同时回退 svc/analytics 的 drilldown config handler）。
--   - 不影响 bi.analytics_drilldown_paths / drilldown_history 两张既有表。

ALTER TABLE bi.analytics_widgets
    DROP COLUMN IF EXISTS drilldown_config;
