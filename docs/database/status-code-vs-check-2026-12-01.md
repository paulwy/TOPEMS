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
- 代码侧两种写入形态：
  - `SET col = 'v'`（更新）：读写判定与语句归属**直接复用** `audit-status-flow-closure.py` 的 `LIT` / `_lit_kind` / `_stmt_ctx`（importlib 按路径加载），避免两处口径漂移；
  - `INSERT INTO t (cols) VALUES ('v', …)`（建行初值）：按列清单与值位置配对取字面量，参数 `$1` 跳过，多行元组只取首组。
- 归属必须带 schema：`erp.suppliers` 与 `srm.suppliers` 同名不同表，只匹配表名会把 srm 的写入算到 erp 头上——探索阶段就这么误报了一条。
- 写入值 ∉ 允许集 → 违规（该语句执行即被 DB 拒绝）。

`--probe` 四分支自证：SET 与 INSERT 两形态各证双向——越界值必须命中，合规值必须放行。

## 检出与处置

108 条约束、107 组代码写入值（SET 75 + INSERT 32），越界 **4 组**，全部为真：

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
2. 参数化写入（`SET status = $n`、`VALUES ($1, …)`）不在扫描内——运行期才定值，静态扫不到，需要 AST 级分析或运行时断言。当前盲区 **310 处 `SET status = $n`**，脚本每次运行都会把数字打出来，不让它静默。所以「越界 0」的准确含义是**字面量写入越界 0**，不等于整体安全。四张修过的表已确认无参数化写 status。INSERT 的多行元组只取首组，全库这种形态个位数。
3. 收窄是对 20261202000007「21 值通用集」的修正。若后续再按列名自动铺通用集，同类问题会重演——第 56 条门禁就是为了在 push 前拦住它。
