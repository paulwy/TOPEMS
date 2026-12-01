# 代码写入值 ↔ DB CHECK 值域一致性（第四面）

日期：2026-12-01 ｜ 脚本：`scripts/audit-status-code-vs-check.py` ｜ 门禁：pre-push 第 56 条 `status-code-write-align`

## 为什么还要第四个面

值域闭合此前看三面，全绿也可能跑不起来：

| 面 | 问题 | 已有门禁 |
| --- | --- | --- |
| 一 | 列上到底有没有 CHECK | `status-*` 系列、catalog |
| 二 | 默认值是否落在自己的值集内 | `status-default-conflict` |
| 三 | 前后端值集是否一致 | `status-parity` |
| **四** | **代码写进去的值是否被 CHECK 接受** | **本轮新增** |

前三面绿而第四面红，结果就是「约束齐全、单测全过、一调接口 500」。无约束的测试库上单测还会假绿——`mes.quality_inspections` 的集成测试写 `status='passed'` 并断言成功，正是这种情况。

## 判据

- DB 侧：取 `status` / `state` 列上 `convalidated` 的全部 CHECK，解析允许值集（支持 `ARRAY[...]` 与 `'{a,b}'` 两种形态）。
- 代码侧：扫 `svc/**/*.rs` 的 `` SET col = 'v' `` 形态，读写判定与语句归属**直接复用** `audit-status-flow-closure.py` 的 `LIT` / `_lit_kind` / `_stmt_ctx`（importlib 按路径加载），避免两处口径漂移。
- 归属必须带 schema：`erp.suppliers` 与 `srm.suppliers` 同名不同表，只匹配表名会把 srm 的写入算到 erp 头上——探索阶段就这么误报了一条。
- 写入值 ∉ 允许集 → 违规（该语句执行即被 DB 拒绝）。

`--probe` 双分支自证：越界写 `scrapped` 必须命中 1 条；合规写 `passed` 必须计入 ok 且不报违规。

## 检出与处置

108 条约束、75 组代码写入值，越界 **4 组**，全部为真：

| 列 | 代码写入 | 原 CHECK | 权威值集来源 | 处置 |
| --- | --- | --- | --- | --- |
| `finance.erp_collection_records.status` | `confirmed` | 21 值通用集，缺 confirmed | `collection_status.rs` DB_VALUES（3 值） | 收窄为 3 值 |
| `finance.financial_reports.status` | `locked` | 21 值通用集，缺 locked | `financial_report_status.rs` DB_VALUES（5 值） | 收窄为 5 值 |
| `srm.suppliers.status` | `pending_approval` | 7 值，缺 pending_approval | `util.rs` SUPPLIER_STATES + `supplier.rs` 审批流 | 扩为 8 值 |
| `mes.quality_inspections.status` | `passed` | 9 值「工单类」集，与检验生命周期仅交集 `pending` | `inspection_status.rs` DB_VALUES（7 值） | 重建为 7 值 |

`mes.quality_inspections` 是最严重的一条：旧集 `cancelled/completed/in_progress/paused/pending/released/running/scheduled/transferred` 与代码的 `pending/inspecting/passed/failed/rework/scrapped/concession_received` 只重合 `pending`，**任一次检验判定都会 500**。该列的 CHECK 是批次1 用通用集自动派发的产物，说明「按列名自动铺通用集」这条路在语义专有的列上会失效。

迁移：`database/migrations/20261202000026_status_check_code_align.sql`（含逐列「越界行数 > 0 即 RAISE」前置断言，不静默改数据），回滚：`database/rollback/20261202000026_status_check_code_align.rollback.sql`。账本 `20261202000026`，本地 `_sqlx_migrations` 949 条。

配套：`svc/srm/src/shared/util.rs` 的 `SUPPLIER_STATES` 补 `pending_approval`，`SUPPLIER_TRANSITIONS` 补 `pending→pending_approval`、`pending_approval→approved/rejected`（原状态机不认这个状态，一旦接线就会拦自己的写入）。

## 验证

- 复跑：`越界 0 组`，rc=0。
- 反向探针（每列用 `ctid` 定位一行，事务内改 `bogus` 后 ROLLBACK）：四列全部 `violates check constraint`。
- 正向探针：`UPDATE mes.quality_inspections SET status='passed'` 执行成功（1 行），约束未误伤合法值。

## 残余

1. `finance.budgets.status` 的 `ck_budgets_exhausted_requires_depleted_budget` 是复合 CHECK（判断两列联动，不是值集枚举），解析失败属预期；该列不参与本判据。
2. 本判据只识别**字面量写入**（`SET status = 'x'`）。参数化写入（`SET status = $2`）与 `INSERT ... VALUES ('x')` 不在扫描内——后者与 `status-flow-closure` 的口径一致（INSERT 值集由迁移文件单独抽），前者需要 AST 级分析，暂不覆盖。四张表已确认无 `SET status = $` 形态。
3. 收窄是对 20261202000007「21 值通用集」的修正。若后续再按列名自动铺通用集，同类问题会重演——第 56 条门禁就是为了在 push 前拦住它。
