-- ============================================================================
-- 演示种子数据：erp 供应商 + 物料 + 采购订单 + 库存（dashboard 真值化展示用）
--
-- ⚠️ 仅限开发/演示库。文件自带生产库守卫（库名含 prod/production 直接抛错）。
-- 幂等可重放：按业务键 + tenant_id 判重，重复执行不产生重复行，也不会误判
--             其他租户的同码数据。
-- 租户：00000000-0000-0000-0000-000000000001（dashboard 默认 x-tenant-id）
-- 2026-12-01 修正：
--   · 增加事务与租户级 GUC（原脚本无事务、依赖执行账号特权）；
--   · 所有回填 UPDATE 增加 tenant_id 谓词（原脚本跨租户改数，P1-3）；
--   · NOT EXISTS 判重补 tenant_id（原脚本跨租户误判，P2-3）；
--   · PO-2026-0003 状态由非法值 completed 改为 approved（P2-1）。
-- 执行：
--   psql -v ON_ERROR_STOP=1 -d topems -f database/seeds/seed_demo_business_data.sql
-- ============================================================================

BEGIN;

DO $$
BEGIN
    IF current_database() ~* '(prod|production)' THEN
        RAISE EXCEPTION '演示种子禁止在生产库 "%" 执行（请改用测试/演示库）', current_database();
    END IF;
END $$;

SELECT set_config('app.rls_system', 'on', true);
SELECT set_config('app.tenant_id', '00000000-0000-0000-0000-000000000001', true);

-- 0) 供应商（3 家，采购订单外键引用）
INSERT INTO erp.suppliers (code, name, short_name, contact_person, contact_phone, city, tenant_id)
SELECT 'SUP-2026-01', '华东精密零部件有限公司', '华东精密', '王工', '13800000001', '上海',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.suppliers
    WHERE code = 'SUP-2026-01' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.suppliers (code, name, short_name, contact_person, contact_phone, city, tenant_id)
SELECT 'SUP-2026-02', '苏州钣金加工厂', '苏州钣金', '李工', '13800000002', '苏州',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.suppliers
    WHERE code = 'SUP-2026-02' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.suppliers (code, name, short_name, contact_person, contact_phone, city, tenant_id)
SELECT 'SUP-2026-03', '东莞线缆供应有限公司', '东莞线缆', '陈工', '13800000003', '东莞',
       '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.suppliers
    WHERE code = 'SUP-2026-03' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 1) 物料（5 种，库存条目外键引用）
INSERT INTO erp.materials (code, name, unit, category, tenant_id)
SELECT 'MAT-BRG-001', '主轴承 6205-2RS', '件', 'standard_part', '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.materials
    WHERE code = 'MAT-BRG-001' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.materials (code, name, unit, category, tenant_id)
SELECT 'MAT-CAB-004', '控制线缆 4×1.5mm²', '米', 'cable', '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.materials
    WHERE code = 'MAT-CAB-004' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.materials (code, name, unit, category, tenant_id)
SELECT 'MAT-SHT-009', '机柜钣金壳体', '套', 'structural', '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.materials
    WHERE code = 'MAT-SHT-009' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.materials (code, name, unit, category, tenant_id)
SELECT 'MAT-PLC-002', 'PLC 控制器 S7-1200', '台', 'electrical', '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.materials
    WHERE code = 'MAT-PLC-002' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.materials (code, name, unit, category, tenant_id)
SELECT 'MAT-FLT-003', '液压油滤芯 HF-60', '只', 'consumable', '00000000-0000-0000-0000-000000000001'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.materials
    WHERE code = 'MAT-FLT-003' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 2) 采购订单（3 条：pending / approved / approved，覆盖两种状态；
--    status 合法集合为 pending / approved / cancelled，禁止 completed）
INSERT INTO erp.purchase_orders
  (order_no, supplier_id, supplier_name, order_date, delivery_date, status, total_amount,
   tax_amount, discount_amount, payable_amount, remark, tenant_id)
SELECT 'PO-2026-0001', s.id, '华东精密零部件有限公司', '2026-09-01', '2026-09-20',
       'pending', 128500.00, 12850.00, 0.00, 141350.00,
       '演示数据：主轴承采购在途', '00000000-0000-0000-0000-000000000001'
FROM erp.suppliers s
WHERE s.code = 'SUP-2026-01' AND s.tenant_id = '00000000-0000-0000-0000-000000000001'
  AND NOT EXISTS (
      SELECT 1 FROM erp.purchase_orders
      WHERE order_no = 'PO-2026-0001' AND tenant_id = '00000000-0000-0000-0000-000000000001'
  );

INSERT INTO erp.purchase_orders
  (order_no, supplier_id, supplier_name, order_date, delivery_date, status, total_amount,
   tax_amount, discount_amount, payable_amount, remark, tenant_id)
SELECT 'PO-2026-0002', s.id, '苏州钣金加工厂', '2026-09-03', '2026-09-25',
       'approved', 86500.00, 8650.00, 2000.00, 93150.00,
       '演示数据：机柜壳体已审批', '00000000-0000-0000-0000-000000000001'
FROM erp.suppliers s
WHERE s.code = 'SUP-2026-02' AND s.tenant_id = '00000000-0000-0000-0000-000000000001'
  AND NOT EXISTS (
      SELECT 1 FROM erp.purchase_orders
      WHERE order_no = 'PO-2026-0002' AND tenant_id = '00000000-0000-0000-0000-000000000001'
  );

INSERT INTO erp.purchase_orders
  (order_no, supplier_id, supplier_name, order_date, delivery_date, status, total_amount,
   tax_amount, discount_amount, payable_amount, remark, tenant_id)
SELECT 'PO-2026-0003', s.id, '东莞线缆供应有限公司', '2026-08-20', '2026-09-05',
       'approved', 45200.00, 4520.00, 0.00, 49720.00,
       '演示数据：控制线缆已到货', '00000000-0000-0000-0000-000000000001'
FROM erp.suppliers s
WHERE s.code = 'SUP-2026-03' AND s.tenant_id = '00000000-0000-0000-0000-000000000001'
  AND NOT EXISTS (
      SELECT 1 FROM erp.purchase_orders
      WHERE order_no = 'PO-2026-0003' AND tenant_id = '00000000-0000-0000-0000-000000000001'
  );

-- ── 回填历史种子行（首次版本未带 supplier_id / material_id / 价格，重复执行无副作用）──
-- 所有回填都限定 tenant_id，避免跨租户改数（原实现缺失，P1-3）

UPDATE erp.purchase_orders po
SET supplier_id = s.id
FROM erp.suppliers s
WHERE po.supplier_id IS NULL
  AND po.tenant_id = '00000000-0000-0000-0000-000000000001'
  AND s.tenant_id = po.tenant_id
  AND po.supplier_name = s.name;

UPDATE erp.inventory i
SET material_id = m.id
FROM erp.materials m
WHERE i.material_id IS NULL
  AND i.tenant_id = '00000000-0000-0000-0000-000000000001'
  AND m.tenant_id = i.tenant_id
  AND i.material_code = m.code;

UPDATE erp.materials SET safety_stock = v.qty FROM (VALUES
  ('MAT-BRG-001', 20.0), ('MAT-CAB-004', 1000.0), ('MAT-SHT-009', 10.0),
  ('MAT-PLC-002', 5.0), ('MAT-FLT-003', 50.0)
) AS v(code, qty)
WHERE erp.materials.code = v.code
  AND erp.materials.tenant_id = '00000000-0000-0000-0000-000000000001'
  AND erp.materials.safety_stock IS NULL;

UPDATE erp.materials SET unit_price = v.price, tax_rate = v.rate, status = 'active' FROM (VALUES
  ('MAT-BRG-001', 850.0, 0.13), ('MAT-CAB-004', 3.5, 0.13), ('MAT-SHT-009', 680.0, 0.13),
  ('MAT-PLC-002', 4200.0, 0.13), ('MAT-FLT-003', 95.0, 0.13)
) AS v(code, price, rate)
WHERE erp.materials.code = v.code
  AND erp.materials.tenant_id = '00000000-0000-0000-0000-000000000001'
  AND erp.materials.unit_price IS NULL;

UPDATE erp.suppliers SET supplier_type = v.t FROM (VALUES
  ('SUP-2026-01', 'manufacturer'), ('SUP-2026-02', 'manufacturer'), ('SUP-2026-03', 'raw')
) AS v(code, t)
WHERE erp.suppliers.code = v.code
  AND erp.suppliers.tenant_id = '00000000-0000-0000-0000-000000000001'
  AND erp.suppliers.supplier_type IS NULL;

-- 3) 库存条目（5 条：不同物料/仓库/批次，available/reserved 区分在途与占用）
INSERT INTO erp.inventory
  (tenant_id, material_code, material_name, warehouse_name, location_code,
   quantity, available_quantity, reserved_quantity, unit, unit_price,
   total_amount, batch_no, status)
SELECT '00000000-0000-0000-0000-000000000001', 'MAT-BRG-001', '主轴承 6205-2RS',
       '华东一号库', 'A-01-03', 120, 100, 20, '件', 850.00, 102000.00,
       'B20260801', 'active'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.inventory
    WHERE material_code = 'MAT-BRG-001' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.inventory
  (tenant_id, material_code, material_name, warehouse_name, location_code,
   quantity, available_quantity, reserved_quantity, unit, unit_price,
   total_amount, batch_no, status)
SELECT '00000000-0000-0000-0000-000000000001', 'MAT-CAB-004', '控制线缆 4×1.5mm²',
       '华东一号库', 'B-02-11', 5000, 4800, 200, '米', 3.50, 17500.00,
       'B20260715', 'active'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.inventory
    WHERE material_code = 'MAT-CAB-004' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.inventory
  (tenant_id, material_code, material_name, warehouse_name, location_code,
   quantity, available_quantity, reserved_quantity, unit, unit_price,
   total_amount, batch_no, status)
SELECT '00000000-0000-0000-0000-000000000001', 'MAT-SHT-009', '机柜钣金壳体',
       '苏州二库', 'C-01-01', 45, 45, 0, '套', 680.00, 30600.00,
       'B20260901', 'active'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.inventory
    WHERE material_code = 'MAT-SHT-009' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.inventory
  (tenant_id, material_code, material_name, warehouse_name, location_code,
   quantity, available_quantity, reserved_quantity, unit, unit_price,
   total_amount, batch_no, status)
SELECT '00000000-0000-0000-0000-000000000001', 'MAT-PLC-002', 'PLC 控制器 S7-1200',
       '苏州二库', 'C-02-05', 18, 12, 6, '台', 4200.00, 75600.00,
       'B20260720', 'active'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.inventory
    WHERE material_code = 'MAT-PLC-002' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

INSERT INTO erp.inventory
  (tenant_id, material_code, material_name, warehouse_name, location_code,
   quantity, available_quantity, reserved_quantity, unit, unit_price,
   total_amount, batch_no, status)
SELECT '00000000-0000-0000-0000-000000000001', 'MAT-FLT-003', '液压油滤芯 HF-60',
       '华南三库', 'D-03-08', 300, 260, 40, '只', 95.00, 28500.00,
       'B20260810', 'active'
WHERE NOT EXISTS (
    SELECT 1 FROM erp.inventory
    WHERE material_code = 'MAT-FLT-003' AND tenant_id = '00000000-0000-0000-0000-000000000001'
);

-- 校验：3 供应商 / 5 物料 / 3 采购单 / 5 库存；状态值必须在合法集合内
DO $$
DECLARE
    sup_cnt  INTEGER;
    mat_cnt  INTEGER;
    po_cnt   INTEGER;
    inv_cnt  INTEGER;
    bad_stat INTEGER;
BEGIN
    SELECT count(*) INTO sup_cnt FROM erp.suppliers
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND code LIKE 'SUP-2026-%';
    SELECT count(*) INTO mat_cnt FROM erp.materials
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND code IN ('MAT-BRG-001','MAT-CAB-004','MAT-SHT-009','MAT-PLC-002','MAT-FLT-003');
    SELECT count(*) INTO po_cnt FROM erp.purchase_orders
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND order_no LIKE 'PO-2026-%';
    SELECT count(*) INTO inv_cnt FROM erp.inventory
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND material_code IN ('MAT-BRG-001','MAT-CAB-004','MAT-SHT-009','MAT-PLC-002','MAT-FLT-003');

    IF sup_cnt < 3 OR mat_cnt < 5 OR po_cnt < 3 OR inv_cnt < 5 THEN
        RAISE EXCEPTION '演示业务数据不完整（suppliers=% materials=% orders=% inventory=%）',
            sup_cnt, mat_cnt, po_cnt, inv_cnt;
    END IF;

    SELECT count(*) INTO bad_stat FROM erp.purchase_orders
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'
       AND order_no LIKE 'PO-2026-%'
       AND status NOT IN ('pending','approved','cancelled');
    IF bad_stat > 0 THEN
        RAISE EXCEPTION '演示采购单存在非法状态值（% 条）', bad_stat;
    END IF;

    RAISE NOTICE '演示业务 seed 校验通过（供应商 % / 物料 % / 采购单 % / 库存 %）',
        sup_cnt, mat_cnt, po_cnt, inv_cnt;
END $$;

COMMIT;
