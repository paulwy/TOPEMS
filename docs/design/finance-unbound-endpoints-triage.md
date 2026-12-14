# finance 未绑定端点分流台账（池 v232）

- 日期：2026-12-09
- 数据源：`python3 scripts/rebuild-to-bind-pool.py --tag v232` → `artifacts/audit/orphan-review/v232-rebuild-master.csv`
- 范围：finance 的 108 条候选，其中 `internal_ref=spec-only`（死路由候选）75 条
- 目的：把 75 条从「一串数字」拆成可以直接执行的分组，标出「已核实」与「待业务裁决」，避免下一批动手时凭猜

## 结论摘要

这批 75 条里，**没有一条能像 BI 那样直接「补后端落库 + 接线」**：它们对应的能力后端全部已经实现，缺的是两种东西——
一是前端没建页（报表/对账/合规大模块，接线要建整页），二是**同一个能力存在两代实现/两套表**，
动哪一边都要先定「以谁为准」。后者占多数，属业务裁决，不是代码债。

| 组 | 条数（约） | 现状（已核实部分） | 建议 |
|---|---|---|---|
| 合并报表 | 8 | finance `generate` 501 且注释明确指向 ERP；ERP `POST /consolidation/reports/generate` **也是 501**（`reports.rs:136`，有测试断言 `code=501`）；finance `GET /reports/consolidated/{id}` 真读 `erp.consolidation_reports` | **上游阻塞，不动**。前端 `ConsolidationReportsPage` 的 `CONSOLIDATION_MODULE_AVAILABLE=false` 是正确止血，不要打开 |
| 账龄 | 7 | `/ar/aging`、`/aging/summary`、`/aging/payable` 三个 handler 都调 `FinanceService::get_aging_summary`（返回 `{receivable,payable,net_overdue,summary}`）；`/receivables/aging` 走 `get_receivable_aging`；`/aging/detail` 走 `get_aging_detail`（返回 `items[]`）；`/aging/trend` 走月度桶 | **待裁决 + 疑似结构错位**：前端 `receivablePayable.ts` 的 `/ar/aging` 期望 `{items[],total}`（按客户/供应商聚合），与后端返回结构不匹配，页面大概率显示空。要修先定期望形状 |
| 付款记录 | 5 | `/payments/{id}` 走 `update_payment`，落 `finance.core_finance_payments`；`/payment-records/{id}` 走 `update_payment_record`（`services/finance/payment_record.rs`），是另一套模型 | **两代实现并存，待裁决主/备** |
| 对账 | 12 | 前端 `api/finance/reconciliation.ts` 用 `/reconcile`（订单级：`/reconcile/{orderId}`、`/items`、`/auto`、`/confirm`）；后端 `/reconciliation/sessions` 是会话级另一套 | 两套并行，待裁决 |
| 合规 v51 | 11 | 前端有 `api/finance/riskV54.ts`（v54） | v51 / v54 两代，待裁决 |
| 现金流预测 | 5 | 前端有 `api/finance/forecastV53.ts`（v53） | v53 / 未标注版本那套，待比对 |
| 报表（item-details / year-over-year / period-over-period / export / export-batch / subscriptions） | ~15 | 前端 `report.ts`、`crmFinance.ts` 已用 `/reports/*` 的其它路径 | 逐条比对后再定 |
| 审批流程（submit/approve/reject/cancel） | 4 | 前端走审批中心任务级路径 | 大概率是「任务级审批 vs 单据级审批」等价，需逐条确认 |

## 已核实的证据（可直接引用）

1. **合并报表生成确实两处 501**
   - `svc/finance/src/modules/financial_reports.rs:686` `generate_consolidated_report` → `ApiResponse::not_implemented(...)`，注释写明「生成归属 ERP `POST /api/erp/consolidation/reports/generate`」。
   - `svc/erp/src/modules/consolidation/reports.rs:136` `generate_report` 同样 `not_implemented`，`:568` 的测试 `generate_returns_not_implemented_without_persisting` 断言 `code=501`；`:451` `publish_report` 也是 501。
   - 结论：整条合并报表链路缺「生成」这一环，前端 flag 关闭是对的；打开只会得到假按钮。

2. **账龄三个 handler 指向同一个 service 方法**
   - `get_ar_aging`（`mod.rs:7660`）、`get_aging_summary_handler`（`:6533`）、`get_ap_aging`（`:7698`）逐一核对，函数体都是 `service.get_aging_summary(tenant_id, txn)`。
   - `get_aging_summary`（`services/finance/aging.rs:32`）返回 `{receivable, payable, net_overdue, summary}`，不是分客户/供应商的 `items[]`。
   - 前端 `apps/web/src/api/finance/receivablePayable.ts:238/260` 的 `/ar/aging`、`/ap/aging` 期望 `{items:[{customer_id|supplier_id, total, current, over_30, over_60, over_90, over_180}], total}`。
   - 结论：**结构与期望不匹配**，且 `/aging/payable` 语义上是应付却返回应收+应付汇总，属实现层面的错位，不是「重复路径」这么简单。

3. **付款记录两套表**
   - `/payments/{id}` → `update_payment`（`services/finance/payment.rs:366`），SQL 明确 `FROM finance.core_finance_payments`。
   - `/payment-records/{id}` → `update_payment_record`（`services/finance/payment_record.rs:215`），独立模型与状态机（有 `active_editable` / `writtenoff_terminal_rejected` 等测试）。
   - 结论：两套并行表，删任何一套都影响在跑的数据，必须先定主。

## 为什么本轮不动手

- 需求「不造假实现」：这几组里接线都要建整页（报表中心、对账工作台、合规 v51 三块），不是补一个按钮能算的；
- 需要「代为拍板」的是业务主备关系（core_finance_payments vs payment_record、v51 vs v54、订单级 vs 会话级对账），拍错了会砍掉在用路径，这类不由代理单方面定；
- 唯一可以立刻做的是**修账龄返回结构**（让 `/ar/aging` 与前端期望对齐），但它同时涉及 `/ap/aging` 语义、`/aging/{summary,receivable,payable}` 三个并行路径的取舍，建议单独一批、先定期望形状再改。

## 下一批可选动作（按性价比排序）

1. **账龄结构对位**（1 批）：确认期望形状后，让 `/ar/aging`、`/ap/aging` 返回 `items[]` 聚合（新写两条聚合查询，复用 `finance.erp_receivables` / `finance.erp_payables` 的 `settlement_status`/`due_date`），前端账龄页随之可见真数据；顺带把 `/aging/{receivable,payable,summary}` 三条与 `/ar/aging`、`/ap/aging` 的关系定性（等价登记或下线）。
2. **报表组逐条比对**（1 批）：`item-details`、`year-over-year`、`period-over-period` 与前端 `report.ts` 现有方法对比，能判等价的登记 `fe-bind-pool-equivalent-paths.json`，不能的进「待建页」清单。
3. **合规 v51 / 现金流预测 v53**（1–2 批）：先读 v54/v53 前端页面覆盖了哪些能力，再决定 v51 那 11 条是否下线。

## 备注

- 本文只陈述核实结果，不改 `fe-bind-pool-non-frontend-exempt.json` / `fe-bind-pool-equivalent-paths.json`：这两份清单的口径分别是「有消费方但不在前端」和「前端在用、形态不同」，上面这些组两条都不满足（无消费方 + 前端没用等价形态），登记进去等于粉饰数字。
