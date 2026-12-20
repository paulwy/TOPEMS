# route-graph

用 AST 追踪 TOPEMS 里 axum `Router` 的变量流向，抽取出**实际挂载**的 HTTP 路由。

替代 `scripts/dev/extract-live-routes.py`（正则 + 作用域猜测）。正则版只能看到
`.route("路径", …)` 字面量，路径前缀靠 `CRATE_PREFIX` 表和若干特判硬凑，跨函数、
跨语句、跨 crate 的挂载一律丢失，实测假阳性 3.4%、且漏掉 189 条真实路由。

## 做了什么

按 crate 解析全部 `svc/*`、`lib/*` 的 `.rs`，把每个函数体还原成一张「路由链图」：

- `.route(path, handler)` → 记录方法与子路径
- `.nest(seg, expr)` → 记录子链与挂载段
- `.merge(expr)` → 记录并入的子链
- `.layer / .with_state / .fallback / …` → 透传 receiver，不产生路径
- `let x = …` 绑定、`x = x.route(..)` 重赋值、`if/match/block` 分支 → 合并
- 引用解析：同作用域变量内联、`mod::create_routes()` 跨函数/跨 crate 展开

然后从「入度为 0」的 router 单元出发 DFS，逐层叠加前缀得到完整路径。漏宏生成的
route（如 `routes!`）是已知盲区，靠与正则版对比兜底。

## 用法

```bash
cargo build --release --manifest-path tools/route-graph/Cargo.toml
./target/release/route-graph --repo . --out /tmp/routes.csv --unmounted /tmp/unmounted.txt
```

输出 CSV 列：`method,full_path,path,handler,crate,file,line,perm`，
前 7 列与 Python 版一致，可直接喂给 `scripts/ci/check-openapi-coverage.cjs --live-csv`；
第 8 列 `perm` 是该路由经的权限门（2026-12-12 新增，供 Gate AG 比对注解 security）：

- `require_permission("x")` → `x`
- `require_any_permission([..] / &CONST)` → 展开后的多个码
- `require_module_access("c")` / `require_module_write("c")` → `module:c` / `module-write:c`
- `guarded(&state, "x", ..)`（MethodRouter 或 Router 包装）→ `x`
- `admin_only()` → `admin-only`
- `.layer(from_fn_with_state(_, require_permission("x")))` → `x`（递归进中间件参数）
- 空：该路由只经认证中间件或无鉴权

装配层 `svc/<crate>/src/main.rs` 里 `require_module_access("<crate>")` 包裹整组业务路由时，
AST 追不到「router 作为参数传进装配函数」的流动，`check-annotation-gate-consistency.py`
按源码事实对该 crate 补 `module:<crate>`（`main.rs` 自己的公开/系统路由不补）。

`--unmounted` 输出两类信息：

- `unmounted` —— router 单元入度为 0 且所在模块全仓零 `module::` 引用，即**死代码**
- `unreached` —— 被引用但 DFS 未走到（一般为解析盲区，需人工看）

## 前缀规则（现状）

- 路径本身以 `/api` 开头 → 视为绝对路径，不再叠加 crate 前缀
- `svc/lims` 混写：部分 route 自带 `/lims/...`，部分只写模块段
- `.nest(config.api_prefix, …)` 的段是 `Expr::Field`，值从同 crate 的
  `ServiceConfig { api_prefix: "..." }` 字面量按文件预扫描取
- 跨 crate 挂载（server 组装各模块）时，前缀以引用方的 nest 段为准

## 常量路由表展开（默认开启）

大量 stub 路由写成 `for p in NOTIF_STUB_GET { r = r.route(p, get(comm_stub)) }`，
路径来自同文件的 `const NOTIF_STUB_GET: &[&str] = &[...]`。工具会解析常量数组，并把
`for` 循环变量逐值展开；`RG_EXPAND_CONSTS=0` 可临时关闭做对比。

```bash
./target/release/route-graph --repo . --out /tmp/routes.csv
RG_EXPAND_CONSTS=0 ./target/release/route-graph --repo . --out /tmp/routes-old.csv
```

实测（2026-12-03）：关闭 6189 行 → 开启 6314 行，**净增 125 条、零减少**，全部为
`comm_stub` 兼容占位（`/api/communication/{im,notification}/...`）。这 125 条里 7 条已在
spec，120 条登记进 `docs/api/stub-routes.json`（覆盖率门禁的 `stub-compat` 设计豁免类，
线上抽验 GET/POST 均 400，存在但非对外契约）。开启后 `missed_by_ast` 由 12 降到 7
（push-config 4 条 + `POST /contacts/{id}` 1 条被补回）。

## 构建与运行（踩过的坑）

- worktree 里存在旧的 `target/release/route-graph`，直接 `./target/release/route-graph`
  会**静默跑到旧二进制**，改动看似"完全没效果"。构建与调用都请显式指定同一目录：

```bash
CARGO_TARGET_DIR=/Users/air/TOPEMS/target cargo build --release --manifest-path tools/route-graph/Cargo.toml
/Users/air/TOPEMS/target/release/route-graph --repo . --out /tmp/routes.csv
```

- 改了规则后先 `diff` 新旧 CSV，再决定是否纳入门禁；默认模式必须与历史输出逐行一致。

## 前缀口径：按 crate / 路径校准，而非全局规则

早期实现里「path 以 `/api` 开头 = 全路径」是全局规则。实测发现各 crate 写法不一致，
改用 `ABS_JOIN_CRATES`（当前只有 `finance`）：名单内的 crate 内部 `/api/...` 会与自身
前缀拼接，其余保持绝对路径。

校准方法：用 `docs/api/openapi.json` 做命中率打分（2026-12-03）。对每个 crate 比较
「绝对」与「拼接」两种口径下 live 路径命中 spec 的比例：

| crate | 绝对 | 拼接 | 采用 |
| --- | --- | --- | --- |
| finance | 509/529（96.2%） | 528/529（99.8%） | 拼接 |
| ai | 204/220（92.7%） | 200/220（90.9%） | 绝对 |
| portal | 93/101（92.1%） | 51/101（50.5%） | 绝对 |
| 其余 21 个 crate | 均高于拼接 | — | 绝对 |

整体命中率 96.72% → **97.03%**（6004/6188），finance 19 条 `ast-dropped-finance-segment`
从 `missed_by_ast` 中消除。

被实测否决的两种"通用规则"：

| 改动 | 结果 |
| --- | --- |
| 「已含当前 prefix 才视为绝对」 | 100 条错路径、丢 48 条 |
| 拼接后折叠重复 `/api` 段（`/api/api/…`→`/api/…`） | finance 修对但 ai 3 条被改错；整体命中率 95.17% |
| 跨 crate `merge` 保持父前缀 | 整体 96.58%，无净收益 |

根因是**挂载方式不同**：finance 的 `settlement_center/routes.rs` 写
`.route("/api/core/settlement-center/...")` 并 nest 到 `/api/finance`（线上真实
`/api/finance/api/core/...`）；ai 的 `create_routes` 内部已注册完整前缀，在
`ai_real_module.rs` 里是 merge 到根（注释明确"不可再 nest"），线上就是
`/api/core/ai-form/*`。纯路径规则无法区分，只能按 crate 校准。

## 尾斜杠规则：`nest(prefix)` + `route("/")` 落到裸前缀

axum 里 `Router::new().nest("/api/subscriptions", r)`，若 `r` 内注册 `route("/", post(h))`，
线上实际匹配的是 `/api/subscriptions`（裸路径），`/api/subscriptions/` 反而不存在。
旧实现 `join()` 对 `"/"` 返回 `format!("{b}/")`，把这类子路由全部拼成带尾斜杠的形态。

线上对照（b55，带 UUID 租户头）：

```text
GET  /api                     200     GET  /api/                    404
POST /api/subscriptions       500（路由存在，处理报错）   /api/subscriptions/   404
```

修正为 `join(base, "/") == base`（base 非空时）。影响 27 条路径，命中率 94.77% → 94.79%，
其中 18 条属线上 404 的假路由（crate 首页、external-erp 的 `connections/{id}` 根），
4 条是真缺口（external-erp 的 `company-mappings`、`mappings/{entity}` 的 GET/POST，线上 200），
已补影子函数进 spec。

## 跳过 `#[cfg(test)]` 模块

`lib/shared-auth` 的权限/租户中间件在测试里会起临时 Router 断言鉴权行为
（`route("/protected", post(...))`），这些不是线上路由。抽取器原先会一并扫进 CSV，
表现为「live 有 `/protected` / spec 无」的假漂移。现在 `walk_items` 跳过带 `#[cfg(test)]`
属性的 mod。

## AST 漏抽（missed_by_ast）已归零

| 类别 | 条数 | 结论 |
| --- | --- | --- |
| ~~`ast-dropped-finance-segment`~~ | ~~19~~ | 已修复（`ABS_JOIN_CRATES = ["finance"]`） |
| ~~`ast-dropped-push-config-segment`~~ | ~~4~~ | 已修复（常量数组展开，默认开启） |
| ~~`ast-dropped-core-segment`~~ | ~~3~~ | 已修复（`needs_prefix_join` 对 unified-core 的 `/api/migrations/*` 拼前缀） |
| ~~`inline-closure-not-extracted`~~ | ~~2~~ | 非闭包问题：`/analysis/{nodes,bottleneck}` 被 `/analysis/{id}` 兜底捕获，属假 spec 路径，已删 |
| ~~`alias-not-extracted`~~ | ~~1~~ | 已修复：erp 注解 path 从旧别名改为真实路径 `/erp/master-data/matching/duplicates`，删重复影子函数 |
| ~~`param-variant-not-extracted`~~ | ~~1~~ | 已修复（`POST /contacts/{id}` 随常量展开补回） |
| ~~`trailing-slash-mismatch`~~ | ~~1~~ | 已修复：`join()` 对 `route("/")` 不再补尾斜杠 |

## 实测精度（2026-12-04，b55 线上，6315 条唯一 method+path）

| 抽取器 | 条数 | 线上 404（假） | 漏掉的真实路由 |
| --- | --- | --- | --- |
| 正则 `extract-live-routes.py` | 6137 | 209（3.4%） | 189 |
| AST `route-graph` | 6315 | 104（1.6%） | 0 |

104 条假路由登记在 `docs/api/route-graph-known-gaps.json`（按 method+path 逐条实测 404），
集中在 crate 首页路由（`/api/ai` 等 15 条）、notification/channels 子链未挂载、
external-erp 的 `connections/{id}` 根路由。
