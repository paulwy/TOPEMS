# PM 结算与验收页面建设方案（P1 首批 14 条写端点）

## 一、为什么先做这两个

`pm` 在 P1 63 条里占 28 条，其中结算 7 条 + 验收 7 条 = 14 条，正好一半；这两个业务是完整闭环（主表 + 明细 + 审批 / 记录），不是零散动作。后端实现已完整（租户校验、RLS 事务、事件发布），缺的只是页面。

前端旧封装在 A 档批二随文件删除（`#883`），需要时可完整取回：

```bash
git show f776a0e0f^:apps/web/src/api/pm/settlement.ts
git show f776a0e0f^:apps/web/src/api/pm/acceptance.ts
```

取回后必须按现后端请求体核对字段（见第八节第 1 条），不能直接粘贴。

## 二、后端能力清单

### 结算（`svc/pm/src/modules/settlement.rs`）

| 方法 | 路径 | scope | P1 |
|---|---|---|---|
| GET | `/projects/{project_id}/settlements` | `pm:read` | 读 |
| POST | `/projects/{project_id}/settlements` | `pm:write` | **写** |
| GET | `/settlements/{id}` | `pm:read` | 读 |
| PUT | `/settlements/{id}` | `pm:write` | **写** |
| POST | `/settlements/{id}/approve` | `pm:settlement:write` | **写** |
| GET | `/settlements/{settlement_id}/items` | `pm:read` | 读 |
| POST | `/settlements/{settlement_id}/items` | `pm:write` | **写** |
| PUT | `/settlement-items/{id}` | `pm:write` | **写** |
| DELETE | `/settlement-items/{id}` | `pm:write` | **写** |
| GET | `/settlements/{settlement_id}/adjustments` | `pm:read` | 读 |
| POST | `/settlements/{settlement_id}/adjustments` | `pm:write` | **写** |

### 验收（`svc/pm/src/modules/acceptance.rs`）

| 方法 | 路径 | scope | P1 |
|---|---|---|---|
| POST | `/projects/{project_id}/acceptance-plans` | `pm:write` | **写** |
| GET / PUT | `/acceptance-plans/{id}` | `pm:read` / `pm:write` | 读 + **写** |
| POST | `/acceptance-plans/{plan_id}/items` | `pm:write` | **写** |
| PUT / DELETE | `/acceptance-items/{id}` | `pm:write` | **写** |
| POST | `/acceptance-plans/{plan_id}/records` | `pm:write` | **写** |
| PUT | `/acceptance-records/{id}` | `pm:write` | **写** |

## 三、数据模型（后端已定义，前端直接映射）

**`pm.settlements`**：`settlement_no` / `settlement_name` / `settlement_type` / `status` / `settlement_date` / `amount` / `currency` / `remarks` / `settlement_period_start` / `settlement_period_end` / `approved_at` / `created_by`

**`pm.settlement_items`**：`item_code` / `item_name` / `category` / `budget_amount` / `actual_amount` / `variance_amount` / `variance_percent` / `description` / `expense_ref_id` / `contract_ref_id`

**`pm.settlement_adjustments`**：`adjustment_type` / `adjustment_code` / `description` / `amount` / `reason` / `supporting_documents`

**`pm.acceptance_plans`**：`plan_code` / `plan_name` / `acceptance_type` / `milestone_id` / `phase_id` / `acceptance_criteria` / `expected_date` / `status` / `participants` / `documents_required`

**`pm.acceptance_items`**：`item_code` / `item_name` / `item_description` / `required_standard` / `actual_result` / `is_passed` / `comments`

**`pm.acceptance_records`**：`acceptance_date` / `status` / `conclusion` / `score` / `accepted_by` / `attendees` / `findings` / `recommendations`

## 四、业务规则（读实现得出，页面必须照这个设计）

1. **创建结算**只收 `settlement_code`、`settlement_name`、`settlement_type`、期间、`description`；落库时映射为 `settlement_no` / `remarks`，并补 `amount=0`、`currency='CNY'`、`settlement_date=now`、`status=draft`。
2. **明细不回写主表总额**：INSERT 时只算 `variance_amount = actual - budget` 与 `variance_percent = variance/budget*100`。结算总额由用户显式 PUT `actual_amount` 设置。
3. **更新结算**请求体是 `settlement_name/status/actual_amount/description`，落库 `amount=COALESCE($actual_amount, amount)`、`remarks=description`。状态流转：`draft ↔ pending`、`rejected → draft`，`approved` 不可再改。
4. **审批**只接受 `draft` / `pending`；成功后置 `approved` + `approved_at`，**回写 `pm.projects.settled_amount/settled_at/settled_by`**，并发布 `SettlementApproved` + `ProjectSettled` 事件。scope 是更细的 `pm:settlement:write`。
5. **验收计划**初始 `pending`；`pending → in_progress → completed`，`pending/in_progress` 可 `cancelled`；`completed/cancelled` 为终态，计划要素不可再改。
6. **验收项**创建只填标准（`required_standard`），执行结果通过 PUT 写 `actual_result / is_passed / comments`。
7. **验收记录**挂在计划下创建，带 `status / conclusion / score`；PUT 只能改结论类字段。

## 五、页面结构

挂载在 `PmProjectDetailPage`（`apps/web/src/components/pm/PmProjectDetailPage.tsx`，`tabs` 定义在 1105 行 `useMemo`），新增两个 Tab，与现有 `overview` / `gantt` 并列：

**结算 Tab**
- 列表：`settlement_no`、`settlement_name`、`settlement_type`、`settlement_date`、`amount + currency`、状态徽标、结算期间。
- 顶部操作：新建结算（Dialog：名称/类型/期间/备注）。
- 行操作：编辑（名称/状态/金额/备注）、提交（draft→pending）、审批（draft/pending→approved，二次确认并提示"审批后回写项目结算金额"）。
- 详情抽屉/展开：明细表（预算/实际/偏差/偏差率，可增删改）、调整单表（类型/金额/原因，可新增）、汇总条（明细实际合计 vs 主表 amount，不一致时提示需点"更新总额"）。

**验收 Tab**
- 计划列表：`plan_code`、`plan_name`、`acceptance_type`、`expected_date`、状态。
- 行操作：新建计划、编辑、开始（pending→in_progress）、完成（in_progress→completed）、取消（pending/in_progress→cancelled）。
- 计划详情：检查项表（标准 + 结果 + 是否通过 + 备注，可增删改）、验收记录表（日期/结论/评分/参与人，可新建与改结论）。

组件沿用 pm 现有写法：`DetailPageTemplate` 承载 Tab、`ListPageTemplate` / `DataTable` 承载列表、`Dialog` 承载表单、`StatusBadge` 映射状态色。

## 六、前端 api 封装

新建 `apps/web/src/api/pm/settlement.ts`、`apps/web/src/api/pm/acceptance.ts`，并在 `api/pm/index.ts` 再导出（当前 index 无这两个模块）。

方法清单一一对应第二节端点：`listSettlements(projectId)`、`getSettlement(id)`、`createSettlement(projectId, body)`、`updateSettlement(id, body)`、`approveSettlement(id)`、`listSettlementItems(id)`、`createSettlementItem(id, body)`、`updateSettlementItem(itemId, body)`、`deleteSettlementItem(itemId)`、`listSettlementAdjustments(id)`、`createSettlementAdjustment(id, body)`；验收侧 `createAcceptancePlan(projectId, body)`、`getAcceptancePlan(id)`、`updateAcceptancePlan(id, body)`、`createAcceptanceItem(planId, body)`、`updateAcceptanceItem(itemId, body)`、`deleteAcceptanceItem(itemId)`、`createAcceptanceRecord(planId, body)`、`updateAcceptanceRecord(recordId, body)`。

金额字段：后端 `rust_decimal::Decimal` 序列化需实测是字符串还是数字，统一在封装层做 `Number()` 收敛，避免页面里到处转换。

## 七、批次拆分与验收

| 批 | 范围 | 转绑定端点数 | 门禁 |
|---|---|---|---|
| S1 | 结算 Tab 只读（列表 + 明细 + 调整，含新建结算前的空态） | 4 读 | tsc / eslint / i18n / empty-handlers / 池 |
| S2 | 结算写：新建、更新、明细增改删、调整新增 | 7 | 同上 |
| S3 | 结算审批（含 `pm:settlement:write` 权限判断） | 1 | 同上 |
| S4 | 验收计划：新建、更新、明细增改删 | 5 | 同上 |
| S5 | 验收记录：新建、更新 | 2 | 同上 |

每批完成后重跑池，确认对应端点从候选中消失（P1 63 → 49 → …），差数对上才提 PR。

## 八、风险与坑

1. **请求体与响应体字段名不一致**：创建用 `settlement_code`/`description`、更新用 `actual_amount`/`description`，响应体是 `settlement_no`/`amount`/`remarks`。前端类型要分 `CreateSettlementBody` / `UpdateSettlementBody` 与 `Settlement` 三套，不能复用一个 interface。
2. **金额精度**：`Decimal` 直接转 `number` 会有浮点误差，展示用 `formatMoney`，提交前只接受两位小数输入。
3. **审批双 scope**：`approve` 是 `pm:settlement:write`，与 `pm:write` 可能对应不同角色，按钮 disable 要按实际权限，不能只看"有没登录"。
4. **没有删除结算的端点**：页面只提供明细/调整的删除，不要造"删除结算"按钮。
5. **i18n 死键检测**：两个 Tab 至少新增 30+ 词条，zh/en 必须同步，键名走 `pm.settlement_page.*` / `pm.acceptance_page.*`，避免与既有 `pm.project_detail.*` 冲突。
6. **queryKey**：结算/验收取数按 `project_id` 分键，审批成功后要同时失效「结算列表」「项目详情」（项目结算金额变了）。

## 九、明确不做

- 不做只有列表没有写入口的"只读摆设"——那正是 P1 这 14 条的成因；
- 不复用旧文件整份粘贴，字段名与金额类型必须按现后端核对；
- 不在本批顺手改后端（端点与 DTO 已定型，改动会牵动事件与权限）。

## 十、落地状态（2026-12-09）

| 批次 | 内容 | PR | 状态 |
|---|---|---|---|
| S1 | 结算只读：`settlementApi` 读封装 + 项目详情页结算 Tab | #940 | 已合入 |
| S2 | 结算写：create/update/明细增删改/调整单，面板抽 `PmSettlementPanel` | #943 | 已合入 |
| S3 | 结算审批：`approve` + `pm:settlement:write` 门控 + 确认弹窗 | #945 | 已合入 |
| S4+S5 | 验收：计划/条目/记录全链路（11 个方法）+ 验收 Tab | #946 | 已合入（合并交付） |
| D1 | 缺陷：项目详情页缺陷 Tab，创建/编辑/状态流转/软删 | #954 | 已合入 |
| Q1 | 质量检查：列表/新建/结果判定/状态编辑 + 后端补 `result` 落库 | #955 | 已合入 |
| R1 | 风险事件时间线 + 预算明细（第 10/11 Tab） | #966 | 已合入 |
| C1 | 项目级合同列表与创建（第 12 Tab） | #967 | 已合入 |
| D2 | 文档文件夹树 + 通知设置（第 13/14 Tab） | #970 | 已合入 |
| T1 | 报告模板管理页（独立路由 `/pm/report-templates`） | #975 | 已合入 |

池联动：P1 63 → 2（pm 28 条 + BI 8 条 + ticket 6 条 + qms 6 条 + monitor 3 条 + gis 2 条 + ai 2 条 + unified-core 1 条 + rd 1 条绑定，10 条空壳端点归桩），候选总数 705 → 600（v183–v216）；
pm 与 analytics 已无 P1，剩余 23 条分布在 ticket 6 / qms 6 / monitor 3 / gis 2 / ai 2
/ unified-core 1 / rd 1 / finance 1 / erp 1。

附带修复（#959）：仓库误提交的 7 个 `packages/*/node_modules` 符号链接（指向
`/Users/xingzhai/TOPEMS` 私有路径）已移除——链接悬空后 `tsc` 抛 47 条 TS2307，
前端门禁无法执行。`node_modules` 本就被 `.gitignore` 覆盖，依赖由 `pnpm install` 生成。

遗留（未在本批处理）：后端 `create_settlement` 明细不回写主表 `amount`；UI 仅在不一致时告警。
是否改为「审批时按明细汇总回写」，需产品与后端单独决策，不在前端擅自补算。
