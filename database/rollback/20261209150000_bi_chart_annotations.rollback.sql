-- 回滚：移除 bi.analytics_chart_annotations（BI 图表注释表）
--
-- 对应正向迁移：20261209150000_bi_chart_annotations.sql
--
-- 说明：
--   - 表在正向迁移时才创建，此前不存在。回滚直接 DROP TABLE，连带策略、索引、外键。
--   - 会丢弃已经写入的注释数据（软删行也在内）。只有在前端尚未产生真实注释、
--     或确认注释可弃时才应回滚；生产回滚前先备份该表。
--   - 同时需要回退 svc/analytics 的注释 handler：表不存在时三个端点会返回 500。

DROP TABLE IF EXISTS bi.analytics_chart_annotations;
