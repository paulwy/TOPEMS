# 冻结候选：代码从不写、DB 有 DEFAULT 的 11 列（2026-11-30）

`status-undecided` 判出 11 列「表在用、代码从不写」。但查 `pg_attrdef` 后发现它们**全部有 DEFAULT**——代码不写，数据库自动填。所以结论修正为：

> 初始值已经定义，只是代码从不推进它。这不是「多余列」，是「半成品或纯标签」。

因此给出的是**冻结候选**而不是删列：先断言现有数据全等于 DEFAULT，再加`CHECK (col IN (默认值)) NOT VALID`。业务确认不流转时应用；要流转就别应用。

| 列 | 默认值 | 建在该列上的索引 |
| --- | --- | --- |
| `ai.document_chunks.embedding_status` | `pending` | — |
| `bi.analytics_sync_records.status` | `pending` | — |
| `finance.core_finance_payment_items.write_off_status` | `**无 DEFAULT**` | — |
| `gis.factory_maps.status` | `active` | — |
| `gis.spatial_analysis.status` | `completed` | — |
| `lims.maintenance_records.status` | `pending` | — |
| `lims.qa_lab_processes.status` | `active` | — |
| `lims.qa_lims_analytes.status` | `active` | — |
| `mobile.photo_uploads.upload_status` | `uploading` | — |
| `portal.portal_todos.status` | `pending` | — |
| `rd.test_cases.status` | `active` | — |

## 两种处理方式

- **确认不流转**：应用 `migrations_deferred/20261203000002_status_frozen_candidates.sql`，这一列从此只有默认值一种可能，讹误写入会被拦住
- **计划要流转**：不要动本文件，改为补流转代码（谁在什么条件下改它），再走正常约束流程

## 复跑

```bash
python3 scripts/gen-status-frozen-candidates.py --dsn "dbname=topems_prod" --write
python3 scripts/gen-status-frozen-candidates.py --check
```
