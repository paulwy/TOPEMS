# master-data 前缀族契约与「是否收敛」决策记录（2026-12-08）

## 结论

**不收敛双前缀，也不收敛版本化前缀。** 理由是这三族前缀都有真实第一方消费方，且双前缀已被 2026-12-05 的拍板写进对外文案；收敛只换来文档豁免归零，代价是跨模块契约变更与外部兼容风险。

同时立一条硬约束：**新增业务域只允许 canonical 单一前缀，禁止再开别名前缀。**

## 现存三族前缀

| 前缀族 | 示例 | 消费方（可查证） | 性质 |
| --- | --- | --- | --- |
| 双前缀 | `/api/master-data/master-data/{materials,uoms,samples,suppliers}` | `svc/portal/src/modules/graphql_mutation_impls.rs:237`（GraphQL 物料写入）；`svc/erp/src/modules/material.rs:76` 的 409 文案对外宣告它是唯一写入口 | 权威写入口（2026-12-05 拍板） |
| 扁平前缀 | `/api/master-data/{uoms,samples, dict-types, score, trending, version/diff, permissions/resource, continuity/plans, recovery/points, data-products, lifecycle/policies, metadata/search}` | `apps/web/src/api/master-data/masterData.ts`（`BASE=/master-data` + `/uoms`）等 | v74 扁平契约补齐，前端 apiClient 直打 |
| 版本化前缀 | `/api/master-data/{mdm-v54…mdm-v60, kg-v53, quality-v51}/…` | `apps/web/src/api/master-data/{versioning,governance,quality,commercial,disasterRecovery,knowledgeGraph,semanticSearch,aiGovernance}.ts` 共 8 个文件 | 版本化特性域，前端按版本号调用 |

同一 handler 在族间重复挂载，utoipa 单 handler 只能声明一个 path，所以另一侧必然缺文档——这就是 `check-openapi-coverage` 那 199 条 `legacy-alias` 豁免的来源（2026-12-08 已逐条登记 canonical，见 `docs/api/openapi-coverage-triage-2026-12-08.md`）。

## 为什么现在不收敛

1. **双前缀是拍板结论，不是历史残留。** `docs/data/三议题拍板-2026-12-05.md` §2 明确「写接口只保留权威侧一套」，并把 `/api/master-data/master-data/materials` 写进 ERP 409 文案对外广播。收敛要同时改拍板、改文案、改 portal，并假设外部 ERP 客户端没按这条文案改造——无法证伪。
2. **扁平与版本化都有第一方真实调用。** 前端 master 模块 8 个 api 文件按版本号调用 `mdm-v5x/kg-v53/quality-v51`，`masterData.ts` 打扁平。不是死代码，收敛必须动前端并回归页面。
3. **收益只在文档面。** 收敛最多让 199 条豁免归零；运行时正确性、可观测性、性能都不变。风险收益不划算。
4. **收敛规模被低估。** 版本化 nest 覆盖 v53–v60 七个特性域（每个 nest 十几到几十条路由），不是 8 条别名。

## 如果将来必须收敛：分阶段路线

1. **阶段一（零风险）**：前端 8 个版本化 api 文件改打 canonical 扁平路径，页面回归；此时版本化 nest 变成无调用方的别名。
2. **阶段二（低风险）**：版本化 nest 降级为 deprecated，仅保留读；注解不动，`legacy-alias` 豁免随实际消失自然收敛。
3. **阶段三（需外部确认）**：双前缀收敛。前提是拿到外部 ERP 客户端改造确认，同时改 409 文案与 `三议题拍板` 记录——这一步是翻案，不能由工程侧单方面启动。

## 硬约束（立即生效）

- 新增业务域只准挂 canonical 单一前缀；确需别名（兼容/迁移过渡）必须在 `docs/api/openapi-baseline-gaps.json` 登记 `legacy-alias` 豁免并写明 canonical 路径与移除条件。
- 反向约束同理：禁止为新端点同时开两套前缀。
