-- 值域闭合收口：代码权威值集 ↔ DB CHECK 对齐
--
-- 发现方式：scripts/audit-status-code-vs-check.py（本轮新增）扫 svc/**/*.rs 的
-- 字面量写入，与 convalidated 的 CHECK 允许集比对，检出 4 列存在「代码在写、
-- DB 拒收」的值。这类冲突在运行时表现为 CHECK 违反 → 500，而且在无约束的
-- 测试库上跑单测会假绿。
--
-- 权威值集来源（Rust 常量，均已与前端选项对齐）：
--   finance.erp_collection_records.status ← svc/finance/src/modules/collection_status.rs  DB_VALUES
--   finance.financial_reports.status      ← svc/finance/src/modules/financial_report_status.rs DB_VALUES
--   srm.suppliers.status                  ← svc/srm/src/shared/util.rs SUPPLIER_STATES + supplier.rs 审批流转写 pending_approval
--   mes.quality_inspections.status        ← svc/mes/src/modules/quality_management/inspection_status.rs DB_VALUES
--
-- 20261202000007（批次1）当时用 21 值通用集兜底，其中 3 列与代码权威集错位，
-- 最严重的是 mes.quality_inspections：旧集 9 个值里只有 pending 与代码重合，
-- inspecting/passed/failed/rework/scrapped/concession_received 全部会被拒。
--
-- 收窄前对每列断言「无越界行」；有越界即 RAISE 中止，不做静默数据改写。
--
-- destructive-gate: allow
-- ticket: STATUS-CHECK-CODE-ALIGN-20261201


-- 1) finance.erp_collection_records.status → pending / confirmed / written_off
DO $$
DECLARE bad integer;
BEGIN
  IF to_regclass('finance.erp_collection_records') IS NULL THEN
    RAISE NOTICE 'skip finance.erp_collection_records: 表不存在';
    RETURN;
  END IF;
  SELECT count(*) INTO bad FROM finance.erp_collection_records
   WHERE status IS NOT NULL AND status NOT IN ('pending', 'confirmed', 'written_off');
  IF bad > 0 THEN
    RAISE EXCEPTION 'finance.erp_collection_records 有 % 行落在权威值集外，先确认映射再收窄', bad;
  END IF;
  ALTER TABLE finance.erp_collection_records DROP CONSTRAINT IF EXISTS ck_erp_collection_records_status_sc;
  ALTER TABLE finance.erp_collection_records
    ADD CONSTRAINT ck_erp_collection_records_status_sc
    CHECK (status IS NULL OR status IN ('pending', 'confirmed', 'written_off'));
  ALTER TABLE finance.erp_collection_records
    VALIDATE CONSTRAINT ck_erp_collection_records_status_sc;
END $$;

-- 2) finance.financial_reports.status → draft / pending / approved / rejected / locked
DO $$
DECLARE bad integer;
BEGIN
  IF to_regclass('finance.financial_reports') IS NULL THEN
    RAISE NOTICE 'skip finance.financial_reports: 表不存在';
    RETURN;
  END IF;
  SELECT count(*) INTO bad FROM finance.financial_reports
   WHERE status IS NOT NULL
     AND status NOT IN ('draft', 'pending', 'approved', 'rejected', 'locked');
  IF bad > 0 THEN
    RAISE EXCEPTION 'finance.financial_reports 有 % 行落在权威值集外，先确认映射再收窄', bad;
  END IF;
  ALTER TABLE finance.financial_reports DROP CONSTRAINT IF EXISTS ck_financial_reports_status_sc;
  ALTER TABLE finance.financial_reports
    ADD CONSTRAINT ck_financial_reports_status_sc
    CHECK (status IS NULL OR status IN ('draft', 'pending', 'approved', 'rejected', 'locked'));
  ALTER TABLE finance.financial_reports
    VALIDATE CONSTRAINT ck_financial_reports_status_sc;
END $$;

-- 3) srm.suppliers.status → SUPPLIER_STATES ∪ {pending_approval}
--    pending_approval 是 supplier.rs 启动准入审批时写入的状态（同时进事件 payload），
--    此前既不在 DB CHECK 也不在 SUPPLIER_STATES，属两侧同时漏。
DO $$
DECLARE bad integer;
BEGIN
  IF to_regclass('srm.suppliers') IS NULL THEN
    RAISE NOTICE 'skip srm.suppliers: 表不存在';
    RETURN;
  END IF;
  SELECT count(*) INTO bad FROM srm.suppliers
   WHERE status IS NOT NULL
     AND status NOT IN ('pending', 'pending_approval', 'approved', 'active',
                        'suspended', 'blacklisted', 'terminated', 'rejected');
  IF bad > 0 THEN
    RAISE EXCEPTION 'srm.suppliers 有 % 行落在权威值集外，先确认映射再收窄', bad;
  END IF;
  ALTER TABLE srm.suppliers DROP CONSTRAINT IF EXISTS ck_suppliers_status_sc;
  ALTER TABLE srm.suppliers
    ADD CONSTRAINT ck_suppliers_status_sc
    CHECK (status IS NULL OR status IN ('pending', 'pending_approval', 'approved', 'active',
                                        'suspended', 'blacklisted', 'terminated', 'rejected'));
  ALTER TABLE srm.suppliers
    VALIDATE CONSTRAINT ck_suppliers_status_sc;
END $$;

-- 4) mes.quality_inspections.status → 检验生命周期 7 值
DO $$
DECLARE bad integer;
BEGIN
  IF to_regclass('mes.quality_inspections') IS NULL THEN
    RAISE NOTICE 'skip mes.quality_inspections: 表不存在';
    RETURN;
  END IF;
  SELECT count(*) INTO bad FROM mes.quality_inspections
   WHERE status IS NOT NULL
     AND status NOT IN ('pending', 'inspecting', 'passed', 'failed',
                        'rework', 'scrapped', 'concession_received');
  IF bad > 0 THEN
    RAISE EXCEPTION 'mes.quality_inspections 有 % 行落在权威值集外，先确认映射再收窄', bad;
  END IF;
  ALTER TABLE mes.quality_inspections DROP CONSTRAINT IF EXISTS ck_quality_inspections_status_sc;
  ALTER TABLE mes.quality_inspections
    ADD CONSTRAINT ck_quality_inspections_status_sc
    CHECK (status IS NULL OR status IN ('pending', 'inspecting', 'passed', 'failed',
                                        'rework', 'scrapped', 'concession_received'));
  ALTER TABLE mes.quality_inspections
    VALIDATE CONSTRAINT ck_quality_inspections_status_sc;
END $$;

