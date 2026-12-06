# route-graph 线上 404 清单（2026-12-06：已归零）

AST 解析器抽出的路由对线上逐个探测，与线上不一致、属静态解析假象的条目，统一登记在机器可读版 [`route-graph-known-gaps.json`](./route-graph-known-gaps.json)。`scripts/ci/check-openapi-coverage.cjs` 直接读取它，把这类条目单列为「假缺口」，不占用 baseline 白名单；本文件是人读版，以 json 为准。

**当前状态：`count` = 0，`gaps` = []。**

## 归零过程

| 阶段 | 条数 | 处置 |
| --- | --- | --- |
| 2026-12-05 初测 | 83 | 首轮探测结果，含 34 条已失效条目的历史存量 |
| 2026-12-06 批次 1 | 83→35 | communication 22 条转 `standalone-legacy` / `standalone-only` 设计豁免（聚合面手写路由，不复用 `create_routes`） |
| 2026-12-06 批次 2 | 35→25 | 实时链路：WS 8 条新增 `root-ws` 剔除类别（真实挂载在进程根 `/ws/*`）；SSE 2 条补 utoipa 注解进 spec |
| 2026-12-06 批次 3a | 25→16 | root-system 白名单剔除 23 条（`shared-bootstrap` 注册的根级 health/metrics/audit-logs/api-docs） |
| 2026-12-06 批次 3b | 16→2 | lims 3 条补注解、root-artifact 5 条剔除、4 条豁免（dev-only / internal-only / stub-compat ×2）、prune 2 条 scm 幽灵路径 |
| 2026-12-06 生产部署确认 | 2→0 | `/api/core/doc/documents/{document_id}/checkout` POST+DELETE：生产库 `_sqlx_migrations` 已登记 `20261203170000` 成功（2026-12-03 20:55），`spec-undelivered.json` 清空后 openapi-gen 令两条回归 spec |

明细与判据见 [`2026-12-06-known-gaps-57-execution-plan.md`](../audit/2026-12/2026-12-06-known-gaps-57-execution-plan.md)。

## 历史修复记录（已并入上文，保留追溯）

| 类目 | 条数 | 说明 |
| --- | --- | --- |
| finance 前缀误拼 | 19 | `ABS_JOIN_CRATES` 只对 finance 拼内部 `/api` 前缀（命中率 96.72%→97.03%） |
| migration 前缀 | 3 | `needs_prefix_join` 对 unified-core `/api/migrations/*` 拼前缀；线上 `/api/migrations/services` 实测 404 |
| 内联闭包漏抽 | 2 | 假路径，被 `/analysis/{id}` 兜底捕获，已从 spec 与源码占位删除 |
| erp 别名未抽 | 1 | 注解 path 改为真实路径 |
| 尾斜杠差异 | 1 | `join()` 对 `route("/")` 不再补尾斜杠 |

修正尾斜杠后，原本以 `X/` 形式登记的 24 条重建为 18 条裸路径条目；4 条 external-erp 子路由经线上实测 200 后补进 spec。

## 后续维护

- 路由改动后用 `bash scripts/ci/refresh-route-graph-baseline.sh --csv <当天CSV>` 快速复核；发版前跑一次全量。
- 若新增条目，必须写明「AST 抽到 / 线上 404」的具体证据（探测命令与响应码），并按批次归入「设计豁免」或「补文档」二选一，不留长期存量。
