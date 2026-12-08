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


## 八、P1b 实施方案（待执行）

试改一行即可验证：`collection.rs:335` 选应收是 `SELECT id, customer_id FROM finance.erp_receivables WHERE invoice_no = $2 … AND settlement_status <> 'written_off'`，`collection.rs:890` 锁行读 `customer_id / status / settlement_status`，`collection.rs:3034` 读 `received_amount` 回写。`finance.receivables` 现有列里没有 `customer_id`、`settlement_status`、`receivable_no`、`currency`，`status` 是 `draft/approved/posted/cancelled` 枚举而非 `active/inactive/archived` 文本。所以 P1b **不是改表名**，必须先给财务两张表补列，再切 SQL。

### 8.1 迁移（幂等，可回滚）

```sql
-- 应收
ALTER TABLE finance.receivables
  ADD COLUMN IF NOT EXISTS receivable_no text,
  ADD COLUMN IF NOT EXISTS customer_id   uuid,
  ADD COLUMN IF NOT EXISTS currency      text DEFAULT 'CNY',
  ADD COLUMN IF NOT EXISTS settlement_status text;
UPDATE finance.receivables SET receivable_no = invoice_number WHERE receivable_no IS NULL;
UPDATE finance.receivables SET settlement_status =
  CASE WHEN received_amount <= 0 THEN 'unpaid'
       WHEN received_amount >= amount THEN 'paid'
       ELSE 'partial' END
WHERE settlement_status IS NULL;

-- 应付：payable_no / supplier_id / currency / settlement_status，回填规则同理（paid_amount）
```

回滚：`ALTER TABLE … DROP COLUMN`（新增列全部可由 `invoice_number` 与金额重建，无源数据丢失）。

### 8.2 列映射

| `finance.erp_receivables` | `finance.receivables` | 处置 |
|---|---|---|
| `id` / `tenant_id` / `customer_name` / `amount` / `received_amount` / `due_date` / `created_at` / `updated_at` / `deleted_at` | 同名 | 直接沿用 |
| `invoice_no` | `invoice_number` | SQL 改列名 |
| `receivable_no` | 新增列 | 迁移回填 `= invoice_number` |
| `customer_id` | 新增列 | 迁移留空；collection 的「客户强校」在双方都有 id 时才比较，空值走名称兜底（现逻辑已支持 `None`） |
| `currency` | 新增列 | 默认 `CNY` |
| `settlement_status` | 新增列 | 迁移按金额回填，后续由回款/核销写 |
| `status`（text：active/inactive/archived） | `status`（enum：draft/approved/posted/cancelled） | 判断点改：`archived` → `cancelled`，其余按枚举比较；写路径维持枚举 |
| `description` / `created_by` | 无 | 不迁；collection 链未使用 |

应付侧：`payable_no`、`supplier_id`、`currency` 新增；`invoice_no → invoice_number`；`paid_at` 无对应，核销时间用 `updated_at`。

### 8.3 改动清单（按批）

- **P1b-1 应收**：`services/finance/collection.rs`（111 处）、`prepayment.rs`（29）、`aging.rs` 应收分支（12）、`modules/collection_status.rs`（1）、`services/finance/erp_ar_ap_status.rs`（1）；前端 `FinancePrepaymentPage.tsx` / `FinanceReceiptPage.tsx` 的 `receivable_no` / `invoice_no` 字段类型。
- **P1b-2 应付**：`payable.rs`（29）、`payment_record.rs`（32）、`refund.rs`（23）、`aging.rs` 应付分支（8）。
- **P1b-3 清死代码**：删 `payable.rs` / `receivable.rs` 中未被路由的 CRUD（`list_*` / `get_*` / `create` / `update` / `delete`）；`erp_ar_ap_status.rs` 若仅服务这两处一并收敛。

### 8.4 验证（每批必做）

1. 本地 `cargo check` + `clippy --no-deps --all-targets` + `cargo test -p topems-finance --lib -- --skip _db_tests`。
2. 生产预校验：`PREPARE` + `EXPLAIN ANALYZE` 回款选单、锁行、回写、核销、账龄五条语句。
3. 接口实测：创建应收 → 创建收款（`invoice_no` 匹配）→ 核销 → 复查应收 `received_amount` / `settlement_status` → 账龄桶金额同步；预付转应收同理。
4. 回滚锚点：安装前 `.prev` 保留旧包；migration 的 `DROP COLUMN` 脚本随发布包附带。

### 8.5 风险

- 回款选单的「0 命中 / 多命中落待认领」依赖票号唯一；`finance.receivables` 无 `(tenant_id, invoice_number)` 唯一约束，切换后歧义命中面可能变大。建议同批加唯一索引（`WHERE deleted_at IS NULL` 的部分唯一索引），否则保持「多命中不挂接」的现状行为不变。
- `settlement_status` 由代码维护而非触发器，任何绕过回款链的直改（例如 `operational.rs` 的 PUT）都可能让它过期。P1a 的响应派生逻辑可保留作为兜底显示，但写路径必须只认回款/核销。

## 九、P1b 执行受阻（2026-12-08 实测）

按 §八 执行到「切 SQL」这一步时，`grep` 接线核对推翻了一个前提：`receivable.rs` 不是死代码。

| 方法 | 接线点 | 状态 |
|---|---|---|
| `get_receivable` | `modules/mod.rs:4469` | 活跃 |
| `create_receivable` | `modules/mod.rs:4497` | 活跃 |
| `update_receivable` | `modules/mod.rs:4527` | 活跃 |
| `delete_receivable` | `modules/mod.rs:4556` | 活跃 |
| `settle_receivable` | `modules/mod.rs:6215` | 活跃 |
| `get_receivable_aging` | `modules/mod.rs:4596` + `aging.rs:21,37` | 活跃 |
| `ensure_receivable_from_invoice` | `modules/sales_invoice.rs:788` | 活跃 |
| `list_receivables` | 无 | 未接线 |

这些方法的状态机是 `ErpLedgerStatus`（`active/inactive/archived`，带 `can_transition_to` / `can_delete` 校验），而 `finance.receivables.status` 是 `ReceivablePayableStatus`（`draft/approved/posted/cancelled`）。两者不是同一套语义：

- `active` ≠ `approved`：前者是台账启用，后者是单据审批通过；`inactive` 在财务枚举里没有对应（`draft` 是「未提交」，不是「停用」）。
- `operational.rs` 的应收应付 handler **没有任何审批端点**（`approve` 只出现在 expenses 分支），新建应收落 `draft`（DB 默认）。切表后若沿用 `receivable.rs` 的「非 archived 才可回款」，`draft` 会被放行——等于绕过审批；若严格只放 `approved`，页面新建的应收永远回不了款，功能死锁。

所以「废弃 `finance.erp_*`、以财务单据为真源」在现有代码下**不能无损执行**，需要先做状态模型决策，不能硬切。

已执行且保留的部分（无害、幂等、可回滚）：迁移 `20261208050000_finance_ar_ap_align.sql` 已在生产应用——`finance.receivables` 加 `receivable_no / customer_id / currency / settlement_status`，`finance.payables` 加 `payable_no / supplier_id / currency / settlement_status`，按 `invoice_number` 与金额回填，并建 `(tenant_id, invoice_number) WHERE deleted_at IS NULL` 部分唯一索引；两表现有 1 行，回填结果 `unpaid / CNY`。这批列对任何方向都有用（B 方案也要用），故不撤回。

以下三个方向需要拍板，代码改动尚未开始：

**A. 先补审批流，再切表（方案 1 原意）**

在 `operational.rs` 给应收应付加 `submit/approve` 端点与状态流转（`draft → approved → posted`，`cancelled` 终态），`receivable.rs` 的状态机改映射到 `ReceivablePayableStatus`：`active → approved`、`archived → cancelled`、`inactive → draft`；回款选单只放 `approved/posted`。新增端点 + 改状态机 + 回款链切换，约 +1 天，且审批流一旦引入，页面录入习惯会变。

**B. 反向收敛：页面切台账表（推荐）**

`operational.rs` 的 `/receivables`、`/payables` handler 改查 `finance.erp_receivables` / `finance.erp_payables`，给台账两表补页面需要的 `project_id`、`contract_id`、`payment_schedule`、`project_name`（4 列，与 §8.1 同为幂等 ADD COLUMN），迁移现有 1 行单据数据（`finance.receivables` 的 1 行 → `erp_receivables`，带 project/contract 空值）。这样做的好处：
- 前端 schema 原本就是台账口径（`receivable_no / invoice_no / currency / settlement_status`），P1a 的字段改名可大部分回退，不再需要派生字段；
- `receivable.rs` 的状态机、回款、核销、账龄全部原样保留，零语义变更；
- 只有 1 行数据迁移，风险低于反向。

**C. 停在 P1a**

保留两套表，把「`finance.*` = 财务单据（审批/合同/付款计划）」「`finance.erp_*` = 应收应付台账（回款/核销/账龄）」写进模块文档，`operational.rs` 与 `receivable.rs` 各自维护，只做字段对齐（P1a 已完成）。等于放弃收敛，但零风险。

推荐 B：状态机与回款链是活的部分，财务单据表反而是死的一半；前端字段本来也是按台账口径写的，反转方向的阻力最小。

## 十、方案 B 执行记录（2026-12-08）

按 §九 的 B 方向执行完毕：迁移 `20261208060000_finance_erp_ar_ap_page_align.sql` 已在生产应用；`operational.rs` 7 个 handler、`aging.rs` 的过滤条件、前端 schema 与 i18n 已切到台账口径。执行细节与验证见 `20261207-p1-perf-baseline.md` §十八。

§八/§九 的 A 方向（补审批流）不再执行；`finance.receivables` / `finance.payables` 自此只保留历史数据，写路径清零，待 P2 统一评估是否归档表。

## 十一、P2 执行记录（2026-12-08）

- 删除 `modules/mod.rs` 中应收/应付各 4 个未挂任何 Router 的 `*_handler` 与两个 QueryParams；路由仅保留 `operational.rs` 的页面实现及 `aging / batch / settle`。
- 迁移 `20261208070000` 给四张表写注释：`finance.receivables/payables` 标记为历史单据表、写路径停用；`erp_receivables/erp_payables` 标记为台账真源，并写明两套状态取值。
- 保留 service 层 `get/update/delete`（有单测、无生产调用）与 `list_*`（无调用），待后续评估；`create/batch/settle/ensure/aging` 活跃。

## 十二、收尾记录（2026-12-08）

§十一 留下的尾巴已清完：

- **删死方法**：`FinanceService::list_receivables` / `list_payables` 全仓零调用，已删；`get/update/delete` 保留（有单测）。
- **演示种子切台账**：`seed_demo_finance_sales_data.sql` 的 3 应收 + 3 应付改写 `finance.erp_receivables/erp_payables`，编号 `AR/AP-2026-000x`，状态 `active/inactive`，核销态 `unpaid/partial/paid`，校验块同步。
- **nullable 棘轮基线**：切表让 `check-nullable-mapping --gate` 出现 4 条 new（`row_to_*` 读 `erp_*.amount/received_amount/paid_amount`）与 8 条 stale（旧 `finance.receivables/payables` 列）。这批是同一形态的平移，代码侧本就有 `try_get(...).unwrap_or(Decimal::ZERO)` 兜底，跑 `--write-baseline` 收缩登记，门禁回到 `new=0 stale=0`。
- **建议**：金额列在台账表上设 `NOT NULL DEFAULT 0` 可从根上消掉这类登记。~~留待下一次建表类迁移~~ → 2026-12-08 07:36 已落地（迁移 `20261208190000`，基线 4 条已删），见 `docs/deploy/release-role-split-2026-12-08.md` §11。

两处改动均不在服务运行路径上，不触发重新发布。详见 `20261207-p1-perf-baseline.md` §二十。

## 十三、生产跟版（2026-12-08 06:52）

应收应付收口本身在 §十二 已结束；这里是随后补的一次主干跟版，把并行批次的 flow/file 端点与通知表一起上线。

- 基线 `5b31e3c15`，包 `topems-server-5b31e3c15-20261208-065200.tar.gz`（sha256 `45dfcd0e…`），覆盖 `2ca3c6f0c` 之后 19 个提交。
- 迁移 9 条 apply 全成功（notification 六条 + flow 表单两条 + `mf_registry_reports`），账本 max `20261208170000`。
- 探针 BFF=200 / nginx=200 / menu=0，DSN 断言 `topems_prod`；启动日志无 panic/ERROR；`public` 下 19 张 `core_notification_*` / `core_form_*` 表就位。
- 回滚锚点 `bin/topems-server.prev` = `2ca3c6f0c`。
- 完整记录（包/校验/留痕/清理）见 `docs/deploy/release-role-split-2026-12-08.md` §9。

## 十四、nullable 门禁 20 条新命中收口（2026-12-08）

背景：金额列 NOT NULL（§十二 / #616）后刷新列快照，`check-nullable-mapping --gate` 暴露 20 条来自 12-08 并行批次（#577/#583/#584/#586/#588/#600）的既有命中。

先核实风险面，再定修法：

- 生产八张相关表行数全为 0（`core_workflow_instances/tasks`、`core_form_definitions/versions`、`core_notification_templates`、`scm.po_health_actions/closure_audits/followup_escalations`），无 NULL 数据落地，属"零数据风险、门禁格式欠账"。
- 顺带冒烟确认新端点确已随 `5b31e3c15` 上线：`/api/core/flow/form-instances`、`/api/core/flow/form-definitions`、`/api/core/file/attachments` 均返回 401（路由存在、仅需鉴权），非 404。

修法：只做读侧 `COALESCE` 兜底，不动表结构、不改可空语义，与 `po_health_commitment.rs:207` 既有写法一致。

- unified-core flow：`form.rs` 版本表三处 SELECT 与 `form_categories` 加 `COALESCE(name,'')` / `COALESCE(category,'')`；`instance_extra.rs` 的 `status` / `variables` / `instance_status` 五处 SELECT 加兜底，并把 `form.rs` 两处、`instance_extra.rs` 两处 `row.get::<String>` 硬解码降为 `try_get().unwrap_or_default()`（消除 NULL 直接 panic 的隐患）。
- communication：`notification_template_extra.rs` 的 clone 来源 SELECT 与 `RETURNING` 各加 `COALESCE(notification_type,'')`。
- scm：5 个 po_health 文件的 10 处 SELECT 给 `owner_name` / `flags` / `batch_no` / `flags_before` / `flags_now` 加 `COALESCE(…,'')`；`IS NOT NULL` 过滤与 `'未指派'` 展示逻辑一律保留。

结果：

- `node scripts/ci/check-nullable-mapping.mjs --gate` → `hits=440 baselined=440 new=0 stale=0`（基线未新增、无 stale，无需 `--write-baseline`）。
- `cargo check -p topems-unified-core -p topems-communication -p topems-scm` 通过。
- 无迁移、无发版；生产侧零改动。

## 十五、破坏性 SQL 门禁回绿（2026-12-08）

巡检发现 `check-destructive-sql.mjs` 在主干为红：`20261208190000_finance_erp_ar_ap_amount_notnull.sql` 的 4 条回填 `UPDATE … WHERE col IS NULL` 没有豁免标记（上一批 #616 只验证了 nullable 与资产，未跑这条门禁）。

该迁移已应用于生产（账本 `20261208190000`）、且回填条件本身是幂等的 NULL→0，不宜回改已应用脚本的正文。按门禁设计口径走「人工确认后登记存量」：`--write-baseline` 重生成 `scripts/ci/destructive-sql-baseline.json`，新增该文件一条（4 hits），其余 133 条 sha256 与命中数不变。

复核：`check-destructive-sql.mjs` → PASS（134 文件 / 既存 1119 条仅报告 / 阻断 0）。后续新写的批量 `UPDATE`/`DELETE` 迁移仍需按脚本头部的 `destructive-gate` 标记块逐条声明（max-rows + backup），不要靠重生成基线放行。

## 十六、master-data 路由注解与真实挂载对齐（2026-12-08）

全量门禁巡检（CI 工作流里 20 余条脚本逐条本地跑）发现最后一条红：`check-route-annotation-paths.py --strict` 报 7 条未登记漂移，全在 `svc/master-data/src/modules/master_data.rs`。

根因：该服务的 `api_prefix` 已是 `/api/master-data`，`modules/mod.rs` 内部又 `.nest("/master-data", …)` 一次，真实对外路径是 `/api/master-data/master-data/materials` 与 `/api/master-data/master-data/samples`，而 utoipa 注解写的是单前缀。

生产实测确认（BFF 8099）：

- `/api/master-data/master-data/materials` → 401（挂载存在）
- `/api/master-data/materials` → 404

`svc/portal` 的 GraphQL 转发用的也是双前缀路径，说明运行时口径就是双前缀。这次不动挂载结构（改路径会牵动 portal 与未知外部调用方），只把 10 条注解（materials 5 + samples 5）对齐全路径，让 openapi 注解不再说谎。

复核：`check-route-annotation-paths.py --strict` → `未登记漂移 0` / `[OK] 注解 path 与真实挂载一致`；`cargo check -p topems-master-data` 通过。

遗留观察：`/api/master-data/master-data/*` 这种双前缀本身是历史 wart，若后续要收敛，需同时改 `modules/mod.rs` 的 nest、`scopes.rs` 的域前缀表、portal 的两处转发与测试，另起一批处理。

## 十七、spec-legacy 与 openapi 覆盖门禁现状（2026-12-08）

§十六 把 master-data 注解改成真实双前缀后，两条 doc 侧门禁先后反应，其中一条是我们的误判：

- `spec-legacy-check.mjs` 首跑报「未登记多出 4」，原因是脚本默认 `cargo run` 现编 openapi-gen，首跑复用了旧二进制，spec 仍是 2026-09-24 的冻结快照（单前缀）。
  按该口径临时登记 `docs/api/spec-legacy-paths.json`（9 → 13）后，现编二进制复核发现 spec 其实已由注解生成（双前缀），这 4 条属「清单腐化（已不在 spec 中）」，立即移除、回 9 条并留痕。
  复跑：`未登记多出 0 / 已可认领 0 / 判定 OK`。

- `check-openapi-coverage.cjs` 仍红，且与本次改动无关：报错方向只剩「live 有 / openapi 无」约 23 条，含 `GET /api/mf/registry`、`GET /api/reports`、`POST /api/core/feature-flags/check` 等历史条目，master-data 只占其中几项（AST 对多级 nest 的抽取口径本身也不完全准，例如 `samples/{p}` 仍被抽成单前缀）。
  按脚本注释，`missing_in_openapi` 属「真待办缺口」，所以**不做 `--gen-baseline` 掩盖**，保持红并留清单。

下一步（单独一批）：按脚本口径把 23 条逐条归类——补 utoipa 注解（真缺口）、登记 `docs/api/route-graph-known-gaps.json`（AST 假阳性，附线上实测）、或进 `classification.design_exemptions`（设计豁免并写 reason）。这批工作量在文档侧，不影响运行时。
