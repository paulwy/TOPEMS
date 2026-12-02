# 16 个内存态 portal 模块的写入链路定论（C2 第三阶段证据）

日期：2026-12-01
上游：`docs/architecture/memory-store-modules-inventory-2026-12-01.md`（66 端点补盘、311 条路由删除）、
`docs/architecture/portal-endpoint-coverage.md`

## 结论

1. **16 个内存态模块（28,639 行）在 `topems-portal` crate 内没有任何使用者。** 不是「只有已删的 REST handler 在用」，
   而是「连 GraphQL 都没用」——编译器证据：同时移除 16 个模块声明与 3 个 graphql 文件里的 65 行导入后，
   `cargo check -p topems-portal --all-targets` 返回 **rc=0 / 0 error / 0 warning**。
2. **因此写入链路全部断开**：147 个「push/insert 类」写 store 函数的外部调用点数为 0，环内互调也是假象（见「同名假阳性」）。
   内存 store 的唯一理论写入者是被删的 311 条 REST 路由，数据不会产生。
3. **此前「13 个模块被 GraphQL 复用」的结论是错的**，错在判据：这些模块首行都带 `#![allow(dead_code)]`，
   而 `use crate::modules::<m>::*;` 这种 glob 导入不受 `unused_imports` 检查——「cargo check 干净」被误读成了「有复用」。
4. **唯一活模块是 `schema_versioning`**（无 `allow(dead_code)`）：`init_schema_versioning ← graphql_schema_builder.rs:69`。

## 判据一：deprecated 探针（给符号加 `#[deprecated]`，看谁真的调用）

`#[deprecated]` 对 pub 项、跨模块、跨 crate 都生效，每个**真实调用点**产生一条 `use of deprecated` 警告，
精确到 `文件:行:列`。这是编译器级判据，不存在「同名误命中」。

| 模块 | 行数 | 写 store 的 pub fn | 模块外调用点 | `allow(dead_code)` |
|---|---:|---:|---:|:--:|
| `adaptive_execution` | 1,655 | 0 | 0 | Y |
| `ai_ops` | 2,203 | 14 | 0 | Y |
| `deep_federation` | 2,092 | 10 | 0 | Y |
| `deployment_manager` | 2,338 | 10 | 0 | Y |
| `edge_computing` | 1,442 | 8 | 0 | Y |
| `gateway_monitoring` | 2,032 | 13 | 0 | Y |
| `gateway_security` | 1,988 | 12 | 0 | Y |
| `intelligent_gateway` | 1,858 | 0 | 0 | Y |
| `orchestration` | 1,595 | 11 | 0 | Y |
| `persisted_query` | 1,589 | 13 | 0 | Y |
| `query_optimizer` | 1,544 | 9 | 0 | Y |
| `realtime_processing` | 1,766 | 10 | 0 | Y |
| `schema_versioning` | 1,666 | 0 | 0 | - |
| `security_v1` | 1,608 | 8 | 0 | Y |
| `streaming_processing` | 1,914 | 9 | 0 | Y |
| `subscription_manager` | 1,203 | 11 | 0 | Y |
| `version_control` | 1,812 | 9 | 0 | Y |

「写函数 = 0」的三项不是「不写」：`adaptive_execution` 的写入是 `inner.field = ...` 赋值式（`Mutex<Inner>` 解引用后赋值），
不在 `push/insert/extend` 判据内。所以另做了一次**全符号**探针：把每个模块的 `pub fn` + `pub struct/enum/trait/const/static/type`
全部标 deprecated（17 模块共 1,392 个符号），得到的外部引用只有一条：

```
schema_versioning::init_schema_versioning  ←  modules/graphql_schema_builder.rs:69
```

其余 16 个模块的外部引用为 0。

### 探针自身的反向验证

- **正向**：给 `graphql_helpers::invalidate_cache`（确定被 3 个 graphql 文件调用）加标记 → 8 条外部警告，
  含 3 条落在 `use crate::modules::graphql_helpers::{invalidate_cache}` 导入行、5 条落在调用行 → 探针能看见跨文件/导入行。
- **负向**：给 `ai_ops::RoutingRule` 加标记 → 32 条警告全在 `ai_ops.rs` 自身，模块外 0 条 → 与「该类型无人使用」一致。
- **同名陷阱**：只比函数名末段时，`as_str`/`from_str`/`new`/`invalidate_cache` 这类通用名会把别的模块的调用点算过来
  （第一版把 13 条 peer 调用误判成「内存态模块互相调用」）。最终版改为「模块全路径 + 函数名」双条件匹配，
  peer 调用归零——所谓「环内互调」也是同名假象。

## 判据二：交叉验证（把模块从编译树里摘掉，看是否还编得过）

不依赖探针的间接推理，直接做减法：

1. 注释 `modules/mod.rs` 里 16 行 `pub mod <m>;` → `cargo check` 报 49 个 `E0432: unresolved import`，
   **全部**来自 3 个文件的 glob 导入（`graphql_mutation_admin.rs` / `graphql_mutation_impls.rs` / `graphql_subscription_impls.rs`），
   **没有一条**是「找不到某个函数/类型」——说明这些导入是空的。
2. 同时注释掉那 65 行 `use crate::modules::<m>::*;` → **rc=0 / 0 error / 0 warning**。

第 2 步就是「可删」的直接证明：删掉 16 个模块文件（28,639 行）+ 65 行空导入，portal crate 照常编译，
且不会产生任何新的 dead-code 或 unused 警告。

## 为什么之前的判据错了

| 机制 | 后果 |
|---|---|
| 16 个模块首行 `#![allow(dead_code)]`（注释 `Reserved: V52–V60 模块，待业务接入后启用`） | 「无使用者」被 lint 关掉了，`cargo check` 永远干净 |
| `use crate::modules::<m>::*;` 是 glob | glob 的未使用**不报** `unused_imports`，只有显式导入才报 |
| `--writers` 按裸名字匹配 | `as_str`/`from_str`/`new`/`invalidate_cache` 在十几个模块同名，通配导入让条件极易成立 |

三者叠加，得到「cargo check 干净 = 被 GraphQL 复用」这个错误推断。正确的判据只有两个：
**符号级的 deprecated 探针**，和**移除后的编译结果**。

## 处置：方案 A 已执行（2026-12-01）

```text
删除 svc/portal/src/modules/{16 个模块}.rs                28,639 行
删除 modules/mod.rs 里 16 行 pub mod
删除 graphql_mutation_admin/impls/subscription_impls 里 49 行 use crate::modules::<m>::*;
保留 modules/schema_versioning/（唯一活模块）
```

验证（删除后全部通过）：

| 检查 | 结果 |
|---|---|
| `cargo check -p topems-portal --all-targets` | rc=0，0 error，0 warning |
| `cargo test -p topems-portal --all-targets` | 38 passed，0 failed（含 `retired_routes` 探针） |
| `scripts/audit-memory-store-endpoints.py --check` | PASS（17 模块 REST 路由 0 残留，挂回即红仍生效） |
| `scripts/audit-portal-frontend-coverage.mjs --gate` | PASS（未接 64 = 基线 64） |
| 门禁看板 `--skip-heavy` | 50 条红 0 条 |

回滚方式：`git revert <commit>`；删除的文件都在 git 历史里，无数据损失。
`schema_versioning` 未动——它被 `graphql_schema_builder::init_schema_versioning` 调用，是唯一有活引用的模块。

**业务含义**：V52–V60 那批「Reserved 待业务接入」的网关/联邦/优化模块，从今天起需要重新开发才能启用；
如果哪天要启用，从 git 历史取回对应文件 + 恢复 `pub mod` 与导入即可。

## 删除后收尾（2026-12-01）

删除动作本身没留下守卫：模块文件不在了，`audit-memory-store-endpoints.py --check` 只守路由层，
`audit-portal-memory-store.py --gate` 把「减少」当 PASS——等于**谁把 `ai_ops.rs` 加回来也不会红**。这一轮补齐：

| 项 | 处置 | 结果 |
|---|---|---|
| `scripts/ci/portal-memory-store-baseline.json` | 拆两段：`modules` = 现存 6 个 `graphql_*`；`deleted` = 已删 16 个（留原行数/锁数作指纹） | `module_count=6`、`deleted_count=16` |
| `scripts/audit-portal-memory-store.py --gate` | 新增 `gate_verdict()`：`deleted` 里的模块文件重新出现 → FAIL（backflow） | 反向探针放回 `ai_ops.rs` → rc=1 + 恢复指引；删掉后 rc=0 |
| 同脚本 `--selftest` | 3 态 → 6 态（+ gate 放行 / 回流 / 新增） | 6 态全 ok |
| `scripts/ci/runtime-ddl-baseline.json` | `--update-baseline` 核销 `gateway_security.rs` 条目 | 重跑 OK，无下降项 |
| `scripts/ci/openapi-annotation-baseline.json` | 删掉 16 模块的 32 条 `portal:<mod>:read/write` 豁免码（删前全仓校验 0 引用） | portal 条目 59→27、total 462→430；`audit_permission_consistency.py --gate` PASS（427 条已知漂移） |
| `svc/portal/tests/{ai_ops,deployment}_v60_integration.rs` | 删除（共 901 行）——纯打 `/api/portal/aiops-v60/*`、`/api/portal/deploy-v60/*`，端点已全删 | `cargo test -p topems-portal --all-targets` rc=0 |
| `lefthook.yml` 注释 + `scripts/dev/install-deps.sh` | 19 模块 → 6 现存 + 16 已删；`RUST_LOG` 去掉 `portal::intelligent_gateway=debug` | 注释/日志，行为不变 |

**为什么不把 v60 测试改成「已删端点必须 401」**：auth 中间件先于 routing，未知路径本来就返回 401，
这种断言对任意随机路径都成立，属于空断言。`retired_routes.rs` 之所以有效，是因为它直接对 `Router`
断言 `has_routes`，不经过中间件，能真正区分路由是否存在。

## 复跑

```bash
# 写函数视角（push/insert 类），精确匹配模块全路径
python3 scripts/probe-portal-writer-callers.py

# 全符号视角（pub fn + struct/enum/trait/const/...），查「模块被外部用到的全部符号」
python3 scripts/probe-portal-writer-callers.py --all-items

# 单模块
python3 scripts/probe-portal-writer-callers.py --only ai_ops --json
```

脚本只改工作区文件、跑完必定写回原文（`try/finally`），不做任何 git 操作。
