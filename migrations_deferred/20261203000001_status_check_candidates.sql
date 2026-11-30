-- 候选迁移（未应用）：no_evidence 列的状态 CHECK 约束
-- 生成：python3 scripts/gen-status-check-candidates.py --write
-- 依据：docs/database/status-evidence-2026-11-30.json（A 级 15 / C 级 11）
-- 其中 20 列已落地（20261202000016, 20261202000017），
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

-- finance.reconciliation_item_snapshots.match_status  ← svc/finance/src/modules/settlement_center_status.rs::SnapshotMatchStatus  -- ✅ 已落地（20261202000016）
--   证据类型：模块常量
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

-- bi.report_schedules.status  ← docs/database/analytics-integration-status-check-candidates-2026-11-22.sql
--   证据类型：历史草案
ALTER TABLE bi.report_schedules
    ADD CONSTRAINT ck_report_schedules_status_sc
    CHECK (status IN ('active', 'paused', 'completed', 'failed')) NOT VALID;
-- ALTER TABLE bi.report_schedules VALIDATE CONSTRAINT ck_report_schedules_status_sc;

-- finance.finance_v55_reconciliation_results.match_status  ← svc/finance/src/models/mod.rs:1474::MatchStatus
--   证据类型：Rust 枚举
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

-- integration.erp_connections.last_sync_status  ← docs/database/erp-sync-connection-status-check-candidates-2026-11-22.sql
--   证据类型：历史草案
ALTER TABLE integration.erp_connections
    ADD CONSTRAINT ck_erp_connections_last_sync_status_sc
    CHECK (last_sync_status IN ('running', 'success', 'failed')) NOT VALID;
-- ALTER TABLE integration.erp_connections VALIDATE CONSTRAINT ck_erp_connections_last_sync_status_sc;

-- integration.external_erp_staging.process_status  ← pg col_description
--   证据类型：库列注释
ALTER TABLE integration.external_erp_staging
    ADD CONSTRAINT ck_external_erp_staging_process_status_sc
    CHECK (process_status IN ('pending', 'processing', 'success', 'failed')) NOT VALID;
-- ALTER TABLE integration.external_erp_staging VALIDATE CONSTRAINT ck_external_erp_staging_process_status_sc;

-- rd.builds.status  ← apps/web/src/schemas/rd/build.ts#STATUS_COLOR_MAP + apps/web/src/schemas/rd/build.ts#STATUS_LABEL_MAP
--   证据类型：前端表
ALTER TABLE rd.builds
    ADD CONSTRAINT ck_builds_status_sc
    CHECK (status IN ('failed', 'pending', 'running', 'success')) NOT VALID;
-- ALTER TABLE rd.builds VALIDATE CONSTRAINT ck_builds_status_sc;

-- wms.batches.quality_status  ← docs/database/wms-batch-status-check-candidates-2026-11-22.sql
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

-- wms.serial_numbers.quality_status  ← docs/database/wms-serial-number-status-check-candidates-2026-11-22.sql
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

-- wms.stock_takes.approval_status  ← docs/database/wms-stock-take-status-check-candidates-2026-11-22.sql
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
-- S 级 · 同主体/外键继承或流转边（第六轮补证）（13 列）
-- ======================================================================

-- bi.analytics_comparison_analyses.status  ← 流转设计里已抽出 3 条迁移边（run_comparison），值集 4 个
--   证据类型：其他
ALTER TABLE bi.analytics_comparison_analyses
    ADD CONSTRAINT ck_analytics_comparison_analyses_status_sc
    CHECK (status IN ('completed', 'draft', 'failed', 'running')) NOT VALID;
-- ALTER TABLE bi.analytics_comparison_analyses VALIDATE CONSTRAINT ck_analytics_comparison_analyses_status_sc;

-- communication.core_notification_subscriptions.status  ← 流转设计里已抽出 2 条迁移边（pause_subscription, resume_subscription），值集 2 个
--   证据类型：其他
ALTER TABLE communication.core_notification_subscriptions
    ADD CONSTRAINT ck_core_notification_subscriptions_status_sc
    CHECK (status IN ('active', 'paused')) NOT VALID;
-- ALTER TABLE communication.core_notification_subscriptions VALIDATE CONSTRAINT ck_core_notification_subscriptions_status_sc;

-- core.core_plugin_instances.runtime_status  ← 流转设计里已抽出 6 条迁移边（evaluate_stale_plugin_heartbeats, main, register_plugin），值集 3 个
--   证据类型：其他
ALTER TABLE core.core_plugin_instances
    ADD CONSTRAINT ck_core_plugin_instances_runtime_status_sc
    CHECK (runtime_status IN ('offline', 'running', 'stopped')) NOT VALID;
-- ALTER TABLE core.core_plugin_instances VALIDATE CONSTRAINT ck_core_plugin_instances_runtime_status_sc;

-- lims.qa_lims_rfid_tags.status  ← 流转设计里已抽出 2 条迁移边（assign_rfid_tag, unassign_rfid_tag），值集 2 个
--   证据类型：其他
ALTER TABLE lims.qa_lims_rfid_tags
    ADD CONSTRAINT ck_qa_lims_rfid_tags_status_sc
    CHECK (status IN ('assigned', 'unused')) NOT VALID;
-- ALTER TABLE lims.qa_lims_rfid_tags VALIDATE CONSTRAINT ck_qa_lims_rfid_tags_status_sc;

-- mes.equipment_inspection_records.overall_status  ← 流转设计里已抽出 1 条迁移边（test_equipment_inspection_record_crud），值集 2 个
--   证据类型：其他
ALTER TABLE mes.equipment_inspection_records
    ADD CONSTRAINT ck_equipment_inspection_records_overall_status_sc
    CHECK (overall_status IN ('abnormal', 'normal')) NOT VALID;
-- ALTER TABLE mes.equipment_inspection_records VALIDATE CONSTRAINT ck_equipment_inspection_records_overall_status_sc;

-- mes.quality_records.quality_status  ← 流转设计里已抽出 1 条迁移边（test_quality_record_crud），值集 2 个
--   证据类型：其他
ALTER TABLE mes.quality_records
    ADD CONSTRAINT ck_quality_records_quality_status_sc
    CHECK (quality_status IN ('fail', 'pass')) NOT VALID;
-- ALTER TABLE mes.quality_records VALIDATE CONSTRAINT ck_quality_records_quality_status_sc;

-- wms.outbound_order_items.packing_status  ← 同主体词的表 outbound_orders 已确认词表（来源 evidence）
--   证据类型：其他
ALTER TABLE wms.outbound_order_items
    ADD CONSTRAINT ck_outbound_order_items_packing_status_sc
    CHECK (packing_status IN ('completed', 'in_progress', 'pending')) NOT VALID;
-- ALTER TABLE wms.outbound_order_items VALIDATE CONSTRAINT ck_outbound_order_items_packing_status_sc;

-- wms.outbound_order_items.picking_status  ← 同主体词的表 outbound_orders 已确认词表（来源 evidence）
--   证据类型：其他
ALTER TABLE wms.outbound_order_items
    ADD CONSTRAINT ck_outbound_order_items_picking_status_sc
    CHECK (picking_status IN ('completed', 'in_progress', 'pending')) NOT VALID;
-- ALTER TABLE wms.outbound_order_items VALIDATE CONSTRAINT ck_outbound_order_items_picking_status_sc;

-- bi.reports.status  ← 流转设计里已抽出 1 条迁移边（test_report_crud），值集 2 个
--   证据类型：其他
ALTER TABLE bi.reports
    ADD CONSTRAINT ck_reports_status_sc
    CHECK (status IN ('draft', 'published')) NOT VALID;
-- ALTER TABLE bi.reports VALIDATE CONSTRAINT ck_reports_status_sc;

-- lims.inspection_tasks.status  ← 流转设计里已抽出 2 条迁移边（test_inspection_task_crud），值集 3 个
--   证据类型：其他
ALTER TABLE lims.inspection_tasks
    ADD CONSTRAINT ck_inspection_tasks_status_sc
    CHECK (status IN ('completed', 'in_progress', 'pending')) NOT VALID;
-- ALTER TABLE lims.inspection_tasks VALIDATE CONSTRAINT ck_inspection_tasks_status_sc;

-- lims.instruments.status  ← 流转设计里已抽出 1 条迁移边（test_instrument_crud），值集 2 个
--   证据类型：其他
ALTER TABLE lims.instruments
    ADD CONSTRAINT ck_instruments_status_sc
    CHECK (status IN ('active', 'archived')) NOT VALID;
-- ALTER TABLE lims.instruments VALIDATE CONSTRAINT ck_instruments_status_sc;

-- lims.qa_lab_instruments.status  ← 流转设计里已抽出 1 条迁移边（calibrate），值集 2 个
--   证据类型：其他
ALTER TABLE lims.qa_lab_instruments
    ADD CONSTRAINT ck_qa_lab_instruments_status_sc
    CHECK (status IN ('calibrated', 'normal')) NOT VALID;
-- ALTER TABLE lims.qa_lab_instruments VALIDATE CONSTRAINT ck_qa_lab_instruments_status_sc;

-- lims.qa_lims_pt_plans.status  ← 流转设计里已抽出 3 条迁移边（evaluate_result, receive_sample, submit_result），值集 4 个
--   证据类型：其他
ALTER TABLE lims.qa_lims_pt_plans
    ADD CONSTRAINT ck_qa_lims_pt_plans_status_sc
    CHECK (status IN ('evaluated', 'planning', 'sample_received', 'testing')) NOT VALID;
-- ALTER TABLE lims.qa_lims_pt_plans VALIDATE CONSTRAINT ck_qa_lims_pt_plans_status_sc;
