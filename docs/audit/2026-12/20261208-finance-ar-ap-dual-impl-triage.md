# finance 应收应付「双表双实现」诊断

日期：2026-12-08
触发：finance 列表收口第三批发现 `payable::list_payables`、`receivable::list_receivables` 无路由调用，线上 `/payables`、`/receivables` 走 `operational.rs` 且查 `finance.payables` / `finance.receivables`，而 service 层查 `finance.erp_payables` / `finance.erp_receivables`。
范围：仅诊断，不改代码、不迁数据。

## 一、结论

不是「同一功能的重复实现」，而是**三条独立链路并存，且互不连通**：

| # | 链路 | 表 | 入口 | 写入方 | 数据量 |
|---|---|---|---|---|---|
| A | 前端应收应付管理页 | `finance.receivables` / `finance.payables` | `operational.rs`：`/api/finance/{receivables,payables}` 全套 CRUD + 审批 | 仅 `operational.rs` | 各 1 行（QA 造） |
| B | ERP 应收台账 | `finance.erp_receivables` | 无独立列表端点（`list_receivables` 未接线） | `collection.rs`（回款登记、核销）、`prepayment.rs`、`aging.rs` | 5 行（QA 造） |
| C | ERP 应付台账 | `finance.erp_payables` | 无路由 | `payable.rs` 的 CRUD（无调用点）、`aging.rs` | 0 行 |
| D | **ERP 服务自有台账** | `erp.receivables` / `erp.payables`（erp schema，14 列） | `svc/erp` 事件消费者，无前端 | `SalesOrderApproved` / `PurchaseOrderApproved` INSERT；`PaymentReceived` / `PaymentMade` 置 paid | 0 / 0 |

D 是本文初稿漏掉的一层，也是「erp 与财务模块如何区分」的关键，见 §五。

A 偏「项目/合同维度的应收应付单 + 审批流」，B/C 偏「ERP 台账（编号、结算状态、回款核销）」。列结构差异大，不是改名级别的重复：

- `payables` 独有：`invoice_number`、`project_id`、`contract_id`、`amount_paid`、`remaining_amount`、`payment_schedule`、`approved_at`、`approver_id`（20 列）
- `erp_payables` 独有：`payable_no`、`currency`、`supplier_id`、`invoice_no`、`created_by`、`paid_at`、`description`（19 列）
- `receivables` 独有：`invoice_number`、`project_id`、`contract_id`、`project_name`、`amount_received`、`paid_amount`、`remaining_amount`、`payment_schedule`、`approved_at`、`approver_id`（21 列）
- `erp_receivables` 独有：`receivable_no`、`customer_id`、`invoice_no`、`currency`、`description`、`created_by`、`settlement_status`（18 列）

两对表无字段类型冲突，只是「业务单」与「台账」两种建模。

## 二、实测证据（生产 `topems_prod`，版本 `3cb11c7c8`）

表水位与创建时间：

| 表 | 行数 | 最早 | 最新 | 说明 |
|---|---|---|---|---|
| `finance.payables` | 1 | 2026-12-06 | — | `QA26-PINV-2612-001`，48,000，`approved` |
| `finance.erp_payables` | 0 | — | — | 从未写入 |
| `finance.receivables` | 1 | 2026-12-06 | — | `QA26-SINV-2612-001`，120,000，`approved` |
| `finance.erp_receivables` | 5 | 2026-12-06 | 2026-12-07 | `AR2026120001`…`0005`，含 4 条「QA26 D3 复测客户」126 元 |
| `finance.erp_collection_records` | 2 | 2026-11-27 | 2026-12-06 | 回款单 |

`pg_stat_user_tables`：`payables` seq_scan 32、`receivables` 32、`erp_receivables` 19、`erp_payables` 7；写入计数 `erp_payables` 全 0。

接口（`qa26_admin`）：

- `GET /api/finance/payables` → 200，1 条，字段 `invoice_number / paid_amount / project_id / contract_id / payment_schedule / status…`
- `GET /api/finance/receivables` → 200，1 条，字段 `invoice_number / received_amount / project_name / remaining_amount…`
- `GET /api/finance/payables/aging?direction=payable` → 200，**四个账龄桶全 0**
- `GET /api/finance/receivables/aging?direction=receivable` → 200，0-30 天 **504.00 元 / 4 条**（来自 `erp_receivables`）

## 三、缺陷清单

**1. 前端字段与接口字段错配（P1，用户可见）**

`FinanceReceivablePayablePage` 用 `receivableSchema` / `payableSchema` 渲染，数据源是 `GET /receivables` / `/payables`（链路 A），但两个 schema 的字段名按 ERP 口径（`api/erp/types.ts` 的 `SalesInvoice` / `PurchaseInvoice` 类型）定义：

- `payableSchema` 11 字段，`payable_no`、`invoice_no`、`currency`、`balance`、`payment_progress` 在响应里**不存在**（后端是 `invoice_number`，也没有 currency/balance）
- `receivableSchema` 11 字段，`receivable_no`、`invoice_no`、`currency`、`balance`、`settlement_status`、`collection_progress` **不存在**

后果：列表和详情的编号、币种、余额、结算状态、进度列全是空白，只有 `customer_name` / `amount` 这类同名字段有值。编辑表单里 `invoice_no` 是必填项，而提交到 `/payables` 时后端认的是 `invoice_number`，创建可能因缺字段被拒。

**2. 回款链路与应收页不互通（P1，功能断链）**

`collection.rs:890` 起，回款登记按 `receivable_id` 查 `finance.erp_receivables … FOR UPDATE`，再回写 `received_amount`；`prepayment.rs`、`collection.rs` 的核销也都在 erp 表上。而前端应收页创建、展示的是 `finance.receivables`。**在页面上新建的应收单，无法用于回款登记**——回款单选不到它，`erp_receivables` 也不会有对应记录。

**3. 应付账龄恒空（P2）**

`aging.rs` 的 payable 分支读 `erp_payables`（0 行），而应付数据只在 `finance.payables`。实测四个桶全 0；即使页面录了应付单，应付账龄也不会体现。应收侧因为 erp 表有 5 行，账龄有数，刚好掩盖了这个问题。

**4. `erp_payables` 与 `payable.rs` 是死代码（P2）**

`payable.rs` 29 处 SQL（列表、详情、创建、更新、软删、统计、测试造数），`list_payables` / `get_payable` 等 6 个方法无任何路由调用（`grep '\.list_payables('`、`\.list_receivables(` 只命中定义自身）；`erp_payables` 全生命周期 0 写入。第三批把这些 SQL 参数化了，属于「给死代码做优化」，价值为预防性。

## 四、建议（按优先级）

**P1a 前端字段对齐（0.5 天，独立 PR，不动后端语义）**

- `invoice_no` → `invoice_number`（两侧 schema，含表单必填校验）
- 后端不返回的 `currency` / `balance` / `settlement_status` / `collection_progress`：先删列，或后端补齐（补 `balance = amount - paid_amount`、`currency` 常量默认）。倾向**后端补派生字段**，因为这几列是业务上真正要看的。
- `payable_no` / `receivable_no`：后端无此列。若保留展示，需在 `operational.rs` 的创建路径生成编号（`PY`/`AR` + 日期序列），属于功能开发，需单独确认。

**P1b 应收应付收敛（修正口径：以 finance 单据为真源）**

`finance.receivables` / `finance.payables` 保留为财务唯一单据表（人工录单、合同、审批、收款计划）。`finance.erp_receivables` / `finance.erp_payables` 是 finance 服务内对 ERP 台账的私有复刻，不在 ERP 事件契约内，应废弃：回款、预付、核销、账龄的 SQL 全部改读写 `finance.receivables` / `finance.payables`（账龄的应收分支同理）。ERP 侧 `erp.receivables` / `erp.payables` 继续由事件消费者维护，finance 只通过发布 `PaymentReceived` / `PaymentMade` 驱动，**不跨 schema 直写**（`schema_boundary.json` 的 `cross_write_schemas` 只有 `master_data`，finance 写 erp 属违规）。

## 五、模块边界复核（erp 与 finance 的区分）

初稿的推论「finance 里有 `erp_*` 表，所以应收应付应该统一到 `erp_*`」是错的，漏查了 `svc/erp` 自有 schema。补齐后是**三套并存**，且各有明确的归属：

| # | 表 | schema 所有者 | 列数 | 行数 | 写入方 | 前端入口 |
|---|---|---|---|---|---|---|
| D | `erp.receivables` / `erp.payables` | `svc/erp` | 14 | 0 / 0 | 事件消费者：订单审批 INSERT；收付款事件置 `paid` 并累加 | 无 |
| A | `finance.receivables` / `finance.payables` | `svc/finance` | 20 / 21 | 1 / 1 | `operational.rs` CRUD + 审批 | `FinanceReceivablePayablePage` |
| B/C | `finance.erp_receivables` / `finance.erp_payables` | `svc/finance` | 18 / 19 | 5 / 0 | `collection` / `prepayment` / `aging` / `payable`（私有，绕过事件） | 无 |

边界规则（`scripts/schema_boundary.json`）：`finance.allow: ["erp","hrm"]`、`erp.allow: [...,"finance",...]` 都是**只读**授予；`cross_write_schemas` 只有 `master_data`。实际代码里两侧互读都是 0 处——登记的权限在空转，说明这两个模块目前没走跨域读，只靠事件。

已有的跨模块契约只有事件：

- `svc/erp/src/event_handlers/mod.rs:404,506`：`SalesOrderApproved` → `INSERT erp.receivables`，`PurchaseOrderApproved` → `INSERT erp.payables`
- 同文件 `:1106,1254`：`PaymentReceived` → `UPDATE erp.receivables` 置 `paid` 并累加 `received_amount`；`PaymentMade` → `erp.payables` 同理
- 发布方是 finance：`svc/finance/src/modules/mod.rs:5012` 注释写明「收款创建 → PaymentReceived 事件（激活 erp 应收核销 / crm 账单核销 / finance 收款记录）」，2026-09-08 补齐发布
- `svc/erp/src/modules/receivable_status.rs` 明确 `erp.receivables.status` 只有 `pending` / `paid` 两态，「写入方只有事件消费者」

所以正确分层是：**ERP 台账（`erp.*`，订单/收付款事件的投影）← 财务单据与收付款（`finance.*`，事件源）**。`finance.erp_*` 是夹在中间、绕过事件契约的私有复刻，名字带 erp 但两边零引用，它才是该废弃的一套；上一版「把 handler 切到 `finance.erp_*`」的建议因此推翻。

## 六、不做的事

- 不迁移数据：三套表各 ≤5 行且为 QA 造，没有真实业务数据，迁移收益为零。
- 不重命名表：`erp_*` 保留原名直到废弃完成，改动面控制在 finance 内部 SQL + 前端 schema。
- 不动 `aging.rs` 的白名单式表名拼接（第三批已判保留）。
- 不让 finance 直写 `erp.*`：跨 schema 写入不在白名单内，也不该为省一次事件而破例。

## 七、待拍板

1. 是否按「`finance.receivables` / `payables` 为财务唯一单据表，废弃 `finance.erp_*`，核销回写走 `PaymentReceived` / `PaymentMade` 事件，ERP 台账仅由 `svc/erp` 事件消费者维护」执行。若同意，按 P1a → P1b → P2 一次做完，走「改代码 → check/clippy → 打包部署 → 接口实测 → 文档 → PR」流程。
2. 若不同意废弃 `finance.erp_*`（例如希望 finance 侧保留独立的应收台账口径），则退化为最小修复：只做 P1a 字段对齐，`finance.erp_*` 与 `erp.*` 的分工写进模块文档，不再动 handler。

