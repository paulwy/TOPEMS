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

- **不删**：删了前端直接 404，比空数据更糟；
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
