# 前端 api 层调用点核对与下线清单（2026-12-08）

## 为什么补这一层

`to_bind` 池的口径是「后端端点有没有被前端 **api 层**引用」。api 层之后的最后一跳
（api 方法 → 页面/组件/hook 的调用点）长期没有核对，于是出现这种三层不一致：

- 后端端点存在、api 层有方法 → 池里算「已绑定」；
- 页面从未调用过这个方法 → 线上这个能力其实没有任何入口。

已实证的例子：`api/finance/report.ts` 的 `getAccountLedger`（科目明细账）在池里属于已绑定，
但 `apps/web/src` 的组件/页面一次都没调过它；同类的还有 `adminApi.users / adminApi.roles`
这类"命名空间对象"（`adminApi.users` 从没被属性访问过，页面实际走的是另一个 api 文件）。

本清单就是这层债务的核对结果。

## 口径与复现

```bash
node scripts/ci/check-api-call-sites.mjs \
  --json  /tmp/api-sites.json \
  --csv   /tmp/api-sites.csv \
  --objects-csv docs/design/triage/fe-api-api-objects.csv
```

- **声明侧**：`apps/web/src/api/**`（排除 `__tests__`、`generated`）里的
  `export const X = { a(){} }`、`export const X = defineX({...})`、
  `export const X = () => ...`、`export function X()`。
- **调用侧**：`apps/web/src` 全量 ts/tsx（排除测试与 `.d.ts`）。命中条件只有两种：
  `X.m(...)` 属性访问、`const { m } = X` 解构；`const alias = X` 与 `import { X as Y }`
  会做 3 轮别名闭包后才判定。
- **不认「名字 grep」**：同名方法出现在别处不算证据，只记 `looseHit=true` 供人工复核。
- **对象级二次校验**：先看有无属性调用，再看对象名是否作为**任意标识符**在调用侧出现过
  （覆盖 `X[key]` 索引、动态取用这类静态不可判的情况）。出现过的一律进 `review`，不判死。

## 总账（7140 个导出方法 / 669 个 api 文件 / 2613 个扫描文件）

| 分层 | 方法数 | 含义 |
|---|---|---|
| 页面/组件有调用点 | 2097 | 真在用 |
| 仅 api 层内部包装 | 1163 | 导出面无人用，底层有调用（如 `reportApi.getBalanceSheet` 被 `financeReportApi.balanceSheet` 包一层） |
| 无任何调用点 | 3880 | 其中 1729 条方法名在整个 src 里完全不出现（强证据）；2151 条方法名在别处出现过（需复核） |

对象级（1075 个导出 api 对象）：

| 判定 | 对象数 | 方法数 | 处置 |
|---|---|---|---|
| `used` | 396 | — | 不动 |
| `confirmed-dead`（无属性调用 + 对象名零出现） | **387** | **1422** | 下线清单第一批 |
| `review`（对象名出现过但无属性调用） | 181 | — | 人工看一次再定（映射表/动态键常落这里） |
| `api-only`（只被 api 内部包装） | 111 | 1005 | 导出面裁掉，内部保留 |

领域分布（无调用点方法数）：erp 280、wms 271、finance 255、workflow 237、scm 224、mes 209、
ehs 205、notification 167、qms 156、bi 152、mobile 143、pm 137、lims 131、admin 130、master-data 122。

## 下线清单（第一批：确认全死对象，按方法数倒序 Top 25）

| 模块 | 对象 | 方法数 | 文件 |
|---|---|---|---|
| erp | `mdmRefsApi` | 69 | `api/erp/core/mdmRefs.ts` |
| erp | `mdmLifecycleApi` | 29 | `api/erp/core/mdmLifecycle.ts` |
| erp | `erpWriteApi` | 28 | `api/erp/writeOps.ts` |
| finance | `voucherTemplateApi` | 28 | `api/finance/voucherTemplate.ts` |
| wms | `advancedReplenishmentApi` | 23 | `api/wms/smartReplenishment.ts` |
| finance | `financeWriteApi` | 20 | `api/finance/writeOps.ts` |
| unified-core | `systemApi` | 20 | `api/unified-core/system.ts` |
| finance | `settlementCenterApi` | 18 | `api/finance/settlementCenter.ts` |
| wms | `inventoryAlertApi` | 18 | `api/scm/inventoryAlert.ts` |
| wms | `pickingApi` | 16 | `api/wms/picking.ts` |
| erp | `dictApi` | 14 | `api/erp/core/dict.ts` |
| scm | `priceComparisonApi` | 14 | `api/scm/priceComparison.ts` |
| erp | `customerExtendedApi` | 12 | `api/erp/core/customerExtended.ts` |
| scm | `deliveryAppointmentApi` | 12 | `api/scm/deliveryAppointment.ts` |
| finance | `paymentApi` | 11 | `api/finance/payment.ts` |
| mes | `workOrderApi` | 11 | `api/mes/workOrder.ts` |
| wms | `serialNumberApi` | 11 | `api/wms/serialNumber.ts` |
| ai | `qaApi` | 10 | `api/ai/qa.ts` |
| erp | `leaveRequestApi` | 10 | `api/erp/core/leaveRequest.ts` |
| integration | `integrationWriteApi` | 10 | `api/integration/writeOps.ts` |
| scm | `mrpSuggestionApi` | 10 | `api/scm/mrpSuggestion.ts` |
| scm | `supplierAdmissionApi` | 10 | `api/scm/supplierAdmission.ts` |
| wms | `slottingApi` | 10 | `api/wms/slotting.ts` |
| crm | `contactApi` | 9 | `api/crm/contact.ts` |
| finance | `expenseApprovalApi` | 9 | `api/finance/expenseApproval.ts` |

完整 1075 个对象的判定在 `docs/design/triage/fe-api-api-objects.csv`
（`module,api,total,app,apiOnly,appMentions,verdict`）；方法级全量可用上面的命令随时生成。

## 处置流程（三批，别混在一起做）

1. **第一批（387 个 confirmed-dead）**：整对象下线——先删 api 文件/对象，再删引用它的
   `index.ts` 再导出，最后按池的联动结果决定后端端点是否一起下线。按模块分批 PR，每批 ≤ 3 个模块。
2. **第二批（181 个 review）**：先人工确认，典型是映射表（如 `PLUGIN_SUITE_MAP` 被
   `SUITE_MAP[key]` 索引访问），这类不能删；真正死的转第一批。
3. **第三批（111 个 api-only）**：只裁导出面（去掉 `export` 或从各 `index.ts` 移除），
   内部包装链保留；这层不产生新的死代码。

## 与 to_bind 池的联动（重要）

删掉 api 方法之后，**对应的后端端点会从池里的「已绑定」回落到「下线候选」**，这是正确联动，
不是口径抖动：前端真的没人调了。所以每批删除后都要重跑
`python3 scripts/rebuild-to-bind-pool.py --tag vNNN`，把回落出来的端点登记进池的下线候选，
再决定后端是否同步删除（先 api、后后端，避免中间态 404）。

## 已知局限（清单是候选，不是判决）

- 动态属性访问（`api['method']`）、`as any` 后的取用、字符串拼接出的方法名，静态不可判；
- 跨文件别名只覆盖 `const a = X` 与 `import { X as Y }` 两种；
- 不判断"被 store/service 间接使用"这类运行时链路；
- 因此每个对象在下线前必须过一遍 `appMentions` 与 `review` 判定，**不要按方法数直接批量删**。
