# status 列代码侧证据挖掘（no_evidence 131）

> 生成器：`scripts/audit-status-evidence.py --write`（重跑会覆盖本文件，勿手改）
> 输入：`docs/database/status-check-catalog.json` 的 no_evidence 分级，当前 **131 列**

## 结论

- **A 级 · 代码侧明确声明**：13 列
- **C 级 · 单源线索**：12 列
- **E1 · 表有页面，但这列界面上没有**：22 列
- **E2 · 表也找不到页面**：84 列

**一句话**：131 列里只有 25 列在代码里有取值口径，剩下 106 列在界面上根本看不到（要么字段只给接口用，要么表本身没人用）。所以这批不该按「131 个词表」去问业务，而应先问「这些表和字段还要不要」——不要的列，补约束没有意义。

A 级可以一次性确认后进批次 2；B 级需要业务裁定；C 级是候选；
D/E1/E2 三级按「界面上能不能看到」区分，回答成本依次降低、越往后越接近「删掉算了」。

## A 级 · 代码侧明确声明（13 列）

命中状态模块的「该列唯一值源」声明，或多个独立来源给出一致值集，且写入 SQL 里没有词表外的裸字面量（写入自洽已校验）。这是代码当前的口径，业务点头即可并入词表；但这不等于业务真相，确认时请顺带核一眼「代码现在的口径是否就是业务要的口径」。

| 列 | 候选值集 | 来源 |
| --- | --- | --- |
| `core.knowledge_documents.status` | `pending`, `processing`, `ready`, `failed` | S1_状态模块 · `svc/ai/src/modules/ai_knowledge/document_status.rs::KnowledgeDocumentStatus` — 模块头声明唯一值源 |
| `erp.consolidation_reports.approval_status` | `draft`, `pending`, `approved`, `rejected`, `cancelled` | S1_状态模块 · `svc/erp/src/modules/consolidation_report_approval_status.rs::ConsolidationReportApprovalStatus` — 模块头声明唯一值源 |
| `finance.reconciliation_item_snapshots.match_status` | `unmatched`, `matched`, `diff`, `manual` | S1_状态模块 · `svc/finance/src/modules/settlement_center_status.rs::SnapshotMatchStatus` — 模块头声明唯一值源 |
| `hrm.leave_records.approval_status` | `pending`, `approved`, `rejected` | S1_状态模块 · `svc/hrm/src/modules/leave_status.rs::LeaveApprovalStatus` — 模块头声明唯一值源 |
| `hrm.training_records.attendance_status` | `registered`, `attended` | S1_状态模块 · `svc/hrm/src/modules/training_attendance_status.rs::TrainingAttendanceStatus` — 模块头声明唯一值源 |
| `hrm.training_records.completion_status` | `in_progress`, `completed`, `failed` | S1_状态模块 · `svc/hrm/src/modules/training_completion_status.rs::TrainingCompletionStatus` — 模块头声明唯一值源 |
| `rd.bugs.status` | `open`, `in_progress`, `resolved`, `closed` | S1_状态模块 · `svc/rd/src/modules/bug_status.rs::BugStatus` — 模块头声明唯一值源 |
| `rd.bugs.status` | `open`, `in_progress`, `resolved`, `closed` | S3_历史候选DDL · `docs/database/rd-bug-status-check-candidates-2026-11-23.sql` — 值集唯一来源：`svc/rd/src/modules/bug_status.rs::BugStatus` |
| `scm.purchase_requisitions.approval_status` | `pending`, `approved`, `rejected` | S1_状态模块 · `svc/scm/src/modules/purchase_requisition_approval_status.rs::PurchaseRequisitionApprovalStatus` — 模块头声明唯一值源 |
| `scm.supplier_admissions.approval_status` | `pending`, `approved`, `rejected` | S1_状态模块 · `svc/scm/src/modules/supplier_admission_approval_status.rs::SupplierAdmissionApprovalStatus` — 模块头声明唯一值源 |
| `wms.discrepancy_records.adjustment_status` | `pending`, `approved`, `rejected`, `completed` | S1_状态模块 · `svc/wms/src/modules/discrepancy_status.rs::DiscrepancyStatus` — 模块头声明唯一值源 |
| `wms.outbound_orders.picking_status` | `pending`, `in_progress`, `completed` | S1_状态模块 · `svc/wms/src/modules/outbound_execution_status.rs::OutboundExecutionStatus` — 模块头声明唯一值源 |
| `wms.stock_take_items.adjustment_status` | `pending`, `completed` | S1_状态模块 · `svc/wms/src/modules/stock_take_adjustment_status.rs::StockTakeAdjustmentStatus` — 模块头声明唯一值源 |
| `wms.stock_takes.adjustment_status` | `pending`, `completed` | S1_状态模块 · `svc/wms/src/modules/stock_take_adjustment_status.rs::StockTakeAdjustmentStatus` — 模块头声明唯一值源 |

## C 级 · 单源线索（12 列）

只有一个来源有值。可作为候选提交业务确认，不能自动采用。

| 列 | 候选值集 | 来源 |
| --- | --- | --- |
| `bi.report_schedules.status` | `active`, `paused`, `completed`, `failed` | S3_历史候选DDL · `docs/database/analytics-integration-status-check-candidates-2026-11-22.sql` —  |
| `finance.finance_v55_reconciliation_results.match_status` | `unmatched`, `matched`, `diff`, `manual` | S2_枚举名匹配 · `svc/finance/src/models/mod.rs:1474::MatchStatus` — 枚举名匹配，同属 finance；全仓有 3 处同名枚举，需核对是否同一套值 |
| `gis.locations.status` | `available`, `partial`, `full`, `inactive` | S2_枚举名匹配 · `svc/wms/src/modules/location_status.rs:15::LocationStatus` — 枚举名匹配，同属 wms |
| `integration.erp_connections.last_sync_status` | `running`, `success`, `failed` | S3_历史候选DDL · `docs/database/erp-sync-connection-status-check-candidates-2026-11-22.sql` —  |
| `integration.external_erp_staging.process_status` | `pending`, `processing`, `success`, `failed` | S5_列注释 · `pg col_description` — 处理状态：pending/processing/success/failed |
| `rd.builds.status` | `failed`, `pending`, `running` | S4_前端CONFIG · `apps/web/src/schemas/rd/build.ts#STATUS_COLOR_MAP` — 前端状态常量 |
| `rd.deploys.status` | `active`, `archived`, `failed`, `inactive`, `pending`, `running` | S4_前端CONFIG · `apps/web/src/schemas/rd/deploy.ts#STATUS_COLOR_MAP` — 前端状态常量 |
| `wms.batches.quality_status` | `pending`, `inspecting`, `qualified`, `unqualified` | S3_历史候选DDL · `docs/database/wms-batch-status-check-candidates-2026-11-22.sql` —  |
| `wms.inventory.quality_status` | `qualified`, `unqualified`, `pending` | S2_枚举名匹配 · `svc/wms/src/modules/inventory_quality_status.rs:11::InventoryQualityStatus` — 枚举名匹配，同属 wms |
| `wms.serial_numbers.quality_status` | `pending`, `inspecting`, `qualified`, `unqualified` | S3_历史候选DDL · `docs/database/wms-serial-number-status-check-candidates-2026-11-22.sql` —  |
| `wms.stock_take_items.quality_status` | `qualified`, `unqualified`, `pending` | S2_枚举名匹配 · `svc/wms/src/modules/stock_take_item_quality_status.rs:11::StockTakeItemQualityStatus` — 枚举名匹配，同属 wms |
| `wms.stock_takes.approval_status` | `pending`, `approved`, `rejected` | S3_历史候选DDL · `docs/database/wms-stock-take-status-check-candidates-2026-11-22.sql` —  |

## E1 · 表有页面，但这列界面上没有（22 列）

表本身是活的（有页面在读写），可该列从没在页面出现过 —— 多半是只给接口用，或者功能做到一半。业务要先判断「这个字段还要不要展示/使用」。

| 列 | 表归属服务 | 前端页面 | 该列在页面出现 |
| --- | --- | --- | --- |
| `bi.analytics_datasets.status` | analytics | apps/web/src/components/bi/DatasetPage.tsx | 否 |
| `bi.analytics_datasources.status` | analytics | apps/web/src/components/__tests__/BIDataSourcePage.test.tsx | 否 |
| `bi.reports.status` | hrm | apps/web/src/components/pm/PmReportPage.tsx | 否 |
| `core.knowledge_bases.status` | ai | apps/web/src/components/ai/AiKnowledgeBasePage.tsx | 否 |
| `gis.devices.status` | gis | apps/web/src/components/__tests__/DevicePage.test.tsx | 否 |
| `hrm.employees.marital_status` | hrm | apps/web/src/components/hrm/HrmEmployeeRedesignPage.tsx | 否 |
| `hrm.salary_adjustments.approval_status` | hrm | apps/web/src/components/hrm/HrmSalaryAdjustmentPage.tsx | 否 |
| `lims.inspection_tasks.status` | lims | apps/web/src/components/lims/InspectionTaskPage.tsx | 否 |
| `lims.instruments.status` | lims | apps/web/src/components/lims/LimsInstrumentMaintenancePage.tsx | 否 |
| `lims.qa_lab_instruments.status` | lims | apps/web/src/components/lims/LimsInstrumentMaintenancePage.tsx | 否 |
| `lims.qa_lab_processes.status` | lims | apps/web/src/components/lims/LimsProcessPage.tsx | 否 |
| `lims.qa_lab_reagents.status` | lims | apps/web/src/components/lims/ReagentPage.tsx | 否 |
| `lims.qa_lims_analytes.status` | lims | apps/web/src/components/lims/AnalytePage.tsx | 否 |
| `lims.qa_lims_audit_logs.status` | lims | apps/web/src/components/admin/AuditLogPage.tsx | 否 |
| `lims.qa_lims_method_categories.status` | — | apps/web/src/components/lims/MethodCategoryPage.tsx | 否 |
| `lims.qa_lims_pt_plans.status` | lims | apps/web/src/schemas/lims/ptPlan.ts | 否 |
| `lims.qa_lims_test_methods.status` | — | apps/web/src/components/lims/LimsTestMethodPage.tsx | 否 |
| `lims.samples.status` | lims | apps/web/src/components/lims/LimsSampleDetailPage.tsx | 否 |
| `plugin_finance.accounting_subjects.status` | — | apps/web/src/schemas/finance/accountingSubject.ts | 否 |
| `wms.inbound_orders.inspection_status` | wms | apps/web/src/components/wms/InboundOrderPage.tsx | 否 |
| `wms.outbound_orders.packing_status` | wms | apps/web/src/components/wms/OutboundOrderPage.tsx | 否 |
| `wms.outbound_orders.shipping_status` | wms | apps/web/src/components/wms/OutboundOrderPage.tsx | 否 |

## E2 · 表也找不到页面（84 列）

代码与前端文件名里都找不到对应页面。这类要么是未开发功能，要么是死表 —— 也可能页面用了别的命名。建议先判断「这张表还要不要」，再谈词表。

| 列 | 表归属服务 | 前端页面 | 该列在页面出现 |
| --- | --- | --- | --- |
| `ai.document_chunks.embedding_status` | ai | （无） | 否 |
| `bi.analytics_comparison_analyses.status` | analytics | （无） | 否 |
| `bi.analytics_comparison_results.status` | analytics | （无） | 否 |
| `bi.analytics_sync_records.status` | analytics | （无） | 否 |
| `communication.core_notification_deliveries.status` | communication | （无） | 否 |
| `communication.core_notification_subscriptions.status` | communication | （无） | 否 |
| `communication.notification_channels.status` | master-data | （无） | 否 |
| `core.core_plugin_instances.runtime_status` | unified-core | （无） | 否 |
| `ehs.qa_ehs_disease_cases.compensation_status` | ehs | （无） | 否 |
| `finance.core_finance_payment_items.write_off_status` | finance | （无） | 否 |
| `gis.business_locations.status` | gis | （无） | 否 |
| `gis.device_locations.status` | gis | （无） | 否 |
| `gis.factory_maps.status` | gis | （无） | 否 |
| `gis.geodata.status` | gis | （无） | 否 |
| `gis.geofences.status` | gis | （无） | 否 |
| `gis.maps.status` | gis | （无） | 否 |
| `gis.pipelines.status` | gis | （无） | 否 |
| `gis.spatial_analysis.status` | gis | （无） | 否 |
| `gis.warehouse_locations.status` | gis | （无） | 否 |
| `lims.inspection_processes.status` | lims | （无） | 否 |
| `lims.inspection_records.status` | lims | （无） | 否 |
| `lims.lims_inspection_records.status` | lims | （无） | 否 |
| `lims.maintenance_records.status` | lims | （无） | 否 |
| `lims.qa_lab_inspection_reports.status` | — | （无） | 否 |
| `lims.qa_lims_collection_tasks.status` | lims | （无） | 否 |
| `lims.qa_lims_instrument_data.status` | lims | （无） | 否 |
| `lims.qa_lims_method_validations.status` | — | （无） | 否 |
| `lims.qa_lims_parse_rules.status` | lims | （无） | 否 |
| `lims.qa_lims_pt_corrective_actions.status` | lims | （无） | 否 |
| `lims.qa_lims_pt_samples.sample_status` | lims | （无） | 否 |
| `lims.qa_lims_rfid_tags.status` | lims | （无） | 否 |
| `lims.qa_lims_sample_barcodes.status` | lims | （无） | 否 |
| `lims.qa_lims_sync_records.status` | lims | （无） | 否 |
| `lims.qa_lims_uncertainty_projects.status` | lims | （无） | 否 |
| `mes.equipment_inspection_records.overall_status` | mes | （无） | 否 |
| `mes.quality_records.quality_status` | mes | （无） | 否 |
| `mobile.offline_operations.sync_status` | mobile | （无） | 否 |
| `mobile.photo_uploads.upload_status` | mobile | （无） | 否 |
| `pm.contract_milestones.payment_status` | pm | （无） | 否 |
| `portal.federation_compensation_logs.status` | — | （无） | 否 |
| `portal.federation_execution_logs.status` | — | （无） | 否 |
| `portal.federation_subgraphs.health_status` | — | （无） | 否 |
| `portal.federation_transaction_steps.status` | — | （无） | 否 |
| `portal.federation_transactions.state` | — | （无） | 否 |
| `portal.graphql_streams.state` | — | （无） | 否 |
| `portal.intelligent_gw_conflicts.status` | — | （无） | 否 |
| `portal.intelligent_gw_stitch_logs.status` | — | （无） | 否 |
| `portal.intelligent_gw_stitch_plans.status` | — | （无） | 否 |
| `portal.portal_api_versions.status` | — | （无） | 否 |
| `portal.portal_canary_configs.status` | — | （无） | 否 |
| `portal.portal_consistency_checks.status` | — | （无） | 否 |
| `portal.portal_dead_letter_queue.status` | — | （无） | 否 |
| `portal.portal_deployment_steps.status` | — | （无） | 否 |
| `portal.portal_deployments.status` | — | （无） | 否 |
| `portal.portal_distributed_queries.status` | — | （无） | 否 |
| `portal.portal_edge_deployments.status` | — | （无） | 否 |
| `portal.portal_edge_entries.sync_status` | — | （无） | 否 |
| `portal.portal_edge_replication.status` | — | （无） | 否 |
| `portal.portal_execution_steps.status` | — | （无） | 否 |
| `portal.portal_healing_actions.status` | — | （无） | 否 |
| `portal.portal_orchestration_plans.status` | — | （无） | 否 |
| `portal.portal_persisted_queries.status` | — | （无） | 否 |
| `portal.portal_persisted_query_versions.status` | — | （无） | 否 |
| `portal.portal_recovery_plans.status` | — | （无） | 否 |
| `portal.portal_replay_requests.status` | — | （无） | 否 |
| `portal.portal_replay_results.status` | — | （无） | 否 |
| `portal.portal_rollback_actions.status` | — | （无） | 否 |
| `portal.portal_service_descriptors.health_status` | — | （无） | 否 |
| `portal.portal_service_heartbeats.status` | — | （无） | 否 |
| `portal.portal_streams.status` | — | （无） | 否 |
| `portal.portal_sub_queries.status` | — | （无） | 否 |
| `portal.portal_subscribers.status` | — | （无） | 否 |
| `portal.portal_subscription_records.status` | — | （无） | 否 |
| `portal.portal_todos.status` | portal | （无） | 否 |
| `public.approval_records.new_status` | unified-core | （无） | 否 |
| `public.approval_records.previous_status` | unified-core | （无） | 否 |
| `qms.qa_fmea_items.action_status` | qms | （无） | 否 |
| `rd.test_cases.status` | rd | （无） | 否 |
| `rs.project_milestones.acceptance_status` | rd | （无） | 否 |
| `unified_core.inter_module_sync.status` | wms | （无） | 否 |
| `wms.inbound_order_items.inspection_status` | wms | （无） | 否 |
| `wms.inbound_order_items.quality_status` | wms | （无） | 否 |
| `wms.outbound_order_items.packing_status` | wms | （无） | 否 |
| `wms.outbound_order_items.picking_status` | wms | （无） | 否 |

## 复跑

```bash
python3 scripts/audit-status-evidence.py            # 只看分层
python3 scripts/audit-status-evidence.py --write    # 重写本文件 + JSON
```

脚本不写数据库、不生成迁移。A 级确认后，仍需业务明确词表才会进
`gen-status-check-constraints.py` 的输入 —— 代码证据只缩小提问范围，不替代业务确认。
