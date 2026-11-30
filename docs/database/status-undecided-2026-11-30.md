# 值域空白列的决策单（2026-11-30）

来自 `status-flow-design` 里值集为空的 35 列：写入时值是绑定参数，后端没有字面量，也没有状态比较。这些列真正的问题不是「词表是什么」，而是「有没有人定义过它」。

判定只看客观证据：OpenAPI 契约、后端枚举、DTO 字段、页面代码，四个地方都翻了。

| 判定 | 列数 | 含义 |
| --- | --- | --- |
| has_contract | 3 | 契约或枚举里已给出取值 |
| contract | 1 | 契约里提到该字段但没给取值 |
| passthrough | 18 | 只出现在 DTO / SQL，无任何取值约束 |
| fe_only | 2 | 只在页面代码里出现 |
| unreferenced | 11 | 三处都没有，没有任何人定义过 |

## has_contract · 有契约（3 列）

| 列 | 表是否在代码里 | 证据 | 建议动作 |
| --- | --- | --- | --- |
| `gis.business_locations.status` | 在用 | `svc/gis/src/modules/business.rs`（sql）<br>`docs/api/ai-business-intelligence-openapi.yaml`（contract_enum） | 契约里已有取值，把枚举搬进后端 `*_status.rs` 并补 CHECK |
| `hrm.salary_adjustments.approval_status` | 在用 | `svc/hrm/src/modules/salary_adjustment_status.rs`（enum_def） | 契约里已有取值，把枚举搬进后端 `*_status.rs` 并补 CHECK |
| `lims.inspection_records.status` | 在用 | `svc/mes/src/modules/equipment_inspection_record_status.rs`（enum_def）<br>`apps/web/src/api/ehs/types/inspection.ts`（fe_type） | 契约里已有取值，把枚举搬进后端 `*_status.rs` 并补 CHECK |

## contract · 契约缺取值（1 列）

| 列 | 表是否在代码里 | 证据 | 建议动作 |
| --- | --- | --- | --- |
| `gis.devices.status` | 在用 | `svc/gis/src/modules/device.rs`（sql）<br>`docs/api/openapi.json`（contract） | 契约里出现过但没给取值，补一段 enum 即可 |

## passthrough · 纯透传（18 列）

| 列 | 表是否在代码里 | 证据 | 建议动作 |
| --- | --- | --- | --- |
| `ehs.qa_ehs_disease_cases.compensation_status` | 在用 | `svc/ehs/src/modules/occupational_disease.rs`（sql） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `gis.device_locations.status` | 在用 | `svc/gis/src/embedded.rs`（sql）<br>`svc/gis/src/modules/import_export.rs`（dto） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `gis.geodata.status` | 在用 | `svc/gis/src/modules/geodata.rs`（sql） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `gis.geofences.status` | 在用 | `svc/gis/src/modules/geofence.rs`（dto） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `gis.maps.status` | 在用 | `svc/gis/src/modules/map.rs`（sql）<br>`apps/web/src/components/integration/IntegrationMappingsPage.tsx`（fe_type） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `gis.pipelines.status` | 在用 | `svc/gis/src/modules/import_export.rs`（dto）<br>`svc/gis/src/modules/pipeline.rs`（sql） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `gis.warehouse_locations.status` | 在用 | `svc/gis/src/modules/import_export.rs`（sql）<br>`svc/gis/src/modules/warehouse.rs`（sql） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `pm.contract_milestones.payment_status` | 在用 | `svc/pm/src/models/contract.rs`（dto） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `qms.qa_fmea_items.action_status` | 在用 | `svc/qms/src/modules/fmea.rs`（sql） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `rs.project_milestones.acceptance_status` | 在用 | `svc/rd/src/models/project_milestone.rs`（dto）<br>`svc/rd/src/modules/project_milestone.rs`（sql）<br>`svc/rd/src/modules/project.rs`（sql） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `unified_core.inter_module_sync.status` | 在用 | `svc/wms/src/modules/data_sync.rs`（sql）<br>`svc/integration/tests/core_inter_module_sync_company_scope_tests.rs`（sql）<br>`svc/srm/src/modules/data_sync.rs`（sql） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `wms.inbound_order_items.inspection_status` | 在用 | `svc/wms/src/models/inbound_order.rs`（dto） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `wms.inbound_order_items.quality_status` | 在用 | `svc/wms/src/modules/inbound_order.rs`（sql） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `wms.inbound_orders.inspection_status` | 在用 | `svc/wms/tests/inbound_order_e2e.rs`（sql）<br>`svc/wms/src/models/inbound_order.rs`（dto）<br>`svc/wms/src/modules/inbound_order.rs`（sql） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `wms.outbound_order_items.packing_status` | 在用 | `svc/wms/src/models/outbound_order.rs`（dto）<br>`svc/wms/src/modules/outbound_order.rs`（sql） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `wms.outbound_order_items.picking_status` | 在用 | `svc/wms/src/models/outbound_order.rs`（dto）<br>`svc/wms/src/modules/outbound_order.rs`（sql） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `wms.outbound_orders.packing_status` | 在用 | `svc/wms/src/models/outbound_order.rs`（dto）<br>`svc/wms/src/modules/outbound_order.rs`（sql） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |
| `wms.outbound_orders.shipping_status` | 在用 | `svc/wms/src/models/outbound_order.rs`（dto）<br>`svc/wms/src/modules/outbound_order.rs`（sql） | 纯透传：补后端枚举 + 接口入参校验，否则谁都能写任意字符串 |

## fe_only · 仅前端（2 列）

| 列 | 表是否在代码里 | 证据 | 建议动作 |
| --- | --- | --- | --- |
| `communication.notification_channels.status` | 在用 | `apps/web/src/api/notification/channel.ts`（fe_type） | 前端自造取值：后端不认，需确认以后端还是前端为准 |
| `mobile.offline_operations.sync_status` | 在用 | `apps/web/src/api/mobile/offline.ts`（fe_type） | 前端自造取值：后端不认，需确认以后端还是前端为准 |

## unreferenced · 无人定义（11 列）

| 列 | 表是否在代码里 | 证据 | 建议动作 |
| --- | --- | --- | --- |
| `ai.document_chunks.embedding_status` | 在用 | — | 表在用，但这一列从来没被写过：大概率是多余的列，优先删 |
| `bi.analytics_sync_records.status` | 在用 | — | 表在用，但这一列从来没被写过：大概率是多余的列，优先删 |
| `finance.core_finance_payment_items.write_off_status` | 在用 | — | 表在用，但这一列从来没被写过：大概率是多余的列，优先删 |
| `gis.factory_maps.status` | 在用 | — | 表在用，但这一列从来没被写过：大概率是多余的列，优先删 |
| `gis.spatial_analysis.status` | 在用 | — | 表在用，但这一列从来没被写过：大概率是多余的列，优先删 |
| `lims.maintenance_records.status` | 在用 | — | 表在用，但这一列从来没被写过：大概率是多余的列，优先删 |
| `lims.qa_lab_processes.status` | 在用 | — | 表在用，但这一列从来没被写过：大概率是多余的列，优先删 |
| `lims.qa_lims_analytes.status` | 在用 | — | 表在用，但这一列从来没被写过：大概率是多余的列，优先删 |
| `mobile.photo_uploads.upload_status` | 在用 | — | 表在用，但这一列从来没被写过：大概率是多余的列，优先删 |
| `portal.portal_todos.status` | 在用 | — | 表在用，但这一列从来没被写过：大概率是多余的列，优先删 |
| `rd.test_cases.status` | 在用 | — | 表在用，但这一列从来没被写过：大概率是多余的列，优先删 |

## 怎么用

- `unreferenced` 与 `fe_only`：不需要业务确认值域，需要的是「这列留不留」的决定
- `passthrough`：需要开发补枚举 + 入参校验，业务只需点头值集
- `has_contract` / `contract`：值已经有了，纯属落地没做完，直接做

## 复跑

```bash
python3 scripts/gen-status-undecided-report.py --write
python3 scripts/gen-status-undecided-report.py --check
```

`--check` 只校验 `unreferenced` 那批仍零引用：一旦有人在代码里用了这些列，判定就过期了。
