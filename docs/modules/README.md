# Modules 文档

> 业务模块规格（business/ 与 core/ 模块说明）
> 最后更新：2026-11-07（W6-B 批次 1：新增 portal / mobile / unified-core）

## 文件清单

### core/（核心模块）

- [ai-api.md](./core/ai-api.md)
- [ai-module.md](./core/ai-module.md)
- [ai-usage-guide.md](./core/ai-usage-guide.md)
- [bi-api.md](./core/bi-api.md)
- [bi-module.md](./core/bi-module.md)
- [unified-core-module.md](./core/unified-core-module.md)（2026-11-07 新增）

### business/（业务模块）

- [crm-module.md](./business/crm-module.md)
- [ehs-module.md](./business/ehs-module.md)
- [erp-module.md](./business/erp-module.md)
- [finance-module.md](./business/finance-module.md)
- [gis-module.md](./business/gis-module.md)
- [hrm-module.md](./business/hrm-module.md)
- [lims-module.md](./business/lims-module.md)
- [mes-module.md](./business/mes-module.md)
- [mobile-module.md](./business/mobile-module.md)（2026-11-07 新增）
- [pdm-module.md](./business/pdm-module.md)
- [pm-module.md](./business/pm-module.md)
- [portal-module.md](./business/portal-module.md)（2026-11-07 新增）
- [qms-module.md](./business/qms-module.md)
- [rd-module.md](./business/rd-module.md)
- [scm-module.md](./business/scm-module.md)
- [srm-module.md](./business/srm-module.md)
- [wms-module.md](./business/wms-module.md)

## 覆盖缺口（2026-11-07 盘点）

`svc/` 共 28 个业务服务（不含 `server` 与 `migration-sdk`）。当前 `docs/modules` 的 23 篇模块文档覆盖 **20 个服务**：
crm、ehs、erp、finance、gis、hrm、lims、mes、pdm、pm、qms、rd、scm、srm、wms、ai、analytics（bi）、portal、mobile、unified-core。

尚缺 **8 个**（盘点前为 20 篇文档覆盖 17 个服务、缺 11 个；本批补齐 3 个后为 23 篇覆盖 20 个服务、缺 8 个）：

| # | 服务 | 端口 | 现有可复用材料 |
|---|---|---|---|
| 1 | communication | 8084 | `docs/api/API_NOTIFICATION.md`、`docs/quality/module-permission-unification-2026-11-07.md` |
| 2 | integration | 8072 | `docs/api/API_INTEGRATION.md`、`docs/architecture/decision-d3-integration-data-ownership.md` |
| 3 | master-data | — | `docs/quality/master-data-contract-review-2026-10-20.md` |
| 4 | monitor | 8095 | `docs/api/API_MONITOR.md`、`docs/quality/runtime-ddl-shadow-audit.md` |
| 5 | plugin-registry | 8096 | `docs/api/plugins-api.md` |
| 6 | search | 8082 | `docs/reports/e2e/modules/b4_search.md` |
| 7 | ticket | — | `docs/modules/business/pm-module.md`（工单部分） |
| 8 | tms | — | `docs/reports/e2e/modules/` 相关记录 |

补齐要求：每篇必须包含真实入口（端口/前缀）、端点清单、数据表（schema.table）、模块门与动作权限、已知约束；死链 0。

> 返回 [docs/README.md](../README.md) 总索引
