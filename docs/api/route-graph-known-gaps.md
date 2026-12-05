# route-graph 线上 404 清单（2026-12-05）

AST 解析器输出 6315 条唯一 `method + path`，对线上逐个探测，**83 条返回 404**。

> 2026-12-05 收紧：原清单 117 条，门禁每次提示 34 条已不再复现（AST 修好或路由确已下线）。已用 `node scripts/ci/check-openapi-coverage.cjs --prune-known-gaps` 按实测删除，`count`=83，`verified_at`=2026-12-05。

这些是静态解析仍与线上不一致的部分，集中在「同一 router 被多处引用」「子链未挂载」「绝对前缀判定」三类。

> 机器可读版：[`route-graph-known-gaps.json`](./route-graph-known-gaps.json)。`scripts/ci/check-openapi-coverage.cjs` 直接读取它，把这类条目单列为「假缺口」，不再占用 baseline 白名单；本文件是人读版，两处必须同步（以 json 为准，本文由它派生）。

| # | 路由 |
| --- | --- |
| 1 | `GET /api/ai/health/detailed` |
| 2 | `POST /api/ai/mcp` |
| 3 | `GET /api/ai/mcp/sse` |
| 4 | `GET /api/ai/metrics` |
| 5 | `GET /api/bi/ws/bi/dashboard/{p}` |
| 6 | `GET /api/communication/im/locations/geofences/{p}` |
| 7 | `GET /api/communication/im/locations/rooms/{p}/messages` |
| 8 | `GET /api/communication/locations/geofences` |
| 9 | `POST /api/communication/locations/geofences` |
| 10 | `DELETE /api/communication/locations/geofences/{p}` |
| 11 | `GET /api/communication/locations/geofences/{p}` |
| 12 | `PUT /api/communication/locations/geofences/{p}` |
| 13 | `POST /api/communication/locations/message` |
| 14 | `GET /api/communication/locations/rooms/{p}/messages` |
| 15 | `GET /api/communication/notification/channels` |
| 16 | `POST /api/communication/notification/channels` |
| 17 | `DELETE /api/communication/notification/channels/{p}` |
| 18 | `GET /api/communication/notification/channels/{p}` |
| 19 | `PUT /api/communication/notification/channels/{p}` |
| 20 | `GET /api/communication/notification/channels/{p}/metrics` |
| 21 | `POST /api/communication/notification/channels/{p}/test` |
| 22 | `POST /api/communication/notify/broadcast` |
| 23 | `GET /api/communication/notify/list` |
| 24 | `POST /api/communication/notify/read-all` |
| 25 | `POST /api/communication/notify/send` |
| 26 | `POST /api/communication/notify/{p}/read` |
| 27 | `POST /api/communication/pois/search` |
| 28 | `POST /api/core/ai-form/assist` |
| 29 | `POST /api/core/ai-form/enhance` |
| 30 | `GET /api/core/ai-form/forms` |
| 31 | `GET /api/core/ai-form/forms/{p}` |
| 32 | `POST /api/core/ai-form/forms/{p}/enhance` |
| 33 | `POST /api/core/ai-form/forms/{p}/suggest` |
| 34 | `POST /api/core/ai-form/suggest` |
| 35 | `POST /api/core/ai-form/translate` |
| 36 | `POST /api/core/ai-form/validate` |
| 37 | `DELETE /api/core/doc/documents/{p}/checkout` |
| 38 | `POST /api/core/doc/documents/{p}/checkout` |
| 39 | `GET /api/core/metrics` |
| 40 | `GET /api/core/ws/core/im` |
| 41 | `GET /api/core/ws/core/notifications` |
| 42 | `GET /api/core/ws/healthz` |
| 43 | `GET /api/core/ws/{p}/{p}` |
| 44 | `POST /api/dev/runtime/{p}/register` |
| 45 | `GET /api/ehs/metrics` |
| 46 | `GET /api/gis/api-docs/openapi.json` |
| 47 | `GET /api/gis/health/detailed` |
| 48 | `GET /api/gis/metrics` |
| 49 | `GET /api/health` |
| 50 | `GET /api/health/detailed` |
| 51 | `GET /api/integration/api-docs/openapi.json` |
| 52 | `GET /api/integration/external-erp/health` |
| 53 | `GET /api/integration/metrics` |
| 54 | `GET /api/internal/im/rooms/{p}/access` |
| 55 | `POST /api/lims/calibration-records` |
| 56 | `GET /api/lims/calibration-schedules` |
| 57 | `GET /api/lims/calibrations/overdue` |
| 58 | `GET /api/lims/metrics` |
| 59 | `GET /api/master-data/health/detailed` |
| 60 | `GET /api/master-data/metrics` |
| 61 | `GET /api/mes/ws/mes/dashboard` |
| 62 | `GET /api/metrics` |
| 63 | `GET /api/monitor/health/detailed` |
| 64 | `GET /api/pdm/metrics` |
| 65 | `GET /api/plugin-health/{p}/api/plugins/health` |
| 66 | `GET /api/plugin-health/{p}/api/plugins/info` |
| 67 | `GET /api/portal/api-docs/openapi.json` |
| 68 | `GET /api/portal/metrics` |
| 69 | `GET /api/qms/metrics` |
| 70 | `GET /api/rd/health/detailed` |
| 71 | `GET /api/rd/metrics` |
| 72 | `GET /api/rd/metrics/json` |
| 73 | `POST /api/search/mcp` |
| 74 | `GET /api/sse/connect` |
| 75 | `POST /api/sse/session/{p}` |
| 76 | `GET /api/ticket/api-docs/openapi.json` |
| 77 | `GET /api/ws/core/notifications` |
| 78 | `GET /api/ws/healthz` |
| 79 | `GET /api/ws/mes/dashboard` |
| 80 | `GET /api/ws/{p}/{p}` |
| 81 | `GET /audit-logs` |
| 82 | `GET /audit-logs/{p}` |
| 83 | `GET /api/integration/external-erp` |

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
