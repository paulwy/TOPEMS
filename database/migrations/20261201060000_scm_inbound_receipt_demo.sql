-- 入库单收货闭环的演示数据（T58）。
--
-- 现状：T57 转单只写了入库单表头，`total_quantity` 留了默认 0；
-- 采购单也没有明细行。收货动作会据此写 0 数量库存流水 —— 单据在流转，
-- 数量却是空的，等于没真正收货。
--
-- 本迁移：
-- 1. 给两张仍是 pending 的采购单补明细（数量 × 单价 = 订单金额）；
-- 2. 把已生成的 pending 入库单 total_quantity 校正为明细合计。
--
-- 幂等：明细按 order_id + line_no 判重；数量校正只在 total_quantity = 0 时执行。

INSERT INTO scm.purchase_order_items (
    tenant_id, order_id, line_no, item_name, specification, unit,
    quantity, unit_price, total_price, created_at, updated_at
)
SELECT
    t.tenant_id, v.order_id, v.line_no, v.item_name, v.spec, v.unit,
    v.quantity, v.unit_price, v.quantity * v.unit_price, now(), now()
FROM (
    VALUES
        ('c0de0000-0000-4000-8000-0000000002b1'::uuid, 1, '热轧卷板', '3.0mm Q235B', '张', 12::numeric, 1000.0000::numeric),
        ('c0de0000-0000-4000-8000-0000000002b2'::uuid, 1, '冷轧钢板', '1.5mm SPCC', '张', 20::numeric, 432.0000::numeric),
        ('c0de0000-0000-4000-8000-0000000002b3'::uuid, 1, '伺服电机组件', '750W 带减速机', '套', 10::numeric, 430.0000::numeric)
) AS v(order_id, line_no, item_name, spec, unit, quantity, unit_price)
CROSS JOIN (
    SELECT '00000000-0000-0000-0000-000000000001'::uuid AS tenant_id
) AS t
WHERE NOT EXISTS (
    SELECT 1 FROM scm.purchase_order_items i
    WHERE i.order_id = v.order_id
      AND i.line_no = v.line_no
      AND i.deleted_at IS NULL
);

UPDATE scm.wms_inbound_order_snapshots s
SET total_quantity = agg.qty,
    updated_at = now()
FROM (
    SELECT order_id, SUM(quantity) AS qty
    FROM scm.purchase_order_items
    WHERE deleted_at IS NULL
    GROUP BY order_id
) AS agg
WHERE s.purchase_order_id = agg.order_id
  AND s.deleted_at IS NULL
  AND s.status = 'pending'
  AND s.total_quantity = 0;

SELECT 'T58 demo seeded' AS note;
