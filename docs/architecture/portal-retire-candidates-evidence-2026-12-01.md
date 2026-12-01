# portal 三组「候选退役」端点：证据包（2026-12-01）

## 结论

`persisted-query`（19）、`realtime-processing`（18）、`streaming-processing`（21）共 **58 个端点**，
在四个可查维度上都找不到消费方：

| 维度 | 结果 |
| --- | --- |
| 仓库内代码/脚本/文档引用 | **58/58 零消费**（剔除生成物、后端实现、归档文档后） |
| 网关路由 | nginx 全部 `proxy_pass` 指向 `127.0.0.1:8099`，**没有任何一条指向 8063** |
| 服务运行态 | 8063 **无进程监听**（`lsof -iTCP:8063` 空），portal 服务当前未启动 |
| 访问日志 | 2026-10-03 → 2026-11-30 全量 nginx access.log 中 `/api/portal/` 共 7 次，**三组 0 次** |
| 实现层 | 三组共 5,269 行、**21 处 `Mutex<HashMap>`、0 处 SQL**；对应表已被 `20261202000025` 改名归档 |

判断要改口径。上一版写的是「可进入退役流程，但还差外部确认」——实现层查完之后，这三组的性质不是「没人用的能力」，而是 **「本来就没实现的能力」**：

- `persisted_query` 的「持久化」是进程内 `HashMap`，进程重启即丢、多实例不共享；
- `portal.persisted_queries` / `portal.streams` / `portal.subscribers` / `portal.graphql_streams` 等表
  早在 `20261202000025_archive_unimplemented_portal_tables.sql` 里被整体改名成 `_deprecated_*_20261130`，
  **代码从来没读过它们**（这三组 5,268 行里 0 处 `FROM portal.` / `sqlx::query`）。

所以它们不可能有生产消费方——不是「暂时没查到」，是「查到了也没有」。剩下的只有一条外部未知：部署环境里是否有人对着 8063 直连这些路径做探活（见第五节）。

## 一、范围

| 组 | 端点数 | 代表路径 |
| --- | --- | --- |
| `persisted-query` | 19 | `/api/portal/persisted-query/register`、`/cache/purge`、`/edge/store` |
| `realtime-processing` | 18 | `/api/portal/realtime-processing/subscription`、`/aggregation`、`/replay/request` |
| `streaming-processing` | 21 | `/api/portal/streaming-processing/stream`、`/dedup/rule`、`/backpressure/stats` |

完整清单由 `node scripts/audit-portal-frontend-coverage.mjs --json` 的 `uncovered_routes` 中按前缀过滤得到，
本次写入 `/tmp/portal_retire_candidates.txt`（58 行）。

## 二、证据 1：仓库内零消费

方法：取 `git ls-files` 中所有文本文件（`.ts/.tsx/.js/.mjs/.rs/.py/.sh/.sql/.yaml/.yml/.json/.md/.toml/.conf/.vue`），
对每个端点路径做字面量匹配，排除以下**不构成消费方**的来源：

- `docs/api/openapi.json`、`docs/api/openapi-baseline-gaps.json`、`packages/shared-types/src/generated/*` —— 契约生成物，端点存在即出现
- `svc/portal/src/modules/*.rs`、`svc/portal/src/embedded.rs` —— 后端实现自身与路由挂载
- `scripts/ci/portal-frontend-coverage-baseline.json`、`docs/architecture/portal-endpoint-coverage.md` —— 本次盘点自身的登记
- `docs/archive/**` —— 历史归档

结果：**58 / 58 全部零引用**。不排除生成物时是 30/58「零引用」——那 28 条命中的全是 openapi 契约与后端模块自身，属于同一批端点的镜像，不是调用方。

补充说明：路由里有 `:p` 这类路径参数（如 `/api/portal/persisted-query/:p/execute`），
字面量扫描天然覆盖不到「用变量拼出该路径」的调用。若将来出现拼接调用，本证据会失效，需重跑。

## 三、证据 2：网关与运行态

```
# nginx 全部 upstream
grep -rhn "listen \|proxy_pass" /opt/homebrew/etc/nginx/servers/*.conf
  listen 443 ssl;   proxy_pass http://127.0.0.1:8099;   （×6）
  listen 80;        proxy_pass http://127.0.0.1:8099;   （×6）
  → 无 8063
# 当前监听
lsof -nP -iTCP -sTCP:LISTEN | grep :80
  nginx       *:8080
  topems-pl   127.0.0.1:8096
  topems-se   127.0.0.1:8099
  → 8063 不在其中
```

代码侧仍保留挂载关系：`svc/server/src/modules/portal_real_module.rs:34` 声明 `port: 8063`，`scripts/sync-ports.sh:126` 定义 `PORTAL_PORT=8063`。
也就是说 **BFF 会把 `/api/portal/*` 转给 8063，但 8063 现在没有服务**——此刻打这些端点只会得到上游不可达。

这一点对结论有两面：一方面它证明当前没有任何在线消费；另一方面它说明「后端完整可用」只是代码层面的可用，
真实运行环境里这三组能力处于未部署状态。

## 四、证据 3：访问日志

```
wc -c /opt/homebrew/var/log/nginx/access.log   → 1.3M，2026-10-03 至 2026-11-30
grep -c "/api/portal/"  → 7
  GET /api/portal/health      ×4（curl 探活，2026-10-03 / 10-22 / 10-26 ×2）
  GET /api/portal/health      ×2（301，同一次探活的 http→https 跳转）
  POST /api/portal/graphql    ×1（404，2026-11-16 手工 curl）
grep -c "/api/portal/persisted-query"        → 0
grep -c "/api/portal/realtime-processing"    → 0
grep -c "/api/portal/streaming-processing"   → 0
```

日志里连 GraphQL 主入口都只有一次 404 手工调用，说明这台机器上 portal 面基本没有实战流量。

## 五、证据 4：实现层是进程内内存 Map

```bash
python3 scripts/audit-portal-memory-store.py
```

| 模块 | 行数 | 锁结构 | SQL |
| --- | --- | --- | --- |
| `streaming_processing` | 1,914 | 9 | 0 |
| `realtime_processing` | 1,766 | 7 | 0 |
| `persisted_query` | 1,589 | 5 | 0 |
| 合计（含其余 16 个同形态模块） | 30,807 | 72 | 0 |

三组合计 5,269 行、21 处锁、**0 处 SQL**。全 `svc/portal/src/modules` 里同形态的共 **19 个模块、30,807 行、72 处锁、0 处 SQL**——不只这三组，
`graphql_federation`、`deployment_manager`、`version_control`、`edge_computing` 等也一样。

表侧的对应关系是硬证据：

```bash
psql -d topems_prod -tAc "select count(*) from information_schema.tables \
  where table_schema='portal' and table_name like '\\_deprecated%'"   # 34
psql -d topems_prod -tAc "select table_name from information_schema.tables \
  where table_schema='portal' and table_name in \
  ('_deprecated_portal_persisted_queries_20261130','_deprecated_portal_streams_20261130', \
   '_deprecated_portal_subscribers_20261130','_deprecated_graphql_streams_20261130')"   # 4 行都在
```

34 张 `_deprecated_*` 表全部来自 `20261202000025`，其中就包含这三组的存储表。换句话说：**表被归档是因为没有代码用，
代码不用是因为实现换成了内存 Map**——两头都指向「这套能力从未真正落地」。

新门禁 `portal-memory-store`（`lefthook.yml` 第 59 条）冻结了这 19 个模块的存量，
新增同类模块即 FAIL，防止「再造一个内存版的持久化能力」再被记成待排期。

## 六、这份证据不能证明什么

1. **外部第三方直连**：`cloudflared` 日志只记连接与隧道配置、不记 URL，且配置指向 `127.0.0.1:80`（nginx）。
   如果外部有系统直连 8063 而绕过 nginx，本仓库和本机日志都看不到。下架前必须在目标环境确认 8063 的暴露面与连接来源。
2. **其他环境**：本证据只覆盖当前这台 Mac mini（开发/生产合一）。CI、演练库、其他部署实例未纳入。
3. **未来规划**：某组端点可能是排期中的能力（例如 `streaming-processing` 与后续实时看板），删除会打乱计划。
4. **契约消费者**：`openapi.json` 已发布，外部可能按契约生成过客户端；删端点属于破坏性契约变更。

## 七、建议动作（按代价从低到高）

1. **只登记，不改代码**（上一版状态）：把 58 条在覆盖文档里标注为「候选退役」，基线继续冻结。
   实现层查清后这条已经不够——它把「假实现」当成「没排期的真实现」登记，会误导下一轮排期。
2. **契约层标注 `deprecated`**：保留路由与实现，在 openapi 注释里标 `deprecated: true` 并写明退役窗口。
   仅作为外部确认不下来时的缓冲档，不是首选。
3. **真正下线**（建议档）：删 `embedded.rs` 中三组 `.route(...)` + 对应 `modules/*.rs` + openapi 条目 + shared-types 生成物，
   跑 `--write-baseline` 让基线从 355 掉到 297。**前置只有一条**：确认部署环境没人直连 8063（第六节第 1 条）。
   第六节第 4 条（契约消费者）在这一档不再是风险——按内存实现生成的客户端本来就调不通持久化语义。

建议直接走 **3**。上一版推荐「2 → 观察 → 3」，前提是「这些能力是真的、只是没人用」；现在证据显示它们从未落地，
观察一个发布周期只会让 5,269 行死代码多留一个版本。删之前先跑一次
`python3 scripts/audit-portal-memory-store.py --gate` 确认存量没变，删之后基线应变为
`module_count` 减 3、`total_lines` 减 5,269。

同形态的其余 16 个模块（`graphql_federation`、`deployment_manager`、`ai_ops`、`version_control` 等，共约 25,538 行）
同理，但它们的端点数与前端价值需要单独盘，不在本证据包结论内。

## 八、复跑

```bash
# 端点清单（含 uncovered_routes）
node scripts/audit-portal-frontend-coverage.mjs --json

# 门禁
node scripts/audit-portal-frontend-coverage.mjs --gate

# 网关与运行态
grep -rhn "listen \|proxy_pass" /opt/homebrew/etc/nginx/servers/*.conf
lsof -nP -iTCP -sTCP:LISTEN | awk '$9 ~ /:80[0-9][0-9]$/'

# 访问日志
grep -c "/api/portal/" /opt/homebrew/var/log/nginx/access.log
```

# 第二阶段：19 个内存态模块的 245 个 REST 端点

上面 58 个端点的结论是「零消费」，但没有回答同一目录下另外 19 个模块
（`scripts/audit-portal-memory-store.py` 冻结的 30,807 行 / 72 锁 / 0 SQL）挂了什么。

补盘结果（`docs/architecture/memory-store-modules-inventory-2026-12-01.md`，脚本
`scripts/audit-memory-store-endpoints.py`）：**245 个 REST 端点，前端与其他服务引用均为 0**。
唯一被前端调用的是 `/api/portal/graphql`，而它由 server 嵌入态提供，不依赖 8063。

合计零消费 HTTP 入口 **303 个**（58 + 245）。

关键限定：13 个 REST 模块的函数被 GraphQL resolver 通配导入复用（`cargo check` 无 unused-import 警告可证），
所以可以删的是 **HTTP 路由层**，不是模块代码。

```bash
python3 scripts/audit-memory-store-endpoints.py --check      # 断言仍零消费
python3 scripts/audit-memory-store-endpoints.py --selftest   # 5/5
```

