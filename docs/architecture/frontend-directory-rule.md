# 前端目录归属规约（P3-14）

> 目的：**新增一个目录时，不用问人也能判断它该放哪**；放错了有门禁挡。
> 归属表由 `node scripts/check-api-domain-uniqueness.mjs --explain` 生成，本文档只补充判定逻辑，不手抄明细。

## 1. 先判定它是什么

前端目录只有四类身份，判定顺序从上到下，命中即停：

| #   | 身份               | 判定问题                                                                                                                    | 落地位置                                               |
| --- | ------------------ | --------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------ |
| 1   | **后端服务客户端** | 后端有一个同名服务（`config/services.yaml` 的 29 个 name 之一，或 6 个虚拟服务 iam/file/doc/flow/automation/communication） | `src/api/<服务名>/`                                    |
| 2   | **横切 API**       | 一次调用跨 ≥2 个服务，或不是某个服务的专属入口                                                                              | `src/api/<概念>/` 且登记进 `ALLOWLIST`（必须写理由）   |
| 3   | **页面/运营产物**  | 只服务于少数页面，无复用意图                                                                                                | 就地放在 `components/<域>/` 里，不进 `api/`            |
| 4   | **运行时能力**     | 不产生 HTTP 请求（加载器、路由、状态、离线、加密）                                                                          | `src/lib/`；有独立生命周期的重型能力进 `src/services/` |

**关键区分**：`api/` 的语义是「对后端的调用」，**不是「后端服务的镜像」**。因此不存在"必须一个服务对一个目录"的硬约束，存在的是"一个客户端键（`apiClient.xxx`）只能有一个主域目录"——由门禁保证。

## 2. `src/api/` 的归属表

跑 `node scripts/check-api-domain-uniqueness.mjs --explain` 输出当前 42 个目录的「目录 → 主客户端 → 性质」。三类性质的含义：

- **服务域**：目录名对应一个后端服务，主客户端就是该服务的键。
- **子域**（`SUBDOMAINS`）：同一后端域下的功能分目录（`asset`→`erp`、`im`/`mail`/`notification`→`communication`）。声明在脚本里而不是靠名字猜。
- **横切**（`ALLOWLIST`）：跨域聚合，必须写理由；理由是 `Map` 的值，空字符串直接 FAIL。

### 为什么横切目录不搬到 `lib/`

审计初稿建议把 `bff/consolidation/template/shared` 移到 `lib/` 或 `services/`。实测这四个目录**都在 `api/` 里发 HTTP 请求**（`api/bff` 是 GraphQL 入口、`api/shared` 是附件/评论/收藏、`api/template` 打 doc+flow、`api/consolidation` 打主数据），搬到 `lib/` 只会让"HTTP 调用层"被劈成两半，`lib/` 里出现一批 `axios` 直连——比现在更难守。

真正缺的不是位置，而是**判据**。所以 P3-14 落地的是：`ALLOWLIST` 从 `Set` 升级为 `Map<目录, 理由>` + 三条门禁（理由必填、目录必须存在、独占客户端时 WARN 提示可能该归位成服务目录），把"横切"从口头约定变成可执行契约。

## 3. `src/module-configs/` 的规矩

一模块一目录，目录名 = 前端 module id（`master`/`plugin`/`mes`…），内容只有该模块的**导航项 + 权限码 + 路由前缀**。

**module id 不随服务名改名**：它与后端 `svc/unified-core/src/middleware/tier_gate.rs` 的 36 域 tier 矩阵双向绑定，改名要同步 tier 配置、路由挂载与门禁三处，收益（少一个字符串）低于风险（tier 判错域 = 整模块鉴权失效）。菜单 code 与权限码才是跨端契约，已由 P3-13 归一（`master-data-*` / `plugin-registry`）。

**已迁出**：`module-configs/registry/`（Module Federation 的模块注册表，`CORE_MODULES` + `moduleRegistry`）→ `lib/plugin-loader/registry/`，唯一消费者是 `DynamicRouter.tsx`，它属于加载器不属于模块配置。`lib/plugin-loader/index.ts` 已补统一导出。

## 4. `lib/` 与 `services/` 的分界

|      | `lib/`                                                                               | `services/`                                                                     |
| ---- | ------------------------------------------------------------------------------------ | ------------------------------------------------------------------------------- |
| 内容 | 无状态工具、路由表、拦截器、加载器、格式化                                           | 有状态/有生命周期的运行时能力                                                   |
| 现状 | `apiClient.ts`、`reactQuery.ts`、`plugin-loader/`、`navigation/`、`modulePathMap.ts` | `OfflineStorage`、`OfflineSync`、`TauriApi`、`TauriAuth`、`ExternalErpAdapters` |
| 判定 | 纯函数或轻单例                                                                       | 需要初始化/清理、订阅事件、持有连接或本地库                                     |

## 5. 门禁

| 门禁                     | 拦住什么                                                                                                                | 复跑                                                                                            |
| ------------------------ | ----------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| `api-domain`             | 别名目录/别名客户端复活、目录主客户端不在 runtime 服务表、一个客户端键被多个目录当主域、死 API 层、**ALLOWLIST 无理由** | `node scripts/check-api-domain-uniqueness.mjs --gate`                                           |
| `msmap`                  | 模块 ↔ 服务映射漂移                                                                                                     | `node scripts/generate-module-service-map.mjs --check`                                          |
| `inventory`              | README/docs 统计数字失真                                                                                                | `node scripts/generate-inventory.mjs --check`                                                   |
| `menu-consistency`       | 菜单 code 前端 ↔ DB 不一致                                                                                              | `python3 scripts/audit_menu_consistency.py --verify-db --gate --dsn "dbname=topems_prod"`       |
| `permission-consistency` | 权限码三端不一致（含菜单 `permissions` JSONB）                                                                          | `python3 scripts/audit_permission_consistency.py --verify-db --gate --dsn "dbname=topems_prod"` |

全部接入 `lefthook.yml` 的 pre-commit / pre-push。

## 6. 已知未收口（如实记，不做"看起来干净"）

- `apps/web/src/api/plugin/` 自建 `createBaseAxiosClient('')` 绕开 `runtime.ts` 服务表，门禁只 WARN（它有 5 个文件、测试依赖其 mock 形态，改动需同步 plugin 页面联调）。
- `apiClient.file` 仍被 53 处直连，未收敛到 `unified-core` 的 file 虚拟服务。
- `api/workflow/` 与后端 `svc/unified-core` 的 flow 虚拟服务同名不同层，绕过 runtime 服务表（P1-4 遗留的"半归位"）。
- `packages/shared-components` 与 `apps/web/src/components/ui` 有 9 个重叠组件，API 不同，合并需逐组件视觉回归（见 `component-boundary.md`）。
