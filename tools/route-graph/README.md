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

输出 CSV 列与 Python 版一致：`method,full_path,path,handler,crate,file,line`，
可直接喂给 `scripts/ci/check-openapi-coverage.cjs --live-csv`。

`--unmounted` 输出两类信息：

- `unmounted` —— router 单元入度为 0 且所在模块全仓零 `module::` 引用，即**死代码**
- `unreached` —— 被引用但 DFS 未走到（一般为解析盲区，需人工看）

## 前缀规则（踩过的坑）

- 路径本身以 `/api` 开头 → 视为绝对路径，不再叠加 crate 前缀
- `svc/lims` 混写：部分 route 自带 `/lims/...`，部分只写模块段
- `.nest(config.api_prefix, …)` 的段是 `Expr::Field`，值从同 crate 的
  `ServiceConfig { api_prefix: "..." }` 字面量按文件预扫描取
- 跨 crate 挂载（server 组装各模块）时，前缀以引用方的 nest 段为准

## 实测精度（2026-12-03，b54 线上，5888 条唯一 method+path）

| 抽取器 | 条数 | 线上 404（假） | 漏掉的真实路由 |
| --- | --- | --- | --- |
| 正则 `extract-live-routes.py` | 6137 | 209（3.4%） | 189 |
| AST `route-graph` | 6182 | 16（0.26%） | — |

剩余 16 条假路由集中在 `notification/channels`（子路由未挂载）、`*/api-docs/openapi.json`
（实际只有全局 `/api-docs`）、`integration/external-erp` 根路径。
