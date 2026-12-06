# `_doc_` 文档占位端点定性（12-06-04 第三批）

审计时间：2026-12-06；基线 main `12a45a7e7`（Gate OA 棘轮上线，基线 764 处空 security）。
范围：`_doc_` 前缀的文档占位函数共 **290** 处（unified-core 191、master-data 33、gis 29、integration 27、ehs 10）。

## 一、判定方法

1. 从每处 `#[utoipa::path(...)]` 取 `method` 与 `path`，从紧随的 `fn _doc_*` 取函数名；
2. 在该 crate 的真实路由表里按「方法 + 末两段路径」匹配（注解 path 带 `/api/<module>` 前缀，路由 path 是服务内相对路径）；
3. 命中后看两道门：所在 `Router::new()` 块内的 `require_permission` / `require_module_access`，以及 crate 装配处的外层 `require_scope_write`（gis `embedded.rs:438`、integration `routes.rs:209`、unified-core 走 `route_gate_ratchet` 保证每个 `*_routes()` 有门）；
4. 分类：`phantom`（无真实路由）/ `stub`（路由是 stub 实现）/ `gated`（有门、注解漏写）/ `ungated`（命中真实 handler 且两道门都无）。

## 二、结论矩阵

| crate | phantom | stub | gated | ungated |
|---|---|---|---|---|
| unified-core | 54 | 91 | 45 | 1 |
| master-data | 33 | 0 | 0 | 0 |
| gis | 0 | 0 | 24 | 5 |
| integration | 19 | 0 | 4 | 4 |
| ehs | 10 | 0 | 0 | 0 |
| **合计** | **116** | **91** | **73** | **10** |

**没有一批属于“漏挂门”**：`gated` 73 处是门已在位、注解没写；`ungated` 10 处逐条核后也都有解释（见 §4）；`stub` 91 处是设计上的契约兜底；`phantom` 116 处是文档里存在、路由里不存在的幻影。

## 三、逐类处置

### 1. phantom 116 处（建议删除）

- unified-core 54 处集中在 `openapi.rs` 的 `Core-BusinessTools` / `Core-File` / `Core-System` / `Core-LoginLog`，路径如 `/api/core/file/health`、`/api/core/business-tools/audit-logs/archives`——真实路由表里没有这些 path。
- master-data 33、integration 19、ehs 10 同类：注解 path 与任何 `.route()` 都不匹配。
- 处置：删除这些 `_doc_*` 注解并从 `openapi.rs` 的 `paths(...)` 注册里摘除。它们是 spec 幻影（实测 404），保留只会让人误以为端点存在。删除后 Gate OA 基线可同步下调 116。

### 2. stub 91 处（标注，不补细码）

- 全部在 unified-core `/api/core/file/**`：`routes/file.rs` 的 `stubs` 块，`stub_action` / `stub_list` 实现（写操作返回成功回执、读返回空列表），块内无 `require_permission`，只受全局 `auth_middleware`（登录即可）。
- 这些是「前端契约兜底（死代码子域，待上游支持）」，既不是公开端点、也不是漏门——**不落地数据，但会让任何登录用户拿到“成功”回执**。
- 处置：注解保留但 `tag` 改为 `Stub-Unimplemented`，`responses` description 加「未实现，固定返回」；不写具体权限码（写码会与真实门不符）。若产品决定下线这些前端契约，整块 `stubs` 与 91 条注解一起删。

### 3. gated 73 处（直接回填）

- unified-core 45（`route_gate_ratchet` 保证每个 `*_routes` 组有 `require_module_write` 兜底或细码）、gis 24、integration 4：路由块内或外层 scope 门已有码，只是注解写了空数组。
- 处置：按门回填——块内 `require_permission("x")` 直接写 `x`；只有外层 `require_scope_write` 的，按 `scopes.rs` 前缀推域并写 `<module>:<scope>:<read|create|…>`（与 12-06 已回填三批同口径）。

### 4. ungated 10 处（逐条结论）

| crate | 方法 | path | handler | 结论 |
|---|---|---|---|---|
| unified-core | POST | `/api/core/business-tools/permissions/check` | `check_my_permission` | **设计公开**：查「我自己的权限」，登录即可，不该要求额外码 |
| gis | POST | `/devices/{device_code}/report` | `report_device_location` | 外层 `require_scope_write("gis", …)` 覆盖；设备上报按 `device`/`location` 域写码，需确认设备侧走的是 service token 还是用户 token |
| gis | GET | `/geodata`、`/geodata/{id}`、`/geodata/{id}/features` | `list_geodata` 等 | 外层 `require_module_access("gis")` 覆盖，读码即可，非漏门 |
| gis | GET | `/maps/{id}/layers` | `list_map_layers` | 同上 |
| integration | GET | `/external-erp/export/mappings`、`/export/sync-logs`、`/sync-logs/{log_id}` | `export_mappings` 等 | 外层 `require_scope_write` + `require_module_access` 覆盖；GET 由 module_access 放行 |
| integration | POST | `/external-erp/sync/{log_id}/cancel` | `cancel_sync` | 外层 scope 门按域判定，非漏门 |

即：10 处里 9 处有外层门（脚本只看了块内门），1 处是设计公开的自查接口。**无需补门**；注解回填按 §3 同口径（外层 scope 门推域）。

## 四、建议顺序

1. 先删 phantom 116（零风险，纯文档；同步 `paths(...)` 注册，Gate OA 基线 764 → 648）；
2. 回填 gated 73（机械，按门写码，Gate OA → 575）；
3. stub 91 改 `tag` 与 description 标注（不动 security，Gate OA 不减，但 spec 语义正确）；
4. 收尾后把 Gate OA 基线降到实际计数，`_doc_` 类空占位归零只剩 stub 91 有标注。
