-- 状态值域 CHECK 约束 · F 批（7 列）
-- 生成：python3 scripts/apply-status-candidates.py --write-migration
-- 依据：migrations_deferred/20261203000001_status_check_candidates.sql
--
-- 前置：每张表 0 行。断言写在每个 ALTER 前，非空直接 RAISE，不会半途加约束。
-- 落地方式：先 NOT VALID 再 VALIDATE。空表上 VALIDATE 立即完成，约束真正生效；
-- 若业务后续要写词表外的新状态，会在这里报 check violation —— 那时删约束或补值，
-- 而不是让错值静默入库。

BEGIN;

-- bi.report_schedules.status  ← docs/database/analytics-integration-status-check-candidates-2026-11-22.sql
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM bi.report_schedules) THEN
        RAISE EXCEPTION 'bi.report_schedules 非空，F 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE bi.report_schedules
    ADD CONSTRAINT ck_report_schedules_status_sc
    CHECK (status IN ('active', 'paused', 'completed', 'failed')) NOT VALID;
ALTER TABLE bi.report_schedules VALIDATE CONSTRAINT ck_report_schedules_status_sc;

-- integration.erp_connections.last_sync_status  ← docs/database/erp-sync-connection-status-check-candidates-2026-11-22.sql
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM integration.erp_connections) THEN
        RAISE EXCEPTION 'integration.erp_connections 非空，F 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE integration.erp_connections
    ADD CONSTRAINT ck_erp_connections_last_sync_status_sc
    CHECK (last_sync_status IN ('running', 'success', 'failed')) NOT VALID;
ALTER TABLE integration.erp_connections VALIDATE CONSTRAINT ck_erp_connections_last_sync_status_sc;

-- integration.external_erp_staging.process_status  ← pg col_description
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM integration.external_erp_staging) THEN
        RAISE EXCEPTION 'integration.external_erp_staging 非空，F 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE integration.external_erp_staging
    ADD CONSTRAINT ck_external_erp_staging_process_status_sc
    CHECK (process_status IN ('pending', 'processing', 'success', 'failed')) NOT VALID;
ALTER TABLE integration.external_erp_staging VALIDATE CONSTRAINT ck_external_erp_staging_process_status_sc;

-- rd.builds.status 默认值也在词表外，先改：pending
ALTER TABLE rd.builds ALTER COLUMN status SET DEFAULT 'pending';

-- rd.builds.status  ← apps/web/src/schemas/rd/build.ts#STATUS_COLOR_MAP + apps/web/src/schemas/rd/build.ts#STATUS_LABEL_MAP
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM rd.builds) THEN
        RAISE EXCEPTION 'rd.builds 非空，F 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE rd.builds
    ADD CONSTRAINT ck_builds_status_sc
    CHECK (status IN ('failed', 'pending', 'running', 'success')) NOT VALID;
ALTER TABLE rd.builds VALIDATE CONSTRAINT ck_builds_status_sc;

-- wms.batches.quality_status  ← docs/database/wms-batch-status-check-candidates-2026-11-22.sql
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.batches) THEN
        RAISE EXCEPTION 'wms.batches 非空，F 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.batches
    ADD CONSTRAINT ck_batches_quality_status_sc
    CHECK (quality_status IN ('pending', 'inspecting', 'qualified', 'unqualified')) NOT VALID;
ALTER TABLE wms.batches VALIDATE CONSTRAINT ck_batches_quality_status_sc;

-- wms.serial_numbers.quality_status  ← docs/database/wms-serial-number-status-check-candidates-2026-11-22.sql
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.serial_numbers) THEN
        RAISE EXCEPTION 'wms.serial_numbers 非空，F 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.serial_numbers
    ADD CONSTRAINT ck_serial_numbers_quality_status_sc
    CHECK (quality_status IN ('pending', 'inspecting', 'qualified', 'unqualified')) NOT VALID;
ALTER TABLE wms.serial_numbers VALIDATE CONSTRAINT ck_serial_numbers_quality_status_sc;

-- wms.stock_takes.approval_status  ← docs/database/wms-stock-take-status-check-candidates-2026-11-22.sql
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.stock_takes) THEN
        RAISE EXCEPTION 'wms.stock_takes 非空，F 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.stock_takes
    ADD CONSTRAINT ck_stock_takes_approval_status_sc
    CHECK (approval_status IN ('pending', 'approved', 'rejected')) NOT VALID;
ALTER TABLE wms.stock_takes VALIDATE CONSTRAINT ck_stock_takes_approval_status_sc;

COMMIT;
