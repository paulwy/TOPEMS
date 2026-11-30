# 同名列既有约束传播：67 列的最后一层证据（2026-11-30）

这批列的值都来自绑定参数（`SET status = $1`、`status = ANY($2::text[])`），代码里没有字面量可挖。但库里已有 120 条 `ck_*` 约束，其中 94 条是枚举形态——同名列在别的表定过词表，对父子表、同域配置表就是有效参照。

## 一、强证据（inherit_fk）：0 列

子表这一列有外键指向父表，父表同名列已有词表。同一条业务链上的枚举必然一致，可以直接成候选。

本轮无此类列。

## 二、同主体已确认词表（inherit_subject）：1 列

同一业务对象在不同前缀下有多张表（如 `lims_inspection_records` 与 `inspection_records`），其中一张已经有 A/C 级确认的词表，另一张可以继承。

| 列 | 继承词表 | 依据 |
| --- | --- | --- |
| `wms.outbound_order_items.picking_status` | `completed, in_progress, pending` | 同主体词的表 outbound_orders 已确认词表（来源 evidence） |

## 三、可升格成候选（upgrade_flow）：11 列

流转设计已经从代码里抽出真实的迁移边（谁在什么函数里把 status 改成什么值），值集至少 2 个。这类列可以直接生成 `NOT VALID` 约束候选，业务只需签字确认词表完整。

| 列 | 词表 | 状态机 |
| --- | --- | --- |
| `bi.analytics_comparison_analyses.status` | `completed, draft, failed, running` | 流转设计里已抽出 3 条迁移边（run_comparison），值集 4 个 |
| `communication.core_notification_subscriptions.status` | `active, paused` | 流转设计里已抽出 2 条迁移边（pause_subscription, resume_subscription），值集 2 个 |
| `core.core_plugin_instances.runtime_status` | `offline, running, stopped` | 流转设计里已抽出 6 条迁移边（evaluate_stale_plugin_heartbeats, main, register_plugin），值集 3 个 |
| `lims.qa_lims_rfid_tags.status` | `assigned, unused` | 流转设计里已抽出 2 条迁移边（assign_rfid_tag, unassign_rfid_tag），值集 2 个 |
| `mes.equipment_inspection_records.overall_status` | `abnormal, normal` | 流转设计里已抽出 1 条迁移边（test_equipment_inspection_record_crud），值集 2 个 |
| `mes.quality_records.quality_status` | `fail, pass` | 流转设计里已抽出 1 条迁移边（test_quality_record_crud），值集 2 个 |
| `bi.reports.status` | `draft, published` | 流转设计里已抽出 1 条迁移边（test_report_crud），值集 2 个 |
| `lims.inspection_tasks.status` | `completed, in_progress, pending` | 流转设计里已抽出 2 条迁移边（test_inspection_task_crud），值集 3 个 |
| `lims.instruments.status` | `active, archived` | 流转设计里已抽出 1 条迁移边（test_instrument_crud），值集 2 个 |
| `lims.qa_lab_instruments.status` | `calibrated, normal` | 流转设计里已抽出 1 条迁移边（calibrate），值集 2 个 |
| `lims.qa_lims_pt_plans.status` | `evaluated, planning, sample_received, testing` | 流转设计里已抽出 3 条迁移边（evaluate_result, receive_sample, submit_result），值集 4 个 |

## 四、旁证（inherit_name）：0 列

没有外键，但同 schema 内若干张表的同名列词表完全一致。这是旁证：说明该域里这个词表已经形成事实标准，但仍需业务点头才能写进 DDL。

本轮无此类列。

## 五、冲突（conflict）：0 列

同 schema 内同名列存在多种词表。这不是数据缺陷，是各表业务语义确实不同，只能逐表定。

本轮无此类列。

## 六、仍无参照（none）：59 列

同 schema 内找不到任何同名列的既有约束。这部分只能业务从零给口径。

| 列 | 说明 |
| --- | --- |
| `ai.document_chunks.embedding_status` | 同 schema 内没有同名列的既有约束可比对 |
| `bi.analytics_comparison_results.status` | 同 schema 内没有同名列的既有约束可比对 |
| `bi.analytics_sync_records.status` | 同 schema 内没有同名列的既有约束可比对 |
| `communication.core_notification_deliveries.status` | 同 schema 内没有同名列的既有约束可比对 |
| `communication.notification_channels.status` | 同 schema 内没有同名列的既有约束可比对 |
| `ehs.qa_ehs_disease_cases.compensation_status` | 同 schema 内没有同名列的既有约束可比对 |
| `finance.core_finance_payment_items.write_off_status` | 同 schema 内没有同名列的既有约束可比对 |
| `gis.business_locations.status` | 同 schema 内没有同名列的既有约束可比对 |
| `gis.device_locations.status` | 同 schema 内没有同名列的既有约束可比对 |
| `gis.factory_maps.status` | 同 schema 内没有同名列的既有约束可比对 |
| `gis.geodata.status` | 同 schema 内没有同名列的既有约束可比对 |
| `gis.geofences.status` | 同 schema 内没有同名列的既有约束可比对 |
| `gis.maps.status` | 同 schema 内没有同名列的既有约束可比对 |
| `gis.pipelines.status` | 同 schema 内没有同名列的既有约束可比对 |
| `gis.spatial_analysis.status` | 同 schema 内没有同名列的既有约束可比对 |
| `gis.warehouse_locations.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.inspection_processes.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.inspection_records.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.lims_inspection_records.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.maintenance_records.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lab_inspection_reports.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lims_collection_tasks.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lims_instrument_data.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lims_method_validations.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lims_parse_rules.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lims_pt_corrective_actions.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lims_pt_samples.sample_status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lims_sample_barcodes.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lims_sync_records.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lims_uncertainty_projects.status` | 同 schema 内没有同名列的既有约束可比对 |
| `mobile.offline_operations.sync_status` | 同 schema 内没有同名列的既有约束可比对 |
| `mobile.photo_uploads.upload_status` | 同 schema 内没有同名列的既有约束可比对 |
| `pm.contract_milestones.payment_status` | 同 schema 内没有同名列的既有约束可比对 |
| `public.approval_records.new_status` | 同 schema 内没有同名列的既有约束可比对 |
| `public.approval_records.previous_status` | 同 schema 内没有同名列的既有约束可比对 |
| `qms.qa_fmea_items.action_status` | 同 schema 内没有同名列的既有约束可比对 |
| `rd.test_cases.status` | 同 schema 内没有同名列的既有约束可比对 |
| `rs.project_milestones.acceptance_status` | 同 schema 内没有同名列的既有约束可比对 |
| `unified_core.inter_module_sync.status` | 同 schema 内没有同名列的既有约束可比对 |
| `wms.inbound_order_items.inspection_status` | 同 schema 内没有同名列的既有约束可比对 |
| `wms.inbound_order_items.quality_status` | 同 schema 内没有同名列的既有约束可比对 |
| `wms.outbound_order_items.packing_status` | 同 schema 内没有同名列的既有约束可比对 |
| `bi.analytics_datasets.status` | 同 schema 内没有同名列的既有约束可比对 |
| `bi.analytics_datasources.status` | 同 schema 内没有同名列的既有约束可比对 |
| `core.knowledge_bases.status` | 同 schema 内没有同名列的既有约束可比对 |
| `gis.devices.status` | 同 schema 内没有同名列的既有约束可比对 |
| `hrm.employees.marital_status` | 同 schema 内没有同名列的既有约束可比对 |
| `hrm.salary_adjustments.approval_status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lab_processes.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lab_reagents.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lims_analytes.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lims_audit_logs.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lims_method_categories.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.qa_lims_test_methods.status` | 同 schema 内没有同名列的既有约束可比对 |
| `lims.samples.status` | 同 schema 内没有同名列的既有约束可比对 |
| `plugin_finance.accounting_subjects.status` | 同 schema 内没有同名列的既有约束可比对 |
| `wms.inbound_orders.inspection_status` | 同 schema 内没有同名列的既有约束可比对 |
| `wms.outbound_orders.packing_status` | 同 schema 内没有同名列的既有约束可比对 |
| `wms.outbound_orders.shipping_status` | 同 schema 内没有同名列的既有约束可比对 |

## 复跑

```bash
python3 scripts/audit-status-sibling-vocabulary.py --dsn "dbname=topems_prod" --write
python3 scripts/audit-status-sibling-vocabulary.py --check
```
