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
- **聚合短名链式访问**：页面常写 `financeApi.payment.list(...)`，不是 `paymentApi.list(...)`。
  脚本收集 `a.b.c(...)` 三段链，`b` 若等于对象短名（`PaymentApi` → `payment`）就视作该对象在用，
  记 `chainMentions`。这一维是批二删到 `FinancePaymentPage` 编译报错才补上的——首版完全漏掉，
  曾把 `paymentApi / currencyApi / expenseApprovalApi / ruleTypedApi / analyticsApi` 等 19 个
  页面正在用的对象判成死代码。

## 总账（批一删除后的现状：7012 个导出方法 / 648 个 api 文件 / 3283 个扫描文件）

| 分层 | 方法数 | 含义 |
|---|---|---|
| 页面/组件有调用点（`used-app`，含聚合短名链） | 2215 | 真在用 |
| 仅 api 层内部包装（`used-api-internal`） | 1143 | 导出面无人用，底层有调用 |
| 无任何调用点 | 3654 | 其中方法名全 src 零出现的属强证据，其余需复核 |

对象级（1054 个导出 api 对象）：

| 判定 | 对象数 | 方法数 | 含义与处置 |
|---|---|---|---|
| `used` | 425 | — | 不动 |
| `clean-dead`（无调用 + 名称零出现 + 类型不外引 + 无聚合短名链） | **247** | **408** | **A 档：可直接下线** |
| `clean-dead` + `typesLeaked=1` | 27 | 114 | B 档：先把导出的 interface/type 迁到 `types/`，再删 |
| `test-covered` | 65 | 367 | C 档：有单测覆盖、页面不用的"已实现未接线"能力，删前要产品裁决 |
| `review` | 183 | — | D 档：人工复核（映射表/动态键/聚合短名命中常落这里） |
| `api-only` | 107 | 953 | E 档：只裁导出面，内部包装链保留 |

> 口径迭代记录：首版（#873）387 个「确认可删」→ 加测试覆盖与类型外引两维后修正为 275 →
> 批二试删时 tsc 抓到聚合短名盲区（`financeApi.payment.xxx`），再加 `chainMentions` 一维，
> 现在 **A 档 247 个 / 408 方法**。三次收缩都发生在真正动手删的时候，清单本身是候选不是判决。

## 执行进度

| 批次 | 内容 | 规模 | 状态 |
|---|---|---|---|
| 批 1 | 整文件可删：文件内全部对象都是 A 档、类型不外引、除 index 再导出外零 import | 21 文件 / 21 对象 / 127 方法 | 已删（池 v173） |
| 批 2 | 整文件可删 + 文件级 import 检查通过（无内部引用） | 17 文件 / 17 对象 / 83 方法 | 下一批（未提交） |
| 批 3 | 文件内含活对象，只摘死对象 + 清 index 再导出 | 待统计 | 未开始 |
| 批 4 | B 档：迁类型后删 | 27 对象 / 114 方法 | 未开始 |

## A 档下线清单（247 个对象 / 408 方法，Top 25）

| 模块 | 对象 | 方法数 | 文件 |
|---|---|---|---|
| wms | `pickingApi` | 16 | `api/wms/picking.ts` |
| ai | `qaApi` | 10 | `api/ai/qa.ts` |
| wms | `slottingApi` | 10 | `api/wms/slotting.ts` |
| finance | `reconciliationApi` | 9 | `api/finance/reconciliation.ts` |
| wms | `cycleCountApi` | 7 | `api/wms/cycleCount.ts` |
| ai | `dshAgentApi` | 6 | `api/ai/dshAgent.ts` |
| pdm | `pdmVersionApi` | 6 | `api/pdm/pdmVersion.ts` |
| qms | `alertRuleApi` | 6 | `api/qms/alertRule.ts` |
| scm | `supplierQuoteApi` | 6 | `api/scm/supplierQuote.ts` |
| wms | `discrepancyApi` | 6 | `api/wms/discrepancy.ts` |
| ai | `vectorApi` | 5 | `api/ai/vector.ts` |
| finance | `cashFlowApi` | 5 | `api/finance/cashFlow.ts` |
| monitor | `metricTypedApi` | 5 | `api/monitor/metricTyped.ts` |
| pm | `contractTemplateApi` | 5 | `api/pm/contract.ts` |
| pm | `documentFolderApi` | 5 | `api/pm/document.ts` |
| pm | `defectApi` | 5 | `api/pm/quality.ts` |
| pm | `reportTemplateApi` | 5 | `api/pm/report.ts` |
| pm | `resourceApi` | 5 | `api/pm/resource.ts` |
| pm | `settlementApi` | 5 | `api/pm/settlement.ts` |
| pm | `memberApi` | 5 | `api/pm/team.ts` |
| ai | `analysisApi` | 4 | `api/ai/analysis.ts` |
| pdm | `changeNoticeActionApi` | 4 | `api/pdm/changeNoticeAction.ts` |
| pm | `acceptancePlanApi` | 4 | `api/pm/acceptance.ts` |
| pm | `acceptanceItemApi` | 4 | `api/pm/acceptance.ts` |
| pm | `acceptanceRecordApi` | 4 | `api/pm/acceptance.ts` |

批一已删除的 21 个整文件（127 方法）不在上表：`writeOps*.ts` 系列、`finance/settlementCenter.ts`、
`ticket/automationRule.ts`、`ticket/knowledgeArticle.ts`、`admin/operationAudit.ts`、`scm/deliveryReliability.ts`。

## B 档（27 个对象 / 114 方法：先迁移类型再删，Top 10）

| 模块 | 对象 | 方法数 | 文件 |
|---|---|---|---|
| finance | `voucherTemplateApi` | 28 | `api/finance/voucherTemplate.ts` |
| wms | `advancedReplenishmentApi` | 23 | `api/wms/smartReplenishment.ts` |
| wms | `inventoryAlertApi` | 18 | `api/wms/inventoryAlert.ts` |
| scm | `returnFollowupApi` | 7 | `api/scm/returnFollowup.ts` |
| wms | `laborApi` | 7 | `api/wms/labor.ts` |
| scm | `supplierProductApi` | 5 | `api/scm/supplierProduct.ts` |
| pdm | `documentApprovalApi` | 3 | `api/pdm/documentApproval.ts` |
| scm | `incomingReturnApi` | 3 | `api/scm/incomingReturn.ts` |
| scm | `supplierQualityAlertApi` | 2 | `api/scm/supplierQualityAlert.ts` |
| ai | `updateSelectedRecords` | 1 | `api/ai/businessCopilot.ts` |

典型：`voucherTemplate.ts` 的 `VoucherTemplate / VoucherTemplateEntry` 被 `types/finance.ts` 再导出；
`smartReplenishment.ts` 的类型被 `api/wms/index.ts` 的聚合类型引用。删对象可以，类型要先搬家。

## C 档（65 个对象 / 367 方法：有单测的未接线能力，Top 10）

| 模块 | 对象 | 方法数 | 文件 |
|---|---|---|---|
| erp | `mdmRefsApi` | 69 | `api/erp/core/mdmRefs.ts` |
| erp | `mdmLifecycleApi` | 29 | `api/erp/core/mdmLifecycle.ts` |
| erp | `dictApi` | 14 | `api/erp/core/dict.ts` |
| scm | `priceComparisonApi` | 14 | `api/scm/priceComparison.ts` |
| erp | `customerExtendedApi` | 12 | `api/erp/core/customerExtended.ts` |
| scm | `deliveryAppointmentApi` | 12 | `api/scm/deliveryAppointment.ts` |
| mes | `workOrderApi` | 11 | `api/mes/workOrder.ts` |
| wms | `serialNumberApi` | 11 | `api/wms/serialNumber.ts` |
| erp | `leaveRequestApi` | 10 | `api/erp/core/leaveRequest.ts` |
| scm | `mrpSuggestionApi` | 10 | `api/scm/mrpSuggestion.ts` |

这批是「后端有实现、api 层写了、测试也写了、就是没接线」——跟 to_bind 池的「下线候选」同一性质，
但删除等于丢能力 + 丢测试，所以必须产品侧一句话：接线，还是删。

## E 档（107 个对象 / 953 方法：只裁导出面，Top 8）

| 模块 | 对象 | 方法数 | 文件 |
|---|---|---|---|
| ehs | `environmentalComplianceApi` | 27 | `api/ehs/environmentalCompliance.ts` |
| ehs | `occupationalDiseaseApi` | 22 | `api/ehs/occupationalDisease.ts` |
| integration | `syncApi` | 22 | `api/integration/sync.ts` |
| tenant | `tenantConfigApi` | 22 | `api/tenant/config.ts` |
| ehs | `occupationalHealthApi` | 20 | `api/ehs/occupationalHealth.ts` |
| notification | `groupApi` | 19 | `api/notification/group.ts` |
| notification | `digestApi` | 18 | `api/notification/digest.ts` |
| tenant | `tenantSecurityApi` | 18 | `api/tenant/security.ts` |

这些对象本身没被页面调，但被同模块其他 api 文件内部包装（如 `ehsApi` 聚合再导出），
所以只该移除对外的导出/短名，内部实现保留。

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
（`module,api,file,total,app,apiOnly,appMentions,testMentions,chainMentions,typesLeaked,verdict`）。
