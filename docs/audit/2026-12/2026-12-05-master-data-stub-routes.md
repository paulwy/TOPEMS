# master-data 契约兜底桩清单（2026-12-05）

## 一、桩是什么

`svc/master-data/src/modules/contract_fallbacks.rs` 提供三个兜底 handler：

- `ok` → `{success:true}`
- `list` → `{items:[],total:0}`
- `array` → `[]`

`modules/mod.rs` 用 `.route("/x", get(contract_fallbacks::ok))` 把尚未落实的路径先挂上，保证不裸 404。线上是 200，但返回空数据。

这批端点有两个误判风险：在 to_bind 池里前端零调用，容易被读成「没人用可以删」；对前端而言则是「接口通了、页面永远空白」。两者都不是真相。拆开看实际是三类，处置完全不同。

## 二、31 条注册分三类

| 类型 | 数量 | 性质 | 处置 |
|---|---|---|---|
| 抽取折叠兜底 | 15 | 真实端点已实现，桩是为了接住 `?query` 被 route-graph 折叠出的假尾段 | 修抽取器后删桩，**不是补实现** |
| 无注释桩 | 14 | 真未实现，先挂空数据占位 | 按 domain 补实现 |
| 口径待落地 | 2 | 需求本身没定（实体类型维度、单条策略查询） | 先定需求再实现 |

### 2.1 抽取折叠兜底（15 条）

| path | 真实端点 |
|---|---|
| `/subgraph/{a}/{b}` | `/subgraph/{node_id}` |
| `/similar/{a}/{b}` | `/similar/{node_id}` |
| `/export/{tail}` | `/export` |
| `/version/{a}/{b}/{c}` | `/version/...` |
| `/audit/log/{tail}` | `/audit/log` |
| `/audit/user/{a}/{b}` | `/audit/user` |
| `/recovery/points/{id}` | `/recovery/points` |
| `/continuity/plans/{id}` | `/continuity/plans` |
| `/dr/failover/history/{id}` | `/dr/failover/history` |
| `/graph/neighbors/{a}/{b}` | `/graph/neighbors/{id}` |
| `/graph/subgraph/{tail}` | `/graph/subgraph` |
| `/tags/{tail}` | `/tags` |
| `/metadata/search/{tail}` | `/metadata/search` |
| `/lineage/{id}/upstream/{tail}` | `/lineage/{id}/upstream?depth=` |
| `/lineage/export/{tail}` | `/lineage/export` |

这 15 条和 `docs/api/route-graph-known-gaps.json` 里那 83 条 `ast-false-positive` 同源：`tools/route-graph` 静态解析把 query 参数、路径参数折叠成了额外路径段。修解析器之后这些桩可以直接删，覆盖率里的假路径也会一起消失。**先修工具，不要拿补实现去对付解析 bug。**

### 2.2 无注释桩（14 条，v66 预埋契约、页面零消费）

| method | path | domain |
|---|---|---|
| GET | `/lineage` | lineage |
| GET | `/lineage/column` | lineage |
| POST | `/lineage/refresh` | lineage |
| POST | `/lineage/refresh/{id}` | lineage |
| GET | `/assets/export` | assets |
| POST | `/assets/import` | assets |
| PATCH | `/assets/bulk` | assets |
| POST | `/assets/bulk-delete` | assets |
| GET | `/maps/{id}/export` | maps |
| GET | `/dashboard/recent` | dashboard |
| GET | `/dashboard/recent/{id}` | dashboard |
| GET | `/dashboard/orphans` | dashboard |
| GET | `/categories/tree` | categories |
| GET | `/search/suggestions` | search |

这 14 条全部在 `/mdm-v66` nest 内，`mod.rs:665` 的原注释写明了来由：**「前端 `dataAssetCatalogV66.ts` 的预埋零消费端点，页面零消费，待 V66 后端落地」**。后端挂空数据就是为了不裸 404。

证据：`DataAssetCatalogPage.tsx` 里实际调用的只有 v60 真实端点——`listAssets`/`getDashboard` 打 `/mdm-v60/metadata`(+`/stats`)、`getAsset`/`deleteAsset` 打 `/mdm-v60/metadata/{id}`、详情页走 `/mdm-v60/lineage/{id}/impact` 与 lifecycle；v66 的 export/import/bulk/columns/recent/orphans/refresh 全部只在 `dataAssetCatalogV66.ts` 里定义，页面组件零调用。所以「预埋零消费」成立。

处置不是简单「补实现」——先要产品确认这些按钮到底要不要：

- **页面不要**：前端删 `dataAssetCatalogV66.ts` 里的预埋 api、后端删桩路由、spec 剔条目，三方同步一次清干净；
- **页面要**：按 assets 4 / lineage 4 / dashboard 3 分批补真实查询（表已就绪：`master_data.mdm_assets`、`mdm_lineage_*`），一批一个 PR。

在确认前，这批端点维持空数据兜底，不动。

### 2.3 口径待落地（2 条）

- `GET /governance/entity/{a}/{b}`：前端按 `/governance/entity/{entityType}/{entityId}` 两段调用，实体类型维度还没设计，先挂空列表；
- `GET /lifecycle/policies/{id}`：单条策略查询待落地。

这两条要先定需求口径，不是纯工程问题。

## 三、与 to_bind 池的对应关系

池内 `契约兜底桩` 类别 33 条，比 mod.rs 的 31 条注册多 2 条，差在 spec 侧文档别名（`_doc_bf_*` 前缀，v53–v60 版本路径的文档占位）。核查以本文件 31 条为准。

## 四、处置口径

- **一般不删**：删了前端直接 404，比空数据更糟；唯一例外是页面零调用的 v66 预埋组（见第五、六节，已整组删除）；
- **不计入下线候选**：池已单列 `契约兜底桩`（`tend=待实现`）；
- **先修抽取器、再补实现**：15 条折叠兜底属于 `tools/route-graph` 解析缺陷，拿业务实现去填是错配；
- 复现：`awk -F, '$2=="契约兜底桩"' artifacts/audit/orphan-review/v75-rebuild-master.csv`。

## 五、v66 预埋组收敛执行清单（待拍板后一次执行）

页面零调用已经核实，剩下是决策：这 14 条端点和前端预埋方法一起删，还是保留待实现。若走删，改动面精确如下，一次做完避免半删状态。

**前端**（`apps/web/src/api/master-data/dataAssetCatalogV66.ts`）：删 8 个只打 `/mdm-v66/` 的方法——`getAssetColumns`、`updateAssetColumns`、`bulkUpdateAssets`、`importAssets`、`exportAssets`、`refreshLineage`、`getRecentAssets`、`getOrphanAssets`。页面其余调用全在 `/mdm-v60/*`，不受影响。

**后端**（`svc/master-data/src/modules/mod.rs` 的 `/mdm-v66` nest）：删 14 条 `contract_fallbacks::` 路由（assets/bulk、bulk-delete、import、export、lineage、lineage/column、lineage/refresh、lineage/refresh/{id}、categories/tree、maps/{id}/export、search/suggestions、dashboard/recent、dashboard/recent/{id}、dashboard/orphans）。

**spec**：重跑 `openapi-gen` 后这 14 条 `/api/master-data/mdm-v66/*` 会随 `paths()` 缺失被 prune 掉；同时 `scripts/ci/spec-floor.json` 需下调 14 条并写明理由（这是唯一允许的主动回退，理由是这些路径从未实现、前端零调用）。

**门禁**：改完重跑 `check-openapi-coverage`、`spec-floor-check --update`、`spec-superset-check`、`check-rls-policy-snapshot`，四项必须全绿。

反过来若决定保留，则按 assets 4 / lineage 4 / dashboard 3 补实现，一个 domain 一个 PR。

## 六、v66 执行结果（2026-12-05 已落地）

按「删」执行，一次到位，实际读数比清单估算的大（清单按路由项计数，落到 spec 是按 path 计数）：

| 面 | 改动 | 读数 |
| --- | --- | --- |
| 前端 | `apps/web/src/api/master-data/dataAssetCatalogV66.ts` 删 28 个只打 `/mdm-v66/` 的方法（含 `importAssets` 的兜底删除），文件头改为下架说明 | 966 → 778 行；`tsc --noEmit -p apps/web/tsconfig.json` 通过 |
| 后端 | `svc/master-data/src/modules/mod.rs` 删整个 `/mdm-v66` nest 与未用的 `patch` 导入；`openapi.rs` 删 33 个注解块 + 33 行 `paths()` 注册 | `cargo check/test -p topems-master-data` 通过；`mdm-v66` 源码残留 0 |
| spec | 重跑 `openapi-gen` 并 pretty | paths **4312 → 4290**，operations **5842 → 5809**（-22 path / -33 op），v66 残留 0；相对 base 新增 0 条 |
| 地板线 | `scripts/ci/spec-floor.json` 手改并写理由 | **4310/5840 → 4290/5809** |
| 超集 | `scripts/ci/spec-prune-allowlist.json` 登记 22 条整组下架 | superset 输出 22 条 WAIVED，判定无未解释丢失 |

门禁状态：`check-openapi-coverage` PASS（missing 254 = 假缺口 83 + 设计豁免 171 + 待办 0，extra 0）、`spec-floor-check` OK、`spec-superset-check` OK、`api-contract` 未登记缺口 0、`inventory --check` PASS（29 服务 / 1074 路由 / 1060+23+18 迁移）、`docs-index --check` PASS（audit 605）。

`check-rls-policy-snapshot` 仍报 6 项「表快照无此表 / 实测多出」，全部是本机 dev 库比主仓多出的迁移表（`erp.data_domains`、`erp.quality_ownership_matrices`、`erp.quality_ticket_history`、`erp.quality_tickets`、`erp.repair_steps`、`erp.repair_workflows`），与本次删除无因果关系；干净检出 + drill 快照入口才能消除，主仓合入迁移后自动消化。

遗留的两条「口径待落地」（`/governance/entity/{a}/{b}`、`/lifecycle/policies/{id}`）与 15 条「抽取折叠」不在本次删除范围：前者等需求口径，后者正解是修 `tools/route-graph`，均按原计划另批处理。

## 七、折叠假段清理（2026-12-05 已落地，共 18 条）

第二节按台账记 15 条，实测 18 条（多行写法 `.route(\n "path",\n get(..)\n )` 在早期 grep 里漏计，另含 `/version/history/{a}/{b}/{c}`、`/permissions/resource/{tail}`、`/lineage/{id}/downstream/{tail}`）。

**成因链**：coverage 的前端路径抽取把带 query 的调用折叠成额外尾段 → 为让 spec 有条目，`openapi.rs` 里写了一批 `_doc_bf_api_master_data_*` 影子函数（`fn xxx() {}`，只挂 `#[utoipa::path]`、无实现）→ spec 出现 18 条带参假路径 → AST 抽不到 → extra 漂移 → mod.rs 又补 18 条 `contract_fallbacks` 桩让 live 对得上。整条链是「用桩去填工具的假阳性」，不是真实契约。

**前端证据**（全部集合或单参，无一落进假段的形态）：

- `/mdm-v54/audit/log${?s}`、`/mdm-v54/permissions/resource${?s}`、`/mdm-v54/version/history/${t}/${id}${?s}`
- `/mdm-v56/recovery/points${?s}`、`/mdm-v56/continuity/plans${?s}`、`/mdm-v56/dr/failover/history${?s}`
- `/mdm-v57/graph/neighbors/${id}${?s}`、`/mdm-v57/graph/subgraph${?s}`
- `/mdm-v60/metadata/search${?s}`、`/mdm-v60/lineage/${id}/upstream${?s}`

**处置**：删 mod.rs 18 条 `contract_fallbacks` 桩、删 `openapi.rs` 18 个 `_doc_bf_*` 影子函数及注册行。真实端点（`/tags`、`/audit/log`、`/graph/subgraph`、`/lineage/export`、`/version/{t}/{id}`、`/audit/user/{id}`、`/recovery/points` 等）全部保留不动。

**读数**：spec 4293→4275 paths / 5813→5795 ops（-18/-18，相对当时 main）；live 6350→6332 路由；floor 4292/5812→4275/5795；superset 18 条 WAIVED 登记。

**复验**：coverage PASS（missing 254 不变、extra 0、待办 0）、floor OK、superset OK、`cargo check -p topems-master-data` 通过。

保留未动：`/governance/entity/{a}/{b}`、`/lifecycle/policies/{id}` 两条口径待落地（桩 + `_doc_*` 影子都还在）。


## 八、`{tail}` 折叠兜底横向清理（2026-12-05 已落地，共 20 条）

**成因与第七节同源**：coverage/冒烟脚本早年把前端「集合端点 + `?query`」的调用折叠成多余尾段（`/contracts/expiring?limit=…` → `/contracts/expiring:x`），为免 BFF catch-all 裸 404，各服务注册了容忍尾段的路由 + 专用 handler，并在 spec 里留影子注解。第七节处理的是 master-data 的 `contract_fallbacks` 形态；本节处理其余 4 个服务里的同类形态。

**判断依据（为何可删）**：

1. `scripts/web_contract_smoke.py` 的 `collapse_exprs()` 已修：`${...}` 仅在紧跟 `/` 时视为路径参数，其余归零，历史误折叠不再产生。
2. 前端零 tail 调用：全量核对了 hrm/crm/ai/core 的前端调用形态，全部是「集合 + `?query`」或「单段参数」，无一处落入尾段路由。
3. 尾段 handler 均为「忽略尾段返回空集合/空结构」的占位，无真实业务；删除不影响任何在线行为。

**清单（spec 有 19 条 + 仅 live 1 条）**：

| 服务 | 条数 | 路径 |
|---|---|---|
| hrm | 7 | `/api/hrm/contracts/expiring/{tail}`、`/reports/{attendance,contract,department,employee,payroll,trainings}-summary/{tail}` |
| crm | 5 | `/api/crm/sales-funnel/{tail}`、`/metrics/{tail}`、`/conversion/{tail}`、`/trend/{tail}`、`/stage/{stage}/{tail}` |
| ai | 6 | `/api/ai/conversations/{id}/messages/{tail}`、`/dashboard/activity-trend/{tail}`、`/models/usage/{tail}`、`/dify/conversations/{conversation_id}/{tail}`、`/dify/messages/{tail}`、`/dify/parameters/{tail}` |
| unified-core | 2 | `/api/core/iam/users/{user_id}/login-history/{tail}`（spec 有）、`/api/core/doc/templates/categories/{tail}`（仅 live） |

**删除物**：路由注册（含说明注释）、专用 handler（`list_expiring_tail` / `summary_tail` / `get_stage_opportunities_tail` / `list_messages_with_tail` / `delete_conversation_with_tail` / `get_login_history_with_tail`）、4 个 `openapi.rs` 的 18 个 `_doc_*_tail_*` 影子函数与 `paths()` 注册行（含 hrm `crate::modules::contract::list_expiring_tail`）、前端 `apps/web/src/api/hrm/readOps.ts` 的 `listExpiringTail` 预埋方法（零消费）。真实路由/主端点全部保留。

**读数**：spec 4275→4256 paths / 5795→5776 ops（-19/-19）；floor 4275/5795→4256/5776（手工下调并留痕）；剪枝豁免 +19 条；live 侧旧 CSV 中的 20 条 tail 路由随源码删除一并消失。

**复验**：`cargo check` 通过（crm / hrm / ai / unified-core / server 五个 crate，无告警）；`spec-floor-check` OK；`spec-superset-check` 丢失 0；`inventory --check` PASS（1074 路由）；`docs-index --check` PASS；全仓 `grep {tail}` 仅剩 scm 两处普通 `format!` 占位，无路由残留。前端 `tsc --noEmit` 因全量耗时超窗未跑，改动仅为删除一个零引用方法，由 PR CI 兜底。

## 九、route-graph 契约面收紧（2026-12-05 已落地，假缺口 83→71）

**问题**：`docs/api/route-graph-known-gaps.json` 累计 83 条「AST 抽到、线上 404」的假缺口，长期无法靠探测收紧——本机只起 8000/8040/8096，`/api/ai`、`/api/ticket`、`/api/rd` 等服务进程都没跑，探测证据不完整。

**做法**：把「是否属于 API 契约面」下沉成 AST 侧可判定的规则（`tools/route-graph` 新增 `non_contract_reason()`），两条判据都能从源码结构确定，不依赖线上：

1. `system-root`：`{crate_prefix}/metrics|metrics/json|health|health/detailed|healthz|api-docs/openapi.json`，且来源文件是装配入口 `main.rs` 且该文件用了 `register_routes_with_legacy_alias(router, prefix, legacy, inner)`——该函数第一个参数 router 原样挂载（进程根），其余才 nest 到 api_prefix。这类端点由网关/监控直连进程根，不按 `/api/{svc}` 暴露。
2. `cross-crate-prefix`：本 crate 的路由路径以**另一个服务**的 crate 前缀开头（如 `svc/ai/src/modules/ai_form/service.rs` 写死 `/api/core/ai-form/*`，该模块在 ai crate 内零引用）。合并入口 `server` 与根装载 crate（`plugin-registry`，prefix=`/api`）天然承载各服务前缀，不参与该判定。

剔除明细落 `{out}.non-contract.txt`（reason / method / path / file:line），供台账与清单溯源；本次剔除 13 条（cross-crate 9 + system-root 4）。

**同时修掉一条漏网的第七节形态**：`svc/unified-core/src/modules/openapi.rs` 残留 `_doc_bf_api_core_doc_templates_categories_id_get` 影子注解（`/api/core/doc/templates/categories/{id}`），源码无实现，删除注解块与注册行；真实端点 `/api/core/doc/templates/categories` 保留。

**读数**：known-gaps 83→71（`--prune-known-gaps` 收紧 12 条）；coverage missing 273→242（假缺口 71 + 设计豁免 171 + 待办 0）；extra 3→0；spec 4259→4258 paths / 5779→5778 ops；floor 同步下调；剪枝豁免 394→395。

**第一版规则的回退记录**（值得留存）：最初「任何路径以 `/api/<服务段>` 开头即判跨服务前缀」误杀 265 条——`svc/server/src/modules/*_real_module.rs` 的聚合面路由本来就带各服务前缀（`/api/communication/im/contacts` 等）。修正为「跳过 crate=server 与 prefix=/api 的装载 crate」，并给 unified-core 的 `/api/monitor/health`（core 提供的 monitor 健康聚合，spec 有）加例外，剔除量从 313 收敛到 13。

**剩余 71 条归因**：① 独立部署专属路由（聚合面 `module-*` feature 关闭时不存在，如 communication 的 `notify/*`、`notification/channels`）；② WebSocket 双前缀（`/api/core/ws/core/notifications`、`/api/ws/healthz`）；③ 未用 `register_routes_with_legacy_alias` 的服务（lims/rd/qms 等的 `metrics`、`health/detailed`）。要进一步收紧必须逐服务起进程实测，属独立工程。

## 十、route-graph 第二轮收紧（2026-12-06 已落地，假缺口 71→57）

**做法**：把第九节的 `system-root` 判据从「必须用 `register_routes_with_legacy_alias`」放宽到「`main.rs` 顶层注册的 `metrics|metrics/json|health|health/detailed|healthz|api-docs/openapi.json` 一律挂进程根」。理由：各服务 `main.rs` 里的 system_routes 无论是否走该装配函数，都是被网关/监控直连 `http://svc:port/*`，从不按 `/api/{svc}` 暴露；而业务 router 自身的同名路由（`modules/mod.rs` 里的 `/health`，如 `rd` 的 `/api/rd/health`）不受影响，仍保留。

受益剔除 34 条：analytics(`/api/bi/*`)、communication、ehs、gis、integration、lims、master-data、monitor、pdm、portal、qms、rd（含 `/metrics/json`）、search、ticket、plugin-registry（`/api/health`、`/api/metrics`）。连同 cross-crate 9 条，本轮共剔 43 条。

**同时清掉两条幽灵条目**：

1. `svc/portal/src/openapi.rs` 的 `_doc_portal_health_get`（`path = "/api/portal/health"`）：源码只有 `main.rs` 的根级 `/health`，删注解块与注册行。
2. main spec 里 scm `health-supplier-receipts/escalations`、`…/escalations/run`、`…/escalations/ack` 三条：源码无实现（#93 只落收发表、#95 只落周报口径），属手工基线残留；prune 重生成按实剔除，三条登记剪枝豁免。这三条正是方法论③「改已有条目须同步手改 json」的反向案例——手工加进去、没有注解托底，下一次重生成必被 prune。

**读数**：known-gaps 71→57（`--prune-known-gaps` 收紧 14 条）；coverage missing 242→223（假缺口 57 + 设计豁免 166 + 待办 0）、extra 0；spec 4258→4257 paths / 5778→5777 ops；floor 同步；剪枝豁免 395→399。

**更正（同日合并 #100 T200）**：#100「供应商回执超时升级」落地了 `svc/scm/src/modules/po_health_receipt_escalation.rs` 并补齐注解与注册，`health-supplier-receipts/escalations`、`…/escalations/run`、`…/escalations/ack` 三条由「手工基线残留」转为真实端点。合并后 spec 4260 paths / 5780 ops，已撤回上一版登记的三条剪枝豁免（399→396）；known-gaps 仍 57、`missed_by_ast` 归零（`/api/core/doc/templates/categories/{id}` 随注解删除自然消失）。教训照旧：手工往 spec 加条目而不补注解，下一次 prune 必被删；T200 补齐注解后才稳定。
