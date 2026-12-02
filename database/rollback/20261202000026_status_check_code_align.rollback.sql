-- 回滚 20261202000026_status_check_code_align.sql
--
-- 恢复 20261202000007（批次1）派发的宽值集定义。注意：回滚只还原约束，
-- 不还原代码侧——代码仍在写 confirmed / locked / pending_approval / passed，
-- 一旦回滚，这些写入路径会重新变成 500。仅在「怀疑收窄误伤业务值」时使用，
-- 且必须同时把对应路径的写入值改回去。

BEGIN;

DO $$
BEGIN
  IF to_regclass('finance.erp_collection_records') IS NOT NULL THEN
    ALTER TABLE finance.erp_collection_records
      DROP CONSTRAINT IF EXISTS ck_erp_collection_records_status_sc;
    ALTER TABLE finance.erp_collection_records
      ADD CONSTRAINT ck_erp_collection_records_status_sc
      CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived',
        'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive',
        'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved',
        'rolled_back', 'submitted', 'written_off')) NOT VALID;
    ALTER TABLE finance.erp_collection_records
      VALIDATE CONSTRAINT ck_erp_collection_records_status_sc;
  END IF;

  IF to_regclass('finance.financial_reports') IS NOT NULL THEN
    ALTER TABLE finance.financial_reports
      DROP CONSTRAINT IF EXISTS ck_financial_reports_status_sc;
    ALTER TABLE finance.financial_reports
      ADD CONSTRAINT ck_financial_reports_status_sc
      CHECK (status IS NULL OR status IN ('acknowledged', 'active', 'approved', 'archived',
        'cancelled', 'completed', 'draft', 'exhausted', 'failed', 'frozen', 'inactive',
        'issued', 'overdue', 'paid', 'pending', 'processing', 'rejected', 'resolved',
        'rolled_back', 'submitted', 'written_off')) NOT VALID;
    ALTER TABLE finance.financial_reports
      VALIDATE CONSTRAINT ck_financial_reports_status_sc;
  END IF;

  IF to_regclass('srm.suppliers') IS NOT NULL THEN
    ALTER TABLE srm.suppliers DROP CONSTRAINT IF EXISTS ck_suppliers_status_sc;
    ALTER TABLE srm.suppliers
      ADD CONSTRAINT ck_suppliers_status_sc
      CHECK (status IS NULL OR status IN ('pending', 'approved', 'active', 'suspended',
        'blacklisted', 'terminated', 'rejected')) NOT VALID;
    ALTER TABLE srm.suppliers VALIDATE CONSTRAINT ck_suppliers_status_sc;
  END IF;

  IF to_regclass('mes.quality_inspections') IS NOT NULL THEN
    ALTER TABLE mes.quality_inspections
      DROP CONSTRAINT IF EXISTS ck_quality_inspections_status_sc;
    ALTER TABLE mes.quality_inspections
      ADD CONSTRAINT ck_quality_inspections_status_sc
      CHECK (status IS NULL OR status IN ('cancelled', 'completed', 'in_progress', 'paused',
        'pending', 'released', 'running', 'scheduled', 'transferred')) NOT VALID;
    ALTER TABLE mes.quality_inspections
      VALIDATE CONSTRAINT ck_quality_inspections_status_sc;
  END IF;
END $$;

COMMIT;
