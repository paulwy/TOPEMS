# openapi-gate 缺口清理与转绿（2026-12-04）

> 结论：`openapi-gate`（coverage + aggregated）与 `route-annotation-gate` 在 `33005e938` 上全绿；覆盖门禁实测 missing 156 = 假缺口 116 + 设计豁免 39 + 已登记待办 1，新出现待办 0；aggregated 在仓库空骨架时 SKIP（exit 0）；注解门禁一致 5813 / 可机械修正 0 / 未登记漂移 0。

## 1. 问题

`node scripts/ci/check-openapi-coverage.cjs` 报 FAIL，口径为「实测 missing = 假缺口 + 设计豁免 + 待办」，FAIL 由「新出现待办」触发。历史遗留 45 条缺口需分类：假缺口（AST 抽取缺陷）登记、真缺口补注解注册、设计豁免进基线。

## 2. 判定方法（用线上 404 当证据）

生产统一 server `127.0.0.1:8099`（bundle `0bab1310d`）逐条 `curl -w '%{http_code}'`：

- `401` = 路由存在需鉴权（真缺口，必须补进 spec）
- `404` = 路由不存在（AST 假阳性，登记 `route-graph-known-gaps.json`）
- `200` = 存在（根路径等）

关键结论：

| 类别 | 证据 | 处置 |
|---|---|---|
| 根前缀 `/api/<svc>/` 带尾斜杠（ai/bi/core/finance/ehs/ticket/lims/master-data/mes/monitor/pdm/portal/qms/integration/external-erp） | 全 404 | 假缺口（AST 把 `/api/<svc>` 与 router `"/"` 拼接） |
| external-erp 尾斜杠 7 条 | 404，无斜杠形式 401 | 假缺口 |
| core migrations live `/api/migrations/services` | 404；真实路径 `/api/core/api/migrations/services` 401 | 假缺口（AST 丢 `nest /api/core` 前缀） |
| `/ping` `/fail` `/test` `/protected`（GET+POST） | 404 | 假缺口（shared-core/shared-auth 测试 module 样例路由） |
| `POST /api/subscriptions/` 尾斜杠 | 404，无斜杠 401 | 假缺口 |
| `GET /api/scm/supplier-contracts/coverage-board` | 404（模块 create_routes 未挂载） | 假缺口，不注册 |
| scm 审计 3 条 + 价格体检 5 条 | 401（存在） | 真缺口，补注解并注册 |

extra 15 条（spec 有 / live 无）全部实测 401，属 AST 漏抽：communication push-config channels 4、`im/contacts/{id}`、external-erp 无斜杠 4、`/api/core/api/migrations/*` 3、`POST /api/subscriptions` 等，登记 `missed_by_ast[]`。

## 3. 改动（33005e938，13 文件）

1. `docs/api/openapi.json`：以远端 `31b2f8632` spec 为基线，叠加 finance 5 条（collections allocate/attach/detach、prepayments、prepayments apply）与 scm 8 条（completeness-audit、contract-link-audit、requisition-source-audit、item-execution、contract-price-check、health-check、material-price-spread、contract-price-fix）。scm 条目由 `scripts/openapi/generate.sh --extract --extract-services scm` 提取产物改写前缀 `/scm/` → `/api/scm/` 并补齐依赖 schema。
2. `docs/api/route-graph-known-gaps.json`：`gaps` 116 条（每条含 404 实测证据与 bin 版本），`missed_by_ast` 13 条（401 证据）；收敛删除 18 条已不复现的旧条目（`GET /api/ai` 等无斜杠旧形式）。
3. `svc/scm/src/modules/`：8 个 handler 补/补全 `#[utoipa::path]`（唯一 `operation_id`），audit/board/fix 改 `pub`，并在 `openapi.rs` `paths()` 注册。
4. `scripts/ci/check-openapi-aggregated.cjs`：自 `95446dba8` 聚合产物移出仓库后仅剩 349 字节空骨架（`paths={}`），原逻辑只判 `existsSync` 导致误 FAIL；新增 `artifactUsable`（存在且 `paths` 非空），`--allow-missing` 时 SKIP exit 0，不传时仍报缺失（CI 口径不变）。
5. `docs/api/route-annotation-allowlist.json`：主工作树上的 7 条漂移（core migration 3、finance home、analytics home、communication push-config 2）在 `31b2f8632` 已随注解修正消失；实测 `/api/finance`、`/api/bi` 均 404，脚本 `[FIX]` 建议不可采纳（会改出 404），故不采纳，条目清空避免空转。

## 4. 验证

```
check-openapi-coverage.cjs --live-csv /tmp/live-og2.csv   → PASS exit 0
check-openapi-aggregated.cjs --allow-missing               → SKIP exit 0
check-route-annotation-paths.py                            → 一致 5813 / 可机械 0 / 未登记 0 exit 0
check-api.cjs --mode=all                                   → ✅ exit 0
```

## 5. 遗留

- 覆盖门禁仍有 1 条「已登记待办」与 2 条「extra 待办」，均已在基线内，不触发 FAIL；需按业务确认是否补 spec。
- `packages/shared-types/src/generated/openapi.d.ts` 无门禁校验，本轮未改动（远端版本 prepayments 定义多于本地分支旧版，以远端为准）。
- 主工作树并行会话的 hrm 组织重构半成品会让工作树内 `api-gate` 报 11 条 departmentApi RED；HEAD 层已绿，提交前需先清理该半成品。
