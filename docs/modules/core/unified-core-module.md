# Unified Core 模块技术文档

> 文档状态：2026-11-07 新增（W6-B 批次 1）
> 代码入口：[svc/unified-core/src/routes/mod.rs](../../../svc/unified-core/src/routes/mod.rs)
> API 参考：[docs/api/API_CORE.md](../../api/API_CORE.md)

## 1. 概述

Unified Core 是模块化单体的核心域，承载 IAM（认证/用户/角色/权限/岗位）、工作流（flow）、文档（doc）、文件（file）、审计（audit）、订阅（subscription）、特性开关与迁移管理等能力。独立部署端口 **8000**；嵌入 BFF 时随 `:8099` 提供。

## 2. 入口与路由

| 项 | 值 |
|---|---|
| 独立端口 | 8000 |
| 业务前缀 | `/api/core`（双轨 `/api/v1/core` 已随批 4 退役，仅保留历史别名） |
| 健康/元信息 | `GET /health`、`GET /api`、`GET /api/plugins/health`、`GET /api/monitor/health`、`GET /metrics` |
| 子路由 | `/api/core/iam/*`、`/api/core/flow/*`、`/api/core/file/*`、`/api/core/doc/*`、`/api/core/audit/*`、`/api/core/subscription/*`、`/api/core/migration/*` |

代表性端点：

| 分组 | 端点 | 权限门 |
|---|---|---|
| IAM 认证 | `POST /api/core/iam/auth/login`、`/register`、`/refresh`、`/logout`、`ANY /verify` | 公开（登录/注册/刷新） |
| IAM 用户/角色 | `GET /api/core/iam/*` 读接口 | `iam:read` |
| IAM 写操作 | `POST/PUT/DELETE /api/core/iam/*` | `admin:iam:write` / `admin:iam:delete` |
| 工作流 | `/api/core/flow/*`（定义、实例、任务） | `workflow:read` / `workflow:write` |
| 文档 | `/api/core/doc/*` | `doc:read` / `doc:write` / `doc:admin` |
| 文件 | `/api/core/file/*`（上传、下载、列表） | auth + 模块内校验 |
| 审计 | `/api/core/audit/*` | `system:audit` |
| 订阅 | `/api/core/subscription/*` | `subscription:read` |
| 特性开关 | `/api/core/feature-flags/*` | `system:read` / `system:write` |

> 权限声明分别位于 `svc/unified-core/src/routes/{iam,flow,feature_flag}.rs`、`modules/doc/handlers.rs`、`modules/audit/mod.rs`、`routes/subscription.rs`。

## 3. 数据表（schema `iam` / `core` / `shared`）

| schema | 代表表 |
|---|---|
| `iam` | `users`、`roles`、`positions`、`user_roles`、`user_positions`、`position_roles`、`position_permissions`、`resource_permissions`、`data_permissions`、`permission_templates`、`permission_audit_logs`、`auth_sessions`、`password_reset_tokens`、`tenant_users`、`user_access_logs`、`dynamic_data`、`schema_registry`、`*_dashboard_snapshots` |
| `core` | `core_plugins`、`core_plugin_versions`、`core_plugin_instances`、`core_tenant_plugins`、`core_plugin_permissions`、`core_plugin_navigation`、`core_plugin_pricing`、`core_plugin_reviews`、`core_plugin_categories`、`knowledge_bases`、`knowledge_documents`、`knowledge_chunks`、`knowledge_qa_history`、`ai_conversations`、`ai_faqs`、`user_preferences` |
| `shared` | `audit_logs` |

## 4. 已知约束

- 2026-10 已删除 23 个业务镜像模块，独立模式下 24 条业务投影路由停挂；`/api/monitor/health` 仅作为健康聚合入口，monitor 业务权威仍在独立服务 `svc/monitor`（8095）。
- `feature_flag`、`permission` 等中间件在 `svc/unified-core/src/middleware/`，不要在路由层新增「空壳路由 + 中间件占位」模式。
- 路由前缀修改会影响 BFF 与前端 `services.core` 契约，变更前必须同步 `docs/api/API_CORE.md` 与 OpenAPI 聚合产物。
