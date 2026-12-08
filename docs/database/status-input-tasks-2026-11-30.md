# 只写不读列的入参校验任务（2026-11-30）

共 30 列，既没有代码读取比较、也没有页面渲染。这类列**不问业务**——业务看不到它，答案只能是「随便」。

真实风险在调用方：接口传什么就写什么，而这一列没有消费者，错值永远不会暴露。所以治理动作落在**写它的那个 handler**，不是 DB 的 `CHECK`。

## 一、分布：9 列有更新 handler / 14 列只在插入时写 / 7 列无写语句

| 类型 | 动作 |
| --- | --- |
| handler（9） | 在该 handler 入参处限定枚举；DB 层不加 CHECK |
| insert_only（14） | 插入时校验；值集确定后可加 NOT VALID 约束 |
| none（7） | 无写语句，插入即 DB 默认值；先确认是否还有人要用，否则考虑删除 |

## 二、逐列任务

### BI 分析（1 列）

| 列 | 类型 | 写入点 | 动作 |
| --- | --- | --- | --- |
| `bi.analytics_comparison_results.status` | insert_only | `svc/analytics/src/modules/bi/comparison_analysis.rs` `run_comparison` | 插入时校验；值集确定后可加 NOT VALID 约束 |

### GIS 空间（7 列）

| 列 | 类型 | 写入点 | 动作 |
| --- | --- | --- | --- |
| `gis.business_locations.status` | handler | `svc/gis/src/modules/business.rs` `update_business_location`<br>`svc/gis/src/modules/business.rs` `create_business_location` | 在该 handler 入参处限定枚举；DB 层不加 CHECK |
| `gis.device_locations.status` | handler | `svc/gis/src/embedded.rs` `update_device_location`<br>`svc/gis/src/embedded.rs` `create_device_location` | 在该 handler 入参处限定枚举；DB 层不加 CHECK |
| `gis.geodata.status` | handler | `svc/gis/src/modules/geodata.rs` `update_geodata` | 在该 handler 入参处限定枚举；DB 层不加 CHECK |
| `gis.geofences.status` | handler | `svc/gis/src/modules/geofence.rs` `update_geofence`<br>`svc/gis/src/modules/geofence.rs` `create_geofence` | 在该 handler 入参处限定枚举；DB 层不加 CHECK |
| `gis.maps.status` | handler | `svc/gis/src/modules/map.rs` `update_map` | 在该 handler 入参处限定枚举；DB 层不加 CHECK |
| `gis.pipelines.status` | insert_only | `svc/gis/src/modules/import_export.rs` `insert_pipeline` | 插入时校验；值集确定后可加 NOT VALID 约束 |
| `gis.warehouse_locations.status` | insert_only | `svc/gis/src/modules/import_export.rs` `insert_warehouse_location` | 插入时校验；值集确定后可加 NOT VALID 约束 |

### 实验室 LIMS（12 列）

| 列 | 类型 | 写入点 | 动作 |
| --- | --- | --- | --- |
| `lims.inspection_processes.status` | none | — | 无写语句，插入即 DB 默认值；先确认是否还有人要用，否则考虑删除 |
| `lims.lims_inspection_records.status` | insert_only | `svc/lims/src/event_handlers/mod.rs` `handle_qms_inspection_completed` | 插入时校验；值集确定后可加 NOT VALID 约束 |
| `lims.qa_lab_inspection_reports.status` | handler | `svc/lims/src/modules/report.rs` `approve_report`<br>`svc/lims/src/modules/report.rs` `generate_report` | 在该 handler 入参处限定枚举；DB 层不加 CHECK |
| `lims.qa_lims_collection_tasks.status` | insert_only | `svc/lims/src/modules/instrument_data/collection_tasks.rs` `create_collection_task` | 插入时校验；值集确定后可加 NOT VALID 约束 |
| `lims.qa_lims_instrument_data.status` | insert_only | `svc/lims/src/modules/instrument_data/collection_tasks.rs` `trigger_collection` | 插入时校验；值集确定后可加 NOT VALID 约束 |
| `lims.qa_lims_method_validations.status` | insert_only | `svc/lims/src/modules/test_method.rs` `create_validation` | 插入时校验；值集确定后可加 NOT VALID 约束 |
| `lims.qa_lims_parse_rules.status` | insert_only | `svc/lims/src/modules/instrument_data/parse_rules.rs` `create_parse_rule` | 插入时校验；值集确定后可加 NOT VALID 约束 |
| `lims.qa_lims_pt_corrective_actions.status` | insert_only | `svc/lims/src/modules/proficiency_testing.rs` `create_corrective_action` | 插入时校验；值集确定后可加 NOT VALID 约束 |
| `lims.qa_lims_pt_samples.sample_status` | insert_only | `svc/lims/src/modules/proficiency_testing.rs` `receive_sample` | 插入时校验；值集确定后可加 NOT VALID 约束 |
| `lims.qa_lims_sample_barcodes.status` | insert_only | `svc/lims/src/modules/sample_barcode.rs` `generate_barcode` | 插入时校验；值集确定后可加 NOT VALID 约束 |
| `lims.qa_lims_sync_records.status` | handler | `svc/lims/src/modules/data_sync.rs` `retry_sync` | 在该 handler 入参处限定枚举；DB 层不加 CHECK |
| `lims.qa_lims_uncertainty_projects.status` | insert_only | `svc/lims/src/modules/uncertainty.rs` `create_project` | 插入时校验；值集确定后可加 NOT VALID 约束 |

### 仓储 WMS（1 列）

| 列 | 类型 | 写入点 | 动作 |
| --- | --- | --- | --- |
| `wms.inbound_order_items.inspection_status` | none | — | 无写语句，插入即 DB 默认值；先确认是否还有人要用，否则考虑删除 |

### 消息通知（1 列）

| 列 | 类型 | 写入点 | 动作 |
| --- | --- | --- | --- |
| `communication.notification_channels.status` | handler | `svc/communication/src/notification_push_config.rs` `toggle_channel` | 在该 handler 入参处限定枚举；DB 层不加 CHECK |

### 项目管理（1 列）

| 列 | 类型 | 写入点 | 动作 |
| --- | --- | --- | --- |
| `pm.contract_milestones.payment_status` | none | — | 无写语句，插入即 DB 默认值；先确认是否还有人要用，否则考虑删除 |

### 质量 QMS（1 列）

| 列 | 类型 | 写入点 | 动作 |
| --- | --- | --- | --- |
| `qms.qa_fmea_items.action_status` | none | — | 无写语句，插入即 DB 默认值；先确认是否还有人要用，否则考虑删除 |

### 研发（1 列）

| 列 | 类型 | 写入点 | 动作 |
| --- | --- | --- | --- |
| `rs.project_milestones.acceptance_status` | none | — | 无写语句，插入即 DB 默认值；先确认是否还有人要用，否则考虑删除 |

### 移动端（1 列）

| 列 | 类型 | 写入点 | 动作 |
| --- | --- | --- | --- |
| `mobile.offline_operations.sync_status` | handler | `svc/mobile/src/db/repository.rs` `db_update_offline_operation_status`<br>`svc/mobile/src/db/repository.rs` `db_create_offline_operation` | 在该 handler 入参处限定枚举；DB 层不加 CHECK |

### 平台核心（1 列）

| 列 | 类型 | 写入点 | 动作 |
| --- | --- | --- | --- |
| `unified_core.inter_module_sync.status` | insert_only | `svc/wms/src/modules/data_sync.rs` `record_sync_log` | 插入时校验；值集确定后可加 NOT VALID 约束 |

### 平台公共（2 列）

| 列 | 类型 | 写入点 | 动作 |
| --- | --- | --- | --- |
| `public.approval_records.new_status` | none | — | 无写语句，插入即 DB 默认值；先确认是否还有人要用，否则考虑删除 |
| `public.approval_records.previous_status` | none | — | 无写语句，插入即 DB 默认值；先确认是否还有人要用，否则考虑删除 |

### EHS（1 列）

| 列 | 类型 | 写入点 | 动作 |
| --- | --- | --- | --- |
| `ehs.qa_ehs_disease_cases.compensation_status` | insert_only | `svc/ehs/src/modules/occupational_disease.rs` `create_disease_case` | 插入时校验；值集确定后可加 NOT VALID 约束 |

## 口径

30 列纯内部 = 有更新 handler 9 + 只在插入时写 14 + 无写语句 7。

这三类的处置完全不同，不能混成一句「加约束」：

- `handler` 的 9 列：DB 加 `CHECK` 能兜住「代码写错」，但调用方传错值是在 handler 内部被转成合法值的可能更大，必须在入参处拦。
- `insert_only` 的 14 列：值只有插入那一刻决定，值集确定后加 `NOT VALID` 是安全的。
- `none` 的 7 列：连写都没有，`CHECK` 约束永远为真（除非有人改默认值）。这类要先回答「还有人要用这列吗」，否则是死列。

## 复跑

```bash
python3 scripts/gen-status-input-tasks.py --write
python3 scripts/gen-status-input-tasks.py --check
```
