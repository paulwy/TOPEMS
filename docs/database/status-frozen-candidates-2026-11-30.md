# 冻结候选：代码从不写、DB 有 DEFAULT 的 11 列（2026-11-30）

`status-undecided` 判出 11 列「表在用、代码从不写」。查 `pg_attrdef` 后发现其中 10 列有 DEFAULT——代码不写，数据库自动填。所以结论修正为：

> 初始值已经定义，只是代码从不推进它。这不是「多余列」，是「半成品或纯标签」。

但「有 DEFAULT」还不够说明能不能冻结。真正的判据是**这张表有没有画生命周期**：列清单里若有 `started_at`、`completed_at`、`actual_start_date`、`execution_time_ms`、`upload_progress`、`error_message` 这类过程痕迹列，说明这一列本来就要流转，默认值只是起点。给这种列加单值约束，等于把「流转没写」固化成数据库契约。

## 一、可冻结（terminal）：业务签字即可应用

判据是**表内没有任何过程痕迹列**——这一列只记录「这条配置是否生效」，没有推进语义。

| 列 | 默认值 | 状态 |
| --- | --- | --- |
| `gis.factory_maps.status` | `active` | 已应用 `20261202000015` |
| `lims.qa_lab_processes.status` | `active` | 已应用 `20261202000015` |
| `lims.qa_lims_analytes.status` | `active` | 已应用 `20261202000015` |
| `rd.test_cases.status` | `active` | 已应用 `20261202000015` |

「已应用」的列此后只有默认值一种可能，讹误写入会被拦住（`NOT VALID` 只约束新写入）；「待签字」的列确认不需要流转后，按同样方式单独提交迁移。

## 二、不能冻结，待补流转代码

这些表的列清单里**已经有过程痕迹列**，设计时就画了生命周期；`status` 的默认值只是起点，代码本该推进它却从不写。加单值约束就再也写不进推进值，所以本文件绝不包含它们。

| 列 | 默认值 | 过程痕迹列（证据） | 判定 |
| --- | --- | --- | --- |
| `ai.document_chunks.embedding_status` | `pending` | 表内存在过程痕迹列 embedding, embedding_model，默认值 'pending' 只是起点 | transient |
| `bi.analytics_sync_records.status` | `pending` | 表内存在过程痕迹列 completed_at, duration_ms, error_message, started_at，默认值 'pending' 只是起点 | transient |
| `finance.core_finance_payment_items.write_off_status` | **无 DEFAULT** | 表内存在过程痕迹列 write_off_by, write_off_date，且该列无 DEFAULT（连起点都没定义），先补 DEFAULT 再谈流转 | transient |
| `gis.spatial_analysis.status` | `completed` | 表内存在过程痕迹列 execution_time_ms, result_data, result_geometry，但默认值是完成态 'completed'，默认值设反了 | misdefault |
| `lims.maintenance_records.status` | `pending` | 表内存在过程痕迹列 actual_end_date, actual_start_date, conclusion, next_maintenance_date…，默认值 'pending' 只是起点 | transient |
| `mobile.photo_uploads.upload_status` | `uploading` | 表内存在过程痕迹列 upload_progress, uploaded_at，默认值 'uploading' 只是起点 | transient |
| `portal.portal_todos.status` | `pending` | 表内存在过程痕迹列 completed_at, due_date，默认值 'pending' 只是起点 | transient |

落地前要补：谁在什么条件下把这一列改到什么值。`misdefault` 那列还要先把 DEFAULT 改成起点值——它现在默认「已完成」，等于任务一创建就宣告结束。

## 三、无 DEFAULT 且代码从不写：删列

- 本轮无此类列

## 复跑

```bash
python3 scripts/gen-status-frozen-candidates.py --dsn "dbname=topems_prod" --write
python3 scripts/gen-status-frozen-candidates.py --check
```
