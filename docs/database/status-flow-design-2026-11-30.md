# 状态流转业务设计初稿（2026-11-30）

覆盖 `status-liveness` 里 code_ready 桶的 63 列——这些表的写入代码已经存在，但从未跑过，所以库里没有数据可以反推口径。本文件不猜业务，只把代码里已经写好的流转**抽出来给人确认**。

| 指标 | 数量 |
| --- | --- |
| 列 | 63 |
| 有初始值（INSERT 里写死） | 23 |
| 有迁移边（UPDATE 带前置状态） | 15 |
| 迁移边总数 | 28 |
| 含「只读不写」值的列 | 0 |
| 含「从未出现」值的列 | 0 |

「只读不写」比「从未出现」更值得警惕：判断分支在比较它，但代码从不写这个值——要么写入路径没写完，要么那条分支是死代码。

## 这份设计成立的前提

三个条件同时满足才有意义，缺一个就会退化成「问业务，业务反问你们怎么写的」：

1. **每列有归属人**。不是「业务部门」这种集体名词，而是能对「入库单检验状态有哪几步」一句话拍板的那个岗位。63 列分布在 wms / lims / gis / bi / mes 五个域，归属人不超过五个。
2. **承认代码现状是起点**。这不是让业务从零设计，而是拿代码已经写好的流转去核对。业务说「不对」时才需要重画，说「对」就直接进候选迁移。
3. **接受空表的事实**。这 60 张表一行数据都没有，没有任何线上样本可以参考，所以判断依据只能是流程本身，不是「以前怎么填的」。

## 怎么用这份东西

对每一列，业务只需要回答三个问题，不需要重新描述业务流程：

1. **值集对不对**：缺哪个值、哪个值其实不会出现
2. **边对不对**：这条流转在真实业务里允许吗，有没有漏掉的跳转
3. **只读不写的值怎么处理**：判断分支在用它、但代码从不写入 —— 补写入路径还是删分支

全部确认后，值集写进 `docs/database/status-check-candidates-2026-11-30.md` 同款格式，走 `migrations_deferred/` 候选迁移。

## 总览

| 列 | 档 | 值集 | 边 | 初始值 | 只读不写 |
| --- | --- | --- | --- | --- | --- |
| `ai.document_chunks.embedding_status` | E2 | — | — | — | — |
| `bi.analytics_comparison_analyses.status` | E2 | `draft`, `running`, `failed`, `completed` | *→running、*→failed、*→completed | `draft` | — |
| `bi.analytics_comparison_results.status` | E2 | `success` | — | `success` | — |
| `bi.analytics_datasets.status` | E1 | `published` | *→published | — | — |
| `bi.analytics_datasources.status` | E1 | `active` | *→active | — | — |
| `bi.analytics_sync_records.status` | E2 | — | — | — | — |
| `bi.reports.status` | E1 | `draft`, `published` | *→published | `draft`、`published` | — |
| `communication.core_notification_deliveries.status` | E2 | `pending` | *→pending、failed→pending | — | — |
| `communication.core_notification_subscriptions.status` | E2 | `paused`, `active` | *→paused、*→active | — | — |
| `communication.notification_channels.status` | E2 | — | — | — | — |
| `core.core_plugin_instances.runtime_status` | E2 | `running`, `offline`, `stopped` | running→offline、*→running、*→stopped | `running` | — |
| `core.knowledge_bases.status` | E1 | `active` | — | `active` | — |
| `ehs.qa_ehs_disease_cases.compensation_status` | E2 | — | — | — | — |
| `finance.core_finance_payment_items.write_off_status` | E2 | — | — | — | — |
| `gis.business_locations.status` | E2 | — | — | — | — |
| `gis.device_locations.status` | E2 | — | — | — | — |
| `gis.devices.status` | E1 | — | — | — | — |
| `gis.factory_maps.status` | E2 | — | — | — | — |
| `gis.geodata.status` | E2 | — | — | — | — |
| `gis.geofences.status` | E2 | — | — | — | — |
| `gis.maps.status` | E2 | — | — | — | — |
| `gis.pipelines.status` | E2 | — | — | — | — |
| `gis.spatial_analysis.status` | E2 | — | — | — | — |
| `gis.warehouse_locations.status` | E2 | — | — | — | — |
| `hrm.salary_adjustments.approval_status` | E1 | — | — | — | — |
| `lims.inspection_processes.status` | E2 | `active` | — | `active`、`active` | — |
| `lims.inspection_records.status` | E2 | — | — | — | — |
| `lims.inspection_tasks.status` | E1 | `pending`, `in_progress`, `completed` | *→in_progress、*→completed | `pending`、`pending` | — |
| `lims.instruments.status` | E1 | `active`, `archived` | *→archived | `active`、`active` | — |
| `lims.lims_inspection_records.status` | E2 | `completed` | — | `completed` | — |
| `lims.maintenance_records.status` | E2 | — | — | — | — |
| `lims.qa_lab_instruments.status` | E1 | `normal`, `calibrated` | *→calibrated | `normal` | — |
| `lims.qa_lab_processes.status` | E1 | — | — | — | — |
| `lims.qa_lab_reagents.status` | E1 | `normal` | — | `normal` | — |
| `lims.qa_lims_analytes.status` | E1 | — | — | — | — |
| `lims.qa_lims_collection_tasks.status` | E2 | `active` | — | `active` | — |
| `lims.qa_lims_instrument_data.status` | E2 | `pending`, `collected` | — | `pending`、`collected` | — |
| `lims.qa_lims_parse_rules.status` | E2 | `active` | — | `active` | — |
| `lims.qa_lims_pt_corrective_actions.status` | E2 | `pending` | — | `pending` | — |
| `lims.qa_lims_pt_plans.status` | E1 | `planning`, `sample_received`, `testing`, `evaluated` | *→sample_received、*→testing、*→evaluated | `planning` | — |
| `lims.qa_lims_pt_samples.sample_status` | E2 | `received` | — | `received` | — |
| `lims.qa_lims_rfid_tags.status` | E2 | `unused`, `assigned` | *→assigned、*→unused | `unused` | — |
| `lims.qa_lims_sample_barcodes.status` | E2 | `active` | — | `active` | — |
| `lims.qa_lims_sync_records.status` | E2 | `pending` | *→pending | — | — |
| `lims.qa_lims_uncertainty_projects.status` | E2 | `draft` | — | `draft` | — |
| `lims.samples.status` | E1 | `received` | — | `received`、`received` | — |
| `mes.equipment_inspection_records.overall_status` | E2 | `normal`, `abnormal` | *→abnormal | `normal` | — |
| `mes.quality_records.quality_status` | E2 | `pass`, `fail` | *→fail | `pass` | — |
| `mobile.offline_operations.sync_status` | E2 | — | — | — | — |
| `mobile.photo_uploads.upload_status` | E2 | — | — | — | — |
| `pm.contract_milestones.payment_status` | E2 | — | — | — | — |
| `portal.portal_todos.status` | E2 | — | — | — | — |
| `qms.qa_fmea_items.action_status` | E2 | — | — | — | — |
| `rd.test_cases.status` | E2 | — | — | — | — |
| `rs.project_milestones.acceptance_status` | E2 | — | — | — | — |
| `unified_core.inter_module_sync.status` | E2 | — | — | — | — |
| `wms.inbound_order_items.inspection_status` | E2 | — | — | — | — |
| `wms.inbound_order_items.quality_status` | E2 | — | — | — | — |
| `wms.inbound_orders.inspection_status` | E1 | — | — | — | — |
| `wms.outbound_order_items.packing_status` | E2 | — | — | — | — |
| `wms.outbound_order_items.picking_status` | E2 | — | — | — | — |
| `wms.outbound_orders.packing_status` | E1 | — | — | — | — |
| `wms.outbound_orders.shipping_status` | E1 | — | — | — | — |

### `ai.document_chunks.embedding_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `bi.analytics_comparison_analyses.status`

值集：`draft`、`running`、`failed`、`completed`

初始值：
- `draft` ← `svc/analytics/src/modules/bi/comparison_analysis.rs:405` · `create_comparison()`

迁移边：
- 任意 → `running` ← `svc/analytics/src/modules/bi/comparison_analysis.rs:771` · `run_comparison()`
- 任意 → `failed` ← `svc/analytics/src/modules/bi/comparison_analysis.rs:836` · `run_comparison()`
- 任意 → `completed` ← `svc/analytics/src/modules/bi/comparison_analysis.rs:856` · `run_comparison()`

### `bi.analytics_comparison_results.status`

值集：`success`

初始值：
- `success` ← `svc/analytics/src/modules/bi/comparison_analysis.rs:818` · `run_comparison()`

### `bi.analytics_datasets.status`

值集：`published`

迁移边：
- 任意 → `published` ← `svc/analytics/src/modules/bi/dataset.rs:598` · `publish_dataset()`

### `bi.analytics_datasources.status`

值集：`active`

迁移边：
- 任意 → `active` ← `svc/analytics/src/modules/bi/datasource.rs:1050` · `refresh_datasource()`

被判断过（说明有分支语义）：`running`

### `bi.analytics_sync_records.status`


被判断过（说明有分支语义）：`running`

### `bi.reports.status`

值集：`draft`、`published`

初始值：
- `draft` ← `svc/analytics/tests/integration_tests.rs:101` · `test_report_crud()`
- `published` ← `svc/analytics/tests/integration_tests.rs:137` · `test_report_schedule_crud()`

迁移边：
- 任意 → `published` ← `svc/analytics/tests/integration_tests.rs:115` · `test_report_crud()`

### `communication.core_notification_deliveries.status`

值集：`pending`

迁移边：
- 任意 → `pending` ← `svc/communication/src/notification.rs:6078` · `retry_delivery()`
- failed → `pending` ← `svc/communication/src/notification.rs:6437` · `retry_all_failed()`

### `communication.core_notification_subscriptions.status`

值集：`paused`、`active`

迁移边：
- 任意 → `paused` ← `svc/communication/src/notification.rs:5369` · `pause_subscription()`
- 任意 → `active` ← `svc/communication/src/notification.rs:5441` · `resume_subscription()`

### `communication.notification_channels.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `core.core_plugin_instances.runtime_status`

值集：`running`、`offline`、`stopped`

初始值：
- `running` ← `svc/plugin-registry/src/modules/plugin/handlers/runtime.rs:182` · `register_plugin()`

迁移边：
- running → `offline` ← `svc/unified-core/src/embedded.rs:400` · `evaluate_stale_plugin_heartbeats()`
- running → `offline` ← `svc/unified-core/src/embedded.rs:413` · `evaluate_stale_plugin_heartbeats()`
- running → `offline` ← `svc/unified-core/src/main.rs:632` · `main()`
- running → `offline` ← `svc/unified-core/src/main.rs:653` · `main()`
- 任意 → `running` ← `svc/plugin-registry/src/modules/plugin/handlers/runtime.rs:182` · `register_plugin()`
- 任意 → `stopped` ← `svc/plugin-registry/src/modules/plugin/handlers/runtime.rs:387` · `unregister_plugin()`

### `core.knowledge_bases.status`

值集：`active`

初始值：
- `active` ← `svc/ai/src/modules/ai_knowledge/service.rs:136` · `create_knowledge_base()`

### `ehs.qa_ehs_disease_cases.compensation_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `finance.core_finance_payment_items.write_off_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `gis.business_locations.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `gis.device_locations.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `gis.devices.status`


被判断过（说明有分支语义）：`active`

### `gis.factory_maps.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `gis.geodata.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `gis.geofences.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `gis.maps.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `gis.pipelines.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `gis.spatial_analysis.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `gis.warehouse_locations.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `hrm.salary_adjustments.approval_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `lims.inspection_processes.status`

值集：`active`

初始值：
- `active` ← `svc/lims/tests/integration_tests.rs:114` · `test_inspection_record_crud()`
- `active` ← `svc/lims/tests/integration_tests.rs:216` · `test_inspection_task_crud()`

### `lims.inspection_records.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `lims.inspection_tasks.status`

值集：`pending`、`in_progress`、`completed`

初始值：
- `pending` ← `svc/lims/tests/integration_tests.rs:122` · `test_inspection_record_crud()`
- `pending` ← `svc/lims/tests/integration_tests.rs:224` · `test_inspection_task_crud()`

迁移边：
- 任意 → `in_progress` ← `svc/lims/tests/integration_tests.rs:239` · `test_inspection_task_crud()`
- 任意 → `completed` ← `svc/lims/tests/integration_tests.rs:244` · `test_inspection_task_crud()`

### `lims.instruments.status`

值集：`active`、`archived`

初始值：
- `active` ← `svc/lims/tests/integration_tests.rs:68` · `test_instrument_crud()`
- `active` ← `svc/lims/tests/integration_tests.rs:166` · `test_instrument_calibration_crud()`

迁移边：
- 任意 → `archived` ← `svc/lims/tests/integration_tests.rs:85` · `test_instrument_crud()`

### `lims.lims_inspection_records.status`

值集：`completed`

初始值：
- `completed` ← `svc/lims/src/event_handlers/mod.rs:70` · `handle_qms_inspection_completed()`

### `lims.maintenance_records.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `lims.qa_lab_instruments.status`

值集：`normal`、`calibrated`

初始值：
- `normal` ← `svc/lims/src/modules/instrument.rs:242` · `create_instrument()`

迁移边：
- 任意 → `calibrated` ← `svc/lims/src/modules/instrument.rs:499` · `calibrate()`

### `lims.qa_lab_processes.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `lims.qa_lab_reagents.status`

值集：`normal`

初始值：
- `normal` ← `svc/lims/src/modules/reagent.rs:384` · `create_reagent()`

### `lims.qa_lims_analytes.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `lims.qa_lims_collection_tasks.status`

值集：`active`

初始值：
- `active` ← `svc/lims/src/modules/instrument_data/collection_tasks.rs:448` · `create_collection_task()`

### `lims.qa_lims_instrument_data.status`

值集：`pending`、`collected`

初始值：
- `pending` ← `svc/lims/src/modules/instrument_data/instrument_data_crud.rs:272` · `create_instrument_data()`
- `collected` ← `svc/lims/src/modules/instrument_data/collection_tasks.rs:116` · `trigger_collection()`

### `lims.qa_lims_parse_rules.status`

值集：`active`

初始值：
- `active` ← `svc/lims/src/modules/instrument_data/parse_rules.rs:249` · `create_parse_rule()`

### `lims.qa_lims_pt_corrective_actions.status`

值集：`pending`

初始值：
- `pending` ← `svc/lims/src/modules/proficiency_testing.rs:1609` · `create_corrective_action()`

### `lims.qa_lims_pt_plans.status`

值集：`planning`、`sample_received`、`testing`、`evaluated`

初始值：
- `planning` ← `svc/lims/src/modules/proficiency_testing.rs:495` · `create_plan()`

迁移边：
- 任意 → `sample_received` ← `svc/lims/src/modules/proficiency_testing.rs:919` · `receive_sample()`
- 任意 → `testing` ← `svc/lims/src/modules/proficiency_testing.rs:1169` · `submit_result()`
- 任意 → `evaluated` ← `svc/lims/src/modules/proficiency_testing.rs:1420` · `evaluate_result()`

### `lims.qa_lims_pt_samples.sample_status`

值集：`received`

初始值：
- `received` ← `svc/lims/src/modules/proficiency_testing.rs:895` · `receive_sample()`

### `lims.qa_lims_rfid_tags.status`

值集：`unused`、`assigned`

初始值：
- `unused` ← `svc/lims/src/modules/sample_barcode.rs:1157` · `create_rfid_tag()`

迁移边：
- 任意 → `assigned` ← `svc/lims/src/modules/sample_barcode.rs:1255` · `assign_rfid_tag()`
- 任意 → `unused` ← `svc/lims/src/modules/sample_barcode.rs:1337` · `unassign_rfid_tag()`

### `lims.qa_lims_sample_barcodes.status`

值集：`active`

初始值：
- `active` ← `svc/lims/src/modules/sample_barcode.rs:365` · `generate_barcode()`

### `lims.qa_lims_sync_records.status`

值集：`pending`

迁移边：
- 任意 → `pending` ← `svc/lims/src/modules/data_sync.rs:323` · `retry_sync()`

### `lims.qa_lims_uncertainty_projects.status`

值集：`draft`

初始值：
- `draft` ← `svc/lims/src/modules/uncertainty.rs:402` · `create_project()`

### `lims.samples.status`

值集：`received`

初始值：
- `received` ← `svc/lims/tests/integration_tests.rs:118` · `test_inspection_record_crud()`
- `received` ← `svc/lims/tests/integration_tests.rs:220` · `test_inspection_task_crud()`

### `mes.equipment_inspection_records.overall_status`

值集：`normal`、`abnormal`

初始值：
- `normal` ← `svc/mes/tests/integration_tests.rs:1938` · `test_equipment_inspection_record_crud()`

迁移边：
- 任意 → `abnormal` ← `svc/mes/tests/integration_tests.rs:1950` · `test_equipment_inspection_record_crud()`

### `mes.quality_records.quality_status`

值集：`pass`、`fail`

初始值：
- `pass` ← `svc/mes/tests/integration_tests.rs:1771` · `test_quality_record_crud()`

迁移边：
- 任意 → `fail` ← `svc/mes/tests/integration_tests.rs:1787` · `test_quality_record_crud()`

### `mobile.offline_operations.sync_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `mobile.photo_uploads.upload_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `pm.contract_milestones.payment_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `portal.portal_todos.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `qms.qa_fmea_items.action_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `rd.test_cases.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `rs.project_milestones.acceptance_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `unified_core.inter_module_sync.status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `wms.inbound_order_items.inspection_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `wms.inbound_order_items.quality_status`


被判断过（说明有分支语义）：`qualified`

### `wms.inbound_orders.inspection_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `wms.outbound_order_items.packing_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `wms.outbound_order_items.picking_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `wms.outbound_orders.packing_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

### `wms.outbound_orders.shipping_status`


> 写入时该列的值是绑定参数（`$n`），不是字面量，代码里也没有状态比较 —— 值域只能从调用方（接口入参 / 前端下拉）反查。这一列需要开发先补一句「谁传的、传什么」，业务才能确认。

## 复跑

```bash
python3 scripts/gen-status-flow-design.py --write
python3 scripts/gen-status-flow-design.py --check
```

`--check` 重新生成并与已存文件逐字比对。代码里的流转变了而文档没更新就 FAIL。
