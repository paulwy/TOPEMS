-- 状态值域 CHECK 约束 · B 批（5 列）
-- 生成：python3 scripts/apply-status-candidates.py --write-migration
-- 依据：migrations_deferred/20261203000001_status_check_candidates.sql
--
-- 前置：每张表 0 行。断言写在每个 ALTER 前，非空直接 RAISE，不会半途加约束。
-- 落地方式：先 NOT VALID 再 VALIDATE。空表上 VALIDATE 立即完成，约束真正生效；
-- 若业务后续要写词表外的新状态，会在这里报 check violation —— 那时删约束或补值，
-- 而不是让错值静默入库。

BEGIN;

-- hrm.salary_adjustments.approval_status  ← svc/hrm/src/modules/salary_adjustment_status.rs::DB_VALUES
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM hrm.salary_adjustments) THEN
        RAISE EXCEPTION 'hrm.salary_adjustments 非空，B 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE hrm.salary_adjustments
    ADD CONSTRAINT ck_salary_adjustments_approval_status_sc
    CHECK (approval_status IN ('pending', 'approved', 'rejected')) NOT VALID;
ALTER TABLE hrm.salary_adjustments VALIDATE CONSTRAINT ck_salary_adjustments_approval_status_sc;

-- lims.inspection_records.status  ← svc/mes/src/modules/equipment_inspection_record_status.rs::DB_VALUES
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM lims.inspection_records) THEN
        RAISE EXCEPTION 'lims.inspection_records 非空，B 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE lims.inspection_records
    ADD CONSTRAINT ck_inspection_records_status_sc
    CHECK (status IN ('completed', 'needs_repair')) NOT VALID;
ALTER TABLE lims.inspection_records VALIDATE CONSTRAINT ck_inspection_records_status_sc;

-- gis.locations.status  ← svc/wms/src/modules/location_status.rs:15::LocationStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM gis.locations) THEN
        RAISE EXCEPTION 'gis.locations 非空，B 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE gis.locations
    ADD CONSTRAINT ck_locations_status_sc
    CHECK (status IN ('available', 'partial', 'full', 'inactive')) NOT VALID;
ALTER TABLE gis.locations VALIDATE CONSTRAINT ck_locations_status_sc;

-- wms.inventory.quality_status  ← svc/wms/src/modules/inventory_quality_status.rs:11::InventoryQualityStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.inventory) THEN
        RAISE EXCEPTION 'wms.inventory 非空，B 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.inventory
    ADD CONSTRAINT ck_inventory_quality_status_sc
    CHECK (quality_status IN ('qualified', 'unqualified', 'pending')) NOT VALID;
ALTER TABLE wms.inventory VALIDATE CONSTRAINT ck_inventory_quality_status_sc;

-- wms.stock_take_items.quality_status  ← svc/wms/src/modules/stock_take_item_quality_status.rs:11::StockTakeItemQualityStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.stock_take_items) THEN
        RAISE EXCEPTION 'wms.stock_take_items 非空，B 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.stock_take_items
    ADD CONSTRAINT ck_stock_take_items_quality_status_sc
    CHECK (quality_status IN ('qualified', 'unqualified', 'pending')) NOT VALID;
ALTER TABLE wms.stock_take_items VALIDATE CONSTRAINT ck_stock_take_items_quality_status_sc;

COMMIT;
