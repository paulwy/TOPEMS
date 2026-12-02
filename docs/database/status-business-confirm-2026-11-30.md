# 状态值域确认单（2026-11-30）

**0 列待确认 —— 已清零。**

原本列在这里的 34 列走完了三条路：能从代码/前端/库默认值推出值集的直接落地约束；判定为死列或整表归档的处理掉表或列；剩下无写入点、无前端字段的归「内部字段」，等有写入路径再定。业务侧不再需要回答任何问题。

已经从这份单子里剔掉 2 列——它们被判定为死列（零非空值、代码零写、前端无字段），问「允许哪些值」没有意义，先决定「删不删」：

　　`lims.samples.status`、`plugin_finance.accounting_subjects.status`

确认方式：每行打勾，需要填值集的写出全部允许值。填完把这份文档交回，对应列就能生成 `NOT VALID` 约束候选。

---

## 已清零

这份单子已经没有待确认项。0 列于 `20261202000024`（G 批）按代码既有值集落地，2 列归「内部字段」不落约束：

　　**已落地（G 批）**：

　　**内部字段（无写入点、无前端字段，等有写入路径再定）**：`hrm.employees.marital_status`、`wms.inbound_orders.inspection_status`

　　**死列/归档（表级或列级处理）**：`lims.samples.status`、`plugin_finance.accounting_subjects.status`

---

## 回收之后

这份表填回来，每列按答案走两条路：

1. 给了完整状态集 → 进 `migrations_deferred/` 生成 `ADD CONSTRAINT ... NOT VALID`，与已有 39 列候选同批签字
2. 答「不展示、归为内部字段」 → 从字典治理里剔除，改为该 handler 的入参校验任务

## 复跑

```bash
python3 scripts/gen-status-business-confirm.py --write
python3 scripts/gen-status-business-confirm.py --check
```
