-- 状态值域 CHECK 约束 · D 批（2 列）
-- 生成：python3 scripts/apply-status-candidates.py --write-migration
-- 依据：migrations_deferred/20261203000001_status_check_candidates.sql
--
-- 前置：每张表 0 行。断言写在每个 ALTER 前，非空直接 RAISE，不会半途加约束。
-- 落地方式：先 NOT VALID 再 VALIDATE。空表上 VALIDATE 立即完成，约束真正生效；
-- 若业务后续要写词表外的新状态，会在这里报 check violation —— 那时删约束或补值，
-- 而不是让错值静默入库。

BEGIN;

-- wms.outbound_order_items.packing_status  ← sibling-vocabulary（同主体同词表继承，主单已落地）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.outbound_order_items) THEN
        RAISE EXCEPTION 'wms.outbound_order_items 非空，D 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.outbound_order_items
    ADD CONSTRAINT ck_outbound_order_items_packing_status_sc
    CHECK (packing_status IN ('completed', 'in_progress', 'pending')) NOT VALID;
ALTER TABLE wms.outbound_order_items VALIDATE CONSTRAINT ck_outbound_order_items_packing_status_sc;

-- wms.outbound_order_items.picking_status  ← sibling-vocabulary（同主体同词表继承，主单已落地）
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.outbound_order_items) THEN
        RAISE EXCEPTION 'wms.outbound_order_items 非空，D 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.outbound_order_items
    ADD CONSTRAINT ck_outbound_order_items_picking_status_sc
    CHECK (picking_status IN ('completed', 'in_progress', 'pending')) NOT VALID;
ALTER TABLE wms.outbound_order_items VALIDATE CONSTRAINT ck_outbound_order_items_picking_status_sc;

COMMIT;
