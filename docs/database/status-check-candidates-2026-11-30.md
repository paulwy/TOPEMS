# 状态 CHECK 约束候选清单（2026-11-30）

来自 `docs/database/status-evidence-2026-11-30.md` 的 A/C 两级，共 27 列。对应草稿 `migrations_deferred/20261203000001_status_check_candidates.sql`，**尚未应用**。

确认方式：对每一行回答「代码现在的这几个值，就是业务要的吗」。同意就在清单上打勾，有异议直接写出正确值集——不需要重新描述业务，只要纠偏。

## A 级 · 可直接点头（13 列）

模块头声明「该列唯一值源」，且归属服务的写入 SQL 里没有词表外字面量（已机械校验）。

| # | 列 | 候选值集 | 依据 | 确认 |
| --- | --- | --- | --- | --- |
| 1 | `core.knowledge_documents.status` | `pending`, `processing`, `ready`, `failed` | `svc/ai/src/modules/ai_knowledge/document_status.rs::KnowledgeDocumentStatus` | ☐ |
| 2 | `erp.consolidation_reports.approval_status` | `draft`, `pending`, `approved`, `rejected`, `cancelled` | `svc/erp/src/modules/consolidation_report_approval_status.rs::ConsolidationReportApprovalStatus` | ☐ |
| 3 | `finance.reconciliation_item_snapshots.match_status` | `unmatched`, `matched`, `diff`, `manual` | `svc/finance/src/modules/settlement_center_status.rs::SnapshotMatchStatus` | ☐ |
| 4 | `hrm.leave_records.approval_status` | `pending`, `approved`, `rejected` | `svc/hrm/src/modules/leave_status.rs::LeaveApprovalStatus` | ☐ |
| 5 | `hrm.training_records.attendance_status` | `registered`, `attended` | `svc/hrm/src/modules/training_attendance_status.rs::TrainingAttendanceStatus` | ☐ |
| 6 | `hrm.training_records.completion_status` | `in_progress`, `completed`, `failed` | `svc/hrm/src/modules/training_completion_status.rs::TrainingCompletionStatus` | ☐ |
| 7 | `rd.bugs.status` | `open`, `in_progress`, `resolved`, `closed` | `svc/rd/src/modules/bug_status.rs::BugStatus` | ☐ |
| 8 | `scm.purchase_requisitions.approval_status` | `pending`, `approved`, `rejected` | `svc/scm/src/modules/purchase_requisition_approval_status.rs::PurchaseRequisitionApprovalStatus` | ☐ |
| 9 | `scm.supplier_admissions.approval_status` | `pending`, `approved`, `rejected` | `svc/scm/src/modules/supplier_admission_approval_status.rs::SupplierAdmissionApprovalStatus` | ☐ |
| 10 | `wms.discrepancy_records.adjustment_status` | `pending`, `approved`, `rejected`, `completed` | `svc/wms/src/modules/discrepancy_status.rs::DiscrepancyStatus` | ☐ |
| 11 | `wms.outbound_orders.picking_status` | `pending`, `in_progress`, `completed` | `svc/wms/src/modules/outbound_execution_status.rs::OutboundExecutionStatus` | ☐ |
| 12 | `wms.stock_take_items.adjustment_status` | `pending`, `completed` | `svc/wms/src/modules/stock_take_adjustment_status.rs::StockTakeAdjustmentStatus` | ☐ |
| 13 | `wms.stock_takes.adjustment_status` | `pending`, `completed` | `svc/wms/src/modules/stock_take_adjustment_status.rs::StockTakeAdjustmentStatus` | ☐ |

## C 级 · 单源线索（12 列）

只有一个来源给出值集，没有第二个来源交叉验证。业务确认时请多看一眼是否有遗漏值。

| # | 列 | 候选值集 | 依据 | 确认 |
| --- | --- | --- | --- | --- |
| 1 | `bi.report_schedules.status` | `active`, `paused`, `completed`, `failed` | `docs/database/analytics-integration-status-check-candidates-2026-11-22.sql` | ☐ |
| 2 | `finance.finance_v55_reconciliation_results.match_status` | `unmatched`, `matched`, `diff`, `manual` | `svc/finance/src/models/mod.rs:1474::MatchStatus` | ☐ |
| 3 | `gis.locations.status` | `available`, `partial`, `full`, `inactive` | `svc/wms/src/modules/location_status.rs:15::LocationStatus` | ☐ |
| 4 | `integration.erp_connections.last_sync_status` | `running`, `success`, `failed` | `docs/database/erp-sync-connection-status-check-candidates-2026-11-22.sql` | ☐ |
| 5 | `integration.external_erp_staging.process_status` | `pending`, `processing`, `success`, `failed` | `pg col_description` | ☐ |
| 6 | `rd.builds.status` | `failed`, `pending`, `running` | `apps/web/src/schemas/rd/build.ts#STATUS_COLOR_MAP` | ☐ |
| 7 | `rd.deploys.status` | `active`, `archived`, `failed`, `inactive`, `pending`, `running` | `apps/web/src/schemas/rd/deploy.ts#STATUS_COLOR_MAP` | ☐ |
| 8 | `wms.batches.quality_status` | `pending`, `inspecting`, `qualified`, `unqualified` | `docs/database/wms-batch-status-check-candidates-2026-11-22.sql` | ☐ |
| 9 | `wms.inventory.quality_status` | `qualified`, `unqualified`, `pending` | `svc/wms/src/modules/inventory_quality_status.rs:11::InventoryQualityStatus` | ☐ |
| 10 | `wms.serial_numbers.quality_status` | `pending`, `inspecting`, `qualified`, `unqualified` | `docs/database/wms-serial-number-status-check-candidates-2026-11-22.sql` | ☐ |
| 11 | `wms.stock_take_items.quality_status` | `qualified`, `unqualified`, `pending` | `svc/wms/src/modules/stock_take_item_quality_status.rs:11::StockTakeItemQualityStatus` | ☐ |
| 12 | `wms.stock_takes.approval_status` | `pending`, `approved`, `rejected` | `docs/database/wms-stock-take-status-check-candidates-2026-11-22.sql` | ☐ |

## D 级 · 枚举已定值（2 列）

这些列的值在 `*_status.rs` 的 `DB_VALUES` 里写死了，SQL 只是没写死。

| # | 列 | 候选值集 | 依据 | 确认 |
| --- | --- | --- | --- | --- |
| 1 | `hrm.salary_adjustments.approval_status` | `pending`, `approved`, `rejected` | `svc/hrm/src/modules/salary_adjustment_status.rs::DB_VALUES` | ☐ |
| 2 | `lims.inspection_records.status` | `completed`, `needs_repair` | `svc/mes/src/modules/equipment_inspection_record_status.rs::DB_VALUES` | ☐ |

## 复跑

```bash
python3 scripts/gen-status-check-candidates.py --write
python3 scripts/gen-status-check-candidates.py --check
```

`--check` 比对生成结果与已存文件，evidence json 变了而草稿没跟着变就 FAIL。
