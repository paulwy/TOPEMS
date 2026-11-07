# Portal 模块技术文档

> 文档状态：2026-11-07 新增（W6-B 批次 1）
> 代码入口：[svc/portal/src/main.rs](../../../svc/portal/src/main.rs)、[svc/portal/src/embedded.rs](../../../svc/portal/src/embedded.rs)
> API 参考：[docs/api/API_PORTAL.md](../../api/API_PORTAL.md)

## 1. 概述

Portal 提供统一门户能力：个性化工作台、快捷入口、待办、全局搜索、帮助中心（FAQ/指南）以及 GraphQL/Federation 网关能力。独立服务端口 **8063**；嵌入 BFF（`:8099`）时由 `svc/server/src/modules/portal_real_module.rs` 装配。

## 2. 入口与路由

| 项 | 值 |
|---|---|
| 独立服务端口 | 8063 |
| 业务前缀 | `/api/portal` |
| 健康/元信息 | `GET /health`、`GET /api/health/detailed`、`GET /api/plugins/info`、`GET /api/plugins/health`、`GET /metrics` |
| SEARCH_PATH | `public, portal`（独立部署与嵌入态一致） |

主要端点（摘自 `svc/portal/src/embedded.rs`）：

| 分组 | 端点 | 说明 |
|---|---|---|
| 工作台 | `GET /api/portal/dashboard/stats`、`/dashboard/cache/stats`、`/dashboard/quick-access`、`POST /dashboard/quick-access` | 个人工作台统计与快捷入口 |
| 待办 | `GET /api/portal/todos`、`POST /api/portal/todos`、`POST /api/portal/todos/{id}`、`DELETE /api/portal/todos/{id}` | 个人待办 |
| 用户/设置 | `GET /api/portal/user`、`GET/PUT /api/portal/settings` | 当前用户信息与个人设置 |
| 服务目录 | `GET /api/portal/services` | 已注册服务清单 |
| 全局搜索 | `GET /api/portal/search` | 门户全局搜索 |
| 帮助中心 | `GET /api/portal/help/faqs`、`/help/faqs/{id}`、`/help/guides`、`/help/guides/{id}`；`POST /help/faqs`、`POST /help/guides` | 读开放；写走 `portal:admin` |
| GraphQL/网关 | `/api/portal/graphql/*`（schema/白名单/审计/自动审批/流式）、`portal.gateway_*` 配置 | 联邦与网关治理面 |

## 3. 权限与租户隔离

- 个人数据类路由（dashboard/todos/user/settings/search/help 读）为 **auth-only**，任意已认证用户仅能访问自身数据（`embedded.rs` 顶部注释明确该口径）。
- 帮助中心写操作与 GraphQL/网关管理面挂 `require_permission("portal:admin")`（见 `embedded.rs#L291`、`#L3046`）。
- 中间件链：`auth → tenant → rls`；租户上下文来自 JWT/`x-tenant-id`，查询通过 `Db` 的事务级 `SET LOCAL search_path` 隔离。

## 4. 数据表（schema `portal`）

| 主题 | 代表表 |
|---|---|
| 门户加速 | `portal_accel_configs` |
| 网关 | `gateway_routes`、`gateway_protocols`、`gateway_health_metrics`、`gateway_degradation_policies` |
| 联邦查询 | `federation_subgraphs`、`federation_query_plans`、`federation_transactions`、`federation_transaction_steps`、`federation_execution_logs`、`federation_compensation_logs` |
| GraphQL 治理 | `graphql_schema_versions`、`graphql_streams`、`graphql_stream_subscribers`、`graphql_execution_metrics`、`graphql_execution_profiles`、`graphql_breaking_changes`、`graphql_suggestions`、`graphql_version_negotiations`、`graphql_optimization_history` |
| 智能路由 | `intelligent_gw_routing_table`、`intelligent_gw_affinities`、`intelligent_gw_conflicts`、`intelligent_gw_stitch_plans`、`intelligent_gw_stitch_logs` |

> 注意：帮助中心 `core_faqs` / `core_guides` / `core_guide_lessons` / `core_guide_progress` 的权威数据在 **public** schema；`portal` schema 下的同名副本在生产已全 0 行并废弃，因此 SEARCH_PATH 必须 `public` 在前。

## 5. 已知约束

- `portal.federation_* / gateway_*` 等运行期建表定义仍存在于 `svc/portal` 的 schema 防御逻辑中，属 W2-D 中危 16 张的待处置范围；修复顺序必须是「先删代码建表定义，再前向迁移 DROP」。
- 修改 `SEARCH_PATH` 顺序会改变同名表解析结果，禁止单独调整本模块顺序。
