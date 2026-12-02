-- 状态值域 CHECK 约束 · A 批（15 列）
-- 生成：python3 scripts/apply-status-candidates.py --write-migration
-- 依据：migrations_deferred/20261203000001_status_check_candidates.sql 的 A 段
--        （模块头声明的 DB_VALUES 唯一值源）
--
-- 前置：每张表 0 行。断言写在每个 ALTER 前，非空直接 RAISE，不会半途加约束。
-- 落地方式：先 NOT VALID 再 VALIDATE。空表上 VALIDATE 立即完成，约束真正生效；
-- 若业务后续要写词表外的新状态，会在这里报 check violation —— 那时删约束或补值，
-- 而不是让错值静默进库。

BEGIN;

-- core.knowledge_documents.status  ← svc/ai/src/modules/ai_knowledge/document_status.rs::KnowledgeDocumentStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM core.knowledge_documents) THEN
        RAISE EXCEPTION 'core.knowledge_documents 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE core.knowledge_documents
    ADD CONSTRAINT ck_knowledge_documents_status_sc
    CHECK (status IN ('pending', 'processing', 'ready', 'failed')) NOT VALID;
ALTER TABLE core.knowledge_documents VALIDATE CONSTRAINT ck_knowledge_documents_status_sc;

-- erp.consolidation_reports.approval_status  ← svc/erp/src/modules/consolidation_report_approval_status.rs::ConsolidationReportApprovalStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM erp.consolidation_reports) THEN
        RAISE EXCEPTION 'erp.consolidation_reports 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE erp.consolidation_reports
    ADD CONSTRAINT ck_consolidation_reports_approval_status_sc
    CHECK (approval_status IN ('draft', 'pending', 'approved', 'rejected', 'cancelled')) NOT VALID;
ALTER TABLE erp.consolidation_reports VALIDATE CONSTRAINT ck_consolidation_reports_approval_status_sc;

-- finance.reconciliation_item_snapshots.match_status  ← svc/finance/src/modules/settlement_center_status.rs::SnapshotMatchStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM finance.reconciliation_item_snapshots) THEN
        RAISE EXCEPTION 'finance.reconciliation_item_snapshots 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE finance.reconciliation_item_snapshots
    ADD CONSTRAINT ck_reconciliation_item_snapshots_match_status_sc
    CHECK (match_status IN ('unmatched', 'matched', 'diff', 'manual')) NOT VALID;
ALTER TABLE finance.reconciliation_item_snapshots VALIDATE CONSTRAINT ck_reconciliation_item_snapshots_match_status_sc;

-- hrm.leave_records.approval_status  ← svc/hrm/src/modules/leave_status.rs::LeaveApprovalStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM hrm.leave_records) THEN
        RAISE EXCEPTION 'hrm.leave_records 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE hrm.leave_records
    ADD CONSTRAINT ck_leave_records_approval_status_sc
    CHECK (approval_status IN ('pending', 'approved', 'rejected')) NOT VALID;
ALTER TABLE hrm.leave_records VALIDATE CONSTRAINT ck_leave_records_approval_status_sc;

-- hrm.training_records.attendance_status  ← svc/hrm/src/modules/training_attendance_status.rs::TrainingAttendanceStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM hrm.training_records) THEN
        RAISE EXCEPTION 'hrm.training_records 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE hrm.training_records
    ADD CONSTRAINT ck_training_records_attendance_status_sc
    CHECK (attendance_status IN ('registered', 'attended')) NOT VALID;
ALTER TABLE hrm.training_records VALIDATE CONSTRAINT ck_training_records_attendance_status_sc;

-- hrm.training_records.completion_status  ← svc/hrm/src/modules/training_completion_status.rs::TrainingCompletionStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM hrm.training_records) THEN
        RAISE EXCEPTION 'hrm.training_records 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE hrm.training_records
    ADD CONSTRAINT ck_training_records_completion_status_sc
    CHECK (completion_status IN ('in_progress', 'completed', 'failed')) NOT VALID;
ALTER TABLE hrm.training_records VALIDATE CONSTRAINT ck_training_records_completion_status_sc;

-- rd.bugs.status  ← svc/rd/src/modules/bug_status.rs::BugStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM rd.bugs) THEN
        RAISE EXCEPTION 'rd.bugs 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE rd.bugs
    ADD CONSTRAINT ck_bugs_status_sc
    CHECK (status IN ('open', 'in_progress', 'resolved', 'closed')) NOT VALID;
ALTER TABLE rd.bugs VALIDATE CONSTRAINT ck_bugs_status_sc;

-- scm.purchase_requisitions.approval_status  ← svc/scm/src/modules/purchase_requisition_approval_status.rs::PurchaseRequisitionApprovalStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM scm.purchase_requisitions) THEN
        RAISE EXCEPTION 'scm.purchase_requisitions 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE scm.purchase_requisitions
    ADD CONSTRAINT ck_purchase_requisitions_approval_status_sc
    CHECK (approval_status IN ('pending', 'approved', 'rejected')) NOT VALID;
ALTER TABLE scm.purchase_requisitions VALIDATE CONSTRAINT ck_purchase_requisitions_approval_status_sc;

-- scm.supplier_admissions.approval_status  ← svc/scm/src/modules/supplier_admission_approval_status.rs::SupplierAdmissionApprovalStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM scm.supplier_admissions) THEN
        RAISE EXCEPTION 'scm.supplier_admissions 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE scm.supplier_admissions
    ADD CONSTRAINT ck_supplier_admissions_approval_status_sc
    CHECK (approval_status IN ('pending', 'approved', 'rejected')) NOT VALID;
ALTER TABLE scm.supplier_admissions VALIDATE CONSTRAINT ck_supplier_admissions_approval_status_sc;

-- wms.discrepancy_records.adjustment_status  ← svc/wms/src/modules/discrepancy_status.rs::DiscrepancyStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.discrepancy_records) THEN
        RAISE EXCEPTION 'wms.discrepancy_records 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.discrepancy_records
    ADD CONSTRAINT ck_discrepancy_records_adjustment_status_sc
    CHECK (adjustment_status IN ('pending', 'approved', 'rejected', 'completed')) NOT VALID;
ALTER TABLE wms.discrepancy_records VALIDATE CONSTRAINT ck_discrepancy_records_adjustment_status_sc;

-- wms.outbound_orders.packing_status  ← svc/wms/src/modules/outbound_execution_status.rs::OutboundExecutionStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.outbound_orders) THEN
        RAISE EXCEPTION 'wms.outbound_orders 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.outbound_orders
    ADD CONSTRAINT ck_outbound_orders_packing_status_sc
    CHECK (packing_status IN ('pending', 'in_progress', 'completed')) NOT VALID;
ALTER TABLE wms.outbound_orders VALIDATE CONSTRAINT ck_outbound_orders_packing_status_sc;

-- wms.outbound_orders.picking_status  ← svc/wms/src/modules/outbound_execution_status.rs::OutboundExecutionStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.outbound_orders) THEN
        RAISE EXCEPTION 'wms.outbound_orders 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.outbound_orders
    ADD CONSTRAINT ck_outbound_orders_picking_status_sc
    CHECK (picking_status IN ('pending', 'in_progress', 'completed')) NOT VALID;
ALTER TABLE wms.outbound_orders VALIDATE CONSTRAINT ck_outbound_orders_picking_status_sc;

-- wms.outbound_orders.shipping_status  ← svc/wms/src/modules/outbound_execution_status.rs::OutboundExecutionStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.outbound_orders) THEN
        RAISE EXCEPTION 'wms.outbound_orders 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.outbound_orders
    ADD CONSTRAINT ck_outbound_orders_shipping_status_sc
    CHECK (shipping_status IN ('pending', 'in_progress', 'completed')) NOT VALID;
ALTER TABLE wms.outbound_orders VALIDATE CONSTRAINT ck_outbound_orders_shipping_status_sc;

-- wms.stock_take_items.adjustment_status  ← svc/wms/src/modules/stock_take_adjustment_status.rs::StockTakeAdjustmentStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.stock_take_items) THEN
        RAISE EXCEPTION 'wms.stock_take_items 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.stock_take_items
    ADD CONSTRAINT ck_stock_take_items_adjustment_status_sc
    CHECK (adjustment_status IN ('pending', 'completed')) NOT VALID;
ALTER TABLE wms.stock_take_items VALIDATE CONSTRAINT ck_stock_take_items_adjustment_status_sc;

-- wms.stock_takes.adjustment_status  ← svc/wms/src/modules/stock_take_adjustment_status.rs::StockTakeAdjustmentStatus
DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM wms.stock_takes) THEN
        RAISE EXCEPTION 'wms.stock_takes 非空，A 批只允许在空表上落地';
    END IF;
END $$;
ALTER TABLE wms.stock_takes
    ADD CONSTRAINT ck_stock_takes_adjustment_status_sc
    CHECK (adjustment_status IN ('pending', 'completed')) NOT VALID;
ALTER TABLE wms.stock_takes VALIDATE CONSTRAINT ck_stock_takes_adjustment_status_sc;

COMMIT;
