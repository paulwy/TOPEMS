# 状态列死活裁决（2026-11-30）

E1 的 20 列，表有页面但列从未在界面出现。把它当「词表要不要定」来问是错的问题——先看这列到底有没有人写、有没有数据、前端有没有字段。判据见 `scripts/gen-status-dead-column-report.py` 顶部注释。

| 判定 | 列数 | 处理 |
| --- | --- | --- |
| 已落地约束（不在本裁决范围） | **0** | 已由 A/B/C/D 批落地，见 status-check-candidates |
| 整表已归档（表级处理替代列级） | **1** | 表已改名为 `_deprecated_*_20261130`（20261202000023），列级不再处理 |
| 有数据 · 现役字段 | **1** | 必须定值集，不能删；按实测值 + 写点字面量并集出约束 |
| 库里有同名枚举（值集权威，可直接进候选） | **1** | 值集取 `<schema>.<enum>` 的标签，不用问业务；写入口的参数化也被 enum 收口了 |
| 表在用 · 该列从未启用 | **1** | 不要删：表在产用，补前端展示/写入渠道后再定值集 |
| 零数据 · 写点全字面量（值集可直接推） | **1** | 值集从写点直接推，可直接进候选（无需业务逐列点头） |
| 零数据 · 写点含参数化（值集推不出完整集合） | **8** | 写入口是 `$N`，前端传什么写什么；必须业务给完整集合 |
| 零写 · 仅前端有字段 | **1** | 契约虚设：先删前端字段，或补后端写入路径 |
| 表在写别的列 · 这列没做 | **2** | 表是活的，这列缺实现；补写入后再定值集，别归档 |
| 零写但被读 · 读逻辑恒空转 | **1** | 不能删：后端在 SELECT/WHERE 用它，但从不写。先定补写入还是删这段读 |
| 零非空、零写、无前端字段 · 死列 | **3** | 建议删列或整表归档；留着只会让下一轮审计重复分类 |

## 整表已归档（表级处理替代列级）（1 列）

> 表已改名为 `_deprecated_*_20261130`（20261202000023），列级不再处理

| 列 | 表行数 | 该列非空 | 写点 | 前端字段 |
| --- | --- | --- | --- | --- |
| `plugin_finance.accounting_subjects.status` | 0 | 0 | `—` | `—` |

## 有数据 · 现役字段（1 列）

> 必须定值集，不能删；按实测值 + 写点字面量并集出约束

| 列 | 表行数 | 该列非空 | 写点 | 前端字段 |
| --- | --- | --- | --- | --- |
| `bi.analytics_datasources.status` | 4 | 4 | `svc/analytics/src/modules/bi/datasource.rs:662 SET(param)` | `—` |

## 库里有同名枚举（值集权威，可直接进候选）（1 列）

> 值集取 `<schema>.<enum>` 的标签，不用问业务；写入口的参数化也被 enum 收口了

| 列 | 表行数 | 该列非空 | 写点 | 前端字段 |
| --- | --- | --- | --- | --- |
| `bi.reports.status` | 0 | 0 | `svc/analytics/src/modules/report/report.rs:390 SET(param)` | `—` |

| 列 | 枚举类型 | 值集 |
| --- | --- | --- |
| `bi.reports.status` | `bi.report_status` | `draft`, `published`, `archived` |

## 表在用 · 该列从未启用（1 列）

> 不要删：表在产用，补前端展示/写入渠道后再定值集

| 列 | 表行数 | 该列非空 | 写点 | 前端字段 |
| --- | --- | --- | --- | --- |
| `hrm.employees.marital_status` | 20 | 0 | `—` | `—` |

## 零数据 · 写点全字面量（值集可直接推）（1 列）

> 值集从写点直接推，可直接进候选（无需业务逐列点头）

| 列 | 表行数 | 该列非空 | 写点 | 前端字段 |
| --- | --- | --- | --- | --- |
| `lims.qa_lims_analytes.status` | 0 | 0 | `svc/lims/src/modules/analyte.rs:387 SET(literal)` | `—` |

## 零数据 · 写点含参数化（值集推不出完整集合）（8 列）

> 写入口是 `$N`，前端传什么写什么；必须业务给完整集合

| 列 | 表行数 | 该列非空 | 写点 | 前端字段 |
| --- | --- | --- | --- | --- |
| `bi.analytics_datasets.status` | 0 | 0 | `svc/analytics/src/modules/bi/dataset.rs:598 SET(param)` | `—` |
| `core.knowledge_bases.status` | 0 | 0 | `svc/ai/src/modules/ai_knowledge/service.rs:177 SET(param)` | `—` |
| `gis.devices.status` | 0 | 0 | `svc/gis/src/modules/device.rs:322 SET(param)` | `—` |
| `lims.qa_lab_instruments.status` | 0 | 0 | `svc/lims/src/modules/instrument.rs:412 SET(param)` | `—` |
| `lims.qa_lab_reagents.status` | 0 | 0 | `svc/lims/src/modules/reagent.rs:605 SET(param)` | `—` |
| `lims.qa_lims_method_categories.status` | 0 | 0 | `svc/lims/src/modules/test_method.rs:993 SET(param)` | `—` |
| `lims.qa_lims_pt_plans.status` | 0 | 0 | `svc/lims/src/modules/proficiency_testing.rs:919 SET(param)` | `—` |
| `lims.qa_lims_test_methods.status` | 0 | 0 | `svc/lims/src/modules/test_method.rs:369 INSERT` | `—` |

## 零写 · 仅前端有字段（1 列）

> 契约虚设：先删前端字段，或补后端写入路径

| 列 | 表行数 | 该列非空 | 写点 | 前端字段 |
| --- | --- | --- | --- | --- |
| `wms.inbound_orders.inspection_status` | 0 | 0 | `—` | `apps/web/src/api/wms/types.ts` |

## 表在写别的列 · 这列没做（2 列）

> 表是活的，这列缺实现；补写入后再定值集，别归档

| 列 | 表行数 | 该列非空 | 写点 | 前端字段 |
| --- | --- | --- | --- | --- |
| `hrm.salary_adjustments.approval_status` | 0 | 0 | `—` | `—` |
| `lims.qa_lab_processes.status` | 0 | 0 | `—` | `—` |

## 零写但被读 · 读逻辑恒空转（1 列）

> 不能删：后端在 SELECT/WHERE 用它，但从不写。先定补写入还是删这段读

| 列 | 表行数 | 该列非空 | 写点 | 前端字段 |
| --- | --- | --- | --- | --- |
| `lims.qa_lims_audit_logs.status` | 0 | 0 | `—` | `—` |

## 零非空、零写、无前端字段 · 死列（3 列）

> 建议删列或整表归档；留着只会让下一轮审计重复分类

| 列 | 表行数 | 该列非空 | 写点 | 前端字段 |
| --- | --- | --- | --- | --- |
| `lims.inspection_tasks.status` | 0 | 0 | `—` | `—` |
| `lims.instruments.status` | 0 | 0 | `—` | `—` |
| `lims.samples.status` | 0 | 0 | `—` | `—` |

## 附：lims 新旧表并存（表级，顺带）

`lims` schema 里有 16 张没有 `qa_` 前缀的旧表，与另一套 `qa_` 前缀表并存。其中 **12 张零行、零代码引用**——这些都该整表归档，比逐列定词表彻底：

| 表 | 行数 | 代码引用文件数 | 建议 |
| --- | --- | --- | --- |
| `lims.ai_analyses` | 0 | 0 | 整表归档 |
| `lims.audit_logs` | 0 | 0 | 整表归档 |
| `lims.document_relations` | 0 | 0 | 整表归档 |
| `lims.inspection_processes` | 0 | 0 | 整表归档 |
| `lims.inspection_records` | 0 | 0 | 整表归档 |
| `lims.inspection_tasks` | 0 | 0 | 整表归档 |
| `lims.instrument_calibrations` | 0 | 0 | 整表归档 |
| `lims.instruments` | 0 | 0 | 整表归档 |
| `lims.lab_ledger` | 0 | 0 | 整表归档 |
| `lims.lims_inspection_records` | 0 | 1 | 有人用，逐表看 |
| `lims.lims_safety_tasks` | 0 | 2 | 有人用，逐表看 |
| `lims.maintenance_records` | 0 | 1 | 有人用，逐表看 |
| `lims.reagent_usages` | 0 | 0 | 整表归档 |
| `lims.reagents` | 0 | 0 | 整表归档 |
| `lims.samples` | 0 | 0 | 整表归档 |
| `lims.samples_tenant_null_backup_20260919` | 4 | 0 | 有人用，逐表看 |

## 复跑

```bash
python3 scripts/gen-status-dead-column-report.py --write
python3 scripts/gen-status-dead-column-report.py --check
```
