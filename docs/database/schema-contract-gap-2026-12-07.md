# runtime SQL contract 快照缺口勘查与补录清单（2026-12-07）

> 债③：`fixtures/full_schema_contract.sql` 滞后于迁移链，CI 在线 PREPARE 门禁报缺表 / 缺列。
> 本文件是**在线门禁 PREPARE 跑出的权威缺口清单**，不是静态 catalog 对照结果。
> 隔离分支 `fix/schema-contract-gap-20261207` 已按本清单增量补录快照并本地自检通过；未推送、未开 PR。

## 1. 基线与方法

| 项 | 取值 |
|---|---|
| 代码基线 | `origin/main` `0e61257aa`（feat(scm) 供应商考核榜到期紧迫度排序，#247） |
| 契约快照 | `fixtures/full_schema_contract.sql`，生成时间 `2026-12-03 09:01:39 +0800` |
| 门禁脚本 | `scripts/dev/check-runtime-sql-contract.py --all`（29 个运行时 crate，逐条 `PREPARE`） |
| 本地自检环境 | 项目 `.venv` + `psycopg2-binary 2.9.13`（Python 3.14.4 / pg 18.4，socket `/tmp`） |
| 复现步骤 | 隔离库导入快照 → `.venv/bin/python scripts/dev/check-runtime-sql-contract.py --all --db-url postgresql://xingzhai@/<db>?host=/tmp --json` |

**甄别口径**：每条 HARD 先按 SQLSTATE 分级，再回 `database/migrations/` 核对对象是否已由迁移落地。
- 迁移链已建、快照未纳入 → **快照滞后**（补录快照可解）。
- 迁移链也无 / 类型推断冲突 → **代码债**（快照补录不能解，单列）。

## 2. 结论汇总

| 分类 | SQLSTATE | 唯一对象 | 首轮 HARD 条数 | 定性 |
|---|---|---|---|---|
| 缺表 / 缺视图 | 42P01 | 21 | 189 | 快照滞后，补录可解 |
| 缺列 | 42703 | 6（另 1 列被遮蔽，见注） | 70 | 快照滞后，补录可解 |
| 参数类型推断冲突 | 42P08 | 1 | 1 | 代码债，快照补录不解 |
| **合计** | — | **28** | **260** | — |

分 crate 首轮 HARD：finance 112、scm 116、communication 10、ai 8、unified-core 7、erp 7；其余 23 个 crate 全绿。

> 注：`remaining_amount` 与 `applied_amount` 出现在同一条 SQL，首轮 PREPARE 只先报缺失的 `applied_amount`；补录 `applied_amount` 后第二轮才暴露出 `remaining_amount`，故首轮清单未单列，属被遮蔽缺口（详见第 4 节）。

> 快照生成于 12-03 09:01，下列迁移版本均在其后落地（12-03 17:00 起至 12-06 09:20），快照未纳入属预期滞后。

## 3. 表级缺口（21 张，42P01，189 条）

| 关系 | crate | 条数 | 落地迁移 |
|---|---|---|---|
| `communication.notification_push_subscriptions` | communication | 7 | `20261204090000_web_push_subscriptions.sql` |
| `communication.web_push_settings` | communication | 3 | `20261204090000_web_push_subscriptions.sql` |
| `finance.erp_collection_allocations` | finance | 16 | `20261204200000_finance_b1_allocation_prepayment.sql` |
| `finance.erp_customer_prepayments` | finance | 22 | `20261204200000_finance_b1_allocation_prepayment.sql` |
| `finance.erp_prepayment_applications` | finance | 7 | `20261204390000_finance_prepayment_applications.sql` |
| `finance.erp_refund_records` | finance | 14 | `20261204420000_finance_refund_records.sql` |
| `public.core_doc_document_checkouts` | unified-core | 4 | `20261203170000_doc_checkouts_relocate_collaborator_owner.sql` |
| `scm.po_health_actions` | scm | 33 | `20261204340000_scm_po_health_actions.sql` |
| `scm.po_health_alert_prefs` | scm | 3 | `20261204510000_scm_po_health_alert_prefs.sql` |
| `scm.po_health_closure_audits` | scm | 6 | `20261204440000_scm_po_health_closure_audits.sql` |
| `scm.po_health_due_requests` | scm | 5 | `20261204500000_scm_po_health_due_requests.sql` |
| `scm.po_health_escalation_notices` | scm | 11 | `20261204460000_scm_po_health_escalation_notices.sql` |
| `scm.po_health_followup_escalations` | scm | 3 | `20261205030000_scm_po_health_followup_escalations.sql` |
| `scm.po_health_followups` | scm | 16 | `20261204530000_scm_po_health_followups.sql` |
| `scm.po_health_owner_pings` | scm | 3 | `20261204520000_scm_po_health_owner_pings.sql` |
| `scm.po_health_receipt_escalations` | scm | 8 | `20261205050000_scm_po_health_receipt_escalations.sql` |
| `scm.po_health_reminder_receipts` | scm | 1 | `20261204480000_scm_po_health_reminder_receipts.sql` |
| `scm.po_health_reminders` | scm | 7 | `20261204351000_scm_po_health_reminders.sql` |
| `scm.po_health_snapshots` | scm | 3 | `20261204490000_scm_po_health_snapshots.sql` |
| `scm.po_health_supplier_receipts` | scm | 8 | `20261205040000_scm_po_health_supplier_receipts.sql` |
| `scm.po_health_supplier_reviews` | scm | 9 | `20261206070000_scm_po_health_supplier_reviews.sql` |

## 4. 列级缺口（7 列；首轮 6 列 70 条，42703）

| 关系.列 | crate | 报错条数 | 落地迁移 | 识别轮次 |
|---|---|---|---|---|
| `finance.erp_receivables.settlement_status` | finance | 22 | `20261203171000_finance_ar_collection_writeback.sql` | 首轮 |
| `finance.erp_collection_records.applied_amount` | finance | 15 | `20261204200000_finance_b1_allocation_prepayment.sql` | 首轮 |
| `finance.erp_collection_records.receivable_id` | finance | 15 | `20261203171000_finance_ar_collection_writeback.sql` | 首轮 |
| `finance.erp_collection_records.remaining_amount` | finance | 10 | `20261204200000_finance_b1_allocation_prepayment.sql` | 第二轮（被遮蔽） |
| `erp.announcements.category` | erp | 7 | `20261206092000_erp_announcement_category.sql` | 首轮 |
| `public.core_doc_document_collaborators.created_by` | unified-core | 3 | `20261203170000_doc_checkouts_relocate_collaborator_owner.sql` | 首轮 |
| `ai.qa_history.user_id` | ai | 8 | `20261204330000_ai_qa_history_user_scope.sql` | 首轮 |

> 条数已跨表别名（`c.` / `s.`）与 schema 前缀变体归并。`remaining_amount` 与 `applied_amount` 同属迁移 `20261204200000` 的配套派生列，同一条 SQL 中首轮被 `applied_amount` 报错遮蔽，补录后第二轮 PREPARE 才单独暴露。

## 5. 非快照债（代码债，1 条，42P08）

| 位置 | SQLSTATE | 报错 | 定性 |
|---|---|---|---|
| `svc/finance/src/services/finance/prepayment.rs:1103` | 42P08 | `inconsistent types deduced for parameter $3` | 代码 bind 类型债 |

- SQL：`INSERT INTO finance.core_finance_vouchers (...) VALUES ($1,$2,$3,...,$3,...,$1)`，`$3` 同时绑定 `company_id`（uuid）与 `created_by`（text），参数类型无法一致推断。
- 表与列均在快照中（PREPARE 走到参数推断阶段才报错），**补录快照不能解**；需代码拆分占位符或对齐两列类型。归 finance 代码债批次，不在快照补录范围。

## 6. 补录实施与自检结果

- **分支**：隔离 worktree `/tmp/topems-contract-fix`，分支 `fix/schema-contract-gap-20261207`（基于 `origin/main` `0e61257aa`）。
- **补录方式**：从重建全量基准库 `pg_dump --schema-only --no-owner --no-privileges --no-comments` 抽取 21 张表最终结构（含约束 / 索引 / RLS / POLICY）增量并入；7 列按基准库 `information_schema` 权威类型并入既有表块。**只增不删**，未用残缺库 dump 覆盖。
- **diff 口径**：快照文件 `502 insertions / 2 deletions`；2 处删除均为既有尾列补尾逗号（`tenant_id uuid`、`deleted_at timestamp with time zone`），无对象或列丢失。
- **自检**：隔离库 `topems_fix_check` 导入补录快照 `ON_ERROR_STOP=1` 通过；重跑门禁 `--all`：

| 阶段 | 总 HARD | 42P01 缺表 | 42703 缺列 | 42P08 代码债 |
|---|---|---|---|---|
| 补录前（main 基线） | 260 | 189 | 70 | 1 |
| 补录后 | **1** | 0 | 0 | 1 |

> 补录后仅剩第 5 节 1 条 42P08 代码债；快照滞后类缺表 / 缺列全部清零。`remaining_amount` 10 条首轮被同 SQL 内 `applied_amount` 报错遮蔽，第二轮自检中闭环。

## 7. 排除与口径说明

- 已排除：表名含 `_deprecated` 的归档下线表、`*_sqlx_migrations` 账本表、`archive` / `_sqlx_test` / 系统 schema。
- 未采用静态 catalog 差集：11-18 基线至现快照之间存在多轮 schema 归属归一，按 `schema.table` 键对照会产生跨 schema 同名噪音；故本清单只认在线 PREPARE 的 HARD 明细。
- 快照多出的对象（归档下线表 / 视图 / 归属归一噪音）不在本清单范围；补录只增不删，不得用残缺库 dump 反向覆盖。

## 8. 后续动作

1. **待授权推送 / 开 PR**：补录分支本地自检已过；推送与开 PR 属外部写操作，待确认后执行。PR 须带本清单文档。
2. **代码债**：第 5 节 `prepayment.rs:1103` 参数类型冲突另立 finance 代码债批次。
3. **防线**：`scripts/db/refresh-schema-fixture.sh` 已补 fail-closed 前置校验（源库现役表须覆盖快照现役表，残缺库拒绝覆盖；逃生口 `ALLOW_INCOMPLETE=1`）。
4. 本地自检环境：`.venv`（psycopg2-binary）已就绪；隔离检查库 `topems_fix_check`、基准库 `topems_baseline_dump` 为 scratch，可随时 drop。
