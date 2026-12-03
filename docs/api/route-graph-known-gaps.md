# route-graph 线上 404 清单（2026-12-03，b54）

AST 解析器输出 5888 条唯一 `method + path`，对线上逐个 OPTIONS 探测，130 条返回 404。

这些是静态解析仍与线上不一致的部分，集中在「同一 router 被多处引用」「子链未挂载」「绝对前缀判定」三类。

> 机器可读版：[`route-graph-known-gaps.json`](./route-graph-known-gaps.json)。`scripts/ci/check-openapi-coverage.cjs` 直接读取它，把这类条目单列为「假缺口」，不再占用 baseline 白名单；本文件是人读版，两处必须同步（以 json 为准，本文由它派生）。

| # | 路由 |
| --- | --- |
| 1 | `DELETE /api/communication/locations/geofences/{id}` |
| 2 | `DELETE /api/communication/notification/channels/{id}` |
| 3 | `DELETE /api/core/settlement-center/links/{id}` |
| 4 | `DELETE /api/integration/external-erp/connections/{id}/` |
| 5 | `GET /api/` |
| 6 | `GET /api/ai/` |
| 7 | `GET /api/ai/health/detailed` |
| 8 | `GET /api/ai/mcp/sse` |
| 9 | `GET /api/ai/metrics` |
| 10 | `GET /api/bi/` |
| 11 | `GET /api/bi/ws/bi/dashboard/{dashboard_id}` |
| 12 | `GET /api/communication/im/locations/geofences/{id}` |
| 13 | `GET /api/communication/im/locations/rooms/{chat_id}/messages` |
| 14 | `GET /api/communication/locations/geofences` |
| 15 | `GET /api/communication/locations/geofences/{id}` |
| 16 | `GET /api/communication/locations/rooms/{chat_id}/messages` |
| 17 | `GET /api/communication/notification/channels` |
| 18 | `GET /api/communication/notification/channels/{id}` |
| 19 | `GET /api/communication/notification/channels/{id}/metrics` |
| 20 | `GET /api/communication/notify/list` |
| 21 | `GET /api/core/` |
| 22 | `GET /api/core/ai-form/forms` |
| 23 | `GET /api/core/ai-form/forms/{form_type}` |
| 24 | `GET /api/core/metrics` |
| 25 | `GET /api/core/settlement-center/dashboard` |
| 26 | `GET /api/core/settlement-center/differences` |
| 27 | `GET /api/core/settlement-center/links` |
| 28 | `GET /api/core/settlement-center/reconciliations` |
| 29 | `GET /api/core/settlement-center/reconciliations/{id}` |
| 30 | `GET /api/core/settlement-center/settlements` |
| 31 | `GET /api/core/settlement-center/settlements/{id}` |
| 32 | `GET /api/core/settlement-center/statistics` |
| 33 | `GET /api/core/ws/core/im` |
| 34 | `GET /api/core/ws/core/notifications` |
| 35 | `GET /api/core/ws/healthz` |
| 36 | `GET /api/core/ws/{module}/{feature}` |
| 37 | `GET /api/ehs/` |
| 38 | `GET /api/ehs/metrics` |
| 39 | `GET /api/finance/` |
| 40 | `GET /api/gis/api-docs/openapi.json` |
| 41 | `GET /api/gis/health/detailed` |
| 42 | `GET /api/gis/metrics` |
| 43 | `GET /api/health` |
| 44 | `GET /api/health/detailed` |
| 45 | `GET /api/integration/` |
| 46 | `GET /api/integration/api-docs/openapi.json` |
| 47 | `GET /api/integration/external-erp/` |
| 48 | `GET /api/integration/external-erp/connections/{id}/` |
| 49 | `GET /api/integration/external-erp/connections/{id}/company-mappings/` |
| 50 | `GET /api/integration/external-erp/connections/{id}/mappings/{entity}/` |
| 51 | `GET /api/integration/external-erp/health` |
| 52 | `GET /api/integration/metrics` |
| 53 | `GET /api/internal/im/rooms/{id}/access` |
| 54 | `GET /api/lims/` |
| 55 | `GET /api/lims/calibration-schedules` |
| 56 | `GET /api/lims/calibrations/overdue` |
| 57 | `GET /api/lims/metrics` |
| 58 | `GET /api/master-data/` |
| 59 | `GET /api/master-data/health/detailed` |
| 60 | `GET /api/master-data/metrics` |
| 61 | `GET /api/mes/` |
| 62 | `GET /api/mes/ws/mes/dashboard` |
| 63 | `GET /api/metrics` |
| 64 | `GET /api/migrations/services` |
| 65 | `GET /api/monitor/` |
| 66 | `GET /api/monitor/health/detailed` |
| 67 | `GET /api/pdm/` |
| 68 | `GET /api/pdm/metrics` |
| 69 | `GET /api/plugin-health/{code}/api/plugins/health` |
| 70 | `GET /api/plugin-health/{code}/api/plugins/info` |
| 71 | `GET /api/portal/` |
| 72 | `GET /api/portal/api-docs/openapi.json` |
| 73 | `GET /api/portal/metrics` |
| 74 | `GET /api/qms/` |
| 75 | `GET /api/qms/metrics` |
| 76 | `GET /api/rd/health/detailed` |
| 77 | `GET /api/rd/metrics` |
| 78 | `GET /api/rd/metrics/json` |
| 79 | `GET /api/sse/connect` |
| 80 | `GET /api/ticket/` |
| 81 | `GET /api/ticket/api-docs/openapi.json` |
| 82 | `GET /api/ws/core/notifications` |
| 83 | `GET /api/ws/healthz` |
| 84 | `GET /api/ws/mes/dashboard` |
| 85 | `GET /api/ws/{module}/{feature}` |
| 86 | `GET /audit-logs` |
| 87 | `GET /audit-logs/{id}` |
| 88 | `GET /fail` |
| 89 | `GET /ping` |
| 90 | `GET /protected` |
| 91 | `GET /test` |
| 92 | `POST /api/ai/mcp` |
| 93 | `POST /api/communication/locations/geofences` |
| 94 | `POST /api/communication/locations/message` |
| 95 | `POST /api/communication/notification/channels` |
| 96 | `POST /api/communication/notification/channels/{id}/test` |
| 97 | `POST /api/communication/notify/broadcast` |
| 98 | `POST /api/communication/notify/read-all` |
| 99 | `POST /api/communication/notify/send` |
| 100 | `POST /api/communication/notify/{id}/read` |
| 101 | `POST /api/communication/pois/search` |
| 102 | `POST /api/core/ai-form/assist` |
| 103 | `POST /api/core/ai-form/enhance` |
| 104 | `POST /api/core/ai-form/forms/{form_type}/enhance` |
| 105 | `POST /api/core/ai-form/forms/{form_type}/suggest` |
| 106 | `POST /api/core/ai-form/suggest` |
| 107 | `POST /api/core/ai-form/translate` |
| 108 | `POST /api/core/ai-form/validate` |
| 109 | `POST /api/core/settlement-center/auto-reconcile` |
| 110 | `POST /api/core/settlement-center/differences` |
| 111 | `POST /api/core/settlement-center/differences/{id}/approve` |
| 112 | `POST /api/core/settlement-center/differences/{id}/reject` |
| 113 | `POST /api/core/settlement-center/links` |
| 114 | `POST /api/core/settlement-center/reconciliations` |
| 115 | `POST /api/core/settlement-center/reconciliations/{id}/approve` |
| 116 | `POST /api/core/settlement-center/reconciliations/{id}/reconcile` |
| 117 | `POST /api/core/settlement-center/settlements` |
| 118 | `POST /api/core/settlement-center/settlements/{id}/approve` |
| 119 | `POST /api/dev/runtime/{code}/register` |
| 120 | `POST /api/integration/external-erp/connections/{id}/company-mappings/` |
| 121 | `POST /api/integration/external-erp/connections/{id}/mappings/{entity}/` |
| 122 | `POST /api/lims/calibration-records` |
| 123 | `POST /api/migrations/services/{name}/apply` |
| 124 | `POST /api/migrations/services/{name}/rollback` |
| 125 | `POST /api/search/mcp` |
| 126 | `POST /api/sse/session/{session_id}` |
| 127 | `POST /api/subscriptions/` |
| 128 | `PUT /api/communication/locations/geofences/{id}` |
| 129 | `PUT /api/communication/notification/channels/{id}` |
| 130 | `PUT /api/integration/external-erp/connections/{id}/` |

## 附：反向清单 —— AST 漏抽 2 条（2026-12-03，b55）

上表是「AST 抽到、线上 404」。还有一类相反：**spec 声明正确、线上真实存在，但 AST 抽不到或路径变形**，
在覆盖门禁里表现为 `extra_in_openapi`。逐条 GET 实测后全部存在（对照：不存在的路径返回 404）：

| 归因 | 条数 | 表现 |
| --- | --- | --- |
| ~~丢 `/finance` 段~~ | ~~19~~ | **已修复**：`ABS_JOIN_CRATES = ["finance"]`，AST 现输出 `/api/finance/api/core/settlement-center/*` |
| ~~丢 `push-config` 段~~ | ~~4~~ | **已修复**：常量数组展开（默认开启），现输出 `/api/communication/notification/push-config/channels` |
| ~~丢 `/core` 段~~ | ~~3~~ | **已修复**：`needs_prefix_join` 对 unified-core `/api/migrations/*` 拼前缀；线上 `/api/migrations/services` 实测 404 |
| ~~内联闭包漏抽~~ | ~~2~~ | **假路径**：被 `/analysis/{id}` 兜底捕获（UUID 解析报错），已从 spec 与源码占位删除 |
| 别名未抽 | 1 | `/api/erp/master-data-refs/matching-find-duplicates`，AST 只抽到同名 handler 的另一路径（两条线上均 400） |
| ~~参数变体未抽~~ | ~~1~~ | **已修复**：`POST /contacts/{id}` 随常量展开补回 |
| 尾斜杠差异 | 1 | AST 输出 `/api/subscriptions/`，线上该形式 404、无斜杠形式 405 |

机器可读版在同目录 `route-graph-known-gaps.json` 的 `missed_by_ast` 字段。**这 2 条不能删 spec** ——
删掉才是真正的文档缺失；只能修 AST 或长期登记，门禁单列统计并在条目消失时提示收紧。

2026-12-03 收口：finance 19 条已随「按 crate 校准前缀」修复（整体 spec 命中率 96.72%→97.03%），
`missed_by_ast` 31 → 12，假缺口清单同步由 130 → 111（`/api/core/settlement-center/*` 19 条失效移除）。
剩余 12 条里，push-config 4 条可由 `RG_EXPAND_CONSTS=1` 常量展开能力补回一部分（实测命中 2 条）。
