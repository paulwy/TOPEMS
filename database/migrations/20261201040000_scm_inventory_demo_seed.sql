-- 库存周转/ABC/趋势/预警的演示数据集。
--
-- 背景：`scm.wms_inventory_snapshots` 与 `scm.wms_inventory_movement_snapshots`
-- 在本环境是空表，导致 /inventory-turnover、/days、/abc-analysis、/trend、
-- /inventory-alerts 全部只能返回空集或「暂无数据」，页面虽然接通但没有可看的数字。
-- 本迁移补一套自洽的演示库存：6 个月出入库流水 + 当前快照，使得
--   - 趋势：6 个月连续有量；
--   - ABC：按库存金额能分出 A/B/C 三档；
--   - 预警：滞销、超储、缺货三类各有命中样本。
--
-- 幂等：只要该租户已有任何库存快照就不再插入，重复执行安全。
-- 数据归属：租户 00000000-0000-0000-0000-000000000001，仓库取 WH001 / WH002。

-- 1) 当前库存快照
WITH sku(item_code, item_name, category, specification, unit, qty, unit_price, wh_id, wh_code, wh_name) AS (
    VALUES
        ('RM-1001', '冷轧钢板 SPCC 1.2mm', '原材料', '1220×2440×1.2', '张', 1200::numeric, 45.00::numeric,
         '22662b98-03b6-4536-8677-bd590657d292'::uuid, 'WH001', '原材料仓库'),
        ('RM-1002', '铝合金型材 6063', '原材料', '40×40×2.0', '米', 800::numeric, 38.50::numeric,
         '22662b98-03b6-4536-8677-bd590657d292'::uuid, 'WH001', '原材料仓库'),
        ('PT-2001', '驱动电机组件 750W', '零部件', '750W/220V', '台', 150::numeric, 320.00::numeric,
         '22662b98-03b6-4536-8677-bd590657d292'::uuid, 'WH001', '原材料仓库'),
        ('PT-2002', '控制器主板 V3', '零部件', 'V3.2', '块', 60::numeric, 890.00::numeric,
         '22662b98-03b6-4536-8677-bd590657d292'::uuid, 'WH001', '原材料仓库'),
        ('FG-3001', '智能终端 A 型', '成品', '标准配置', '台', 40::numeric, 2600.00::numeric,
         '3565b7e1-3365-4d62-afd6-fe3f5aaab793'::uuid, 'WH002', '成品仓库'),
        ('PK-4001', '五层瓦楞纸箱', '包装材料', '600×400×400', '个', 5000::numeric, 2.40::numeric,
         '3565b7e1-3365-4d62-afd6-fe3f5aaab793'::uuid, 'WH002', '成品仓库'),
        ('MAT-TEST-001', '测试物料', '零部件', '通用', 'PCS', 0::numeric, 15.00::numeric,
         '22662b98-03b6-4536-8677-bd590657d292'::uuid, 'WH001', '原材料仓库')
)
INSERT INTO scm.wms_inventory_snapshots (
    id, warehouse_id, item_id, item_code, item_name, category, specification,
    quantity, available_quantity, min_quantity, total_value, unit,
    warehouse_name, tenant_id, synced_at, snapshot_date, created_at, updated_at
)
SELECT
    gen_random_uuid(), sku.wh_id, NULL, sku.item_code, sku.item_name, sku.category, sku.specification,
    sku.qty, sku.qty, 0, (sku.qty * sku.unit_price)::numeric, sku.unit,
    sku.wh_name, '00000000-0000-0000-0000-000000000001'::uuid,
    now(), DATE '2026-11-30', now(), now()
FROM sku
WHERE NOT EXISTS (
    SELECT 1 FROM scm.wms_inventory_snapshots s
    WHERE s.tenant_id = '00000000-0000-0000-0000-000000000001'::uuid
);

-- 2) 近 6 个月出入库流水
-- out_qty 为每月出库量，设计上让近 90 天合计落在「滞销 / 超储 / 缺货 / 健康」四类里：
--   RM-1001 1200 库存 / 300 出库 → 覆盖 360 天（超储）
--   RM-1002  800 库存 /  90 出库 → 覆盖 800 天（超储）
--   PT-2001  150 库存 / 450 出库 → 覆盖  30 天（健康）
--   PT-2002   60 库存 /   0 出库 → 零动销（滞销）
--   FG-3001   40 库存 / 240 出库 → 覆盖  15 天（健康）
--   PK-4001 5000 库存 /1350 出库 → 覆盖 333 天（超储）
--   MAT-TEST-001 0 库存 /  21 出库 → 缺货
WITH sku(item_code, item_name, unit, unit_price, wh_id, out_qty, in_qty) AS (
    VALUES
        ('RM-1001', '冷轧钢板 SPCC 1.2mm', '张', 45.00::numeric,
         '22662b98-03b6-4536-8677-bd590657d292'::uuid, 100::numeric, 130::numeric),
        ('RM-1002', '铝合金型材 6063', '米', 38.50::numeric,
         '22662b98-03b6-4536-8677-bd590657d292'::uuid, 30::numeric, 40::numeric),
        ('PT-2001', '驱动电机组件 750W', '台', 320.00::numeric,
         '22662b98-03b6-4536-8677-bd590657d292'::uuid, 150::numeric, 160::numeric),
        ('PT-2002', '控制器主板 V3', '块', 890.00::numeric,
         '22662b98-03b6-4536-8677-bd590657d292'::uuid, 0::numeric, 5::numeric),
        ('FG-3001', '智能终端 A 型', '台', 2600.00::numeric,
         '3565b7e1-3365-4d62-afd6-fe3f5aaab793'::uuid, 80::numeric, 85::numeric),
        ('PK-4001', '五层瓦楞纸箱', '个', 2.40::numeric,
         '3565b7e1-3365-4d62-afd6-fe3f5aaab793'::uuid, 450::numeric, 500::numeric),
        ('MAT-TEST-001', '测试物料', 'PCS', 15.00::numeric,
         '22662b98-03b6-4536-8677-bd590657d292'::uuid, 7::numeric, 7::numeric)
),
months(m) AS (
    SELECT generate_series(0, 5) AS m
),
movements AS (
    -- 出库：每月 15 日；out_qty 为 0 的 SKU 不产生出库流水（体现真实零动销）
    SELECT
        sku.item_code, sku.item_name, sku.unit, sku.wh_id,
        'outbound'::varchar AS movement_type,
        sku.out_qty AS qty,
        (sku.out_qty * sku.unit_price)::numeric AS value,
        (DATE '2026-06-01' + (months.m || ' month')::interval + INTERVAL '15 day') AS moved_at,
        months.m
    FROM sku
    CROSS JOIN months
    WHERE sku.out_qty > 0
    UNION ALL
    -- 入库：每月 5 日
    SELECT
        sku.item_code, sku.item_name, sku.unit, sku.wh_id,
        'inbound'::varchar AS movement_type,
        sku.in_qty AS qty,
        (sku.in_qty * sku.unit_price)::numeric AS value,
        (DATE '2026-06-01' + (months.m || ' month')::interval + INTERVAL '5 day') AS moved_at,
        months.m
    FROM sku
    CROSS JOIN months
    WHERE sku.in_qty > 0
)
INSERT INTO scm.wms_inventory_movement_snapshots (
    id, movement_no, movement_type, warehouse_id, item_id, item_code, item_name,
    quantity, unit, total_value, reference_type, reference_id, movement_date,
    tenant_id, synced_at, created_at
)
SELECT
    gen_random_uuid(),
    'MV-' || mv.item_code || '-' || to_char(mv.moved_at, 'YYYYMM') || '-' ||
        CASE WHEN mv.movement_type = 'outbound' THEN 'OUT' ELSE 'IN' END,
    mv.movement_type, mv.wh_id, NULL, mv.item_code, mv.item_name,
    mv.qty, mv.unit, mv.value, 'demo_seed', NULL, mv.moved_at,
    '00000000-0000-0000-0000-000000000001'::uuid, now(), now()
FROM movements mv
WHERE NOT EXISTS (
    SELECT 1 FROM scm.wms_inventory_movement_snapshots m
    WHERE m.tenant_id = '00000000-0000-0000-0000-000000000001'::uuid
);
