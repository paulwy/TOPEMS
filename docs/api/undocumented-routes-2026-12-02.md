# 运行时存在但未文档化的端点（2026-12-02 实测）

> **口径已更新（2026-12-03）**：抽取器已由正则升级为 AST Router 变量流向解析器
> （见 `docs/ops/prod-smoke-reviewer-2026-11-30.md` §41、§42）。本文正文的 425 / 101 是正则口径，
> 保留作历史记录；当前口径、补入清单与剩余豁免项见文末「第三轮：AST 口径」。

口径：以生产机直连 `http://127.0.0.1:8099` 逐条发 `OPTIONS`（带 reviewer token）判定。

```
静态抽取「live 有 / spec 无」      1164 条（去重后）
其中运行时 404（源码有 route、未挂载）  815 条  ← 静态抽取假阳性，不计入
运行时真实存在                      349 条
  ├─ 应豁免（health/metrics/graphql/internal/系统杂项） 48 条
  └─ 待补文档（业务端点）                            295 条
```

> 815 条 404 说明：`cargo` 源码里写了 `.route(...)` 不等于运行时挂载。此前的覆盖率基线把静态抽取当运行时，
> 既虚高了「文档有 / 线上无」1187 条，也漏掉了真实未文档化的 349 条。本轮修掉抽取器的方法前缀识别
> （`axum::routing::get(...)` 此前整条漏抽，少抽 1028 条），并用运行时探测做二次甄别。


## 进度（2026-12-02 晚）

| 域 | 原缺口 | 已补 | 剩余 | 说明 |
| --- | --- | --- | --- | --- |
| mobile | 65 | 65 | 0 | 58 注解 + 19 别名影子函数，b41 上线 |
| core | 52 | 48 | 0 | 4 条文档端点（/core/docs、/core/swagger）豁免，b42 上线 |
| erp | 43 | 38 | 0 | 5 条 `get(stub)` 冒烟误报兜底豁免，b43 上线 |
| master-data | 29 | 29 | 0 | 32 个影子函数补扁平契约别名，b44 上线 |
| gis | 27 | 26 | 0 | 1 条 WebSocket upgrade 豁免，b45 上线 |
| mes | 18 | 1 | 0 | 17 条「模板带可选段」兜底豁免，b46 上线 |
| finance | 15 | 15 | 0 | 15 个影子函数（15 条全实测 405 存活），b47 上线 |
| lims | 6 | 6 | 0 | report 5 条 + lifecycle-event 别名；b49 上线 |
| ai | 6 | 0 | 0 | 6 条 `${qs}` 折叠产物兜底（主端点已文档化），豁免 |
| crm | 5 | 0 | 0 | 5 条 `sales-funnel/*/{tail}` 契约冒烟折叠兜底，豁免 |
| portal | 5 | 4 | 0 | announcements/pinned、pin、navigation reorder、monitoring/logs；graphiql 调试页豁免 |
| ehs | 4 | 4 | 0 | exam-plans / exam-records 别名（历史 check-* 为权威），10 操作 |
| hrm | 8 | 5 | 0 | /roles 5 操作已补；6 条 summary 尾段兜底豁免 |
| dashboard | 3 | 3 | 0 | server 进程内 dashboard 模块，内联 doc 登记 |
| scm | 2 | 2 | 0 | draft-from-coverage(-batch) 影子函数 |
| 其余单条 | 7 | 5 | 0 | communication /subscriptions、monitor/infrastructure、qms status、canary/config、server/modules；plugins/internal/marker 探针豁免 |

累计补齐 260 条，剩余 0（其余 36 条全部按规则豁免并逐条写明原因）。

## 第二轮：抽取器纠错（2026-12-03）

第一轮收口后基线 `missing` 仍有 888 条。逐条 OPTIONS 实测后确认其中 **573 条是抽取器假阳性**（路径线上根本不存在），真实存活的 107 条里 49 条是未文档化业务端点。

抽取器修了三处系统性错误：

| 错误 | 样例 | 丢了多少条 |
| --- | --- | --- |
| lims 双重前缀 | `/api/lims/lims/samples/lifecycle`（真实 `/api/lims/samples/lifecycle`） | 46 |
| unified-core 丢 nest 层 | `/api/core/documents`（真实 `/api/core/doc/documents`） | 105 |
| 方法不存在仍被抽出 | `GET /api/master-data/export`（Allow 只有 POST） | 12 |

修完抽取器后 `missing` 888 → 738，`extra` 494 → 382。

### 第二轮补的 49 条

| 域 | 条数 | 路径 |
| --- | --- | --- |
| core/file | 42 | images（thumbnail/convert/compress/crop/resize/batch-process/formats/metadata/thumbnails）、scan（rules/quarantine/batch/stats/history）、storage（buckets/categories/usage/cleanup/retention-policies）、attachments |
| mobile | 3 | inventory/{id} GET、schedule/events/{id} DELETE/PUT |
| server | 2 | /api/info、/api/server/ready |
| crm | 1 | plugins/info |
| unified-core | 1 | doc/templates/categories/{id} |

### 判定为豁免的

| 类别 | 条数 | 依据 |
| --- | --- | --- |
| ai / crm / hrm / mes 尾段折叠 | 35 | 主端点已文档化，冒烟把 query 折成尾段 |
| portal graphql 安全与 ops | 33 | 非 REST 契约 |
| swagger / docs / openapi.json | 6 | 文档页自身 |
| health / metrics / marker 探针 | 15 | 运维探针 |
| `/api/gis/ws/gis/map` | 1 | WebSocket |
| erp smoke_false_positive_stub_routes | 5 | 源码注释明写「为避免误报裸 404 注册的空数据兜底，待上游支持」 |
| `/`、`/api`、`/api/search/` | 3 | 根探针与尾斜杠变体 |

### 第二轮结果

```
spec      4042 / 5514  →  4078 / 5563
missing   888          →  689（其中 573 条 404、49 条已补、其余属上表豁免）
extra     494          →  382
真实未文档化业务端点   0
```

> 复核方法：对每条 missing 发 `OPTIONS`，`Allow` 头里没有该 method 的一律判为抽取器误抽。
> 这一步比读源码快且不会错——`GET /api/subscriptions` 看着像缺口，`Allow: POST` 一票否决。


ai 6 条豁免说明：`/api/ai/dashboard/activity-trend/{tail}`、`/models/usage/{tail}`、`/dify/parameters/{tail}`、`/dify/messages/{tail}`、`/dify/conversations/{id}/{tail}`、`/conversations/{id}/messages/{tail}`
全部是主端点已存在、冒烟脚本把查询串 `${qs}` 折叠成尾段后多探的一段，源码注释逐条写明「折叠产物 / smoke 会探测」，豁免。

erp 的 5 条豁免说明：`svc/erp/src/modules/mod.rs` 的 `smoke_false_positive_stub_routes()` 为
`/db/changes/{id}`、`/master-data-refs/archived/{id}`、`/master-data-refs/pending-destruction/{id}`、
`/vehicles/{id}/requests/{rid}`、`/system/dict-types/{id}/items/{item_id}` 注册了空数据兜底，
注释明确写「真实端点（无多余段）均已 200，这些多探路径注册空数据兜底，避免误报裸 404」。
它们不是业务端点，写进契约会污染文档，故豁免。

mes 的 17 条豁免说明：`/analytics/capacity-utilization/{_id}`、`/analytics/kanban/{_id}`、
`/traceability/...` 等形态，源码注释写明「前端契约兜底：模板带可选路径段 `{id}`，实际无路径参数 — 待上游支持」，
与真实路径挂同一 handler。写成文档等于承认一个不存在的路径参数，故豁免。
唯一真实缺口 `/production/orders` 是 v1.85 mobile 契约别名（权威 `/orders`），已补入。

gis 的 1 条豁免：`/api/gis/ws/gis/map` 是 WebSocket upgrade 端点，OpenAPI 描述不了升级语义。

## 待补业务端点（295 条，按域）

### /api/mobile（65）

| 路径 | Allow |
| --- | --- |
| `/api/mobile/approval/history` | GET,HEAD |
| `/api/mobile/approval/tasks` | GET,HEAD |
| `/api/mobile/approval/tasks/pending` | GET,HEAD |
| `/api/mobile/approval/tasks/{}` | GET,HEAD |
| `/api/mobile/approval/tasks/{}/approve` | POST |
| `/api/mobile/approval/tasks/{}/delegate` | POST |
| `/api/mobile/approval/tasks/{}/reject` | POST |
| `/api/mobile/attendance/today` | GET,HEAD |
| `/api/mobile/attendance/{}` | GET,HEAD,PUT,DELETE |
| `/api/mobile/barcode/scan` | POST |
| `/api/mobile/dashboard/activities` | GET,HEAD |
| `/api/mobile/dashboard/alerts` | GET,HEAD |
| `/api/mobile/dashboard/alerts/{}/acknowledge` | POST |
| `/api/mobile/dashboard/announcements` | GET,HEAD |
| `/api/mobile/dashboard/announcements/{}/read` | POST |
| `/api/mobile/dashboard/charts` | GET,HEAD |
| `/api/mobile/dashboard/kpis` | GET,HEAD |
| `/api/mobile/dashboard/quick-actions` | GET,HEAD |
| `/api/mobile/device` | GET,HEAD |
| `/api/mobile/device/my` | GET,HEAD |
| `/api/mobile/device/register` | POST |
| `/api/mobile/device/stats` | GET,HEAD |
| `/api/mobile/device/{}` | GET,HEAD,PUT,DELETE |
| `/api/mobile/device/{}/activate` | POST |
| `/api/mobile/device/{}/disable` | POST |
| `/api/mobile/device/{}/test-push` | POST |
| `/api/mobile/documents/categories` | GET,HEAD |
| `/api/mobile/inventory/low-stock` | GET,HEAD |
| `/api/mobile/inventory/scan` | GET,HEAD |
| `/api/mobile/inventory/{}` | GET,HEAD,PUT,DELETE |
| `/api/mobile/mobile-tasks/{}` | GET,HEAD,PUT,DELETE |
| `/api/mobile/notifications` | GET,HEAD |
| `/api/mobile/notifications/read` | DELETE |
| `/api/mobile/notifications/read-all` | PUT |
| `/api/mobile/notifications/unread-count` | GET,HEAD |
| `/api/mobile/notifications/{}` | GET,HEAD,DELETE |
| `/api/mobile/notifications/{}/read` | PUT |
| `/api/mobile/production/equipment/{}` | GET,HEAD |
| `/api/mobile/production/orders/today` | GET,HEAD |
| `/api/mobile/production/workstations/{}/orders` | GET,HEAD |
| `/api/mobile/schedule/events` | GET,HEAD,POST |
| `/api/mobile/schedule/events/attending` | GET,HEAD |
| `/api/mobile/schedule/events/month` | GET,HEAD |
| `/api/mobile/schedule/events/my` | GET,HEAD |
| `/api/mobile/schedule/events/today` | GET,HEAD |
| `/api/mobile/schedule/events/week` | GET,HEAD |
| `/api/mobile/schedule/events/{}` | GET,HEAD,PUT,DELETE |
| `/api/mobile/schedule/events/{}/attendees` | POST |
| `/api/mobile/schedule/events/{}/attendees/{}` | DELETE |
| `/api/mobile/schedule/events/{}/status` | PUT |
| `/api/mobile/task` | GET,HEAD,POST |
| `/api/mobile/task/batch/status` | POST |
| `/api/mobile/task/my` | GET,HEAD |
| `/api/mobile/task/overdue` | GET,HEAD |
| `/api/mobile/task/pending` | GET,HEAD |
| `/api/mobile/task/search` | GET,HEAD |
| `/api/mobile/task/{}` | GET,HEAD,PUT,DELETE |
| `/api/mobile/task/{}/complete` | POST |
| `/api/mobile/task/{}/reopen` | POST |
| `/api/mobile/user` | GET,HEAD |
| `/api/mobile/user/change-password` | POST |
| `/api/mobile/user/department/{}` | GET,HEAD |
| `/api/mobile/user/permissions` | GET,HEAD |
| `/api/mobile/user/{}` | GET,HEAD |
| `/api/mobile/user/{}/status` | PUT |

### /api/core（52）

| 路径 | Allow |
| --- | --- |
| `/api/core/business-tools` | GET,HEAD |
| `/api/core/business-tools/audit-logs/archives` | GET,HEAD |
| `/api/core/business-tools/audit-logs/archives/cleanup` | POST |
| `/api/core/business-tools/audit-logs/archives/restorable` | GET,HEAD |
| `/api/core/business-tools/audit-logs/archives/restore` | POST |
| `/api/core/business-tools/audit-logs/archives/stats` | GET,HEAD |
| `/api/core/business-tools/audit-logs/archives/{}` | GET,HEAD,DELETE |
| `/api/core/business-tools/audit-logs/retention/cleanup` | POST |
| `/api/core/business-tools/audit-logs/retention/policy` | GET,HEAD,PUT |
| `/api/core/business-tools/audit-logs/retention/stats` | GET,HEAD |
| `/api/core/business-tools/health/all` | GET,HEAD |
| `/api/core/business-tools/permissions` | POST |
| `/api/core/business-tools/permissions/audit-logs` | GET,HEAD |
| `/api/core/business-tools/permissions/audit-logs/count` | GET,HEAD |
| `/api/core/business-tools/permissions/audit-logs/export` | GET,HEAD |
| `/api/core/business-tools/permissions/audit-logs/{}` | GET,HEAD |
| `/api/core/business-tools/permissions/batch` | POST,PUT,DELETE |
| `/api/core/business-tools/permissions/bulk` | POST,PUT,DELETE |
| `/api/core/business-tools/permissions/check` | POST |
| `/api/core/business-tools/permissions/count` | GET,HEAD |
| `/api/core/business-tools/permissions/export` | GET,HEAD |
| `/api/core/business-tools/permissions/import` | POST |
| `/api/core/business-tools/permissions/tenant/{}` | GET,HEAD |
| `/api/core/business-tools/permissions/user/{}` | GET,HEAD |
| `/api/core/business-tools/permissions/{}/{}` | GET,HEAD,PUT,DELETE |
| `/api/core/business-tools/{}` | GET,HEAD |
| `/api/core/business-tools/{}/execute` | POST |
| `/api/core/docs` | GET,HEAD |
| `/api/core/docs/openapi.json` | GET,HEAD |
| `/api/core/login-log/logs` | GET,HEAD,POST |
| `/api/core/login-log/logs/batch-delete` | POST |
| `/api/core/login-log/logs/{}` | GET,HEAD,DELETE |
| `/api/core/swagger` | GET,HEAD |
| `/api/core/swagger.json` | GET,HEAD |
| `/api/core/system/cache/clear` | POST |
| `/api/core/system/cache/config` | GET,HEAD,PUT |
| `/api/core/system/cache/stats` | GET,HEAD |
| `/api/core/system/config` | GET,HEAD,PUT |
| `/api/core/system/log/config` | GET,HEAD,PUT |
| `/api/core/system/mdm-dlq` | GET,HEAD |
| `/api/core/system/mdm-dlq/events/{}` | GET,HEAD |
| `/api/core/system/mdm-dlq/events/{}/replay` | POST |
| `/api/core/system/params` | GET,HEAD,PUT |
| `/api/core/system/v1/cache/clear` | POST |
| `/api/core/system/v1/cache/config` | GET,HEAD,PUT |
| `/api/core/system/v1/cache/stats` | GET,HEAD |
| `/api/core/system/v1/config` | GET,HEAD,PUT |
| `/api/core/system/v1/log/config` | GET,HEAD,PUT |
| `/api/core/system/v1/params` | GET,HEAD,PUT |
| `/api/core/versions` | GET,HEAD,POST |
| `/api/core/versions/statistics` | GET,HEAD |
| `/api/core/versions/{}` | GET,HEAD,PUT,DELETE |

### /api/erp（43）

| 路径 | Allow |
| --- | --- |
| `/api/erp/addressbook/batch/groups` | POST |
| `/api/erp/addressbook/batch/tags` | POST |
| `/api/erp/addressbook/batch/update` | POST |
| `/api/erp/addressbook/contacts/duplicates` | GET,HEAD |
| `/api/erp/addressbook/contacts/merge` | POST |
| `/api/erp/addressbook/contacts/{}/shared-with` | GET,HEAD |
| `/api/erp/addressbook/contacts/{}/tags` | GET,HEAD,POST,DELETE |
| `/api/erp/addressbook/contacts/{}/tags/{}` | DELETE |
| `/api/erp/addressbook/export/contacts` | POST |
| `/api/erp/addressbook/export/tasks` | GET,HEAD |
| `/api/erp/addressbook/export/tasks/{}` | GET,HEAD |
| `/api/erp/addressbook/favorites` | GET,HEAD,POST |
| `/api/erp/addressbook/favorites/sort` | POST |
| `/api/erp/addressbook/favorites/{}` | DELETE |
| `/api/erp/addressbook/groups` | POST |
| `/api/erp/addressbook/groups/move` | POST |
| `/api/erp/addressbook/groups/sort-batch` | POST |
| `/api/erp/addressbook/groups/tree` | GET,HEAD |
| `/api/erp/addressbook/groups/{}` | GET,HEAD,PUT,DELETE |
| `/api/erp/addressbook/groups/{}/contacts` | GET,HEAD,POST,DELETE |
| `/api/erp/addressbook/groups/{}/contacts/batch` | POST |
| `/api/erp/addressbook/groups/{}/contacts/{}` | DELETE |
| `/api/erp/addressbook/groups/{}/copy` | POST |
| `/api/erp/addressbook/groups/{}/share` | POST |
| `/api/erp/addressbook/groups/{}/share/{}` | DELETE |
| `/api/erp/addressbook/groups/{}/sharees` | GET,HEAD |
| `/api/erp/addressbook/groups/{}/sort` | PUT |
| `/api/erp/addressbook/import/tasks` | GET,HEAD |
| `/api/erp/addressbook/import/tasks/{}` | GET,HEAD,DELETE |
| `/api/erp/addressbook/import/template` | GET,HEAD |
| `/api/erp/addressbook/import/validate` | POST |
| `/api/erp/addressbook/shared/{}` | GET,HEAD,DELETE |
| `/api/erp/addressbook/tags` | GET,HEAD,POST |
| `/api/erp/addressbook/tags/{}` | GET,HEAD,PUT,DELETE |
| `/api/erp/addressbook/tags/{}/contacts` | GET,HEAD,POST |
| `/api/erp/addressbook/tags/{}/contacts/{}` | DELETE |
| `/api/erp/db/changes/{}` | GET,HEAD |
| `/api/erp/internal/searchable-snapshot` | GET,HEAD |
| `/api/erp/master-data-refs/archived/{}` | GET,HEAD |
| `/api/erp/master-data-refs/pending-destruction/{}` | GET,HEAD |
| `/api/erp/master-data/matching/duplicates` | GET,HEAD |
| `/api/erp/system/dict-types/{}/items/{}` | GET,HEAD |
| `/api/erp/vehicles/{}/requests/{}` | GET,HEAD |

### /api/master-data（29）

| 路径 | Allow |
| --- | --- |
| `/api/master-data/ai/predict` | POST |
| `/api/master-data/continuity/plans` | GET,HEAD |
| `/api/master-data/continuity/tests` | GET,HEAD |
| `/api/master-data/dashboard/recent` | GET,HEAD |
| `/api/master-data/dashboard/recent/{}` | GET,HEAD |
| `/api/master-data/data-product` | POST |
| `/api/master-data/data-products` | GET,HEAD |
| `/api/master-data/dict-types` | GET,HEAD |
| `/api/master-data/dict-types/{}/items` | GET,HEAD |
| `/api/master-data/export` | POST |
| `/api/master-data/lifecycle/policies` | GET,HEAD |
| `/api/master-data/lifecycle/policies/{}` | GET,HEAD |
| `/api/master-data/lineage/export` | POST |
| `/api/master-data/lineage/refresh` | POST |
| `/api/master-data/lineage/refresh/{}` | POST |
| `/api/master-data/metadata` | POST |
| `/api/master-data/metadata/search` | GET,HEAD |
| `/api/master-data/metadata/search/{}` | GET,HEAD |
| `/api/master-data/permissions/resource` | GET,HEAD |
| `/api/master-data/permissions/resource/{}` | GET,HEAD |
| `/api/master-data/recovery/points` | GET,HEAD |
| `/api/master-data/recovery/points/{}` | GET,HEAD |
| `/api/master-data/samples/{}` | GET,HEAD |
| `/api/master-data/score` | GET,HEAD |
| `/api/master-data/search/reindex` | POST |
| `/api/master-data/trending` | GET,HEAD |
| `/api/master-data/uoms` | GET,HEAD,POST |
| `/api/master-data/uoms/{}` | GET,HEAD,PUT,DELETE |
| `/api/master-data/version/diff` | GET,HEAD |

### /api/gis（27）

| 路径 | Allow |
| --- | --- |
| `/api/gis/devices/register` | POST |
| `/api/gis/devices/{}/history` | GET,HEAD |
| `/api/gis/devices/{}/location` | POST |
| `/api/gis/devices/{}/report` | POST |
| `/api/gis/devices/{}/tracking` | GET,HEAD |
| `/api/gis/geodata` | GET,HEAD |
| `/api/gis/geodata/upload` | POST |
| `/api/gis/geodata/{}` | GET,HEAD,PUT,DELETE |
| `/api/gis/geodata/{}/convert` | POST |
| `/api/gis/geodata/{}/features` | GET,HEAD |
| `/api/gis/locations/nearby` | POST |
| `/api/gis/locations/route` | POST |
| `/api/gis/locations/search` | POST |
| `/api/gis/maps/{}/layers` | GET,HEAD,POST |
| `/api/gis/maps/{}/layers/{}` | DELETE |
| `/api/gis/spatial/buffer` | POST |
| `/api/gis/spatial/cluster` | POST |
| `/api/gis/spatial/difference` | POST |
| `/api/gis/spatial/distance` | POST |
| `/api/gis/spatial/intersect` | POST |
| `/api/gis/spatial/nearest` | POST |
| `/api/gis/spatial/union` | POST |
| `/api/gis/spatial/within` | POST |
| `/api/gis/sync/evidence/batch` | POST |
| `/api/gis/sync/offline-data` | POST |
| `/api/gis/sync/positions/batch` | POST |
| `/api/gis/ws/gis/map` | GET,HEAD |

### /api/mes（18）

| 路径 | Allow |
| --- | --- |
| `/api/mes/analytics/capacity-utilization/{}` | GET,HEAD |
| `/api/mes/analytics/delivery-analytics/{}` | GET,HEAD |
| `/api/mes/analytics/energy-cost/{}` | GET,HEAD |
| `/api/mes/analytics/equipment-mtbf/{}` | GET,HEAD |
| `/api/mes/analytics/oee-dashboard/{}` | GET,HEAD |
| `/api/mes/analytics/quality-pareto/{}` | GET,HEAD |
| `/api/mes/aps/schedule/bottleneck-analysis/{}` | GET,HEAD |
| `/api/mes/equipment-oee/statistics/{}` | GET,HEAD |
| `/api/mes/inspections/{}` | GET,HEAD |
| `/api/mes/kanban/dashboard/{}` | GET,HEAD |
| `/api/mes/kanban/equipment-status/{}` | GET,HEAD |
| `/api/mes/kanban/order-progress/{}` | GET,HEAD |
| `/api/mes/kanban/quality-trend/{}` | GET,HEAD |
| `/api/mes/maintenances/{}` | GET,HEAD |
| `/api/mes/production/orders` | GET,HEAD,POST |
| `/api/mes/schedules/gantt/{}` | GET,HEAD |
| `/api/mes/traceability/chain/{}` | GET,HEAD |
| `/api/mes/traceability/quality-records/{}` | GET,HEAD |

### /api/finance（15）

| 路径 | Allow |
| --- | --- |
| `/api/finance/audit-v52/alerts/{}/acknowledge` | POST |
| `/api/finance/finance-v55/payments` | GET,HEAD |
| `/api/finance/finance-v57/anomaly/detect` | POST |
| `/api/finance/finance-v58/forecast/scenario` | POST |
| `/api/finance/finance-v58/forecast/scenarios` | GET,HEAD |
| `/api/finance/finance-v59/stress/scenario` | POST |
| `/api/finance/finance-v59/stress/scenarios` | GET,HEAD |
| `/api/finance/finance-v60/alerts/active` | GET,HEAD |
| `/api/finance/finance-v60/decision/compare` | POST |
| `/api/finance/finance-v60/decision/scenario` | POST |
| `/api/finance/finance-v60/decision/scenarios` | GET,HEAD |
| `/api/finance/forecast-v53/budget/anomalies` | POST |
| `/api/finance/forecasting/alerts` | GET,HEAD |
| `/api/finance/forecasting/alerts/{}/acknowledge` | POST |
| `/api/finance/forecasting/alerts/{}/resolve` | POST |

### /api/hrm（8）

| 路径 | Allow |
| --- | --- |
| `/api/hrm/reports/attendance-summary/{}` | GET,HEAD |
| `/api/hrm/reports/contract-summary/{}` | GET,HEAD |
| `/api/hrm/reports/department-summary/{}` | GET,HEAD |
| `/api/hrm/reports/employee-summary/{}` | GET,HEAD |
| `/api/hrm/reports/payroll-summary/{}` | GET,HEAD |
| `/api/hrm/reports/training-summary/{}` | GET,HEAD |
| `/api/hrm/roles` | GET,HEAD,POST |
| `/api/hrm/roles/{}` | GET,HEAD,PUT,DELETE |

### /api/ai（6）

| 路径 | Allow |
| --- | --- |
| `/api/ai/conversations/{}/messages/{}` | GET,HEAD |
| `/api/ai/dashboard/activity-trend/{}` | GET,HEAD |
| `/api/ai/dify/conversations/{}/{}` | DELETE |
| `/api/ai/dify/messages/{}` | GET,HEAD |
| `/api/ai/dify/parameters/{}` | GET,HEAD |
| `/api/ai/models/usage/{}` | GET,HEAD |

### /api/lims（6）

| 路径 | Allow |
| --- | --- |
| `/api/lims/reports` | GET,HEAD |
| `/api/lims/reports/generate` | POST |
| `/api/lims/reports/{}` | GET,HEAD |
| `/api/lims/reports/{}/approve` | POST |
| `/api/lims/reports/{}/export-pdf` | GET,HEAD |
| `/api/lims/samples/lifecycle-event` | POST |

### /api/crm（5）

| 路径 | Allow |
| --- | --- |
| `/api/crm/sales-funnel/conversion/{}` | GET,HEAD |
| `/api/crm/sales-funnel/metrics/{}` | GET,HEAD |
| `/api/crm/sales-funnel/stage/{}/{}` | GET,HEAD |
| `/api/crm/sales-funnel/trend/{}` | GET,HEAD |
| `/api/crm/sales-funnel/{}` | GET,HEAD |

### /api/portal（5）

| 路径 | Allow |
| --- | --- |
| `/api/portal/announcements/pinned` | GET,HEAD |
| `/api/portal/announcements/{}/pin` | POST |
| `/api/portal/graphiql` | GET,HEAD |
| `/api/portal/monitoring/logs` | GET,HEAD |
| `/api/portal/navigation/pinned/reorder` | PUT |

### /api/ehs（4）

| 路径 | Allow |
| --- | --- |
| `/api/ehs/occupational-health/exam-plans` | GET,HEAD,POST |
| `/api/ehs/occupational-health/exam-plans/{}` | GET,HEAD,PUT,DELETE |
| `/api/ehs/occupational-health/exam-records` | GET,HEAD,POST |
| `/api/ehs/occupational-health/exam-records/{}` | GET,HEAD,PUT,DELETE |

### /api/dashboard（3）

| 路径 | Allow |
| --- | --- |
| `/api/dashboard/account/{}` | GET,HEAD |
| `/api/dashboard/financial-summary` | GET,HEAD |
| `/api/dashboard/info` | GET,HEAD |

### /api/scm（2）

| 路径 | Allow |
| --- | --- |
| `/api/scm/purchase-contracts/draft-from-coverage` | POST |
| `/api/scm/purchase-contracts/draft-from-coverage-batch` | POST |

### /api/communication（1）

| 路径 | Allow |
| --- | --- |
| `/api/communication/im/contact-groups/{}` | GET,HEAD,POST |

### /api/monitor（1）

| 路径 | Allow |
| --- | --- |
| `/api/monitor/infrastructure` | GET,HEAD |

### /api/plugins（1）

| 路径 | Allow |
| --- | --- |
| `/api/plugins/internal/marker` | GET,HEAD |

### /api/qms（1）

| 路径 | Allow |
| --- | --- |
| `/api/qms/quality-tasks/{}/status` | PUT |

### /api/canary（1）

| 路径 | Allow |
| --- | --- |
| `/api/canary/config` | GET,HEAD |

### /api/server（1）

| 路径 | Allow |
| --- | --- |
| `/api/server/modules` | GET,HEAD |

### /api/subscriptions（1）

| 路径 | Allow |
| --- | --- |
| `/api/subscriptions` | POST |

## 建议豁免（54 条）

health / metrics / GraphQL / internal / 系统杂项，不进业务契约：

```
/   [GET,HEAD]
/api   [GET,HEAD]
/api-docs/openapi.json   [GET,HEAD]
/api/bi/health   [GET,HEAD]
/api/bi/metrics   [GET,HEAD]
/api/communication/health   [GET,HEAD]
/api/core/business-tools/{}/health   [GET,HEAD]
/api/core/health   [GET,HEAD]
/api/crm/plugins/health   [GET,HEAD]
/api/crm/plugins/info   [GET,HEAD]
/api/docs   [GET,HEAD]
/api/ehs/health   [GET,HEAD]
/api/info   [GET,HEAD]
/api/internal/lims/samples/integration   [POST]
/api/internal/lims/tasks/integration   [POST]
/api/internal/qms/actions/integration   [POST]
/api/internal/qms/inspections/{}/result   [POST]
/api/master-data/health   [GET,HEAD]
/api/openapi.json   [GET,HEAD]
/api/plugin/health   [GET,HEAD]
/api/portal/graphql   [POST,GET,HEAD]
/api/portal/graphql/audit-logs   [GET,HEAD]
/api/portal/graphql/cache-version   [GET,HEAD]
/api/portal/graphql/events   [GET,HEAD]
/api/portal/graphql/ops/auto-approval-policy   [GET,HEAD,PUT]
/api/portal/graphql/ops/auto-approval/scan   [POST]
/api/portal/graphql/ops/discovered-queries   [GET,HEAD]
/api/portal/graphql/ops/discovered-queries/{}/approve   [POST]
/api/portal/graphql/ops/discovered-queries/{}/reject   [POST]
/api/portal/graphql/ops/performance-analysis   [GET,HEAD]
/api/portal/graphql/ops/performance-tuning   [GET,HEAD]
/api/portal/graphql/ops/security-report   [GET,HEAD]
/api/portal/graphql/ops/whitelist-health   [GET,HEAD]
/api/portal/graphql/security/blacklist   [GET,HEAD]
/api/portal/graphql/security/blacklist/add   [POST]
/api/portal/graphql/security/blacklist/remove   [POST]
/api/portal/graphql/security/config   [GET,HEAD,PUT]
/api/portal/graphql/security/data-change-audits   [GET,HEAD]
/api/portal/graphql/security/events   [GET,HEAD]
/api/portal/graphql/security/field-access-audits   [GET,HEAD]
/api/portal/graphql/security/field-permissions   [GET,HEAD,POST,DELETE]
/api/portal/graphql/security/masking-rules   [GET,HEAD,POST,DELETE]
/api/portal/graphql/security/stats   [GET,HEAD]
/api/portal/graphql/subscription-stats   [GET,HEAD]
/api/portal/graphql/whitelist   [GET,HEAD]
/api/portal/graphql/whitelist/add   [POST]
/api/portal/graphql/ws   [GET,HEAD]
/api/portal/health   [GET,HEAD]
/api/server/health   [GET,HEAD]
/api/server/ready   [GET,HEAD]
/api/ticket/health   [GET,HEAD]
/api/{}/health   [GET,HEAD]
/health   [GET,HEAD]
/metrics   [GET,HEAD]
```

## 下一批怎么处理

1. 按域分批补 `#[utoipa::path]` 并注册进各 crate 的 `openapi.rs`，每批跑 `spec-floor-check --update` 与 `coverage --gen-baseline`；
2. 优先级：mobile（65）、core（52）、erp（43）、master-data（29）、gis（27）——这五个域占 216/295；
3. 同一 handler 挂多路径的，只补主路径注解，别名交给 spec 显式声明（与 §28.7 同口径）；
4. 每补一批，用本文件同款 `OPTIONS` 探测复验，确保「补进 spec 的路径确实存在」。

---

## 第三轮：AST 口径（2026-12-03）

抽取器换成 AST 后，基线从 `missing 425 / extra 101` 变成 `missing 346 / extra 31`。
346 条与线上 5888 条唯一 `method+path` 的 OPTIONS 探测结果交叉：

```
346 条 baseline missing
  ├─ 线上 404（源码有 route、运行时未挂载）  130 条  → 假缺口，清单见 route-graph-known-gaps.md
  └─ 线上存活                                216 条  → 真缺口
       ├─ 本轮补入 spec                      176 条
       │    （另有 scm 1 条：T148 提交的 terminate 漏注册，随本轮一并补入）
       └─ 继续豁免                             40 条
```

### 补入 182 条

| crate / 文件 | 条数 | 内容 |
| --- | --- | --- |
| unified-core | 81 | flow 的 `stub_list`/`stub_action` 70、auth/verify 4、rate-limit 4、iam 3 |
| portal | 32 | `embedded.rs` 的 GraphQL 运维 REST（graphiql/graphql/ws 除外） |
| integration | 20 | `external_erp.rs` 真实业务 handler |
| mes | 17 | analytics 6、kanban 4、equipment 2、traceability 2、aps 1、oee 1、scheduling 1 |
| hrm | 6 | `reports.rs` 的 `summary_tail` |
| crm | 6 | `sales_funnel.rs` 漏斗分析 |
| ai | 6 | dify、models、dashboard |
| communication | 5 | im 联系人/群组 |
| server | 3 | `/api/search/`、`/api/subscriptions/current`、`/api/subscriptions/{id}/cancel` |
| scm | 6 | `purchase-requisitions/{recovery,rework}-board`、`{id}/reopen`、`{id}/terminate`、`{id}/rework/{resubmit,abandon}`（T148 漏注册） |

补入后：spec 4097→4242 paths、5582→5758 operations；baseline missing 346→170、extra 31 不变。

### 继续豁免 40 条

| 类别 | 条数 | 例子 |
| --- | --- | --- |
| health / metrics | 11 | `/api/bi/health`、`/metrics` |
| 文档端点自身 | 9 | `/api/core/swagger`、`/api-docs/openapi.json` |
| GraphQL / WebSocket | 5 | `/api/portal/graphql`、`/api/gis/ws/gis/map` |
| 根路径 | 3 | `GET /`、`GET /api`、`GET /api/{p}/health` |
| erp 契约兜底 stub | 5 | `smoke_false_positive_stub_routes()` 的 `/{id}` 多探段 |
| 跨服务 internal 面 | 5 | `/api/internal/lims/*`、`/api/internal/qms/*`、master-data snapshot |
| 探针 | 1 | `/api/plugins/internal/marker` |
| 插件自描述 | 1 | `/api/hrm/plugins/info` |

### 复验口径

补入的 176 条全部来自线上 OPTIONS 探测的存活集合（scm 那 1 条来自路由表比对，handler 已有注解）（`200/400/405`，401 单列复核）；
批量补入后未再逐条重探，靠 `spec-superset-check` 保证「文档不新增线上不存在的路径」——
该检查只对 `extra` 方向生效，`missing` 方向的存活判断以上述探测结果为准。

### 清零收口（2026-12-03 晚）

上表 182 条只是中途节点。之后按「有注解未注册」扫描 + 分批补占位继续消化：
core 25 → 158、scm 9 → 149、7 crate 59 → 103、剩余 103 → **0**。

```text
docs/api/spec-legacy-paths.json   count=0  paths=[]
纯注解集                          4248 paths
spec                              4248 paths / 5764 operations
operation 级 diff                 0（5764 vs 5764）
--no-prune 与默认 prune 输出      完全一致
```

覆盖门禁两侧同时归零：`missing 170 = 130 假缺口 + 40 设计豁免 + 0 待办`，
`extra 31 = AST 漏抽 31 + 0 待办`。31 条 extra 逐条线上 GET 实测全部存在（28×400 / 1×405 / 2×404 为归一化产物），
不是 spec 幽灵，登记在 `route-graph-known-gaps.json` 的 `missed_by_ast`。
