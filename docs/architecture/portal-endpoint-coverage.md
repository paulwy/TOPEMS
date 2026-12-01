# portal 端点 × 前端覆盖盘点（C2）

> 生成时间：2026-12-01（245 条零消费路由退役后刷新）；脚本：`scripts/audit-portal-frontend-coverage.mjs`（可复跑，`--gate` 已接 lefthook）
>
> 口径：端点取自 `svc/portal/src/embedded.rs` 的 `.route(...)` 挂载点（相对路径按 `/api/portal` 前缀归一）；
> 前端触达只认两种写法——绝对字面量 `/api/portal/...`、以及 `apiClient.portal.<verb>('/path')`。
> 裸字符串（如 `'/services'`）无法判定归属服务，一律不算触达，故已接数偏保守。

## 结论

- portal 挂载端点 **134** 个，前端实际触达 **8** 个（`/graphql` + `/help/*` 7 个），**未接 126 个**。（2026-12-01 删除 13 个零消费模块的 245 条路由前是 363/355。）
- 32 个业务组里 **30 组零接入**，合计 **329** 个端点。
- 未接的不是"8 组"——P1-7 记的 8 组是已删除的 `api/portal/` 客户端封装量，真实规模是整片运维面。
- 前端对 portal 的依赖几乎只有 GraphQL 聚合入口；`admin_ops_routes`（orchestration / query-optimizer / edge-computing /
  deployment-manager / gateway-* / streaming / deep-federation / persisted-query / version-control / realtime / ai-ops）整组没有页面。

## 分组明细

| 业务组 | 端点数 | 已接 | 未接 |
| --- | ---: | ---: | ---: |
| `graphql` | 27 | 1 | 26 |
| `deployment-manager` | 25 | 0 | 25 |
| `ai-ops` | 24 | 0 | 24 |
| `gateway-monitoring` | 22 | 0 | 22 |
| `streaming-processing` | 21 | 0 | 21 |
| `deep-federation` | 19 | 0 | 19 |
| `persisted-query` | 19 | 0 | 19 |
| `version-control` | 19 | 0 | 19 |
| `gateway-security` | 18 | 0 | 18 |
| `realtime-processing` | 18 | 0 | 18 |
| `query-optimizer` | 17 | 0 | 17 |
| `orchestration` | 16 | 0 | 16 |
| `edge-computing` | 14 | 0 | 14 |
| `adaptive-execution` | 13 | 0 | 13 |
| `security-v1` | 13 | 0 | 13 |
| `subscription-manager` | 13 | 0 | 13 |
| `intelligent-gateway` | 11 | 0 | 11 |
| `schema-versioning` | 9 | 0 | 9 |
| `dashboard` | 6 | 0 | 6 |
| `monitoring` | 5 | 0 | 5 |
| `announcements` | 4 | 0 | 4 |
| `navigation` | 4 | 0 | 4 |
| `quick-actions` | 4 | 0 | 4 |
| `settings` | 4 | 0 | 4 |
| `notifications` | 3 | 0 | 3 |
| `search` | 2 | 0 | 2 |
| `todos` | 2 | 0 | 2 |
| `api-docs` | 1 | 0 | 1 |
| `graphiql` | 1 | 0 | 1 |
| `services` | 1 | 0 | 1 |
| `user` | 1 | 0 | 1 |
| `help` | 7 | 7 | 0 |

## 判断与建议

1. **不是"漏接"，是"没人排期"**：这些端点在 `admin_ops_routes` 里挂 `portal:admin`，开放给管理员；没有前端页面不等于不可用（可直接调用/脚本用），但意味着能力对业务用户不可见。
2. **不要为了消除数字而建页面**：`deployment-manager` / `gateway-security` / `edge-computing` 这类属于运维面，
   界面形态（是否做在 web、是否独立运维台、是否只保留 API）是产品决策，技术侧不该自发建"假页面"。
3. **要防的是静默增长**：已把当前 126 个未接端点冻结进基线，后端再加端点而前端未接会 FAIL，
   迫使每次新增都显式回答"这个能力有没有入口"。
4. **候选退役面**：`graphql` 组 26 个非主入口端点、`persisted-query` / `realtime-processing` / `streaming-processing`
   若确认无外部消费方可下线。后三组（58 端点）的证据已收口：
   仓库内 58/58 零消费、nginx 无任何路由指向 8063、8063 当前无监听、访问日志三组 0 次——
   详见 `docs/architecture/portal-retire-candidates-evidence-2026-12-01.md`。
   仍未闭合的只有「外部第三方是否直连 8063」，这条只能在目标部署环境确认。
   实现层另有硬证据：三组共 5,269 行、21 处 `Mutex<HashMap>`、0 处 SQL，存储表已被 `20261202000025` 归档——
   即这三组从未真正落地，退役档位由「观察一版」上调为「直接下线」。
   存量由门禁 `portal-memory-store`（`lefthook.yml` 第 59 条，冻结 19 个模块 / 30,807 行）守住。

## 复跑

```bash
# 摘要（未接 top 组）
node scripts/audit-portal-frontend-coverage.mjs
# 门禁：未接数量不得超基线
node scripts/audit-portal-frontend-coverage.mjs --gate
# 接了新端点后刷新基线
node scripts/audit-portal-frontend-coverage.mjs --write-baseline
# 候选退役三组当前的未接数量（2026-12-01 = 58）
node scripts/audit-portal-frontend-coverage.mjs --json | python3 -c "import json,sys;d=json.load(sys.stdin);g=('persisted-query','realtime-processing','streaming-processing');print(sum(1 for p in d['uncovered_routes'] if any('/api/portal/'+x+'/' in p for x in g)))"
```
