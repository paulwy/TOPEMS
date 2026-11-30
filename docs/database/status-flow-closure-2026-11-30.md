# 流转边值集闭合性（2026-11-30）

对 `status-flow-design` 里有值集的 14 列，扫一遍该服务内所有 `列 = '字面量'`（上下文须提到表名），检查是否全部落在迁移边值集内。生产代码与 `tests/` 分开算——测试里的字面量只是用例数据，不能当值域证据。

- 闭合 **7 列**：生产代码里出现的每个值都在集合里，且值集不是纯测试来的，可当闸门用
- 值集只来自测试 **5 列**：集合本身不可信，先别签
- 生产泄漏 **2 列**：生产代码在用集合外的值，签下去就是拒绝合法写入

## 闭合（可进候选）

| 列 | 值集 | 依据服务 | 测试里出现集合外值 |
| --- | --- | --- | --- |
| `bi.analytics_comparison_analyses.status` | `completed`, `draft`, `failed`, `running` | `analytics` | — |
| `bi.analytics_datasources.status` | `active`, `running` | `analytics` | — |
| `communication.core_notification_deliveries.status` | `failed`, `pending` | `communication` | — |
| `communication.core_notification_subscriptions.status` | `active`, `paused` | `communication` | — |
| `core.core_plugin_instances.runtime_status` | `offline`, `running`, `stopped` | `plugin-registry` | — |
| `lims.qa_lims_pt_plans.status` | `evaluated`, `planning`, `sample_received`, `testing` | `lims` | — |
| `lims.qa_lims_rfid_tags.status` | `assigned`, `unused` | `lims` | — |

## 值集只来自测试（不可信）

流转边全部抽自 `tests/`，说明这几个值只是用例里写过的，不代表生产口径。这里没有「泄漏」可言——集合本身就没依据。

| 列 | 测试里抽到的值集 | 依据服务 | 生产代码里实际出现的值 |
| --- | --- | --- | --- |
| `bi.reports.status` | `draft`, `published` | `analytics` | — |
| `lims.inspection_tasks.status` | `completed`, `in_progress`, `pending` | `lims` | — |
| `lims.instruments.status` | `active`, `archived` | `lims` | — |
| `mes.equipment_inspection_records.overall_status` | `abnormal`, `normal` | `mes` | — |
| `mes.quality_records.quality_status` | `fail`, `pass` | `mes` | `rejected` |

## 生产泄漏（先定这些值去留）

| 列 | 已有值集 | 生产代码里的值 |
| --- | --- | --- |
| `lims.qa_lab_instruments.status` | `calibrated`, `normal` | `svc/lims/src/modules/statistics.rs:156 writes calibration`<br>`svc/lims/src/modules/statistics.rs:164 writes maintenance`<br>`svc/lims/src/modules/statistics.rs:172 writes disabled` |
| `lims.qa_lims_instrument_data.status` | `collected`, `pending` | `svc/lims/src/modules/instrument_data/statistics.rs:50 writes parsed`<br>`svc/lims/src/modules/instrument_data/statistics.rs:57 writes parse_failed`<br>`svc/lims/src/modules/instrument_data/statistics.rs:76 writes active` |

## 复跑

```bash
python3 scripts/audit-status-flow-closure.py --write
python3 scripts/audit-status-flow-closure.py --check
```
