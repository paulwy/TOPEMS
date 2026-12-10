# 合并报表生成：实施方案（2026-12-09）

对应事项：`#1168`。本文给出「把 ERP 合并报表生成从 501 占位做成真功能」的分期方案，取代 `reports.rs` 里「尚无法人主体账簿归集能力」这条注释。

## 1. 结论：阻塞已解除，可以直接开工

`svc/erp/src/modules/consolidation/reports.rs` 里 `generate_report` 目前返回 501，理由是「尚无法人主体账簿归集与内部交易匹配能力」。这条理由成立于当时，但现在已过期：

- `database/migrations/20261108140000_p2a_company_dimension.sql` 已为 `finance.core_finance_vouchers / _voucher_lines / _ledger / _aux_balances` 与 `erp.opening_balances` 补齐 `company_id`，回填后在第 240–243 行 `SET NOT NULL`，并把唯一键升级为「租户 + 公司」。
- 同一份 `company_relations.rs:427` 的 `get_company_financial_data` 也还挂着 501（理由「财务账簿尚无法人主体维度」），逻辑上同样过期，应与本期一起解封。

也就是说：**按法人主体归集的数据层已经存在，缺的是查询与合并逻辑，不是 schema。**

## 2. 已有资产（不用重造的部分）

| 能力 | 位置 | 可直接用 |
|------|------|----------|
| 合并范围与持股比例 | `consolidation_scopes` / `scope_companies`（`models/consolidation.rs:37`，含 `ownership_percentage` / `consolidation_percentage` / `minority_interest`） | 是 |
| 内部交易台账 | `internal_transactions`（`models/consolidation.rs:127`，含 `elimination_status` / `eliminated_amount` / `remaining_amount`） | 是 |
| 抵消候选扫描与预览 | `elimination_flow.rs`：`scan_elimination_candidates`(316) / `list_elimination_candidates`(481) / `get_reconciliation_summary`(643) / `preview_eliminations`(782) | 是 |
| 抵消规则 | `elimination_rules.rs` | 是 |
| 报表实体与行项目 | `consolidation_reports`（含 `total_assets…net_profit` / `minority_interest` / `parent_net_profit`）、`consolidation_report_lines`（含 `company_breakdown` / `elimination_breakdown`） | 是 |
| 主体范围校验 | `common.rs:89` `ensure_company_scope` + `CompanyAccess` | 是 |
| 总账明细查询范式 | `svc/finance/src/modules/financial_reports.rs:192` 已按 `account_code + period` 读 `core_finance_ledger` | 是 |

真正缺的三件事：

1. **科目 → 报表项目映射**（`account_code` 前缀到 `CompanyFinancialData` 的 20 个字段）。
2. **比例折算与少数股东权益算法**（合并数 = Σ 成员数 × 合并比例；少数股东损益 = 子公司净利润 × (1 − 持股比例)）。
3. **抵消落账**（把 `preview_eliminations` 的结果写进报表行的 `elimination_breakdown`，并保证幂等）。

## 3. 分期

### P1 · 单体报表归集（解封 `get_company_financial_data`）

- 用 `company_id + period` 聚合 `finance.core_finance_ledger`：资产负债表类科目取期末 `balance`，损益类科目取期间 `debit - credit` 累计。
- 科目归类按 `account_code` 一级前缀：`1xxx` 资产（`10xx–12xx` 流动、`15xx–18xx` 非流动）、`2xxx` 负债（`20xx–22xx` 流动、`25xx–28xx` 非流动）、`4xxx` 所有者权益、`6xxx` 损益（`60xx` 收入、`64xx` 成本、`66xx` 期间费用）。
- 映射表落到配置而非硬编码：新增 `scripts`/配置项 `consolidation.account_mapping`，避免每次准则调整改代码。
- 验收：同一主体的 `total_assets` 与「试算平衡表期末借方合计」一致；差额不为 0 时报错而不是静默补 0。

### P2 · 合并汇总（`generate_report` 主路径）

- 按 `scope_id` 取成员（`expiry_date IS NULL OR expiry_date >= period`），逐个取 P1 结果。
- 合并数 = Σ(成员数 × `consolidation_percentage`)；母公司数全额并入。
- `minority_interest` = Σ(子公司 `net_profit` × (1 − `ownership_percentage`))，`parent_net_profit = net_profit − minority_interest`。
- 写 `consolidation_reports`（`status='draft'`、`report_no` 按 `period + scope.code` 生成、`company_count` / `eliminated_company_count` 落地）与 `consolidation_report_lines`（`company_breakdown` 存逐主体明细）。
- 幂等：同一 `scope_id + period + report_type` 重复生成时更新草稿行而不是追加新报表。

### P3 · 抵消

- `auto_eliminate=true` 时调 `preview_eliminations`，把每条抵消写入对应行的 `elimination_breakdown`（`{ "transaction_no", "from_company", "to_company", "amount" }`）。
- 已确认（`elimination_status='confirmed'`）才自动抵消；`disputed` / 未确认交易不参与自动抵消，但要在报表 `notes` 里列出阻断项，避免「悄悄少抵一笔」。
- 抵消后 `total_assets / total_revenue` 等字段重算，不接受「汇总数减抵消数」两套口径并存。

### P4 · 审批与导出

- 复用现有 `submit_report` / `approve_report` / `publish_report` / `export_report`，把 `approval_status` 与 `ConsolidationReportApprovalStatus` 串起来。
- 导出走既有 CSV/Excel 通道，不在本期新造格式。

## 4. 风险与约束

- **科目映射必须业务确认**：`account_code` 前缀归类是通用准则做法，但各租户可能自定义科目表。P1 先把映射做成可配置并给出默认表，缺映射的科目直接报错列出，不猜。
- **历史期间质量**：`company_id` 回填依赖 `voucher` 关联，历史凭证若无主体则回填失败（迁移里是 `RAISE`）。P1 遇到 `company_id` 为空的期间应返回明确错误。
- **性能**：全量 `ledger` 聚合必须命中 `(tenant_id, company_id)` 复合索引（P2a 已建）；不要 `SELECT *`，按 `account_code` 归组一次查询完成。
- **权限**：写路径沿用 `require_action_permission(claims, "erp:consolidation-report:write")`，不新增旁路。

## 5. 总体验收

- [ ] `get_company_financial_data` 不再返回 501，返回真实聚合值，且与总账试算平衡自洽
- [ ] `generate_report` 生成 `draft` 报表，含 20 个汇总字段与逐主体 `company_breakdown`
- [ ] `auto_eliminate=true` 时抵消明细进 `elimination_breakdown`，未确认交易进 `notes`
- [ ] 同一 scope + period 重复生成幂等，不产生重复报表
- [ ] `POST /consolidation/reports/generate` 别名路由删除，`#1166` 里的 OpenAPI `design_exemptions` 条目一并移除
- [ ] 前端「生成报表」入口恢复可用（`#1168` 的 A 方案随之作废）

## 口径决策记录（2026-12-09）

以下为 P1/P2 收口的正式裁决，后续不再逐次向业务确认。

### 1. 科目映射：配置表优先，准则默认表兜底

映射属于租户业务口径（如 6601 归「销售费用」还是「其他业务成本」因行业而异），
写死在 Rust 常量等于强制单一口径。因此落 `erp.consolidation_account_mapping`
（`(tenant_id, account_prefix)` 唯一），代码只在表为空时使用企业会计准则默认表。
未登记科目继续显式报错并列出科目码，不做静默归零。

### 2. 现金流量表：返回 `null`，不猜、不置 0

现金流量三项必须来自凭证行上的现金流量项目标记，无法由科目余额推导。
用「对方科目推断」在合并口径下不可审计，且必然出错。故未接入前返回 `null`：
「未知」与「本期为 0」是不同的财务事实，前端必须能区分并显示「暂无数据」。

### 3. 资产负债表期初：复用既有 `finance.opening_balances`

复核后确认期初余额入口**已经存在**：`finance.opening_balances` 已有
`company_id NOT NULL`、`period`（yyyyMM）、`subject_code`、借贷余额，
唯一键 `(tenant_id, company_id, subject_code, period)`，并已有
`/api/finance/accounts/opening-balances` 的建/改/删/查接口。此前判断「没有入口」
是漏查，故不新建重复表。

公式切换为：**年首期初余额（`period = YYYY01`）+ 本年发生额（`YYYY01..期末`）**。
跨年校验：若主体存在本年之前的凭证却没有 `YYYY01` 期初余额，接口直接返回业务错误
并提示先录期初——不做静默累计，避免资产被少算。

### 4. 内部交易抵消：只取「已确认未落地」记录，两条通道

`erp.internal_transactions` 的 `elimination_status` 有四个态，生成合并报表时只取
`confirmed`（双方已对账确认、抵消凭证**尚未**入账）。`eliminated` 表示抵消凭证已经
写进账，账里本来就净过了，再扣一次就是重复抵消，故排除。

类型是封闭集合（写入侧 `canonical_transaction_type` 只允许两个值），按两条通道抵消：

- `sale_purchase`（内部购销）→ 同额冲减营业收入与营业成本，毛利不变；
- `current_account`（内部往来）→ 同额冲减流动资产与流动负债，资产负债仍然平衡。

科目映射表当前不细分应收/应付，往来抵消停在「流动资产 / 流动负债」一级，不假装精确到
明细科目。扣减额取「交易金额 / 该口径合计」的较小值，避免把不存在的余额抵成负数。
偏移/未匹配上的交易不参与抵消，类型出现集合外的值时显式报错并点名交易号，不兜底归类。
抵消明细逐笔写进受影响行项目的 `elimination_breakdown`，可审计。

### 5. 上期比较数：缺省就算，缺上期写 NULL 不写 0

`include_prior_period` 缺省（`None`）按「算」处理——合并报表没有可比数基本没法读；
显式传 `false` 才跳过（只想要本期数、或上期账套尚未初始化时）。

上期口径与本期完全一致：同年同期、同一 `financials::compute`、同一抵消规则（内部交易
按上期的 `period` 再取一次），否则本期/上期不可比。主体在本年之前没有任何凭证时视为
「上年不存在」，比较数留空而不是补 0；行项目 `prior_period` 为 NULL 即表示无上期可比。

### 6. 现金流量：凭证行打标 + 现金科目行汇总，宁可 null 不给部分数

现金流量三项不能由科目余额推导（同一条 1002 借贷可能是收款、投资、借款），
唯一可审计来源是**凭证行上的现金流量项目标记**。因此：

- **数据载体**：`finance.core_finance_voucher_lines.cash_flow_item`（录入侧打标），
  过账时原样带到 `finance.core_finance_ledger.cash_flow_item`；取值受数据库 CHECK
  约束收在 `operating / investing / financing` 封闭集合。
- **汇总口径**：只取现金类科目行（`1001%` 库存现金、`1002%` 银行存款、
  `1012%` 其他货币资金），`SUM(debit - credit)`，借方为正（流入）、贷方为负（流出）。
- **完整性优先**：只要还有一笔现金行没打标（或本期根本没有现金行可证完整性），
  三项连同净额整体返回 `null`，不出「只算了打标那部分」的数——那种数比 null 更危险。
- 自动凭证：付款单生成的 1002 贷方行标记为 `operating`；凭证模板生成的分录默认不标
  （模板不区分现金流性质，标错比不标更麻烦）；冲销/复制凭证原样继承原行标记。

### 7. 现金流量表：`cash_flow_statement` 类型与 CF001–CF004 行项目

`report_type` 支持四值：`balance_sheet` / `income_statement` / `cash_flow_statement` / `combined`。
资产负债表行只在 `balance_sheet`、`combined` 出现，损益表行只在 `income_statement`、`combined`
出现——`cash_flow_statement` 不会顺手把资产负债表行带出来。

现金流量行项目（金额单位为报表主体币种，与 BS/IS 同表同精度）：

| 码 | 项目 |
|---|---|
| CF001 | 经营活动现金流量净额 |
| CF002 | 投资活动现金流量净额 |
| CF003 | 筹资活动现金流量净额 |
| CF004 | 现金及现金等价物净增加额（= CF001 + CF002 + CF003） |

合并口径按主体加总，完整性是**逻辑与**：任一主体缺任一活动项，整张现金流量表不出数。

- `report_type = cash_flow_statement` 且数据不完整 → 直接业务错误拒绝生成，并在消息里
  说清是「本期没有现金行」还是「几笔没打标（共几笔）」，让用户知道补哪张凭证；
  不落库、不留半张表。
- `report_type = combined` 且数据不完整 → 资产负债表与损益表正常出，**不写** CF 行；
  缺失即无行，绝不写 0 冒充「本期无流量」。
- 上期比较数同规则：上期缺标记时 `prior_period` 留 NULL，不与本期数据拼读。

**本期不做**（明确边界，避免误读为已实现）：

- ~~内部现金往来抵消：集团内资金划转在合并层面应当抵消~~ —— 已按交易号实现，见 §9。
- ~~现金科目识别仍是 `1001/1002/1012` 前缀~~ —— 已改为走科目映射配置，见 §8。
- 直接法/间接法调整项、汇率变动对现金的影响：未接入。

**录入侧（前端）**：凭证新建页与凭证弹窗对现金类科目行（`1001/1002/1012` 前缀）
显示「现金流量项目」下拉（经营活动/投资活动/筹资活动），非现金科目行禁用并清空已选值；
存在现金行未选项目时页面给出提示——凭证仍可保存，但合并现金流量表会整体不可用。
前端判定前缀与后端取数前缀共用同一常量来源，避免「前端标了、后端不取」。

## 8 现金科目集合配置化

现金流量取数的「哪些科目算现金」不再写死前缀，而是与资产负债表共用同一份
`erp.consolidation_account_mapping` 配置：

- `report_field = 'cash'` 表示「现金及现金等价物」。它同时是流动资产子集：`derive`
  把 `cash` 与 `current_assets` 相加得到流动资产，因此同一个前缀**只能有一条规则**，
  不会出现「一份配置两处口径」。
- 存量配置里 `1001/1002/1012` 仍写作 `current_assets` 的老租户不会突然失去现金流量：
  `cash_patterns` 在一条 cash 规则都没有时回落到准则默认的三个前缀。只要租户显式配了
  任意一条 cash，就以配置为准（不再自动并入默认前缀）。
- `financials::compute` 的现金流量 SQL 改为 `account_code LIKE ANY($4::text[])`，
  前缀数组由规则派生；`reports::count_cash_rows` 的「未打标计数」复用同一来源，
  保证「错误消息里的分母」与「实际取数」不会各说各话。
- 规则读取统一收敛到 `account_mapping::load_rules(conn)`：中文非法行报错、空表回落
  默认表，两端点不再各写一份 SQL。

**仍需注意**：默认表的 `cash` 只覆盖库存现金/银行存款/其他货币资金三个一级科目；
企业若有理财专户、第三方支付备付金等，需要在映射配置里补 `cash` 行，否则其凭证行
不会进入现金流量表。

前端 `utils/finance/cashFlow.ts` 的「是否展示现金流量下拉」也改成读配置（见 §10）：
进凭证页拉一次 `/consolidation/account-mappings`，同步缓存 `cash_prefixes` 供渲染使用，
请求失败或未加载时沿用默认三前缀兜底。

## 9 内部资金划转在合并现金流量表中抵消

集团内 A 公司划款给 B 公司时，两家各自有一笔现金流出/流入，合并层面这笔钱没有进出
集团，必须双向冲回。资产负债表上两侧现金等额、往来部分由 `current_account` 抵消，
所以唯一的落点是现金流量表——但「冲经营、投资还是筹资」无法从金额推出，必须由台账声明。

口径：

- `erp.internal_transactions.transaction_type = 'cash_transfer'`，并要求 `cash_flow_item`
  必填（`operating/investing/financing`）；库里有 CHECK 兜底，写入侧也有中文报错。
  其余类型带标记直接拒绝——避免把经营流量悄悄挪到投资流量。
- 抵消只处理 `elimination_status = 'confirmed'` 的划转，与购销/往来同一条门槛：
  `eliminated` 表示凭证已入账、账已净过，再冲就是重复。
- **单边封顶**：付款方退回不超过它该项活动的负流量绝对值，收款方冲掉不超过它该项的
  正流量。否则「划转 300 但付款方只流出 100」会把合并数冲成反向流量。
- 上期比较数用同一规则：上期划转按上期各主体的三项单独封顶，不与本期数据混用。
- 完整性不受抵消影响：任一主体缺项仍然整表不出，抵消只作用在已经完整的数组上。

台账录入页（`finance/InternalTransactionsPage`）：交易类型多出「资金划转」，选中后
才出现「现金流量项目」下拉（经营活动/投资活动/筹资活动），类型切回往来/购销时自动清空，
未选项目时提交按钮不可用；列表的类型列同时显示活动项，便于核对。

**仍不做**：直接法/间接法调整项、汇率变动对现金的影响；内部划转暂不生成抵消凭证
（资产负债侧无需凭证，现金流量表是报表层面测算）。

## 10 科目映射配置接口与前端取前缀

映射表不只是资产负债表归类依据，也是现金流量「哪些科目算现金」的唯一来源
（`cash_patterns`）。配置能写不能查时，租户补了 `cash` 行前端看不见、改了也验不了证，
所以补三条路由（`svc/erp/src/modules/consolidation/account_mapping_api.rs`）：

- `GET /erp/consolidation/account-mappings`（`erp:read`）— 返回生效规则
  `{source, rules[], cash_prefixes[]}`。`source = 'config'` 表示来自租户配置，
  `'default'` 表示配置表为空、回落准则默认表（与报表生成 `load_rules` 同一判定）；
  `cash_prefixes` 是去通配符后的 `cash` 前缀，前端直接可用。
- `POST /erp/consolidation/account-mappings`（`erp:consolidation-report:write`）—
  upsert 单条 `{account_prefix, report_field, balance_side, note}`。前缀只允许 1–8 位数字；
  `report_field` 必过 `FinField::from_code`，`balance_side` 必过 `debit/credit/contra_debit`，
  写库前就把非法值挡掉（库里 `report_field` 无 CHECK，不能让脏值进表再等报表生成报错）。
- `DELETE /erp/consolidation/account-mappings/{prefix}`（同上权限）— 软删除
  （`deleted_at` + `updated_at`），没有该行返回 404，不静默成功。

读接口遇到非法行不替用户修数据：直接回落默认表并标 `source = 'default'`
（写接口与报表生成才是暴露问题的地方）。写接口成功后 `log_audit`。

前端：`api/consolidation/accountMappings.ts` 三个客户端函数；
`utils/finance/cashFlow.ts` 由常量改为模块级缓存——`isCashAccount` 仍同步读缓存，
`initCashAccountPrefixes()` 在凭证新建页与凭证表单弹窗挂载时各调一次（并发复用同一请求），
失败保持默认兜底不阻塞录入。

**仍不做**：映射配置的独立设置页、批量导入导出；前缀重叠时的可视化冲突提示
（后端最长前缀匹配已定义优先级）。
