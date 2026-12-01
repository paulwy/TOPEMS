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
python3 scripts/audit-memory-store-endpoints.py --writers     # 写入路径（启发式，见上节）
```

`--check` 的语义：一旦某个 REST 模块出现前端或其他服务调用方，就判红——这时该模块不能再按
「HTTP 可退役」处置，必须重新评估。

## 全量口径（`--all`：portal 全部 365 条路由）

把范围扩到 portal 全部 64 个模块后，340 个零消费端点要按「数据从哪来」再分三类——
只数「0 条 SQL」会得出错误结论：0 SQL 既可能是内存 store，也可能是 HTTP 转发。

| 类别 | 模块数 | 端点数 | 说明 |
|---|---:|---:|---|
| 内存态（Mutex / OnceLock store） | 17 | 313 | 19 模块基线里的 13 个 + 本次补盘的 4 个 |
| BFF 转发（HTTP 调下游） | 3 | 12 | `announcements`(19 处 http_client→ERP) / `notifications` / `search` |
| 纯静态（无 store、无 HTTP） | 5 | 17 | `monitoring` / `navigation` / `settings` / `services` / `user` |

> 修正：本文件早先把这 8 个小模块一律写成「只写内存，重启即丢」，是错的。
> `announcements` 实际是 `POST {erp}/api/erp/announcements` 的代理，不持有数据；
> `monitoring/navigation/services/settings/user` 是纯常量返回，连内存都不写。
> 它们的共同点只有一条：**都不拥有数据**，且端点零消费。

本次补盘的 4 个模块（66 端点）全部是内存态、0 SQL：

| 模块 | 行数 | 端点 | store |
|---|---:|---:|---|
| `gateway_monitoring` | 2,032 | 22 | `Mutex<Vec<Metric>>` |
| `gateway_security` | 1,988 | 19 | `GatewaySecurityStore`（Mutex 字段） |
| `adaptive_execution` | 1,655 | 15 | `OnceLock` + `Mutex` 内层 |
| `schema_versioning` | 1,660 | 10 | 目录 6 文件，纯计算 + 内存 types |

`gateway_monitoring` 的单模块闭环：22 个端点里含**两个写入端点**
（`POST .../gateway-monitoring/metrics` → `record_metric`，`POST .../traces` → `start_trace`），
而这两个函数在模块外的调用点为零——`graphql_persisted_queries.rs` 里的 `start_trace`
来自 `graphql_monitoring`，不是它。端点零消费 → 无人写入 → 读取端点恒返回空集。
这不是「数据存在但没人查」，是「数据根本不会产生」。

### 66 端点逐路由明细（2026-12-01 复核）

模块级复核（`audit-memory-store-endpoints.py --all`）：四模块 **SQL 0、HTTP 转发 0、前端引用 0、其他服务引用 0**；判读均为「内存态·零消费（GraphQL 复用）」，GraphQL 侧为 `use crate::modules::<m>::*;` 通配导入（复用边界待编译器定论，见下节未决）。路径前缀均为 `/api/portal/`。

#### `gateway_monitoring`（22）

| 方法 | 路径 | handler |
|---|---|---|
| GET | `gateway-monitoring/anomalies` | `get_anomalies_handler` |
| POST | `gateway-monitoring/anomaly/detect` | `detect_anomalies_handler` |
| POST | `gateway-monitoring/anomaly/model` | `create_model_handler` |
| PUT | `gateway-monitoring/anomaly/model/{id}` | `update_model_handler` |
| POST | `gateway-monitoring/anomaly/model/{id}/train` | `train_model_handler` |
| GET | `gateway-monitoring/anomaly/models` | `get_models_handler` |
| GET | `gateway-monitoring/anomaly/summary` | `get_anomaly_summary_handler` |
| GET | `gateway-monitoring/dashboard` | `get_dashboard_handler` |
| GET | `gateway-monitoring/health` | `get_health_handler` |
| POST | `gateway-monitoring/metric` | `record_metric_handler` |
| GET | `gateway-monitoring/metric/{metric_name}/history` | `get_metric_history_handler` |
| GET | `gateway-monitoring/metrics` | `get_metrics_handler` |
| GET | `gateway-monitoring/performance` | `get_performance_handler` |
| GET | `gateway-monitoring/slow-queries` | `get_slow_queries_handler` |
| POST | `gateway-monitoring/threshold` | `set_threshold_handler` |
| GET | `gateway-monitoring/thresholds` | `get_thresholds_handler` |
| POST | `gateway-monitoring/trace/end` | `end_trace_handler` |
| POST | `gateway-monitoring/trace/resolver` | `add_resolver_timing_handler` |
| POST | `gateway-monitoring/trace/start` | `start_trace_handler` |
| GET | `gateway-monitoring/trace/{id}` | `get_trace_handler` |
| GET | `gateway-monitoring/traces` | `list_traces_handler` |
| POST | `gateway-monitoring/traces/export` | `export_traces_handler` |

#### `gateway_security`（19）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `gateway-security/access/evaluate` | `evaluate_access_handler` |
| POST | `gateway-security/access/grant` | `grant_access_handler` |
| GET | `gateway-security/access/policies` | `list_access_policies_handler` |
| POST | `gateway-security/access/policy` | `create_access_policy_handler` |
| POST | `gateway-security/access/simulate` | `simulate_access_handler` |
| DELETE | `gateway-security/access/{id}` | `revoke_access_handler` |
| GET | `gateway-security/audit/actor/{id}` | `get_audit_by_actor_handler` |
| POST | `gateway-security/audit/export` | `export_audit_handler` |
| GET | `gateway-security/audit/query` | `query_audit_handler` |
| GET | `gateway-security/audit/resource/{type}/{id}` | `get_audit_by_resource_handler` |
| GET | `gateway-security/audit/summary` | `get_audit_summary_handler` |
| POST | `gateway-security/audit/write` | `write_audit_handler` |
| POST | `gateway-security/authenticate` | `authenticate_handler` |
| GET | `gateway-security/incidents` | `get_incidents_handler` |
| GET | `gateway-security/permissions/user/{id}` | `get_user_permissions_handler` |
| POST | `gateway-security/policies` | `create_security_policy_handler` |
| GET | `gateway-security/policies` | `list_security_policies_handler` |
| PUT | `gateway-security/policies/{id}` | `update_security_policy_handler` |
| POST | `gateway-security/validate-token` | `validate_token_handler` |

#### `adaptive_execution`（15）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `adaptive-execution/analyze` | `analyze_query_handler` |
| POST | `adaptive-execution/execute` | `execute_adaptive_query_handler` |
| POST | `adaptive-execution/execution/configure` | `configure_strategy_handler` |
| GET | `adaptive-execution/execution/metrics` | `get_execution_metrics_handler` |
| GET | `adaptive-execution/execution/profile/{hash}` | `get_execution_profile_handler` |
| POST | `adaptive-execution/optimization/batch` | `batch_optimize_handler` |
| GET | `adaptive-execution/optimization/suggestions` | `get_optimization_suggestions_handler` |
| POST | `adaptive-execution/optimize` | `optimize_query_handler` |
| POST | `adaptive-execution/streams` | `create_stream_handler` |
| GET | `adaptive-execution/streams` | `list_streams_handler` |
| GET | `adaptive-execution/streams/metrics` | `stream_metrics_handler` |
| GET | `adaptive-execution/streams/{id}` | `get_stream_handler` |
| DELETE | `adaptive-execution/streams/{id}` | `close_stream_handler` |
| POST | `adaptive-execution/streams/{id}/subscribe` | `subscribe_stream_handler` |
| DELETE | `adaptive-execution/streams/{id}/unsubscribe` | `unsubscribe_stream_handler` |

#### `schema_versioning`（10）

| 方法 | 路径 | handler |
|---|---|---|
| POST | `schema-versioning/negotiate` | `negotiate_version_handler` |
| POST | `schema-versioning/schema/compare` | `compare_schemas_handler` |
| GET | `schema-versioning/schema/current` | `get_current_schema_handler` |
| POST | `schema-versioning/schema/detect-breaking` | `detect_breaking_changes_handler` |
| POST | `schema-versioning/schema/versions` | `publish_schema_version_handler` |
| GET | `schema-versioning/schema/versions` | `list_schema_versions_handler` |
| GET | `schema-versioning/schema/versions/{version}` | `get_schema_version_handler` |
| PUT | `schema-versioning/schema/versions/{version}/rollback` | `rollback_schema_handler` |
| GET | `schema-versioning/versions/supported` | `get_supported_versions_handler` |
| PUT | `schema-versioning/versions/{version}/deprecate` | `deprecate_version_handler` |

365 条路由里，**前端引用 0 条**。唯一一处「其他服务引用」是
`svc/unified-core/src/routes/mod.rs:14` 的注释（说明 help 已迁到 portal），不是调用。

## 写入路径分析（`--writers`，启发式）

`--writers` 试图回答「这些内存 store 的写入是否只由自身 HTTP handler 触发」：
模块内会写 store 的 pub fn（函数体内含 `.push/.insert/.extend/.entry`），再按
「限定调用 `<module>::<fn>(`」或「文件 import 了该模块且出现裸调用」找模块外调用点。

结果（25 个零消费模块）：候选自循环 6 个、有跨模块调用 12 个、无可写函数 7 个。

**但这个判据只能作参考，不能作结论**：`from_str` / `as_str` / `get_metrics` 这类通用名在
十几个模块里同名，而通配导入（`use ...::*;`）让「文件 import 了该模块 + 出现同名调用」
条件极易满足。第一版按裸名字匹配时，25 个模块里 17 个被误判为「有内部数据源」。

2026-12-01 复核四模块写路径（`--writers` + 人工核名）：

- `gateway_monitoring`：11 个写函数全部仅由自身 HTTP handler 触发，**自循环**（与上节一致）。
- `gateway_security`：13 个写函数全部仅 HTTP 触发，**自循环**。
- `schema_versioning`：2 个写函数全部仅 HTTP 触发，**自循环**。
- `adaptive_execution`：脚本唯一「有内部数据源」命中是 `as_str`——人工核对为枚举/类型的
  `&'static str` 转换方法（`adaptive_execution.rs:82/176/242`），**不是写 store 的函数**，属通用名假阳性；
  真正写 store 的 `.insert/.push` 所在函数未在模块外被限定调用。

其余 16 个内存态模块的写入链路要下结论，仍只能靠编译器（`cargo check` 的 unused 检测）或运行时探针，不能靠文本。


## 未决

1. 245 条 `.route()` 的实际删除未执行：属于代码改造，需要连带处理 handler、`openapi.d.ts` 生成物与
   GraphQL 复用边界，等退役窗口确认后再做。
2. 写入路径已复核四模块（`gateway_monitoring`/`gateway_security`/`schema_versioning` 自循环，
   `adaptive_execution` 的跨模块命中为 `as_str` 假阳性）；其余 16 个内存态模块的写入链路
   需要编译器或运行时探针才能定论，文本启发式（`--writers`）已证明不可靠，见上节。
3. GraphQL 复用边界：四模块在 resolver 侧均为 `use crate::modules::<m>::*;` 通配导入，
   文本扫描无法区分「真调用了模块函数」与「仅通配导入未使用」；删 HTTP 路由前需 `cargo check`
   unused-import/unused-function 检测或运行时探针确认模块代码是否被 GraphQL 复用。
