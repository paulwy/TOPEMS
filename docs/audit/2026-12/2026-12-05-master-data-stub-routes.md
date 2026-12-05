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

### 2.2 无注释桩（14 条，真待实现）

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

排期建议按 domain 分批，最集中的是 assets 4、lineage 4、dashboard 3。每批一个 PR：把该批 `.route(...)` 从 `contract_fallbacks::` 换成真实 handler，补 SQL 查询与 RLS 过滤，池里自然流转。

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
