# 状态列补证 · 表的存活判定（2026-11-30）

覆盖 status-evidence 里界面不可见的 62 张表。四个桶互斥，判据只有两个客观信号：表里有没有行、代码里有没有写它。

| 桶 | 表数 | 含义 | 对词表工作的意义 |
| --- | --- | --- | --- |
| live | 1 | 有数据 | 活着，词表必须定 |
| code_ready | 54 | 0 行但有写入代码 | 功能已就绪、没跑过，一上线就有数据，词表要先定 |
| mentioned_only | 7 | 0 行、无写入、表名见于代码 | 多半只被读引用，未接通写入 |
| untouched | 0 | 0 行、代码零提及 | 设计预留未实现，业务也无从确认 |

## live

| 表 | 行数 |
| --- | --- |
| `hrm.employees` | 3 |

## code_ready · 有代码没数据（54 张）

这些表的写入路径已经存在，只是从未跑过。列的词表可以在上线前直接按代码口径定，不需要业务从零设计——但要在业务确认时说明「代码现在这么写，是否同意」。

按 schema 分布：`ai` 1、`bi` 6、`communication` 3、`core` 2、`ehs` 1、`finance` 1、`gis` 10、`hrm` 1、`lims` 16、`mes` 2、`mobile` 2、`pm` 1、`portal` 1、`qms` 1、`rd` 1、`rs` 1、`unified_core` 1、`wms` 3

| 表 |
| --- |
| `ai.document_chunks` |
| `bi.analytics_comparison_analyses` |
| `bi.analytics_comparison_results` |
| `bi.analytics_datasets` |
| `bi.analytics_datasources` |
| `bi.analytics_sync_records` |
| `bi.reports` |
| `communication.core_notification_deliveries` |
| `communication.core_notification_subscriptions` |
| `communication.notification_channels` |
| `core.core_plugin_instances` |
| `core.knowledge_bases` |
| `ehs.qa_ehs_disease_cases` |
| `finance.core_finance_payment_items` |
| `gis.business_locations` |
| `gis.device_locations` |
| `gis.devices` |
| `gis.factory_maps` |
| `gis.geodata` |
| `gis.geofences` |
| `gis.maps` |
| `gis.pipelines` |
| `gis.spatial_analysis` |
| `gis.warehouse_locations` |
| `hrm.salary_adjustments` |
| `lims.lims_inspection_records` |
| `lims.maintenance_records` |
| `lims.qa_lab_instruments` |
| `lims.qa_lab_processes` |
| `lims.qa_lab_reagents` |
| `lims.qa_lims_analytes` |
| `lims.qa_lims_collection_tasks` |
| `lims.qa_lims_instrument_data` |
| `lims.qa_lims_parse_rules` |
| `lims.qa_lims_pt_corrective_actions` |
| `lims.qa_lims_pt_plans` |
| `lims.qa_lims_pt_samples` |
| `lims.qa_lims_rfid_tags` |
| `lims.qa_lims_sample_barcodes` |
| `lims.qa_lims_sync_records` |
| `lims.qa_lims_uncertainty_projects` |
| `mes.equipment_inspection_records` |
| `mes.quality_records` |
| `mobile.offline_operations` |
| `mobile.photo_uploads` |
| `pm.contract_milestones` |
| `portal.portal_todos` |
| `qms.qa_fmea_items` |
| `rd.test_cases` |
| `rs.project_milestones` |
| `unified_core.inter_module_sync` |
| `wms.inbound_order_items` |
| `wms.inbound_orders` |
| `wms.outbound_order_items` |

## mentioned_only · 只读未写（7 张）

代码里出现表名但没有任何写入语句。要么是查询页在读一张还没人写的表，要么写入走的是动态表名拼接。这一桶需要人看一眼，不能自动判。

按 schema 分布：`lims` 5、`plugin_finance` 1、`public` 1

| 表 |
| --- |
| `lims.qa_lab_inspection_reports` |
| `lims.qa_lims_audit_logs` |
| `lims.qa_lims_method_categories` |
| `lims.qa_lims_method_validations` |
| `lims.qa_lims_test_methods` |
| `plugin_finance.accounting_subjects` |
| `public.approval_records` |

## 复跑

```bash
python3 scripts/audit-status-liveness.py --dsn "dbname=topems_prod" --write
python3 scripts/audit-status-liveness.py --check   # 不需要库
```

`--check` 校验 json 里的 `untouched` 在仓库里仍然零提及。有人补了实现却没重跑，它就会 FAIL。
