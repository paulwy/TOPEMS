# 内存态 portal 模块端点盘点（C2 第二阶段证据）

日期：2026-12-01
上游：`docs/architecture/portal-retire-candidates-evidence-2026-12-01.md`（三组 58 端点）、
`scripts/audit-portal-memory-store.py`（19 模块 / 30,807 行 / 72 锁 / 0 SQL）

## 结论

**19 个内存态模块对外挂了 245 个 REST 端点，前端与其他服务对它们的引用数都是 0。**

唯一被前端调用的 portal 路径是 `/api/portal/graphql`，而它是 GraphQL BFF 端点，由 `embedded::build_router`
提供——生产由 server（8099）的嵌入态提供，不依赖 portal 进程（8063）。

因此 C2 的零消费 HTTP 入口总数是 **245 + 58 = 303**，不是 58；把范围扩到 portal 全量 365 条路由后，
零消费的「内存态」端点是 **340 个**（见「全量口径」一节）。

但**模块代码不能当死代码删**：13 个 REST 模块虽然 HTTP 路由无人调用，其函数仍被 GraphQL resolver
通配导入复用（`use crate::modules::<x>::*;`，`cargo check -p topems-portal` 无 unused-import 警告，
证明导入确实被使用）。正确的退役档位是「删 HTTP 路由注册、保留模块函数」，而不是整目录删除。

## 盘点表

19 个模块合计 **30,807 行**、**72 把锁**、**245 个 REST 端点**；其中 REST·零消费 13 个模块 / 245 个端点，GraphQL·活 6 个模块。

| 模块 | 行数 | 锁 | REST 端点 | 前端引用 | 其他服务引用 | GraphQL 引用 | 判读 |
|---|---:|---:|---:|---:|---:|---:|---|
| `ai_ops` | 2,203 | 4 | 24 | 0 | 0 | 3 | REST·零消费（GraphQL 复用） |
| `deep_federation` | 2,092 | 4 | 20 | 0 | 0 | 3 | REST·零消费（GraphQL 复用） |
| `deployment_manager` | 2,338 | 2 | 26 | 0 | 0 | 3 | REST·零消费（GraphQL 复用） |
| `edge_computing` | 1,442 | 5 | 14 | 0 | 0 | 3 | REST·零消费（GraphQL 复用） |
| `graphql_ai_assist` | 1,751 | 4 | 0 | 0 | 0 | 6 | GraphQL·活 |
| `graphql_enterprise_security` | 866 | 4 | 0 | 0 | 0 | 6 | GraphQL·活 |
| `graphql_federation` | 2,793 | 4 | 0 | 0 | 0 | 7 | GraphQL·活 |
| `graphql_federation_runtime` | 344 | 1 | 0 | 0 | 0 | 7 | GraphQL·活 |
| `graphql_security` | 1,285 | 4 | 0 | 0 | 0 | 7 | GraphQL·活 |
| `graphql_subscription_enhanced` | 804 | 2 | 0 | 0 | 0 | 6 | GraphQL·活 |
| `intelligent_gateway` | 1,858 | 1 | 12 | 0 | 0 | 3 | REST·零消费（GraphQL 复用） |
| `orchestration` | 1,595 | 3 | 19 | 0 | 0 | 3 | REST·零消费（GraphQL 复用） |
| `persisted_query` | 1,589 | 5 | 21 | 0 | 0 | 3 | REST·零消费（GraphQL 复用） |
| `query_optimizer` | 1,544 | 4 | 17 | 0 | 0 | 3 | REST·零消费（GraphQL 复用） |
| `realtime_processing` | 1,766 | 7 | 19 | 0 | 0 | 3 | REST·零消费（GraphQL 复用） |
| `security_v1` | 1,608 | 2 | 16 | 0 | 0 | 3 | REST·零消费（GraphQL 复用） |
| `streaming_processing` | 1,914 | 9 | 23 | 0 | 0 | 3 | REST·零消费（GraphQL 复用） |
| `subscription_manager` | 1,203 | 3 | 13 | 0 | 0 | 3 | REST·零消费（GraphQL 复用） |
| `version_control` | 1,812 | 4 | 21 | 0 | 0 | 3 | REST·零消费（GraphQL 复用） |

## 判据

**REST 端点解析**：`svc/portal/src/embedded.rs` 的 `.route("...", method(modules::<m>::<h>))`，跨行匹配，
命中 245 条，全部落在 `/api/portal/<模块连字符名>/...`。

**消费方检索（三层，全为 0）**：

1. 前端 `apps/*/src/**/*.{ts,tsx,vue,js}`（排除 `node_modules` / `generated/` / `dist`）：
   `/api/portal/` 仅 3 处，均为 `/api/portal/graphql`（`sw.ts:220`、`api/client.ts:447` 注释、`api/bff/index.ts:91` 注释）。
2. 其他服务（`svc/` `lib/` `scripts/` `deploy/` `ops/` 下的 `.rs/.sh/.yml/.toml/.conf`，排除 portal 自身）：
   命中 0。
3. 全仓字面量命中（如 `portal/deployment-manager`）只有两类来源：模块自身文件里的注释/示例、
   `packages/shared-types/src/generated/openapi.d.ts`（类型投影，不是调用方）。

**GraphQL 复用判定**：`use crate::modules::<m>::*;` 出现在 `graphql_mutation_impls.rs` /
`graphql_mutation_admin.rs` / `graphql_subscription_impls.rs` / `graphql_query_impls.rs` 等文件。
未使用通配导入会触发 `unused_imports` 警告，而 `cargo check -p topems-portal` 干净——说明至少有一个符号被真实引用。

## 退役档位（修正 C2）

| 层 | 结论 | 依据 |
|---|---|---|
| HTTP 路由层（303 端点） | 可退役 | 前端/其他服务引用 0；生产 nginx 全部指向 8099，8063 无入站 |
| 模块函数（19 模块 / 30,807 行） | 保留 | 13 个被 GraphQL resolver 复用；6 个 `graphql_*` 本身就是 GraphQL 实现 |
| portal 进程（8063） | 待确认后退役 | 唯一活端点 `/api/portal/graphql` 已由 server 嵌入态覆盖；前置仍是「部署环境无外部直连 8063」 |

删路由的影响面是可评估的：`.route()` 共 245 条 + 对应 handler 包装，`cargo check` 与
`cargo test -p topems-portal` 可验证；`openapi.d.ts` 需要重新生成（当前类型里仍保留这些端点）。

## 复跑

```bash
python3 scripts/audit-memory-store-endpoints.py            # 表格
python3 scripts/audit-memory-store-endpoints.py --json      # 机器可读
python3 scripts/audit-memory-store-endpoints.py --check     # 断言 REST 端点仍零消费
python3 scripts/audit-memory-store-endpoints.py --selftest  # 5/5 解析与判读自证
python3 scripts/audit-memory-store-endpoints.py --all       # portal 全量 365 条路由
```

`--check` 的语义：一旦某个 REST 模块出现前端或其他服务调用方，就判红——这时该模块不能再按
「HTTP 可退役」处置，必须重新评估。

## 全量口径（`--all`：portal 全部 365 条路由）

把范围从 19 个内存态模块扩到 portal 全部 64 个模块，形状比预想的更集中：

| 类别 | 模块数 | 端点数 | 说明 |
|---|---:|---:|---|
| 内存态·零消费 | 25 | **340** | 0 条 SQL，前端与其他服务引用 0；13 个是主表 REST 模块、4 个本次补盘、8 个演示型小模块 |
| 有库访问 | 8 | 25 | 端点最多的 `help`(10)、`dashboard`(5)、`todos`(4)、`quick_actions`(4)、`aggregation`(2) |
| 无 HTTP 入口（GraphQL 侧） | 31 | 0 | `graphql_*` / `query_governance` / `rate_limiting` 等，挂在 `/api/portal/graphql` |

关键数字：**365 条路由中，前端引用 0 条**。唯一一处「其他服务引用」是
`svc/unified-core/src/routes/mod.rs:14` 的注释（说明 help 已迁到 portal），不是调用。

本次补盘的 6 个模块（66 端点）与 19 个基线同族，全部 0 SQL：

| 模块 | 行数 | 端点 | 数据来源 |
|---|---:|---:|---|
| `gateway_monitoring` | 2,032 | 22 | `Mutex<Vec<Metric>>` 全局 store |
| `gateway_security` | 1,988 | 19 | `GatewaySecurityStore`（Mutex 字段） |
| `adaptive_execution` | 1,655 | 15 | `OnceLock` + `Mutex` 内层 |
| `schema_versioning` | 1,660 | 10 | 目录 6 文件，纯计算 + 内存 types |

另外 8 个是「演示型」小模块，端点数少但形态一样：`announcements`(7) / `monitoring`(5) /
`navigation`(5) / `settings`(5) / `notifications`(3) / `search`(2) / `services`(1) / `user`(1)。
它们的名字恰好是门户首页最常用的功能区，但全部 0 SQL——公告、通知、用户设置、全局搜索
都只写内存，进程重启即丢。

`gateway_monitoring` 值得单说：22 条路由**全是 GET**，唯一写入方 `record_metric` 由它自己的
POST handler 触发。端点零消费 → 没有写入 → 读取端点返回的永远是空集/默认值。
这是「自循环」形态：数据源就是它自己的 HTTP 面。

## 未决

1. 245 条 `.route()` 的实际删除未执行：属于代码改造，需要连带处理 handler、`openapi.d.ts` 生成物与
   GraphQL 复用边界，等退役窗口确认后再做。
2. 全量 340 个内存态端点的写入路径未逐个确认。`gateway_monitoring` 已证明是自循环；
   其余模块若存在同样的「写入只由自身端点触发」结构，则不仅是端点无用，连内存里的数据都不存在。
