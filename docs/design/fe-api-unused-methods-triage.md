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

## 总账（7140 个导出方法 / 669 个 api 文件 / 3304 个扫描文件）

| 分层 | 方法数 | 含义 |
|---|---|---|
| 页面/组件有调用点（`used-app`） | 2097 | 真在用 |
| 仅 api 层内部包装（`used-api-internal`） | 1163 | 导出面无人用，底层有调用 |
| 无任何调用点 | 3880 | 其中 1729 条方法名全 src 零出现（强证据）；2151 条需复核 |

对象级（1075 个导出 api 对象）：

| 判定 | 对象数 | 方法数 | 含义与处置 |
|---|---|---|---|
| `used` | 396 | — | 不动 |
| `clean-dead`（无调用 + 名称零出现 + 类型不外引） | **275** | **572** | **A 档：可直接下线** |
| `clean-dead` + `typesLeaked=1` | 36 | 153 | B 档：先把导出的 interface/type 迁到 `types/` 或 `api/<mod>/types.ts`，再删 |
| `test-covered` | 76 | 430 | C 档：有单测覆盖、页面不用的"已实现未接线"能力，删前要产品裁决（接线 or 下线） |
| `review` | 181 | — | D 档：人工复核（映射表/动态键常落这里） |
| `api-only` | 111 | 1005 | E 档：只裁导出面，内部包装链保留 |

> 修正说明：首版（#873）把 387 个对象笼统标成「确认可删」。加入测试覆盖与类型外引两维后，
> 其中 76 个其实是有单测的已实现能力、36 个删文件会断类型引用。**真正可直接删的是 275 个**。

## 执行进度

| 批次 | 内容 | 规模 | 状态 |
|---|---|---|---|
| 批 1 | 整文件可删：文件内全部对象都是 A 档、类型不外引、除 index 再导出外零 import | 21 文件 / 21 对象 / 127 方法 | 已删（池 v173） |
| 批 2 | 文件内含活对象，只摘死对象 + 清 index 再导出 | 43 文件待处理 | 进行中 |
| 批 3 | 其余 A 档对象（同类文件内摘除） | 待统计 | 未开始 |

## A 档下线清单（275 个对象 / 572 方法，Top 25）

| 模块 | 对象 | 方法数 | 文件 |
|---|---|---|---|
| erp | `erpWriteApi` | 28 | `api/erp/writeOps.ts` |
| finance | `financeWriteApi` | 20 | `api/finance/writeOps.ts` |
| finance | `settlementCenterApi` | 18 | `api/finance/settlementCenter.ts` |
| wms | `pickingApi` | 16 | `api/wms/picking.ts` |
| finance | `paymentApi` | 11 | `api/finance/payment.ts` |
| ai | `qaApi` | 10 | `api/ai/qa.ts` |
| integration | `integrationWriteApi` | 10 | `api/integration/writeOps.ts` |
| wms | `slottingApi` | 10 | `api/wms/slotting.ts` |
| finance | `expenseApprovalApi` | 9 | `api/finance/expenseApproval.ts` |
| finance | `reconciliationApi` | 9 | `api/finance/reconciliation.ts` |
| erp | `erpWriteOps2` | 7 | `api/erp/writeOps2.ts` |
| wms | `cycleCountApi` | 7 | `api/wms/cycleCount.ts` |
| ai | `dshAgentApi` | 6 | `api/ai/dshAgent.ts` |
| monitor | `monitorWriteApi` | 6 | `api/monitor/writeOps.ts` |
| pdm | `pdmVersionApi` | 6 | `api/pdm/pdmVersion.ts` |
| qms | `alertRuleApi` | 6 | `api/qms/alertRule.ts` |
| scm | `supplierQuoteApi` | 6 | `api/scm/supplierQuote.ts` |
| unified-core | `unifiedCoreWriteApi` | 6 | `api/unified-core/writeOps.ts` |
| wms | `discrepancyApi` | 6 | `api/wms/discrepancy.ts` |
| ai | `vectorApi` | 5 | `api/ai/vector.ts` |
| finance | `cashFlowApi` | 5 | `api/finance/cashFlow.ts` |
| monitor | `metricTypedApi` | 5 | `api/monitor/metricTyped.ts` |
| monitor | `ruleTypedApi` | 5 | `api/monitor/ruleTyped.ts` |
| pm | `contractTemplateApi` | 5 | `api/pm/contract.ts` |
| pm | `documentFolderApi` | 5 | `api/pm/document.ts` |

A 档里 `*WriteApi` / `*WriteOps` 占比重很高：写接口聚合对象是前后端契约最早期那批，
页面后来改走具体业务对象，这些聚合写接口从未被调用。

## B 档（36 个对象 / 153 方法：先迁移类型再删，Top 10）

| 模块 | 对象 | 方法数 | 文件 |
|---|---|---|---|
| finance | `voucherTemplateApi` | 28 | `api/finance/voucherTemplate.ts` |
| wms | `advancedReplenishmentApi` | 23 | `api/wms/smartReplenishment.ts` |
| unified-core | `systemApi` | 20 | `api/unified-core/system.ts` |
| wms | `inventoryAlertApi` | 18 | `api/wms/inventoryAlert.ts` |
| scm | `returnFollowupApi` | 7 | `api/scm/returnFollowup.ts` |
| wms | `laborApi` | 7 | `api/wms/labor.ts` |
| scm | `supplierProductApi` | 5 | `api/scm/supplierProduct.ts` |
| scm | `deliveryReceiptApi` | 4 | `api/scm/deliveryReceipt.ts` |
| pdm | `documentApprovalApi` | 3 | `api/pdm/documentApproval.ts` |
| scm | `incomingReturnApi` | 3 | `api/scm/incomingReturn.ts` |

典型：`voucherTemplate.ts` 的 `VoucherTemplate / VoucherTemplateEntry` 被 `types/finance.ts` 再导出，
`system.ts` 的 `ApiKey` 被别处引用。删 api 对象可以，但类型要先搬家。

## C 档（76 个对象 / 430 方法：有单测的未接线能力，Top 10）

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

## E 档（111 个对象：只裁导出面，Top 8）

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
- 因此每个对象下线前必须过 `appMentions / testMentions / typesLeaked` 三列，
  **不要按方法数直接批量删**。

完整 1075 个对象的判定：`docs/design/triage/fe-api-api-objects.csv`
（`module,api,file,total,app,apiOnly,appMentions,testMentions,typesLeaked,verdict`）。
