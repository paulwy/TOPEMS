-- C 组续：工单列表 keyset 深翻页配套索引
--
-- 背景（生产 topems_prod，2026-12-07，租户 2029d3a7… 10 万行）：
--   OFFSET 99980 深翻页 172–313ms，计划为 Index Scan on idx_work_orders_tenant_created，
--   Buffers ≈ 100k —— 必须跳过 10 万索引项才能拿到第 20 行。
--   keyset 分页改为「从游标位置续扫」，但行比较 (created_at, id) < (...) 需要 id 决胜列，
--   现有索引只有 (tenant_id, created_at DESC)，不含 id，无法做行比较。
-- 新索引：
--   tenant_id 前缀定位租户；created_at DESC + id DESC 与 ORDER BY 完全一致；
--   WHERE deleted_at IS NULL 与查询谓词一致。
-- 说明：
--   保留 idx_work_orders_tenant_created（其他只按时间的查询仍用它），新索引为其超集。
--   迁移事务内无法 CONCURRENTLY；10 万行实测建索引 1s 内，锁窗口可接受。
-- 幂等：IF NOT EXISTS；末尾 ANALYZE 刷新统计，避免计划退化。
CREATE INDEX IF NOT EXISTS idx_work_orders_tenant_created_id
    ON mes.work_orders (tenant_id, created_at DESC, id DESC)
    WHERE deleted_at IS NULL;

ANALYZE mes.work_orders;
