# to_bind v75 重建池（2026-12-05）

> 脚本：`scripts/rebuild-to-bind-pool.py --tag v75`；后端路由 6402（utoipa + Router::route）× 前端 api 调用 3702。
> 口径：后端有文档端点 + 前端无 api 调用 → 候选；P0=写+弱引用 / P1=写+无引用 / P2=读+弱引用 / 下线候选=读+无引用。
> 「契约兜底桩」= `.route(..., get(contract_fallbacks::ok/list/array))`：契约已定、实现未做，线上返回空数据，属待实现。
> 「占位/别名」= handler 为 `_doc_*`（spec 占位，后端未实现）或 `_alias_*`（历史路径文档别名），未挂载；删了会让 spec 掉条目、假缺口变多，故不进优先级也不进下线候选。
> 「非前端绑定」= 命中 `docs/design/fe-bind-pool-non-frontend-exempt.json`，管理端/运维/WS 等有意不绑前端，不计入优先级。

**候选总数：1030**（另列占位/别名 221 条、契约兜底桩 33 条、非前端绑定豁免 26 条）

## 优先级分布
| 优先级 | 数量 |
|---|---|
| P0 | 5 |
| P1 | 160 |
| P2 | 49 |
| 下线候选 | 816 |
| 占位/别名 | 221 |
| 契约兜底桩 | 33 |
| 非前端绑定 | 26 |

## 按服务分布（前 15，仅计可执行候选）
| 服务 | 候选 | 豁免 |
|---|---|---|
| finance | 202 | 0 |
| unified-core | 164 | 13 |
| erp | 139 | 2 |
| master-data | 76 | 0 |
| ai | 51 | 2 |
| mobile | 51 | 0 |
| plugin-registry | 43 | 0 |
| analytics | 42 | 0 |
| pdm | 40 | 1 |
| lims | 27 | 0 |
| portal | 25 | 1 |
| mes | 23 | 0 |
| scm | 22 | 2 |
| hrm | 18 | 0 |
| integration | 18 | 0 |

## 下线候选分层（offline_evidence）
| 分层 | 数量 |
|---|---|
| 无痕 | 0 |
| 疑似差异 | 0 |
无痕 = 前端源码查不到该 path 尾段痕迹，可分批下线；疑似差异 = 前端有相近片段，需人工确认是否已迁移。

## 下线候选内部引用（internal_ref）
| 分层 | 数量 |
|---|---|
| doc-only | 30 |
| spec-only | 251 |
| referenced | 535 |
spec-only = 除定义与 openapi 注册外无任何引用（死路由候选）；doc-only = 仅出现 1 次（spec 占位端点，不该删）。

## 下线候选挂载状态
| handler_mounted | 数量 |
|---|---|
| no（未挂载，请求 404） | 4 |
| yes（已挂载，需按消费者判断） | 812 |
未挂载 4 条里 1 条是 `_doc_*` / `_alias_*` 占位或别名 handler（后端语义由别的 handler 提供，或尚未实现），属「假缺口 / 别名治理」，**不是可删路由**；已挂载的才是活路由，删它等于删线上能力，只能按业务决定是否下线或补前端。

## 豁免命中
| 前缀 | 命中 |
|---|---|
| `/health` | 8 |
| `extra` | 5 |
| `/metrics` | 4 |
| `/ws/` | 3 |
| `/api-docs/openapi.json` | 2 |
| `/purchase-orders/health-` | 2 |
| `/api-docs` | 1 |
| `/healthz` | 1 |

## 与 v74 对比
- 新增候选：902
- 移出候选（已绑定或路由变化）：395

### 新增（前 20）
| method | path |
|---|---|
| DELETE | `/api/communication/im/contact-groups/{id}` |
| DELETE | `/api/core/file/images/{id}/thumbnails/{tid}` |
| DELETE | `/api/core/file/scan/quarantine/{id}` |
| DELETE | `/api/core/file/storage/buckets/{id}` |
| DELETE | `/api/core/file/storage/categories/{id}` |
| DELETE | `/api/core/flow/categories/{id}` |
| DELETE | `/api/core/flow/delegates/{id}` |
| DELETE | `/api/core/flow/form-definitions/{id}` |
| DELETE | `/api/core/flow/form-instances/{id}` |
| DELETE | `/api/core/iam/auth/verify` |
| DELETE | `/api/ehs/emergency-plans/categories/{id}` |
| DELETE | `/api/ehs/environmental-compliance/monitoring/types/{id}` |
| DELETE | `/api/ehs/environmental-compliance/regulations/categories/{id}` |
| DELETE | `/api/ehs/occupational-health/exam-plans/{id}` |
| DELETE | `/api/ehs/occupational-health/exam-records/{id}` |
| DELETE | `/api/finance/compliance-v51/control-points/{id}` |
| DELETE | `/api/finance/finance-v57/report/{id}` |
| DELETE | `/api/finance/payment-records/{payment_id}` |
| DELETE | `/api/finance/reports/consolidated/entities/{entity_id}` |
| DELETE | `/api/integration/external-erp/connections/{id}/company-mappings/{mapping_id}` |

### 移出（前 20）
| method | path |
|---|---|
| DELETE | `/api/portal/adaptive-execution/streams/{id}/unsubscribe` |
| GET | `/access-logs/user/{user_id}` |
| GET | `/addressbook/contacts/duplicates` |
| GET | `/addressbook/contacts/{id}/tags` |
| GET | `/addressbook/export/tasks` |
| GET | `/addressbook/groups/tree` |
| GET | `/addressbook/groups/{id}/contacts` |
| GET | `/addressbook/import/tasks` |
| GET | `/addressbook/import/template` |
| GET | `/addressbook/tags/{id}/contacts` |
| GET | `/analytes` |
| GET | `/announcements/pinned` |
| GET | `/api/ai/connectors/query` |
| GET | `/api/ai/dify/chat/stream` |
| GET | `/api/ai/dsh/agent/stream` |
| GET | `/api/core/flow/instances/{id}/approve` |
| GET | `/api/core/flow/instances/{id}/reject` |
| GET | `/api/core/flow/workflows/{id}/publish` |
| GET | `/api/core/flow/workflows/{id}/unpublish` |
| GET | `/api/ehs/hazardous-materials/stock-records` |
