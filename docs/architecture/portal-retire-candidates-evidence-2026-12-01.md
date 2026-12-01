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

判断：这三组可以进入退役流程。但与「删代码」之间还差一步——**外部第三方是否在直连 8063，只能在实际部署环境确认**（见第五节）。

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

## 五、这份证据不能证明什么

1. **外部第三方直连**：`cloudflared` 日志只记连接与隧道配置、不记 URL，且配置指向 `127.0.0.1:80`（nginx）。
   如果外部有系统直连 8063 而绕过 nginx，本仓库和本机日志都看不到。下架前必须在目标环境确认 8063 的暴露面与连接来源。
2. **其他环境**：本证据只覆盖当前这台 Mac mini（开发/生产合一）。CI、演练库、其他部署实例未纳入。
3. **未来规划**：某组端点可能是排期中的能力（例如 `streaming-processing` 与后续实时看板），删除会打乱计划。
4. **契约消费者**：`openapi.json` 已发布，外部可能按契约生成过客户端；删端点属于破坏性契约变更。

## 六、建议动作（按代价从低到高）

1. **只登记，不改代码**（当前状态）：把 58 条在覆盖文档里标注为「候选退役」，基线继续冻结，哪里都不动。
   代价最低，但数字不会变，扫描结果仍显示 355 未接。
2. **契约层标注 `deprecated`**：保留路由与实现，在 openapi 注释里标 `deprecated: true` 并写明退役窗口。
   对外可感知、可灰度，删除留到最后一步。适合「暂时不敢删但想停止新增依赖」。
3. **真正下线**：删 `embedded.rs` 中三组 `.route(...)` + 对应 `modules/*.rs` + openapi 条目 + shared-types 生成物，
   跑 `--write-baseline` 让基线从 355 掉到 297。
   前置条件：第五节第 1、4 条确认完毕；且 `portal-frontend-coverage` 门禁在删除后仍能 PASS（防止删路由时误伤其他组）。

我的建议是走 **2 → 观察一个发布周期 → 3**。直接删的风险不在本仓库，在「看不见的外部调用方」。

## 七、复跑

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
