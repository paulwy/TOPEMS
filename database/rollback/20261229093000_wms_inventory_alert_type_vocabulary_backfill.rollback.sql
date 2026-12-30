-- 回滚：wms 库存预警 alert_type 词表归一（20261229093000）
-- 本迁移只做数据归一并**不撤销**：
--   low_stock → below_min / reorder → reorder_needed 两处映射不可逆（原值已被覆盖，
--   且同一个新值无法区分「本来就是 below_min」与「从 low_stock 归一而来」）。
--   归一后的值都在 ALERT_TYPES 词表内、语义等价，不需要改回去。
-- 若确需恢复旧值，请人工按业务确认后单独补一条数据迁移，不要直接反向 UPDATE 全表。
SET lock_timeout = '5s';
SET statement_timeout = '120s';

DO $$
BEGIN
    RAISE NOTICE '20261229093000 为数据归一，无结构变更可回滚；映射不可逆，见本文件头注释';
END $$;
