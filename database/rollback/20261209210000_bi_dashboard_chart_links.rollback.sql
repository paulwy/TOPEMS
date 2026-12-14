-- 回滚：移除 bi.analytics_dashboards.chart_link_config
--
-- 对应正向迁移：20261209210000_bi_dashboard_chart_links.sql
--
-- 说明：
--   - 该列在正向迁移时才加，此前不存在。回滚直接 DROP COLUMN。
--   - 会丢弃已保存的联动规则（此时前端 GET/PUT /dashboards/{id}/links 会因缺列返回 500，
--     需同时回退 svc/analytics 的 links handler）。
--   - 纯结构操作，不影响 layout / widgets 等其他列。

ALTER TABLE bi.analytics_dashboards
    DROP COLUMN IF EXISTS chart_link_config;
