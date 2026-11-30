# 状态 CHECK 约束候选清单（2026-11-30）

来自 `status-evidence` 的 A/C/D 三级与 `status-sibling-vocabulary` 的 S 级，共 41 列。其中 **20 列已落地**（`20261202000016`, `20261202000017`，空表上 NOT VALID + VALIDATE），剩余 21 列待签字。草稿在 `migrations_deferred/20261203000001_status_check_candidates.sql`。

确认方式：对每一行回答「代码现在的这几个值，就是业务要的吗」。同意就在清单上打勾，有异议直接写出正确值集——不需要重新描述业务，只要纠偏。

## A 级 · 可直接点头（15 列）

模块头声明「该列唯一值源」，且归属服务的写入 SQL 里没有词表外字面量（已机械校验）。

| # | 列 | 候选值集 | 证据类型 | 依据 | 确认 |
| --- | --- | --- | --- | --- | --- |
| 1 | `core.knowledge_documents.status` | `pending`, `processing`, `ready`, `failed` | 模块常量 | `svc/ai/src/modules/ai_knowledge/document_status.rs::KnowledgeDocumentStatus` | ✅ 20261202000016 |
| 2 | `erp.consolidation_reports.approval_status` | `draft`, `pending`, `approved`, `rejected`, `cancelled` | 模块常量 | `svc/erp/src/modules/consolidation_report_approval_status.rs::ConsolidationReportApprovalStatus` | ✅ 20261202000016 |
| 3 | `finance.reconciliation_item_snapshots.match_status` | `unmatched`, `matched`, `diff`, `manual` | 模块常量 | `svc/finance/src/modules/settlement_center_status.rs::SnapshotMatchStatus` | ✅ 20261202000016 |
| 4 | `hrm.leave_records.approval_status` | `pending`, `approved`, `rejected` | 模块常量 | `svc/hrm/src/modules/leave_status.rs::LeaveApprovalStatus` | ✅ 20261202000016 |
| 5 | `hrm.training_records.attendance_status` | `registered`, `attended` | 模块常量 | `svc/hrm/src/modules/training_attendance_status.rs::TrainingAttendanceStatus` | ✅ 20261202000016 |
| 6 | `hrm.training_records.completion_status` | `in_progress`, `completed`, `failed` | 模块常量 | `svc/hrm/src/modules/training_completion_status.rs::TrainingCompletionStatus` | ✅ 20261202000016 |
| 7 | `rd.bugs.status` | `open`, `in_progress`, `resolved`, `closed` | 模块常量 | `svc/rd/src/modules/bug_status.rs::BugStatus` | ✅ 20261202000016 |
| 8 | `scm.purchase_requisitions.approval_status` | `pending`, `approved`, `rejected` | 模块常量 | `svc/scm/src/modules/purchase_requisition_approval_status.rs::PurchaseRequisitionApprovalStatus` | ✅ 20261202000016 |
| 9 | `scm.supplier_admissions.approval_status` | `pending`, `approved`, `rejected` | 模块常量 | `svc/scm/src/modules/supplier_admission_approval_status.rs::SupplierAdmissionApprovalStatus` | ✅ 20261202000016 |
| 10 | `wms.discrepancy_records.adjustment_status` | `pending`, `approved`, `rejected`, `completed` | 模块常量 | `svc/wms/src/modules/discrepancy_status.rs::DiscrepancyStatus` | ✅ 20261202000016 |
| 11 | `wms.outbound_orders.packing_status` | `pending`, `in_progress`, `completed` | 模块常量 | `svc/wms/src/modules/outbound_execution_status.rs::OutboundExecutionStatus` | ✅ 20261202000016 |
| 12 | `wms.outbound_orders.picking_status` | `pending`, `in_progress`, `completed` | 模块常量 | `svc/wms/src/modules/outbound_execution_status.rs::OutboundExecutionStatus` | ✅ 20261202000016 |
| 13 | `wms.outbound_orders.shipping_status` | `pending`, `in_progress`, `completed` | 模块常量 | `svc/wms/src/modules/outbound_execution_status.rs::OutboundExecutionStatus` | ✅ 20261202000016 |
| 14 | `wms.stock_take_items.adjustment_status` | `pending`, `completed` | 模块常量 | `svc/wms/src/modules/stock_take_adjustment_status.rs::StockTakeAdjustmentStatus` | ✅ 20261202000016 |
| 15 | `wms.stock_takes.adjustment_status` | `pending`, `completed` | 模块常量 | `svc/wms/src/modules/stock_take_adjustment_status.rs::StockTakeAdjustmentStatus` | ✅ 20261202000016 |

## C 级 · 单源线索（11 列）

只有一个来源给出值集，没有第二个来源交叉验证。业务确认时请多看一眼是否有遗漏值。

| # | 列 | 候选值集 | 证据类型 | 依据 | 确认 |
| --- | --- | --- | --- | --- | --- |
| 1 | `bi.report_schedules.status` | `active`, `paused`, `completed`, `failed` | 历史草案 | `docs/database/analytics-integration-status-check-candidates-2026-11-22.sql` | ☐ |
| 2 | `finance.finance_v55_reconciliation_results.match_status` | `unmatched`, `matched`, `diff`, `manual` | Rust 枚举 | `svc/finance/src/models/mod.rs:1474::MatchStatus` | ☐ |
| 3 | `gis.locations.status` | `available`, `partial`, `full`, `inactive` | 模块常量 | `svc/wms/src/modules/location_status.rs:15::LocationStatus` | ✅ 20261202000017 |
| 4 | `integration.erp_connections.last_sync_status` | `running`, `success`, `failed` | 历史草案 | `docs/database/erp-sync-connection-status-check-candidates-2026-11-22.sql` | ☐ |
| 5 | `integration.external_erp_staging.process_status` | `pending`, `processing`, `success`, `failed` | 库列注释 | `pg col_description` | ☐ |
| 6 | `rd.builds.status` | `failed`, `pending`, `running`, `success` | 前端表 | `apps/web/src/schemas/rd/build.ts#STATUS_COLOR_MAP + apps/web/src/schemas/rd/build.ts#STATUS_LABEL_MAP` | ☐ |
| 7 | `wms.batches.quality_status` | `pending`, `inspecting`, `qualified`, `unqualified` | 历史草案 | `docs/database/wms-batch-status-check-candidates-2026-11-22.sql` | ☐ |
| 8 | `wms.inventory.quality_status` | `qualified`, `unqualified`, `pending` | 模块常量 | `svc/wms/src/modules/inventory_quality_status.rs:11::InventoryQualityStatus` | ✅ 20261202000017 |
| 9 | `wms.serial_numbers.quality_status` | `pending`, `inspecting`, `qualified`, `unqualified` | 历史草案 | `docs/database/wms-serial-number-status-check-candidates-2026-11-22.sql` | ☐ |
| 10 | `wms.stock_take_items.quality_status` | `qualified`, `unqualified`, `pending` | 模块常量 | `svc/wms/src/modules/stock_take_item_quality_status.rs:11::StockTakeItemQualityStatus` | ✅ 20261202000017 |
| 11 | `wms.stock_takes.approval_status` | `pending`, `approved`, `rejected` | 历史草案 | `docs/database/wms-stock-take-status-check-candidates-2026-11-22.sql` | ☐ |

## D 级 · 枚举已定值（2 列）

这些列的值在 `*_status.rs` 的 `DB_VALUES` 里写死了，SQL 只是没写死。

| # | 列 | 候选值集 | 证据类型 | 依据 | 确认 |
| --- | --- | --- | --- | --- | --- |
| 1 | `hrm.salary_adjustments.approval_status` | `pending`, `approved`, `rejected` | 模块常量 | `svc/hrm/src/modules/salary_adjustment_status.rs::DB_VALUES` | ✅ 20261202000017 |
| 2 | `lims.inspection_records.status` | `completed`, `needs_repair` | 模块常量 | `svc/mes/src/modules/equipment_inspection_record_status.rs::DB_VALUES` | ✅ 20261202000017 |

## S 级 · 继承或流转边（13 列）

值集来自三条路：外键父表同名列的既有词表、同主体词已确认的词表、流转设计里已抽出的迁移边。都是代码侧依据，但都是「推出来的」，确认时要核对业务语义是否真的一致。

| # | 列 | 候选值集 | 证据类型 | 依据 | 确认 |
| --- | --- | --- | --- | --- | --- |
| 1 | `bi.analytics_comparison_analyses.status` | `completed`, `draft`, `failed`, `running` | 其他 | `流转设计里已抽出 3 条迁移边（run_comparison），值集 4 个` | ☐ |
| 2 | `communication.core_notification_subscriptions.status` | `active`, `paused` | 其他 | `流转设计里已抽出 2 条迁移边（pause_subscription, resume_subscription），值集 2 个` | ☐ |
| 3 | `core.core_plugin_instances.runtime_status` | `offline`, `running`, `stopped` | 其他 | `流转设计里已抽出 6 条迁移边（evaluate_stale_plugin_heartbeats, main, register_plugin），值集 3 个` | ☐ |
| 4 | `lims.qa_lims_rfid_tags.status` | `assigned`, `unused` | 其他 | `流转设计里已抽出 2 条迁移边（assign_rfid_tag, unassign_rfid_tag），值集 2 个` | ☐ |
| 5 | `mes.equipment_inspection_records.overall_status` | `abnormal`, `normal` | 其他 | `流转设计里已抽出 1 条迁移边（test_equipment_inspection_record_crud），值集 2 个` | ☐ |
| 6 | `mes.quality_records.quality_status` | `fail`, `pass` | 其他 | `流转设计里已抽出 1 条迁移边（test_quality_record_crud），值集 2 个` | ☐ |
| 7 | `wms.outbound_order_items.packing_status` | `completed`, `in_progress`, `pending` | 其他 | `同主体词的表 outbound_orders 已确认词表（来源 evidence）` | ☐ |
| 8 | `wms.outbound_order_items.picking_status` | `completed`, `in_progress`, `pending` | 其他 | `同主体词的表 outbound_orders 已确认词表（来源 evidence）` | ☐ |
| 9 | `bi.reports.status` | `draft`, `published` | 其他 | `流转设计里已抽出 1 条迁移边（test_report_crud），值集 2 个` | ☐ |
| 10 | `lims.inspection_tasks.status` | `completed`, `in_progress`, `pending` | 其他 | `流转设计里已抽出 2 条迁移边（test_inspection_task_crud），值集 3 个` | ☐ |
| 11 | `lims.instruments.status` | `active`, `archived` | 其他 | `流转设计里已抽出 1 条迁移边（test_instrument_crud），值集 2 个` | ☐ |
| 12 | `lims.qa_lab_instruments.status` | `calibrated`, `normal` | 其他 | `流转设计里已抽出 1 条迁移边（calibrate），值集 2 个` | ☐ |
| 13 | `lims.qa_lims_pt_plans.status` | `evaluated`, `planning`, `sample_received`, `testing` | 其他 | `流转设计里已抽出 3 条迁移边（evaluate_result, receive_sample, submit_result），值集 4 个` | ☐ |

## 证据自相矛盾（1 列，不进候选）

同一列在前端多个文件里的常量互不包含，并集是两个页面都不认的第三种集合。这类列先生成不出闸门——先把页面统一，再回来看值集。

| # | 列 | 并集（不可用） | 冲突来源 |
| --- | --- | --- | --- |
| 1 | `rd.deploys.status` | `active`, `archived`, `failed`, `inactive`, `pending`, `running`, `success` | `apps/web/src/schemas/rd/deploy.ts#STATUS_COLOR_MAP + apps/web/src/schemas/rd/deploy.ts#STATUS_LABEL_MAP + apps/web/src/schemas/rd/release.ts#DEPLOY_STATUS_COLOR_MAP` |

## 证据类型说明

- **模块常量**：`*_status.rs` 里的 `DB_VALUES`，代码写死的唯一值源。A/B 批已落地的全是这一类。
- **历史草案**：`docs/database/*-check-candidates-2026-11-22.sql`，上一轮的设计目标，未实施。照抄前必须复核前提——这些草案假设的旧约束（如 `ck_batches_status_standard`）现在库里已不存在。
- **前端表**：`STATUS_COLOR_MAP` / `STATUS_LABEL_MAP`，页面只对认识的键配色，未知值降级 `default` 而不报错，因此它证明「页面见过这些值」，不证明「只有这些值」。
- **库列注释 / Rust 枚举**：单点信息，无第二来源交叉。

## 复跑

```bash
python3 scripts/gen-status-check-candidates.py --write
python3 scripts/gen-status-check-candidates.py --check
```

`--check` 比对生成结果与已存文件，evidence json 变了而草稿没跟着变就 FAIL。
