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

## 处置选项

| 方案 | 动作 | 影响 | 回滚 |
|---|---|---|---|
| A（推荐） | 删 16 个模块文件 + 3 个 graphql 文件里的 65 行空导入 | portal 少 28,639 行；`cargo check`/门禁/看板行为不变 | `git revert` 即可恢复，代码留在 git 历史 |
| B | 保留文件，把 `#![allow(dead_code)]` 换成 `#[cfg(feature = "reserved-v5x")]` | 未启用模块不进编译，`cargo check` 能看见「有人偷用」 | 改一遍属性即可 |
| C | 不动 | 死代码继续参与编译、继续误导后续审计 | - |

A 与 B 的差别只在「代码是否留在工作树」：A 让仓库变小、审计口径干净；B 保留现场但要长期维护 feature 门。
两者都不影响运行——这些模块今天就没有任何调用方。

**前置条件对 A 不成立也不会翻车**：唯一的外部入口是 `/api/portal/graphql`（由 server 嵌入态提供），
而它不经过这 16 个模块。`schema_versioning` 被 `graphql_schema_builder` 调用，不在此列，保留。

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
