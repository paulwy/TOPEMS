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

## 总账（五批删除后：6759 个导出方法 / 638 个 api 文件 / 3273 个扫描文件）

| 分层 | 方法数 | 含义 |
|---|---|---|
| 页面/组件有调用点（`used-app`，含聚合路径解析、直接函数调用） | 2490 | 真在用 |
| 仅 api 层内部包装（`used-api-internal`，含 shorthand 聚合成员） | 1115 | 导出面无人用，底层有调用 |
| 无任何调用点 | 3264 | 其中方法名全 src 零出现的属强证据，其余需复核 |

对象级（855 个导出 api 对象）：

| 判定 | 对象数 | 方法数 | 含义与处置 |
|---|---|---|---|
| `used` | 553 | — | 不动 |
| `clean-dead` 且 `typesLeaked=0` | **3** | 3 | `qms/adapters.ts` 三个成对映射里的单个成员，保留（见下） |
| `clean-dead` + `typesLeaked=1` | **0** | 0 | B 档已清空（见下：口径纠正后无需迁类型） |
| `test-covered` | 2 | — | C 档：有单测覆盖、页面不用的"已实现未接线"能力，产品已裁决**接线** |
| `review` | 114 | — | D 档：聚合暴露 407 个对象、基础设施 104 个对象落在这里，其余是映射表/动态键 |
| `api-only` | 174 | — | E 档：只裁导出面，内部包装链保留 |

> 口径迭代：387（首版）→ 275（加测试/类型两维）→ 247（加短名链）→ 201（加聚合暴露）→ 90（三批删除）→ 29（四批删除）→ 29（五批）→ **3**（补直接调用识别后）。
> 每次收缩都发生在真正动手删的时候，被 tsc 抓回来的误判有：`paymentApi`、`currencyApi`、
> `expenseApprovalApi`、`ruleTypedApi`、`analyticsApi`（短名链），`pdmVersionApi`、`pmApi` 的
> `benefits/qualityCheck` 等（聚合 key 与对象名不同、复数形态），以及批四的
> `contractMilestoneApi`/`contractPaymentApi`（四段链 `pmApi.contracts.milestones.list()`）。
> 清单是候选，不是判决。

## 执行进度

| 批次 | 内容 | 规模 | 状态 |
|---|---|---|---|
| 批 1 | 整文件可删（除 index 再导出外零 import） | 21 文件 / 21 对象 / 127 方法 | 已合入（#877，池 v173） |
| 批 2 | 整文件可删 + 文件级 import 检查 + 短名零痕迹 | 9 文件 / 19 对象 / 52 方法 | 已合入（本次，池 v174） |
| 批 3 | 文件内含活对象：函数级引用检查后摘除死函数 | 14 文件 / 111 函数 | 已合入（本次，池 v175） |
| 批 4 | 剩余 A 档（对象形态 + index 再导出链）+ 第五维薄壳判定 | 19 文件 / **56 对象 / 73 方法** | 已合入（本次，池 v176） |
| 批 5 | B 档单函数（ai 12 + tms 1） | 4 文件 / 13 函数 | 已合入（#914，池 v178） |
| 批 6a | C 档接线：widget 4 个方法接进可视化页 | 1 页面 / 4 方法 | 已合入（#918，池 v180） |
| 批 6b | C 档接线：dashboard 4 + comparison 3 | 3 页面 / 7 方法 | 已合入（#923，池 v181） |
| 批 6c | C 档收尾：删 2 个重复壳 + 2 条单测 | 2 文件 / 2 方法 | 已合入（本次，池 v182） |

批 4 删除清单：`pm/{document,report,budget,contract,notification,risk}.ts` 的 8 个死对象
（`documentFolderApi`、`documentVersionApi`、`reportTemplateApi`、`budgetItemApi`、`projectContractApi`、
`notificationSettingApi`、`notificationTypeApi`、`riskEventApi`），删 `unified-core/form.ts` 整文件，
`bi/{analytics,dashboard,permission,visualization}.ts` 24 个死函数，`wms/{inbound,inventory,outbound,
replenishment,sync,transfer,wavePick}.ts` 19 个旧式函数，`scm/inquiry.ts` 的 `purchaseInquiryApiCompat` 别名对象，
并清 `pm/index.ts` 的 import/再导出/聚合成员、`bi/index.ts` 的 24 条再导出、`wms/outbound.ts` 的 10 条 wavePick 再导出。

批 4 被 tsc 打回两次：`pmApi.contracts.milestones.list()` 是**四段链**，原 `chainMentions` 只收三段，
把 `contractMilestoneApi` / `contractPaymentApi` 判死（页面 `PmContractDetailPage` 真的在调）；`bi/index.ts`
和 `wms/outbound.ts` 只是纯再导出，函数本体可删、再导出行必须同步清。修复方式是给脚本加
**聚合路径精确匹配**（`collectAggrPaths` 递归展开嵌套对象字面量，把 `pmApi.contracts.milestones` 反查到
`contractMilestoneApi`），修后 `used-app` 从 2215 升到 2377（找回 162 个方法）、`cleanDead` 从 52 降到 42。

批 2 删除清单：`qms/alertRule.ts`、`pm/quality.ts`、`pm/settlement.ts`、`pm/acceptance.ts`、
`unified-core/doc.ts`、`unified-core/file.ts`、`monitor/settings.ts`、`bi/sync.ts`、`rd/ai.ts`，
并清掉 `qms/pm/bi/unified-core/monitor/rd` 六个 `index.ts` 的 import/再导出/聚合成员。

## A 档已清空（原 90 对象 / 113 方法）

批 4 净删 56 对象 / 73 方法。剩 29 个 `clean-dead` 全部是 `qms/adapters.ts` 的 `adapt*` 函数——
它们是后端 DTO → 前端模型的**字段映射层**，删了重建要重新对齐契约字段，属于「重建成本高」的一类，
按第五维口径转 `review` 保留，不算死代码。

### 第五维：薄壳判定（删之前先看方法体）

「静态无调用」只证明没人用它，不证明它没有价值。删之前对每个待删单元做方法体检查，只删薄壳：

| 特征 | 处置 | 依据 |
|---|---|---|
| 方法体 ≤ 8 行、只有 1 次 `apiClient.*` 调用、无 if/循环/map | 薄壳，可删 | 重建 = 一行封装，成本分钟级 |
| `=> expr` 单表达式 | 薄壳，可删 | 同上 |
| 含参数重组、分页拼装、字段映射、多个 API 组合 | 转 `review` | 重建要重新推导业务知识 |

对已删的四批做复盘（82 个有函数体的方法）：**81 个是薄壳**（平均 3.3 行、1 次调用），
唯一带逻辑的是 `admin/operationAudit.ts` 里手工 `URLSearchParams` 拼分页的老写法（已被
`toOpenApiParams` 统一替代，不是独有知识）。qms 的 29 个 `adapt*` 是反例——纯字段映射，
按这条口径保留。

批 3 删除清单（111 个函数 / 14 文件）：`wms/{audit,inbound,inventory,location,outbound,replenishment,stocktake,sync,transfer,warehouse}.ts`、
`bi/{analytics,dashboard,visualization}.ts`、`consolidation/index.ts`。这些是各模块早期遗留的函数式 API
（`export function listInventory()` 一类），模块后来改走对象式 api，函数本体再没人调。

## B 档已清空（原 13 个：ai 12 个单函数 + tms 1 个）

批 5 摘除 4 文件 / 13 个函数：`ai/businessCopilot.ts`（`updateSelectedRecords`、`setContextData`）、
`ai/businessIntelligence.ts`（`getAllFormDefinitions`、`autoFillForm`、`downloadDocument`）、
`ai/governanceDashboard.ts`（7 个）、`tms/analytics.ts`（`getStatusDistribution` + 它的私有类型）。

**口径纠正：B 档不需要「先迁类型」。** 原方案假设要删整个文件，所以得先把外部引用的类型搬走；
但实际删除的是**文件里的函数**，文件与导出类型原地保留，外部 `import type` 完全不受影响。
批 5 就是直接摘函数、不动类型，tsc 一次通过。只有"整文件删"才需要迁类型前置。

### 第六维：对象字面量 shorthand

`tmsAnalyticsApi = { getStatusDistribution, ... }` 这种 `{ x }` 缩写也是对该函数的引用。
首版只认 `obj.prop` 与 `{ prop } = obj`，漏了对象的 shorthand 写法，删函数后编译报
`No value exists in scope for the shorthand property`。补上后 `used-api-internal` 1068 → **1115**，
`review` 从 256 降到 207——一批「被同文件聚合对象挂着的函数」归位到 api-only，不再可能被误判可删。

## C 档（11 个对象 / 11 方法：有单测的未接线能力，已裁决接线）

产品裁决：**接线**，不做删除（删了会同时丢掉已实现能力和单测）。接线到位后发现两类例外：
`fetchModuleAnalytics`、`getDatasetPreview` 与在用入口打同一后端端点（重复壳），按"同一能力多入口不冒充接线"直接下线；
`ai getDocument`、`wms getAuditLog` 属零入口（无页面），保留封装。C 档 15 → 接线 11 → 收尾后 **2**。

| 模块 | 对象 | 文件 | 状态 |
|---|---|---|---|
| bi | `fetchWidgetsByDashboard` / `fetchWidget` / `updateWidget` / `fetchWidgetData` | `api/bi/widget.ts` | 已接线（批 6a，`BIVisualizationPage`） |
| bi | `fetchDashboard` / `fetchPublicDashboards` / `fetchUserDashboards` / `fetchDashboardTemplate` | `api/bi/dashboard.ts` | 已接线（批 6b：详情前置加载 / 公开画廊 Tab / 按负责人浏览 / 模板编辑拉详情） |
| bi | `createComparison` / `updateComparison` / `deleteComparison` | `api/bi/comparison.ts` | 已接线（批 6b：新建/重命名/删除对话框） |
| ai | `getDocument` | `api/ai/businessIntelligence.ts` | **零入口**：AI 模块无文档详情页，页面侧无消费位；保留封装，归 to_bind 域（要接需先定页面） |
| wms | `getAuditLog` | `api/wms/audit.ts` | **零入口**：wms 无审计页，全局审计中心用的是 `systemAuditApi`（另一端点）；保留封装，归 to_bind 域 |

批 6a 接线方式（不造摆设，都是页面上真实缺的能力）：

- **仪表盘筛选**：工具栏加下拉，选了某个仪表盘后用 `fetchWidgetsByDashboard(id)` 拉该仪表盘下的组件；
- **服务端详情**：选中组件时 `fetchWidget(id)` 拉一次，面板显示服务端 `updated_at`，不再只信本地 state；
- **保存到服务端**：编辑坐标/标题后点保存走 `updateWidget(id, {...})`——此前拖拽改动刷新即丢；
- **数据预览**：`fetchWidgetData(id)` 拉组件数据，展开在原面板里。

### 第七维：直接函数调用 `foo(...)`

首版只认 `X.m()` 属性访问与解构，`import { createSession }` 后直接 `createSession(module)` 的调用全部漏判，
131 个对象被判"没人用"。补上 `CallExpression.callee` 为 Identifier 的登记后：

| 指标 | 修前 | 修后 |
|---|---|---|
| `used-app` | 2380 | **2479** |
| `cleanDead` | 29 | **3** |
| `review` | 207 | **114** |
| `api-only` | 147 | **174** |

这是本主线第五次被证伪：**A 档越删越少不是删完了，而是判定维度不够**。29 个 qms 适配器里 26 个其实是同文件内互调。

## D 档扫描结论（review 114：可删候选 0）

按 `appMentions` 人工扫一遍（46 个对象名在 api 层外出现、却没有任何方法调用），逐条看命中位置：

- `realCode=0`（只出现在注释/字符串/测试 mock）的对象：**0 个**
- 引用形式就三类：传给通用封装（`createCrudPageAdapter(expenseLimitApi)`）、作为对象成员挂到别的封装上（`api: datasetCrudApi`）、别名/直接调用
- 余下 68 个是聚合短名与聚合暴露命中，更是真在用

结论：D 档不产生死代码，继续在这层删收益为 0，停止。

## E 档（173 个 `api-only` 对象：勘查结论——不可裁，关闭）

原设想：这些对象没被页面调用，只该移除对外导出/短名，保留实现。按此口径逐对象核了三件事：
① `index.ts` 是否有具名再导出 ② 是否通过 `export *` 间接导出 ③ src 全量是否有外部引用。

| 分类 | 数量 | 说明 |
|---|---|---|
| `index.ts` 具名再导出 | 119 | 其中 111 个在 src 里仍有外部引用（多为单测直接测该对象、页面以同名常量/聚合成员使用） |
| `export *` 间接导出 | 43 | 删 `export *` 会连带删掉同文件里仍在用的导出 |
| 不在 index | 11 | 无可裁导出面 |
| **真正可安全裁** | **8** | `ehs complianceApi/accidentApi/emergencyApi/environmentApi/incidentApi`、`integration conversionRuleApi`、`workflow historyApi`、`automation automationDashboardApi` |

**结论：不裁，E 档关闭。** 理由：

1. 8 行再导出的删除对 api 层表面几乎无影响，却会让将来接线的唯一入口消失（与 C 档保留零入口封装的判断一致）；
2. 111 个"有外部引用"的对象是被**单测直接覆盖**的活能力——它们本质是 C 档的另一种形态（有测试、页面不直调），删导出会直接打断测试；
3. 对象级 `api-only` 与"对外可裁"不是一回事：对象里少量方法经聚合对象在用（`ehsApi.hazards.list()` 这类），其余方法只在 api 内部或单测里，所以对象整体判 internal。

这条也修正了早前"E 档 101 个可裁"的乐观估计：那是按方法级 internal 数累加得出的上限，不是可裁面。

## 处置顺序（按可执行性）

1. **A 档已完成**（五批，累计删 80+ 文件 / 380+ 方法）：剩 3 个 qms 适配层按第五维保留。
2. **B 档已完成**（13 个函数，`#914`）：直接摘函数、类型原地保留；只有整文件删才需要迁类型前置。
3. **C 档已完成**（`#918`/`#923`/`#926`）：11 个接线进页面，2 个重复壳下线，2 个零入口保留待定页面。
4. **D 档已关闭**（可删候选 0）：`appMentions` 命中的对象全部在真实代码里。
5. **E 档已关闭**（可安全裁 8 行，不做）：对象级 `api-only` ≠ 对外可裁，111 个被单测覆盖属活能力。

**本层（api 导出方法 → 页面调用点）治理到此收口。**

池侧 P1 也不是本层的事：63 条写端点全部是「后端已实现、前端页面未建」（`frontend=none` + `internal_ref=-` + 实现非空壳），
既不能删（会砍真实 write 能力与已配权限 scope）也没有页面可接（硬接即摆设 UI）。清单见
`docs/design/p1-unbound-write-endpoints.md`，按模块排期建页即可，建页后池里自动转已绑定。

**P1 落地进展（2026-12-09）**：pm 28 条写端点已全部建页承接，BI 共 8 条接已有页面（analytics 归零），ticket 6 条、qms 6 条各新建两页、monitor 3 条新建一页、gis 2 条新建同步页、ai 2 条接已有 Copilot 页、unified-core 1 条接实例列表行操作、rd 1 条新建 AI 分析页承接、finance 1 条新建报表订阅页承接，P1 63 → 1。

| 批次 | 端点 | PR |
|---|---|---|
| 结算 | 7 条（create/update/明细增删改/调整单/审批） | #940/#943/#945 |
| 验收 | 7 条（计划/条目/记录全链路） | #946 |
| 缺陷 | 3 条（create/update/delete） | #954 |
| 质量检查 | 2 条（create/update） | #955 |
| 风险 + 预算 | 2 条（风险事件 POST、预算项 POST） | #966 |
| 合同 | 1 条（项目级 create） | #967 |
| 文档文件夹 + 通知设置 | 3 条（folders POST、notification-settings POST/PUT） | #970 |
| 报告模板 | 3 条（POST/PUT/DELETE） | #975 |
| BI 下钻 + 看板 | 5 条（path PUT/DELETE、dashboard refresh/share、DELETE share） | #980 |
| BI 调度 + 导入 | 2 条（schedules toggle、dashboard/import） | #985 |
| BI 仪表盘生成 | 1 条（POST /visualization/gauge） | #988 |
| ticket 自动化规则 + 知识库 | 6 条（automation-rules POST/PUT/DELETE、knowledge-articles POST/PUT/DELETE） | #989 |
| qms 质检任务 + 质量告警 | 6 条（quality-tasks status、alert-rules CRUD、alert-messages 登记/确认） | #990 |
| monitor 告警抑制 | 3 条（suppression POST/PUT/DELETE） | #996 |
| gis 离线数据同步 | 2 条（sync/positions/batch、sync/evidence/batch） | #998 |
| ai copilot 会话上下文 | 2 条（sessions/{id}/records、sessions/{id}/context） | #1000 |
| unified-core 流程实例启动 | 1 条（flow/instances/{id}/start） | #1004 |
| rd AI 分析 | 1 条（POST /ai/analyses，连带 GET 列表） | #1005 |
| finance 报表订阅 | 1 条（POST /reports/subscriptions，连带 GET 列表；PUT/DELETE 同页接线） | #1008 |

方案见 `docs/design/pm-settlement-acceptance-plan.md`。期间修掉的真实后端/类型缺口：
质检 `UpdateQualityCheckRequest` 缺 `result`（结果永远落不了库）、`DocumentFolder.parentId`
字段名错（后端是 `parent_id`）、`ReportTemplate.isactive`（后端是 `is_active`）、
通知设置 PUT 复用 Create 请求体导致 `notification_type` 必填却不参与 UPDATE；
qms 告警确认写 `status='acknowledged'` 违反 `ck_qa_alert_messages_status_standard`
（只允许 active/inactive/archived，确认必然 500），改为归档 + 落 `acknowledged_by`/`acknowledged_at`；
qms 告警规则与消息列表的「无筛选」分支漏 `deleted_at IS NULL`，软删数据会复活。

剩 1 条为 erp 合并报表提交，且这一条是**上游阻塞**而不是缺页面：`submit_report` 是真实现，但
`POST /consolidation/reports/generate`（法人主体账簿归集 + 内部交易匹配未落地）、`publish`、
`export` 三个端点都按 P0 止血返回 501，报表无法生成，前端 `ConsolidationReportsPage` 用
`CONSOLIDATION_MODULE_AVAILABLE = false` 整体关闭操作入口。因此不接：开关关着按钮永远不渲染（摆设），
开关打开则把历史假数据推进审批流。待生成链路落地后与提交 / 审批 / 发布一并接线。
pm / analytics / ticket / qms / monitor 已无 P1。

**BI 可视化一族的空壳实现（2026-12-09，重要）**：`PUT /api/bi/dashboards/{id}/links`、
`DELETE /api/bi/annotations/{id}`、`POST /api/bi/widgets/{id}/export`、`PUT /widgets/{id}/drilldown`
（连同 GET 的 links / drilldown / annotations / fullscreen，共 10 条）在
`svc/analytics/src/modules/bi/visualization.rs` 里形参写成 `State(_state)` / `Json(_config)` 从不使用、
函数体没有任何 `.await`、只回 `{"success": true, "message": ...}`：契约通了、落库没做。
接前端就是造假能力，已从 P1/候选移到「契约兜底桩」（池 v199：桩 1 → 11，P1 30 → 26），
并在 `scripts/rebuild-to-bind-pool.py` 补了这类形态的识别（形参下划线 + 无 await + 只回 message + 无 sqlx）。

**BI 那 10 条空壳已改成诚实 501（2026-12-09，池 v220）**：它们此前不是 501，而是**假成功**——
`export_chart` 直接回 `"url": "/download/placeholder"`、`create_chart_annotation` 回随机 UUID 加回显内容、
`execute_drilldown` 回 `rows: []`、`get_fullscreen_chart` 回指向 export 的假 URL，形参 `_state` / `_config`
从不使用、函数体没有 `.await`。这比 `not_implemented` 更糟：调用方会以为能力可用。已全部改为
`error_value(501, "…未接入…（Not Implemented）")`（含 `GET /visualization` 那个返回 `data: []` 的列表），
`cargo check -p topems-analytics` 干净；前端（web + mobile）对这 10 条为零调用、svc 内无其他模块引用、
集成测试未覆盖，改 501 不影响任何现有链路。池里契约兜底桩 11 → 1（仅剩 unified-core
`POST /iam/permissions`，它是诚实 501：权限为系统种子数据、无写入数据源），这 10 条转入下线候选，
等 BI 联动/注释/导出/下钻能力真正立项时再决定是恢复实现还是下线端点。

**别为归类改措辞（本轮踩过的坑）**：池脚本的 `not_implemented` 判定是 `error_value(\s*501` +
函数文本里出现「未实现」四字，而函数文本是 `utoipa` 宏之后 **2500 字符窗口**（
`scripts/rebuild-to-bind-pool.py` 的 `fn_src`，按位置近似、非函数边界）。试把上面这批的消息从
「未接入」改成「未实现」后，`POST /visualization/pie`（真实调 `ChartService.generate_pie_chart`）的
窗口扫到了相邻的 501 文案，被误判成契约兜底桩。已回退措辞：保持「未接入」，让这 10 条留在
下线候选（603 条）而不是桩里。结论是 **不要用改文案去左右分类**；`GET /visualization` 现在确实是
501，但脚本按「读 + 弱引用」仍把它列在 P2 —— 这类标签以人工判断为准，不要在批量下线时按标签直接删。

BI 这批踩到的两个语义坑：`POST /dashboard/{id}/refresh` 并不重算数据，只把
`analytics_dashboards.updated_at` 推到当前时间并返回 id/name（界面文案按「标记刷新」不承诺重算）；
`create_share_link` 的 `permission` 后端不校验枚举，前端固定给 view/edit 两档，不给自由输入。

**BI 五类能力立项：第一批「图表注释」已真落库（2026-12-09，池 v222；rebase 到 #1027 后重跑为 v223，数字一致）**：用户决定不再把这 10 条
501 挂着等下架，而是立项补后端存储再接线。五类性质不同，分批做：联动 / 注释 / 下钻配置是落库类，
下钻执行依赖真实查询链路，导出与全屏本质是前端渲染能力。第一批只做注释（3 条，PR #1032），因为它是三者里
唯一「存储语义完全确定」的：一条注释 = 一个 widget 上的一个位置 + 一段文字。

- 迁移 `database/migrations/20261209200000_bi_chart_annotations.sql` 新建 `bi.analytics_chart_annotations`
  （`widget_id` 外键 → `bi.analytics_widgets(id)` `ON DELETE CASCADE`、`annotation_type`、
  `position jsonb`、`content`（非空白 CHECK）、`color`、`created_by`、软删 `deleted_at`），
  按 `20261118093000` 的严格 B 范式上 `ENABLE + FORCE RLS` + 唯一策略 `rls_tenant_isolation`
  （含 `app.rls_system` 系统通道）+ `tenant_id` / `widget_id` 索引；回滚脚本直接 DROP 表。
- `svc/analytics/src/modules/bi/visualization.rs` 三个 handler 改成真读写：`get_chart_annotations`
  按 `widget_id` 列出未删注释；`create_chart_annotation` 校验 `type ∈ text/marker/region`、
  `position` 必须是 JSON 对象、内容非空且 ≤2000 字符、`color` ≤16 字符且只允许十六进制/字母数字，
  外键违约（widget 不存在）转 404；`delete_chart_annotation` 写 `deleted_at`，无命中返回 404。
  三个都走 `begin_tenant_txn`（同连接设 `app.tenant_id`），查询用运行时 `sqlx::query` + `try_get`
  （本波次不重生成 `.sqlx`，避免本地无库时编译卡死）。
- 前端 `apps/web/src/api/bi/annotation.ts`（`list/create/remove`）+ `BIVisualizationPage` 组件属性面板的
  「图表注释」区块：类型下拉 + 内容输入 + 添加 + 按条删除，锚点取选中组件坐标（不做假拖拽），
  增删即写服务端并 invalidate 列表，i18n zh/en 各 16 键。
- 池 v222：这三条（GET/POST `…/annotations`、DELETE `/bi/annotations/{id}`）连同前端调用一起离开候选，
  总候选 604、下线候选 599（603 − 3 − 1，另一个 −1 见下条）。

**v222 里 `PUT /api/bi/dashboards/{id}/links` 从「桩」漂移到 P1，不是漏接**：这条后端仍是 501
（本批没动 links），脚本的分类却三次不同 —— v221 判「契约兜底桩」、v221b 判「下线候选」、v222 判 P1
（写端点 + 前端零调用）。根因还是 `fn_src` 的 2500 字符窗口：注释 handler 从 501 改成真实实现后，
相邻窗口里的 501 + 「未实现」组合消失，它的桩判据不再命中，落到「写端点未调用」。人工定性：
**它仍是 501 未实现端点，属第二批（联动配置）待做，不是前端漏接**。这也再次印证「不要靠改文案
去对齐分类」，要看函数体本身。

**BI 五类能力第二批「图表联动配置」已真落库（2026-12-09，池 v224；rebase 后 v225 同数）**：dashboard 级联动规则存在
`bi.analytics_dashboards.chart_link_config`（jsonb 数组，`20261209210000_bi_dashboard_chart_links.sql`
用 ADD COLUMN 常量默认值加列，不重写表；dashboards 原有 RLS 策略不变）。不放 `layout` 里，因为
`PUT /dashboards/{id}` 会整体覆盖 layout，编辑器一保存就把联动冲掉。后端两个 handler 改成真读写：
GET 按看板 id 读列、404 当看板不存在；PUT 请求体是**裸数组**，校验数组≤50、元素为对象、
source/target 非空且不相同、id 与 field ≤64、同源同目标同字段不重复，规范化成
`{id, source_widget_id, target_widget_id, field}` 后整体覆盖写、404 同上。前端 `api/bi/chartLink.ts`
+ `DashboardEditor` 工具栏「图表联动」对话框（源/目标下拉取自 layout 内组件、字段可选、逐条删除）+
`BIDashboardPage` 进入编辑态前先 GET 配置——**读不到就提示并取消进入编辑**，否则保存会把服务端规则
静默覆盖成空；新建看板无组件必然无联动，保存跳过 links。池 v224（rebase 后 v225 同数）：候选 604 → 602、下线 599 → 598、
P1 2 → 1（links PUT 归零）、总 716 → 714。

**BI 五类能力第三批「组件级下钻配置」已真落库（2026-12-09，池 v226；rebase 后 v227 同数）**：`bi.analytics_widgets.drilldown_config`
（jsonb，`20261209220000_bi_widget_drilldown_config.sql` 加列，常量默认 `{}`，不重写表）。为什么不复用
`bi.analytics_drilldown_paths`：path 是数据源级能力定义（levels/measures），多组件共用；「这个组件是否
允许下钻、用哪条路径」是组件级开关与引用，职责不同，不合并。配置只存 `path_id` 引用不复制 levels，
避免路径更新后组件侧看到旧副本。handler 校验 enabled 布尔、path_id 为 UUID 或 null、levels ≤8 层（每层
name 非空≤64、field ≤64）、启用时 path_id 与 levels 至少一个；组件软删/不存在 404。前端
`api/bi/widgetDrilldown.ts`（get/save）+ `BIVisualizationPage` 属性面板「下钻设置」（启用开关 + 路径下拉
取 `/drilldown/path` + 保存，层级不在本页编辑）。池 v226：下线候选 598 → 596（drilldown GET/PUT 两条转已绑定），
总 714 → 712。

**BI 剩余 3 条定性与下一批处置（2026-12-09）**：`POST /widgets/{id}/drilldown/execute` 依赖
`ChartService` 的真实查询链路（与已接的 `/drilldown/drill-down` 同源），要做只能复用它而不是另起一套；
`POST /widgets/{id}/export` 与 `GET /widgets/{id}/fullscreen` 本质是前端渲染 / 全屏视图能力，服务端没有
渲染管线也没有截图能力，正确处置是**下线端点**（删路由 + 从 OpenAPI 摘掉），不是补一个指向占位路径的假 URL。

**为什么没在本轮直接删这两个端点**：`packages/shared-types/src/generated/openapi.d.ts` 里有
`/api/bi/widgets/{widget_id}/export` 的 paths 与 `export_chart` 的 operations（两处），
删后端路由必须同步重新生成这份契约产物，属独立的「下线批次」（与 603 条下线候选一并裁决），
不适合夹在实现批里手改生成文件。在此之前两个端点保持诚实 501、前端不提供调用入口，
不制造「按钮在、能力空」的摆设。

**BI 五类能力收口状态（2026-12-09，本轮四批）**：联动 ✅（`#1040`，chart_link_config）、
注释 ✅（`#1032` + 版本号修复 `#1036`，bi.analytics_chart_annotations）、下钻配置 ✅（`#1042`，
analytics_widgets.drilldown_config）；下钻执行与导出 / 全屏三条保留 501，等下线批次或前端
渲染链路落地后再动。池从 719 一路降到 712（-3 注释、-2 联动、-2 下钻配置）。

**第五批 组件实时数据接线（v229，`#1055`）**：`GET /widget/{id}/data/realtime`（`widget.rs:765`）是
真实实现——按 widget 的 `query_config` 走 `ChartService` 生成图表数据，命中后端进程内缓存时
返回 `cached:true` + `cached_at`。此前前端只有 `/widget/{id}/data` 的 `fetchWidgetData`，
属性面板「预览数据」查的是另一条路径，realtime 一直无入口。本批新增
`fetchWidgetRealtimeData`（`apps/web/src/api/bi/widget.ts`，带 `WidgetRealtimeData` 类型），
在 `BIVisualizationPage` 属性面板加「实时数据」块：手动「加载/刷新」、缓存命中 Chip +
`cached_at`、payload JSON 预览，切换选中组件时清空上一个组件的结果。
不做自动轮询、不做假"实时刷新"动画。池 v229：候选 600→599、下线候选 596→595。

**为什么下线候选这笔账不能批量删**：596 条里 `internal_ref=spec-only` 只有 186 条，抽样
finance 75 条看，绝大多数是真实业务能力（报表生成、对账会话、账龄、现金流预测、合规控制点），
只是前端没接；真正无消费的只有 CQRS/事件管道自省一类（`list_published_events` /
`route_event` / `voucher-summary` / `projection-progress`，全仓 grep 仅定义 + openapi 注册），
而 `/api/server/ready`、`/api/monitor/metrics/snapshot` 属运维端点必须保留。所以正确处置是分层：
能力未接 → 接线批次（本条是首例）；诊断残留 → 下线，但删路由必须同步重生成
`packages/shared-types/src/generated/openapi.d.ts`，而 analytics 不在
`generate.sh --extract` 的默认服务列表内（finance/hrm/mes/master-data/qms/unified-core/wms/feedback），
需要先补 `extract_openapi_spec` 测试，属独立批次，不夹在实现批里做。

**第六批 诊断残留下线（v231，`#1079`）**：核实后这次真删了 6 条，判据是「全仓 grep 除定义与 openapi
注册外零引用」且不属于业务能力：

| 端点 | 判据 |
|---|---|
| finance `GET /events/published` | 内存事件管道自省，返回已发布事件列表，无消费方 |
| finance `POST /api/finance/events/route` | 手动把事件投进管道路由（tag `Auto-Backfill`，文档自动补产物） |
| finance `GET /finance/cqrs/views/voucher-summary` | CQRS 读模型投影分页视图，与已绑定业务查询并行，无消费方 |
| finance `GET /finance/cqrs/projection-progress` | 投影进度自省 |
| analytics `POST /widget/{id}/cache/invalidate` | 清进程内 `WIDGET_CACHE`：多实例只清本实例，且无租户隔离 |
| analytics `POST /widget/cache/invalidate-all` | 同上，一次清全部组件的缓存 |

做法：handler + `.route()` 挂载 + `openapi.rs` 注册 + 相关 DTO/`impl From`/roundtrip 测试同批删除
（finance 顺带清出 4 个未使用 import）。契约产物用 `cargo run -p topems-server --bin openapi-gen`
（prune 模式）重生成：4267 → 4263 paths、5794 → 5790 operations，删的 4 条 finance 路径如期消失；
analytics 两条原本就不在权威 spec（只有路由没有注解进 spec），所以 paths 只减 4。
`scripts/ci/spec-floor.json` 按脚本注释「确属有意删除时手改地板并写明原因」下调并补了审计说明。

本地门禁：`check-route-annotation-paths --strict`（注解 5809、live 4406、一致 5802、漂移 0）、
`spec-legacy-check`（差额一致）、`spec-doc-placeholder-check`（三者一致）、`spec-operation-id-check`
（5790 唯一）、`spec-floor-check`（OK）。

**没重生成 `generated/openapi.d.ts` 的原因**：仓库里这份 d.ts 是从**聚合产物**生成的
（`--aggregated`，paths 2440 / schemas 1018），与权威 spec（4263 / 821 schemas）本来就漂移；
用 `--authoritative` 重生成会带出 16k 行 diff（8384 增 / 8087 删），无法评审，且会把聚合侧独有的
schema 抹掉。正确做法是等聚合产物统一批次（`generate.sh --extract` 全量约 2–2.5 小时）一起处理，
这批先不动 d.ts，缺的是 6 条已删端点的死类型，不影响运行时。

池 v231：候选 599 → 593、下线候选 595 → 589（-6）。

**P2 弱引用 4 条的定性（2026-12-09）**：P1 收口后池里剩 4 条 P2（读 + 弱引用），逐条查清后 1 条接线、3 条定性阻塞：

| 端点 | 定性 | 处理 |
|---|---|---|
| ai `GET /dsh/governance/export` | 真实：按 `time_range` 现算仪表盘，以 JSON 附件下发（PDF/Excel 尚未实现） | 已接线：`exportGovernanceReport` + 治理看板页工具栏「导出报告」，池 v219 转已绑定 |
| finance `GET /u8-import/{import_id}/status` | 上游 X-Stub：`import_vouchers` 单张凭证落库未实现，整批以 503 收尾（`success_count=0` / `status=failed`），只能查到失败批次 | 不接；等 U8 单张落库落地后与导入向导一并接 |
| analytics `GET /visualization` | 空壳：`State(_state)` 不使用、`data: []`、只回 message | 与 BI 10 条同族，归「契约兜底桩」，不接 |
| analytics `POST /visualization` | 真实生成图，但 `ChartQuery` 已标 deprecated，且能力被已接的 `/visualization/gauge` 覆盖（gauge 是其子集） | 等价形态，不重复接线 |

`exportGovernanceReport` 只给 JSON 一种格式：后端 `export_governance_report` 完全不读 `format` 参数、
固定回 `application/json` 的 `governance-report.json`，generated client 里 `format: 'pdf' | 'excel' | 'json'`
的签名是错配（选 PDF 也会拿到 JSON），页面因此不提供格式下拉。


## 第七批：finance 报表组逐条比对 + 同比接线（v233）

报表组 10 条候选（不含合并报表 consolidated 子树的 9 条）逐条读实现，结论分三类。**这一批只接一条**，
其余不是「不想接」，而是后端本身没有可用能力、或前端已有等价能力只是路径不同。

| 端点 | 后端事实（文件:行） | 结论 |
|---|---|---|
| `GET /api/finance/reports/year-over-year` | 真实现（`financial_reports.rs:522`）：`current_period` / `previous_year_period` 两期各调 `period_net_total`（`:114`，直查 `finance.core_finance_ledger WHERE period=$1` 汇总借贷与净额），算 `net_change` 与 `growth_rate`，回 `current` / `previous_year` / `changes` | **本批接线**：`reportApi.getReportYearOverYear` + 报表页「同比净额」柱图（期间下拉选到 `YYYY-MM` 时自动取去年同月）。池 593 → 592（#1087） |
| `GET /api/finance/reports/period-over-period` | 真实现（`:605`），与同比同一套 `period_net_total`，只是把「去年同期」换成「上一期」 | 等价形态：已接的 `/reports/comparison`（区间，`get_report_comparison`）与 `/reports/trend`（逐期净额 + 环比增长率）覆盖同一能力，单点版没有额外信息。**不下线**——池脚本的等价登记表按 `_skeleton` 比对路径骨架，只支持「同一路径去参数段」的变体（如 `/barcodes/{id}/print` ↔ `/barcodes/print`），`period-over-period` ↔ `comparison` 是两条不同路径，登记了也不生效，只能留候选 |
| `GET /reports/item-details` | 真实现（`:169`）：按 `account_code`（必填）+ 可选 `period` 查 `core_finance_ledger` 的 `account_code/account_name/period/debit/credit/balance` 行 | 等价形态：已接的 `/reports/account-ledger` 是同一「科目明细」能力，且按凭证行给 `voucher_no/summary/counterparty`，字段更全。同上，跨路径不登记，保留候选 |
| `GET /api/finance/reports/financial-analysis/{period}` | 真实现（`report_center.rs:950`）：取本期资产负债表 + 利润表，再取上期资产负债表与去年同期两表，任一取数失败即上抛（注释明确拒绝「全 0 报表算出正常结论」的假成功），最后 `calculate_financial_ratios` + `generate_analysis_report` | 前端 `FinancialAnalysisPage` 目前自己用三表 + `reportComparison` / `reportTrend` 在前端算比率，语义重叠但结构不同。改成用后端分析报告是「能力升级」，不是补缺，单独排期 |
| `GET /reports/comparative/{period}` | 诚实 501（`:1055`）：注释写明缺「多期真实账务汇总（含现金流分类）」数据源，已停止按固定比例缩放模拟 | 上游阻塞，保留 501 |
| `POST /api/finance/reports/export`、`POST /api/finance/reports/export/batch`、`GET /reports/consolidated/{id}/export` | 三条都是诚实 501（不伪造 `file_size` / `download_url` / `status=completed`） | 上游阻塞（无文件生成与落盘），保留 501 |
| `POST /reports/subscriptions/{id}/send-now` | admin-only（`financial_reports.rs:1761`）：先校验订阅存在（不存在 404），再因投递通道未接入回 501；`financial_reports_fake_data_ratchet.rs:67` 有棘轮测试钉住「不得无通道回 sent」 | 上游阻塞，保留 501 |
| `GET /reports/subscriptions/{id}/history` | 执行记录表未接通，返回空集（响应描述自己写明「执行记录表未接通时为空集」） | 空实现，不接；等订阅投递通道落地后与 history 一并做 |

同比柱图的数据来源要说清楚：`period_net_total` 是本租户 `finance.core_finance_ledger` 按 `period` 的
借贷合计与净额，不是报表存档里的已生成数字。期间为空或格式不是 `YYYY-MM` 时前端不发请求（`previousYearPeriod`
解析失败即跳过），不会用默认期间编一条曲线。

## 第八批：数据集预览伪成功修复 + ERP 合并报表 P1 定性（v234，#1089）

### analytics `GET /api/bi/datasets/{id}/preview`：修伪成功，不接线

原实现是**假成功**：`let _limit = params.limit.unwrap_or(10)`（参数下划线丢弃）、`let preview_data = vec![]`、
返回 `{"success": true, "columns": <config.fields>, "data": [], "total": 0}`——声称「获取数据集预览成功」
却一行数据都不给，列名还是配置里可能过时的 `fields`。

修后与已接的 `POST /api/bi/datasets/query` 走同一条执行路径：`execute_bi_sql`（只读事务 + 15s 超时 +
`limit` 生效，clamp 1–100），列名取自真实执行结果，返回形状对齐 query 的
`{columns, rows, total, execution_time}`；数据集不存在 404、未配置 SQL 400、执行失败/超时回 `success: false`
并给后端分类出的原因，不再有任何「成功但空」的分支。

前端**不新增入口**：`DatasetPage` 列表的「查看」按钮已走 `/datasets/query`（默认 limit 100，还能带 offset），
覆盖同一能力且更强。本条能力已真实，但前端无独立调用点，仍留在下线候选（池数字不变），等下线批次统一裁决。

### erp `POST /erp/consolidation/reports/{reportId}/submit`（P1）：上游阻塞，不接

`submit_report`（`consolidation/reports.rs:227`）本身是实现完整的：查报表 → `approval_status.can_submit_from()`
状态机校验 → 调 `call_finance_core_approval` 推审批 → `UPDATE ... approval_status='pending'` → `log_audit`。

但它的**数据前提不存在**：`generate_report`（同文件 `:136`）是 P0 止血的诚实 501，注释写明原实现用
`1000000.0 + rand()` 造数并置 `completed`，在「法人主体账簿归集 + 内部交易识别」落地前禁止写入任何金额；
finance 侧 `generate_consolidated_report`（`financial_reports.rs:687`）同样 501，并明确把生成职责指向 ERP 端点；
前端 `ConsolidationReportsPage` 用 `CONSOLIDATION_MODULE_AVAILABLE = false` 整块隐藏。
表里若有 `erp.consolidation_reports` 记录，只可能是历史假数据，提交它们等于把假金额推进审批流。
**结论：P1 不是「没人接」，是「没有可信数据可提交」**，等合并生成落地后与前端模块开关一并处理。

### 顺带发现（第九批已处理，见下）

`svc/erp/src/modules/master_data_report_automation.rs` 有 8 条 handler 真实挂载在
`master_data_refs.rs` 的 `/master-data-refs/reports/*` 下（templates、generate、generated、schedule、stats），
同时在 `svc/erp/src/modules/openapi.rs` 注册了 10 条 spec 条目（多出的一条是把
`generate_report(req: &GenerateReportRequest)` 误注到 `/erp/consolidation/reports/generate`，
挤占了本该 501 的真实端点位置）。这些 handler 返回的是**写死数值**：
`quality_score 88.5`、`total_records 5780`、`maturity_score 48.0`、`quality_by_domain` 四个固定分数，
生成结果只塞进程内 `store`（重启即失），`file_url` 指向 `/reports/{period}/{template}-{ts}.pdf` 这个并不存在的文件，
`status` 直接置 `Completed`。前端零调用。第九批整模块下线。

## 第九批：erp 治理报告自动化整模块下线（假数据生成器，v235，#1097）

第八批记录的「反例」在本批处理完：`svc/erp/src/modules/master_data_report_automation.rs`（917 行）
整体删除，同时删 `master_data_refs.rs` 的 8 条 `/master-data-refs/reports/*` 路由与 9 行 use、
`modules/mod.rs` 的一条 `pub mod`、`openapi.rs` 的 10 条注册。

下线理由（逐条对应审计口径）：

1. **写死数值**：`quality_score 88.5`、`quality_by_domain{customer:92.5,supplier:85.0,...}`、
   `quality_trend` 六个月固定分数、`kpi_summary{total_records:5780,...}`、`maturity_score 48.0`、
   6 种 `report_type` 的 `summary` 文案全部写死；`sections_data` 完全不读任何业务表。
2. **进程内 store**：`get_report_store()` 是进程级 `Lazy` 内存结构，重启即失，无持久化、无租户隔离。
3. **伪造文件交付**：`file_url = /reports/{period}/{template_id}-{ts}.{ext}` 指向不存在的文件，
   `status` 直接 `Completed`，调度 `next_run` 也用固定算法算出但不落任何调度器。
4. **契约污染**：`generate_report(req: &GenerateReportRequest)` 不是 axum handler（无 extractor），
   却带着 `path = "/erp/consolidation/reports/generate"` 的注解被塞进 openapi 组件列表，
   而该 path 的真实 `consolidation::generate_report` 源码注释明写「未接入，不进 OpenAPI」
   （501 止血，原 `1000000.0 + rand()` 造假已删）。删它还这条真实端点一个干净位置。
5. **前端零调用**：`apps/` 全量 grep `master-data-refs/reports` 无命中，池里 7 条全在下线候选。

契约与地板线：`cargo run -p topems-server --bin openapi-gen`（prune）重生成 4263 → 4254 paths /
5790 → 5780 ops（templates 一条路径带 GET+POST，故操作数多减 1）；`scripts/ci/spec-floor.json`
手改下调并写理由（脚本 `--update` 只抬不降）。

本地门禁：`cargo check -p topems-erp` 0 warning；spec-floor OK（4254/5780）、spec-legacy 差额一致、
doc-placeholder 三方一致、operationId 5780 唯一、`check-route-annotation-paths.py --strict`
一致 5792 / 根级挂载 7 / 未登记漂移 0；`check-empty-handlers --gate` PASS。
`cargo fmt -p topems-erp` 顺带改了 `master_data_conflict.rs` 的既有格式（非本批引入），已还原，不进 diff。

## 第十批：analytics 多维/预测端点真实性核查（v236，#1103）

这批一开始以为是「真实现但没人接」，逐条打开后发现 9 条里 9 条都在骗人，只是骗法不同。

### 多维分析 5 条：查了但把值全丢掉 → 已修成真值

`/multidim/{cube,slice,dice}` 的 `sqlx::query(...).fetch_all()` 是**真执行**的（含列白名单、参数化 LIMIT/OFFSET、
租户谓语），但回填时用 `rows.iter().map(|_| { 全 Null map })`——行数对、每行每个字段都是 `null`；
`/multidim/pivot` 更进一步，`rows` 全 null、`values` 直接 `vec![]`、`columns` 只是把请求的列维度抄回去；
`/multidim/rank` 最离谱：`dimension_value: format!("value_{}", i)`、`measure_value: 0.0`，排名完全编造。

修法（`multidimensional_analysis.rs`）：新增 `wrap_as_json_agg()` 把原 SQL 包进
`SELECT COALESCE(json_agg(to_json(t)), '[]'::json) AS __mda_result FROM (<原 SQL>) t`，与
`dataset.rs::execute_bi_sql` 同一手法，由 PG 原生 JSON 化（数字/文本/时间/bool 都正确），占位符与
bind 顺序完全不变；`read_json_rows()` 从 `__mda_result` 取数组。pivot 的 `values` 改为按
`column_dimensions` 从真实行投影；rank 的 `dimension_value`/`measure_value` 从真实行取
（`json_scalar_to_string` / `json_scalar_to_f64`，字符串数字也能解析）。

### 预测分析 4 条：查询结果整个丢弃，改用编造序列 → 诚实化 501

`/prediction/{moving-average,exponential-smoothing,trend}` 都执行了「按 time_field/value_field 取 100 行」的查询，
结果绑给 `let _rows`（下划线丢弃），然后 `sample_data = (1..=30).map(|i| i*10.0 + (i%5)*5.0)` 编 30 个点，
时间轴写死 `2024-01-01..28` / `2024-02-01..`，MAPE 也是拿假序列算出来的「精度」。
`/prediction/compare` 没有 sample_data 但同样丢弃查询结果。四条改为诚实 501（说明缺「按时间字段读取
序列 + 时间轴解析 + 缺失值处理」的实现），不再返回编造的预测值。

### 顺带定性：`/visualization/{line,bar,pie}` 是真实现

走 `ChartService::generate_*` → `execute_query`：`columns` 非空时走 `query_real_dataset`
（`SELECT to_jsonb("col") ... FROM "table" LIMIT 500`，标识符白名单；失败记 warn 回空集，绝不回退假数据），
`columns` 为空时才在 `DEMO_MODE` 下出演示数据。这三条是真能力、前端零入口，仍留下线候选等接 OLAP UI。

### 本批结论

9 条端点没有一条能靠「补前端入口」处理——5 条是后端假成功（已修成真值）、4 条是编造序列（已诚实化）。
修完仍是「前端无入口」，池不变（585/581），价值在消除假成功。待下一批：`/permission/filter`、
`/drilldown/history`、`/dashboard/{id}/realtime`、`/reports/{id}/exports`、`/reports/exports/{job_id}`、
`/api/bi/reports/exports/{job_id}/download`、`/report/{id}/query|export` 同法核查。

## 第十一批：analytics 导出任务 / 自助报表端点真实性核查（v237）

### 导出任务三条：全是假成功 → 统一诚实 501

`svc/analytics/src/modules/report/report.rs`：

- `GET /reports/{id}/exports`（`list_export_jobs:553`）原来固定回 `{success:true,data:[],total:0}`。
  导出任务表与文件存储都没接入，这里「空列表」会被前端读成「没有导出任务」，等于把未实现包装成正常空态。
- `GET /reports/exports/{job_id}`（`get_export_job:572`）对**任意** job_id 回
  `status:"completed"` + `downloadUrl:"/download/placeholder"`——编造完成态和一个不存在的下载地址。
- `GET /api/bi/reports/exports/{job_id}/download`（`download_export:600`）对任意 job_id 回
  `{success:true,message:"Download export"}`，没有任何文件字节。

三条统一改 `error_value(501, "导出任务…未接入")`：这类端点的正确语义是「没有这个功能」，
不是「有这个功能但这次没数据」。等真有导出任务表和对象存储时再接。

### `GET /report/{id}/query`：SQL 真执行但每格回填 Null → 已修真值

`svc/analytics/src/modules/bi/self_service_report.rs:612` 的白名单/参数化绑定/排序校验都是真的，
但结果回填是 `rows.iter().map(|_row| { 各维度与指标全部 Value::Null })`——行数随真实结果变，
**值全是空**。前端看到「查到了 N 行但每列都是 null」，比空集更有误导性。

修法与第十批多维分析同构：把原 SQL 包成 `SELECT COALESCE(json_agg(to_json(t)),'[]'::json) AS __bi_rows FROM (<原 SQL>) t`，
由 PG 原生 JSON 化，再按维度/指标键从真实行取值投影，缺失才落 Null。`fetch_all` → `fetch_one`。

**顺带把 helper 提到共享层**：第十批写在 `multidimensional_analysis.rs` 里的
`wrap_as_json_agg` / `read_json_rows` 各模块自己复制会漂，本批提到
`svc/analytics/src/shared/mod.rs` 的 `wrap_rows_as_json` / `read_json_rows`（`pub(crate)`，列名统一
`__bi_rows`），多维分析 5 条改为引用，self_service 两条新用。

### `GET /report/{id}/export`：CSV 只有标题和表头，不查一行数据 → 已修真值

同文件 `export_report:859` 原来生成的是：`Report: <name>` + `Exported: <时间>` + 空行 + 字段名表头，
**从不查询 `bi.analytics_data`**；且 `format=excel/xlsx` 时把 CSV 字节标成 xlsx 的 Content-Type、
文件名给 `.xlsx`——下载下来打不开。

改法：

- 取数与 `/report/{id}/query` 同源（`bi.analytics_data` + `$2::uuid IS NULL OR tenant_id = $2::uuid` 租户过滤），
  列按报表 `fields[].field` 投影并过 `quote_identifier` 白名单，未配置字段时导出全列；
  单次上限 10,000 行（`ORDER BY id DESC`）。
- 逐行写入 CSV，字符串原样、Null 空串、其余 `to_string`。
- `format=excel|xlsx` 明确 400「excel 导出未接入，请使用 format=csv」——crate 只依赖 `csv`，没有 xlsx 生成库，
  不再用 CSV 冒充 xlsx。

### 顺带定性（未改）

- `POST /api/bi/permission/filter`（`row_level_permission.rs:801`）已是诚实 501（注释说明 RLP 规则未注入执行层），不动。
- `GET /drilldown/history`（`data_drilldown.rs:805`）有真实 SQL 查询，是真实现，不属假数据。
- `bi/analytics.rs` 的 8 条业务专版（rs/lims/qms/ehs/pdm 等）走 `degraded_analytics(domain)` 统一诚实 501，不动。
- `GET /dashboard/{id}/realtime`、`/dashboard/{id}/export`、`/dashboard/{id}/export/pdf|excel` 尚未读实现，留下一批核查。

### 本批结论

实际改动 5 条端点：3 条假成功→501、1 条全 Null 结果→真值、1 条仅表头导出→真实数据行（excel 明确拒绝）；
另 3 条经核查为真实现或已是诚实 501，未改。前端仍无入口，池从 585/581 降到 **582/578**
（3 条导出任务端点转为未实现语义，计为下线候选）。

## 第十二批：BI dashboard 实时/导出端点核查（v238）

### 真实现，不动（3 条）

- `GET /dashboard/{id}/realtime`（`dashboard/realtime.rs:26`）：租户事务查 dashboard + widgets，
  逐 widget 走 `ChartService::generate_chart` 真实执行 SQL，失败时 payload 带 `error` 字段（前端可见，
  不是静默降级），成功结果写 `WIDGET_CACHE`。整体 `success:true` + 单 widget 报错是合理语义。
- `GET /dashboard/{id}/export/pdf`（`:104`）：用 lopdf 生成真实 PDF（名称/ID/描述/导出时间 + widget 名称与类型清单）。
  局限：不含 widget 数据（只有清单），属能力深度问题不是造假，留作后续增强。
- `GET /visualization`（`visualization.rs:44`）：已是诚实 501（注释说明无持久化可视化对象存储，此前空数组属假成功），不动。

### 已修：导出文件静默降级 + format 误读（`dashboard/export.rs`）

- `GET /dashboard/{id}/export`（`export_dashboard:26`）导出内容是真实元数据（id/name/description/layout/
  owner/is_public/时间戳）的 JSON，本身不算造假；但它不校验 `format`：
  传 `format=pdf` 或 `format=excel` 仍回 JSON 且把 format 原样回显。
  改为只接受 `json`（或省略），其它值 400 并指路 `/export/pdf`、`/export/excel`。
- `export_dashboard_pdf` 与 `export_dashboard_excel` 里 widgets 查询失败原来 `vec![]` 静默降级：
  数据库出错时仍返回 200 和一份"看起来完整、实际没有 widget"的文件。改为 500，宁可失败也不给残文件。
- `export/excel` 实际产出 CSV 字节（Content-Type/文件名都是 csv），端点名却叫 excel。
  本批只更正日志措辞与台账记录，不改路径（改路径属契约变更，收益不抵成本）。

### 本批结论

3 条核实为真实现/已诚实 501 不动（realtime、pdf、visualization）；3 条改：
`/export` 加 format 白名单、`/export/pdf` 与 `/export/excel` 的 widgets 查询失败改 500。
前端无入口，池不变（582/578）。

## 第十三批：可视化创建与 U8 导入状态（v239）

### `POST /visualization`：名为「创建」，实际不落库 → 诚实 501

`bi/visualization.rs` 的 `create_visualization` 做法是：拿请求里的 data_source/query 建一个 `ChartQuery`，
调 `ChartService::generate_chart` 跑一次查询，把图表结果当 `data` 返回。全程**不写任何对象**，
也没有可再查的 id。配合同文件 `GET /visualization` 已是 501（无持久化可视化对象存储），
这个「创建」端点等于承诺了一个不存在的实体。改为诚实 501 并指路即时渲染端点
`/visualization/{line|bar|pie}`，同时清掉只为这段逻辑存在的 `ChartQuery`/`ChartType` import。

### `GET /api/finance/u8-import/{import_id}/status`：真实现，404 语义修正

`services/finance/u8_import.rs::get_import_status` 是真查询 `finance.finance_u8_import_records`
（租户过滤 + 真实 status/counts/error_log），不是假数据。唯一问题是 `fetch_one`：记录不存在时
sqlx 抛 `RowNotFound` 一路映射成 500，调用方分不清「查不到」和「服务坏了」。
改 `fetch_optional` + `TopemsError::NotFound`（404 映射见 `shared-core/error/enhanced.rs:673`）。

### 本批结论

1 条假创建→501，1 条真实现修 404 语义。前端无入口，池不变（582/578，P2 仍 3 条）。

## 第十四批：BI dashboard CRUD / 分享 / 模板核查（v240）

### 已修：`POST /dashboard/{id}/clone` 只复制看板壳，组件一个不带

`dashboard/crud.rs::clone_dashboard` 原来只 `SELECT name/description/layout/owner_id/is_public` 再
`INSERT` 一条新看板——**widgets 完全没复制**。用户点「克隆」拿到的是同名空看板，布局 JSON 在但组件全丢。
改为同一事务内追加：

```sql
INSERT INTO bi.analytics_widgets
  (id, dashboard_id, name, widget_type, config, position, datasource_id,
   query_config, cache_ttl_seconds, created_at, updated_at, tenant_id)
SELECT gen_random_uuid(), $1, name, widget_type, config, position, datasource_id,
       query_config, cache_ttl_seconds, $2, $2, $3
FROM bi.analytics_widgets WHERE dashboard_id = $4 AND deleted_at IS NULL
```

用运行时 `sqlx::query`（非 `query!` 宏）避免 `.sqlx` 离线缓存对新增 SQL 的绑定要求；
复制失败即返回 500、整事务回滚，不留"看板建好但组件缺一半"的中间态。

### 核查为真实现（不改）

- `GET /dashboard`、`/api/bi/dashboard/public`、`/api/bi/dashboard/user/{owner_id}`：真实查询，
  已删看板由 `SELECT id FROM bi.analytics_dashboards WHERE deleted_at IS NOT NULL` 结果集过滤（DB 真状态，非内存）。
- `GET /dashboard/{id}`、`PATCH`、`DELETE /dashboard/{id}`：真读 / 真 `COALESCE` 部分更新 / 真软删
  （`UPDATE ... SET deleted_at = NOW()`），不存在回 404。
- `POST /dashboard`、`POST /dashboard/import`、`POST /dashboard/template/{id}`：真 INSERT，`.sqlx` 编译期校验。
- `dashboard/share.rs` 四条：真 INSERT 分享记录 + 创建前校验看板归属（防跨租户经 share_id 读布局）+
  读取时带 `expires_at` 过期过滤，属完整实现。
- `dashboard/templates.rs` 五条 CRUD + 从模板建看板：真落库；模板只带 layout 不带 widgets，是表结构本身没模板组件表，属设计局限。

### 已知缺陷（本机改不了，登记）

`get_dashboard` / `update_dashboard` / `clone_dashboard` 的 SQL 条件只有 `WHERE id = $1`，
**没有 `AND deleted_at IS NULL`**：软删后的看板仍能被读、被改、被克隆。修它要改 `query!` 的 SQL 文本，
会要求更新 `.sqlx` 离线缓存（需要连测试库重新 prepare），本地无库环境无法编译验证，
留到能连库的批次一起修（issue 已在台账登记，不靠 CI 兜）。

### 本批结论

1 条假克隆（只复制壳）已修真；21 条 CRUD/分享/模板端点核查为真实现。前端无入口，池不变（582/578）。

## 第十五批：widget 缓存空实现与数据失败语义（v241）

### 已修：`WidgetCache::invalidate_by_dashboard` 是永远什么都不做的空实现

`bi/widget.rs` 里这个方法的实现是

```rust
let to_remove: Vec<Uuid> = self.cache.iter().filter(|_entry| false)...;
```

`filter(|_entry| false)` 恒假，循环永远为空——按看板失效缓存是个空操作。全仓也没有任何调用点，
所以它既是空实现又是死代码。删除该函数，改在 `delete_dashboard` 里做真失效：

- 软删看板前，在同一事务里 `SELECT id FROM bi.analytics_widgets WHERE dashboard_id = $1` 取组件 id
  （运行时 `query_scalar`，避免 `.sqlx` 缓存依赖；查询失败只 warn 并跳过组件级清理）；
- 提交成功后逐 id `WIDGET_CACHE.invalidate`。

这样「删看板」不再留下 TTL 窗口：原来删了看板，`GET /widget/{id}/data/realtime` 仍能从进程内缓存
返回已删看板的数据，直到缓存自己过期。

### 已修：`GET /widget/{id}/data` 查询失败仍回 success:true

`get_widget_data` 原来 chart 生成失败时把 `{ "error": ... }` 塞进 `payload`，外层仍 `success:true, data:{...}`。
调用方只看 `success` 就会把「空图表 + error 文案」当正常数据缓存/展示。改为直接返回 500 + 错误信息，
与同模块 `/widget/{id}/data/realtime` 已有的失败分支保持一致。

### 核查结论（不改，登记局限）

- `GET /widget/{id}/data/realtime` 缓存命中路径只有 `WIDGET_CACHE.get(&id)`，不校验租户与「组件是否还存在」。
  widget id 是全局 UUID、跨租户猜中不现实，但「已删组件的缓存命中」正是上面删除路径要堵的窗口；
  加 `tenant_id` 到缓存条目需要改 6 处 `set` 调用，收益与风险不匹配，暂列观察项。
- `WIDGET_CACHE` 是进程内 `DashMap`：多实例下 `invalidate` 只清本实例，别实例的旧值仍活到 TTL。
  属架构限制（跨实例需 Redis/广播），不是本批能改的，已在台账登记。
- `get_widget` / `get_widget_data` / `update_widget` / `delete_widget` 的 `query!` SQL 同样缺
  `AND deleted_at IS NULL`，与第十四批登记的那组一并等带库环境修。

### 本批结论

1 条空实现（按看板失效缓存）改为真失效并接上删除路径；1 条失败语义从「假成功」改 500。
前端无入口，池不变（582/578）。

## 第十六批：dashboard 刷新端点假成功与静默吞错（v242）

### 已修：`POST /dashboard/{id}/refresh` 两处「没干活也说成功」

`dashboard/realtime.rs::refresh_dashboard_data` 在 `UPDATE ... updated_at` 提交成功后，要再开一次
租户事务取组件 id、逐个 `WIDGET_CACHE.invalidate`。原实现两处都吞错误：

1. `begin_tenant_txn` 失败时**仍返回 `success:true`**，只是少了 `widgets_refreshed` 字段——
   一个缓存都没清，调用方却拿到成功。改 500。
2. 组件列表查询失败时 `vec![]` 静默，循环空转，却仍回 `widgets_refreshed: true`——
   这是明确的谎报（`true` 表示刷新了，实际零个组件）。改 500。

同文件的 `query_dashboard_realtime_data` 已核实：事务打开、dashboard 查询、widgets 查询失败都回 500，
单个 widget 图表失败以 payload 带 `error` 的方式暴露给前端（第十二批已判定为合理语义），不改。

### 顺带核查：`bi/websocket.rs` 是真实现

`dashboard_websocket` 走真读：看板归属校验（本租户或 `is_public`）+ 平台只读通道取组件
（避免公开看板的跨租户组件被本租户作用域过滤）+ `ChartService` 真查询 + 首次推送 + 定时刷新，
缓存命中直接复用。无假数据；`try_get("name").unwrap_or_default()` 只是可选列兜底。

### 本批结论

1 条端点（refresh）修两处假成功/静默吞错；websocket 核查为真实现。前端无入口，池不变（582/578）。

## 第十七批：finance 报表导出从 501 转为真实 CSV（v243，能力建设，PR #1138）

前十六批都是「止损」——把假成功改成诚实失败。这一批开始是相反方向：把诚实 501 补成真实能力。

### 现状：两个导出入口都曾给出不存在的下载地址

- `GET /reports/export`（`financial_reports.rs::export_report`）原来的实现拼
  `/exports/{type}_{org}_{period}.{fmt}` 并回「导出成功」；该路径没有任何文件产出，已先降为 501。
- `POST /api/finance/reports/export`（`report_center.rs::export_report_handler`）返回
  `ExportReportResponse`（`file_name` / `file_size` / `download_url` / `generated_at`），
  同样是编造的文件元数据，也已降为 501。

### 本批：真实取数 + 真实文件字节，两个入口共用一份生成器

新增 `report_center::build_report_csv(service, tenant_id, report_type, period, txn)`：

- `balance_sheet`：`FinanceService::get_balance_sheet`（本期/上期/去年同月，真实账务）→
  `generate_balance_sheet` 五段科目 + 7 个合计项，逐行写 CSV
  （列：`section, account_code, account_name, amount, period_amount, year_amount, percentage`）。
- `income_statement`：`get_income_statement`（本期/上期）→ `generate_income_statement` 科目明细 +
  8 个关键指标（营收/营业成本/期间费用/利润总额/净利润/毛利率/净利率/费用率）。
- 其它类型（`cash_flow`、`financial_analysis`、`comparative`、合并报表）**不猜列**：
  `cash_flow` 的增强版 handler 本身因缺现金流分类数据源仍是 501，合并报表依赖上游 ERP 生成，
  一律 400 并说明「仅 balance_sheet / income_statement 有真实数据源」。

两个 handler 都改为直接返回 `text/csv` 附件流（`Content-Disposition: attachment`，文件名
`finance_{type}_{period}.csv`，period 里非 `[0-9-]` 字符会被剥掉），不再返回 JSON 里的假下载地址。
`format` 只接受 `csv`，`xlsx`/`pdf` 明确 400（crate 只有 `csv` 依赖，没有另外两种生成库）。

契约没有变化：两个端点的 utoipa 注解本来就没有 body schema，重跑 `openapi-gen` 后
「新增 0 条」，`docs/api/openapi.json` 未改。

### 未完成（下一批）

前端 finance 侧目前没有单报表导出入口（`apps/web/src/api/finance/*` 无 export 方法），
这批只把后端能力做实，不做摆设 UI；接线要落到真正展示资产负债/利润表的页面上（`FinancialAnalysisPage`
一类），连 i18n 与测试一起做。

### 本批结论

2 条诚实 501 端点升级为真实 CSV 导出（同一生成器、真实账务取数）。池不变（582/578）——
原来这两条就在下线候选里，能力做实后仍等前端接线。

### 第十八批：口径统一到法定报表 + 三张主表导出接线（v244，PR #1141）

第十七批（#1138）用 `get_balance_sheet` / `get_income_statement`（增强版，五段科目、多期间对比）
生成 CSV，但报表页 `GET /reports/balance-sheet` 展示的是**法定报表**
（`get_statutory_reports` → `assets/liabilities/equity`，勾稽校验后落 `finance.financial_reports`，
有存档优先用存档）。两套模型、两种取数：增强版按租户全量聚合、不看公司，页面按公司出。
同一次「导出」和页面上的合计对不上，属于新引入的口径隐患，本批收掉。

改动：

1. **导出统一用法定报表，与页面完全同源** —— 新增
   `financial_reports::build_statutory_report_csv`：先 `fetch_report` 取该公司的已生成存档，
   没有存档才 `get_statutory_reports` 实时聚合（与 `GET /reports/balance-sheet` 的
   `fetch_report → 实时` 同一条路径）。CSV 列 `section,code,name,amount`，
  资产负债表三段 + `total_assets/total_liabilities/total_equity`，
   利润表两段 + `total_revenue/total_expense/net_income`。
   行项字段按 `line_code/account_code/code`、`line_name/account_name/name` 依次兼容，
   不按某一种 shape 写死。
2. **公司维度成为硬约束** —— 四个导出入口（`POST /api/finance/reports/export`、
   `GET /reports/export`、`GET /reports/balance-sheet/export`、`GET /reports/income-statement/export`）
   一律要求 `company_id`（单公司租户也不省略），缺失直接 400，照抄页面读取端点的既有口径。
   `ExportReportRequest`、`ExportQuery` 都补了 `company_id`。
3. **三个专用导出端点从假 JSON 修成真文件** —— 原来
   `GET /reports/balance-sheet/export`、`GET /reports/income-statement/export`、
   `GET /reports/cash-flow/export` 在 `mod.rs` 里只回 `{"file_name": "xxx.csv"}` + 「导出成功」，
   前端 `downloadBlob` 拿到的是 JSON 冒充的 CSV。前两个改为 `text/csv` 附件流（共用同一生成器），
   现金流量表因缺分类数据源诚实 501。
4. **前端页面真正接线** —— `FinancialAnalysisPage` 的「导出」按钮原来是把当前 tab 的
   3～5 个汇总字段在浏览器里拼 CSV（数据真实但粒度只有 3 行）。资产负债/利润表两个 tab
   改为调 `financeReportApi.exportBalanceSheet / exportIncomeStatement`
   （`downloadBlob`，真文件、含全部科目行）；其余 tab 后端没有导出端点，保留前端拼 CSV。
   `financeReportApi` 兼容层补了这两个方法，`ReportQueryParams` 把 `org_id` 放宽为可选并加
   `company_id`（后端本来按 company_id 取数，原类型定义的 `org_id` 必填与实现不符）。
5. **契约同步** —— 单服务提取（`generate.sh --extract --extract-services finance`）后
   精确替换 `docs/api/openapi.json` 里 5 个 operation（四条导出 + 一条 501），
   paths/ops 计数不变（4254/5780）；逐端点比对确认其余 4249 个 operation 字节级一致。

### 本批结论（第十八批）

四个导出入口现在只有一个实现、一种口径（法定报表按公司、存档优先），前端页面按钮调到真文件。
池数字不变（582/578）——这三个专用端点本来就不在候选池里（它们此前被算作契约兜底桩），
价值在「前端按钮从 3 行汇总升级为真实全表导出」。

已知遗留：`check-openapi-coverage` 在 main 上就有 1 条既有漂移
（`POST /api/erp/consolidation/reports/generate` 未注册 spec），与本批无关，需 ERP 侧补注解或登记。

## 第十九批：finance 明细账真实现 + 交易对手/维度明细诚实化（v245，PR #1143）

第十七、十八批做完导出口径后，v244 池里 finance 还有 102 条下线候选。按「先处理会让人看错的」
排序，本批挑三类：**恒回空列表的明细账**（页面看着像没数据，其实没查）、
**把请求原样回显的交易对手档案**（假写入）、**恒回空数组的维度明细**（假查询）。

改动：

1. **交易对手财务档案 6 条全部诚实 501** —— `GET/PUT /counterparty/customers(/{id})`、
   `GET/PUT /counterparty/suppliers(/{id})`。finance 库里没有 counterparty 档案表
   （客户主数据在 CRM、供应商在 SRM/MDM），原实现分别是：列表回
   `{"items": [], "total": 0}` + 「查询成功」（页面显示「0 个客户」）；单条把路径里的
   `customer_id` 原样回显 + 「查询成功」；更新把请求体原样回显 + 「更新成功」（一行都没落）。
   `customer_id`/`supplier_id` 也不做任何校验——传任意字符串都「成功」。现统一
   `ApiResponse::not_implemented`，文案写明主数据归属，便于前端引导到 CRM/SRM。
2. **明细账从"恒空"改为真查** —— `GET /api/finance/reports/account-ledger` 原来固定回
   `{"items": [], "total": 0}` + 「查询成功」。新增
   `FinanceService::get_account_ledger_range`：与 `GET /ledger` 同一张
   `finance.core_finance_ledger`，按 `account_id` / `account_code` 过滤 +
   `period` 闭区间（`start_period`/`end_period`，单 `period` 收成同起同止），
   `ORDER BY voucher_date, id`。handler 侧硬约束：`account_code` 或 `account_id` 必传
   （明细账不返回全库流水）、期间范围必传，缺失 400；`period` 里的 `-` 统一去掉
   （库内 `period` 是 `YYYYMM`）；返回对齐 `PaginatedResult` 形状
   （`items/total/page/pagesize/total_pages`），在内存分页（单科目单期间行数有界，避免
   多一次 SQL 往返）。前端 `reportApi.getAccountLedger` 的类型本来就已声明
   `account_id/start_period/end_period/page/page_size`，此前只是拿不到数据。
3. **维度明细从"恒空"改为诚实 501** —— `GET /api/finance/reports/dimension-detail` 原来回
   `{"items": []}` + 「查询成功」。辅助核算维度（部门/项目/客户…）需要按维度归集的
   余额/发生额表，finance 库里没有这样的表，也没有维度→科目的映射，无法凭空出数；
   改为 501 并写明缺什么，不保留空数组。
4. **契约同步** —— 单服务提取后精确同步 `docs/api/openapi.json` 里这 8 个 operation 的
   `responses`（200 描述改写、新增 400/501），paths/ops 仍 4254/5780；
   逐 leaf 比对确认改动只落在这 8 条 `responses` 上，其余 4246 个 operation 一个字节没动
   （提取链路与仓库 spec 的 schema 命名/security scope 有系统性差异，所以只同步
   纯 description 的状态码段，不整段替换 operation）。

### 本批结论（第十九批）

一条端点从假数据变成真数据（明细账，与 `/ledger` 同源），七条从假成功变成诚实 501
（6 条交易对手 + 维度明细）。池数字不变（582/578）：明细账的 `reportApi.getAccountLedger`
至今没有页面调用点，交易对手六条的前端方法只在单测里被引用，两者都仍在下线候选/待接线状态——
能力做实不等于有人用，这正是池区分「已绑定」和「可下线」的意义。

## 第二十批：forecasting 整模块内存桩诚实化（v246，PR #1146）

账单/账龄/对账三条线查完后，`svc/finance/src/modules/forecasting.rs` 是 finance 里最后一块
**完全不碰数据库**的模块：12 条端点全部调静态方法在内存里现编结果，文件里 `sqlx::` 出现 0 次。

具体造假形态：

- **现金流预测**（`/forecasting/cash-flow/{period}`、`/scenarios`、`/accuracy`）：
  `forecast_cash_flow` 直接返回写死金额（乐观 1,920,000 / 中性 1,420,000 / 悲观 1,520,000 一类），
  `build_forecast_items` 只是把这些数按 30 天平均摊开；`get_forecast_accuracy` 写死
  `87/89/85` 与 `sample_count: 180`，没有任何历史预测与实际值参与计算。
- **预算差异**（`/budget-variance/{period}`、`/trend`、`/significant`）：
  `analyze_budget_variance` 用固定的预算/实际数拼差异项，`calculate_variance_trend`
  硬编码「环比变化 12%」，`identify_significant_variances("current")` 忽略传入期间。
- **智能告警**（`/alerts`、`/alerts/summary`、`/alerts/rules` POST/PUT、
  `/alerts/{id}/acknowledge`、`/alerts/{id}/resolve`）：`evaluate_alerts` 用
  `default_rules()` 每次现场生成带新 UUID 的「活跃告警」，创建/更新/确认/解决全部不落库，
  确认与解决还会回填 `rule_id: Uuid::new_v4()`——同一个告警两次操作拿到不同规则 id。

处理：12 条端点统一改 `ApiResponse::not_implemented`，分三组文案写明缺什么
（历史现金流明细与预测模型 / 预算表数据 / 告警规则与告警记录表）。内部模拟算法与单测保留
（`pub` 项不触发 dead_code），登记在「已知局限」，留给整模块下线批次一并清理；
本轮不删路由、不删结构体，避免契约一次性掉 12 条 path。

契约：单服务提取后同步 12 个 operation 的 `responses`（200 改写 + 新增 501），
paths/ops 仍 4254/5780；逐 leaf 比对确认改动只落在这 12 条 `responses`。
注意其中两条注解写的 path 是 `/forecasting/...`（缺 `/api/finance` 前缀），
同步时按仓库 spec 里已有的 `/api/finance/...` 找到对应 operation，不改 path 本身——
前缀缺失属既有注解缺陷，本批不改（改动会新增/删除 path，需单独评估）。

### 本批结论（第二十批）

12 条端点从「每次请求现编数据」变成诚实 501。池 582/578 不变：这 12 条里只有 5 条在候选池
（`budget-variance/{period}`、`/trend`、`significant`、`cash-flow/{period}/scenarios`、`alerts`），
其余不在池里是因为前端 api 层有同名方法声明但无页面调用；造假消失不改变「有没有人调」的判定。

## 第二十一批：erp 主数据治理看板整模块诚实化（v247，PR #1148）

finance 收完后转到 erp 的 98 条下线候选。候选高度集中在 master-data 系列，先挑
`svc/erp/src/modules/master_data_dashboard.rs`——8 条端点、文件内 `sqlx` 出现 0 次、
数据全在 `LazyLock<GovernanceDashboardStore>` 的进程内 HashMap 里。

具体造假形态：

- **widget 数据写死**（`GET /dashboard/{id}/data`）：KpiCard 的 `value` 直接用
  `refresh_interval * 0.3` 算出来（刷新间隔变成指标值）；BarChart/PieChart 固定
  `["客户","供应商","物料","产品"]` + `[1280, 860, 2100, 1540]`；LineChart 固定 6 个月的
  `[1200, 1350, 1420, 1380, 1500, 1620]`；DataTable 固定「合格率 92.5% / 责任人张三李四王五」。
- **KPI 摘要**（`GET /dashboard/kpi/summary`）：把上述写死 widget 的 summary 去重拼起来。
- **看板 CRUD**：创建/更新/删除只动进程内 HashMap，重启即丢、多实例互不可见；
  `refresh` 只改 `last_updated` 时间戳，数据不变。
- 库里没有治理看板表（`database/` 下无 `governance_dashboard` / `mdm_dashboard` 建表）。

处理：8 条端点统一 `ApiResponse::not_implemented`（文案写明缺表与写死值样例），
删除 164～588 行的内部实现段（内存 store、ensure_dashboard_initialized、写死 widget 生成器），
只留请求 DTO 与 8 个 handler，避免留下「无人调用但仍在编译的假数据生成器」。
types（`DashboardLayout`/`DashboardData` 等）保留：`pub` 项不触发 dead_code，
但已无端点返回它们，登记待整模块下线批次清理。

### 附带核查结论：settlement_center 的「双前缀」不是缺陷

池里 15 条 `/api/finance/api/core/settlement-center/...` 标为「疑似差异」。核查后确认
**这个路径是真实对外的**：`svc/server/src/modules/finance_real_module.rs` 用
`nest("/api/finance", ...)` 挂 finance 模块，而 `settlement_center/routes.rs` 内部写的是
完整路径 `/api/core/settlement-center/...`，两者相加就是双前缀。
`check-route-annotation-paths.py` 也确认「注解 path 与真实挂载一致（未登记漂移 0）」。
曾试图把注解改成 `/api/core/...`，脚本立刻报 DRIFT 并指出对外路径含 `/api/finance` 前缀，
已回退。正确做法是把模块内路由改成相对路径（`/core/settlement-center/...`）避免双前缀，
但那会改变现有对外 URL，需单独评估（当前前端 0 调用，风险低但属接口迁移，不在本批）。

### 本批结论（第二十一批）

erp 治理看板 8 条从「进程内假数据」变成诚实 501。池 582/578 不变：8 条里只有
`dashboard/{id}/data` 与 `dashboard/kpi/summary` 在候选池，其余 6 条不在池（池判定它们有弱引用），
造假消失不改变「有没有人调」的判定。

## 第二十二批：erp 主数据质量闭环整模块诚实化（v248，PR #1150）

接着第二十一批，取 `svc/erp/src/modules/master_data_quality_loop.rs`（1737 行）。
核查结论：**整模块 26 条端点全部是进程内存储**，文件内 `sqlx` 出现 0 次，
数据在 `OnceLock<Arc<QualityLoopStore>>` 的 `Mutex<Vec<...>>` / `Mutex<HashMap<...>>` 里，
tickets / repair_workflows / data_domains / ownership_matrices 四个容器全部初始空、无种子数据。

具体形态：

- **质量工单**（`create/list/get/assign/start/submit/verify/close/reject/escalate/{id}/history`）：
  `create_quality_ticket` 直接 `tickets.push(ticket)`，历史第一条写死 `actor: "system"`、
  指定 `assigned_to` 时状态改 `Assigned` 并追加一条「自动分配给 xxx」；状态流转全部只改内存。
  库里没有质量工单表。
- **修复工作流**（`create/execute/{id}/execute/{id}/steps/{idx}/execute/{id}/approve/{id}/verify/{id}/get/list`）：
  执行结果 `RepairResult` 在内存里拼，审批只改状态字段。
  `erp.repair_workflows` / `erp.repair_steps` 只存在于本地 dev 库的手工建表，
  仓库从无迁移，生产库从未存在，已在 `database/migrations/20261207190000_drop_legacy_erp_repair_tables.sql`
  下线（迁移注释明确写「erp 质量闭环的修复流实际落在内存 OnceLock」，全仓代码零 SQL 引用）。
- **数据域 / 所有权矩阵**（`domains` CRUD、`ownership-matrix/{entity_type}` 的 get/set、`entities/{entity_type}/owner`）：
  全部存进程内 `HashMap`，重启即丢、多实例不一致。
- **闭环统计**（`quality/loop-stats`）：对上述内存数据计数，重启归零。

处理：26 条统一 `ApiResponse::not_implemented`，按四组（工单 / 修复流 / 所有权 / 统计）四条文案，
删除「内存存储」段（`QualityLoopStore` 与 `get_quality_loop_store()`），清掉随后不再使用的
`std::sync::Arc` / `tokio::sync::Mutex` 导入。
types（`QualityTicket`、`RepairWorkflow`、`DataDomain`、`QualityLoopStats` 等）与请求 DTO 保留：
`pub` 项不触发 `dead_code`，但已无端点返回，登记待整模块下线批次清理。

契约同步 26 个 operation 的 `responses`：原有带 `content` 的 200 条目原样保留，
仅补 501（写明无持久化表、数据存进程内 OnceLock）与 500 的纯 description 条目。
26 条注解路径里有 3 条带 `/api/erp` 前缀（`entities/{entity_type}/owner`、`ownership-matrix/{entity_type}` 的 get/put、
`repair-workflows/{id}/steps/{step_index}/execute`），其余是相对 erp 模块前缀的写法，
`check-route-annotation-paths.py` 确认「未登记漂移 0」。paths/ops 仍 4254/5780，
逐 leaf 比对 52 处差异全部落在目标 op 的 `responses/500|501`。

### 本批结论（第二十二批）

该模块在池里的 16 条（工单 6 条 + 修复流 7 条 + domains 2 条 + owner 1 条）从「内存假数据 / 假成功」变为诚实 501。
池 582/578 不变：501 不等于下线，端点仍然存在（是否有人调用的判定不变）。
模块内另外 10 条（`create_quality_ticket`、`list_quality_tickets`、`get_quality_ticket`、
`assign_quality_ticket`、`close_quality_ticket`、`domains` 的另 3 条、`ownership-matrix` 的 get/put 之外的
`get_ownership_matrix`、`get_quality_loop_stats` 等）本来就不在候选池，一并诚实化，
避免同一模块里一半真一半假。

## 第二十三批：erp 质量 AI 与质量报告/趋势诚实化（v249，PR #1153）

第二十二批把质量工单/修复流/所有权/统计诚实化后，同一片还有两组：

**一、`master_data_quality_ai.rs`（1239 行，`sqlx` 0 次）的 6 条端点**

- 评分对象不是库里的主数据，是 `build_entity_profiles()` 里硬编码的 6 域样本
  （`C001 优质客户A`、`C002 盛达贸易集团`……），注释写着「真实数据由 MDM_GRAPHQL_STORE 派生」，
  实际代码没有任何派生逻辑。
- 完整度/准确度/一致性/及时性/唯一性/有效性六项分数、风险因子、异常检测、线性回归预测
  都是对这些写死样本做算术，结果存 `LazyLock<QualityAiStore>`（scores / anomalies /
  quality_history 三个 `tokio::sync::Mutex`），重启即丢。
- 历史序列也是现编：每个实体 8 个时间点，`base - i*1.2 + ((i*1.3 + code.len()) % 3.0) - 1.5`。

处理：6 条统一 `not_implemented`，删掉 `QualityAiStore`、`get_quality_ai_store`、
`ensure_quality_ai_initialized`、`build_entity_profiles`、六个 `score_*`、`weighted_overall`、
`build_risk_factors_and_recommendations`、`detect_anomalies_internal`、`linear_regression`、
`predict_quality_internal`。单测只覆盖 pub 类型的序列化/反序列化，保留并全部通过（1865 项）。

**二、`master_data_quality_trend.rs` 的凭空造数 + 两处静默吞错**

`get_quality_trend` 整体是真 SQL（读 `erp.erp_master_data_quality_reports`），但有两个问题：

- 查询失败时 `if let Ok(rows)` 把错误吞掉，继续走下面的循环——而循环的 `else` 分支
  会**用日期时间戳现编当天分数**：`base = 85.0 + (i % 5)*3.0`、`variance = (timestamp % 100)/5.0`、
  `checked = 50 + (i%20)*5`、`issues = (100-score)*checked/100/3`。也就是说数据库里一条报告都没有时，
  接口仍能画出漂亮的 7/30/90 天趋势曲线，全是编的。
- 处理：`Err` 改为 `server_error` 并 `tracing::error`；删除 `else` 编造分支，没有当日报告的日期不再补点。

`master_data_quality_rules.rs::get_quality_report`（同样真 SQL）的 `Err` 分支原来返回
`ApiResponse::success(空列表, "质量报告列表（空）")`——查询失败也回成功。改为 `server_error`；
行解析失败从 `.ok()` 静默丢弃改为 `tracing::warn` 后跳过，不再无声吞掉坏行。

### 本批结论（第二十三批）

- 质量 AI 6 条：4 条在候选池（`anomalies`、`predict` 两份、`stats`），2 条（`score/{id}`、`batch-score`）不在池，一并诚实化。
- `get_quality_trend`、`get_quality_report` 是真实现，本批只修「错误当成功」与「缺数据现编」，不改 SQL 与返回结构。
- 池 582/578 不变；paths/ops 仍 4254/5780，契约只同步 8 个 op 的 `responses`（6 条质量 AI 加 501、trend/report 加 500）。

## 第二十四批：erp 主数据智能匹配与自动分类诚实化（v250，PR #1158）

两个模块共用同一批硬编码样本，且全部 0 sqlx，必须一起处理（`master_data_classification.rs`
第 10 行 `use super::master_data_matching::{build_entity_profiles, EntityProfile}`）。

**`master_data_matching.rs`（842 行，0 sqlx，4 条端点）**

`build_entity_profiles()` 写死 6 域样本，连字段值都是固定串：客户电话统一 `13800138000`、
邮箱 `C001@example.com`、地址统一「北京市朝阳区」，物料价格统一 `99.50`，供应商等级统一 `A`。
`find-matches` / `find-duplicates` / `duplicate-groups` / `suggest-merge` 就是对这些样本跑
Levenshtein + Jaro-Winkler + 拼音/缩写相似度，重复组存 `LazyLock<SmartMatcherStore>`。

**`master_data_classification.rs`（895 行，0 sqlx，6 条端点）**

- 分类树 `build_preset_categories()` 写死（客户/供应商/物料/员工/科目/组织及其子类），
  规则 `build_preset_rules()` 写死；被分类对象是上面那批匹配样本。
- `learn-rule` 只是把规则 push 进内存 `Vec`，重启即丢。
- `suggest-tags` / `list-categories` / `stats` 都对这套内存分类树输出。

处理：10 条统一 `not_implemented`，删除 `EntityProfile`、`build_entity_profiles()`、
六个相似度函数（`levenshtein` / `levenshtein_similarity` / `jaro_winkler` /
`phonetic_similarity` / `abbreviation_similarity` / `match_field_value`）、`weighted_match`、
两套 store（`SmartMatcherStore` / `AutoClassifierStore`）与初始化器、预设分类树/规则、
`tfidf_score` / `apply_rules` / `classify_entity_internal` / `build_category_path` /
`suggest_tags_internal`。文件从 842→312、895→194 行，删除的行全部是不可达的假数据生成器。
types 与请求 DTO 保留，`pub` 项不触发 `dead_code`；单测只测 pub 类型序列化，1865 项全过。

### 本批结论（第二十四批）

- 池内 7 条（matching 4 + classification 3）从「对写死样本算相似度」变为诚实 501；
  池外 3 条（`classify-entity`、`batch-classify`、`get-stats`）一并处理，避免同模块一半真一半假。
- 池 582/578 不变；paths/ops 仍 4254/5780，契约同步 10 个 op 的 `responses`，24 处 leaf 差异全在目标 op 内。

## 第二十五批：erp MDM 全生命周期（mdm-v49）整家族诚实化（v251，PR #1160）

`svc/erp/src/modules/mdm_v49*.rs` 五个文件（types 715 / archive 876 / retirement 588 /
stats 448 / lifecycle 327，共约 2950 行）全部 `sqlx` 出现 0 次，共用
`mdm_v49_types.rs` 里的 `LazyLock<LifecycleStore>`：

```rust
pub struct LifecycleStore {
    pub entities: Mutex<HashMap<String, LifecycleEntity>>,
    pub retirement_plans: Mutex<Vec<RetirementPlan>>,
    pub archive_policies: Mutex<Vec<ArchivePolicy>>,
    pub archive_records: Mutex<Vec<ArchiveRecord>>,
    pub events: std::sync::Mutex<Vec<LifecycleEvent>>,
    pub initialized: Mutex<bool>,
}
```

启动时 `ensure_initialized()` 现编种子：三条归档策略（财务凭证 3 年→Glacier、客户主数据
5 年→Cold、停用物料 1 年→Warm）、生命周期实体（`阿里巴巴集团 / C0001 / zhangsan / lisi`）等。
库里没有生命周期实体表、退役计划表、归档策略/记录表（`database/` 下无对应建表）。

具体形态：

- **生命周期**（6 条）：`list/create/get` 实体、`transition` 阶段、`update task`、`events`
  全部读写内存 map，阶段流转与任务完成只改内存。
- **退役**（11 条）：计划、影响评估、通知、确认/执行/回滚/取消，全改内存 Vec；
  `assess_impact` 的「影响面」也是按实体类型现编的常量。
- **归档**（14 条）：策略 CRUD、`run` 归档、记录列表、`restore` 恢复，全部内存；
  同一功能还各有 `_verb` 别名入口（如 `create_archive_policy` 与 `create_archive_policy_verb`）。
- **统计**（7 条）：`stats/{lifecycle,archive,retirement}`、`dashboard`、`sla/check`，
  对上述内存数据计数。

处理：38 条统一 `not_implemented`（四组文案：生命周期 / 退役 / 归档 / 统计），删除
`LifecycleStore`、`get_lifecycle_store`、`ensure_initialized`（含全部种子）、
`default_tasks_for`、`record_event`、`json_first_*` / `payload_first_str` 等内部函数。
types 保留（`pub` 不触发 `dead_code`）。文件规模：types 715→414、archive 876→282、
retirement 588→221、stats 448→117、lifecycle 327→110。

### 附带：`retirement_audit_ratchet.rs` 棘轮随实现下线收紧方向

原棘轮断言源码里必须有 `plan.executed_by = Some(`、`plan.rolled_back_by = Some(`、
`缺乏 plan_id 时拒绝按默认计划…` 等片段——它锁的是「审计字段写进内存计划」这一实现细节。
整模块 501 后这些实现已删，棘轮无法再成立。改为锁新状态（不是放宽）：

- 退役模块每条 handler 必须 `not_implemented(RETIREMENT_NOT_IMPLEMENTED)`，计数 ≥ 11；
- 模块内不得再出现 `ApiResponse::success`（有就等于又端点在假装成功）；
- 不得出现 `let _ = req;` / `let _ = payload;`（请求体不许静默丢弃）；
- 不得出现 `plans.first_mut()`（verb 别名不许对第一条计划动手）。

待退役计划表落地后，应重新收紧为「executed_by / rolled_back_by / rollback_reason /
rolled_back_at 必须落到 SQL」。`default_tasks_for` / `record_event` 的单测随实现删除，
其余枚举序列化单测保留（1839 项全过）。

### 本批结论（第二十五批）

池内 9 条（archive 5 + retirement 2 + stats 2）与池外 29 条一并诚实化，
消除「同一模块一半真一半假」。池 582/578 不变；paths/ops 仍 4254/5780，
契约同步 38 个 op 的 `responses`，105 处 leaf 差异全在目标 op 内。

## 第二十六批：erp 主数据同步 / 同步 V2 / 合规审计三次诚实化（v252，PR #1161）

三份文件全部 `sqlx` 出现 0 次，是本条线里假程度最深的一批：

**一、`master_data_sync.rs`（1101 行，0 sqlx，11 条端点）**

`SyncStore { jobs: Mutex<Vec<SyncJob>>, dead_letters: Mutex<Vec<DeadLetterEntry>> }` 挂在
`OnceLock<Arc<...>>` 上，创建任务只 push 内存 Vec。最赤裸的是两个私有函数：

```rust
async fn simulate_sync_step(target_system: &str, operation: &str) -> bool {
    let _ = (target_system, operation);
    true
}
```

`simulate_compensation` 同样直接 `true`——**任何目标系统、任何操作都恒成功**，
死信重放与批量重放也只是把内存条目改回 pending、计个数字。库里没有同步任务表与死信表。

处理：11 条统一 `not_implemented(SYNC_NOT_IMPLEMENTED)`，删除 `SyncStore`、`get_sync_store`、
`execute_sync_job`、`simulate_sync_step`、`simulate_compensation`，清掉 `Arc` / `Mutex` /
`StatusCode` 导入。`delete_dead_letter` 原签名是 `Result<StatusCode, (StatusCode, Json<...>)>`，
改为 `ApiResponse<serde_json::Value>` 才能走统一响应类型。文件 1101→561 行。

**二、`master_data_sync_v2.rs`（706 行，0 sqlx，6 条端点）**

`lazy_static! { static ref SYNC_ENGINE_V2_STORE: tokio::sync::Mutex<SyncEngineV2Store> }`，
`SyncEngineV2Store::new()` 在启动时直接生成 `tenant-a/tenant-b/tenant-c × 3` 条假任务：
状态按 `i % 4` 编成 completed/running/pending/failed，失败原因写「同步失败: 网络超时 #i」，
优先级队列与 `tenant_stats` 也是内存记账。单测只覆盖 pub 类型的序列化。

处理：6 条统一 `not_implemented(SYNC_V2_NOT_IMPLEMENTED)`，删除 store 与种子（注意插入点必须
落在首个 `#[utoipa::path(` 之前，否则会把注解一起删掉——本批踩过）。文件 706→380 行。

**三、`master_data_compliance_audit.rs`（1033 行，0 sqlx，9 条端点）**

`LazyLock<ComplianceAuditStore { rules, findings, initialized }` 三个 `tokio::sync::Mutex`；
`ensure_compliance_audit_initialized()` 首次调用时预置写死的合规规则清单与审计发现，
规则框架（GDPR/SOX/ISO27001/数据治理/内部策略/自定义）与评级（A–F）都在代码里算，
报告与评分卡对内存数据汇总。库里没有合规规则表、审计发现表。

处理：9 条统一 `not_implemented(COMPLIANCE_NOT_IMPLEMENTED)`，删除存储段与全部私有业务函数
（`ensure_compliance_audit_initialized` / `create_compliance_rule` / `list_compliance_rules` /
`run_compliance_check` / `get_audit_findings` / `resolve_finding` / `generate_audit_report` /
`get_audit_scorecard` / `get_compliance_audit_stats` 等），清掉 `LazyLock` 导入。
types（`ComplianceRule`、`AuditFinding`、`AuditScorecard` 等）与请求 DTO 保留待整模块下线清理。
文件 1033→429 行。

契约：26 个 operation 的 `responses` 只做状态码同步——原有带 `content` 的 200 条目原样保留，
`delete_dead_letter` 的 204 改为 200（源码注解与返回类型都已是 200），统一补 501（写明内存形态）
与 500（「服务内部错误」）的纯 description。paths/ops 仍 4254/5780，逐 leaf 比对 54 处差异
全部落在目标 op 的 `responses` 内。注解路径有 4 条带 `/api/erp` 前缀（合规审计的 rules/check/
resolve/stats），其余为相对写法，`check-route-annotation-paths.py` 确认未登记漂移 0。

### 本批结论（第二十六批）

池内 17 条（sync 5 + sync_v2 4 + compliance 8）从「内存模拟 / 恒成功 / 预置种子」变为诚实 501；
池外 9 条（`create_sync_job`、`get_sync_job`、`list_sync_jobs`、`retry_sync_job`、`cancel_sync_job`、
`get_sync_stats`、`create_sync_job_v2`、`list_sync_jobs_v2`、`resolve_finding_handler` 等）一并处理，
避免同模块一半真一半假。池 582/578 不变（P0 0 / P1 1 / P2 3）：501 不等于下线，端点仍然存在。
nextest 1839 项全过（`test_sync_status_serialization` 等类型序列化单测保留）。

## 第二十七批：erp 知识图谱 / 元数据 / 血缘影响 / 数据目录整家族诚实化（v253，PR #1163）

沿用第二十六批的判定口径（`sqlx` 0 次 + 进程内 `LazyLock` 存储 + 硬编码种子），同片还有四个模块，
共 42 条端点，一起处理避免「同一片一半真一半假」：

**一、`master_data_graph.rs`（2055 行，0 sqlx，14 条）**

`KnowledgeGraphStore` 六个 `RwLock<Vec<_>>`（graph_nodes / graph_edges / concepts / triples /
inference_rules / initialized），`ensure_knowledge_graph_initialized()` 按 6 个域
（客户 5 个 / 供应商 4 个 / 物料 6 个 / 员工 4 个 / 会计科目 3 个 / 组织 3 个）现编节点，
实体名写死 `C001 华信科技有限公司`、`C002 盛达贸易集团`、`C003 恒泰制造股份` 等，
地址统一「北京市朝阳区」「上海市浦东新区」，边按域内/跨域规则批量生成。
图遍历、最短路径、多跳、三元组推理、相似实体与关联推荐全部对这张内存图做算法。
文件 2055→619 行，删除存储段、`// ==== 图算法实现 ====` 与 `// ==== 推荐引擎实现 ====` 两整段。

**二、`master_data_metadata.rs`（899 行，0 sqlx，11 条）**

`MetadataStore` 三个 `tokio::sync::Mutex<Vec<_>>`（schemas / records / relations），
`ensure_metadata_initialized()` 预置 `schema-customer-v1`「客户元数据」等硬编码 schema
（字段名 `customer_name`、类型 String、required 等全在代码里）。创建/更新 schema、记录校验、
upsert、查询、关系登记全部内存操作。文件 899→378 行。

**三、`master_data_lineage_impact.rs`（1299 行，0 sqlx，10 条）**

`LineageTraceStore`（nodes / edges / impact_reports / initialized），
`ensure_lineage_trace_initialized()` 按 8 个域与 `CUST001 华信科技`、`CUST002 盛达贸易`、
`CUST003 恒泰制造` 等实体现编血缘节点与边。溯源、上下游、数据来源、影响分析、
关键路径、环检测全部对内存图计算。文件 1299→341 行；
删除三处「功能」段（Part 1/2/3），保留三个 Handler 段。

**四、`master_data_catalog.rs`（694 行，0 sqlx，7 条）**

`DataCatalogStore`（entries / initialized），`ensure_catalog_initialized()` 预置
`catalog-001`「客户主数据」（负责部门「销售部」、负责人「张三」）等种子。检索、条目 CRUD、
热度榜、统计全部内存计算。文件 694→247 行。

处理：42 条统一 `not_implemented`（四条文案：GRAPH / METADATA / LINEAGE / CATALOG），
删除四个 store 与初始化器（含全部种子）、图算法与推荐引擎、血缘/影响/目录的全部私有实现；
清掉随之失效的 `LazyLock`、`RwLock`、`HashSet`、`VecDeque`、`TopemsError` 导入。
types 与请求 DTO 保留待整模块下线清理。`cargo check -p topems-erp` 0 error 0 warning。

契约：42 个 operation 的 `responses`——保留原 200（`get_graph_stats` 原有 500 一并归一为
「服务内部错误」），统一补 501（写明内存种子形态）与 500 的纯 description。
paths/ops 仍 4254/5780，逐 leaf 比对 84 处差异全部落在目标 op 的 `responses` 内；
注解路径全部为相对写法，`check-route-annotation-paths.py` 未登记漂移 0。

### 本批结论（第二十七批）

池内 16 条（graph 5、metadata 4、lineage 4、catalog 3 类）从「对硬编码种子算图/算元数据」变为诚实 501；
池外 26 条一并处理。池 582/578 不变（P0 0 / P1 1 / P2 3），501 不等于下线。
nextest 1839 项全过。

## 第二十八批：erp 服务注册诚实化 + HR 代理假成功修复（v254，PR #1164）

继续扫描剩余 `sqlx` 0 次的 erp 模块，先把「不是假数据」的排除掉，避免误伤：

- `health.rs`（2 条）：`shared_core::simple_health_check` 带真实 `system_pool` DB 检查，是真实现。
- `procurement_e2e.rs`（2 条）：`validate_procurement_chain` 是纯计算校验器（PO/GRN/发票/付款数量与金额平衡、复式记账平衡），输入由调用方传入、不需要数据库，是真实现。
- `master_data_gateway.rs`（4 条）与 `master_data_maturity.rs`（4 条）：内存 store 无疑是假的，但**前端已完整接线**
  （`apps/web/src/api/erp/mdmGateway.ts` 的 route/batch/aggregate/stats、`MdmGatewayPage.tsx`、
  `api/erp/core/mdmRefs.ts` 的 `maturity/compare`）。单方面改 501 会打断页面，属「不留隐患」的反面，
  不放进本批，登记为「需真实现或前后端一起下线」。

本批只处理两处可安全动的：

**一、`master_data_service_registry.rs`（6 条，0 sqlx，前端 0 引用）**

`lazy_static` 的 `SERVICE_REGISTRY: Mutex<ServiceRegistryStore>`，`new()` 预置 4 个服务：
`svc-erp`（ERP 服务，`http://erp:8080`，domains customer/supplier/material）、`svc-crm`、`svc-finance`、`svc-hr`，
状态一律 `"healthy"`，`capabilities` 写死 read/write。注册、注销、心跳（只把 `last_heartbeat` 改成当前时间）、
健康检查全部改进程内 `HashMap`，没有真实服务发现或探测。

处理：6 条统一 `not_implemented(SERVICE_REGISTRY_NOT_IMPLEMENTED)`，删除 store 与 4 条种子、
清掉 `std::collections::HashMap` 导入；类型与请求 DTO 保留。文件 439→243 行。

**二、`hr_proxy.rs`（15 个代理 op，两处假成功）**

代理本身是真的（`TypedServiceClient<HrmApi>` + 租户头透传），但两处把错误改写成成功：

- 下游 404（HRM 尚未实现的 dashboard/payrolls/attendances/by-user 等端点）被改写成
  `HTTP 200 + {"code":200,"success":true,"data":null}`，注释写「避免前端裸 404」——正是
  「空返回 + 查询成功」。改为原样透传 404，body `code:404, success:false`。
- 下游不可用时返回 `{"code":502,...}` 但 HTTP 状态仍是 200——「错误当成功」。改为真实 `502 Bad Gateway`。

15 个 op 的注解补 404（上游未实现，原样透传）与 502（HRM 不可用）两条纯 description。

契约：6 个服务注册 op 保留原 200、补 501/500；15 个 HR 代理 op 保留原 200、补 404/502。
paths/ops 仍 4254/5780，逐 leaf 比对 42 处差异全部落在目标 op 的 `responses` 内。

### 本批结论（第二十八批）

- 池内 6 条（service_registry 5 + `proxy_get_attendance` 1）从「内存服务清单」变为诚实 501；
  `mdm_service_health` 在池里标「非前端绑定」，一并 501。
- HR 代理 15 条不再把 404/502 包装成 200 成功（前端 0 调用，改动不影响现有页面）。
- 池 582/578 不变（P0 0 / P1 1 / P2 3）。
- 遗留（明确登记，不在本批擅动）：`master_data_gateway` 4 条与 `master_data_maturity` 4 条前端已接线，
  需真实现（网关真转发 + 统计落库 / 成熟度评估落表）或前后端一起下线，单改 501 会断页面。

## 第二十九批：MDM 网关改真转发（v255，PR #1165）

`master_data_gateway.rs` 原来是纯内存网关：`mdm_gateway_route` / `mdm_gateway_batch` 不做任何
转发，直接返回 `status: 200` 加 `"routed_to": "erp"`、`"data": {"success": true}` 的假回执；
`mdm_gateway_aggregate` 对每个实体返回写死的 `total: 100` / `active: 85` / `quality_score: 87.5`；
`mdm_gateway_stats` 的 `routes` 是 3 条硬编码路由（带 `rate_limit: 1000/500/200` 等并不存在的
限流值），`request_count` 只在这几个假 handler 内部自增。前端 `apps/web/src/api/erp/mdmGateway.ts`、
`MdmGatewayPage.tsx`、`module-configs/erp/config.ts` 已完整接线，页面也已标注「不转发下游」。

处理（v255，4 条）：

- `mdm_gateway_route` / `mdm_gateway_batch`：改为真实 HTTP 转发到聚合入口
  `MONOLITH_SERVICE_URL`（沿用 `TypedServiceClient::from_env` 的既有约定），未配置时回落
  `http://localhost:${ERP_PORT:-8010}`；只允许 `/api/` 开头的路径，拒绝协议、`..` 与网关自身
  前缀（防 SSRF 与递归）；透传白名单头（authorization / content-type / accept / x-tenant-id /
  x-request-id）；下游状态码、响应体（非 JSON 按 8KB 截断为字符串）与真实耗时原样返回。
  方法与路径非法 400，下游不可达或超时 502（真实 HTTP 状态，不再包成 200）。
- `mdm_gateway_aggregate`：没有可核实的多服务聚合数据源，返回 501，不再造
  `total / active / quality_score`。
- `mdm_gateway_stats`：改为 `AtomicU64` 真实计数器（进程内累计、重启清零）；`routes` 改为真实
  可转发的 `/api/<service>/` 前缀清单，`rate_limit` 从假的 1000/500/200 改为 0（当前无流控），
  并新增 `target_base` 与 `aggregate_implemented: false` 供联调核对。
- 前端：`mdmGateway.ts` 头注释与 `GatewayStats` 类型同步；`MdmGatewayPage` 的说明文案
  （zh/en `erp.mdm_gateway_page.memory_notice`）改为「真实转发 + 统计为进程内计数 + 聚合未实现」。

新增单测覆盖方法白名单与大小写、转发路径拒绝 `://`/`..`/自身前缀、`derived_routes` 无虚假限流、
透传头白名单；网关模块 26 个测试全部通过。

契约：同步 4 个 op 的responses（route 200/400/502/500、batch 200/500、aggregate 200/501/500、
stats 200），paths/ops 仍 4254/5780，6 处 leaf 差异全部落在目标 op 内。

### 本批结论（第二十九批）

MDM 网关联调台从「假回执」变成真实转发：页面发出的请求真的打到聚合入口并原样回传下游结果，
`aggregate` 明确 501，统计项全部有真实来源。同为前端已接线的 `master_data_maturity`（4 条）
留待下一批按「真实现成熟度评估落表」或「前后端一起下线」处理。

## 第三十批：成熟度评估合成数据清理（v256，PR #1169）

`master_data_maturity.rs`（549 行）的 4 个端点全部建立在 `build_synthetic_assessment` 上：
按 8 个维度的固定偏移量（`DataQuality +8`、`DataLifecycle -2`、`DataArchitecture +15` 等）合成
分数，优劣势与改进动作也是写死的中文常量；`ensure_maturity_initialized` 首次调用即预置
`maturity-001`（30 分）与 `maturity-002`（45 分）两次「历史评估」，`assess_maturity` 每次在
上一次总分上 +3 分「模拟持续改进」，`generate_improvement_plan` 直接由这份合成分数推导工作量与
周期（「预计提升 5-15 分 / 3-6 个月」）。这些数字与真实主数据治理状态无关。

处理（v256，4 条）：

- `assess_maturity_handler` / `get_maturity_history_handler` / `compare_assessments_handler` /
  `get_improvement_plan_handler` 统一返回 501，删除 `GovernanceMaturityStore`、
  `ensure_maturity_initialized`、`build_synthetic_assessment`、`assess_dimension`、
  `assess_maturity`、`get_maturity_history`、`compare_assessments`、`generate_improvement_plan`
  与 `MaturityDimension` / `MaturityLevel` 的未使用 impl 方法。文件 549→201 行。
- 保留全部契约类型（`MaturityDimension` / `MaturityLevel` / `DimensionScore` /
  `MaturityAssessment` / `AssessmentComparison` / `ImprovementPlan` / `CompareAssessmentsRequest`），
  以便将来接真实指标（质量规则执行结果、标准覆盖率、血缘完整度）落库重实现。
- 前端只有 api 层导出（`apps/web/src/api/erp/core/mdmRefs.ts` 的 `compareMaturity`），无页面/组件
  消费，501 不会断 UI；该导出补一行注释标明「后端未实现，当前返回 501」。

契约：4 个 op 的 responses 增加 501/500（纯 description），paths/ops 仍 4254/5780，8 处差异全部落在
目标 op 内。

### 本批结论（第三十批）

成熟度评估线彻底诚实化：不再有「合成分数 + 预置历史 + 每次 +3 分」的伪评估。
`master_data_gateway`（第二十九批）与 `master_data_maturity`（本批）两块前端已接线端点均已处理完，
erp 侧 `sqlx 0 命中` 的假数据模块清零。

## 第三十一批：MDM GraphQL 假实现清理（v257，PR #1173）

`master_data_graphql.rs`（1028 行）把「REST 模拟的 GraphQL」做成字符串匹配：
`graphql_endpoint` 用 `query.contains("masterData(")`、`query.contains("mdmStats")` 等 14 个
`contains` 分支代替 GraphQL 语法解析（不校验字段、不处理 fragment/alias/变量类型），数据来自
`MdmGraphqlStore` 预置的 6 个域 × 5 条共 30 条 `"{domain} 示例数据 {j}"`（`sample: true`），
create / update / delete / merge / sync 等 mutation 全部改进程内 HashMap 并返回「成功」，
`mdmStats` 返回写死的 5 个活跃服务、50 个今日同步任务与 4 点虚构质量趋势。

处理（v257，1 条）：

- `graphql_endpoint` 返回 501，说明「历史实现按 query 字符串包含判断分派并读进程内示例实体，
  不解析 GraphQL 语法；请改用 REST 端点」。
- 删除 `MdmGraphqlStore` / `MDM_GRAPHQL_STORE` 与 13 个 `handle_*` 分派函数；文件 1028→372 行。
- 保留全部契约类型（`MasterDataEntity` / `MasterDataConnection` / `GraphqlRequest` /
  `GraphqlResponse` / `MdmStats` 等）及 13 个类型序列化单测，便于将来接 async-graphql 与真实
  主数据表重实现。
- 前端 web / mobile / desktop 三端对 `/master-data/graphql` 零引用，501 不影响任何页面。

契约：`graphql_endpoint` 的 responses 增加 501/500（纯 description），paths/ops 仍 4254/5780，
2 处差异全部落在该 op 内。

### 本批结论（第三十一批）

GraphQL「REST 模拟」这一最容易被误认为真实能力的假实现被清除；erp 侧 `sqlx 0 命中` 的模块已全部
收敛为四种合法状态：真实现（health / procurement_e2e / hr_proxy / gateway）、已 501（mdm_v49 五模块 /
dashboard / maturity / graphql）、真转发、以及等前端接线的占位。

## 第三十二批：finance CQRS 内存态清理（v258，PR #1174）

`finance/cqrs_routes.rs` 里 8 个端点走 `get_cqrs_context()` —— 那是 `CqrsContext::new()` 构造的
**进程内** `InMemoryEventStore` + 内存物化视图。具体后果：

- `POST /finance/cqrs/commands/create-voucher`、`/post-voucher/{id}`、`/reverse-voucher/{id}`
  返回「创建凭证成功 / 过账成功 / 冲销成功」，但只写进内存事件流，不落 `finance` 库，重启即丢、
  多实例互不可见；
- `GET views/voucher-summary/{id}`、`views/receivable-aging`、`events/{aggregate_id}`、`stats`
  读的是这份内存视图，永远是空的或本地写入的；
- `POST views/rebuild` 重建的也是内存视图。

同文件另有 `list_events_paginated`（`get_events_by_type`）与 `replay_view`（`async_projector`）
已经走 `get_pg_cqrs_context()` 的真实 PG 实现，两条保持不动。

处理（v258，8 条）：

- 上述 8 条统一返回 501，说明「CQRS 凭证命令与读模型只在进程内生效、未接线 PgCqrsContext」，
  避免写凭证返回成功后实际无数据；
- `rebuild_views` 保留 handler 内 `finance:admin` 强制检查后再 501；
- 前端 web / mobile / desktop 对 `/finance/cqrs/` 零引用，其它服务也不经由 HTTP 调用该前缀，
  501 不影响调用方；
- `InMemoryEventStore` / `CqrsContext` 保留（单测仍在用），仅路由不再引用。

契约：8 个 op 的 responses 增加 501（纯 description），paths/ops 仍 4254/5780，8 处差异全部落在
`/finance/cqrs/` 内。

### 本批结论（第三十二批）

`write 成功但不落库` 这类最危险的假成功被清除；同一模块里已走 PG 的两条端点成为未来接线样板
（把 8 条统一改到 `PgCqrsContext` 需统一 `VoucherSummaryView` / `ReceivableAgingView` 与
`Pg*` 类型的差异，属独立任务）。

## 第三十三批：finance 事件管道 / Saga 内存模拟清理（v259，PR #1177）

`svc/finance/src/modules/event_routes.rs`（358 行、8 个 handler、文件内 `sqlx` 0）整块挂在
`/api/finance` 下，全部走 `get_event_pipeline()`（`OnceLock<EventPipeline>`）：

| 端点 | 现状 |
|------|------|
| GET `/finance/events/handlers` | 返回内存路由表里注册的 handler 名 |
| POST `/finance/events/process` | 事件只 publish 到 `InMemoryEventPublisher`，副作用（`TriggerSync`/`UpdateCache`/`InvalidateView`/`SendNotification`）只被记录进响应，**全仓无执行者** |
| GET `/finance/sagas`、`/finance/sagas/{id}` | 读内存里的 saga 实例，重启即空 |
| POST `/finance/sagas/start` | 注释自述「内存模拟」：`execute_saga` 直接把每个 step 标 Completed，不发 HTTP、不落库，仍返回「已启动并执行」 |
| POST `/finance/sagas/{id}/compensate` | 同上，反向把 step 标 Compensated，不调任何补偿接口 |
| GET `/finance/sagas/stats`、`/finance/pipeline/stats` | 内存计数 |

### 处理

8 条统一改为 501（`EVENT_PIPELINE_INMEMORY_NOT_IMPLEMENTED`），文案说明「事件只发到内存发布器、
副作用只记录不执行、Saga 不发起真实调用也不落库、重启即丢」。域层 `EventPipeline` / `SagaCoordinator` /
`EventRouter` 全部保留（domain 单测仍依赖其真实内存语义），只是 HTTP 面不再对外宣称成功。
路由级 `finance:event:read` 中间件保留，鉴权语义不变。

### 本批结论（第三十三批）

「事件已处理 / Saga 已执行」这类无投递的假成功清零；未来若接真实投递，需要新增 side-effect
执行器与 saga step 的 HTTP caller，并给 saga 实例加持久化表，属独立任务。

## 第三十四批：BI「诚实 501」的 HTTP 状态修复（v260，PR #1180）

前几轮把 BI 一批端点从「返回假数据」改成了 `Json(error_value(501, ...))`，但 `error_value` 只构造
响应体（`{code:501, success:false, message}`），**HTTP 状态仍是 200**——客户端按状态码判断会当成
成功，等于把假成功从「假数据」搬到了「假状态码」。

本批把 14 个纯未实现端点的返回类型从 `Json<serde_json::Value>` 改为
`ApiResponse<serde_json::Value>`（`ApiResponse` 的 `IntoResponse` 按 `self.code` 生成真实 HTTP 状态）：

| 能力（用户点名） | 端点 |
|---|---|
| 导出 | POST `/api/bi/widgets/{widget_id}/export`、GET `/api/bi/reports/{id}/exports`、`/reports/exports/{job_id}`、`/reports/exports/{job_id}/download` |
| 下钻 | POST `/api/bi/widgets/{widget_id}/drilldown/execute`、POST `/api/bi/permission/filter` |
| 全屏 | GET `/api/bi/widgets/{widget_id}/fullscreen` |
| 可视化对象 | GET/POST `/api/bi/visualization` |
| 预测分析 | POST `/prediction/{moving-average,exponential-smoothing,trend,compare}` |
| 行级权限判定 | GET `/api/bi/permissions/check` |

同时把 14 个 op 的 `responses` 从声明的 200/201 收敛为 501（+400/401），契约不再宣称成功。
未改动的同类点：`bi/analytics.rs` 的 `degraded_analytics` helper 被约 30 个领域 KPI 端点共用，
需要逐个改返回类型，单列一批。

### 本批结论（第三十四批）

「HTTP 200 + body code 501」这类状态码级假成功在 BI 14 个端点清零；池 v260 因 3 条契约兜底桩
不再命中而 582→585（585 候选 / 581 下线候选），属预期联动。

## 第三十五批：BI 领域 KPI 降级端点的真实 501（v261）

`svc/analytics/src/modules/bi/analytics.rs`（620 行）的 36 个领域 KPI 端点（summary / development /
quality / production / laboratory / overview / report / srm / ehs / rs / lims / qms / pdm 及 7 个
legacy alias）共用一个 `degraded_analytics(domain)` helper，此前返回 `Json(error_value(501, ...))`，
**HTTP 状态是 200**，与第三十四批同一病根。

### 处理

- `degraded_analytics` 返回类型改 `ApiResponse<Value>`，body 用 `ApiResponse::not_implemented`；
- 36 个 handler 签名 `-> Json<Value>` 全部改 `-> ApiResponse<Value>`；
- `get_module_analytics` 未知模块分支改 `ApiResponse::bad_request`（真实 400）；
- 36 个 op 的 `responses` 由 200/400/401/404/500 收敛为 501(+400)+401；
- 单测与 `tests/analytics_tests.rs` 的断言从 `json["code"]` 改为 `resp.code`，并新增
  「真实 501 状态码」的断言文案。

### 本批结论（第三十五批）

analytics 服务的「200 + body 501」全部清零；至此该服务所有未实现端点都返回真实状态码。
池 v261 稳定 585 候选 / 581 下线候选。

## 第三十六批：IAM auth 错误分支的真实 HTTP 状态（v262，PR #1186）

`svc/unified-core/src/modules/iam/auth.rs`（约 2290 行）里，`login` / `refresh` 等关键路径早已用
`(StatusCode, Json(error_value(...)))` 返回真实状态，但 `register` / `forgot_password` /
`reset_password` 仍是 `Json(error_value(...))`，**HTTP 状态永远是 200**，body 里才带 400/403/409/500/503。
前端 `apps/web/src/api/client.ts` 的响应拦截器成功分支直接 `return response.data`，不看 body 的
`success`/`code`，所以「注册失败」「找回密码拒绝」在前端都表现为成功 —— 与第三十四/三十五批同一病根。

### 处理

- 新增文件内 helper `err_json(code, msg) -> Response`，内部
  `(StatusCode::from_u16(code).unwrap_or(500), Json(error_value(code, msg))).into_response()`；
- 三个 handler 的 26 处错误返回由 `Json(error_value(...))` 改 `err_json(...)`：
  `register` 用 400/403/409/500，`forgot_password` 用 400/500/503，`reset_password` 用 400/500；
- 三个 handler 返回类型 `-> Json<serde_json::Value>` 改 `-> Response`，成功分支补 `.into_response()`；
- 三段 `utoipa::path` 的 `responses` 由「200 + 500」补齐真实错误码（register 加 403，
  forgot 加 400/503，reset 加 400），`docs/api/openapi.json` 同名 3 个 op 的 `responses` 同步。

`logout`（1213 行）返回类型本就是 `impl IntoResponse` 且各错误分支已 `.into_response()`，真实状态
已正确，本批未动。

### 同文件未处理项（事实）

`list_sessions`(1886)、`delete_session`(2042)、`revoke_all_sessions`(2155) 仍在 claims 解析失败分支
返回 `Json(json!{"code":400, ...})`，HTTP 仍是 200，属同病根，留待后续批次。

### 本批结论（第三十六批）

`cargo check -p topems-unified-core` 0 error / 0 warning；`iam::auth` 单测 24 passed；
全仓 `check-cargo-fmt.sh` PASS；empty-handlers / silent-fallback / route-annotation / status-vocab 全绿。
池 v262 不变：585 候选 / 581 下线候选（3 个端点前端均有引用）。

## 第三十七批：IAM 会话管理与 login/logout 残留（v263，PR #1193）

第三十六批把 `register`/`forgot_password`/`reset_password` 改真实状态后，同文件还有两类漏网：

1. `list_sessions` / `delete_session` / `revoke_all_sessions` 三个 handler 用**手写**
   `Json(json!{"code": N, "success": false, "data": null, "message": ...})` 返回错误，
   HTTP 恒为 200；
2. `login` 的 JWT 编码失败分支与 `logout` 的 commit 失败分支写的是
   `Json(error_value(500, ...)).into_response()` —— 只做了 `into_response()`，
   **没有配 `StatusCode`**，状态仍是 200。

### 处理

- 三个 session handler 的 13 处错误返回改 `err_json(code, msg)`：`list_sessions` 400/500，
  `delete_session` 400/404/500，`revoke_all_sessions` 400/401/500；成功分支补 `.into_response()`；
  三个签名 `-> Json<serde_json::Value>` 改 `-> Response`（`data` 字段在错误 body 里略去，
  前端错误分支不读 body）；
- `login` 的 Token 生成失败、`logout` 的 Logout commit failed 两处改 `err_json(500, ...)`；
- 三段 utoipa responses 补齐（sessions 加 400，sessions/{id} 加 400/404，revoke-all 加 400/500）；
  spec 里这三个 op 挂在 `/api/core` 前缀，3 个 op responses 同步；login/logout 的 500 契约本就已声明，未改。

### 本批结论（第三十七批）

`cargo check -p topems-unified-core` 0 error / 0 warning；全仓 `check-cargo-fmt.sh` PASS；
`nextest -p topems-unified-core` 1174 tests：1173 passed / 1 failed / 172 skipped，唯一失败是
`master_closed_loop_e2e::master_routes_enforce_system_write_permission`，报 PG `28P01`
（本机测试库密码认证失败，环境问题，与本批改动无关）；empty-handlers / silent-fallback /
route-annotation / status-vocab 全绿。池 v263 不变：585 候选 / 581 下线候选。

至此 `iam/auth.rs` 内已无「HTTP 200 + body 错误码」：错误分支要么是 `(StatusCode, Json)` tuple，
要么走 `err_json`。

## 第三十八批：IAM 岗位端点真实 HTTP 状态（v264，PR #1197）

`svc/unified-core/src/modules/iam/position.rs`（471 行）5 个 handler 全部 `-> Json<serde_json::Value>`，
21 处错误返回是 `Json(error_value(...))`，HTTP 恒 200（第三十四～三十七批同一病根）。

### 处理

- 文件内新增 `err_json(code, msg) -> Response` helper；
- 21 处 `Json(error_value(...))` 改 `err_json(...)`：`list_positions` 500，`create_position` 500，
  `get_position` / `update_position` / `delete_position` 404+500；
- 5 个 handler 签名 `-> Response`，4 处成功 `Json(json!{...})` 补 `.into_response()`；
- `get_position` / `update_position` / `delete_position` 三段 utoipa responses 补 404；
  spec 中 `/api/core/iam/positions/{id}` 的 get/put/delete 三个 op responses 同步。

### 本批结论（第三十八批）

`cargo check -p topems-unified-core` 0 error / 0 warning；全仓 fmt PASS；nextest 1173 passed /
1 failed / 172 skipped（唯一失败仍是 `master_closed_loop_e2e` 的 PG `28P01` 本机测试库密码问题）；
empty-handlers / silent-fallback / route-annotation / status-vocab 全绿。池 v264 不变：585 候选 / 581 下线候选。

## 第三十九批：IAM 角色与角色权限端点真实 HTTP 状态（v265，PR #1200）

`svc/unified-core/src/modules/iam/role.rs`（1197 行）原本就有一个 `json_error(code, msg)` helper，
但它返回 `Json<serde_json::Value>` —— 73 处错误返回、8 个 handler 全是 HTTP 200。
其中若干处还被权限校验函数以 `Result<_, Json<Value>>` 的 `Err` 承载（第 35 行）。

### 处理

- `json_error` 返回类型改 `Response`（`StatusCode::from_u16(code)` + `error_value` body + `into_response`）；
- 权限校验函数签名 `Result<Vec<Uuid>, Json<serde_json::Value>>` 改 `Result<Vec<Uuid>, Response>`；
- 18 处裸 `Json(error_value(...))`（未走 helper）统一改 `json_error(...)`；
- 8 个 handler 签名 `-> Response`，9 处成功 `Json(json!{...})` 补 `.into_response()`；
- 8 段 utoipa responses 按各 handler 实际错误码补齐：
  list 403/500、create 400/403/409/500、get 400/403/404/500、
  update 400/403/404/409/500、delete 400/403/404/409/500、
  get_permissions 400/403/500、add_permission 400/403/404/500、
  remove_permission 400/403/404/500；spec 8 个 op responses 同步。

### 本批结论（第三十九批）

`cargo check -p topems-unified-core` 0 error / 0 warning；全仓 fmt PASS；nextest 1173 passed /
1 failed / 172 skipped（唯一失败仍是 `master_closed_loop_e2e` 的 PG `28P01` 环境问题）；
empty-handlers / silent-fallback / route-annotation / status-vocab 全绿。池 v265 不变：585 候选 / 581 下线候选。

期间并行会话的 #1194/#1195/#1196 又在 `erp/consolidation/reports.rs` 引入 4 处 rustfmt 违规，
已用独立 fmt PR #1198（`c18c89759`）修掉。

## 第四十批：IAM 用户权限与用户岗位端点真实 HTTP 状态（v266，PR #1202）

`svc/unified-core/src/modules/iam/user_permission.rs`（394 行，2 handler，17 处错误返回）与
`user_position.rs`（469 行，5 handler，16 处错误返回）同样全裸 `Json(error_value(...))` → HTTP 200。

### 处理

- 两文件各新增 `err_json(code, msg) -> Response` helper；
- user_permission：17 处改 `err_json`，`get`/`update` 均 400/404/500；
- user_position：16 处改 `err_json`，get/assign/batch 为 500，unassign 为 404+500，
  `get_position_users` 500；内部 `user_positions_response(rows)` 辅助函数返回类型改 `Response`
  并在末尾补 `.into_response()`；
- 7 个 handler 签名 `-> Response`，6 处成功 `Json(json!{...})` 补 `.into_response()`；
- 7 段 utoipa responses 补齐（user-permissions 400/404/500、unassign 404/500），
  spec 3 个 op（`user-permissions/{user_id}` get/put、`users/{user_id}/positions/{position_id}` delete）同步。

### 本批结论（第四十批）

`cargo check -p topems-unified-core` 0 error / 0 warning；全仓 fmt PASS；nextest 1173 passed /
1 failed / 172 skipped（唯一失败仍是 `master_closed_loop_e2e` 的 PG `28P01` 环境问题）；
empty-handlers / silent-fallback / route-annotation / status-vocab 全绿。池 v266 不变：585 候选 / 581 下线候选。

## 第四十一批：IAM 权限校验与权限管理端点真实 HTTP 状态（v267，PR #1205）

`svc/unified-core/src/modules/iam/permission_verify.rs`（608 行，4 handler，12 处错误返回）与
`permission.rs`（306 行，5 handler，9 处）继续是 `Json(error_value(...))` → HTTP 200。
其中 `permission.rs` 的 create/update/delete 三个写端点是「未实现」，此前返回 200+501 body。

### 处理

- 两文件各新增 `err_json(code, msg) -> Response` helper；
- `verify_permission` / `verify_multiple_permissions` 400/403/500；`check_resource_permission` 400；
  `get_my_permissions` 400/500；`list_permissions` / `list_grantable_permissions` 500；
- `create/update/delete_permission` 的未实现回执由「200+body 501」改为真实 501；
  两个 list handler 的成功分支补 `.into_response()`，共 7 个 handler 签名 `-> Response`；
- 7 段 utoipa responses 收敛：permission 三个写 op 只声明 501，校验类 op 补 400/403；
  spec 7 个 op（permissions post、permissions/{id} put/delete、verify、verify-multiple、
  check-resource、users/me/permissions）同步。

### 本批结论（第四十一批）

`cargo check -p topems-unified-core` 0 error / 0 warning；全仓 fmt PASS；nextest 1173 passed /
1 failed / 172 skipped（唯一失败仍是 `master_closed_loop_e2e` 的 PG `28P01` 环境问题）；
empty-handlers / silent-fallback / route-annotation / status-vocab 全绿。池 v267 不变：585 候选 / 581 下线候选。

## 第四十二批：IAM 用户资料与偏好端点真实 HTTP 状态（v268，PR #1207）

`svc/unified-core/src/modules/iam/user/profile.rs`（3 handler，10 处错误返回）全裸
`Json(error_value(...))`；`profile_ext.rs` 里 `update_current_user` 早已是
`(StatusCode, Json)` tuple，但 `get_my_permissions` 仍是裸 `Json`（4 处）。

### 处理

- profile.rs 新增 `err_json` helper；`get_preferences` 500、`update_preferences` 400/500、
  `get_current_user` 400/404/500；3 个签名 `-> Response`，3 处成功分支补 `.into_response()`；
- profile_ext.rs 只改 `get_my_permissions`（400/404/500，返回类型 `-> Response`，成功分支补
  `.into_response()`），复用已有 `StatusCode` import，另加 `Response`/`IntoResponse` 与 `err_json`；
- 4 段 utoipa responses 补齐；spec 4 个 op（`users/me/preferences` get/put、`users/me` get、
  `permissions/my-permissions` get）同步。
- `profile_ext.rs` 的 `PUT /iam/users/me` 实现已返回真实 409/400/500，但 spec 该 op 只声明 200/500，
  属既有契约失真，本批未动，记入后续待办。

### 本批结论（第四十二批）

`cargo check -p topems-unified-core` 0 error / 0 warning；全仓 fmt PASS；nextest 1173 passed /
1 failed / 172 skipped（唯一失败仍是 `master_closed_loop_e2e` 的 PG `28P01` 环境问题）；
empty-handlers / silent-fallback / route-annotation / status-vocab 全绿。池 v268 不变：585 候选 / 581 下线候选。

## 第四十三批：文件上传与文件管理端点真实 HTTP 状态（v269，PR #1208）

`file/upload.rs`（6 处裸 `error_value` + 2 处循环内 `Json(json!{code:500/400})` + 2 段汇总
body 的 `code:400`）与 `file/manage.rs`（12 个 handler、84 处 `Json(json!{code:...})` 错误分支 +
1 处裸 `error_value`）此前全部以 200 返回错误。

### 处理

- upload.rs 加 `err_json` helper；`upload_file`/`upload_multiple` 的 tenant 缺失 400、
  事务缺失 500、scope 失败 500 改 `err_json`；循环内「创建存储目录失败」「无效的用户ID」
  改 `(StatusCode, Json)`；两段「全部文件上传失败」的汇总 body 保留明细但状态改 400；
  签名 `-> Response`，成功分支补 `.into_response()`；utoipa 补 400。
- manage.rs 加 `err_body(status, body)` 与 `err_json(code, msg)`；84 处错误分支按自身 code
  改真实状态（400/403/404/500），17 处成功分支补 `.into_response()`，7 处已带
  `.into_response()` 的 `forbidden_response` 路径保持；12 个 handler 签名 `-> Response`；
  12 段 utoipa responses 按各 handler 实际 code 集合重建。
- `list_files`/`get_file`/`get_file_stats` 等原先已有 `forbidden_response`（真实 403），未回退。

### 本批结论（第四十三批）

`cargo check -p topems-unified-core` 0 error / 0 warning；全仓 fmt PASS；nextest 结果见下方
固定口径（1173 passed / 1 failed / 172 skipped，失败项为 PG `28P01` 环境问题）；
empty-handlers / silent-fallback / route-annotation / status-vocab 全绿。池 v269 不变：585 候选 / 581 下线候选。

## 第四十四批：IAM 资源级 ACL 端点真实 HTTP 状态（v270，PR #1209）

`iam/resource_permission.rs` 的 `json_error(code, msg)` 直接返回 `Json(error_value)`，7 个 handler
（角色授予/撤销、用户例外设置/移除、三个读列表）的错误分支全部以 200 返回。

### 处理

- `json_error` 返回类型由 `Json<serde_json::Value>` 改为 `Response`（内部按 code 生成状态码）；
- `parse_batch` / `parse_effect` / `parse_query_i64` / `parse_acl_list_query` 的 `Err` 类型
  同步改为 `Response`（校验函数被 handler 以 `Err(resp) => return resp` 转发，改成 Response 才能接住）；
- 7 个 handler 签名 `-> Response`，5 处成功分支补 `.into_response()`；
- 7 段 utoipa responses 按实际 code 集合重建（补 500；`list_resource_permissions` 经
  `run_acl_list` 的 500 也补上）；
- spec 7 个 op 的 responses 补 500。

### 本批结论（第四十四批）

`cargo check -p topems-unified-core` 0 error / 0 warning；全仓 fmt PASS（首轮改写引入了 utoipa
块前导空行导致的 trailing whitespace，已修）；nextest 固定口径；四个轻量门禁全绿。池 v270 不变：
585 候选 / 581 下线候选。

## 第四十五批：BI 可视化端点真实 HTTP 状态（v271，PR #1210）

`analytics/bi/visualization.rs` 里 10 个 `-> Json<serde_json::Value>` 的 handler 共 55 处
`Json(error_value(...))` 错误返回全为 200；同一文件的 `list_visualizations`/
`create_visualization`/`export_chart`/`execute_drilldown`/`get_fullscreen_chart` 已用
`ApiResponse::not_implemented`（真实 501），本批未动。

### 处理

- 文件内新增 `err_body`/`err_json`；55 处 `Json(error_value)` 改为 `err_json`，12 处成功分支补
  `.into_response()`；10 个 handler 签名 `-> Response`；
- 10 段 utoipa responses 按各 handler 实际 code 重建（500/404/400）；
- spec 11 个 op（`/api/bi/visualization/{line,bar,pie,gauge}`、`dashboards/{id}/links` get+put、
  `annotations/{id}` delete、`widgets/{id}/drilldown` get+put、`widgets/{id}/annotations` get+post）
  同步 responses。注意该文件 utoipa path 混用：部分带 `/api/bi` 前缀、部分不带，spec key 一律
  `/api/bi/...`。

### 本批结论（第四十五批）

`cargo check -p topems-analytics` 0 error / 0 warning；全仓 fmt PASS；analytics 单测与四个轻量
门禁结果见批末固定口径。池 v271 不变：585 候选 / 581 下线候选。

## 第四十六批：BI 对比分析与下钻路径端点真实 HTTP 状态（v272，PR #1212）

`analytics/bi/comparison_analysis.rs`（7 handler / 45 处）与 `bi/data_drilldown.rs`（8 handler /
44 处）的错误返回全为 `Json(error_value)`，HTTP 恒 200。

### 处理

- 两文件各新增 `err_body`/`err_json`，89 处错误返回改真实状态（400/404/500），16 处成功分支补
  `.into_response()`，15 个 handler 签名 `-> Response`；
- 15 段 utoipa responses 按实际 code 重建；
- spec 15 个 op 同步：`/api/bi/comparison-analysis`（集合 get/post、{id} get/put/delete、
  {id}/run、{id}/result）与 `/api/bi/drilldown`（path get/post、path/{id} get/put/delete、
  drill-down、roll-up、history）。注意 `data_drilldown.rs` 的 utoipa path 不带 `/api/bi` 前缀，
  spec key 需补前缀。

### 本批结论（第四十六批）

`cargo check -p topems-analytics` 0 error / 0 warning；全仓 fmt PASS；analytics 单测 208 passed；
四个轻量门禁全绿。池 v272 不变：585 候选 / 581 下线候选。

## 第四十七批：BI 数据集与多维分析端点真实 HTTP 状态（v273，PR #1214）

`analytics/bi/dataset.rs`（43 处）+ `bi/multidimensional_analysis.rs`（43 处）错误返回全为 200。

### 处理

- 两文件各新增 `err_body`/`err_json`，86 处错误返回改真实状态；24 处成功分支补
  `.into_response()`（dataset.rs 内 19 处含聚合明细 body）；13 个 handler 签名 `-> Response`；
- 13 段 utoipa responses 按实际 code 重建；
- spec 11 个 op 新增错误码（`/api/bi/datasets/{id}` get/delete/preview/publish/refresh、
  `/api/bi/datasets/query`、`/api/bi/multidim/{cube,dice,pivot,rank,slice}`）；另外 4 个 op
  原本已声明 400/500，无变化。

### 本批结论（第四十七批）

`cargo check -p topems-analytics` 0 error / 0 warning；全仓 fmt PASS；analytics 单测 208 passed；
四个轻量门禁全绿。池 v273 不变：585 候选 / 581 下线候选。

## 第四十八批：BI 自助报表与数据源端点真实 HTTP 状态（v274，PR #1215）

`analytics/bi/self_service_report.rs`（39 处）+ `bi/datasource.rs`（39 处）错误返回全为 200。

### 处理

- 两文件各新增 `err_body`/`err_json`，78 处错误返回改真实状态；23 处成功分支补
  `.into_response()`；13 个 handler 签名 `-> Response`；
- 11 段 utoipa responses 按实际 code 重建；
- spec 8 个 op 新增错误码（`/api/bi/data-sources` get、`{id}` get/refresh/test、
  `/api/bi/report` get、`{id}` get/delete/query）。`self_service_report.rs` 的 import 原本是
  `response::IntoResponse`，补齐 `Response` 后与原 `use axum::{...}` 块合并，避免重复导入。

### 本批结论（第四十八批）

`cargo check -p topems-analytics` 0 error / 0 warning（首轮改写因 import 重复报 E0252，
已修并复验）；全仓 fmt PASS；analytics 单测 208 passed；四个轻量门禁全绿。池 v274 不变。

## 第四十九批：BI 同步记录与行级权限端点真实 HTTP 状态（v275，PR #1216）

`analytics/bi/sync_records.rs`（37 处）+ `bi/row_level_permission.rs`（34 处）错误返回全为 200。

### 处理

- 两文件各新增 `err_body`/`err_json`，71 处错误返回改真实状态；13 处成功分支补
  `.into_response()`；19 个 handler 签名 `-> Response`；
- 19 段 utoipa responses 按实际 code 重建；
- `sync_records.rs` 里有 3 处 handler 间组合调用（create/update/retry 后回读记录）依赖
  原 `Json<Value>` 返回值，`get_sync_record` 改 `-> Response` 后这三处无法再解包；新增
  `async fn response_json(resp: Response) -> serde_json::Value`（用 `axum::body::to_bytes`
  读 body），三处改为读 body 后再包装，行为与原来一致；
- spec 7 个 op 新增错误码（`/api/bi/sync-records` get/post、`{id}` get/put/delete/retry、
  `/api/bi/permission/user/{user_id}` get）。

### 本批结论（第四十九批）

`cargo check -p topems-analytics` 0 error / 0 warning；全仓 fmt PASS；analytics 单测 208 passed；
四个轻量门禁全绿。池 v275 不变：585 候选 / 581 下线候选。

## 第五十批：BI 仪表盘 CRUD 与模板端点真实 HTTP 状态（v276，PR #1217）

`analytics/bi/dashboard/crud.rs`（29 处）+ `bi/dashboard/templates.rs`（29 处）错误返回全为 200。

### 处理

- 两文件各新增 `err_body`/`err_json`，58 处错误返回改真实状态；15 处成功分支补
  `.into_response()`；15 个 handler 签名 `-> Response`；
- 14 段 utoipa responses 按实际 code 重建；
- spec 9 个 op 新增错误码（`/api/bi/dashboard` get、`/import`、`/public`、`/template` get、
  `/template/{id}` get/delete、`/template/{template_id}/create`、`/user/{owner_id}`、
  `/{id}/clone`）。

### 本批结论（第五十批）

`cargo check -p topems-analytics` 0 error / 0 warning；全仓 fmt PASS；analytics 单测 208 passed；
四个轻量门禁全绿。池 v276 不变：585 候选 / 581 下线候选。

## 第五十一批：BI 图表组件与仪表盘分享端点真实 HTTP 状态（v277，PR #1218）

`analytics/bi/widget.rs`（26 处）+ `bi/dashboard/share.rs`（22 处）错误返回全为 200。

### 处理

- 两文件各新增 `err_body`/`err_json`，48 处错误返回改真实状态；13 处成功分支补
  `.into_response()`；12 个 handler 签名 `-> Response`；
- 11 段 utoipa responses 按实际 code 重建；
- spec 8 个 op 新增错误码（widget 4 个：`/widget/dashboard/{dashboard_id}`、
  `/widget/{id}`、`/widget/{id}/data`、`/widget/{id}/data/realtime`；dashboard share 4 个：
  `/dashboard/{id}/share`、`/dashboard/{id}/shares`、`/dashboard/share/{share_id}` get/delete）。

### 本批结论（第五十一批）

`cargo check -p topems-analytics` 0 error / 0 warning；全仓 fmt PASS；analytics 单测 208 passed；
四个轻量门禁全绿。池 v277 不变：585 候选 / 581 下线候选。

## 第五十二批：BI 报表与调度端点真实 HTTP 状态（v278，PR #1219）

`analytics/report/report.rs`（24 处）+ `report/schedule.rs`（26 处）错误返回全为 200。

### 处理

- 两文件各新增 `err_body`/`err_json`，50 处错误返回改真实状态；16 处成功分支补
  `.into_response()`；16 个 handler 签名 `-> Response`；
- 16 段 utoipa responses 按实际 code 重建；
- spec 16 个 op 新增错误码（reports 8 个全集 + schedules 8 个全集）；
- 同文件 3 处已用 `ApiResponse::not_implemented` 的 501 handler（导出任务）未动。

### 本批结论（第五十二批）

`cargo check -p topems-analytics` 0 error / 0 warning；全仓 fmt PASS；analytics 单测 208 passed；
四个轻量门禁全绿。池 v278 不变：585 候选 / 581 下线候选。

## 第五十三批：BI 订阅/实时刷新/报表模板/仪表盘导出端点真实 HTTP 状态（v279，PR #1220，analytics 域清零）

`report/subscription.rs`（21 处）+ `bi/dashboard/realtime.rs`（14 处）+
`report/template.rs`（13 处）+ `bi/dashboard/export.rs`（4 处），错误返回全为 200。

### 处理

- 四文件各新增 `err_body`/`err_json`，52 处错误返回改真实状态；16 处成功分支补
  `.into_response()`；
- 16 段 utoipa responses 按实际 code 重建；
- spec 16 个 op 新增错误码（subscriptions 7、realtime 3、templates 5、dashboard export 1）；
  导出 PDF/Excel 两个 handler 原本就用 `Result<impl IntoResponse, StatusCode>`，已返回真实状态，
  且无 utoipa 注释，不在 spec 中。

### 本批结论（第五十三批）

至此 `svc/analytics` 域内 `Json(error_value(..))` 与 `Json(json!{"code":4xx})` 形态的失真返回
**全量为 0**（脚本扫描 `svc/analytics/src/**/*.rs` 实测 total 0）。

`cargo check -p topems-analytics` 0 error / 0 warning；全仓 fmt PASS；analytics 单测 208 passed；
四个轻量门禁全绿。池 v279 不变：585 候选 / 581 下线候选。

## 第五十四批：邮件端点真实 HTTP 状态（v280，PR #1221）

`svc/communication/src/mail.rs`（42 处 `Json(json!{"code":4xx/5xx})`）错误返回全为 200。

### 处理

- 新增 `err_body`/`err_json`，42 处错误返回改真实状态；9 处成功分支补 `.into_response()`；
- 8 段 utoipa responses 按实际 code 重建；
- spec 6 个 op 新增错误码（`/api/communication/mail/emails` get/post、`/emails/resend`、
  `/emails/{id}` get/delete、`/emails/{id}/read`）。

### 本批结论（第五十四批）

`cargo check -p topems-communication` 0 error / 0 warning；全仓 fmt PASS；
communication 单测 396 passed / 2 skipped；四个轻量门禁全绿。池 v280 不变：585 候选 / 581 下线候选。

## 第五十五批：通知中心端点真实 HTTP 状态（v281，PR #1222，communication 域清零）

`svc/communication/src/notification.rs` 186 处 `Json(json!{"code":4xx/5xx})` 错误返回恒为 200，
覆盖 75 个 handler。

### 处理

- 新增 `err_body`/`err_json`，186 处错误返回改真实状态；153 处成功分支补 `.into_response()`；
  75 个 handler 签名 `-> Response`；
- `resolve_user_id` 由返回 `Result<Uuid, serde_json::Value>` 改 `Result<Uuid, Response>`，
  27 处 `Err(v) => return Json(v)` 改为直接返回真实状态响应（原来即使 body code=400 也是 200）；
- `list_channels` 的 `COUNT(*)` 原 `.unwrap_or(0)` 静默吞 DB 错误后仍返回 success，
  改为 `match` + 错误分支 500（`check-silent-fallback` 报 new，已真修而非登记基线）；
- 单元测试 6 处 `res.0` 解包改走已有 `response_json(res).await`；
- 75 段 utoipa responses 按实际 code 重建；spec 37 个 op 新增错误码（45 处 responses 变更）。

### 本批结论（第五十五批）

至此 `svc/communication` 域（mail + notification）失真返回全量为 0。

`cargo check -p topems-communication` 0 error / 0 warning；全仓 fmt PASS；
communication 单测 396 passed / 2 skipped；四个轻量门禁全绿。池 v281 不变：585 候选 / 581 下线候选。

## 第五十六批：文件下载/预览/缩略图端点真实 HTTP 状态（v282，PR #1223，全仓清零）

`svc/unified-core/src/modules/file/download.rs` 三个 handler 的「文件不存在」分支写成
`Err((StatusCode::OK, Json({"code": 404})))`，body 说 404、HTTP 实际 200。

### 处理

- `download_file`、`preview_file`、`get_thumbnail` 三处 `StatusCode::OK` 改 `NOT_FOUND`；
- 三处 handler 与 `thumbnail_compat` 的 utoipa responses 补 404；
- spec 4 个 op 补 404（`/api/core/file/download/{id}`、`/preview/{id}`、
  `/thumbnail/{id}`、`/thumbnail/{id}/{size}`）；
- `thumbnail_compat` 直接转发 `get_thumbnail`，错误随之变为真实 404，已在 responses 同步。

### 本批结论（第五十六批）

至此全仓 `svc/**` 与 `lib/**` 中「HTTP 200 + body code=4xx/5xx」的错误返回实测为 0
（`fix_http.py --dry` 全量扫描 fixable_total 0；另扫 `(StatusCode::OK, json!{code:4xx})`
与 `.status(StatusCode::OK)` 邻近 4xx/5xx 的形态，仅剩 3 处为文件流成功响应，非失真）。

`cargo check -p topems-unified-core` 0 error / 0 warning；全仓 fmt PASS；
unified-core 单测 1173 passed / 1 failed（`master_closed_loop_e2e` PG 28P01 本机凭据已知问题，与改动无关）；
四个轻量门禁全绿。池 v282 不变：585 候选 / 581 下线候选。

## 第五十七批：前端 5xx 错误可读化（v283，PR #1224）

后端错误分支改真实状态后，400/403/404/409/422 已在 `client.ts` 做到「取后端 message + 中文兜底」，
但 5xx 仍把 axios 原文或后端 DB 细节抛给页面。

### 处理

- `apps/web/src/api/client.ts` 响应拦截器新增 5xx 分支：
  - 500/502/504 等（503 由 `handleServiceUnavailable` 单独提示）统一给
    `shared.error_handler.k8`「服务暂时不可用，请稍后重试」，原始 message 存入 `originalMessage` 与日志，
    避免把「查询失败: <PG 错误>」这类实现细节渲染给用户；
  - 501 例外：后端 501 的 message 是「未接入/未实现」这类可读文案，直接透出。
- 未新增 i18n key，复用 `shared.error_handler.k8`（已有 zh 文案，en 缺省走 fallback）。

### 本批结论（第五十七批）

`pnpm --filter topems-portal typecheck` 通过；`eslint src/api/client.ts` 无告警；
`check-i18n.cjs`（7-in-1）PASS；`check-design-tokens` 偏差 0；
四个后端轻量门禁全绿。池 v283 不变：585 候选 / 581 下线候选。

## 第五十八批：DB 静默归默认值治理第一刀（v284，PR #1226）

状态码失真清零后，剩下同类「失败伪装成功」是 DB 查询错误被 `.unwrap_or(0)` / `.unwrap_or_default()`
静默吞掉，接口返回 200 与默认值（如「0 条」「0 个实例」），前端误判为「真的没数据」。

### 处理

- 新增只读巡检 `scripts/ci/report-silent-db-default.py`（不进阻断门禁）：判定「DB 调用 + `.await`
  紧跟 `unwrap_or*`」且 unwrap 表达式内无 `tracing::` 的位置，`--write` 输出
  `docs/quality/silent-db-default-inventory.md`（当前 133 处 / 77 文件）；
- `svc/mobile/src/modules/stats.rs`：16 条统计语句（`COUNT(*)` 取 `Option<i64>` 后再
  `.unwrap_or(0)`）改为 `match` + DB 错误返回 500，覆盖 8 个统计 handler；
- `svc/unified-core/src/modules/flow/monitor.rs`：6 处（`total_instances`、节点统计、瓶颈节点、
  效率 `total`、30 天趋势、用户统计）改为 `match` + `ApiResponse::from(TopemsError::Internal(..))`；
- 同文件里带 `tracing::warn!` 的降级项（如 `running_instances`、`by_status`）保持原样：那是有意降级，
  至少留下了日志，属第二批（补「指标不可用」标记）处理范围。

### 本批结论（第五十八批）

`cargo check -p topems-mobile` / `-p topems-unified-core` 0 error / 0 warning；全仓 fmt PASS；
mobile 单测 532 passed；unified-core 1173 passed / 1 failed（PG 28P01 已知）；四个轻量门禁全绿；
池 v284 不变：585 候选 / 581 下线候选。

## 第五十九批：Core 租户域 `CoreResponse` 恒 200 失真治理（v285，PR #1229）

前五十六批清掉的失真都是「裸 `Json(error_value(..))` / `Json(json!{code>=400})`」形态，判决口径是
handler 返回 `Response` 或 `Json<Value>`。本批碰到第三类同样「失败伪装成功」的形态：

租户域 82 个 handler 返回 `Json<CoreResponse<T>>`，错误分支写 `Json(CoreResponse::error("..."))`。
`CoreResponse` 只带 `success / data / message / timestamp`，**没有 code 字段、没有 `IntoResponse`**，
外面再套一层 `Json`，状态码恒 200——前端只能靠 body 里 `success=false` 猜，`fetch` 层面无法区分成功与失败。

### 处理

- `svc/unified-core/src/modules/tenant/handlers.rs`：新增 `core_err(status, message)` 辅助函数，
  返回 `(StatusCode, Json(CoreResponse::error(..))).into_response()`；82 个 handler 返回类型
  `Json<CoreResponse<T>>` → `Response`，90 处成功分支改 `(StatusCode::OK, Json(CoreResponse::success(..))).into_response()`；
- 172 处 `CoreResponse::error(..)` 按真实语义落状态：`数据库事务上下文缺失` / `读取/写入/…失败` → 500（129 处），
  `Tenant not found` / `Member not found` / `Webhook 不存在` / `发票不存在` → 404（33 处），
  `Invalid user ID` 等参数校验 → 400（8 处），`用户不属于该租户或租户已禁用` → 403（2 处）；
- 13 处 DB 静默回退（`tenant` / `modules` / `tenants` / `days` / `eps` / `tenant_member` 的
  `.unwrap_or(None)` / `.unwrap_or_default()`）改 `match` + `tracing::error!` + 500，
  覆盖 `get_tenant`、`get_tenant_by_code`、`activate_tenant`、`suspend_tenant`、`get_tenant_quota`、
  `list_tenant_modules`、`update_member_role`、`get_billing_info`、`get_my_tenants`、`switch_tenant`、
  `get_tenant_by_slug`、`get_tenant_activity`、`get_tenant_top_endpoints`；
- 私有 helper `tenant_billing_default` 由 `-> serde_json::Value` 改
  `-> Result<serde_json::Value, Response>`，事务上下文缺失 / 作用域创建失败 / 查询失败三处不再返回
  `{"plan":"free"}` 默认值，两处调用方（`get_tenant_subscription`、`cancel_tenant_subscription`）相应透传错误；
- 21 个含 400/403/404 分支的 handler 补 utoipa `responses`，`docs/api/openapi.json` 补 28 个响应项
  （逐 leaf diff 确认只落 `/api/core/tenant/**`，paths/ops 仍 4255/5781）。

### 本批结论（第五十九批）

`cargo check -p topems-unified-core` 0 error / 0 warning；全仓 fmt PASS；`check-empty-handlers` / `check-silent-fallback`
（`db_hits=0 new=0 stale=0`）/ `check-route-annotation-paths` / `audit-status-vocabulary` 全 PASS；
unified-core 单测 1173 passed / 1 failed（`master_closed_loop_e2e` PG 28P01 已知，与本批无关）；
池 v285：585 候选 / 580 下线候选（少 1 条因 spec 新增错误响应后判定变化），P0 0 / P1 2 不变。

## 第六十批：插件注册中心 `CoreResponse` 恒 200 失真治理（v286，PR #1230）

第五十九批把 Core 租户域的 `Json<CoreResponse<T>>` 形态改回真实状态后，同类形态在插件注册中心
和 Core 迁移域还留着：`Json(CoreResponse::error(..))` 外层 `Json` 恒 200，`CoreResponse` 无 code 字段。

### 处理

- 49 个 handler（`tenant_plugins.rs` 18、`simple_api.rs` 7、`runtime.rs` 6、`versioning.rs` 4、
  `marketplace.rs` 7、`upgrade_workflow.rs` 4、`unified-core/migration/handlers.rs` 3）返回类型
  `Json<CoreResponse<T>>` → `Response`，落在各 crate 的 `core_err(status, message)`；
- 134 处 `CoreResponse::error(..)`（含 `CoreResponse::<T>::error(..)` 显式泛型写法）按语义落状态：
  500×105（事务/作用域/读写失败）、404×19（not found / 不存在）、400×10（参数校验 / 缺少字段）；
- 45 处成功分支显式 `(StatusCode::OK, Json(CoreResponse::success(..))).into_response()`；
- 4 处 `let x = sqlx::query_as(..)` 补显式行类型（`TenantPlugin` / `PluginVersion` / `PluginReview`），
  原来靠 handler 返回类型反推泛型，改成 `Response` 后推断断裂，直接标注比补别处约束更稳；
- 10 个含 400/404 分支的 handler 补 utoipa `responses`；`docs/api/openapi.json` 补 33 个响应项
  （逐 leaf diff 确认只落 `/api/plugin/**` 与 `/api/plugins/**`，paths/ops 仍 4255/5781）；
- `docs/quality/silent-db-default-inventory.md` 重生：存量由 133 处 / 77 文件降至 119 处 / 76 文件
  （本批 pipeline 内 6 处 `.unwrap_or*` 经核实均为图遍历 / `env::var` / `serde_json::to_value`，非 DB 静默）。

### 本批结论（第六十批）

`cargo check -p topems-plugin-registry -p topems-unified-core` 0 error / 0 warning；全仓 fmt PASS；
`check-empty-handlers` / `check-silent-fallback`（`db_hits=0 new=0 stale=0`）/ `check-route-annotation-paths` /
`audit-status-vocabulary` 全 PASS；plugin-registry 单测 452 passed；池 v286：585 候选 / 580 下线候选，
P0 0 / P1 2。

## 第六十一批：AI 域 `Json(ApiResponse<..>)` 恒 200 失真治理（v287，PR #1232）

`ApiResponse` 自身有 `IntoResponse`，状态码取 `code` 字段；但 AI 域 18 个 handler 文件都把它再套一层
`Json(..)` 返回，外层 `Json` 恒 200，等于把已经算好的 400/404/500 全部压平。另有
`topems_shared_core::response::api_success(..)`（同样返回 `ApiResponse`）被同法包裹。

### 处理

- 18 个文件 141 个 handler 返回类型 `Json<ApiResponse<T>>` → `ApiResponse<T>`：
  `document.rs` 16、`ai_knowledge/handlers.rs` 15、`dsh_ai_enhanced_handlers.rs` 15、`vector.rs` 12、
  `ai_handlers.rs` 11、`recommendation.rs` / `qa.rs` / `ai_form/handlers.rs` 各 9、`prompt_handlers.rs` 8、
  `model_admin_handlers.rs` / `connector_handlers.rs` 各 7、`chat_conversations.rs` 6、
  `code_assistant.rs` / `dsh_agent_handlers.rs` 各 5、`ai_plugin.rs` / `agent.rs` / `health.rs` 各 2、`embedding.rs` 1；
- 419 处 `Json(ApiResponse::..)` / `Json(api_success(..))` 去壳，直接返回 `ApiResponse`，
  状态由 `code`（`error(400/409/..)`、`not_found`、`bad_request`、`unauthorized`、`from(TopemsError::internal)`）决定；
- `dsh_ai_enhanced_handlers.rs` 用的是文件内自定义 `ApiResponse<T: Serialize>`（带 `code` 但无 `IntoResponse`），
  补 `impl IntoResponse`（按 `code` 出真实状态），否则去壳后无法作为 handler 返回值；
- 11 处单测断言 `resp.0.data` / `resp.0.success` 改 `resp.data` / `resp.success`（返回类型不再是 `Json`);
- `docs/api/openapi.json` 补 37 个响应项（400/401/404/409/500），逐 leaf diff 确认只落 `/api/ai/**`，
  paths/ops 仍 4255/5781。

### 本批结论（第六十一批）

`cargo check -p topems-ai` 与 `--tests` 0 error / 0 warning；全仓 fmt PASS；`check-empty-handlers` /
`check-silent-fallback`（`db_hits=0 new=0 stale=0`）/ `check-route-annotation-paths` / `audit-status-vocabulary`
全 PASS；ai 单测 2053 passed / 19 skipped；池 v287：585 候选 / 580 下线候选，P0 0 / P1 2。

## 第六十二批：非 AI 域 `Json(ApiResponse<..>)` 收尾（v288，PR #1235）

AI 域清完后，`Json<ApiResponse<T>>` 在 finance、unified-core `routes/`、若干服务 `main.rs` 的健康/配置
端点上还剩 34 个 handler。这些端点的错误分支本来就构造了 `code`，只是被外层 `Json` 压平。

### 处理

- 34 个 handler 改返回 `ApiResponse<T>`（或各自 crate 的 `ApiResponse`）：`finance/accounting_subjects.rs` 5、
  `finance/currencies.rs` 4、`unified-core/routes/{rate_limit_config,feature_flag,mdm_dlq,subscription}.rs` 4/4/3/1、
  `unified-core/src/handlers.rs` 1、`rd/src/main.rs` 3、`gis/src/main.rs` 2、
  `mobile/src/main.rs` / `qms/src/main.rs` / `ehs/src/main.rs` / `srm/srm_plugin.rs` /
  `mobile/mobile_plugin.rs` 各 1；
- 62 处 `Json(ApiResponse::..)` 去壳；finance 两个文件用的是本地 `ApiResponse<T: Serialize>`（有 `code`、
  无 `IntoResponse`），补 `impl IntoResponse`（按 `code` 出状态，`error(..)` 默认 400）；
- `lib/shared-bootstrap` 两个健康检查 helper（`build_simple_status_response`、`build_detailed_service_health`）
  返回类型由 `Json<ApiResponse<..>>` 改 `ApiResponse<..>`——唯一调用方 `rd/src/main.rs` 的 handler 已改返回
  `ApiResponse`，沿用 `Json` 会类型不匹配；两者均为成功 200，行为不变；
- 5 处 `Json` 变为未使用，清掉 import（`rd`/`gis`/`mobile`/`qms`/`ehs`、`unified-core/routes/{mdm_dlq,subscription}`）。

### 本批结论（第六十二批）

`cargo check` 覆盖 `topems-finance` / `topems-shared-bootstrap` / `topems-unified-core` / `topems-rd` /
`topems-gis` / `topems-mobile` / `topems-qms` / `topems-ehs` / `topems-srm`：0 error / 0 warning；
全仓 fmt PASS；`check-empty-handlers` / `check-silent-fallback`（`db_hits=0 new=0 stale=0`）/
`check-route-annotation-paths` / `audit-status-vocabulary` 全 PASS；spec 补 2 个响应项
（`/api/finance/accounting-subjects/{id}` 的 PUT/DELETE 404）；
finance 单测 2733 条：DB 用例全数因 PG `28P01`（本机测试库口令未配）失败，另有
`financial_reports_fake_data_ratchet::exports_never_return_fabricated_urls` 基线失败
（`financial_reports.rs` 只剩「批量导出尚未实现…」一条标记，「单报表导出…」在 #1138/#1141 改造后缺失，
与本批无关）；池 v288 585/580，P0 0 / P1 2。

## 第六十三批：DB 静默第二刀 + 通告中心「恒 200」helper（v289，PR #1241）

`docs/quality/silent-db-default-inventory.md` 现存 119 处 / 76 文件。本批挑 Top 三个文件，把**统计主值**
的静默默认值改为真实 500；同时发现通告中心（`notification_group.rs`）所有错误都走本地 `fail()`，
返回 `Json<Value>` + `success:false`，HTTP 恒 200——不修 helper 的话，DB 失败改 `fail(500, ..)` 仍是 200。

### 处理

- `svc/tms/src/modules/analytics.rs` 7 处（运输趋势、车辆排行、承运商表现、路线效率、司机表现、
  增强趋势、运费成本趋势）：`.fetch_all(..).await.unwrap_or_default()` 改 `match`，`Err` 记 `tracing::error!`
  并 `ApiResponse::from(TopemsError::Internal(..))`（500）。这些端点的唯一产出就是统计结果，降级成空数组
  等于把「查不到」伪装成「没有数据」。
- `svc/communication/src/notification_group.rs`：
  - `fail(code, msg)` 返回类型 `Json<Value>` → `Response`，按 `code` 出真实状态（越界兜 500）；`ok()` 同步改
    `Response`；`tenant_uuid` / `user_uuid` / `parse_id` 的 `Err` 类型随之改 `Response`；
  - 19 个 handler 返回类型 `Json<Value>` → `Response`，响应体 `{success,message,data,code}` 保持原样；
  - 4 处 DB 静默改 500：分组列表 total、分组存在性检查、话题列表 total、话题存在性检查
    （存在性查询失败原先会落到 `fail(404, "分组不存在")`，把 DB 故障说成「不存在」）；
  - 19 个 op 的 `utoipa` responses 补 400/404/500（原先只有 200）。
- `svc/crm/src/modules/opportunity.rs` 8 处：
  - 列表 total（`count_result.unwrap_or(0)`）→ 500；
  - `get_opportunity_stats` 的 7 个统计值：`total_count` / `won_count` / `lost_count` 原为
    `unwrap_or_else(..tracing::warn!..)` 降级 0，`total_value` / `weighted_value` / `won_value` /
    `lost_value` 为 `unwrap_or(Some(0.0))` 无日志；统一改 `match` + 500。该端点整体是一张统计卡，
    任一数字查询失败都给不出可信结果，不能只让 4 个值报错、3 个值悄悄归零。
- `docs/api/openapi.json`：19 个 comm op 补 36 个响应项；规模不变 `4255/5781`。
- `docs/quality/silent-db-default-inventory.md`：`--write` 重生，119 处 / 76 文件 → **104 处 / 73 文件**
  （清单口径排除带 `tracing::` 的 3 处 crm count，故本批实际处置 18 处）。

### 本批结论（第六十三批）

`cargo check`：`topems-tms` / `topems-communication` / `topems-crm` 均 0 error / 0 warning；全仓 fmt PASS；
`check-empty-handlers` PASS、`check-silent-fallback`（`db_hits=0 new=0 stale=0`）、
`check-route-annotation-paths` `[OK]`、状态词表 532/703 未超；spec 递归 diff 只落 19 个 comm op；
池 v289 585/580，P0 0 / P1 2。

## 第六十四批：DB 静默第三刀（finance/mobile/wms 15 处，v290，PR #1245）

接上一批，继续按 Top 文件处置。本批 15 处全部是「分页 total」「存在性布尔」「统计主值」三类，
失败时都会让页面显示一个错误但看起来正常的数字。

### 处理

- `svc/finance/src/modules/operational.rs` 4 处：`list_expenses` / `list_budgets` /
  `list_receivables` / `list_payables` 的 COUNT 查询改 `match`，失败 `ApiResponse::server_error(..)`。
  原先失败返回 total=0，前端会以为「一条都没有」。
- `svc/mobile/src/modules/approval.rs` 4 处：`list_approval_tasks` / `get_approval_history` /
  `list_my_approvals` / `list_my_requests` 的 total 同改 `server_error(..)`（该文件本地 helper）。
- `svc/wms/src/modules/analytics.rs` 4 处：`inventory_turnover` 的平均库存、`get_dashboard_summary`
  的库存总量与库存预警、`get_inventory_types` 的库存类型统计，失败改 `ApiResponse::server_error(..)`。
- `svc/finance/src/modules/reconcile_orders.rs` 3 处：确认 / 争议 / 更新明细时「记录了但状态不允许」
  判定的 `EXISTS` 查询。原先 DB 失败会落成 `exists=false`，直接把故障说成「对账订单不存在」（404）。
  改 `return Err(internal_error(..))`。
  这三个函数的 `not_found` / `conflict` 仍保持「HTTP 200 + body.code」的 finance 信封契约
  （源码注释记录：真实 404 曾被 BFF 契约冒烟判定为 route_missing），本批不动该契约，
  仅让 DB 失败走 500。
- `docs/api/openapi.json`：补 6 个 500 响应项（`/api/finance/payables`、`/api/finance/receivables`、
  `/api/mobile/approvals/my-approvals`、`/api/mobile/approvals/my-requests`、
  `/api/wms/analytics/dashboard-summary`、`/api/wms/analytics/inventory-types` 的 GET）；
  其余 8 个 op 的 500 已在此前声明。规模仍 `4255/5781`。
- `docs/quality/silent-db-default-inventory.md`：104 处 / 73 文件 → **89 处 / 69 文件**。

### 本批结论（第六十四批）

`cargo check`：`topems-finance` / `topems-mobile` / `topems-wms` 0 error / 0 warning；全仓 fmt PASS；
`check-empty-handlers` / `check-silent-fallback` / `check-route-annotation-paths` / 状态词表全 PASS；
spec 递归 diff 只落上述 6 个 op；池 v290 585/580，P0 0 / P1 2。

## 第六十五批：DB 静默第四刀 + 通告摘要「恒 200」helper（v291，PR #1257）

本批 14 处，分两类处置：

### 处理

- **HTTP 端点：失败即 500**
  - `svc/analytics/src/modules/bi/dataset.rs` `list_datasets` 的 COUNT 改 500（原先 total=0）；
  - `svc/ehs/src/modules/hazardous_material.rs` 2 处：创建库存记录时查关联危险品
    （失败原判 `bad_request("关联的危险品不存在")`）、删除分类时查分类名（失败原判 404）；
  - `svc/ehs/src/modules/occupational_health.rs` 2 处：新增/修改体检记录时校验所属体检计划
    （失败原判 `bad_request("所属体检计划不存在")`）。这三类原先都把 DB 故障说成「不存在」。
- **后台任务/安全阀：保留降级但补日志**（符合清单口径「降级必须留 tracing」）
  - `svc/pdm/src/event_handlers/mod.rs` 3 处事件处理器里的物料/配置计数，只用于日志输出，
    `.unwrap_or(0)` → `unwrap_or_else(|e| tracing::warn!(..); 0)`；
  - `lib/shared-event/src/event/commit_retry.rs` 3 处 Redis 重试队列操作
    （`ZRANGEBYSCORE` 取待重试、两处 `ZREM`）改带 `tracing::warn!` 的降级：
    读队列失败按「本轮无待重试」、删除失败按忽略，均留日志供 backfill 排查；
  - `svc/analytics/src/modules/bi/dataset.rs` 的已注册表查询（BI SQL 白名单安全阀）失败时
    按「无已注册表」处理（fail-closed，更严格方向），同样补 `tracing::warn!`。
- **`svc/communication/src/notification_digest.rs`（18 handler / 16 op）**：
  与上一批 `notification_group.rs` 同源的 `fail() -> Json<Value>` 恒 200 形态，一并改造——
  `fail()`/`ok()` 返回 `Response` 按 `code` 出状态，`tenant_uuid`/`user_uuid` 的 `Err` 改 `Response`，
  18 个 handler 返回类型改 `Response`；2 处列表 total 失败改 `fail(500, ..)`；15 个 op 补 4xx/5xx。
- `docs/api/openapi.json`：digest 15 个 op 补 29 项、BI/EHS 5 个 op 补 500，共 34 项；规模仍 `4255/5781`。
- `docs/quality/silent-db-default-inventory.md`：89 处 / 69 文件 → **75 处 / 63 文件**。

### 本批结论（第六十五批）

`cargo check`：`topems-analytics` / `topems-ehs` / `topems-pdm` / `topems-shared-event` /
`topems-communication` 0 error / 0 warning；全仓 fmt PASS；四个门禁全 PASS；池 v291 585/580，P0 0 / P1 2。

## 第六十六批：DB 静默第五刀——erp/finance/hrm 12 处失败改真实 500（v292，PR #1272）

### 处理

本批 12 处，全部是「主数据列表 / 统计聚合 / 唯一性校验」，失败一律 `tracing::error!` + 真实 500：

- `svc/erp/src/modules/customer.rs` 2 处：`get_customer_stats` 的分类分布、`list_recent_customers`
  的最近客户列表（原先 200 + 空列表 / 空饼图）。
- `svc/erp/src/modules/sales_order.rs` 2 处：`get_sales_order_stats` 的按状态、按客户两个分组。
- `svc/finance/src/modules/voucher_template.rs` 2 处：模板使用统计 `rule_count`（原先会显示
  「使用 0 次」这一错误信息）、自动生成规则列表。
- `svc/finance/src/modules/voucher_template_entries.rs` 2 处：分录列表；单条分录查询
  （原先失败落 `not_found("模板分录不存在")`，把 DB 故障说成业务不存在）。
- `svc/hrm/src/modules/payroll.rs` 2 处：工资批次明细、工资明细。
- `svc/hrm/src/services/employee_service.rs` 2 处：员工列表分页 `total`（原先显示「共 0 人」）；
  员工编号唯一性校验 `exists`——失败返回 `false` 等于「编号未被占用」，会放行重复工号创建，
  这是本批语义风险最高的一处。
- `docs/api/openapi.json`：补 5 个 500（`/api/erp/customers/recent`、`/api/erp/customers/stats`、
  `/api/erp/sales-orders/stats`、`/api/hrm/employees` 的 GET 与 POST）；规模仍 `4257/5784`（main 侧 #1265 新增 3 个 op 后基线）。
- `docs/quality/silent-db-default-inventory.md`：75 处 / 63 文件 → **63 处 / 57 文件**。

同函数内相邻的 `total` 等统计此前已是 `tracing::warn!` 降级（不在清单口径内），本批未改动；
因分组查询先失败即 return，端点不会返回「一半真一半零」的混合结果。

### 本批结论（第六十六批）

`cargo check`：`topems-erp` / `topems-finance` / `topems-hrm` 0 error / 0 warning；全仓 fmt PASS；
`check-empty-handlers` / `check-silent-fallback` / `check-route-annotation-paths` / 状态词表全 PASS；
spec 递归 diff 只落上述 5 个 op；池 v292 585/580，P0 0 / P1 2；
`nextest`：erp 1901 passed、hrm 678 passed，finance 失败 305 项均为 `28P01` 与既有基线
`financial_reports_fake_data_ratchet`。

## 第六十七批：分页 total 静默——7 个模块 10 处失败改真实 500（v293，PR #1278）

### 处理

10 处形态完全一致：列表先查 items、再单独查 `COUNT(*)` 作分页 total，后者 `.unwrap_or(0)`。
失败时接口 200 + 「共 0 条」，用户以为是没数据。统一改 `tracing::error!` + 真实 500：

- `svc/communication/src/notification_provider.rs` `list_providers`、`notification_webhook.rs` `list_webhooks`
  （两者已用 `fail()` helper，改 `fail(500, ..)`）；
- `svc/crm/src/modules/customer.rs` `list_customers`；
- `svc/hrm/src/modules/directory.rs` `list_directory`（企业通讯录）；
- `svc/scm/src/modules/mrp_plan.rs` `list_plans`；
- `svc/srm/src/modules/bidding.rs` `list_biddings`、`inquiry.rs` `list_inquiries`；
- `svc/wms/src/modules/batch.rs`、`serial_number.rs`、`transfer_order.rs` 三个列表。

同函数连带：`crm/customer.rs` 的列表主体查询原先 `Err(e) => vec![]`（失败返回空列表，
而 total 仍可能是真值，前端会看到「共 N 条但一条都没有」），一并改 500。

- `docs/api/openapi.json`：补 9 个 op 的 500（biddings 此前已声明）；规模仍 `4257/5784`。
- `docs/quality/silent-db-default-inventory.md`：63 处 / 57 文件 → **53 处 / 47 文件**。

### 本批结论（第六十七批）

六个 crate `cargo check` 全 0 error / 0 warning；全仓 fmt PASS；五个门禁全 PASS；
池 v293 585/580，P0 0 / P1 2；`nextest` 396 / 1070 / 678 / 1087 / 1105 / 1220 项全部通过。

## 第六十八批：存在性校验与写入金额静默——6 个模块 9 处改真实 500（v294，PR #1285）

### 处理

**存在性 / 归属校验失败被当成「不存在」（6 处）**

- `svc/integration/src/external_erp.rs` 取消同步：查同步日志失败原落 `not_found("同步日志不存在")`；
- `svc/master-data/src/modules/lineage_v52.rs` 按 id 刷新血缘：`SELECT EXISTS` 失败原落 `false`
  → `not_found("未找到血缘节点")`；
- `svc/lims/src/modules/integration.rs` 创建集成任务：解析 `sample_id` 失败原落
  `not_found("关联样本不存在")`（`/api/internal/lims/**` 内部端点，不在公开 spec）；
- `svc/wms/src/modules/policy_settings.rs` 上架策略：`warehouse_available` 失败原落 `false`；
- `svc/qms/src/modules/inspection_standard.rs` 添加检验项：方案归属 `COUNT(*)` 失败原落 `0` → 404；
- `svc/scm/src/modules/purchase_order.rs` 新增订单行：`MAX(line_no)+1` 失败原落 `1`，会撞号。

**写入过程中的金额 / 编号计算静默回退（3 处）**

- `svc/scm/src/modules/po_price_board.rs`：`MAX(change_no)+1` 失败原落 `1` → 变更单号重号，改 `fail_item`；
- `svc/scm/src/modules/purchase_requisition.rs` 申请转订单：`UPDATE ... RETURNING total_amount`
  失败原落旧值，接口仍报成功，改 `OrderInsertError::Failed`；
- `svc/scm/src/modules/purchase_order_integrity.rs` 重算订单总额：同样改 500。

- `docs/api/openapi.json`：补 3 个 op 的 500（`lineage/refresh/{id}`、`wms/settings/slotting`、
  `scm/purchase-orders/{id}/items`）；规模仍 `4257/5784`。
- `docs/quality/silent-db-default-inventory.md`：53 处 / 47 文件 → **44 处 / 39 文件**。

### 本批结论（第六十八批）

六 crate `cargo check` 全 0 error / 0 warning；全仓 fmt PASS；四个门禁全 PASS；池 v294 585/580。
lims / qms / scm / wms 单测全通过；integration 4 项与 master-data 17 项失败已在 main 复核为既有失败
（`mdm_crud_integration` 期望 200 实得 500、内部端点 404），与本批无关。

## 第六十九批：平台级 flow/审计/IAM 计数与集合——8 处改真实 500（v295，PR #1289）

### 处理

- `svc/unified-core/src/modules/flow/form.rs` 表单定义列表 total → `fail(500, ..)`；
- `svc/unified-core/src/modules/flow/form_instance.rs` 表单实例列表 total → `fail(500, ..)`；
- `svc/unified-core/src/modules/flow/instance_extra.rs` 实例历史任务查询 → `fail(500, ..)`
  （原先失败返回空数组，时间线只剩「实例创建」一条事件）；
- `svc/unified-core/src/modules/flow/statistics.rs` 流程总数 → `ApiResponse::server_error`；
- `svc/unified-core/src/modules/system_audit/mod.rs` 两处：审计日志分页 total、审计统计 total；
- `svc/unified-core/src/modules/iam/role.rs` 角色权限集合 → `json_error(500, ..)`；
- `svc/unified-core/src/modules/iam/user/crud.rs` 用户真实角色集合 → 500（相邻权限码集合为 warn 降级，
  不一致会显示「有权限但没角色」）。

- `docs/api/openapi.json`：补 3 个 op 的 500（`flow/form-definitions`、`flow/form-instances`、
  `flow/instances/{id}/history`）；规模仍 `4257/5784`。
- `docs/quality/silent-db-default-inventory.md`：44 处 / 39 文件 → **36 处 / 32 文件**。

### 本批结论（第六十九批）

`topems-unified-core` 0 error / 0 warning；全仓 fmt PASS；四门禁全 PASS；池 v295 585/580。
`nextest` 1174 项 1171 通过，3 项失败已在 main 复核为既有失败。

## 第七十批：MES/WMS/PDM/插件市场/PM/RD 分页与归属校验——15 处改真实 500（v296，PR #1294）

### 处理

- `svc/mes/src/modules/aps_scheduling.rs` 优化报告生产订单总数 → `ApiResponse::server_error`；
- `svc/mes/src/modules/material_plan.rs` 材料计划列表 total → `Err(internal_error(..))`；
- `svc/mes/src/modules/quality_management/inspection.rs` 检验记录租户归属 COUNT
  （失败此前落 0，直接变成 404「检验记录不存在」）；
- `svc/mes/src/modules/quality_management/patrol.rs` 巡检详情归属、巡检明细父记录归属两处；
- `svc/mes/src/modules/wip.rs` WIP 调拨流水列表 total；
- `svc/wms/src/modules/sync_records.rs` 同步记录列表、同步明细列表两处 total；
- `svc/wms/src/modules/wave_pick.rs` 波次拣货列表 total（失败会让 `total_pages_of` 算出 0 页）；
- `svc/wms/src/modules/warehouse.rs` 删除仓库前主数据快照（失败会让下游事件缺引用信息）；
- `svc/pdm/src/modules/dashboard.rs` 仪表盘 BOM 总数（同函数 `active_boms` 已是 500）；
- `svc/pdm/src/modules/document.rs` 文档搜索分页 total；
- `svc/plugin-registry/.../marketplace.rs` 插件市场总数 → `core_err(500, ..)`；
- `svc/pm/src/modules/analytics.rs` 项目创建 7 天趋势（失败此前返回空数组，图表空白）；
- `svc/rd/src/modules/rd_ci_cd.rs` 部署列表 total → `Err(internal_error(..))`。

- `docs/api/openapi.json`：补 5 个 op 的 500（`wms/sync-records`、`wms/sync-records/{id}/items`、
  `wms/wave-picks`、`pdm/dashboard`、`pdm/documents/search`）；规模仍 `4257/5784`。
- `docs/quality/silent-db-default-inventory.md`：36 处 / 32 文件 → **21 处 / 19 文件**。

### 本批结论（第七十批）

6 个 crate 均 0 error / 0 warning；全仓 fmt PASS；四门禁全 PASS；池 v296 585/580。
`nextest` 4358 项 4352 通过，6 项失败为 `TEST_DATABASE_URL` 账号 `28P01` 环境性失败。

## 第七十一批：DB 查询静默回退清零——19 处改真实 500、2 处改显式降级（v297，PR #1300）

### 处理

- `svc/ehs/.../occupational_disease.rs` 删除危害因素前引用计数（失败落 0 会放行删除留下孤儿记录）；
- `svc/hrm/.../contract.rs` 合同详情续签列表、`training.rs` 培训计划课程列表；
- `svc/lims/.../instrument_data/statistics.rs` 协议分布、`sample_barcode.rs` 生成条码会话租户；
- `svc/master-data/.../disaster_v56.rs` 恢复点详情、`metadata_v60.rs` 生命周期策略详情；
- `svc/scm/.../contract_coverage.rs`、`draft_line_fill.rs`（金额 + 行数）、`price_comparison.rs`
  提交前明细数、`purchase_order_change.rs` 终止前行数、`purchase_order_integrity.rs` 订单总数、
  `quote_revision.rs` 撤回前明细行数、`supplier_material_seed.rs` 挂料计数、
  `sync_records.rs` 列表与明细两处 total；
- `svc/srm/.../data_sync.rs` 供应商是否存在判断（失败落 0 会把 update 误当 create）。

显式降级（保持设计意图、不再静默）：

- `svc/master-data/.../supplier_sync.rs` `load_category_dict` → `match` + `warn!` + 空字典；
- `svc/unified-core/.../middleware/versioning.rs` 后台 reload 当前版本 → `match` + `warn!` + 默认配置；
- `svc/unified-core/.../iam/user/models.rs` 超管权限码/角色名目录 → `match` + `warn!` + 空
  （鉴权走 `resolve_user_grants`，回显目录可降级）。

- `docs/api/openapi.json`：补 6 个 op 的 500（ehs 危害因素删除、master-data 恢复点与生命周期策略详情、
  scm 合同覆盖 / add-line / material-seed）；规模仍 `4257/5784`。
- `docs/quality/silent-db-default-inventory.md`：21 处 / 19 文件 → **0 处 / 0 文件**。

### 本批结论（第七十一批）

7 个 crate 均 0 error / 0 warning；全仓 fmt PASS；四门禁全 PASS；池 v297 585/580。
`nextest` 5875 项 5855 通过，20 项失败均为既有：master-data `mdm_crud_integration` 库表缺失、
unified-core `tenant_scope` / `master_closed_loop_e2e` 历史失败。

DB 查询静默清单已清零，后续转入「恒 200 错误信封」（`Json<Value>` 等形态）。

## 第七十二批：communication IM 错误信封去掉恒 200——38 个 handler 改 Response（v298，PR #1303）

### 处理

- `svc/communication/src/im.rs`：`ok()/fail()` 由 `Json<Value>` 改 `Response`，`fail` 按业务码
  映射真实 HTTP 状态（非法码兜底 500）；本文件 27 个 handler 返回类型改 `Response`；
- `svc/communication/src/im_friends.rs` 5 个 handler、`im_groups.rs` 6 个 handler 同上；
  `tenant_or_400()` 返回 `Option<Response>`，缺租户时真回 400。

body 信封字段、URL、入参、成功 200 全部不变，只让错误分支不再 200。

- `docs/api/openapi.json`：补 3 个 op 的 500（IM contacts/{id}、rooms/{id}/mute、rooms/{id}/pin）；
  规模仍 `4257/5784`。

### 本批结论（第七十二批）

`topems-communication` 0 error / 0 warning；全仓 fmt PASS；四门禁 PASS；池 v298 585/580。
`nextest` 396 项全通过。

剩余 `-> Json<Value>` 96 处，下一步做 notification_*（webhook/template/push_config 共 36 处）。

## 第七十三批：通知中心五个文件的错误信封——34 个 handler 改 Response（v299，PR #1307）

### 处理

- `notification_webhook.rs` 12 个 handler、`notification_push_config.rs` 8 个、
  `notification_provider.rs` 6 个、`notification_template_extra.rs` 5 个、`notification_batch.rs` 3 个，
  返回类型 `-> Json<Value>` 全部改 `-> Response`；
- 五个文件的 `ok()` 改 `Response`，`fail(code, msg)` 按 code 映射真实 HTTP 状态（非法码兜底 500）；
  `tenant_uuid()` 错误类型改 `Response`。

body 信封（`success/message/data/code`）、URL、入参、成功 200 不变。

- `docs/api/openapi.json`：补 35 个 op 的 500，全部在 `/api/communication/notification/` 下；规模仍 `4257/5784`。

### 本批结论（第七十三批）

`topems-communication` 0 error / 0 warning；全仓 fmt PASS；四门禁 PASS；池 v299 585/580；
`nextest` 396 项全通过。`-> Json<Value>` 96 → **79**。

## 第七十四批：flow 定义扩展与运行时——7 个 handler 改 Response（v300，PR #1312）

### 处理

- `flow/definition_extra.rs`：`compare_versions`、`copy_workflow`、`export_workflow`；
- `flow/runtime.rs`：`flow_health`、`flow_performance`、`flow_performance_reset`、`test_rule`。

两文件 `ok()` 改 `Response`，`fail(code, msg)` 按 code 映射真实状态（非法码兜底 500），
`parse_id()` 错误类型改 `Response`，`with_scope!` 宏内 `return fail(..)` 随之出真实状态。

- `docs/api/openapi.json`：补 7 个 op 的 500；规模仍 `4257/5784`。

### 本批结论（第七十四批）

`topems-unified-core` 0 error / 0 warning；全仓 fmt PASS；四门禁 PASS；池 v300 585/580；
`nextest` 1174 项 1171 通过，3 项既有失败（`tenant_scope`、`master_closed_loop_e2e`）。
`-> Json<Value>` 79 → **68**。

### 本批排除（桩实现，非错误伪装）

`flow/history.rs`（4 个）与 `flow/record.rs`（2 个）不查库、恒定返回 `success + 空数据`，
属「功能未接」而非「失败伪装成成功」。本线不伪造实现，登记为待接功能，不纳入改造。

## 第七十五批：flow 表单定义与表单实例——33 个 handler 改 Response（v301，PR #1319）

### 处理

- `flow/form.rs` 18 个 handler（list / categories / forms_by_workflow / create / get / update /
  delete / activate / deactivate / publish / copy / list_versions / get_version / rollback /
  preview / validate / export / import），`toggle_active` 内部 helper 随之改；
- `flow/form_instance.rs` 14 个 handler（list / create / get / update / delete /
  instances_by_definition / instances_by_workflow / my_instances / my_drafts /
  get_instance_data / put_instance_data / save_draft / instance_history / submit_instance），
  `write_history` helper 随之改。

`ok()` 改 `Response`；`fail(code, msg)` 按 code 映射真实状态（400/404/409/500 均为 HTTP 语义码）；
`parse_id()` 错误类型改 `Response`。

- `docs/api/openapi.json`：form-definitions / form-instances 全部补 500（30 个 op）；规模仍 `4257/5784`。

### 本批结论（第七十五批）

0 error / 0 warning；全仓 fmt PASS；四门禁 PASS；池 v301 585/580；
`nextest` 1182 项 1179 通过，3 项既有失败。`-> Json<Value>` 68 → **35**。

## 第七十六批：flow 实例与任务扩展动作——21 个 handler 改 Response（v302，PR #1323）

### 处理

- `flow/instance_extra.rs` 12 个 handler（activate / terminate / variables 读写 / tasks /
  history / logs / diagram 与 monitor 侧四个复用）＋ `instance_status` helper；
- `flow/task_extra.rs` 9 个 handler（add-sign / counter-sign / reassign / transfer / withdraw /
  return / jump / task_form 读写）＋ `load_task`、`spawn_task` helper。

`fail(code, msg)` 按 code 出真实状态；`parse_id` 与两个 helper 改 `Result<_, Response>`；
monitor 四个 handler 直接返回主 handler 的 `Response`。

- `docs/api/openapi.json`：20 个 op 补 500；规模仍 `4257/5784`。

### 本批结论（第七十六批）

0 error / 0 warning；全仓 fmt PASS；四门禁 PASS；池 v302 585/580；
`nextest` 1182 项 1179 通过，3 项既有失败。
`svc/unified-core/src/modules/flow/` 的 `-> Json<Value>` **全部清零**（79 → 0，跨三批：
definition_extra/runtime 7、form/form_instance 33、instance_extra/task_extra 21）。
全仓 `-> Json<Value>` 剩 6 处：dashboard_module 3、ai settings 1、integration 测试桩 2（豁免）。

## 第七十七批：AI 配置与 dashboard 进程内调用——信封线收尾（v303，PR #1331）

### 处理

- `svc/ai/src/modules/settings.rs`：`get_settings` 改 `Response`，缺租户 → 400
  （`missing_tenant_response`，与 PUT 对称），事务/查询/插入/commit 失败 → 500；
  `update_settings` 的 commit 与查询失败分支改 500，清掉重复 `into_response`。
- `svc/server/src/modules/dashboard_module.rs`：`financial_summary` 的 `.unwrap_or(0.0)`
  改 `match` → 500；`account_balance` 的 `Err` 分支 → 500；两个 provider 未注册兜底 → 503。

- `docs/api/openapi.json`：`/api/ai/settings` GET/PUT 各补 400+500；dashboard 两个 op 补 503。

### 本批结论（第七十七批）

`topems-ai` 与 `topems-server` 0 error / 0 warning；全仓 fmt PASS；四门禁 PASS；
池 v303 585/580；`report-silent-db-default` 0 处 / 0 文件；
`nextest` 2055 项全部通过。

全仓 `-> Json<Value>` **剩 2 处**，均为 `svc/integration/tests/mes_erp_sync_stub.rs` 测试桩（豁免）。
「本地 helper + `Json<Value>` 恒 200 信封」形态至此清零（第 72 批起累计 4 批：
communication IM 38、通知中心 34、flow 61、ai/server 3）。

## 第七十八批：Web Push 五个 handler——错误码透出与三处静默（v304，PR #1335）

### 处理

- `svc/communication/src/web_push.rs`：`err()` 与 get_push_config / subscribe_push /
  unsubscribe_push / list_push_subscriptions / test_push 改 `Response`。
- 静默点：退订的 `.unwrap_or(0)` 改 `match` → 500；投递后记账三层吞错改显式降级 + warn。
- 新语义：`test_push` 全部设备投递失败 → 502（部分成功仍 200）；无订阅 → 真实 409。

- `docs/api/openapi.json`：`push-config/test` 补 409 / 502。

### 本批结论（第七十八批）

0 error / 0 warning；全仓 fmt PASS；四门禁 PASS；池 v304 585/580；
`report-silent-db-default` 0 处 / 0 文件；`nextest -p topems-communication` 396 项全通过。

## 第七十九批：OpenAPI 端点序列化失败兜底 + 已知局限登记（v305，PR #1338）

### 处理

- `routes/openapi.rs::openapi_json`：`to_value(&spec).unwrap_or_default()` 改 `match`，
  序列化失败 500（原为返回空 `{}`）。文档端点，不入 spec。

### 已知局限与豁免清单（本线扫不到 / 不归本线的项）

| 位置 | 数量 | 性质 | 处置 |
|---|---|---|---|
| `svc/unified-core/src/modules/flow/history.rs` | 4 handler | 桩实现：不查库，恒 `success + 空数据` | 待接真实查询，另开批；本线不伪造 |
| `svc/unified-core/src/modules/flow/record.rs` | 2 handler | 同上（审批记录） | 同上 |
| `svc/unified-core/src/modules/iam/auth.rs::get_password_policy` | 1 | 硬编码静态值（8/64/90 天等） | 待接策略存储 |
| `svc/unified-core/src/modules/iam/auth.rs::get_security_settings` | 1 | 硬编码静态值（120 分钟等） | 待接安全配置存储 |
| `svc/unified-core/src/routes/feature_flag.rs::check_feature_flag` | 1 | 扁平 `{enabled}` 契约，内存查表无失败路径 | 不改造 |
| `svc/server/src/platform_module.rs::server_modules` | 1 | 注册表聚合读，无错误路径 | 不改造 |
| `svc/server/src/modules/dashboard_module.rs::dashboard_info` | 1 | 静态模块元数据，无失败路径（挂 `GET /api/dashboard/info`） | 不改造 |
| `svc/unified-core/src/routes/business_tools/mod.rs::all_tools_health` | 1 | healthy/unhealthy 为正常语义 | 不改造 |
| `svc/integration/tests/mes_erp_sync_stub.rs` | 2 | 测试桩，无真实路由 | 豁免 |
| `svc/integration/src/handlers/conversion_rules.rs::execute_conversion_rule_api` | 0（原 2 处静默已消除：`INSERT`/`UPDATE` 改为 `if let Err(e)` + `error!` + 500，余下只有 `let _ = scope.rollback()`，不计口径） | 假实现仍在：插 `conversion_executions` 后直接构造 `success:true`、`target_record_id = Uuid::new_v4()`、`target_data = 请求原文`，无字段映射与转换 | 不改造（补丁式消静默只会让假通路更像个真接口；真做转换引擎时一并处理。静默侧已归零，假实现本体留待真实规则执行器） |

### 本批结论（第七十九批）

0 error / 0 warning；全仓 fmt PASS；四门禁 PASS；池 v305 585/580；
`report-silent-db-default` 0 处 / 0 文件；`nextest -p topems-unified-core` 1182 项 1179 通过（3 项既有失败）。

三条线现状（口径 `svc + lib`，2026-12-11 更正）：`-> Json<Value>` 剩 3 处
（`dashboard_info` 1 + 集成测试桩 2，后者豁免）；`-> Json<serde_json::Value>` 剩 11 处且
全部登记在上表；DB 静默 0 处。

### 更正（2026-12-11，PR #1339 后续）

第七十九批首次落账时两处计数口径有误，已在此更正，豁免表同步补行：

- 上文第七十八批「全仓 `-> Json<Value>` 剩 2 处，均为测试桩」漏了
  `svc/server/src/modules/dashboard_module.rs::dashboard_info`（挂 `GET /api/dashboard/info`，
  返回静态模块元数据、无失败路径）。故「本地 helper + `Json<Value>` 恒 200 信封形态至此清零」
  应改为「剩 `dashboard_info` 1 处，属无错误路径项，不改造」。
- `-> Json<serde_json::Value>` 实为 11 处（口径 `svc + lib`），不是 10：
  `history.rs` 4、`record.rs` 2、`iam/auth.rs` 2、`feature_flag.rs` 1、`business_tools/mod.rs` 1、
  `platform_module.rs` 1。复核命令：
  `grep -rn --include=*.rs -- "-> Json<serde_json::Value>" svc lib | wc -l`。


## 第八十批：写操作静默巡检脚本与存量清单（v306，PR #1342）

### 处理

- 新增 `scripts/ci/report-silent-write.py`（只读，`--write` 重生清单）：
  - A 类 `let _ = sqlx::query...` —— 123 处；
  - B 类 `let _ = <expr>.commit()` 且同函数有写语句 —— 148 处；
  - 只读函数丢弃 commit 不计；跳过 `**/tests/**`；
  - 函数区间按花括号配平（先屏蔽字符串/字符字面量与注释里的括号）。
- 清单：`docs/quality/silent-write-inventory.md`（按文件分布 + 逐条 file:line + 语句原文）。

### 本批结论（第八十批）

写操作静默首次显形：**271 处 / 105 文件**（A 123 / B 148）。本批只度量不改代码，
分批顺序写进清单：先 B 类写主数据 → A 类写语句 → 可接受丢弃的补 `tracing::warn` →
只读丢弃补注释。抽查 `tenant/handlers.rs` 971/1055/1377 落在 update/activate 写 handler，
只读 `list_tenants` 未误计。

`report-silent-db-default` 仍 0 处 / 0 文件（两类不重叠）。

## 第八十一批：租户管理写事务提交失败改 500（v307，PR #1346）

### 处理

按清单 B 类（写主数据 commit 丢弃）顺序，先清存量最大的 `svc/unified-core/src/modules/tenant/handlers.rs`（12 处）：

- 11 处 `let _ = scope.commit().await` 改为提交失败即 500（`core_err`）：`create_tenant` / `update_tenant` / `activate_tenant` / `suspend_tenant` / `delete_tenant` / `activate_module` / `deactivate_module` / `invite_member` / `remove_member` / `update_member_role` / `collect_tenant_usage`；
- 同函数内唯一只读 commit（用量统计读事务）保留忽略语义但补 `tracing::warn`；
- `collect_tenant_usage` 两处脚本漏判的静默一并修：「汇总读作用域建不起来却返回 200 + `total_users=0`」→ 500；`SUM(users_count)` 查询失败被 `.unwrap_or(0)` 吞 → match + 500。

未改：同文件 `switch_tenant`(2554) 与 `ensure_tenant_exists`(3440) 的 commit 属只读 SELECT 后提交，脚本判定与上下文一致，不计腐债；3 处 `let _ = tx.rollback()` 为失败路径回滚，丢弃无害。

### 本批结论（第八十一批）

`report-silent-write.py --write`：**271 处 / 105 文件 → 259 处 / 104 文件**（A 123 / B 136），
`tenant/handlers.rs` 归零。spec 无改动（该文件全部受影响 op 早已声明 500，逐 operationId 核对 0 缺）。
遗留：同文件 12 处租户分析类只读端点（`get_tenant_stats` / `get_tenant_api_usage` / `get_tenant_real_time` 等）
仍是 `fetch_one(...).map(...).unwrap_or(0)`，失败回 200 带 0 —— 下一批处理。

## 第八十二批：租户九个只读端点读作用域失败改 500（v308，PR #1347）

### 处理

`svc/unified-core/src/modules/tenant/handlers.rs` 九个只读端点建读作用域失败时原返回
`(200, success(空数据))`，改为 500：`list_tenant_modules` / `get_tenant_users` /
`get_tenant_stats` / `get_usage_metrics` / `get_my_tenants` / `get_tenant_analytics_overview` /
`get_tenant_usage` / `get_tenant_user_stats` / `get_governance_trends`。
`get_tenant_quota` 的 `core_tenant_usage` 查询失败原按全 0 用量返回，改为 500；
「无当期用量记录」仍按空用量（业务默认不变）。

### 本批结论（第八十二批）

同文件仍有 26 处查询降级（6 处无日志 `.unwrap_or`、20 处 `unwrap_or_else` + warn），
分布 `get_tenant_users`(9) / `get_tenant_stats`(4) / `get_usage_metrics`(3) /
`get_tenant_analytics_overview`(3) / `get_tenant_api_usage`(2) / `get_tenant_real_time`(2) /
`get_tenant_user_stats`(1) / `get_governance_trends`(1)。多为单 match 多分支各自 fetch，
改写需逐分支处理，批量替换曾吞行，已回滚重做 → 单列下一批。

## 第八十三批：租户统计类端点 17 处查询降级改 500（v309，PR #1348）

### 处理

`tenant/handlers.rs` 的查询降级（失败 → 全 0 / 空列表 + 200）改 match + 500，共 17 处：

- `get_tenant_stats` 4（total_users / active_users / storage_used_gb / api_requests_today）
- `get_usage_metrics` 3
- `get_tenant_analytics_overview` 3（members / active_modules / usage 汇总 JSON）
- `get_tenant_api_usage` 2（total / breakdown）
- `get_tenant_real_time` 2（active / requests_last_minute）
- `get_tenant_usage` 1（rows）、`get_tenant_user_stats` 1（by_role）、`get_governance_trends` 1（rows）

保留 `fetch_all` 后的 `.into_iter().map().collect()` 链；`Ok` 分支取值，`Err` 记 `tracing::error!` 并 `return core_err(500)`。

### 本批结论（第八十三批）

`get_tenant_users` 的 9 处（8 个筛选分支 + 总数）未动：该函数是「单 match 八分支、每分支一条 query」，
批量改写跨分支误伤（实测吞掉分支闭合与下一个 `let`），已回滚；下一批逐分支精确改。

## 第八十四批：OA 模块 29 处事务提交丢弃结果改真实处理（v310，PR #1349）

### 处理

`svc/mobile/src/modules/oa.rs` 的 `let _ = scope.commit().await;` 共 29 处，按 handler 读写属性分别改：

- 16 个写 handler → `if let Err(e) = scope.commit().await { tracing::error!; return ApiResponse::server_error("事务提交失败") }`
- 13 个只读 handler → `if let Err(e) = ... { tracing::warn!("OA 读事务提交失败") }`，保持 200

### 本批结论（第八十四批）

写静默存量 259/104 → **243/104**（B 类 136 → 120）。spec 无 `/mobile` 路径，无契约改动。

## 第八十五批：知识库服务 10 处静默改真实处理（v311，PR #1350）

### 处理

`svc/ai/src/modules/ai_knowledge/service.rs`：

- SQL 结果丢弃 7 处 → 6 处改 `?`/`map_err` 传播（`update_document` 3、`delete_document` 1、`process_document` 2），1 处（`mark_document_failed` 写 failed 状态）改 warn 不覆盖原始错误。
- 事务提交丢弃 3 处 → `process_document` 第 8 步改传播，读事务提交与 `mark_document_failed` 提交改 warn。

### 本批结论（第八十五批）

写静默存量 243/104 → **233/103**（A 116 / B 117）。服务层无 HTTP 出口，无 spec 改动。

## 第八十六批：审批增强模块 10 处静默改真实处理（v312，PR #1351）

### 处理

`svc/mobile/src/modules/approval_enhanced.rs`：

- 写 handler commit 丢弃 7 处 → 500（`server_error("事务提交失败")`）。
- 只读 handler commit 丢弃 2 处 → warn。
- 过期委托维护写 1 处 → warn（GET 路径不因维护写失败中断）。

### 本批结论（第八十六批）

写静默存量 233/103 → **225/102**（A 115 / B 110）。无 spec 改动。

## 第八十七批：设备与任务模块 24 处静默改真实处理（v313，PR #1352）

### 处理

`mobile/device.rs` 11 处 + `mobile/task.rs` 13 处提交丢弃 → 写 14 处 500（元组 `server_error`），读 10 处 warn。

### 本批结论（第八十七批）

写静默存量 225/102 → **211/100**（A 115 / B 96）。无 spec 改动。

## 第八十八批：租户插件处理器 10 处静默改真实处理（v314，PR #1353）

### 处理

`plugin-registry/plugin/handlers/tenant_plugins.rs` commit 丢弃 10 处：写 7 处 500（`core_err`），读 3 处 warn。

### 本批结论（第八十八批）

写静默存量 211/100 → **204/99**（A 115 / B 89）。无 spec 改动。

## 第八十九批：通知分组 6 处写语句静默改 500（v315，PR #1354）

### 处理

`communication/notification_group.rs` 6 处写 SQL 丢弃 → `if let Err` + error + `fail(500, "…")`。

### 本批结论（第八十九批）

写静默存量 204/99 → **198/98**（A 109 / B 89）。无 spec 改动。

## 第九十批：写静默巡检跳过测试模块（v316，PR #1355）

### 处理

`scripts/ci/report-silent-write.py` 新增 `test_module_spans()`，跳过文件内 `#[cfg(test)]` 模块区间；
剔除 10 处测试代码（finance 测试清理 6、shared-bootstrap 夹具 4）。生产代码判定规则不变。

### 本批结论（第九十批）

存量 198/98 → **188/96**（A 99 / B 89）。口径收紧而非放宽。

## 第九十一批：业务副驾 10 处静默改真实处理（v317，PR #1356）

### 处理

`ai/handlers/business_copilot_handlers.rs` commit 丢弃 10 处：写 6 处 500，读 4 处 warn。
`manager.create_session` 返回非 Result，保留并加注释。

### 本批结论（第九十一批）

写静默存量 188/96 → **181/95**（A 99 / B 82）。无 spec 改动。

## 第九十二批：提示词模板 5 处静默改 500（v318，PR #1359）

### 处理

`ai/handlers/prompt_handlers.rs` 5 处（create/update/delete/favorite/use）commit 丢弃 → 500（`server_error`）。

### 本批结论（第九十二批）

写静默存量 181/95 → **176/94**（A 99 / B 77）。无 spec 改动。

## 第九十三批：邮件模块 5 处写结果静默收口（v319，PR #1361）

### 处理

`communication/mail.rs`：发送记录写入与队列 worker 状态回写 4 处改 `tracing::error!`（标记 sending 失败加 `continue`），
批量重发写 sent_at 失败改为计入 `failed`。

### 本批结论（第九十三批）

写静默存量 176/94 → **171/93**（A 94 / B 77）。无 spec 改动。

## 第九十四批：搜索模块后台写入与清空最近搜索静默收口（v320，PR #1362）

### 处理

`svc/search/src/handlers.rs`（5 处）：

1. `tokio::spawn` 内 fire-and-forget 三条：`search_recent` upsert、`search_logs` 插入、该事务 `commit`。后台任务不能影响主响应，但失败必须可观测，统一改 `if let Err(e) = … { tracing::warn!(error = %e, "…（后台 fire-and-forget）"); }`。
2. `clear_recent` 四处假成功：
   - `let Some(txn) = guard.as_mut() else { return api_success("cleared") }` → `tracing::error!` + `ApiResponse::server_error`（500）。
   - `let Ok(mut scope) = db.scope_with(txn).await else { return api_success("cleared") }` → `match`，失败 `tracing::error!` + 500。
   - `let _ = sqlx::query("DELETE FROM public.search_recent …")` → `if let Err` + `error!` + 500。
   - `let _ = scope.commit().await` → `if let Err` + `error!` + 500。
3. utoipa 注解给 `DELETE /api/search/recent` 补 500，`docs/api/openapi.json` 同步补该响应（规模 4257/5784 不变）。

### 本批结论（第 94 批）

写操作静默 171 处/93 文件 → **166 处/92 文件**（A 类 91 / B 类 75）。`svc/search` 本模块写静默归零；`list_recent` 的 `unwrap_or_else` 保留（源码注释明确「最近搜索为 best-effort 读」，属有意降级且带 `tracing::error!`）。门禁：cargo check 0 error/0 warning、cargo fmt、check-cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab PASS、池 v320 585/580（P0 0 / P1 2）、nextest topems-search 295 全过。

## 第九十五批：flow 任务扩展动作写结果静默收口（v321，PR #1363）

### 处理

`svc/unified-core/src/modules/flow/task_extra.rs` 5 处 `let _ = sqlx::query(...)`：

1. `add_sign` 追加任务备注（`comment` 拼接）失败 → `if let Err` + `tracing::error!` + `fail(500, "加签备注写入失败")`。
2. `counter_sign` 同上 → 「会签备注写入失败」。
3. `return_task` 置 `status='rejected'` 失败 → 「退回任务状态更新失败」。
4. `jump` 置 `status='completed'` 失败 → 「跳转任务状态更新失败」。
5. `save_task_form` 插入 `core_form_instance_history` 失败 → 「任务表单历史写入失败」。

该模块 handler 内无 `commit`：请求级事务由 `lib/shared-auth/src/middleware/tenant.rs` 的 `finish_response` 按响应状态统一提交/回滚（成功才 commit），因此本批只涉及 A 类丢弃 SQL，B 类不变。utoipa 中 add_sign / counter_sign / return_task / jump / save_task_form 均已声明 500，spec 无需改动。

### 本批结论（第 95 批）

写操作静默 166 处/92 文件 → **161 处/91 文件**（A 类 86 / B 类 75）。门禁：cargo check 0 error/0 warning、cargo fmt、check-cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab PASS、池 v321 585/580（P0 0 / P1 2）、nextest topems-unified-core 1179/1182（3 项为既有失败：tenant_scope 测试 bin+lib 各 1、master_closed_loop_e2e 1）。

## 第九十六批：mes 班组与成员写结果静默收口（v322，PR #1373）

### 处理

`svc/mes/src/modules/team.rs` 4 处：

1. `create_team` 批量插入 `mes.team_members`（`for` 循环内）失败 → `if let Err` + `tracing::error!` + `server_error("创建班组成员失败")`。
2. `create_team` 创建后 `UPDATE mes.teams SET member_count = (SELECT COUNT(*) …)` 失败 → 「创建班组失败」。
3. `add_team_member` 同款计数回填失败 → 「添加班组成员失败」。
4. `remove_team_member`（`rows_affected > 0` 分支）同款计数回填失败 → 「移除班组成员失败」。

`member_count` 是冗余计数列，失败被吞会让列表页人数与成员表长期不一致，排班/绩效分配依据失真；成员插入失败更会返回「创建成功」但班组没有成员。两处写入都在 handler 自身 `commit` 之前，故错误分支直接 500，由租户中间件按状态回滚。

utoipa：`create_team`（POST /api/mes/teams）、`add_team_member`（POST /api/mes/teams/{id}/members）此前只声明 200，补 500；`remove_team_member` 已有 500。`docs/api/openapi.json` 同步补两处，递归比对仅新增这两个 `500` 键，规模 4257/5784 不变。

### 本批结论（第 96 批）

写操作静默 161 处/91 文件 → **157 处/90 文件**（A 类 82 / B 类 75）。该文件仍余 8 处 `let _ = scope.rollback().await`，属失败清理路径（丢弃 rollback 错误不影响主错误语义），不计入 A/B 类口径。门禁：cargo check 0 error/0 warning、cargo fmt、check-cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab PASS、池 v322 585/580（P0 0 / P1 2）、nextest topems-mes 528 全过。

## 第九十七批：plugin-registry 简单 API 提交结果静默收口（v323，PR #1374）

### 处理

`svc/plugin-registry/src/modules/plugin/handlers/simple_api.rs` 4 处 `let _ = scope.commit().await;`，全部位于写路径成功分支：

1. `install_plugin_simple`（`INSERT iam.core_tenant_plugins … ON CONFLICT` 成功）→ 提交失败改 `core_err(500, "Failed to install plugin (commit failed)")`。
2. `uninstall_plugin_simple`（Disable / Uninstall / Delete 三级策略写完）→ 「Failed to uninstall plugin (commit failed)」。
3. `enable_plugin_simple`（`is_active = true`）→ 「Failed to enable plugin (commit failed)」。
4. `disable_plugin_simple`（`is_active = false`）→ 「Failed to disable plugin (commit failed)」。

原写法在提交失败时仍返回 `StatusCode::OK` + `"Plugin installed/enabled/…"`，前端会把未落库的安装状态当成功展示。四个 op 的 utoipa 注解与 spec 均已声明 500，本批不改契约。

### 本批结论（第 97 批）

写操作静默 157 处/90 文件 → **153 处/89 文件**（A 类 82 / B 类 71）。门禁：cargo check 0 error/0 warning、cargo fmt、check-cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab PASS、池 v323 585/580（P0 0 / P1 2）、nextest topems-plugin-registry 452 全过。

## 第九十八批：scm 采购健康会议待办提交结果静默收口（v324，PR #1375）

### 处理

`svc/scm/src/modules/po_health_followup.rs` 6 处 `let _ = t.commit().await;`，按语义分两类：

1. 成功路径 4 处 → `if let Err(e)` + `tracing::error!` + `ApiResponse::server_error("会议待办事务提交失败")`：
   - `list`（GET 看板，`load_board` 后提交）；
   - `create`（登记待办后提交）；
   - `done`（标记完成后提交）；
   - `generate`（批量生成后提交，此前提交失败仍返回「已生成 N 条」）。
2. 提前退出 2 处 → 只补 `tracing::error!`，保留原 400：
   - `done` 的 `rows_affected == 0` 分支（待办不存在/已完成）；
   - `generate` 的「不支持的来源」分支。
   两处业务判定本身正确，事务已被 `guard.take()` 取走、drop 时自动回滚，把提交失败翻译成 500 会掩盖真实原因。

四个 op 的 utoipa 注解与 spec 均已声明 500，契约不变。

### 本批结论（第 98 批）

写操作静默 153 处/89 文件 → **149 处/88 文件**（A 类 82 / B 类 67）。门禁：cargo check 0 error/0 warning、cargo fmt、check-cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab PASS、池 v324 585/580（P0 0 / P1 2）、nextest topems-scm 1087 全过。

## 第九十九批：scm 供应商回执升级台账提交结果静默收口（v325，PR #1377）

### 处理

`svc/scm/src/modules/po_health_receipt_escalation.rs` 6 处 `let _ = t.commit().await;`，全部在返回 200 之前：

1. `list`（GET 看板，先跑一次 `sweep_for_tenant` 巡检再提交）；
2. `run`（超时回执入库后提交，返回「已升级 N 条」）；
3. `ack`（确认升级后提交，返回「已确认」）；
4. `remind`（再次提醒后提交，返回「已再次提醒」）；
5. `sweep`（手动巡检后提交，返回「巡检完成」）；
6. `lead_escalate`（上报负责人后提交，返回「已上报 N 条给采购负责人」）。

统一改 `if let Err(e)` + `tracing::error!` + `ApiResponse::server_error("回执升级台账事务提交失败")`。原写法提交失败仍返回成功文案，前端看到的升级/确认状态与 DB 实际不一致，且台账侧无法感知丢失。

六个 op 的 utoipa 注解与 spec 均已声明 500，契约不变。

### 本批结论（第 99 批）

写操作静默 149 处/88 文件 → **145 处/87 文件**（A 类 82 / B 类 63）。门禁：cargo check 0 error/0 warning、cargo fmt、check-cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab PASS、池 v325 585/580（P0 0 / P1 2）、nextest topems-scm 1087 全过。

## 第一百批：scm 供应商挂料保存点语句结果收口（v326，PR #1378）

### 处理

`svc/scm/src/modules/supplier_material_seed.rs`（`seed_apply`，POST /api/scm/suppliers/{id}/material-seed）4 处：

1. 更新已有挂料成功分支的 `RELEASE SAVEPOINT sp_seed_item` → 「释放物料导入保存点失败」+ 500。
2. 更新失败的 `ROLLBACK TO SAVEPOINT sp_seed_item` → 「回滚物料导入保存点失败」+ 500。
3. 新增挂料成功分支的 `RELEASE SAVEPOINT` → 同上。
4. 新增失败的 `ROLLBACK TO SAVEPOINT` → 同上。

保存点建立（`SAVEPOINT sp_seed_item`）本就有错误分支。丢弃 RELEASE 会留下未释放的保存点，后续同名保存点语义不可预期；丢弃 ROLLBACK TO 意味着事务状态已损坏，继续循环只会静默跳过整批条目。因此两处失败都中止请求并返回 500，而不是给出「挂料完成」的假回执。

`seed_apply` 的 utoipa 注解与 spec 均已声明 500，契约不变。

### 本批结论（第 100 批）

写操作静默 145 处/87 文件 → **141 处/86 文件**（A 类 78 / B 类 63）。门禁：cargo check 0 error/0 warning、cargo fmt、check-cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab PASS、池 v326 585/580（P0 0 / P1 2）、nextest topems-scm 1087 全过。

## 第一百零一批：communication 摘要/定时通知写结果静默收口（v327，PR #1379）

### 处理

`svc/communication/src/notification_digest.rs`：

1. `send_digest` 成功路径两条写入：`core_notification_digest_history`（status='sent'）、`core_notification_digests SET last_sent_at` → 改 `if let Err` + `tracing::error!` + `fail(500)`。历史丢失等于摘要发送无审计；`last_sent_at` 不更新会让下一次发送判断依据失真。
2. `send_scheduled` 成功路径置 `core_notification_scheduled.status = 'sent'` → 同上。标记失败会让定时任务按原计划重复发送同一条通知。
3. 两处逐收件人插入原为 `if let Ok(r) = r { count += … }`（失败即静默跳过且不计入计数）→ 改 `match`：`Ok` 累加、`Err` 记 `tracing::error!` 后继续处理其余收件人。单收件人失败不应中断整批，但也不能无声丢失。

`send_digest` / `send_scheduled` 两个 op 的 utoipa 注解与 spec 均已声明 500，契约不变。

### 本批结论（第 101 批）

写操作静默 141 处/86 文件 → **138 处/85 文件**（A 类 75 / B 类 63）。本文件 A/B 类归零。门禁：cargo check 0 error/0 warning、cargo fmt、check-cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab PASS、池 v327 585/580（P0 0 / P1 2）、nextest topems-communication 396 全过（2 skipped）。

## 第一百零二批：erp 主数据冲突写结果静默收口（v328，PR #1380）

### 处理

`svc/erp/src/modules/master_data_conflict.rs` 6 处：

1. `detect_conflicts`：
   - 自动解决分支 INSERT `erp.erp_master_data_conflicts` → 「持久化自动解决冲突失败」+ 500；
   - `apply_resolved_value` 应用解决值 → 「应用解决值失败（冲突检测）」+ 500；
   - 待审查分支 INSERT 冲突 → 「持久化待审查冲突失败」+ 500；
   - `auto_resolved > 0` 时 UPDATE `erp_master_data_refs.last_synced_at` → 「更新主数据引用同步时间失败」+ 500。
2. `resolve_conflict` / `auto_merge_conflict` 的 `apply_resolved_value` 调用 → 500。

`apply_resolved_value` 签名 `-> Result<(), sqlx::Error>`，内部逐字段 `UPDATE … ?` 传播；原调用写成 `let _ = apply_resolved_value(...)`，等于「冲突状态已推进、本地主数据引用没改」也照样返回成功，两侧数据长期分叉且无任何告警。

utoipa：`detect_conflicts`、`resolve_conflict`、`auto_merge_conflict` 三个 op 此前只声明 200，补 500；`docs/api/openapi.json` 同步补，递归比对只新增这三个键，规模 4257/5784 不变。

### 本批结论（第 102 批）

写操作静默 138 处/85 文件 → **135 处/84 文件**（A 类 72 / B 类 63）。本文件 A/B 类归零。门禁：cargo check 0 error/0 warning、cargo fmt、check-cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab PASS、池 v328 585/580（P0 0 / P1 2）、nextest topems-erp 1901 全过（1 skipped）。

## 第一百零三批：lims 能力验证状态更新静默收口（v329，PR #1381）

### 处理

`svc/lims/src/modules/proficiency_testing.rs`：

1. 三个写路径的状态回写（都在 `INSERT` 之后、`commit` 之前）：
   - `receive_sample`：`UPDATE qa_lims_pt_plans SET status = 'sample_received'` → 「更新计划状态（样品接收）失败」+ 500；
   - `submit_result`：`status = 'testing'` → 「更新计划状态（检测中）失败」+ 500；
   - `evaluate_result`：`status = 'evaluated'` → 「更新计划状态（评价完成）失败」+ 500。
   失败被吞时「样品/结果/评价已落库、计划状态没变」，后续节点推进与看板状态筛选会全部失真。
2. 6 处读路径的 `let _ = scope.commit().await;`（plans 列表/详情、samples、results、evaluations、corrective actions）改为 `if let Err(e)` + `tracing::warn!`：数据已取到，读提交失败不改变响应，但要在日志里留痕。

三个写 op 的 utoipa 注解与 spec 均已声明 500，契约不变。

### 本批结论（第 103 批）

写操作静默 135 处/84 文件 → **132 处/83 文件**（A 类 69 / B 类 63）。本文件 A/B 类归零，`let _ =` 归零。门禁：cargo check 0 error/0 warning、cargo fmt、check-cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab PASS、池 v329 585/580（P0 0 / P1 2）、nextest topems-lims 319 全过。

## 第一百零四批：mobile 文档模块事务提交静默收口（v330，PR #1382）

### 处理

`svc/mobile/src/modules/document.rs` 6 处 `let _ = scope.commit().await;`，按读写分离：

1. 写路径 3 处 —— `create_document`、`update_document`（`rows_affected > 0` 分支）、`delete_document`：commit 失败时原来照旧返回 200「创建/更新/删除成功」，前端看到成功而数据没落库。改为 `if let Err(e)` + `tracing::error!` + `500「…事务提交失败」`。
2. 读路径 3 处 —— `list_documents`、`get_document_stats`、`get_document`：数据已在内存，读提交失败不改变响应，改 `tracing::warn!`。
3. 契约：三个写 op 的 utoipa 注解此前只有 200/400/404，而同函数内早已有 RLS 事务缺失、`scope_with` 失败等 500 返回路径，属既有契约缺口；本批补 500 并同步 spec（`POST /api/mobile/documents`、`PUT/DELETE /api/mobile/documents/{id}`）。

同文件剩余 3 处 `let _ = scope.rollback().await;`（更新/删除的失败清理路径），属 A/B 类之外，不动。

### 本批结论（第 104 批）

写操作静默 132 处/83 文件 → **129 处/82 文件**（A 类 69 / B 类 60）。门禁：cargo check 0 error/0 warning、cargo fmt、check-cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab PASS（530/703）、池 v330 585/580（P0 0 / P1 2）、spec 4257/5784、nextest topems-mobile 532 全过。

## 第一百零五批：mobile 离线记录同步链路事务提交收口（v331，PR #1383）

### 处理

`svc/mobile/src/modules/offline_records.rs` 4 处 `let _ = scope.commit().await;`：

1. 写路径 3 处 —— `sync_records`（批量上传）、`mark_synced`（单条置 `status='synced'`）、`clear_synced`（清理已同步）。失败被吞的后果比一般模块更重：客户端收到「同步成功 / 标记同步成功 / 清理已同步记录成功」后会删除本地离线副本，而服务端事务已回滚，记录就此消失。改为 `if let Err(e)` + `tracing::error!` + `ApiResponse::from(TopemsError::Internal(…))`（500）。
2. 读路径 1 处 —— `get_pending_records`：改 `tracing::warn!`。
3. 契约：三个写 op 的 utoipa 注解此前只有 200（而同函数内 `scope_with` 失败已返回 500），补 500 并同步 spec。

### 本批结论（第 105 批）

写操作静默 129 处/82 文件 → **126 处/81 文件**（A 类 69 / B 类 57）。本文件 `let _ =` 归零。门禁全绿：cargo check 0/0、fmt、check-cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v331 585/580（P0 0 / P1 2）、spec 4257/5784、nextest topems-mobile 532 全过。

## 第一百零六批：mobile 巡逻记录读写提交收口（v332，PR #1384）

### 处理

`svc/mobile/src/modules/patrol.rs` 5 处 `let _ = scope.commit().await;`：

1. 写路径 3 处 —— `create_patrol_record` / `update_patrol_record` / `delete_patrol_record`：commit 失败时仍返回 201/200 成功，巡逻留痕不落库，现场漏检无法追溯。改为 `error!` + 500。
2. 读路径 2 处 —— `get_all_patrol_records` / `get_patrol_record`：改 `warn!`。
3. 契约：`create_patrol_record` 注解已有 500；`update_patrol_record` / `delete_patrol_record` **无 utoipa 注解**，其 spec 条目（`put_api_mobile_patrol_records_id` / `delete_api_mobile_patrol_records_id`）由既有生成链提供且只列 200，本批直接给 spec 补 500。

### 本批结论（第 106 批）

写操作静默 126 处/81 文件 → **123 处/80 文件**（A 类 69 / B 类 54）。本文件 `let _ =` 归零。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v332 585/580、spec 4257/5784、nextest topems-mobile 532 全过。

## 第一百零七批：mobile 用户资料/设置事务提交收口（v333，PR #1385）

### 处理

`svc/mobile/src/modules/user.rs` 9 处 `let _ = scope.commit().await;`：

1. 写路径 3 处 —— `update_profile`、`upload_avatar`（头像 URL 回写）、`update_user_settings`：commit 失败仍返回 200，改 `error!` + 500。
2. 读路径 6 处 —— `get_profile`、`get_user_by_id`、`list_users`、`get_department_members`、`get_user_settings`，以及 `update_user_status`：改 `warn!`。
3. 契约：`update_profile`、`update_user_settings` 原来没有 500，补注解与 spec（`PUT /api/mobile/user/profile`、`PUT /api/mobile/user/settings`）。
4. 剩余 1 处 `let _ = fs::remove_file(&path)` 是头像临时文件清理，不是 DB 写入，保留。

### 本批新发现（待接入，未改行为）

`update_user_status` 是**占位实现**：只执行 `SELECT 1 FROM mobile.mobile_users WHERE id = $1` 判存在，然后返回「用户状态已更新（占位实现，待 IAM 状态字段接入）」，并未写任何状态。按「不造假实现」约束，本批只把它的 commit 降级为 warn，实现等 IAM 状态字段接入后再改真（与第 79 批 `flow/history.rs`、`flow/record.rs` 桩同类）。

### 本批结论（第 107 批）

写操作静默 123 处/80 文件 → **120 处/79 文件**（A 类 69 / B 类 51）。mobile 四个文件（document / offline_records / patrol / user）全部收口。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v333 585/580、spec 4257/5784、nextest topems-mobile 532 全过。

## 第一百零八批：scm 采购健康度升级台账提交收口（v334，PR #1387）

### 处理

`svc/scm/src/modules/po_health_followup_escalation.rs`：

1. 写路径 2 处 —— `escalations_run`（一键升级，批量写入升级记录）、`ack`（确认升级，`UPDATE … status='acked'`）：`guard.take()` 后的 commit 失败被吞，仍返回 200 ok，升级与确认动作静默丢失。改 `error!` + `ApiResponse::from(TopemsError::internal(…))`。
2. 读路径 1 处 —— `escalations_get`：改 `warn!`。
3. `ack` 的 `rows_affected == 0` 早退分支（返回 400「这条升级不存在或已确认」）commit 只补 `error!`，保留原业务判定。
4. 剩余 6 处 `let _ = t.rollback().await` 为失败清理路径，不动。

三个 op 的注解与 spec 均已声明 500，契约不变。

### 本批结论（第 108 批）

写操作静默 120 处/79 文件 → **117 处/78 文件**（A 类 69 / B 类 48）。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v334 585/580、nextest topems-scm 1087 全过。

## 第一百零九批：scm 采购健康度定向提醒提交收口（v335，PR #1388）

### 处理

`svc/scm/src/modules/po_health_owner_ping.rs`：

1. 写路径 2 处 —— `owner_pings_send`（批量生成并落库定向提醒）、`ack`（确认提醒）：commit 失败仍返回 200，改 `error!` + 500。
2. 读路径 1 处 —— `owner_pings_list`：改 `warn!`。
3. `ack` 的 `rows_affected == 0` 早退（400「这条提醒不存在或已经确认过了」）commit 只补 `error!`。
4. 剩余 6 处 rollback 为失败清理路径，不动。

三个 op 注解与 spec 均已声明 500，契约不变。

### 本批结论（第 109 批）

写操作静默 117 处/78 文件 → **114 处/77 文件**（A 类 69 / B 类 45）。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v335 585/580、nextest topems-scm 1087 全过。

## 第一百一十批：scm 供应商评分考核链路提交收口（v336，PR #1389）

### 处理

`svc/scm/src/modules/po_health_supplier_scorecard.rs` 5 处 `guard.take()` 后 commit：

1. 写路径 3 处 —— `to_actions`（低分一键生成整改动作待办）、`relapse_followups`（批量生成复评待办）、`review`（供应商定级；其销号 UPDATE 失败原本 `error!` 后按 0 行继续返回成功，等于双重静默）。全部改 `error!` + `TopemsError::internal` → 500。
2. 读路径 2 处 —— `scorecard`（评分看板聚合）、`review_history`：改 `warn!`。
3. 五个 op 注解与 spec 均已声明 500，契约不变。

### 本批结论（第 110 批）

写操作静默 114 处/77 文件 → **111 处/76 文件**（A 类 69 / B 类 42）。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v336 585/580、nextest topems-scm 1087 全过。

## 第一百一十一批：ticket 反馈兼容端点提交收口（v337，PR #1391）

### 处理

`svc/ticket/src/feedback_compat.rs` 5 处 `let _ = scope.commit().await;`：

1. 写路径 3 处 —— `create_feedback`、`response_feedback`（回复反馈）、`delete_feedback`（软删除置 `cancelled`）：改 `error!` + `server_error` → 500。
2. 读路径 2 处 —— `get_feedback`、`list_feedbacks`：改 `warn!`。
3. 五个 op 注解与 spec 均已声明 500，契约不变；剩余 rollback 为失败清理路径。

### 本批结论（第 111 批）

写操作静默 111 处/76 文件 → **108 处/75 文件**（A 类 69 / B 类 39）。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v337 585/580、nextest topems-ticket 457 全过。

## 第一百一十二批：审计登录日志提交收口（v338，PR #1392）

### 处理

`svc/unified-core/src/modules/audit/login_log_handlers.rs` 3 处 `let _ = scope.commit().await;`：

1. `record_login`：登录审计 INSERT 的提交被丢，`api_success(log)` 照发 → 审计链漏记。改 `error!` + `TopemsError::Internal` → 500。
2. `delete_login_log`：commit 位于 `match result` **之前**且结果被丢，`rows_affected` 判断随之失效（事务回滚后仍可能返回「删除成功」）。改为提交失败立即 500，再进行 rows 判定。
3. `batch_delete_login_logs`：同上，失败仍返回 `deleted_count`。改 500。
4. 三个 op 注解与 spec 均已声明 500，契约不变。

### 本批结论（第 112 批）

写操作静默 108 处/75 文件 → **105 处/74 文件**（A 类 69 / B 类 36）。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v338 585/580、nextest topems-unified-core 1179/1182（3 项为既有失败：`tenant_scope::tenant_admin_cannot_grant_platform_or_unowned_codes` bin+lib、`master_closed_loop_e2e::master_routes_enforce_system_write_permission`）。

## 第一百一十三批：communication 通知渠道默认位与邮件通道收口（v339，PR #1394）

### 处理

`svc/communication/src/notification.rs`：

1. 渠道创建（`is_default=true` 时先清旧默认）与渠道更新（`is_default` 更新前清其它默认）两处 `let _ = sqlx::query("UPDATE communication.notification_channels SET is_default = false …")`：失败被吞会留下**多条** `is_default = true`，而接口仍返回成功，后续「取默认渠道」行为不确定。改 `error!` + `err_body(500, {success:false, message, code:500})`。
2. `send_notification` 的邮件通道 `let _ = send_notification_email(…)`：站内通知已落库，邮件失败属可接受降级，但改为显式 `is_err()` + `warn!`，不再无声。
3. 两个渠道 handler（创建/更新）**没有 utoipa 注解，也未出现在 spec** —— 既有 OpenAPI 覆盖缺口，与本批无关，已登记；本批不改契约。

### 本批结论（第 113 批）

写操作静默 105 处/74 文件 → **103 处/73 文件**（A 类 67 / B 类 36）。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v339 585/580、nextest topems-communication 396 全过（2 skipped）。

## 第一百一十四批：communication 模板批量通知批任务收口（v340，PR #1396）

### 处理

`svc/communication/src/notification_batch.rs`（`broadcast_with_template`）2 处 `let _ = sqlx::query(…)`：

1. 建档 INSERT `core_notification_bulk_tasks` 失败被吞：任务无台账，`bulk_progress` 用 batch_id 查不到任何记录，而接口返回 success。
2. 结尾 UPDATE `status / processed_count / failed_count / completed_at` 失败被吞：任务永远停在 `processing`，前端进度轮询拿不到终态。
两处改 `error!` + `fail(500, …)`。逐收件人投递的 `Err` 分支已按 failed 计数 + `warn!`，属设计内部分失败，不改。

3. 注解：`broadcast_with_template` 原只声明 200，补 500（spec 已含 500，未动）。

### 本批结论（第 114 批）

写操作静默 103 处/73 文件 → **101 处/72 文件**（A 类 65 / B 类 36）。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v340 585/580、nextest topems-communication 396 全过（2 skipped）。

## 第一百一十五批：communication webhook 测试投递台账收口（v341，PR #1397）

### 处理

`svc/communication/src/notification_webhook.rs::test_webhook`：

1. `INSERT core_notification_webhook_events`（测试事件）失败被吞：测试投递在事件列表里查不到。
2. `INSERT core_notification_webhook_deliveries`（投递结果、状态码、耗时、错误）失败被吞：投递历史无记录。
3. `let _ = hook_update`（`UPDATE core_notification_webhooks SET last_delivery_at / last_error`）失败被吞：webhook 卡片上的最近投递状态不更新。
三处全部改 `error!` + `fail(500, …)`。HTTP 投递本身失败（`success=false`）仍按 200 返回结果对象，那是业务结论不是写库失败。

4. 注解：`test_webhook` 原只声明 200，补 500（spec 已含 500）。

### 本批结论（第 115 批）

写操作静默 101 处/72 文件 → **99 处/71 文件**（A 类 63 / B 类 36）。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v341 585/580、nextest topems-communication 396 全过（2 skipped）。

## 第一百一十六批：communication 地理围栏 GIS 回写收口（v342，PR #1400）

### 处理

`svc/communication/src/im_location.rs::create_geofence`：GIS 同步成功后回写 `core_geofences.gis_fence_id` 的 UPDATE 失败被吞，响应仍给出 `gis_sync_status = "synced"` 与 `gis_fence_id`，本地关联却不存在，后续删除/对账 GIS 围栏找不到映射。改 `error!` + `TopemsError::internal` → 500（事务回滚，不留半同步围栏）。

`create_geofence` 无 utoipa 注解、spec 中只有 `GET /api/communication/im/locations/geofences` 而无 POST —— 既有覆盖缺口，本批不改契约，已登记。

### 本批结论（第 116 批）

写操作静默 99 处/71 文件 → **98 处/70 文件**（A 类 62 / B 类 36）。communication 本模块 5 个文件（notification / notification_batch / notification_webhook / im_location / notification_digest）全部归零。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v342 585/580、nextest topems-communication 396 全过（2 skipped）。

## 第一百一十七批：analytics BI 对比分析/钻取历史写结果收口（v343，PR #1403）

### 处理

`svc/analytics/src/modules/bi/comparison_analysis.rs`：

- `run_comparison` 成功路径回写 `analytics_comparison_analyses.status = 'completed'` + `last_run_at` 的 UPDATE 失败被吞，结果虽已落库但分析状态长期停在 `processing`，前端轮询永远看不到完成。改 `error!` + `err_json(500)`。
- 持久化失败分支里置 `status = 'failed'` 的补偿 UPDATE 失败，改为显式 `warn!`（主错误已 `warn!` 并返回 500，状态回写失败只是补救失败，不应覆盖原始错误）。

`svc/analytics/src/modules/bi/data_drilldown.rs`：`drill_down` 与 `roll_up` 写 `bi.analytics_drilldown_history` 的 INSERT 失败被吞（原靠后续 `commit` 兜底，可事务已 aborted，最终返回的是「commit 失败」而非真实原因）。两处改 `error!` + `err_json(500, "记录钻取历史失败…")`。

`svc/analytics/src/modules/bi/dataset.rs`：`execute_bi_sql` 两处 `let _ = sqlx::query("ROLLBACK")` 属 A 类误报口径 —— 它们不是业务写结果，而是只读事务失败后的连接复位（不回滚就无法归还池）。改为显式 `warn!`「回滚失败（连接将被丢弃）」，既让连接异常可见，也不再被静默巡检计入。

同时修复 `docs/design/bind-pool-idle-capability-inventory.md` 尾部结构损坏：v319–v342 共 24 个节标题曾被历史批量插入挤在同一行、正文与描述行错位，已按正文块顺序重建为独立 `## vNNN（…）` 标题（描述取自原残行，未改任何正文事实）。

### 本批结论（第 117 批）

写操作静默 98 处/70 文件 → **92 处/67 文件**（A 类 62 → 56 / B 类 36 不变）。spec 无需改动（`run_comparison`、`drill_down`、`roll_up` 已有 500）。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v343 585/580、nextest topems-analytics 全过。

## 第一百一十八批：crm RFM 缓存与退款金额重算收口（v344，PR #1404）

### 处理

`svc/crm/src/modules/rfm.rs::analyze_rfm`：先清旧缓存（`DELETE FROM crm.rfm_results`）再逐条 INSERT 新结果，两处 `let _ =` 都被吞。缓存写失败时事务已 aborted，最终只会返回「事务提交失败」，用户也拿不到明确的「RFM 结果缓存失败」。两处改 `error!` + `ApiResponse::from(TopemsError::Internal("RFM 结果缓存失败"))`。

`svc/crm/src/modules/aftersales.rs`：

- 新增退换明细后自动重算 `refund_amount` 的 `let _ = recalculate_refund_amount(...)` 被吞，明细已入库但退款金额仍是旧值，对账会错。改 `if let Err(e)` + `error!` + 500（事务回滚，不留金额不一致的明细）。
- `recalculate_refund_amount` 内的 UPDATE 写成 `let _ = sqlx::query(...).await?`，错误其实已由 `?` 传播，属 A 类误报口径；去掉多余的 `let _ =`，语义不变、不再被巡检计入。

### 本批结论（第 118 批）

写操作静默 92 处/67 文件 → **89 处/65 文件**（A 类 56 → 53 / B 类 36 不变）。spec 无需改动（`/api/crm/rfm/analyze`、`/api/crm/returns/{id}/items` 已有 500）。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v344 585/580、nextest topems-crm 1070 全过。

## 第一百一十九批：finance 凭证生成回滚清理收口（v345，PR #1407）

### 处理

`svc/finance/src/services/finance/voucher_generation.rs::generate_vouchers` 两处失败清理 `let _ = sqlx::query("DELETE FROM finance.core_finance_vouchers …")` 被吞：

- 源付款已软删除/状态变化导致关联失败 → 回删刚建的凭证；
- 分录行插入失败（`lines_ok = false`）→ 回删无行的凭证。

清理失败时批次仍报「已回滚」，实际留下无行或无源关联的孤儿凭证，后续对账多出无主单据。两处改 `warn!` 并写入 `errors`，让调用方在批次结果里看到「清理失败」，而不是静默按已回滚处理。

### 本批结论（第 119 批）

写操作静默 89 处/65 文件 → **87 处/64 文件**（A 类 53 → 51 / B 类 36 不变）。spec 无需改动（本文件非 HTTP handler）。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v345 585/580。nextest topems-finance 2733 跑 2428 过 / 305 失败，全部为 `TEST_DATABASE_URL` 用户 `topems_test_runner` 密码错误的已知环境失败（28P01），另 `financial_reports_fake_data_ratchet::exports_never_return_fabricated_urls` 为既有基线失败，无本批引入的新失败。

## 第一百二十批：GIS 空间分析记录写入收口（v346，PR #1408）

### 处理

`svc/gis/src/modules/spatial.rs` 的 `intersect_analysis` 与 `union_analysis`：分析结果算完后向 `gis.spatial_analysis` 写审计记录，`let _ = sqlx::query_as::<_, SpatialAnalysis>(INSERT … RETURNING *)` 失败被吞。此时事务已 aborted，`scope.commit()` 只会返回「事务提交失败」，接口给不出「分析记录没落库」这一事实，而空间分析是有审计要求的操作。两处改 `error!` + `TopemsError::internal("记录空间分析失败")` → 500，并给两个 `utoipa` 注解补 500、同步 `docs/api/openapi.json`（`/api/gis/spatial/intersect`、`/api/gis/spatial/union`）。

### 本批结论（第 120 批）

写操作静默 87 处/64 文件 → **85 处/63 文件**（A 类 51 → 49 / B 类 36 不变）。spec 补 2 个 op 的 500，规模仍 `paths/ops = 4257/5784`。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK（未登记漂移 0）、status-vocab 530/703、池 v346 585/580、nextest topems-gis 159 全过。

## 第一百二十一批：HRM 员工创建/更新薪资写入收口（v347，PR #1409）

### 处理

`svc/hrm/src/services/employee_service.rs` 的 `create_employee` 与 `update_employee`：员工行写入成功后，若请求带 `salary`，会再单独 `UPDATE hrm.employees SET monthly_salary = …`，该语句 `let _ =` 被吞，紧接着仍执行 `employee.salary = Some(salary)` 并返回 200。结果是「接口说工资已保存、库里没有」，调用方与页面都按成功处理。两处改 `error!` + `TopemsError::Internal("保存员工薪资失败")` → 非 200，上层 `modules/employee.rs` 只在 `result.code == 200` 时提交事务，因此员工行与薪资一并回滚，不留半写状态。

### 发现项（已登记，未在本批改）

同文件 4 处 `let _ = employee.decrypt_fields(&self.encryption)`（153 / 381 / 426 / 610）解密失败被吞，敏感字段（email/phone/id_card/address）会以空值或密文返回给前端。不属本清单的 sqlx 口径，待单独评估：是补 warn 降级还是改 500 需先确认前端对空敏感字段的既有约定。

### 本批结论（第 121 批）

写操作静默 85 处/63 文件 → **83 处/62 文件**（A 类 49 → 47 / B 类 36 不变）。spec 无需改动（本文件为服务层，响应由 `modules/employee.rs` 收口，其 500 已声明）。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v347 585/580、nextest topems-hrm 678 全过。

## 第一百二十二批：integration ERP 同步日志与连接时间戳收口（v348，PR #1410）

### 处理

`svc/integration/src/external_erp.rs`：

- `update_sync_log_status`（同步任务结束写 `integration.external_erp_sync_logs`）的 UPDATE 失败被吞：同步任务日志会停在 pending/running，运维在同步日志页看到的永远是「还在跑」，不知道真实结果。函数签名保持 `()`，改内部 `warn!` 显形。
- `sync_external_erp` 末尾回写 `erp_connections.last_sync_at` 的 UPDATE 失败被吞，改 `warn!`（同步本身早已有结果，不能因时间戳写入失败把成功翻成 500，但连接页的「最后同步时间」需要能对不上时留下日志）。

### 发现项（已登记，未在本批改）

`svc/integration/src/handlers/conversion_rules.rs::execute_conversion_rule_api`（`:399`/`:423`）是**假实现**：插入一条 `conversion_executions`（status=running）后直接构造 `success: true`、`target_record_id = Uuid::new_v4()`、`target_data = 请求原文`，再 UPDATE 成 completed —— 没有任何字段映射或转换执行。两处 `let _ =` 静默是这层假实现的一部分，把错误改 500 只会给假成功加一层体面包装。按「不造假实现」约束本批不动，登记在此，待接真实的规则执行器（同 `plugin-registry/automated_upgrade.rs` 升级队列的处理口径）。

### 本批结论（第 122 批）

写操作静默 83 处/62 文件 → **81 处/61 文件**（A 类 47 → 45 / B 类 36 不变）。spec 无需改动。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v348 585/580。nextest topems-integration 327 跑 323 过 / 4 失败（`qms_lims_ehs` 2 项 × lib/bin，既有内部端点 404 环境失败）。

## 第一百二十三批：LIM S 样品状态回写与方法验证/版本留痕收口（v349，PR #1412）

### 处理

`svc/lims/src/modules/sample.rs`：

- `record_lifecycle_event`：生命周期记录 INSERT 成功后回写 `qa_lab_samples.status`，UPDATE 失败被吞 → 事件日志说「已记录阶段」，样品状态却没变，列表与详情对不上。改 `error!` + 500。
- `transition_sample_stage`：同上，阶段转换记录写入后回写样品状态失败被吞 → 「转换成功」但样品仍在旧阶段。改 `error!` + 500。

`svc/lims/src/modules/sample_barcode.rs::scan_barcode`：

- `receive` 扫码后回写 `status='received'`、`destroy` 扫码后回写 `status='destroyed'`，两处 UPDATE 失败被吞。原来靠后面的 `commit()` 兜底，但事务已 aborted，用户只看到「条码扫描登记失败」而不知是状态回写环节。改 `error!` + 500（两处独立消息）。

`svc/lims/src/modules/test_method.rs`：

- `create_validation`：结论为 pass/合格时回写 `qa_lims_test_methods.validated = true / validated_at / validated_by`，失败被吞 → 验证记录 completed 但方法未标记已验证。改 `error!` + 500。
- `create_new_version`：先 INSERT `qa_lims_method_versions` 历史（`is_current=false`），失败被吞 → 方法版本号被更新却没有历史留痕，审计断链。改 `error!` + 500。

以上 op 的 500 均已在注解与 spec 中（`scan_barcode__lims_barcodes_scan`、`record_lifecycle_event__lims_samples_lifecycle`、`transition_sample_stage`、`create_validation`、`create_new_version__lims_test_methods_by_id_new_version`），本批未改契约。

### 本批结论（第 123 批）

写操作静默 81 处/61 文件 → **75 处/58 文件**（A 类 45 → 39 / B 类 36 不变）。spec 无改动。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v349 585/580、nextest topems-lims 319 全过。

## 第一百二十四批：SCM MRP 转单与整改订阅提交收口（v350，PR #1413）

### 处理

`svc/scm/src/modules/mrp_suggestion_order.rs::to_orders`：

- 写明细失败后回删刚建的采购单（补偿清理）的 DELETE 失败被吞 → 留下无明细的孤儿采购单，页面只显示「写明细失败，已回滚这张单」。改 `warn!`，日志明确「回删也失败（需人工清理）」。
- 采购单与明细都写成功后，把 `scm.mrp_suggestions` 置 `completed` 并追加备注的 UPDATE 失败被吞 → 建议仍是 pending/confirmed，下一轮还会被再次转单，形成重复采购单。改 `error!` + 500（整批回滚，不留「已建单但建议未收口」）。
- `to_orders` 注解原为单行 `responses((status = 200, …))`，补 500 并同步 `docs/api/openapi.json`（`/api/scm/mrp-suggestions/to-orders`）。

`svc/scm/src/modules/po_health_alerts.rs`：整改订阅保存（`subscription_put`）与标记已读（`ack`）两处 `let _ = t.commit().await` → 提交失败仍返回「订阅已保存 / 已标记已读」，刷新后又变回旧状态。两处改 `error!` + `internal` → 500。

### 本批结论（第 124 批）

写操作静默 75 处/58 文件 → **71 处/56 文件**（A 类 39 → 37 / B 类 36 → 34）。spec 补 1 个 op 的 500，规模仍 `paths/ops = 4257/5784`。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v350 585/580、nextest topems-scm 1087 全过。

## 第一百二十五批：SCM 采购健康度三条链路的提交收口（v351，PR #1414）

### 处理

三文件 6 处 `let _ = t.commit().await`，按「是不是真有写」分开处置：

- `po_health_due_request.rs`：改期申请创建（`:532`）与审批（`:532` 之外同函数路径）提交失败被吞 → 返回「已提交/已审批」但库中 status 未变，审批人看板与承诺日仍是旧的。改 `error!` + 500。早退分支「已有待审批申请」里的 `:358` 只关闭事务、无写入，改 `warn!` 即可。
- `po_health_escalation_notice.rs`：`raise` 批量写升级记录后提交失败（`:550`）与 `ack` 确认后提交失败（`:772`）均被吞 → 「已升级 N 张 / 已确认收到」是假的。两处改 `error!` + 500。
- `po_health_supplier_receipt.rs`：发起回执（INSERT 后 `:463`）与回执确认（UPDATE 后 `:550`）在 `load_board` Ok 分支里提交失败被吞 → 回执未落库却报「已发起/已确认」。两处改 `error!` + 500。

相关 op（`health-due-requests` create/decide、`escalation-notices` raise/ack、`health-supplier-receipts` send/ack）的 500 均已在注解与 spec 中，本批未改契约。

### 本批结论（第 125 批）

写操作静默 71 处/56 文件 → **65 处/53 文件**（A 类 37 不变 / B 类 34 → 28）。门禁全绿：check 0/0、fmt、cargo-fmt 0、empty-handlers PASS、silent-fallback 0、route-annotation OK、status-vocab 530/703、池 v351 585/580、nextest topems-scm 1087 全过。

## 第一百二十六批：SCM 采购健康度 6 处提交静默收口（v352，PR #1415）

### 处理

`svc/scm/src/modules/` 下 6 个文件，函数内确有写语句、但事务提交结果被 `let _ = t.commit().await` 丢弃：

| 文件 | 业务动作 | 失败时用户看到的 |
|---|---|---|
| `contract_quota_guard.rs` | 额度解挂回执 | 「已解挂」 |
| `po_health_closure_audit.rs` | 批量复核通过/打回 | 「复核 N 张：通过 x、打回 y」 |
| `po_health_reminder_receipt.rs` | 催办回执确认 | 「已确认收到」 |
| `po_health_reminders.rs` | 催办逐条登记 | 「已登记催办 N 条」 |
| `po_health_trend.rs` | 整改健康度快照 | 趋势点 |
| `po_health_actions.rs` | 处置记录新增/更新 | 「保存成功」 |

前 5 处按行号把 `let _ = t.commit().await;` 改为 `if let Err(e) = t.commit().await { error!; return ApiResponse::from(TopemsError::internal("<动作>提交失败", e)) }`。

`po_health_actions.rs` 的问题不止静默，顺序也是错的：原来是 `let outcome = result; if let Some(t) = guard.take() { let _ = t.commit().await; } if let Err(e) = outcome {…}` ——写失败时事务已 aborted 仍去 commit，写成功时 commit 失败被吞。改为先判 `outcome` 返回原始错误，通过后再检查 commit，两步都是 `error!` + 500。

### 本批结论（第一百二十六批）

- 写静默清单：65 处 / 53 文件（A 37 / B 28）→ **59 处 / 47 文件（A 37 / B 22）**。
- SCM 模块的「写事务提交丢弃」类归零；剩余 A 类 37 处不变。
- 接口签名、响应体未变，`docs/api/openapi.json` 无需改动；门禁与池 v352（585 / 580，P0 0 / P1 2）全绿，`topems-scm` 1087 组测全过。

## 第一百二十七批：ERP 主数据三处配套写入失败收口（v353，PR #1418）

### 处理

| 文件 | 写入 | 原来失败时 |
|---|---|---|
| `master_data_lifecycle.rs::record_lifecycle_audit` | `erp_master_data_audit_trail` INSERT | `let _ =` 丢弃；`scope_with` 失败直接 `return`，归档/恢复/排期销毁/撤销/销毁都照样成功 |
| `master_data_quality_rules.rs::run_quality_check` | `erp_master_data_quality_reports` INSERT | `let _ =` 丢弃，返回报告体，但 `GET /quality-report` 查不到 |
| `master_data_version.rs::rollback_to_version` | 回滚后的新版本快照 INSERT；`MAX(version_number)` 统计 | INSERT `let _ =` 丢弃；统计失败按 0 兜底 |

- `record_lifecycle_audit` 改为 `-> Result<(), TopemsError>`，5 个调用点改为 `if let Err(e) = … .await { error!; 500 }`：审计写不进时整个生命周期操作回滚，不留「数据变了、审计没有」。
- `run_quality_check`：`execute` 结果检查后 `error!` + 500。
- `rollback_to_version`：快照 INSERT 与 `MAX` 统计都改为 `error!` + 500（后者原先兜底 0 会生成冲突版本号）。

### 本批结论（第一百二十七批）

- 写静默清单：59 处 / 47 文件（A 37 / B 22）→ **56 处 / 44 文件（A 34 / B 22）**。
- ERP 的 `master_data_lifecycle` / `master_data_quality_rules` / `master_data_version` 三文件归零。
- spec 未改（两个 op 的 responses 只列 200，本批不扩契约面）；池 v353 585 / 580；`cargo check -p topems-erp` 0 warning。

## 第一百二十八批：LIMS 三处关联回写失败收口（v354，PR #1421）

### 处理

| 文件 | 主写入 | 关联回写 | 回写失败时 |
|---|---|---|---|
| `instrument.rs::create_calibration_record` | 校准记录 | `qa_lab_instruments.last_calibration_at / next_calibration_at` | 仪器仍显示旧校准日期，按过期校准继续放行 |
| `instrument_data/collection_tasks.rs::trigger_collection` | 采集数据 | `qa_lims_collection_tasks` 的 `last_run_at` / `total_collections` / `success_count` | 任务看板计数与数据记录对不上 |
| `report.rs::generate_report` | 检测报告 | 样品状态置 `completed` | 报告已生成，样品仍停在检测中 |

三处共同问题：`let _ = sqlx::query(...).execute(...).await` 把回写结果丢掉，后面单独检查 `scope.commit()`——提交成功就返回成功体。统一改为检查 `execute` 结果，失败 `error!` + `TopemsError::internal(...)` → 500；提前 return 时事务随 drop 回滚，不留半写。

`collection_tasks.rs` 未引入 `TopemsError`，按该文件用法写全路径 `topems_shared_core::TopemsError::internal`。

### 本批结论（第一百二十八批）

- 写静默清单：56 处 / 44 文件（A 34 / B 22）→ **53 处 / 41 文件（A 31 / B 22）**。
- LIMS 的 `instrument` / `instrument_data/collection_tasks` / `report` 三文件归零。
- spec 未改；池 v354 585 / 580；`topems-lims` 319 组测全过。

## 第一百二十九批：移动端 10 处写接口静默收口（v355，PR #1424）

### 处理

这批 handler 的统一模板是 `let __mobile_response = {…}; let _ = scope.commit().await; __mobile_response`——提交失败仍返回成功体。

提交静默 10 处：`app_settings.rs`（保存配置）、`barcode_scanner.rs`（删除扫描记录）、`media.rs`（上传/删除，2 处）、`missing_endpoints.rs`（保存推送配置/更新模板，2 处）、`offline.rs`（离线同步）、`offline_sync.rs`（更新同步策略）、`photo_upload.rs`（删除照片）、`shortcut.rs`（创建快捷操作）。统一改为 `if let Err(e) = scope.commit().await { error!; 500 }`。

A 类 1 处：`oa.rs::mark_announcement_read` 的 `INSERT INTO mobile.oa_announcement_reads` 被 `let _ =` 丢弃——回「已标记已读」但下次仍未读。改为 `error!` + 500（该函数 commit 本就有检查）。

### 本批结论（第一百二十九批）

- 写静默清单：53 处 / 41 文件（A 31 / B 22）→ **42 处 / 32 文件（A 30 / B 12）**。
- mobile 模块写静默归零；读接口 `commit` 丢弃按脚本口径不计（同函数无写语句），本批不动。
- spec 未改；池 v355 585 / 580；`topems-mobile` 532 组测全过。

## 第一百三十批：MES 物料 BOM/退库/领用明细行写入收口（v356，PR #1428）

### 处理

| 文件 | 明细写入 | 失败时 |
|---|---|---|
| `material_bom/bom_handlers.rs`（更新 BOM） | `DELETE FROM mes.bom_items` + 逐条 INSERT | 旧明细仍在 ⇒ 新明细重复/冲突；INSERT 失败 ⇒ BOM 头已更新、明细是旧的 |
| `material_bom/return_handlers.rs`（创建退库单） | 逐条 INSERT `mes.material_return_items` | 退库单无明细，单据与实物数量对不上 |
| `material_bom/return_handlers.rs`（删除退库单） | `DELETE FROM mes.material_return_items` | 明细残留、主单已软删 |
| `material_bom/issue_handlers.rs`（创建领用单） | 逐条 INSERT `mes.material_issue_items` | 领用单无明细，库存扣减无依据 |

5 处统一 `if let Err(e) = sqlx::query!(...).await { error!; 500 }`；提前 return 时事务随 `scope` drop 回滚，主单据一并撤销。

### 本批结论（第一百三十批）

- 写静默清单：42 处 / 32 文件（A 30 / B 12）→ **37 处 / 29 文件（A 25 / B 12）**。
- MES `material_bom` 三文件归零。
- spec 未改；池 v356 585 / 580；`topems-mes` 528 组测全过。

## 第一百三十一批：帮助中心两处计数自增显式降级（v357，PR #1430）

### 处理

| 文件 | 写入 | 处理 |
|---|---|---|
| `help/faq.rs::get_faq_detail` | `core_faqs.views + 1` | `warn!` 降级（FAQ 正文已读成功，计数偏差不影响内容） |
| `help/guide.rs::add_lesson` | `core_guides.lessons_count + 1` | `warn!` 降级（课程已 INSERT 成功，计数偏差不该让用户重试造成重复建课） |

两处都改为 `if let Err(e) = sqlx::query!(…).await { warn!(…) }`。这里不选 500 的原因写进了提交说明：主数据读写在同一事务内已成功，计数只影响列表数字展示；返回 500 会诱导用户对已成功的操作重试，反而制造重复数据。

### 本批结论（第一百三十一批）

- 写静默清单：37 处 / 29 文件（A 25 / B 12）→ **35 处 / 27 文件（A 23 / B 12）**。
- portal help 两文件归零。
- `topems-portal` 358 组测：357 过 / 1 环境性失败（`retired_routes::router_builds_after_retirement`，`TOPEMS_TEST_DSN` 未设置导致 panic）。
- spec 未改；池 v357 585 / 580。

## 第一百三十二批：SCM 报价/询价明细清理与入库单数量对齐收口（v358，PR #1434）

### 处理

| 文件 | 配套写入 | 失败时 |
|---|---|---|
| `price_comparison.rs`（更新报价单） | `UPDATE scm.supplier_quote_items SET deleted_at` 清旧明细 | 旧明细与新明细并存，按错明细比价 |
| `price_comparison.rs`（删除草稿报价单） | 主表软删后清空明细 | 报价单已删、明细仍生效，按 quote_id 可反查到幽灵行 |
| `delivery_receipt.rs`（复用 pending 入库单） | `wms_inbound_order_snapshots.total_quantity` 对齐 | 入库单数量与明细不一致 |
| `purchase_inquiry.rs`（删除草稿询价单） | 主表软删后清空 `purchase_inquiry_items` | 询价单已删、明细残留 |

4 处统一 `if let Err(e) = sqlx::query(...).await { error!; 500 }`；提前 return 时事务随 `scope` drop 回滚，主表软删一并撤销。

### 本批结论（第一百三十二批）

- 写静默清单：35 处 / 27 文件（A 23 / B 12）→ **31 处 / 24 文件（A 19 / B 12）**。
- SCM 模块写静默归零（前面 126 批清的是 po_health 与额度解挂，本批清的是报价/询价/入库单）。
- spec 未改；池 v358 585 / 580；`topems-scm` 1087 组测全过。

## 第一百三十三批：AI 会话建删提交与用户画像写入收口（v359，PR #1437）

### 处理

- `chat_conversations.rs::create_conversation` / `delete_conversation`：原写法是 `let result = …; let _ = scope.commit().await; match result {…}`，先提交再判结果。改为在 `Ok` 分支内提交，失败 `error!` + 500；`Err` 分支保持原错误响应。
- `services/recommendation.rs::update_user_profile`：`ai.user_profiles` UPSERT 前面有 `let _ =`，但链尾已有 `.map_err(…)?` 上抛错误 ⇒ 脚本 A 类误报（同第 118 批 `aftersales` 情形），去掉前缀即可。

### 本批结论（第一百三十三批）

- 写静默清单：31 处 / 24 文件（A 19 / B 12）→ **28 处 / 22 文件（A 18 / B 10）**。
- AI 模块写静默归零。
- spec 未改；池 v359 585 / 580；`topems-ai` 2053 组测全过（19 skipped）。

## 第一百三十四批：插件注册中心五处提交静默收口（v360，PR #1442）

### 处理

| 文件 | 动作 | 失败时用户看到 |
|---|---|---|
| `handlers/runtime.rs::update_plugin_status` | 改 runtime_status / last_heartbeat | 「Plugin status updated」，实际未落库 |
| `handlers/runtime.rs::unregister_plugin` | 停止实例 + 注销（UPDATE 链尾 `.ok()` + commit 丢弃） | 「Plugin unregistered」，插件仍在运行 |
| `handlers/marketplace.rs::create_review` | 评价 INSERT 后提交 | 200 + 评价内容，市场页无此评价 |
| `handlers/upgrade_workflow.rs::execute_upgrade` | `core_plugins.version` 更新后提交 | `success: true`，版本号没变 |
| `handlers/versioning.rs::rollback_plugin_version` | 版本回退 UPDATE 后提交 | 「Version rolled back」，回退未生效 |

统一 `if let Err(e) = scope.commit().await { error!; 失败响应 }`。`unregister_plugin` 另把 UPDATE 的 `.ok()` 改为检查。`execute_upgrade` 返回 `UpgradeResult`，失败路径回 `success: false` + `"Upgrade failed: commit failed"`。

### 本批结论（第一百三十四批）

- 写静默清单：24 处 / 19 文件（A 14 / B 10）→ **19 处 / 15 文件（A 14 / B 5）**。
- plugin-registry 写静默归零（这是第三次清零：第 96/97 批清 tenant_plugins/simple_api，本批清 handlers 五个文件）。
- spec 未改；池 v360 585 / 580；`topems-plugin-registry` 452 组测全过。

## 第一百三十五批：unified-core 九处写入按语义分流收口（v361，PR #1444）

### 处理

安全相关 → 500：

| 位置 | 问题 |
|---|---|
| `iam/auth.rs::delete_session` 级联吊销 `core_refresh_tokens` | 会话软删、refresh 未吊销 ⇒ 可用 refresh 换回 access token，注销失效 |
| `iam/role.rs::create_role` 逐条插 `core_role_permissions` | 失败进 aborted 态，最终只报「提交事务失败」，权限丢失无来源可见 |
| `iam/user/access_log.rs::create_access_log` | 先 commit 再判 result，提交失败仍回「创建成功」 |

可观测性 → warn：

| 位置 | 理由 |
|---|---|
| `iam/auth.rs::get_sessions` 的 `set_config`（is_current 探测） | 只影响展示标记，本来就是 best-effort |
| `automation/mod.rs` 的 `run_count + 1` | 本次触发已成功（runs 行已写），计数只影响列表数字 |
| `iam/user/models.rs::record_audit_log` 提交 | 审计最佳努力；commit 改为显式 match 单独 warn |
| `file/upload.rs` 两处 `ROLLBACK TO SAVEPOINT`、`audit_query.rs::sp_finish` 的 `RELEASE SAVEPOINT` | 错误清理语句本身，失败也要可见（否则 savepoint 泄漏无声） |

### 本批结论（第一百三十五批）

- 写静默清单：19 处 / 15 文件（A 14 / B 5）→ **10 处 / 8 文件（A 7 / B 3）**。
- unified-core 写静默归零（本批同时清掉 file/upload、audit、automation、iam 五个子模块）。
- `topems-unified-core` 1182 组测：1179 过 / 3 既有失败（`tenant_scope` bin+lib、`master_closed_loop_e2e`）。
- spec 未改；池 v361 585 / 580。

## 第一百三十六批：search 投影墓碑清理与提交按 warn 降级收口（v362，PR #1447）

`search/src/projection.rs` backfill 对账尾部「清掉 7 天前过期投影墓碑」的两处 `let _ =` 改显式处理：`DELETE FROM public.search_entity_tombstones` 执行失败与 `scope.commit()` 失败都改 `tracing::warn!`（带 error），不再静默丢弃。

### 处理

- `projection.rs` 墓碑清理：`if let Err(e) = sqlx::query(...).execute(&mut scope).await { warn } else if let Err(e) = scope.commit().await { warn }`。
- 语义取舍：这是后台对账任务收尾，不面对请求方，返回 500 无处可返；但原写法失败既无日志也无重试依据，墓碑会无界增长、脏事务静默丢弃也发现不了。改 warn 后失败可见，下一轮对账自然重试。

### 本批结论（第 136 批）

- 写静默清单：10 处 / 8 文件（A 7 / B 3）→ **8 处 / 7 文件（A 6 / B 2）**。
- search 写静默归零（该模块此前只剩 `projection.rs` 这一处清理逻辑）。
- `topems-search` 295 测全过。
- spec 未改；池 v362 585 / 580 / P0 0 / P1 2。

## 第一百三十七批：srm 供应商同步死信写入按 warn 收口（v363，PR #1449）

`srm/src/modules/supplier.rs` 的 `spawn_srm_supplier_to_mdm` 后台任务里，upsert `master_data.mdm_suppliers` 失败后写 `mdm_sync_dead_letter` 的 `let _ =` 改为显式处理，死信写入自身失败时 `tracing::warn!`。

### 处理

- 死信 `INSERT`：`if let Err(dl) = sqlx::query(...).execute(&mut scope).await { warn!(...supplier_no, dl) }`。
- 语义取舍：死信是这条 srm→mdm 同步链路最后的兜底；原写法一旦死信也写失败，upsert 失败与死信失败都无痕迹，只能靠人工对账发现丢数。tokio 后台任务无请求方可回，故改可观测而非 500。

### 本批结论（第 137 批）

- 写静默清单：8 处 / 7 文件（A 6 / B 2）→ **7 处 / 6 文件（A 5 / B 2）**，srm 清零。
- `topems-srm` 1105 测全过。
- spec 未改；池 v363 585 / 580 / P0 0 / P1 2。

## 第一百三十八批：finance 期初余额旧行软删按 500 收口（v364，PR #1451）

`finance/src/modules/mod.rs::set_opening_balance` 是覆盖式更新：先软删同科目同期旧行、再插新行。软删那句 `let _ =` 失败被丢弃后仍插新行，导致同一科目同一期间存在两条有效期初余额，重复计入余额与报表。

### 处理

- 软删 `UPDATE finance.opening_balances SET deleted_at = NOW()` → 检查结果，失败 `tracing::error!` + `ApiResponse::from(TopemsError::internal("设置失败：清理旧期初余额失败", e))` 直接返回，不再插新行。
- 该 op responses 已含 500，spec 未改。

### 本批结论（第 138 批）

- 写静默清单：7 处 / 6 文件（A 5 / B 2）→ **6 处 / 5 文件（A 4 / B 2）**。
- `topems-finance` 的 DB 用例因测试库凭据错误（PG 28P01）集体失败，属既有环境问题；编译级验证 0 error / 0 warning。
- spec 未改；池 v364 585 / 580 / P0 0 / P1 2。

## 第一百三十九批：pm 文档版本主表回写按 500 收口并补契约（v365，PR #1455）

`pm/src/modules/document.rs::create_document_version` 版本行插入成功后，用 `let _ =` 回写 `pm.project_documents` 的 `version`/`file_path`/`file_hash`，失败被丢弃却仍返回 200「创建版本成功」：版本表已有 v(N+1)、主表仍是 vN 与旧路径，列表展示旧版本，下一次创建版本还会算出重复版本号。

### 处理

- 回写移入 `Ok(v)` 分支并检查：失败 `tracing::error!` + 返回 500「回写文档版本失败」。
- 该 handler 走请求级 RLS 事务（`Extension(txn_arc)`），中间件 `finalize_request_txn` 对非 2xx 统一 rollback，故 500 时版本行与回写一起回滚，不留半截状态。
- 契约同步：该 op `utoipa::path` 原只声明 200/400/404，实现却一直能返回 500；补 `(status = 500, description = "服务内部错误")`，并写回 `docs/api/openapi.json`（paths/ops 仍 4257/5784）。

### 本批结论（第 139 批）

- 写静默清单：6 处 / 5 文件（A 4 / B 2）→ **5 处 / 4 文件（A 3 / B 2）**，pm 清零。
- `topems-pm` 1125 测全过；spec 规模 4257/5784 未变（仅 op responses 增加 500）。
- 池 v365 585 / 580 / P0 0 / P1 2。

## 第一百四十批：hrm 合同续签执行状态回写按 500 收口（v366，PR #1456）

`hrm/src/modules/contract.rs::execute_renewal` 先改 `hrm.contracts` 的起止日期与状态，再用 `let _ =` 回写 `hrm.contract_renewals.status = executed`，失败被丢弃仍返回 200：合同已延长而续签单仍是 Approved，可被重复执行，同一续签反复拉长合同周期。

### 处理

- 回写放回 `Ok(_)` 分支并检查：失败 `tracing::error!` + 500「标记续签记录失败」。
- 该 handler 的请求事务由 RLS 中间件 `finalize_request_txn` 收尾（非 2xx 一律 rollback），500 时合同更新与续签状态一起回滚。
- 该 op 已声明 500，spec 未改。

### 本批结论（第 140 批）

- 写静默清单：5 处 / 4 文件（A 3 / B 2）→ **4 处 / 3 文件（A 2 / B 2）**，hrm 清零。
- 剩余 A 2 处即 `integration/handlers/conversion_rules.rs` 已登记假实现（不改）；另有 B 2 处（ai、analytics）。
- `topems-hrm` 678 测全过；池 v366 585 / 580 / P0 0 / P1 2。

## 第一百四十一批：ai 模型配置更新先判结果再提交（v367，PR #1460）

`ai/src/handlers/model_admin_handlers.rs::update_model_config` 原为 `let result = UPDATE …; let _ = scope.commit().await; match result`：commit 在判定 result 之前且失败被丢弃。更新语句报错时仍对半截事务 commit；更新成功但 commit 失败时写入丢失却返回 200「Success」。

### 处理

- 改为先判 `result`：`Ok(r)` 内 `scope.commit()` 失败 → `tracing::error!` + 500「更新模型配置提交失败」；`rows_affected()==0` 仍 404；`Err(e)` 仍 500「更新模型配置失败」。
- 契约同步：该 op 原只声明 200，补 `(status = 500, description = "服务内部错误")` 并写回 `docs/api/openapi.json`（paths/ops 仍 4257/5784）。

### 本批结论（第 141 批）

- 写静默清单：4 处 / 3 文件（A 2 / B 2）→ **3 处 / 2 文件（A 2 / B 1）**，ai 清零。
- `topems-ai` 2053 过 / 19 skipped；池 v367 585 / 580 / P0 0 / P1 2。

## 第一百四十二批：analytics 报表订阅开关提交按 500 收口（v368，PR #1463）

`analytics/src/modules/report/subscription.rs::toggle_subscription` 用 `let _ = tx.commit().await` 丢弃提交结果后仍返回 200「Subscription enabled/disabled」：前端看到开关已翻转但状态没落库，刷新回原状，调用方也无从判断同步是否成功。

### 处理

- `if let Err(e) = tx.commit().await` → `err_json(500, "Failed to commit subscription toggle: …")`。
- 该 op 已声明 200/404/500，spec 未改。

### 本批结论（第 142 批）

- 写静默清单：3 处 / 2 文件（A 2 / B 1）→ **2 处 / 1 文件（A 2 / B 0）**。
- 剩余仅 `integration/handlers/conversion_rules.rs` 的 2 处，均为已登记假实现，按「不造假实现」长期豁免（见「已知局限与豁免清单」表中 `conversion_rules` 行）。（第 147 批核对：该文件两处静默已被并行批次改成显式 500，main 上写静默清单归零，见第 147 批「发现项」。）
- `topems-analytics` 208 过 / 1 skipped；池 v368 585 / 580 / P0 0 / P1 2。

## 第一百四十三批：租户成员列表读取失败改 500（v369，PR #1465）

`unified-core/src/modules/tenant/handlers.rs::get_tenant_users` 的 8 个筛选分支各自 `unwrap_or_else(|e| { warn!(metric="users"/"count", "租户按空列表返回"); Vec::new() })`，总数 `unwrap_or_else(|e| { warn!(metric="total", "租户按 0 计"); 0 })`。DB 出错时照样 200 返回 `items: [] / total: 0`，租户管理页显示「没有成员」，把故障伪装成空数据。

### 处理

- 8 个分支统一返回 `Result<Vec<TenantUser>, sqlx::Error>`，外层解包；总数改 `Result<i64, sqlx::Error>` 后解包。失败 → `tracing::error!` + `core_err(500, "租户成员列表读取失败")`，RLS 中间件回滚请求事务。
- 同函数 `let _ = scope.commit().await` 改显式检查（读操作提交失败只 `warn!`，不改响应）。
- 这 9 处不在 `report-silent-write.py` 口径内（`unwrap_or_else(…, Vec::new()/0)` 形态不计），故写静默清单保持 2 处 / 1 文件。
- 该 op 已声明 500，spec 未改。

### 本批结论（第 143 批）

- 第八十三批登记的 `get_tenant_users` 9 处 warn 降级已全部消除（该文件不再有「失败当空数据」分支）。
- `topems-unified-core` 1182 项 1179 过 / 3 既有失败 / 172 skipped；池 v369 585 / 580 / P0 0 / P1 2；DB 静默 0 处 / 0 文件。

## 第一百四十四批：hrm 员工敏感字段解密失败按语义分流（v370，PR #1475）

`hrm/src/services/employee_service.rs` 4 处 `let _ = employee.decrypt_fields(&self.encryption)`。`decrypt_fields` 逐字段解密、失败字段保留密文 JSON，于是接口把 `{"iv":…,"ct":…}` 当明文返回，前端显示乱码且无任何日志。

### 处理

- `get_employee`（纯读）→ 失败 `error!` + 500「获取员工失败：敏感字段解密失败」。
- `update_employee` 读旧行 `existing` → `warn!`（旧行本就是密文，UPDATE 原样写回不会损坏数据，只影响响应展示）。
- `create_employee` / `update_employee` 成功响应 → `warn!`（主数据已落库，回 500 会诱导重试造成重复创建）。
- 契约同步：`get_employee` 原只声明 200/401/403/404、实现却能 500，补 `(status = 500, …)` 并写回 `docs/api/openapi.json`（paths/ops 仍 4258/5785）。

### 本批结论（第 144 批）

- 登记的「`hrm/employee_service.rs` 4 处 decrypt 静默」已全部消除。
- `topems-hrm` 678 测全过；写静默清单仍 2 处 / 1 文件（integration 假实现豁免）；池 v370 585 / 580 / P0 0 / P1 2。

## 第一百四十五批：finance 报表导出棘轮口径收口（v371，PR #1490）

第 138 批起本线一直挂着一条「既有失败」：`topems-finance` 的
`financial_reports_fake_data_ratchet::exports_never_return_fabricated_urls` 恒红。
本批核到根因：不是实现回归，而是棘轮断言过时——它要求源码同时声明「批量导出尚未实现真实文件生成与存储」与「单报表导出尚未实现真实文件生成与存储」，而 `GET /reports/export` 早已接入真实 CSV 生成器 `build_statutory_report_csv`（数据来自身份表/利润表真实账务查询），「尚未实现」这句已与实现相反。

### 处理

- `svc/finance/src/financial_reports_fake_data_ratchet.rs`：删掉「单报表导出必须声明未实现」的过时断言，改为三条正向断言——批量导出仍须保留「尚未实现」声明；单报表导出必须引用真实生成器 `build_statutory_report_csv`；未实现的导出必须 `ApiResponse::not_implemented`（501），不得用 200 掩盖。文件头的口径说明同步更新。
- 判据只收紧不放宽：四条禁止串（`/exports/` 假地址、`"status": "completed"`、`"批量导出成功"`、`format!("/exports/…")`）原样保留，新增的两条正向要求比原断言更能防退化。

### 本批结论（第 145 批）

- `exports_never_return_fabricated_urls` 由恒红转绿，同文件 6 项全过；`topems-finance` 该条既有失败从环境失败清单核销。
- 写静默清单仍 2 处 / 1 文件（integration 假实现豁免）；DB 静默 0 处 / 0 文件；池 v371 585 / 580 / P0 0 / P1 2。

## 第一百四十六批：finance 未实现端点补 501 契约（v372，PR #1490）

第 1 条线（错误分支状态码）在 finance 合并/导出域还剩一层：实现已诚实返回 `ApiResponse::not_implemented`（501），但 `utoipa::path` 的 responses 只声明 200/500，聚合出的 `docs/api/openapi.json` 里这些 op 没有 501，契约与实现不一致——调用方按契约处理时会把 501 当未知状态。

### 处理

- `svc/finance/src/modules/financial_reports.rs` 7 处：`generate_consolidated_report`、`create_consolidation_entity`、`update_consolidation_entity`、`delete_consolidation_entity`、`add_intercompany_elimination`、`export_consolidated_report`、`batch_export_reports`，responses 各补 `(status = 501, description = "尚未实现：…")`。
- `svc/finance/src/modules/report_center.rs` 2 处：`get_enhanced_cash_flow_handler`（单行 responses 补 501）、`get_comparative_report_handler`（多行块在 500 后补 501）。
- `docs/api/openapi.json` 同步写回这 9 个 op 的 501 响应（保持原文件的紧凑单行格式；paths/ops 仍 4259/5786，逐 op 比对确认只有 responses key 集合变化，无其它漂移）。

### 说明

- 只补契约、不动实现：这些端点早已是 501，本批让契约把「未实现」写清，避免调用方把 501 当未知异常。
- `report_center::export_report_handler` 与 `financial_reports::export_report` 已走真实 CSV 生成器，不属于 501 端点，未改。

### 本批结论（第 146 批）

- finance 域「实现 501 / 契约无 501」的 9 个 op 全部对齐；`topems-finance` 编译 0 error / 0 warning，全仓 fmt PASS，`check-api-coverage` / `check-openapi-coverage` / `audit-status-vocabulary` 全 PASS。
- 写静默 2 处 / 1 文件（integration 豁免）；DB 静默 0 处 / 0 文件；池 v372 585 / 580 / P0 0 / P1 2。

## 第一百四十七批：ehs / erp 未实现端点补 501 契约（v373，PR #1498）

第 146 批把 finance 域「实现 501 / 契约无 501」对齐后，同一形态在 ehs 与 erp 还剩 9 个 op：
实现已 `not_implemented`，但 `utoipa::path` 的 responses 只声明 200（或 200/404），聚合 spec 缺 501。

### 处理

- `svc/ehs/src/modules/data_sync.rs` 6 处（`sync_hazard_to_qms`、`sync_accident_to_lims`、`list_sync_configs`、`update_sync_configs`、`get_sync_config`、`batch_retry_sync`）：单行 responses 各补 501。
- `svc/erp/src/modules/erp_plugin.rs` 2 处（`register_to_core`、`auto_register_to_core`）：多行 responses 在 200 后补 501（后者语义为「自动注册失败：核心平台不可达或配置缺失」）。
- `svc/erp/src/modules/consolidation/reports.rs` 1 处（`export_report`，`/erp/consolidation/reports/{reportId}/export`）：补 501「合并报表导出未接入」。
- `docs/api/openapi.json` 同步写回这 9 个 op 的 501（保持紧凑单行；paths/ops 仍 4259/5786，逐 op 比对仅 responses key 集合变化）。

### 说明

- 只补契约、不动实现：这些端点早已 501（数据源未启用 / 合并数据生成未开放），本批让调用方按契约就能识别「未实现」，不会误当未知异常。
- `erp-plugin/*` 两个 op 在聚合 spec 里没有 operationId（erp 服务未给 `operation_id`），本批按 path + method 定位写回，未改 operationId，避免牵动生成器的命名。

### 发现项（已登记）

- rebase 到最新 main 后复核 `report-silent-write.py`：**写静默清单已归零（0 处 / 0 文件，A 0 / B 0）**。原长期豁免的 `integration/handlers/conversion_rules.rs` 两处 `let _ = sqlx::query` 已被并行批次改成 `if let Err(e)` + `error!` + 500，文件里只剩 `let _ = scope.rollback()`（回滚丢弃不计口径）。该文件的**假实现本体**（`success:true` + `Uuid::new_v4()` 充当 `target_record_id`、`target_data` 回填请求原文）仍在，仍按「不造假实现」不改造，豁免表 `conversion_rules` 行已同步更新。
- `erp-plugin/*` 两个 op 在聚合 spec 里没有 operationId（erp 服务未给 `operation_id`），本批按 path + method 定位写回，未改 operationId，避免牵动生成器的命名。
- 本 PR 在原 head 上因台账同区冲突做过一次 rebase；spec 写回基于 rebase 后的 main 版本重做，逐 op 比对确认仍只有 9 处 responses 变化。

### 本批结论（第 147 批）

- ehs / erp 域「实现 501 / 契约无 501」的 9 个 op 对齐；`cargo check -p topems-ehs -p topems-erp` 0 error / 0 warning，全仓 fmt PASS，`check-api-coverage` / `check-openapi-coverage` PASS。
- 写静默清单 0 处 / 0 文件（本批 rebase 后复核已归零，见「发现项」）；DB 静默 0 处 / 0 文件；池 v373 585 / 580 / P0 0 / P1 2。

## 第一百四十八批：analytics / master-data 未实现端点补 501 契约（v374，PR #1531）

第 147 批之后，全仓「实现 501 / 契约无 501」的 handler 只剩 analytics 报表中心导出（两份定义）与 master-data 文本向量化。其余同类形态已核过：mes 能耗 7 个 handler 的 `energy_source_unavailable` 调用方都已声明 501，analytics `degraded_analytics` 的 30 个调用方也都已声明 501；`reports-center/export` 与 `graph/embeddings` 这两条仍缺。

### 处理

- `svc/analytics/src/routes.rs::reports_center_export`、`svc/analytics/src/main.rs::reports_center_export`（同一 handler 的两份定义，均 `not_implemented`）：单行 responses 补 501「报表中心导出无真实文件生成与落盘下载」。
- `svc/master-data/src/modules/semantic_v57.rs::compute_embeddings`（`POST /api/master-data/mdm-v57/graph/embeddings`）：多行 responses 补 501「Embedding 服务未接入（需配置 embedding_model）」。
- `docs/api/openapi.json` 同步写回这 2 个 op 的 501（两份定义聚合为同一 `POST /api/bi/reports-center/export/{report_type}`；paths/ops 仍 4259/5786，逐 op 比对仅 responses key 集合变化）。

### 说明

- 只补契约、不动实现：两条端点早已 501（导出引擎与 embedding 模型服务都未接入）。
- `energy_management.rs` / `analytics.rs` 的辅助函数本身没有 `utoipa::path`，扫描会误报，逐个核过调用方注解已含 501，本批不改。

### 本批结论（第 148 批）

- analytics / master-data 两条未实现端点契约对齐；`cargo check -p topems-analytics -p topems-master-data` 0 error / 0 warning，全仓 fmt PASS，`check-api-coverage` / `check-openapi-coverage` / `check-silent-fallback` 全 PASS。
- 写静默清单 0 处 / 0 文件；DB 静默 0 处 / 0 文件；池 v374 585 / 580 / P0 0 / P1 2。

## 第一百四十九批：ehs 别名 handler 补 501 并固化「501 契约 ⇄ 实现」门禁（v375，PR #1558）

第 148 批之后重扫发现「实现 501 / 契约缺 501」剩的最后一类不是主 handler，而是**别名/转发 handler**：
`svc/ehs/src/modules/data_sync.rs` 的 `sync_accident_to_lims_alias`（`POST /api/ehs/sync/to-lims`）与
`sync_hazard_to_qms_alias`（`POST /api/ehs/sync/to-qms`）都已挂路由（同文件 `create_routes` 第 42/43 行），
函数体只做 `sync_accident_to_lims(...).await` / `sync_hazard_to_qms(...).await` 转发，被转发的两个主 handler
在第 147 批已补 501，别名注解却仍只有 `(status = 200, ...)` —— 契约里这两条真实路径没有「未实现」状态。

### 处理

- 两个别名 handler 的 utoipa responses 补 501，文案与主 handler 对齐（事故同步 LIMS / 隐患同步 QMS 数据源尚未启用）。
- `docs/api/openapi.json` 同步写回这 2 个 op 的 501（paths/ops 为 4260/5787——rebase 到 #1544 后 main 口径，递归比对仅这两处 responses key 集合变化，其余 op 无差异）。
- 新增门禁 `scripts/ci/check-501-contract-coverage.py`（纯静态，1.3s 扫 5808 个 utoipa handler）：
  A 向「实现 501 / 契约缺 501」、B 向「契约声明 501 / 实现无 501」双向判红；实现侧把「同文件薄转发到 501 提供者」
  计入实现。挂进 `ci.yml` 静态检查合并组（`id: contract_501` + 汇总判定）与 `scripts/ci/run-gate-selftests.sh`。
  覆盖率账本 `gate-selftest-coverage.py --write-baseline` 同步提到 pre-push 70/70。

### 判据取舍（写进门禁头注释，避免下次重新试错）

- 闭包只做**同文件**传播。试过跨文件调用图：`check_permission` 这类公共名被放大成 773 条假阳性
  （crm/mes/erp/srm/gis/hrm 的业务 handler 全被误判为「调用 501」），不可用作判据。
- 同文件闭包已覆盖现存全部别名形态：本轮只有 ehs 两处命中，analytics 的 7 个 `*_legacy_alias` 与 erp/finance
  转发别名都在同文件内解析出 501，双向均为 0 漂移。
- 门禁首跑即抓真问题（上面两处），证明判据不是空转：selftest 固定三例坏样本（直接 501 缺注解、薄转发缺注解、
  注解 501 但实现返回成功）+ 一例好样本。

### 发现项

- 第 144～148 批的扫法是「按主 handler 找 501 + 对照注解」，天然漏掉「转发别名」这条边；本批把判据固化后，
  这类漏网改为门禁红，不再依赖人工逐轮全仓重扫。
- `#1530`/`#1545` 已分别修掉 `bootstrap_schemas.sql` 漏 `plugin_finance` 与夹具库缺 `archive` schema 的
  DB integration 恒红；本批曾在本地重复排查同一问题，确认与接口契约无关、且已在 main 收口。

### 本批结论（第 149 批）

- ehs 两条已挂载别名路径契约补齐 501；`cargo check -p topems-ehs` 0 error / 0 warning，
  `check-api-coverage` / `check-openapi-coverage` / `check-route-annotation-paths` / `check-silent-fallback`
  全 PASS，`run-gate-selftests.sh` 100 项自证通过，覆盖率账本 PASS（pre-push 70/70、CI 脚本 64/64）。
- 写静默清单 0 处 / 0 文件；DB 静默 0 处 / 0 文件；池 v375 585 / 580 / P0 0 / P1 2。

## 第一百五十批（plugin-registry 自动化升级 501，PR #1575）

### 发现项

`svc/plugin-registry/src/modules/plugin/handlers/automated_upgrade.rs` 的 7 个 handler 全是「不查库、不执行、只编造」的假成功：

- `get_upgrade_schedule` 固定返回一条 `Uuid::new_v4()` + MaintenanceWindow + `auto_rollback: true` 的「已配置」计划；
- `configure_upgrade_schedule` 把请求原样回显成一条「已配置」计划（`created_at` 现造）；
- `get_upgrade_queue` 固定返回 `erp 1.2.0 Pending` / `hrm 1.1.0 Scheduled` 两条假队列项；
- `add_to_upgrade_queue` 用请求里的字符串 + `Uuid::new_v4()` 造一条 Pending 项，回「已入队」；
- `cancel_upgrade_queue_item` 不查状态直接回 `{"status":"cancelled"}`；
- `batch_upgrade` 对每个插件无条件 `success: true`，并回填新造的 `task_id`；
- `get_upgrade_history` 固定返回两条 `completed` 记录（含 900s / 1200s 时长）。

全仓无前端调用（只有 `packages/shared-types/src/generated/openapi.d.ts` 生成物里出现路径），也没有 `plugin_upgrade_*` 表：`database/migrations` 里 `upgrade_queue` / `upgrade_schedule` 命中 0。

### 处理

- 7 个 handler 统一改 `(StatusCode::NOT_IMPLEMENTED, Json(CoreResponse::error(...)))`，文案逐条写明「插件自动化升级（升级计划查询/计划配置/升级队列/入队/队列取消/批量升级/升级历史）尚未启用」，保留 `tracing::warn!`。
- `#[utoipa::path]` 每处补 `(status = 501, description = ...)`；`docs/api/openapi.json` 同步 7 个 op 的 501（paths/ops 仍 4260/5787，单行紧凑、无结尾换行）。
- 不新增门禁，复用第 149 批的 `check-501-contract-coverage.py`：扫描 5809 handler、双向 0 漂移。

### 判据取舍

- 本批**不**去实现执行器（计划持久化 + 队列调度 + 版本装卸 + 回滚窗口），那需要 `plugin_upgrade_schedule` / `plugin_upgrade_queue` / `plugin_upgrade_history` 三张表和调度器，属独立立项；在表与执行器都缺位时返回 200 + 编造对象，正是「把失败伪装成成功」最坏的一种。
- 也不按 `conversion_rules` 的旧口径「只登记不动」：那条登记的前提是端点有真实副作用（写 `conversion_executions`）只是结果假；这里连写都没有，改成 501 不破坏任何数据路径，也不改变前端行为（无调用方）。
- 501 是当前可交付的最诚实状态：网关与前端能明确区分「未启用」与「成功但空数据」，`ErrorBoundary` 侧按 5xx 走可读化分支（第 57 批）。

### 结论

- 实现侧 501 ⇄ 契约侧 501 双向 0；`check-api-coverage.cjs`、`check-openapi-coverage.cjs`、`check-route-annotation-paths.py`、`check-silent-fallback.mjs`（db_hits=0）、`check-empty-handlers.mjs --gate` 全 PASS。
- 带编造数据的「假成功」在 plugin-registry 自动化升级一组彻底清零；仍登记的假实现（`integration/handlers/conversion_rules.rs::execute_conversion_rule_api`、`flow/history.rs`、`flow/record.rs`、`iam/auth.rs` 密码策略）不受本批影响。

## 第一百五十一批（unified-core flow 历史/审批记录 501，PR #1576）

### 发现项

`svc/unified-core/src/modules/flow/history.rs`（`list_history`、`get_history`、`get_instance_history`、
`get_workflow_history`）与 `record.rs`（`list_records`、`get_record`）6 个 handler 全部直接构造
`{"success": true, "message": "... success", "data": []}`（或 `data: null`），不查表、不带租户过滤。

关键差别：这 6 条路径**已真实挂载**（`svc/unified-core/src/routes/flow.rs:296-311`），
`check-route-annotation-paths.py` 因此判「一致」——但线上拿到的就是「200 + 空数据」，
与「功能没做」在契约上无法区分，是本三条线里最隐蔽的一类。

### 处理

- 6 个 handler 改 `ApiResponse::not_implemented("...")`（`lib/shared-core/src/response.rs:96`，真 501），
  逐条文案写明未启用，`tracing::warn!` 带 `id` / `instance_id` / `workflow_id`。
- `#[utoipa::path]` 补 `(status = 501, ...)`；`docs/api/openapi.json` 同步 6 个 op（4260/5787 不变）。

### 判据取舍（写进两个文件的头注释）

- `history` 语义未定：`public.core_workflow_instances` 的终态实例（`approved`/`rejected`/`cancelled`/
  `completed`/`error`，值源 `workflow_instance_status.rs`）与 `flow.audit_logs` 的操作留痕是两种不同的东西。
  猜错等于把「历史」定义错，且都要 `TenantScope` + `RlsTxnCell` 通道与用户可见性过滤（照 `instance.rs`）。
- `records` 已有真实入口：`flow/approval.rs` 的 `/api/core/flow/approvals*` 基于 `public.approvals` /
  `public.approval_records` 做过真查询，本组没有独立语义；再写一套会产生两个口径。

### 结论

- `check-501-contract-coverage.py` 双向 0 漂移（5809 handler）；`check-api-coverage.cjs`、
  `check-openapi-coverage.cjs`、`check-route-annotation-paths.py`、`check-silent-fallback.mjs`（db_hits=0）、
  `check-empty-handlers.mjs --gate` 全 PASS。
- 至此台账登记的「假成功」只剩 `integration/handlers/conversion_rules.rs::execute_conversion_rule_api`
  与 `iam/auth.rs` 两处硬编码密码策略（非同一条线）。

## 第一百五十二批（integration 转换规则执行接真实映射，PR #1582）

### 发现项

`svc/integration/src/handlers/conversion_rules.rs::execute_conversion_rule_api`（`POST /api/integration/rules/{id}/execute`）
是台账里最后一条登记在册的「假成功」：

- 读出 `integration.conversion_rules` 后**完全不解析 `field_mappings`**；
- 插入一条 `running` 执行记录，紧接着 UPDATE 成 `completed`，`target_record_id = Uuid::new_v4()`、
  `target_data = req.source_data`（请求原文原样回填）；
- 响应 `success: true`、`message = "Conversion executed successfully"`。

结果是：执行表里留下「已完成 + 伪造目标 ID」的记录，调用方以为数据已同步到目标系统。

### 处理

- 执行前 `ConversionEngine::can_execute(&rule, &req.source_data)`：未启用 / 状态非 `active` /
  触发条件不满足 → 400，不写执行记录。
- `ConversionEngine::execute(...)` 真正跑映射：`FieldMapper::parse_field_mappings`（`rule_engine.rs:465`）
  + `FieldMapper::apply_mappings`（`rule_engine.rs:291`），支持字段重命名、大小写转换、值映射、
  条件映射与嵌套字段；解析/映射失败 → 422，不记 completed。
- 执行记录改为单次 INSERT 最终状态：`target_record_id` 保持 NULL（目标系统写入未接入），
  `source_data` 与真实 `target_data` 分别落库，status/started_at/completed_at 来自引擎。
  去掉「先 running 再 UPDATE completed」两步，也去掉编造 UUID。
- 响应 `target_record_id` 恒为 `None`，message 写明「字段映射已完成；目标系统写入尚未接入，
  target_record_id 为空」。

### 判据取舍

- 本批**实现**而非 501：映射能力已存在且有 14 条单测覆盖（`rule_engine` 的 `test_field_mapping*`、
  `test_value_map`、`test_transform_*`、条件映射与嵌套字段），此前只是 handler 没用它。
- 目标系统落库/回写（`target_record_id` 的真实来源）不在本批：需要按 `target_system`/`target_entity`
  路由到各业务写入通道，属独立功能；本批只把「假装写了」改成「老实说没写」。

### 结论

- `cargo check -p topems-integration` 0 warning；`cargo fmt --check` PASS；
  `cargo test -p topems-integration --lib rule_engine` 14 passed；`check-501-contract-coverage.py` 双向 0。
- 台账内登记的三类「假成功」（501 契约、常量空响应、编造写入）至此清零；`iam/auth.rs` 的
  硬编码密码策略属另一类（配置未接），不在本线。

## 第一百五十三批（analytics BI 错误分支状态码，PR #1587）

### 发现项

`svc/analytics/src/modules/bi/dataset.rs` 三个 handler 在失败与超时时返回
`Json(json!({"success": false, ...}))`，HTTP 恒 200：

- `get_dataset_preview`（`GET /api/bi/datasets/{id}/preview`）
- `query_dataset`（`POST /api/bi/datasets/query`）
- `test_sql_query`（`POST /api/bi/datasets/test-sql`）

`TopemsError::classify()` 明明返回真实 `StatusCode`，但代码写成 `let (_, msg, _)` 把它丢掉；
超时分支也直接 200。调用方只能解析 `success` 字段，网关/监控/重试看不到失败。

### 处理

- 三个 `Ok(Err(e))` 分支改为 `let (status, msg, _)` + `(status, Json(...)).into_response()`。
- 超时分支 200 → `504 GATEWAY_TIMEOUT`。
- 三条 path 的 `utoipa` 注解补 400 / 504（`classify()` 对 SQL 语法/权限类错误只给 400，全仓无 422 分支，按 `docs/api/http-status-convention.md` 不得声明 422），`docs/api/openapi.json` 同步这 3 个 operation（4261 paths / 5789 ops）。

### 判据取舍

- 不改响应体形状（仍保留 `success`/`data`/`message`）：只补 HTTP 语义，前端既有解析逻辑不炸。
- 400 与 504 的语义按实际分支：`classify()` 对 SQL 语法/权限类错误给出 400（`ValidationFailed`）；超时统一 504。

### 结论

- `cargo check -p topems-analytics` 0 warning；`cargo fmt` PASS；`check-openapi-coverage` 无新漂移；
  `check-route-annotation-paths.py` 一致；501 门禁双向 0；`spec-operation-id-check` 5787 唯一；
  `spec-doc-placeholder-check` PASS。
- spec 为 4261 paths / 5789 ops（单行紧凑、无结尾换行）。

### 遗留（下一批候选）

- `svc/finance/src/modules/reports_v57.rs::generate_report` 仍在 `build_report_data` 里返回
  `"data": []` 并以 `status=Completed` 持久化到 `finance.finance_v57_generated_reports`，
  即「生成成功但内容为空」；前端 `apps/web/src/api/finance-reports-v57` 有调用，不能直接 501，
  需决定：接真实聚合 / 改状态为未完成 / 明确 422。
- `svc/communication/src/notification.rs` 的 `get_archive_config` / `update_archive_config`
  固定默认值 + 原样回显，且有单测断言该行为；无 `archive_config` 表。

## 第一百五十四批（finance V57 报表生成接真实账务聚合，PR #1588）

### 发现项

`POST /api/finance/finance-v57/report/generate` 的 `AutomatedReportEngine::build_report_data`
固定返回 `{"report_type": ..., "data": []}`，随后以 `status = 'completed'` 写入
`finance.finance_v57_generated_reports`。接口 200 + 「报表生成成功」，库里一条「已完成」，
内容恒为空数组——典型的「假实现/假成功」，且比 501 更难发现（有成功记录可查）。

### 处理

- `build_report_data` 改异步真实聚合：`balance_sheet` → `FinanceService::get_balance_sheet`，
  `income_statement` → `FinanceService::get_income_statement`（真实 SQL：`core_finance_accounts`
  LEFT JOIN `core_finance_ledger`，按 `tenant_id` + `period` 过滤），期间取 `period_end` 的 `YYYY-MM`。
- `cash_flow` 等无数据源的报表类型在 handler 前置 **501**（与 `report_center.rs` 对增强现金流表的既有口径一致），
  不再生成空报表、不再写 completed。
- `generate_report` 返回类型由 `sqlx::Error` 改 `TopemsError`，聚合/DB 失败上抛（500）；
  `period_start > period_end` 在 handler 前置 **400**（否则 `report_period(period_end)` 会静默按 end 所在月聚合）。
- 旧单测（断言 `data` 为空数组）替换为纯函数测试：`supported_report_types_are_only_real_sources`、
  `report_period_uses_month_of_period_end`。

### 判据取舍

- 不直接整条改 501：前端 `apps/web/src/api/finance-reports-v57` 有调用，且资产负债表/利润表
  **本来就有真实聚合能力**（`report_center.rs` 已在用），缺的只是 V57 生成路径没接。
- 期间口径选「结束月」而非区间：`core_finance_ledger.period` 是 `YYYY-MM` 文本，
  跨月区间聚合需要改账务模型，不在本批。

### 结论

- `cargo check -p topems-finance` 0 warning；`cargo fmt` PASS；
  `TEST_DATABASE_URL=<占位> cargo test -p topems-finance --lib reports_v57` 53 passed / 0 failed。
- spec 同步 1 op（4260 paths / 5787 ops 不变）。

## 第一百五十五批（communication 归档配置 501 + 自动归档错误上抛，PR #1595）

### 发现项

`svc/communication/src/notification.rs`：

- `GET /notification/notifications/archive/config` 固定返回 `enabled:false / retention_days:90 / ...`；
- `PUT` 同一路径把请求体**原样回显**并报 `Archive config updated`。

两处都无持久化：`notification.archive_config` 表已在死表清理
（`database/migrations/20260908000012_dead_tables_cleanup.sql:47`）中删除。前端
`apps/web/src/components/notification/NotificationArchivePage.tsx` 读这份「配置」做展示，
保存后其实什么都没变。

同文件 `POST /notification/notifications/archive/run` 两处
`unwrap_or_else(|e| { tracing::error; 0 })` 把 DB/RLS 写入错误洗成 `archived_count=0`，
仍回 `success: true`「Auto archive completed」——归档没跑也报完成。

### 处理

- 两个 config handler 改 `StatusCode::NOT_IMPLEMENTED`（新增 `not_implemented(message)` 帮助函数，
  用常量便于 501 门禁静态识别），message 说明「配置表已在死表清理中删除，未持久化」，不再回显请求体。
- `run_auto_archive`：RLS 事务缺失、两个 UPDATE 失败 → 500 + `success:false` + 明确 message；
  去掉「按 0 计数返回」。
- 三条断言假行为的单测重写：`test_get_archive_config_returns_defaults` /
  `test_update_archive_config_echoes_back` → `test_get_archive_config_not_implemented` /
  `test_update_archive_config_not_implemented`（断言 501、`success:false`、`data:null`、不回显）；
  `test_run_auto_archive_superuser_hits_db_error`（原断言 `success:true` + `archived_count=0`）→
  `test_run_auto_archive_superuser_db_error_returns_500`（断言 500 + `success:false` + `code:500`）。
- 契约收紧：config 两 op 的注解与 spec 只保留 501（去掉永不可能返回的 200）；
  `update_archive_config` 提取器由 `Json<ArchiveConfig>` 改 `Bytes`，堵掉 axum 提取器的 422 旁路；
  `run_auto_archive` 注解补 500。`docs/api/openapi.json` 同步 config 两 op。

### 判据取舍

- 不重新建表：死表清理把 `notification.archive_config` 判为无引用死表并删除，属既有治理结论；
  「重新建表 + RLS + 迁移五步」是产品决定（归档配置是否回归），不应由治理批次单方面推翻。
  因此先诚实 501，前端页面的报错属可见的「能力缺失」，由产品侧决定是否恢复。
- `run_auto_archive` 的 30 天写死与「先归档再同一窗口软删除」属既有产品行为，本批不动，
  仅把「失败伪装成功」修掉。

### 结论

- `cargo check -p topems-communication` 0 error / 0 warning；
- `TEST_DATABASE_URL=<占位> cargo test -p topems-communication --lib` **201 passed / 1 ignored**；
- `check-501-contract-coverage.py` 双向 0（5811 handler）；`check-route-annotation-paths.py` 一致；
  `spec-operation-id-check` 5789 唯一；`check-silent-fallback` `db_hits=0 baselined=0 new=0 stale=0`；
  `check-empty-handlers --gate` hits 0。
- spec 4261 paths / 5789 ops（较第 154 批的 4260/5787，是并行会话合入新端点所致）。

## 第一百五十六批（BI 下钻/上卷空 data 假成功 → 501，PR #1607）

### 发现项

`svc/analytics/src/modules/bi/data_drilldown.rs`：

- `POST /api/bi/drilldown/drill-down`、`POST /api/bi/drilldown/roll-up` 在校验路径与层级、
  写入 `analytics_drilldown_history` 后，返回 `success: true` + `"data": []`。
  前端拿到空表会以为「这一级本来就没数据」，而 history 已落库，二者互相背书成「钻取成功」。
- 库内只有 `analytics_drilldown_paths` / `analytics_drilldown_history`，没有按维度聚合的
  明细事实表，`data` 无法真实生成。

### 处理

- 新增 `not_implemented(message)`（`StatusCode::NOT_IMPLEMENTED` + `success:false` / `data:null` / `code:501`）。
- 两个 handler 在 404/层级边界校验后直接 501，message 说明「明细数据尚未接入，本次未记录」；
  不再写一条并未真正发生的钻取历史。
- 注解与 spec：去掉 200，补 501（400/404/500 保留为真实分支）。
- 单测 `not_implemented_is_501_with_honest_body`。

### 判据取舍

- 不伪造聚合查询：没有明细事实表就没有可返回的行，501 是诚实结论（与 150/151/155 批一致）。
- 前端 `DrilldownPathPage` 走 `extractErrorMessage`，501 会显示明确原因，而不是空表格。

### 结论

- `cargo check -p topems-analytics` 0 error / 0 warning；`cargo fmt` PASS；
  `--lib data_drilldown` 1 passed；501 门禁双向 0（5811 handler）；
  `spec-operation-id-check` 5789 唯一；`check-route-annotation-paths.py` 一致；
  spec 4261 paths / 5789 ops。

## 第一百五十七批（邮件列表查询失败 HTTP 200 → 500，PR #1611）

### 发现项

`svc/communication/src/mail.rs::list_emails`（`GET /mail/emails`）在 `fetch_all` 失败时回
`Json({success:false, message:"Failed to list emails: <err>", data:[]})`，HTTP 恒 **200**：
按状态码判成败的调用方看到「成功 + 空列表」，与「确实没有邮件」同形；且把底层 DB 错误原文回给客户端。

### 处理

- `Err` 分支改走既有 `err_json(500, "查询邮件列表失败")`：HTTP 500、`{success:false, data:null, code:500}`，底层错误只进日志。
- 注解本就有 200/400/500，spec 无需改动（4261/5789 不变）。

### 结论

- `cargo check -p topems-communication` 0 warning；`cargo fmt --check` PASS；
  501 门禁双向 0（5811 handler）；`spec-operation-id-check` 5789 唯一；
  `check-route-annotation-paths.py` 一致。

## 第一百五十八批（GraphQL 管理写端点缺字段回 200 → 400，PR #1612）

### 发现项

`svc/portal/src/modules/graphql_admin_ops.rs` 三个管理员写端点（`security/blacklist/add`、
`security/blacklist/remove`、`whitelist/add`）在请求体缺 `ip` / `hash` 时返回
`Json({success:false, error:"Missing '...' field in request body"})`，HTTP 恒 **200**，
错误字段也不是契约统一的 `message/code`：按状态码判成败的调用方会当成「操作成功」。

### 处理

- 新增 `bad_request(message)`：`StatusCode::BAD_REQUEST` + `{success:false, message, data:null, code:400}`。
- 三处缺字段分支改走该函数，成功分支补 `.into_response()`；注解与 spec 三个 op 补 400（200/500 保留）。

### 结论

- `cargo check -p topems-portal` 0 warning；`cargo fmt --check` PASS；
  `check-route-annotation-paths.py` 一致；501 门禁双向 0；`spec-operation-id-check` 5789 唯一；spec 4261/5789 不变。

## 第一百五十九批（HRM 角色 5 端点假成功 → 501，PR #1618）

### 发现项

`svc/hrm/src/modules/roles.rs`（契约兜底桩，路由保留避免裸 404）5 个端点全部回 `success:true`：
列表回空分页（`items=[]`/`total=0`）、详情回 HTTP **200** + 内层 `code=404`、
增改删「不落地」却回「已记录（待上游支持）」。HRM 无独立角色资源表（角色/权限由 IAM 承载），
回执没有任何存储背书。

### 处理

- 5 个 handler 统一 `ApiResponse::not_implemented(...)`：HTTP 501、`{success:false, code:501, data:null, message}`。
- 注解只留 501（去 200/500），spec 5 个 op 同步只留 501；路由与 operationId 不变。

### 结论

- `cargo check -p topems-hrm` 0 warning；`cargo fmt --check` PASS；
  501 门禁双向 0（5811 handler）；`check-route-annotation-paths.py` 一致；
  `spec-operation-id-check` 5789 唯一；spec 4261/5789 不变。

## 第一百六十批（多模态 7 端点硬编码样例 → 501，PR #1620）

### 发现项

`svc/ai/src/services/multimodal.rs` 的视觉分析未接任何模型：图片标题/物体框/文字区域
全部是固定常量，图片描述把「（模拟）：这是一张展示...」拼进提示词让 LLM 复述，
视频摘要/场景/跟踪同样固定，`frame_count` 恒 100；而 `svc/ai/src/modules/multimodal.rs`
的 7 个 handler 把它们当 `success:true` 的分析结果返回。

### 处理

- 7 个 handler（`image/analyze|caption|objects|text|describe`、`video/analyze|summary`）统一
  `ApiResponse::not_implemented(...)`：HTTP 501、`{success:false, code:501, data:null}`；
  去掉无用提取器，避免 422 抢先。
- 注解只留 501；spec 7 个 op 同步只留 501；路径/operationId/权限码不变。

### 结论

- `cargo check -p topems-ai` 0 warning；`cargo fmt --check` PASS；
  501 门禁双向 0；`check-route-annotation-paths.py` 一致；`spec-operation-id-check` 5789 唯一；spec 4261/5789 不变。

## 第一百六十一批（WMS 库位优化影响分析常量冒充结果 → 501，PR #1626）

### 发现项

`svc/wms/src/modules/slotting.rs::get_impact_analysis`（`GET /api/wms/slotting/impact-analysis`）
查完建议聚合后，用常量当基线：`current_pick_distance=1000.0`、`current_slotting_score=60.0`，
再按 `expected_improvement`（生成的建议里恒为 0）推出「优化后距离/分数」，
以 `success:true` 返回一组与真实布局无关的曲线。库内无拣货距离/布局评分事实表。

### 处理

- 保留租户上下文与 `InventoryRead` 权限校验，随后 `ApiResponse::not_implemented(...)`：
  HTTP 501、`{success:false, code:501, data:null}`，message 说明缺基线数据源（此前是 1000 米/60 分常量）。
- 删掉建议聚合查询与事务锁；注解与 spec 该 op 由 200 改 501，路径/operationId/权限码不变。

### 结论

- `cargo check -p topems-wms` 0 warning；`cargo fmt --check` PASS；
  501 门禁双向 0；`check-route-annotation-paths.py` 一致；`spec-operation-id-check` 5789 唯一；spec 4261/5789 不变。

## 第一百六十二批（WMS 库位优化运行：查规则/写建议 DB 错误 → 500，PR #1629）

`POST /api/wms/slotting/optimize`（`run_optimization`）两处 DB 错误被吞：

- 查启用规则 `.fetch_all(...).await.unwrap_or_else(|e| { warn; Vec::new() })`：查询失败被当成「没有启用规则」，回 `success:true / degraded:true`；
- 写建议 `.execute(...).await.map(rows_affected).unwrap_or(0)`：插入失败被当成「生成 0 条建议」的成功回执。

两处都改为先 `.await` 拿 `Result` 再 `match`，`Err` 走 `tracing::error!` + `ApiResponse::server_error`（HTTP 500，message 分别为「查询库位优化规则失败」「生成库位优化建议失败」）。无规则时的 `degraded:true` 是业务语义，保留。注解与 spec 该 op 由 `200` 扩为 `200/400/500`。

## 第一百六十三批（SCM 换供体检/方案：DB 错误 → 500，PR #1674）

`GET /api/scm/suppliers/{id}/switch-check/{target}`（`build_check`）与 `switch-plan/{target}`（`build_plan`）各两处吞错：`is_shortlisted(...).unwrap_or_else(|e| false)` 把查询失败说成「候选没锁定」，`load_quota_pairs(...).unwrap_or_else(|e| Default::default())` 把查询失败说成「没有配额可交接」。四处改 `.map_err(TopemsError::internal(...))?` → handler `ApiResponse::from(e)` 出 500；注解与 spec 两 op 补 500。

## 第一百六十四批（SCM 换供候选推荐：冻结/拦截查询失败 → 500，PR #1774）

`GET /api/scm/suppliers/{id}/switch-candidates`（`candidates`）里 `load_frozen_map`/`load_blocked_map` 的 `unwrap_or_else(... Default::default())` 把查询失败降级成空表，等于「这些候选都没被冻结、近 30 天没人被拦」：冻结惩罚与 `block_penalty` 同时归零，推荐榜会把不可用的供应商排到最前。两处改 `match` → `tracing::error!` + `server_error`（500），注解与 spec 补 500。

## 第一百六十五批（分页列表总数统计失败 → 500，PR #2320）

五处 `COUNT(*)` 的 `unwrap_or_else(|e| { warn!; 0 })` 把计数失败洗成「一共 0 条」：`GET /api/finance/prepayments`、`/api/finance/ap/payments`、`/api/finance/collections`、`/api/finance/reconciliation/sessions`（服务层统一 `map_err(TopemsError::Database)?`，由 handler `err_resp` 出 500），`GET /api/ticket/feedbacks`（`rollback` + `server_error("统计反馈总数失败")`）。条目有数据而 `total=0` 会让前端分页显示「共 0 条」，与空账本同形。注解与 spec 均已含 500，无契约变更。

## 与 to_bind 池的联动（重要）

删掉 api 方法后，**对应后端端点会从池里的「已绑定」回落到「下线候选」**。这是正确联动，
不是口径抖动：前端真的没人调了。每批删除后重跑
`python3 scripts/rebuild-to-bind-pool.py --tag vNNN`，把回落出来的端点登记进下线候选，
再决定后端是否同步删（先 api、后后端，避免中间态 404）。

## 已知局限（清单是候选，不是判决）

- 动态属性访问（`api['method']`）、`as any` 后的取用、字符串拼接出的方法名，静态不可判；
- 跨文件别名只覆盖 `const a = X` 与 `import { X as Y }`；
- 不判断"被 store/service 间接使用"这类运行时链路；
- 聚合路径已改为按定义递归反查（`pmApi.contracts.milestones` → `contractMilestoneApi`），
  任意长度链可解析；但 `...spread` 展开出的成员仍靠短名兜底，极端别名（`const a = pmApi.contracts`）不追；
- 因此每个对象下线前必须过 `appMentions / testMentions / typesLeaked` 三列，
  **不要按方法数直接批量删**。

完整 855 个对象的判定：`docs/design/triage/fe-api-api-objects.csv`
（`module,api,file,total,app,apiOnly,appMentions,testMentions,chainMentions,aggrExposed,typesLeaked,verdict`）。
