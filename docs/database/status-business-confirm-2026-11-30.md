# 状态值域确认单（2026-11-30）

共 1 列需要业务给口径，全部是「勾选 + 填空」，不需要描述业务背景。

为什么只剩这些：其余列要么已经能从代码里推出完整词表（已进候选，只需签字），要么根本没有消费者在读（34 列里非业务项转开发侧入参校验），要么已在冻结候选里定过（22 列）。这 1 列是**有人会看到或代码会依赖、且至今没人定过值域**的部分。

已经从这份单子里剔掉 1 列——它们被判定为死列（零非空值、代码零写、前端无字段），问「允许哪些值」没有意义，先决定「删不删」：

　　`lims.samples.status`

确认方式：每行打勾，需要填值集的写出全部允许值。填完把这份文档交回，对应列就能生成 `NOT VALID` 约束候选。

---

## 财务插件（1 列）

### 1. 会计科目 · 状态

- 数据位置：`plugin_finance.accounting_subjects.status`
- 谁在写：svc/finance/src/modules/accounting_subjects.rs:424 `update_accounting_subject`
- 相关页面：`apps/web/src/schemas/finance/accountingSubject.ts`（该列目前未在页面渲染）

这个状态要不要在界面上展示给用户？
答：□ 要展示 → 允许的全部状态 = ____________________
　　□ 不展示 → 归为内部字段，不做数据字典约束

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
