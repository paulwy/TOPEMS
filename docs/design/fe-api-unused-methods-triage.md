# 前端 api 层调用点核对与下线清单（2026-12-08，v2）

## 为什么补这一层

`to_bind` 池的口径是「后端端点有没有被前端 **api 层**引用」。api 层之后的最后一跳
（api 方法 → 页面/组件/hook 的调用点）长期没有核对，于是出现三层不一致：

- 后端端点存在、api 层有方法 → 池里算「已绑定」；
- 页面从未调用过 → 线上这个能力没有任何入口。

实证例子：`api/finance/report.ts` 的 `getAccountLedger`（科目明细账）在池里属于已绑定，
但 `apps/web/src` 的页面一次都没调过它；`adminApi.users / adminApi.roles` 这类命名空间对象
也从没被属性访问过（页面实际走另一个 api 文件）。

## 口径与复现

```bash
node scripts/ci/check-api-call-sites.mjs \
  --json  /tmp/api-sites.json \
  --csv   /tmp/api-sites.csv \
  --objects-csv docs/design/triage/fe-api-api-objects.csv
```

- **声明侧**：`apps/web/src/api/**`（排除 `generated` 与 api 目录内的测试文件）里的
  `export const X = { a(){} }`、`export const X = defineX({...})`、`export const X = () => ...`、
  `export function X()`，以及同文件的 `export interface/type`（用于类型外引判定）。
- **调用侧**：`apps/web/src` 全量 ts/tsx（含测试）。命中只有两种：`X.m(...)` 属性访问、
  `const { m } = X` 解构；`const alias = X` 与 `import { X as Y }` 做 3 轮别名闭包后才判定。
- **测试侧单列**：`__tests__` / `*.test.*` 的调用记为「测试覆盖」，不算页面调用，
  也不把「有测试」的对象判成可直接删（有测试 = 有意实现的能力，只是没接线）。
- **对象级二次校验**：除属性调用外，再看对象名是否作为**任意标识符**在调用侧出现过
  （覆盖 `X[key]` 索引、动态取用），出现过的一律 `review`，不判死。
- **类型外引**：对象所在文件里 `export interface/type` 的名字是否出现在 api 层之外；
  出现记为 `typesLeaked=1`——删文件会断类型引用。
- **聚合暴露（`aggrExposed`）**：`financeApi = { payment: paymentApi, ... }` 或 `{ ...paymentApi }`
  会把子对象并进聚合对象。只要聚合对象被 api 层外引用，其成员对象就不能判死——页面可能通过
  `financeApi.payment.x()`（key 形式）或 `financeApi.x()`（spread 形式）调用，静态上无法排除。
  命中记 `aggrExposed=1`，对象转 `review`。这是第四维，代价是清单变小，但可执行性真实。
- **聚合短名链式访问**：页面常写 `financeApi.payment.list(...)`，不是 `paymentApi.list(...)`。
  脚本收集 `a.b.c(...)` 三段链，`b` 若等于对象短名（`PaymentApi` → `payment`）就视作该对象在用，
  记 `chainMentions`。这一维是批二删到 `FinancePaymentPage` 编译报错才补上的——首版完全漏掉，
  曾把 `paymentApi / currencyApi / expenseApprovalApi / ruleTypedApi / analyticsApi` 等 19 个
  页面正在用的对象判成死代码。

## 总账（三批删除后：6849 个导出方法 / 639 个 api 文件 / 3274 个扫描文件）

| 分层 | 方法数 | 含义 |
|---|---|---|
| 页面/组件有调用点（`used-app`，含聚合短名链） | 2215 | 真在用 |
| 仅 api 层内部包装（`used-api-internal`） | 1143 | 导出面无人用，底层有调用 |
| 无任何调用点 | 3550 | 其中方法名全 src 零出现的属强证据，其余需复核 |

对象级（924 个导出 api 对象）：

| 判定 | 对象数 | 方法数 | 含义与处置 |
|---|---|---|---|
| `used` | 425 | — | 不动 |
| `clean-dead`（无调用 + 名称零出现 + 无聚合暴露 + 类型不外引） | **90** | **113** | **A 档：可直接下线** |
| `clean-dead` + `typesLeaked=1` | 18 | 18 | B 档：先把导出的 interface/type 迁到 `types/`，再删 |
| `test-covered` | 21 | — | C 档：有单测覆盖、页面不用的"已实现未接线"能力，删前要产品裁决 |
| `review` | 265 | — | D 档：聚合暴露 407 个对象落在这里，其余是映射表/动态键/短名命中 |
| `api-only` | 105 | — | E 档：只裁导出面，内部包装链保留 |

> 口径迭代：387（首版）→ 275（加测试/类型两维）→ 247（加短名链）→ 201（加聚合暴露）→ **90**（三批删除后）。
> 每次收缩都发生在真正动手删的时候，被 tsc 抓回来的误判有：`paymentApi`、`currencyApi`、
> `expenseApprovalApi`、`ruleTypedApi`、`analyticsApi`（短名链），`pdmVersionApi`、`pmApi` 的
> `benefits/qualityCheck` 等（聚合 key 与对象名不同、复数形态）。清单是候选，不是判决。

## 执行进度

| 批次 | 内容 | 规模 | 状态 |
|---|---|---|---|
| 批 1 | 整文件可删（除 index 再导出外零 import） | 21 文件 / 21 对象 / 127 方法 | 已合入（#877，池 v173） |
| 批 2 | 整文件可删 + 文件级 import 检查 + 短名零痕迹 | 9 文件 / 19 对象 / 52 方法 | 已合入（本次，池 v174） |
| 批 3 | 文件内含活对象：函数级引用检查后摘除死函数 | 14 文件 / 111 函数 | 已合入（本次，池 v175） |
| 批 4 | 剩余 A 档（对象形态 + index 再导出链） | 90 对象 / 113 方法 | 未开始 |
| 批 5 | B 档：迁类型后删 | 18 对象 / 18 方法 | 未开始 |

批 2 删除清单：`qms/alertRule.ts`、`pm/quality.ts`、`pm/settlement.ts`、`pm/acceptance.ts`、
`unified-core/doc.ts`、`unified-core/file.ts`、`monitor/settings.ts`、`bi/sync.ts`、`rd/ai.ts`，
并清掉 `qms/pm/bi/unified-core/monitor/rd` 六个 `index.ts` 的 import/再导出/聚合成员。

## A 档下线清单（90 个对象 / 113 方法，Top 12）

| 模块 | 对象 | 方法数 | 文件 |
|---|---|---|---|
| pm | `documentFolderApi` | 5 | `api/pm/document.ts` |
| pm | `reportTemplateApi` | 5 | `api/pm/report.ts` |
| pm | `budgetItemApi` | 4 | `api/pm/budget.ts` |
| pm | `contractMilestoneApi` | 4 | `api/pm/contract.ts` |
| pm | `contractPaymentApi` | 4 | `api/pm/contract.ts` |
| pm | `notificationSettingApi` | 3 | `api/pm/notification.ts` |
| pm | `projectContractApi` | 2 | `api/pm/contract.ts` |
| pm | `documentVersionApi` | 2 | `api/pm/document.ts` |
| pm | `riskEventApi` | 2 | `api/pm/risk.ts` |
| unified-core | `formApi` | 2 | `api/unified-core/form.ts` |
| bi | `fetchRsMaterialUsage` / `fetchRsProjectRanking` | 各 1 | `api/bi/analytics.ts` |

剩余两类：pm 的**对象形态**（对象字面量里还有别的活成员，只能一个一个摘方法）、
以及被 `index.ts` 再导出链挂着的单函数（要同时清再导出）。

批 3 删除清单（111 个函数 / 14 文件）：`wms/{audit,inbound,inventory,location,outbound,replenishment,stocktake,sync,transfer,warehouse}.ts`、
`bi/{analytics,dashboard,visualization}.ts`、`consolidation/index.ts`。这些是各模块早期遗留的函数式 API
（`export function listInventory()` 一类），模块后来改走对象式 api，函数本体再没人调。

## B 档（18 个对象 / 18 方法：先迁移类型再删）

全部是 ai 模块的单函数导出（`export function xxx()`），所在文件（`businessCopilot.ts`、
`businessIntelligence.ts`、`governanceDashboard.ts`）同时导出被 api 层外引用的类型：

| 模块 | 对象 | 方法数 | 文件 |
|---|---|---|---|
| ai | `updateSelectedRecords` / `setContextData` | 1 / 1 | `api/ai/businessCopilot.ts` |
| ai | `getAllFormDefinitions` / `autoFillForm` / `downloadDocument` | 1 / 1 / 1 | `api/ai/businessIntelligence.ts` |
| ai | `getGovernanceScore` / `getRiskAssessment` / `getCostAnalysis` / `getKeyMetrics` / `getSecurityEvents` | 各 1 | `api/ai/governanceDashboard.ts` |

处置：先把类型搬到 `api/ai/types.ts`，再删函数。

## C 档（21 个对象 / 24 方法：有单测的未接线能力）

| 模块 | 对象 | 方法数 | 文件 |
|---|---|---|---|
| wms | `wmsApprovalApi` | 4 | `api/wms/index.ts` |
| ai | `getDocument` | 1 | `api/ai/businessIntelligence.ts` |
| bi | `fetchModuleAnalytics` | 1 | `api/bi/analytics.ts` |
| bi | `createComparison` / `updateComparison` / `deleteComparison` | 各 1 | `api/bi/comparison.ts` |
| bi | `fetchDashboard` / `fetchPublicDashboards` / `fetchUserDashboards` / `fetchDashboardTemplate` | 各 1 | `api/bi/dashboard.ts` |

这批有单测覆盖、页面不接，删前要产品一句话。聚合暴露与测试覆盖叠加后，C 档从 65 缩到 21——
大部分「有测试的未接线能力」同时也挂在聚合对象下，先归 review 更稳妥。

## E 档（107 个对象 / 953 方法：只裁导出面）

| 模块 | 对象 | 方法数 | 文件 |
|---|---|---|---|
| ehs | `environmentalComplianceApi` | 27 | `api/ehs/environmentalCompliance.ts` |
| ehs | `occupationalDiseaseApi` | 22 | `api/ehs/occupationalDisease.ts` |
| tenant | `tenantConfigApi` | 22 | `api/tenant/config.ts` |
| ehs | `occupationalHealthApi` | 20 | `api/ehs/occupationalHealth.ts` |
| notification | `groupApi` | 19 | `api/notification/group.ts` |
| notification | `digestApi` | 18 | `api/notification/digest.ts` |
| tenant | `tenantSecurityApi` | 18 | `api/tenant/security.ts` |
| workflow | `formDefinitionApi` | 18 | `api/workflow/form.ts` |

这些对象没被页面直接调，但被同模块其他 api 文件内部包装（如 `ehsApi` 聚合再导出），
只该移除对外导出/短名，内部实现保留。

## 处置顺序（按可执行性）

1. **A 档先做**：按模块分批（每批 ≤ 3 模块），删 api 文件 + 各 `index.ts` 的再导出，跑 tsc/eslint。
2. **B 档随后**：迁移类型 → 删对象；迁移那一步单独 PR，避免一个 PR 同时动类型与调用面。
3. **C 档等裁决**：不擅自删。要么接线（进 to_bind 主线），要么产品确认下线。
4. **D 档（review 181）**：先人工扫一遍，`appMentions>0` 的多半是映射表/动态键，不可删。
5. **E 档最后**：只裁导出，收益是减小公共面，不影响运行。

## 与 to_bind 池的联动（重要）

删掉 api 方法后，**对应后端端点会从池里的「已绑定」回落到「下线候选」**。这是正确联动，
不是口径抖动：前端真的没人调了。每批删除后重跑
`python3 scripts/rebuild-to-bind-pool.py --tag vNNN`，把回落出来的端点登记进下线候选，
再决定后端是否同步删（先 api、后后端，避免中间态 404）。

## 已知局限（清单是候选，不是判决）

- 动态属性访问（`api['method']`）、`as any` 后的取用、字符串拼接出的方法名，静态不可判；
- 跨文件别名只覆盖 `const a = X` 与 `import { X as Y }`；
- 不判断"被 store/service 间接使用"这类运行时链路；
- 聚合短名链只认三段（`obj.member.method()`），四段以上（`a.b.c.d()`）不展开；
- 因此每个对象下线前必须过 `appMentions / testMentions / typesLeaked` 三列，
  **不要按方法数直接批量删**。

完整 1075 个对象的判定：`docs/design/triage/fe-api-api-objects.csv`
（`module,api,file,total,app,apiOnly,appMentions,testMentions,chainMentions,aggrExposed,typesLeaked,verdict`）。
