-- 回滚：放开 wms.inbound_orders.order_date 的 NOT NULL 与默认值
-- （只回滚约束，不动数据——回填的 created_at 值与业务语义一致，无需还原）

DO $$
BEGIN
    IF to_regclass('wms.inbound_orders') IS NOT NULL THEN
        IF EXISTS (
            SELECT 1 FROM information_schema.columns
             WHERE table_schema = 'wms' AND table_name = 'inbound_orders'
               AND column_name = 'order_date' AND is_nullable = 'NO'
        ) THEN
            ALTER TABLE wms.inbound_orders ALTER COLUMN order_date DROP NOT NULL;
            ALTER TABLE wms.inbound_orders ALTER COLUMN order_date DROP DEFAULT;
        END IF;
    END IF;
END $$;
