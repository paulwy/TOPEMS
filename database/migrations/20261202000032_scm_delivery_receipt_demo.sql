-- 送货预约到货闭环演示数据（T60）。
--
-- 「到货入库」需要一条能被收货的链路：已确认的采购订单 + 已审批的送货预约。
-- 现有采购订单全部是 draft/pending 或已 completed，没有 confirmed 的单据，
-- 预约也都没挂采购订单，页面点开只会看到「尚未关联采购订单」。
--
-- 这里补：
-- 1. PO-DEMO-T60：已确认采购订单，铝合金型材 6063 / 100 米 × 38.50 = 3,850；
-- 2. DA-DEMO-T60：已审批送货预约，直接挂在上面这张单上，今天到货；
--
-- 收货后预期：入库单 INB-DA-DEMO-T60、流水 MV-INB-DA-DEMO-T60、
-- 库存快照 RM-1002 数量 800 -> 900、金额 30,800 -> 34,650、
-- 采购订单与预约双双 completed。原先两条未挂单的 pending 预约（同供应商）
-- 则可以在页面上用「关联订单」挑到 PO-DEMO-T60。
--
-- 幂等：按 po_no / appointment_no 判重。

DO $$
DECLARE
    v_tenant   uuid := '00000000-0000-0000-0000-000000000001'::uuid;
    v_supplier uuid := '7118c7e2-d47b-4cc4-98ec-865f81a079af'::uuid;
    v_po_id    uuid;
BEGIN
    SELECT id INTO v_po_id
    FROM scm.purchase_orders
    WHERE po_no = 'PO-DEMO-T60' AND deleted_at IS NULL;

    IF v_po_id IS NULL THEN
        v_po_id := gen_random_uuid();

        INSERT INTO scm.purchase_orders (
            id, po_no, supplier_id, order_date, expected_date,
            total_amount, currency, status, remarks,
            tenant_id, created_at, updated_at
        ) VALUES (
            v_po_id, 'PO-DEMO-T60', v_supplier, now(), CURRENT_DATE,
            3850.00, 'CNY', 'confirmed', 'T60 送货预约到货入库演示单',
            v_tenant, now(), now()
        );

        INSERT INTO scm.purchase_order_items (
            id, tenant_id, order_id, line_no, item_name, specification,
            unit, quantity, unit_price, total_price, created_at, updated_at
        ) VALUES (
            gen_random_uuid(), v_tenant, v_po_id, 1, '铝合金型材 6063',
            '80x40x2.0mm', '米', 100, 38.50, 3850.00, now(), now()
        );
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM scm.supplier_delivery_appointments
        WHERE appointment_no = 'DA-DEMO-T60' AND deleted_at IS NULL
    ) THEN
        INSERT INTO scm.supplier_delivery_appointments (
            id, appointment_no, purchase_order_id, purchase_order_no,
            supplier_id, supplier_name, delivery_date, delivery_method,
            vehicle_no, driver_name, driver_phone, cargo_description,
            total_quantity, destination_warehouse, status, applicant, remarks,
            tenant_id, created_at, updated_at
        ) VALUES (
            gen_random_uuid(), 'DA-DEMO-T60', v_po_id, 'PO-DEMO-T60',
            v_supplier, 'AUTOname471960', CURRENT_DATE, '公路运输',
            '冀A·T6001', '张师傅', '13800000000', '铝合金型材 6063 共 100 米',
            100, '原材料仓库', 'approved', 'admin', 'T60 到货入库演示预约',
            v_tenant, now(), now()
        );
    END IF;
END
$$;
