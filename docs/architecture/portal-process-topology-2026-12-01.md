# portal 进程拓扑：两种部署形态互斥，不是「删掉一个死进程」

> 2026-12-01。承接 C2（portal 退役）尾巴。结论先写：**「portal 进程（8063）下线」不是一个清理动作，
> 而是「部署形态从微服务切到单体」**——在微服务形态里，`/api/portal/*` 就是由 8063 这个进程承载的主干，
> traefik 有显式路由。所以它不能像 16 个内存态模块那样「删了就完事」。

## 证据

| 事实 | 位置 |
|---|---|
| 微服务形态：`/api/portal` → `svc-portal` → `http://portal:8063` | `deploy/docker/traefik/dynamic.yml:254-262`（router `router-portal`）、`:684-691`（`svc-portal` 的 loadBalancer） |
| 同上，网关初始化脚本也硬编码了这条映射 | `deploy/docker/traefik/init-gateway.sh:92` |
| 微服务形态起独立 portal 容器 | `deploy/docker/docker-compose.services.yml:392-404`（`portal:` 服务，`8063:8063`） |
| 微服务形态**不起 server** | `docker-compose.services.yml` 无 `server:` 服务定义 |
| 单体形态起 server（内嵌 portal），**不起 portal 容器** | `docker-compose.monolith.yml` 全文件无 `portal` 字样；`svc/server/src/modules/portal_real_module.rs` 以 lib 形态挂载，`api_prefix="/api/portal"` |
| server 默认启用 portal 模块 | `svc/server/Cargo.toml:72-93`（`default` features 含 `module-portal`）；`Dockerfile.server:29` 用默认 features 构建 |
| 本机（launchd）跑的是单体 | `launchctl` 有 `com.topems.server`（8099），无 portal；`lsof -iTCP:8063` 无监听 |
| nginx 里 `upstream portal` 定义存在但**零引用** | `deploy/docker/nginx/nginx.conf:85-86`，全文无 `proxy_pass http://portal`；`/api/` 走 traefik |

## 形态对照

| | 微服务形态（`docker-compose.services.yml`） | 单体形态（`docker-compose.monolith.yml` / 本机 launchd） |
|---|---|---|
| `/api/portal/*` 由谁承载 | 独立容器 `topems-portal:8063` | `topems-server:8099` 内嵌 `PortalRealModule` |
| 是否跑 server | 否 | 是 |
| 是否跑 portal 容器 | 是 | 否 |
| 本机现状 | — | ✅ 当前即此形态，8063 无监听属正常 |

## 对 C2 的更正

之前把「portal 进程下线」记成 C2 的最后一个待办，表述为「前置条件：目标部署环境确认无外部直连」。
**这个表述是错的**，容易让人以为只要确认没人调用就能停进程。实际情况：

- 微服务形态下有人调用——traefik 的 `/api/portal` 就指着它，停掉等于门户 GraphQL/待办/dashboard 全 404；
- 单体形态下它压根没被启动——没有「下线」可做。

所以正确处置是**先判定生产跑哪种形态**：

```bash
# 在生产机上判定（只读）
docker ps --format '{{.Names}}' | grep -E 'topems-portal|topems-server'
docker inspect topems-server --format '{{.Config.Env}}' 2>/dev/null | tr ',' '\n' | grep -E 'SERVER_PORT|MONOLITH'
```

- 只有 `topems-portal` → 微服务形态。切单体是**架构迁移**：需要 server 容器化部署 + traefik `svc-portal` 改指 `server:8099` + `init-gateway.sh` 映射同步 + 灰度验证 `/api/portal/graphql`，单独排期，不属于删除后的清理。
- 只有 `topems-server` → 已是单体，**无需任何动作**，本条可以关闭。
- 两者都有 → 说明有双写/双跑，先查清谁在接流量。

本机能做的验证已全部完成（上表），剩余只需在生产上跑上面三行命令。

## 如果确定要切单体（待排期，不在本日执行）

1. server 容器在 services 形态里起起来（复用 `Dockerfile.server`，默认 features 已含 `module-portal`），端口 8099；
2. `deploy/docker/traefik/dynamic.yml` 的 `svc-portal.servers` 改为 `http://server:8099`；
3. `deploy/docker/traefik/init-gateway.sh:92` 同步；
4. 保留 `portal:8063` 容器但摘掉路由（灰度回滚用），观察 `/api/portal/graphql`、`/api/portal/todos`、dashboard 24h；
5. 回滚：把 `svc-portal` 改回 `http://portal:8063`，秒级生效。
