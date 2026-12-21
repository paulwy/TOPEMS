-- SCM 演示数据清退（无环境嗅探，按固定指纹）
-- 生成来源：database/hardening/2026-12-15/30_purge_demo.sql（勿手改，改生成器后重跑）
-- 幂等：IF NOT EXISTS / DROP ... IF EXISTS / VALIDATE 幂等，可安全重放

-- 自动生成：database/hardening/2026-12-15/gen_purge.py
-- 来源：database/migrations/20261202000100_scm_purge_demo_seed_data.sql
-- 唯一改动：环境判定由 current_database() 正则改为无条件执行。
-- 理由：演示行由固定 UUID 与 *-DEMO-* 指纹唯一标识，与库名无关；库名嗅探在
--       "生产库叫 topems" 时恒为 false，等于清退从未生效。
-- ============================================================================
-- 清退 SCM 演示数据集（P1-2 / P1-2b）
--
-- 背景：2026-12-01 一批「演示数据」以**前向迁移**的形式入库，生产部署时会自动
--       执行，导致真实库出现演示合同 / 演示采购单 / 演示库存 / 演示配额：
--         20261202000049_scm_inventory_demo_seed.sql      演示库存快照 + 流水
--         20261201040000_scm_contract_execution_demo.sql    合同 HT-DEMO-T56（并改写真实订单合同挂接）
--         20261201050000_scm_po_inbound_demo.sql            采购单 PO-INB-T57-001..003
--         20261201060000_scm_inbound_receipt_demo.sql       上述订单的明细 + 入库单数量校正
--         20261202000032_scm_delivery_receipt_demo.sql      采购单 PO-DEMO-T60 + 预约 DA-DEMO-T60
--         20261202000035_scm_supplier_quota_demo.sql        供应商报价 SP-Q-T63-01/02
--
-- 策略：不修改上述已应用迁移（改文件会触发 sqlx checksum 校验失败，需重建所有
--       已迁移库）；在本迁移中按**精确指纹**清退，且只在生产库执行：
--         · 时间戳晚于全部演示迁移（20261202000100），保证在生产库最后执行；
--         · 非生产库（dev / demo / 测试）保留演示数据，供前端联调与截图；
--         · 删除前先断开引用（contract_id 置空、子表按 demo 主键删除）。
-- 幂等：指纹删除，重复执行无副作用。
-- ============================================================================


DO $$
DECLARE
    -- 硬化版：演示指纹（固定 UUID + *-DEMO-* / PO-INB-T57-*）已足以判定，
    -- 不再依赖库名嗅探（生产库名常为 topems，正则必然漏判）。
    is_prod      BOOLEAN := TRUE;
    v_contract   UUID := 'c0de0000-0000-4000-8000-000000000056';
    c_contract   BIGINT := 0;
    c_citems     BIGINT := 0;
    c_po         BIGINT := 0;
    c_poitems    BIGINT := 0;
    c_appt       BIGINT := 0;
    c_inbound    BIGINT := 0;
    c_snap       BIGINT := 0;
    c_mov        BIGINT := 0;
    c_supprod    BIGINT := 0;
BEGIN
    IF NOT is_prod THEN
        RAISE NOTICE '非生产库（%），保留演示数据，跳过清退', current_database();
        RETURN;
    END IF;

    -- 0) 先在临时表锁定演示采购单 id（后续多张子表都要用）
    CREATE TEMP TABLE _demo_po ON COMMIT DROP AS
    SELECT id FROM scm.purchase_orders
     WHERE deleted_at IS NULL
       AND (po_no LIKE 'PO-INB-T57-%' OR po_no = 'PO-DEMO-T60');

    -- 1) 合同：解除真实订单的挂接，再删明细与合同头
    UPDATE scm.purchase_orders
       SET contract_id = NULL, updated_at = now()
     WHERE contract_id = v_contract;

    DELETE FROM scm.purchase_contract_items WHERE contract_id = v_contract;
    GET DIAGNOSTICS c_citems = ROW_COUNT;

    DELETE FROM scm.purchase_contracts WHERE id = v_contract AND contract_no = 'HT-DEMO-T56';
    GET DIAGNOSTICS c_contract = ROW_COUNT;

    -- 2) 送货预约（演示预约）
    DELETE FROM scm.supplier_delivery_appointments
     WHERE appointment_no = 'DA-DEMO-T60'
        OR purchase_order_id IN (SELECT id FROM _demo_po);
    GET DIAGNOSTICS c_appt = ROW_COUNT;

    -- 3) 入库单快照（演示采购单产生的）
    DELETE FROM scm.wms_inbound_order_snapshots
     WHERE purchase_order_id IN (SELECT id FROM _demo_po);
    GET DIAGNOSTICS c_inbound = ROW_COUNT;

    -- 4) 采购单明细 + 采购单
    DELETE FROM scm.purchase_order_items WHERE order_id IN (SELECT id FROM _demo_po);
    GET DIAGNOSTICS c_poitems = ROW_COUNT;

    DELETE FROM scm.purchase_orders WHERE id IN (SELECT id FROM _demo_po);
    GET DIAGNOSTICS c_po = ROW_COUNT;

    -- 5) 库存快照与流水（指纹见 20261202000049）
    DELETE FROM scm.wms_inventory_movement_snapshots
     WHERE reference_type = 'demo_seed'
       AND tenant_id = '00000000-0000-0000-0000-000000000001'::uuid;
    GET DIAGNOSTICS c_mov = ROW_COUNT;

    DELETE FROM scm.wms_inventory_snapshots
     WHERE tenant_id = '00000000-0000-0000-0000-000000000001'::uuid
       AND snapshot_date = DATE '2026-11-30'
       AND item_code IN ('RM-1001','RM-1002','PT-2001','PT-2002','FG-3001','PK-4001','MAT-TEST-001')
       AND warehouse_id IN ('22662b98-03b6-4536-8677-bd590657d292'::uuid,
                            '3565b7e1-3365-4d62-afd6-fe3f5aaab793'::uuid);
    GET DIAGNOSTICS c_snap = ROW_COUNT;

    -- 6) 供应商报价（演示配额）
    DELETE FROM scm.supplier_products WHERE product_no IN ('SP-Q-T63-01','SP-Q-T63-02');
    GET DIAGNOSTICS c_supprod = ROW_COUNT;

    RAISE NOTICE '演示数据已清退：合同 % / 合同明细 % / 采购单 % / 订单明细 % / 预约 % / 入库单 % / 库存快照 % / 流水 % / 报价 %',
        c_contract, c_citems, c_po, c_poitems, c_appt, c_inbound, c_snap, c_mov, c_supprod;
END $$;

