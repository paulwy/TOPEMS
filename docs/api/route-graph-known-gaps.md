# route-graph 线上 404 清单（2026-12-04，b55）

AST 解析器输出 6315 条唯一 `method + path`，对线上逐个探测，104 条返回 404。

这些是静态解析仍与线上不一致的部分，集中在「同一 router 被多处引用」「子链未挂载」「绝对前缀判定」三类。

> 机器可读版：[`route-graph-known-gaps.json`](./route-graph-known-gaps.json)。`scripts/ci/check-openapi-coverage.cjs` 直接读取它，把这类条目单列为「假缺口」，不再占用 baseline 白名单；本文件是人读版，两处必须同步（以 json 为准，本文由它派生）。

| # | 路由 |
| --- | --- |
| 1 | `GET /api/ai` |
| 2 | `GET /api/ai/health/detailed` |
| 3 | `POST /api/ai/mcp` |
| 4 | `GET /api/ai/mcp/sse` |
| 5 | `GET /api/ai/metrics` |
| 6 | `GET /api/bi` |
| 7 | `GET /api/bi/ws/bi/dashboard/{id}` |
| 8 | `GET /api/communication/im/locations/geofences/{id}` |
| 9 | `GET /api/communication/im/locations/rooms/{id}/messages` |
| 10 | `GET /api/communication/locations/geofences` |
| 11 | `POST /api/communication/locations/geofences` |
| 12 | `DELETE /api/communication/locations/geofences/{id}` |
| 13 | `GET /api/communication/locations/geofences/{id}` |
| 14 | `PUT /api/communication/locations/geofences/{id}` |
| 15 | `POST /api/communication/locations/message` |
| 16 | `GET /api/communication/locations/rooms/{id}/messages` |
| 17 | `GET /api/communication/notification/channels` |
| 18 | `POST /api/communication/notification/channels` |
| 19 | `DELETE /api/communication/notification/channels/{id}` |
| 20 | `GET /api/communication/notification/channels/{id}` |
| 21 | `PUT /api/communication/notification/channels/{id}` |
| 22 | `GET /api/communication/notification/channels/{id}/metrics` |
| 23 | `POST /api/communication/notification/channels/{id}/test` |
| 24 | `POST /api/communication/notify/broadcast` |
| 25 | `GET /api/communication/notify/list` |
| 26 | `POST /api/communication/notify/read-all` |
| 27 | `POST /api/communication/notify/send` |
| 28 | `POST /api/communication/notify/{id}/read` |
| 29 | `POST /api/communication/pois/search` |
| 30 | `GET /api/core` |
| 31 | `POST /api/core/ai-form/assist` |
| 32 | `POST /api/core/ai-form/enhance` |
| 33 | `GET /api/core/ai-form/forms` |
| 34 | `GET /api/core/ai-form/forms/{id}` |
| 35 | `POST /api/core/ai-form/forms/{id}/enhance` |
| 36 | `POST /api/core/ai-form/forms/{id}/suggest` |
| 37 | `POST /api/core/ai-form/suggest` |
| 38 | `POST /api/core/ai-form/translate` |
| 39 | `POST /api/core/ai-form/validate` |
| 40 | `DELETE /api/core/doc/documents/{id}/checkout` |
| 41 | `POST /api/core/doc/documents/{id}/checkout` |
| 42 | `GET /api/core/metrics` |
| 43 | `GET /api/core/ws/core/im` |
| 44 | `GET /api/core/ws/core/notifications` |
| 45 | `GET /api/core/ws/healthz` |
| 46 | `GET /api/core/ws/{id}/{id}` |
| 47 | `POST /api/dev/runtime/{id}/register` |
| 48 | `GET /api/ehs` |
| 49 | `GET /api/ehs/metrics` |
| 50 | `GET /api/finance` |
| 51 | `GET /api/gis/api-docs/openapi.json` |
| 52 | `GET /api/gis/health/detailed` |
| 53 | `GET /api/gis/metrics` |
| 54 | `GET /api/health` |
| 55 | `GET /api/health/detailed` |
| 56 | `GET /api/integration` |
| 57 | `GET /api/integration/api-docs/openapi.json` |
| 58 | `GET /api/integration/external-erp` |
| 59 | `DELETE /api/integration/external-erp/connections/{id}` |
| 60 | `GET /api/integration/external-erp/connections/{id}` |
| 61 | `PUT /api/integration/external-erp/connections/{id}` |
| 62 | `GET /api/integration/external-erp/health` |
| 63 | `GET /api/integration/metrics` |
| 64 | `GET /api/internal/im/rooms/{id}/access` |
| 65 | `GET /api/lims` |
| 66 | `POST /api/lims/calibration-records` |
| 67 | `GET /api/lims/calibration-schedules` |
| 68 | `GET /api/lims/calibrations/overdue` |
| 69 | `GET /api/lims/metrics` |
| 70 | `GET /api/master-data` |
| 71 | `GET /api/master-data/health/detailed` |
| 72 | `GET /api/master-data/metrics` |
| 73 | `GET /api/mes` |
| 74 | `GET /api/mes/ws/mes/dashboard` |
| 75 | `GET /api/metrics` |
| 76 | `GET /api/monitor` |
| 77 | `GET /api/monitor/health/detailed` |
| 78 | `GET /api/pdm` |
| 79 | `GET /api/pdm/metrics` |
| 80 | `GET /api/plugin-health/{id}/api/plugins/health` |
| 81 | `GET /api/plugin-health/{id}/api/plugins/info` |
| 82 | `GET /api/portal` |
| 83 | `GET /api/portal/api-docs/openapi.json` |
| 84 | `GET /api/portal/metrics` |
| 85 | `GET /api/qms` |
| 86 | `GET /api/qms/metrics` |
| 87 | `GET /api/rd/health/detailed` |
| 88 | `GET /api/rd/metrics` |
| 89 | `GET /api/rd/metrics/json` |
| 90 | `POST /api/search/mcp` |
| 91 | `GET /api/sse/connect` |
| 92 | `POST /api/sse/session/{id}` |
| 93 | `GET /api/ticket` |
| 94 | `GET /api/ticket/api-docs/openapi.json` |
| 95 | `GET /api/ws/core/notifications` |
| 96 | `GET /api/ws/healthz` |
| 97 | `GET /api/ws/mes/dashboard` |
| 98 | `GET /api/ws/{id}/{id}` |
| 99 | `GET /audit-logs` |
| 100 | `GET /audit-logs/{id}` |
| 101 | `GET /fail` |
| 102 | `GET /ping` |
| 103 | `GET /protected` |
| 104 | `GET /test` |

## AST 漏抽（missed_by_ast）

**已归零（2026-12-04）。** 此前最后 2 条的处理：

| 条目 | 结论 |
| --- | --- |
| `GET /api/erp/master-data-refs/matching-find-duplicates` | **注解写错**：handler 注解仍用旧路径，真实挂载是 `/api/erp/master-data/matching/duplicates`（线上 200，旧路径 404）。已把注解 path 改为真实路径、删除重复影子函数，spec 少 1 条并进剪枝豁免。 |
| `POST /api/subscriptions` | **AST 尾斜杠误拼**：`nest("/api/subscriptions")` + 子路由 `route("/")` 被拼成 `/api/subscriptions/`（线上 404），真实形态是裸路径（线上 POST 500 即路由存在）。已修正 `join()` 对 `"/"` 的处理。 |

修正尾斜杠后，原本以 `X/` 形式登记的 24 条假缺口重建为 18 条裸路径条目；
另有 4 条 external-erp 子路由（`company-mappings`、`mappings/{entity}` 的 GET/POST）线上实测 200，
属真缺口，已补 4 个影子函数进 spec（paths 4246→4248，operations 5762→5767）。

## 历史收口记录

| 类目 | 条数 | 说明 |
| --- | --- | --- |
| ~~finance 前缀~~ | ~~19~~ | **已修复**：`ABS_JOIN_CRATES` 只对 finance 拼内部 `/api` 前缀（命中率 96.72%→97.03%） |
| ~~migration 前缀~~ | ~~3~~ | **已修复**：`needs_prefix_join` 对 unified-core `/api/migrations/*` 拼前缀；线上 `/api/migrations/services` 实测 404 |
| ~~内联闭包漏抽~~ | ~~2~~ | **假路径**：被 `/analysis/{id}` 兜底捕获，已从 spec 与源码占位删除 |
| ~~别名未抽~~ | ~~1~~ | **已修复**：erp 注解 path 改为真实路径 |
| ~~尾斜杠差异~~ | ~~1~~ | **已修复**：`join()` 对 `route("/")` 不再补尾斜杠 |
