# Cargo Path 依赖图 · Docker 镜像裁剪核对表

> 自动生成：`node scripts/ci/gen-cargo-dep-map.mjs --write`（2026-12-05）。
> 校验：`node scripts/ci/gen-cargo-dep-map.mjs --check`（依赖边 / feature 聚合 / 镜像矩阵任一漂移即失败）。
> 用途：CI 拥堵治理方向 C（main 主干 Docker 矩阵按路径裁剪）的前置核对基线；本表不改任何 CI workflow。

## 1. 结论速览

- workspace 成员 **42** 个：lib 共享 **12**、业务服务 **28**、server 聚合 **1**、tools 其余。
- 业务服务之间**不直接 path 依赖**：跨业务聚合只发生在 `topems-server`（单体入口）；业务 crate 仅依赖 lib 共享层。
- 改动某业务 crate → 需重建：该 crate 对应的独立镜像（若有）+ **monolith 单体镜像**（该模块编入 default features 时）。
- 改动某 lib crate → 需重建：所有运行期依赖它的业务镜像 + monolith；lib 内部依赖链见 §4。
- 裁剪前务必对照 §4 反向波及表；default features 编入清单见 §5。

## 2. Docker 镜像 ↔ crate 对照

| 镜像 service | crate / binary | 目录 | 类型 | 编入 monolith |
|---|---|---|---|---|
| erp | topems-erp | erp | service | 是 |
| finance | topems-finance | finance | service | 是 |
| ai | topems-ai | ai | service | 是 |
| hrm | topems-hrm | hrm | service | 是 |
| pm | topems-pm | pm | service | 是 |
| crm | topems-crm | crm | service | 是 |
| mes | topems-mes | mes | service | 是 |
| pdm | topems-pdm | pdm | service | 是 |
| scm | topems-scm | scm | service | 是 |
| wms | topems-wms | wms | service | 是 |
| srm | topems-srm | srm | service | 是 |
| qms | topems-qms | qms | service | 是 |
| lims | topems-lims | lims | service | 是 |
| ehs | topems-ehs | ehs | service | 是 |
| rd | topems-rd | rd | service | 是 |
| analytics | topems-analytics | analytics | service | 是 |
| portal | topems-portal | portal | service | 是 |
| mobile | topems-mobile | mobile | service | 是 |
| gis | topems-gis | gis | service | 是 |
| integration | topems-integration | integration | service | 是 |
| unified-core | topems-unified-core | svc/unified-core | special | 是 |
| monolith | topems-server | svc/server | special | 否 |
| web | —（前端） | apps/web | frontend | — |

## 3. 业务 crate → 直接 workspace path 依赖（运行期）

| 业务 crate | 目录 | 独立镜像 | 运行期 path 依赖 | dev 依赖 |
|---|---|---|---|---|
| topems-ai | svc/ai | ai | topems-shared, topems-shared-ai, topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-mcp, topems-shared-observability, topems-shared-service-client | — |
| topems-analytics | svc/analytics | analytics | topems-shared-auth, topems-shared-bootstrap, topems-shared-core, topems-shared-db | — |
| topems-communication | svc/communication | — | topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event | — |
| topems-crm | svc/crm | crm | topems-shared, topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-service-client | topems-test-support |
| topems-ehs | svc/ehs | ehs | topems-shared, topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-service-client | — |
| topems-erp | svc/erp | erp | topems-shared, topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-service-client | topems-test-support |
| topems-finance | svc/finance | finance | topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-service-client | topems-test-support |
| topems-gis | svc/gis | gis | topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-observability | — |
| topems-hrm | svc/hrm | hrm | topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event | — |
| topems-integration | svc/integration | integration | topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-observability | — |
| topems-lims | svc/lims | lims | topems-shared-auth, topems-shared-bootstrap, topems-shared-core, topems-shared-db, topems-shared-event | — |
| topems-master-data | svc/master-data | — | topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event | — |
| topems-mes | svc/mes | mes | topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-service-client | topems-test-support |
| topems-mobile | svc/mobile | mobile | topems-shared, topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-observability, topems-shared-service-client | — |
| topems-monitor | svc/monitor | — | topems-shared-auth, topems-shared-bootstrap, topems-shared-core, topems-shared-db | — |
| topems-pdm | svc/pdm | pdm | topems-shared, topems-shared-auth, topems-shared-bootstrap, topems-shared-core, topems-shared-db, topems-shared-event | — |
| topems-plugin-registry | svc/plugin-registry | — | topems-shared-auth, topems-shared-bootstrap, topems-shared-core, topems-shared-db | — |
| topems-pm | svc/pm | pm | topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-service-client | — |
| topems-portal | svc/portal | portal | topems-shared-auth, topems-shared-bootstrap, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-observability, topems-shared-service-client | — |
| topems-qms | svc/qms | qms | topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-service-client | — |
| topems-rd | svc/rd | rd | topems-shared-auth, topems-shared-bootstrap, topems-shared-core, topems-shared-db, topems-shared-event | — |
| topems-scm | svc/scm | scm | topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event | topems-test-support |
| topems-search | svc/search | — | topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-mcp | — |
| topems-srm | svc/srm | srm | topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-service-client | — |
| topems-ticket | svc/ticket | — | topems-shared-auth, topems-shared-bootstrap, topems-shared-core, topems-shared-db | — |
| topems-tms | svc/tms | — | topems-shared-auth, topems-shared-bootstrap, topems-shared-core, topems-shared-db, topems-shared-event | — |
| topems-unified-core | svc/unified-core | unified-core | topems-shared, topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event, topems-shared-observability | topems-test-support |
| topems-wms | svc/wms | wms | topems-shared-auth, topems-shared-bootstrap, topems-shared-boundary, topems-shared-core, topems-shared-db, topems-shared-event | topems-test-support |

## 4. 反向波及：lib crate → 依赖它的成员（运行期）

> 改动左侧 lib 时，右侧成员对应镜像与 monolith 都需纳入重建范围。

| lib crate | 运行期被依赖于 |
|---|---|
| topems-shared | topems-ai, topems-crm, topems-ehs, topems-erp, topems-mobile, topems-pdm, topems-server, topems-unified-core |
| topems-shared-ai | topems-ai, topems-server, topems-shared |
| topems-shared-auth | topems-ai, topems-analytics, topems-communication, topems-crm, topems-ehs, topems-erp, topems-finance, topems-gis, topems-hrm, topems-integration, topems-lims, topems-master-data, topems-mes, topems-mobile, topems-monitor, topems-pdm, topems-plugin-registry, topems-pm, topems-portal, topems-qms, topems-rd, topems-scm, topems-search, topems-server, topems-shared, topems-shared-bootstrap, topems-shared-db, topems-shared-service-client, topems-srm, topems-ticket, topems-tms, topems-unified-core, topems-wms |
| topems-shared-bootstrap | topems-ai, topems-analytics, topems-communication, topems-crm, topems-ehs, topems-erp, topems-finance, topems-gis, topems-hrm, topems-integration, topems-lims, topems-master-data, topems-mes, topems-mobile, topems-monitor, topems-pdm, topems-plugin-registry, topems-pm, topems-portal, topems-qms, topems-rd, topems-scm, topems-search, topems-server, topems-shared, topems-srm, topems-ticket, topems-tms, topems-unified-core, topems-wms |
| topems-shared-boundary | topems-ai, topems-communication, topems-crm, topems-ehs, topems-erp, topems-finance, topems-gis, topems-hrm, topems-integration, topems-master-data, topems-mes, topems-mobile, topems-pm, topems-qms, topems-scm, topems-search, topems-srm, topems-unified-core, topems-wms |
| topems-shared-core | topems-ai, topems-analytics, topems-communication, topems-crm, topems-ehs, topems-erp, topems-finance, topems-gis, topems-hrm, topems-integration, topems-lims, topems-master-data, topems-mes, topems-mobile, topems-monitor, topems-pdm, topems-plugin-registry, topems-pm, topems-portal, topems-qms, topems-rd, topems-scm, topems-search, topems-server, topems-shared, topems-shared-ai, topems-shared-auth, topems-shared-bootstrap, topems-shared-db, topems-shared-event, topems-shared-observability, topems-shared-service-client, topems-srm, topems-ticket, topems-tms, topems-unified-core, topems-wms |
| topems-shared-db | topems-ai, topems-analytics, topems-communication, topems-crm, topems-ehs, topems-erp, topems-finance, topems-gis, topems-hrm, topems-integration, topems-lims, topems-master-data, topems-mes, topems-mobile, topems-monitor, topems-pdm, topems-plugin-registry, topems-pm, topems-portal, topems-qms, topems-rd, topems-scm, topems-search, topems-server, topems-shared, topems-shared-bootstrap, topems-srm, topems-ticket, topems-tms, topems-unified-core, topems-wms |
| topems-shared-event | topems-ai, topems-communication, topems-crm, topems-ehs, topems-erp, topems-finance, topems-gis, topems-hrm, topems-integration, topems-lims, topems-master-data, topems-mes, topems-mobile, topems-pdm, topems-pm, topems-portal, topems-qms, topems-rd, topems-scm, topems-search, topems-server, topems-shared, topems-shared-auth, topems-shared-bootstrap, topems-shared-observability, topems-shared-service-client, topems-srm, topems-tms, topems-unified-core, topems-wms |
| topems-shared-mcp | topems-ai, topems-search |
| topems-shared-observability | topems-ai, topems-gis, topems-integration, topems-mobile, topems-portal, topems-shared, topems-shared-auth, topems-shared-bootstrap, topems-shared-service-client, topems-unified-core |
| topems-shared-service-client | topems-ai, topems-crm, topems-ehs, topems-erp, topems-finance, topems-mes, topems-mobile, topems-pm, topems-portal, topems-qms, topems-server, topems-shared, topems-srm |
| topems-test-support | — |

## 5. monolith（topems-server）default features 编入清单

| module feature | 拉入 crate |
|---|---|
| module-advanced | topems-master-data, topems-analytics |
| module-ai | topems-ai |
| module-communication | topems-communication |
| module-core | topems-unified-core |
| module-crm | topems-crm |
| module-ehs | topems-ehs |
| module-erp | topems-erp |
| module-finance | topems-finance |
| module-gis | topems-gis |
| module-hrm | topems-hrm |
| module-integration | topems-integration |
| module-lims | topems-lims |
| module-mes | topems-mes |
| module-mobile | topems-mobile |
| module-monitor | topems-monitor |
| module-pdm | topems-pdm |
| module-plugin-registry | topems-plugin-registry |
| module-pm | topems-pm |
| module-portal | topems-portal |
| module-qms | topems-qms |
| module-rd | topems-rd |
| module-scm | topems-scm |
| module-search | topems-search |
| module-srm | topems-srm |
| module-subscription | —（占位 flag，无 dep） |
| module-ticket | topems-ticket |
| module-tms | topems-tms |
| module-wms | topems-wms |

## 6. 裁剪规则与未覆盖风险（落地方向 C 前必读）

### 6.1 安全裁剪规则

1. **业务 crate 改动**：重建该 crate 的独立镜像；若该 crate 在 §5 default 编入集合内，**同时重建 monolith**。
2. **lib crate 改动**：按 §4 反向表重建全部下游业务镜像 + monolith；lib 内部依赖链（如 shared-core → 其余 shared-*）需沿边传递。
3. **server / 聚合层改动**：重建 monolith；独立服务镜像不直接引用 server，无需联动。
4. **前端（apps/web, packages/*）改动**：仅重建 web 镜像，不触发 Rust 镜像。
5. 无法静态判定的依赖（target 条件、build script、proc-macro、未列入 workspace 的 path）一律**保守全量重建**，不得裁剪。

### 6.2 已知风险与保留项

- **default features 近乎全开**：§5 绝大多数业务模块默认编入 monolith，单体镜像裁剪空间有限；漏判一个上游即可能线上跑旧镜像。
- **dev 依赖不进运行镜像**：本表 dev 依赖仅作参考，不参与镜像重建判定。
- **SaaS / 进程外 HTTP 调用**：服务间经 service-client 通信，镜像独立部署；裁剪独立镜像时仍需确认对端契约未变。
- 本表由 `cargo metadata --no-deps` 生成，不含 registry 外部依赖；外部 crate 升级不在本裁剪口径内。
- 方向 C 落地前，须先用本表逐 crate 复核一遍路径裁剪规则；规则确认后再改 `docker-build.yml`。
