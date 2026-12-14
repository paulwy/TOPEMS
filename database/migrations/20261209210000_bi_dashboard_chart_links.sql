-- 看板图表联动配置列（bi.analytics_dashboards.chart_link_config）
--
-- 背景：GET /dashboards/{id}/links 与 PUT /api/bi/dashboards/{id}/links 此前是假成功桩
--       （读取回空 links、写入无条件成功），零存储。本迁移给看板加一列来承载联动规则，
--       与 svc/analytics 的 handler 改造同批上线。
--
-- 为什么是独立列而不是新建表：联动配置是「一个看板一份」的单值文档（规则数组），
--   没有按行查询、按行删除、按人过滤的需求；放 jsonb 列可以把读写收敛成单条 UPDATE，
--   避免再引入一张需要 RLS/索引/回滚的表。
--
-- 为什么不用 layout jsonb：layout 是前端编辑器整体覆盖写入的（PUT /dashboards/{id}
--   的 COALESCE($3, layout)），把联动塞进 layout 会被编辑器保存整块冲掉；独立列不受影响。
--
-- 结构与默认值：jsonb 数组，元素形状 { id, source_widget_id, target_widget_id, field }，
--   widget id 是 layout 内的组件 id（由前端生成），不是 bi.analytics_widgets 的 UUID；
--   结构校验放在 handler（数组、元素为对象、两个 widget id 非空且 ≤64、field 可选 ≤64、最多 50 条）。
--
-- 锁影响：ADD COLUMN 带常量默认值，PG11+ 走元数据变更，不重写表；秒级。
-- RLS：dashboards 的策略此前已存在（tenant_isolation_analytics_dashboards），加列不改策略。
--
-- 回滚：database/rollback/20261209210000_bi_dashboard_chart_links.rollback.sql
--
-- 部署耦合：必须与 svc/analytics 本波次代码同窗口。只上迁移不影响旧代码（旧代码 501）。
--
-- destructive-gate: allow
-- ticket: BI-LINK-20261209

ALTER TABLE bi.analytics_dashboards
    ADD COLUMN IF NOT EXISTS chart_link_config jsonb NOT NULL DEFAULT '[]'::jsonb;

COMMENT ON COLUMN bi.analytics_dashboards.chart_link_config IS
    '图表联动规则数组（源组件 -> 目标组件 + 字段），由 PUT /api/bi/dashboards/{id}/links 整体写入';
