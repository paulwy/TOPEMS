-- wms：inbound_orders.order_date 补成 NOT NULL + 默认 now()
--
-- 背景：该列在库里一直可空，但 Rust 实体层 InboundOrder.order_date 是
--   DateTime<Utc>（非 Option）。有两条写路径根本不写这一列：
--     · svc/wms/src/event_handlers/mod.rs（SCM 事件建入库单）
--     · svc/wms/src/modules/data_sync.rs（SCM→WMS 同步建入库单）
--   于是真实库上会出现 order_date IS NULL 的行，而列表/详情用
--   sqlx::query_as::<_, InboundOrder> 解码时直接
--   报 `error occurred while decoding column "order_date": unexpected null`，
--   一条坏行就把整个入库单列表打成 500。2026-12-03 用基线恢复出的库造数时复现。
--
-- 处理：先把空值回填成 created_at（与「下单时间缺省=创建时间」语义一致），
--   再收成 NOT NULL + DEFAULT now()，让任何漏写该列的 INSERT 也拿得到合法值。
--   读路径另外在 SQL 里加了 COALESCE(order_date, created_at)，双保险（见
--   svc/wms/src/modules/inbound_order.rs），迁移未执行的库也不会再 500。
--
-- 回滚：database/rollback/20261203160000_wms_inbound_orders_order_date_not_null.rollback.sql

DO $$
BEGIN
    IF to_regclass('wms.inbound_orders') IS NOT NULL THEN
        UPDATE wms.inbound_orders
           SET order_date = COALESCE(created_at, now())
         WHERE order_date IS NULL;

        IF EXISTS (
            SELECT 1 FROM information_schema.columns
             WHERE table_schema = 'wms' AND table_name = 'inbound_orders'
               AND column_name = 'order_date' AND is_nullable = 'YES'
        ) THEN
            ALTER TABLE wms.inbound_orders ALTER COLUMN order_date SET DEFAULT now();
            ALTER TABLE wms.inbound_orders ALTER COLUMN order_date SET NOT NULL;
        END IF;
    END IF;
END $$;
