# 状态 CHECK 约束候选清单（2026-11-30）

来自 `status-evidence` 的 A/C/D 三级与 `status-sibling-vocabulary` 的 S 级（含库内 PG 枚举），共 46 列。其中 **46 列已落地**（`20261202000016`, `20261202000017`, `20261202000018`, `20261202000019`, `20261202000020`, `20261202000022`, `20261202000024`，空表上 NOT VALID + VALIDATE），剩余 0 列待签字。草稿在 `migrations_deferred/20261203000001_status_check_candidates.sql`。

确认方式：对每一行回答「代码现在的这几个值，就是业务要的吗」。同意就在清单上打勾，有异议直接写出正确值集——不需要重新描述业务，只要纠偏。

## A 级 · 可直接点头（15 列）

模块头声明「该列唯一值源」，且归属服务的写入 SQL 里没有词表外字面量（已机械校验）。

| # | 列 | 候选值集 | 证据类型 | 依据 | 确认 |
| --- | --- | --- | --- | --- | --- |
| 1 | `core.knowledge_documents.status` | `pending`, `processing`, `ready`, `failed` | 模块常量 | `svc/ai/src/modules/ai_knowledge/document_status.rs::KnowledgeDocumentStatus` | ✅ 20261202000016 |
| 2 | `erp.consolidation_reports.approval_status` | `draft`, `pending`, `approved`, `rejected`, `cancelled` | 模块常量 | `svc/erp/src/modules/consolidation_report_approval_status.rs::ConsolidationReportApprovalStatus` | ✅ 20261202000016 |
| 3 | `finance.reconciliation_item_snapshots.match_status` | `unmatched`, `matched`, `diff`, `manual` | 库内枚举 | `pg-enum（match_status）` | ✅ 20261202000016 |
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
| 1 | `bi.report_schedules.status` | `active`, `paused`, `completed`, `failed` | 历史草案 | `docs/database/analytics-integration-status-check-candidates-2026-11-22.sql` | ✅ 20261202000022 |
| 2 | `finance.finance_v55_reconciliation_results.match_status` | `unmatched`, `matched`, `diff`, `manual` | 库内枚举 | `pg-enum（match_status）` | ✅ 20261202000020 |
| 3 | `gis.locations.status` | `available`, `partial`, `full`, `inactive` | 模块常量 | `svc/wms/src/modules/location_status.rs:15::LocationStatus` | ✅ 20261202000017 |
| 4 | `integration.erp_connections.last_sync_status` | `running`, `success`, `failed` | 历史草案 | `docs/database/erp-sync-connection-status-check-candidates-2026-11-22.sql` | ✅ 20261202000022 |
| 5 | `integration.external_erp_staging.process_status` | `pending`, `processing`, `success`, `failed` | 库列注释 | `pg col_description` | ✅ 20261202000022 |
| 6 | `rd.builds.status` | `failed`, `pending`, `running`, `success` | 前端表 | `apps/web/src/schemas/rd/build.ts#STATUS_COLOR_MAP + apps/web/src/schemas/rd/build.ts#STATUS_LABEL_MAP` | ✅ 20261202000022 |
| 7 | `wms.batches.quality_status` | `pending`, `inspecting`, `qualified`, `unqualified` | 历史草案 | `docs/database/wms-batch-status-check-candidates-2026-11-22.sql` | ✅ 20261202000022 |
| 8 | `wms.inventory.quality_status` | `qualified`, `unqualified`, `pending` | 模块常量 | `svc/wms/src/modules/inventory_quality_status.rs:11::InventoryQualityStatus` | ✅ 20261202000017 |
| 9 | `wms.serial_numbers.quality_status` | `pending`, `inspecting`, `qualified`, `unqualified` | 历史草案 | `docs/database/wms-serial-number-status-check-candidates-2026-11-22.sql` | ✅ 20261202000022 |
| 10 | `wms.stock_take_items.quality_status` | `qualified`, `unqualified`, `pending` | 模块常量 | `svc/wms/src/modules/stock_take_item_quality_status.rs:11::StockTakeItemQualityStatus` | ✅ 20261202000017 |
| 11 | `wms.stock_takes.approval_status` | `pending`, `approved`, `rejected` | 历史草案 | `docs/database/wms-stock-take-status-check-candidates-2026-11-22.sql` | ✅ 20261202000022 |

## D 级 · 枚举已定值（2 列）

这些列的值在 `*_status.rs` 的 `DB_VALUES` 里写死了，SQL 只是没写死。

| # | 列 | 候选值集 | 证据类型 | 依据 | 确认 |
| --- | --- | --- | --- | --- | --- |
| 1 | `hrm.salary_adjustments.approval_status` | `pending`, `approved`, `rejected` | 模块常量 | `svc/hrm/src/modules/salary_adjustment_status.rs::DB_VALUES` | ✅ 20261202000017 |
| 2 | `lims.inspection_records.status` | `completed`, `needs_repair` | 模块常量 | `svc/mes/src/modules/equipment_inspection_record_status.rs::DB_VALUES` | ✅ 20261202000017 |

## S 级 · 继承 / 流转边 / 库内枚举（9 列）

「写读闭合」＝流转边抽出的值集，且该服务里所有 `列 = '值'`（生产代码，不含 `tests/`）都落在集合内；「其他」＝外键/同主体继承；「库内枚举」＝列上有对应的 PG enum 类型，标签就是值集（比代码扫描权威）。

| # | 列 | 候选值集 | 证据类型 | 依据 | 确认 |
| --- | --- | --- | --- | --- | --- |
| 1 | `wms.outbound_order_items.packing_status` | `completed`, `in_progress`, `pending` | 其他 | `同主体词的表 outbound_orders 已确认词表（来源 evidence）` | ✅ 20261202000019 |
| 2 | `wms.outbound_order_items.picking_status` | `completed`, `in_progress`, `pending` | 其他 | `同主体词的表 outbound_orders 已确认词表（来源 evidence）` | ✅ 20261202000019 |
| 3 | `bi.analytics_comparison_analyses.status` | `completed`, `draft`, `failed`, `running` | 写读闭合 | `status-flow-closure（生产写读闭合，analytics）` | ✅ 20261202000018 |
| 4 | `bi.reports.status` | `archived`, `cancelled`, `draft`, `pending`, `published`, `scheduled` | 写读闭合 | `status-flow-closure（生产写读闭合，analytics）` | ✅ 20261202000020 |
| 5 | `communication.core_notification_deliveries.status` | `failed`, `pending` | 写读闭合 | `status-flow-closure（生产写读闭合，communication）` | ✅ 20261202000018 |
| 6 | `communication.core_notification_subscriptions.status` | `active`, `paused` | 写读闭合 | `status-flow-closure（生产写读闭合，communication）` | ✅ 20261202000018 |
| 7 | `lims.qa_lims_pt_plans.status` | `evaluated`, `planning`, `sample_received`, `testing` | 写读闭合 | `status-flow-closure（生产写读闭合，lims）` | ✅ 20261202000018 |
| 8 | `lims.qa_lims_rfid_tags.status` | `assigned`, `unused` | 写读闭合 | `status-flow-closure（生产写读闭合，lims）` | ✅ 20261202000018 |
| 9 | `public.approvals.status` | `pending`, `approved`, `rejected`, `cancelled` | 库内枚举 | `pg-enum（approval_status）` | ✅ 20261202000020 |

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
