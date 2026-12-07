-- 候选迁移（未应用）：no_evidence 列的状态 CHECK 约束
-- 生成：python3 scripts/gen-status-check-candidates.py --write
-- 依据：docs/database/status-evidence-2026-11-30.json（A 级 15 / C 级 11）
-- 其中 46 列已落地（20261202000016, 20261202000017, 20261202000018, 20261202000019, 20261202000020, 20261202000022, 20261202000024），
-- 本文件保留它们仅为追溯；重复执行会因约束已存在而失败。
--
-- 使用方式：
--   1. 业务逐行确认值集（清单 docs/database/status-check-candidates-2026-11-30.md）
--   2. 挪进 database/migrations/ 并把版本号改成当前账本之后
--   3. 先跑 NOT VALID（本文件内容），再单独 VALIDATE，确认历史行没有违例
--
-- 全部用 NOT VALID：对既有行不做校验，只拦未来写入。空表上这是唯一安全的加法；
-- 有数据的列（hrm.employees 等）必须等 VALIDATE 通过才算真正落地。

-- ======================================================================
-- A 级 · 模块声明为该列唯一值源（15 列）
-- ======================================================================

-- core.knowledge_documents.status  ← svc/ai/src/modules/ai_knowledge/document_status.rs::KnowledgeDocumentStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE core.knowledge_documents
    ADD CONSTRAINT ck_knowledge_documents_status_sc
    CHECK (status IN ('pending', 'processing', 'ready', 'failed')) NOT VALID;
-- ALTER TABLE core.knowledge_documents VALIDATE CONSTRAINT ck_knowledge_documents_status_sc;

-- erp.consolidation_reports.approval_status  ← svc/erp/src/modules/consolidation_report_approval_status.rs::ConsolidationReportApprovalStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE erp.consolidation_reports
    ADD CONSTRAINT ck_consolidation_reports_approval_status_sc
    CHECK (approval_status IN ('draft', 'pending', 'approved', 'rejected', 'cancelled')) NOT VALID;
-- ALTER TABLE erp.consolidation_reports VALIDATE CONSTRAINT ck_consolidation_reports_approval_status_sc;

-- finance.reconciliation_item_snapshots.match_status  ← pg-enum（match_status）  -- ✅ 已落地（20261202000016）
--   证据类型：库内枚举
ALTER TABLE finance.reconciliation_item_snapshots
    ADD CONSTRAINT ck_reconciliation_item_snapshots_match_status_sc
    CHECK (match_status IN ('unmatched', 'matched', 'diff', 'manual')) NOT VALID;
-- ALTER TABLE finance.reconciliation_item_snapshots VALIDATE CONSTRAINT ck_reconciliation_item_snapshots_match_status_sc;

-- hrm.leave_records.approval_status  ← svc/hrm/src/modules/leave_status.rs::LeaveApprovalStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE hrm.leave_records
    ADD CONSTRAINT ck_leave_records_approval_status_sc
    CHECK (approval_status IN ('pending', 'approved', 'rejected')) NOT VALID;
-- ALTER TABLE hrm.leave_records VALIDATE CONSTRAINT ck_leave_records_approval_status_sc;

-- hrm.training_records.attendance_status  ← svc/hrm/src/modules/training_attendance_status.rs::TrainingAttendanceStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE hrm.training_records
    ADD CONSTRAINT ck_training_records_attendance_status_sc
    CHECK (attendance_status IN ('registered', 'attended')) NOT VALID;
-- ALTER TABLE hrm.training_records VALIDATE CONSTRAINT ck_training_records_attendance_status_sc;

-- hrm.training_records.completion_status  ← svc/hrm/src/modules/training_completion_status.rs::TrainingCompletionStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE hrm.training_records
    ADD CONSTRAINT ck_training_records_completion_status_sc
    CHECK (completion_status IN ('in_progress', 'completed', 'failed')) NOT VALID;
-- ALTER TABLE hrm.training_records VALIDATE CONSTRAINT ck_training_records_completion_status_sc;

-- rd.bugs.status  ← svc/rd/src/modules/bug_status.rs::BugStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE rd.bugs
    ADD CONSTRAINT ck_bugs_status_sc
    CHECK (status IN ('open', 'in_progress', 'resolved', 'closed')) NOT VALID;
-- ALTER TABLE rd.bugs VALIDATE CONSTRAINT ck_bugs_status_sc;

-- scm.purchase_requisitions.approval_status  ← svc/scm/src/modules/purchase_requisition_approval_status.rs::PurchaseRequisitionApprovalStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE scm.purchase_requisitions
    ADD CONSTRAINT ck_purchase_requisitions_approval_status_sc
    CHECK (approval_status IN ('pending', 'approved', 'rejected')) NOT VALID;
-- ALTER TABLE scm.purchase_requisitions VALIDATE CONSTRAINT ck_purchase_requisitions_approval_status_sc;

-- scm.supplier_admissions.approval_status  ← svc/scm/src/modules/supplier_admission_approval_status.rs::SupplierAdmissionApprovalStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE scm.supplier_admissions
    ADD CONSTRAINT ck_supplier_admissions_approval_status_sc
    CHECK (approval_status IN ('pending', 'approved', 'rejected')) NOT VALID;
-- ALTER TABLE scm.supplier_admissions VALIDATE CONSTRAINT ck_supplier_admissions_approval_status_sc;

-- wms.discrepancy_records.adjustment_status  ← svc/wms/src/modules/discrepancy_status.rs::DiscrepancyStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE wms.discrepancy_records
    ADD CONSTRAINT ck_discrepancy_records_adjustment_status_sc
    CHECK (adjustment_status IN ('pending', 'approved', 'rejected', 'completed')) NOT VALID;
-- ALTER TABLE wms.discrepancy_records VALIDATE CONSTRAINT ck_discrepancy_records_adjustment_status_sc;

-- wms.outbound_orders.packing_status  ← svc/wms/src/modules/outbound_execution_status.rs::OutboundExecutionStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE wms.outbound_orders
    ADD CONSTRAINT ck_outbound_orders_packing_status_sc
    CHECK (packing_status IN ('pending', 'in_progress', 'completed')) NOT VALID;
-- ALTER TABLE wms.outbound_orders VALIDATE CONSTRAINT ck_outbound_orders_packing_status_sc;

-- wms.outbound_orders.picking_status  ← svc/wms/src/modules/outbound_execution_status.rs::OutboundExecutionStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE wms.outbound_orders
    ADD CONSTRAINT ck_outbound_orders_picking_status_sc
    CHECK (picking_status IN ('pending', 'in_progress', 'completed')) NOT VALID;
-- ALTER TABLE wms.outbound_orders VALIDATE CONSTRAINT ck_outbound_orders_picking_status_sc;

-- wms.outbound_orders.shipping_status  ← svc/wms/src/modules/outbound_execution_status.rs::OutboundExecutionStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE wms.outbound_orders
    ADD CONSTRAINT ck_outbound_orders_shipping_status_sc
    CHECK (shipping_status IN ('pending', 'in_progress', 'completed')) NOT VALID;
-- ALTER TABLE wms.outbound_orders VALIDATE CONSTRAINT ck_outbound_orders_shipping_status_sc;

-- wms.stock_take_items.adjustment_status  ← svc/wms/src/modules/stock_take_adjustment_status.rs::StockTakeAdjustmentStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE wms.stock_take_items
    ADD CONSTRAINT ck_stock_take_items_adjustment_status_sc
    CHECK (adjustment_status IN ('pending', 'completed')) NOT VALID;
-- ALTER TABLE wms.stock_take_items VALIDATE CONSTRAINT ck_stock_take_items_adjustment_status_sc;

-- wms.stock_takes.adjustment_status  ← svc/wms/src/modules/stock_take_adjustment_status.rs::StockTakeAdjustmentStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
ALTER TABLE wms.stock_takes
    ADD CONSTRAINT ck_stock_takes_adjustment_status_sc
    CHECK (adjustment_status IN ('pending', 'completed')) NOT VALID;
-- ALTER TABLE wms.stock_takes VALIDATE CONSTRAINT ck_stock_takes_adjustment_status_sc;

-- ======================================================================
-- C 级 · 单源线索，需业务复核（11 列）
-- ======================================================================

-- bi.report_schedules.status  ← docs/database/analytics-integration-status-check-candidates-2026-11-22.sql  -- ✅ 已落地（20261202000022）
--   证据类型：历史草案
ALTER TABLE bi.report_schedules
    ADD CONSTRAINT ck_report_schedules_status_sc
    CHECK (status IN ('active', 'paused', 'completed', 'failed')) NOT VALID;
-- ALTER TABLE bi.report_schedules VALIDATE CONSTRAINT ck_report_schedules_status_sc;

-- finance.finance_v55_reconciliation_results.match_status  ← pg-enum（match_status）  -- ✅ 已落地（20261202000020）
--   证据类型：库内枚举
ALTER TABLE finance.finance_v55_reconciliation_results
    ADD CONSTRAINT ck_finance_v55_reconciliation_results_match_status_sc
    CHECK (match_status IN ('unmatched', 'matched', 'diff', 'manual')) NOT VALID;
-- ALTER TABLE finance.finance_v55_reconciliation_results VALIDATE CONSTRAINT ck_finance_v55_reconciliation_results_match_status_sc;

-- gis.locations.status  ← svc/wms/src/modules/location_status.rs:15::LocationStatus  -- ✅ 已落地（20261202000017）
--   证据类型：模块常量
ALTER TABLE gis.locations
    ADD CONSTRAINT ck_locations_status_sc
    CHECK (status IN ('available', 'partial', 'full', 'inactive')) NOT VALID;
-- ALTER TABLE gis.locations VALIDATE CONSTRAINT ck_locations_status_sc;

-- integration.erp_connections.last_sync_status  ← docs/database/erp-sync-connection-status-check-candidates-2026-11-22.sql  -- ✅ 已落地（20261202000022）
--   证据类型：历史草案
ALTER TABLE integration.erp_connections
    ADD CONSTRAINT ck_erp_connections_last_sync_status_sc
    CHECK (last_sync_status IN ('running', 'success', 'failed')) NOT VALID;
-- ALTER TABLE integration.erp_connections VALIDATE CONSTRAINT ck_erp_connections_last_sync_status_sc;

-- integration.external_erp_staging.process_status  ← pg col_description  -- ✅ 已落地（20261202000022）
--   证据类型：库列注释
ALTER TABLE integration.external_erp_staging
    ADD CONSTRAINT ck_external_erp_staging_process_status_sc
    CHECK (process_status IN ('pending', 'processing', 'success', 'failed')) NOT VALID;
-- ALTER TABLE integration.external_erp_staging VALIDATE CONSTRAINT ck_external_erp_staging_process_status_sc;

-- rd.builds.status  ← apps/web/src/schemas/rd/build.ts#STATUS_COLOR_MAP + apps/web/src/schemas/rd/build.ts#STATUS_LABEL_MAP  -- ✅ 已落地（20261202000022）
--   证据类型：前端表
ALTER TABLE rd.builds
    ADD CONSTRAINT ck_builds_status_sc
    CHECK (status IN ('failed', 'pending', 'running', 'success')) NOT VALID;
-- ALTER TABLE rd.builds VALIDATE CONSTRAINT ck_builds_status_sc;

-- wms.batches.quality_status  ← docs/database/wms-batch-status-check-candidates-2026-11-22.sql  -- ✅ 已落地（20261202000022）
--   证据类型：历史草案
ALTER TABLE wms.batches
    ADD CONSTRAINT ck_batches_quality_status_sc
    CHECK (quality_status IN ('pending', 'inspecting', 'qualified', 'unqualified')) NOT VALID;
-- ALTER TABLE wms.batches VALIDATE CONSTRAINT ck_batches_quality_status_sc;

-- wms.inventory.quality_status  ← svc/wms/src/modules/inventory_quality_status.rs:11::InventoryQualityStatus  -- ✅ 已落地（20261202000017）
--   证据类型：模块常量
ALTER TABLE wms.inventory
    ADD CONSTRAINT ck_inventory_quality_status_sc
    CHECK (quality_status IN ('qualified', 'unqualified', 'pending')) NOT VALID;
-- ALTER TABLE wms.inventory VALIDATE CONSTRAINT ck_inventory_quality_status_sc;

-- wms.serial_numbers.quality_status  ← docs/database/wms-serial-number-status-check-candidates-2026-11-22.sql  -- ✅ 已落地（20261202000022）
--   证据类型：历史草案
ALTER TABLE wms.serial_numbers
    ADD CONSTRAINT ck_serial_numbers_quality_status_sc
    CHECK (quality_status IN ('pending', 'inspecting', 'qualified', 'unqualified')) NOT VALID;
-- ALTER TABLE wms.serial_numbers VALIDATE CONSTRAINT ck_serial_numbers_quality_status_sc;

-- wms.stock_take_items.quality_status  ← svc/wms/src/modules/stock_take_item_quality_status.rs:11::StockTakeItemQualityStatus  -- ✅ 已落地（20261202000017）
--   证据类型：模块常量
ALTER TABLE wms.stock_take_items
    ADD CONSTRAINT ck_stock_take_items_quality_status_sc
    CHECK (quality_status IN ('qualified', 'unqualified', 'pending')) NOT VALID;
-- ALTER TABLE wms.stock_take_items VALIDATE CONSTRAINT ck_stock_take_items_quality_status_sc;

-- wms.stock_takes.approval_status  ← docs/database/wms-stock-take-status-check-candidates-2026-11-22.sql  -- ✅ 已落地（20261202000022）
--   证据类型：历史草案
ALTER TABLE wms.stock_takes
    ADD CONSTRAINT ck_stock_takes_approval_status_sc
    CHECK (approval_status IN ('pending', 'approved', 'rejected')) NOT VALID;
-- ALTER TABLE wms.stock_takes VALIDATE CONSTRAINT ck_stock_takes_approval_status_sc;

-- ======================================================================
-- D 级 · 值在枚举 DB_VALUES 里，只是没进库（2 列）
-- ======================================================================

-- hrm.salary_adjustments.approval_status  ← svc/hrm/src/modules/salary_adjustment_status.rs::DB_VALUES  -- ✅ 已落地（20261202000017）
--   证据类型：模块常量
ALTER TABLE hrm.salary_adjustments
    ADD CONSTRAINT ck_salary_adjustments_approval_status_sc
    CHECK (approval_status IN ('pending', 'approved', 'rejected')) NOT VALID;
-- ALTER TABLE hrm.salary_adjustments VALIDATE CONSTRAINT ck_salary_adjustments_approval_status_sc;

-- lims.inspection_records.status  ← svc/mes/src/modules/equipment_inspection_record_status.rs::DB_VALUES  -- ✅ 已落地（20261202000017）
--   证据类型：模块常量
ALTER TABLE lims.inspection_records
    ADD CONSTRAINT ck_inspection_records_status_sc
    CHECK (status IN ('completed', 'needs_repair')) NOT VALID;
-- ALTER TABLE lims.inspection_records VALIDATE CONSTRAINT ck_inspection_records_status_sc;

-- ======================================================================
-- S 级 · 继承 / 流转边 / 库内枚举（9 列）
-- ======================================================================

-- wms.outbound_order_items.packing_status  ← 同主体词的表 outbound_orders 已确认词表（来源 evidence）  -- ✅ 已落地（20261202000019）
--   证据类型：其他
ALTER TABLE wms.outbound_order_items
    ADD CONSTRAINT ck_outbound_order_items_packing_status_sc
    CHECK (packing_status IN ('completed', 'in_progress', 'pending')) NOT VALID;
-- ALTER TABLE wms.outbound_order_items VALIDATE CONSTRAINT ck_outbound_order_items_packing_status_sc;

-- wms.outbound_order_items.picking_status  ← 同主体词的表 outbound_orders 已确认词表（来源 evidence）  -- ✅ 已落地（20261202000019）
--   证据类型：其他
ALTER TABLE wms.outbound_order_items
    ADD CONSTRAINT ck_outbound_order_items_picking_status_sc
    CHECK (picking_status IN ('completed', 'in_progress', 'pending')) NOT VALID;
-- ALTER TABLE wms.outbound_order_items VALIDATE CONSTRAINT ck_outbound_order_items_picking_status_sc;

-- bi.analytics_comparison_analyses.status  ← status-flow-closure（生产写读闭合，analytics）  -- ✅ 已落地（20261202000018）
--   证据类型：写读闭合
ALTER TABLE bi.analytics_comparison_analyses
    ADD CONSTRAINT ck_analytics_comparison_analyses_status_sc
    CHECK (status IN ('completed', 'draft', 'failed', 'running')) NOT VALID;
-- ALTER TABLE bi.analytics_comparison_analyses VALIDATE CONSTRAINT ck_analytics_comparison_analyses_status_sc;

-- communication.core_notification_deliveries.status  ← status-flow-closure（生产写读闭合，communication）  -- ✅ 已落地（20261202000018）
--   证据类型：写读闭合
ALTER TABLE communication.core_notification_deliveries
    ADD CONSTRAINT ck_core_notification_deliveries_status_sc
    CHECK (status IN ('failed', 'pending')) NOT VALID;
-- ALTER TABLE communication.core_notification_deliveries VALIDATE CONSTRAINT ck_core_notification_deliveries_status_sc;

-- communication.core_notification_subscriptions.status  ← status-flow-closure（生产写读闭合，communication）  -- ✅ 已落地（20261202000018）
--   证据类型：写读闭合
ALTER TABLE communication.core_notification_subscriptions
    ADD CONSTRAINT ck_core_notification_subscriptions_status_sc
    CHECK (status IN ('active', 'paused')) NOT VALID;
-- ALTER TABLE communication.core_notification_subscriptions VALIDATE CONSTRAINT ck_core_notification_subscriptions_status_sc;

-- lims.qa_lims_pt_plans.status  ← status-flow-closure（生产写读闭合，lims）  -- ✅ 已落地（20261202000018）
--   证据类型：写读闭合
ALTER TABLE lims.qa_lims_pt_plans
    ADD CONSTRAINT ck_qa_lims_pt_plans_status_sc
    CHECK (status IN ('evaluated', 'planning', 'sample_received', 'testing')) NOT VALID;
-- ALTER TABLE lims.qa_lims_pt_plans VALIDATE CONSTRAINT ck_qa_lims_pt_plans_status_sc;

-- lims.qa_lims_rfid_tags.status  ← status-flow-closure（生产写读闭合，lims）  -- ✅ 已落地（20261202000018）
--   证据类型：写读闭合
ALTER TABLE lims.qa_lims_rfid_tags
    ADD CONSTRAINT ck_qa_lims_rfid_tags_status_sc
    CHECK (status IN ('assigned', 'unused')) NOT VALID;
-- ALTER TABLE lims.qa_lims_rfid_tags VALIDATE CONSTRAINT ck_qa_lims_rfid_tags_status_sc;

-- wms.inbound_order_items.quality_status  ← status-flow-closure（生产写读闭合，wms）  -- ✅ 已落地（20261202000024）
--   证据类型：写读闭合
ALTER TABLE wms.inbound_order_items
    ADD CONSTRAINT ck_inbound_order_items_quality_status_sc
    CHECK (quality_status IN ('pending', 'qualified')) NOT VALID;
-- ALTER TABLE wms.inbound_order_items VALIDATE CONSTRAINT ck_inbound_order_items_quality_status_sc;

-- public.approvals.status  ← pg-enum（approval_status）  -- ✅ 已落地（20261202000020）
--   证据类型：库内枚举
ALTER TABLE public.approvals
    ADD CONSTRAINT ck_approvals_status_sc
    CHECK (status IN ('pending', 'approved', 'rejected', 'cancelled')) NOT VALID;
-- ALTER TABLE public.approvals VALIDATE CONSTRAINT ck_approvals_status_sc;
