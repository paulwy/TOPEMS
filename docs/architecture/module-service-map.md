# 模块 ↔ 服务 ↔ API 前缀 ↔ 主表

> 自动生成：`node scripts/generate-module-service-map.mjs --write`（2027-01-02）。
> 校验：`node scripts/generate-module-service-map.mjs --check`（模块/服务/前缀/schema 任一新增未登记即失败）。

## 1. 模块 → 服务 → schema

| 模块 | 路由前缀 | API 前缀 | 服务 | schema | 主表（接口资源命中） |
|---|---|---|---|---|---|
| admin | `/admin` | `/api/core` `/api/core/api` `/api/crm` `/api/erp` `/api/finance` `/api/lims` `/api/monitor` `/api/rd` | crm, erp, finance, lims, monitor, rd, unified-core | crm, erp, finance, hrm, lims, master_data, public, rs, shared | `crm.audit_logs`<br>`crm.customers`<br>`erp.audit_logs`<br>`erp.bank_accounts`<br>`erp.customers`<br>`erp.materials`<br>`erp.vouchers`<br>`finance.accounting_subjects`<br>`finance.expenses`<br>`finance.payables` |
| ai | `/ai` | `/api/ai` `/api/core` | ai, unified-core | ai, ai_service, hrm, public, shared | `ai.documents`<br>`ai.vectors`<br>`hrm.vectors`<br>`ai.analysis_results`<br>`ai.document_chunks`<br>`ai.qa_history` |
| aps | `/aps` | `/api/mes` | mes | erp, mes, public | `mes.capacities`<br>`mes.demand_forecasts`<br>`mes.equipment_oee`<br>`mes.material_issues`<br>`mes.material_requirements`<br>`mes.material_returns`<br>`mes.process_flows`<br>`mes.process_routes`<br>`mes.production_lines`<br>`mes.shifts` |
| asset | `/asset` | `/api/erp` `/api/hrm` | erp, hrm | crm, erp, finance, hrm, iam, master_data, mobile, public, shared | `crm.audit_logs`<br>`crm.contracts`<br>`erp.assets`<br>`erp.audit_logs`<br>`erp.bank_accounts`<br>`erp.fixed_assets`<br>`hrm.audit_logs`<br>`hrm.candidates`<br>`hrm.companies`<br>`hrm.contracts` |
| automation | `/automation` | `/api/core/automation` | unified-core | hrm, public | 接口资源 `/designer` `/rules` `/runs` `/variables` 无同名表 |
| bi | `/bi` | `/api/bi` `/api/erp` `/api/gis` | bi, erp, gis | bi, crm, erp, finance, gis, hrm, iam, master_data, public | `bi.audit_logs`<br>`crm.audit_logs`<br>`erp.audit_logs`<br>`erp.bank_accounts`<br>`gis.business_locations`<br>`gis.devices`<br>`gis.factory_maps`<br>`gis.geodata`<br>`gis.locations`<br>`gis.maps` |
| crm | `/crm` | `/api/crm` `/api/erp` `/api/finance` | crm, erp, finance | crm, erp, finance, hrm, master_data, public, shared | `crm.audit_logs`<br>`crm.contacts`<br>`crm.customers`<br>`crm.interactions`<br>`crm.opportunities`<br>`crm.returns`<br>`crm.tags`<br>`erp.audit_logs`<br>`erp.bank_accounts`<br>`erp.customers` |
| doc | `/doc` | `/api/core/doc` `/api/core/file` | unified-core | hrm, public | 接口资源 `/attachments` `/documents` `/folders` `/preview` `/workspaces` 无同名表 |
| ehs | `/ehs` | `/api/ehs` | ehs | ehs, public | `ehs.hazard_control_measures`<br>`ehs.hazard_risk_assessments` |
| erp | `/erp` | `/api/core` `/api/crm` `/api/erp` `/api/finance` `/api/hrm` | crm, erp, finance, hrm, unified-core | crm, erp, finance, hrm, iam, master_data, mobile, public, shared | `crm.audit_logs`<br>`crm.contracts`<br>`crm.customers`<br>`erp.audit_logs`<br>`erp.bank_accounts`<br>`erp.customers`<br>`erp.suppliers`<br>`erp.vouchers`<br>`finance.accounting_subjects`<br>`finance.expenses` |
| finance | `/finance` | `/api/crm` `/api/erp` `/api/finance` `/api/hrm` | crm, erp, finance, hrm | crm, erp, finance, hrm, iam, master_data, mobile, public, shared | `crm.audit_logs`<br>`crm.contacts`<br>`crm.contracts`<br>`crm.customers`<br>`crm.interactions`<br>`crm.opportunities`<br>`crm.returns`<br>`crm.tags`<br>`erp.audit_logs`<br>`erp.bank_accounts` |
| gis | `/gis` | `/api/gis` | gis | gis, public | `gis.business_locations`<br>`gis.devices`<br>`gis.factory_maps`<br>`gis.geodata`<br>`gis.locations`<br>`gis.maps`<br>`gis.pipelines`<br>`gis.warehouse_locations`<br>`public.devices`<br>`gis.device_location_records` |
| hrm | `/hrm` | `/api/core` `/api/core/iam` `/api/hrm` | hrm, iam, unified-core | hrm, iam, mobile, public, shared | `hrm.audit_logs`<br>`hrm.candidates`<br>`hrm.companies`<br>`hrm.contracts`<br>`hrm.departments`<br>`hrm.employees`<br>`hrm.interviews`<br>`hrm.job_openings`<br>`hrm.payroll_details`<br>`hrm.payroll_items` |
| iam | `/iam` | `/api/core` `/api/core/iam` `/api/hrm` | hrm, iam, unified-core | hrm, iam, mobile, public, shared | `hrm.audit_logs`<br>`hrm.candidates`<br>`hrm.companies`<br>`hrm.contracts`<br>`hrm.departments`<br>`hrm.employees`<br>`hrm.interviews`<br>`hrm.job_openings`<br>`hrm.payroll_details`<br>`hrm.payroll_items` |
| im | `/im` | `/api/communication/im` `/api/communication/mail` | communication | communication, iam, public | `communication.notification_archive_config`<br>`communication.notification_push_subscriptions` |
| integration | `/integration` | `/api/integration` | integration | integration, public | `integration.conversion_rules`<br>`public.conversion_rules`<br>`integration.erp_connections`<br>`integration.erp_mappings`<br>`integration.lims_qms_sync`<br>`integration.mes_erp_sync`<br>`integration.mes_erp_sync_logs`<br>`integration.wms_scm_sync` |
| lims | `/lims` | `/api/lims` | lims | lims, public | `lims.audit_logs`<br>`lims.instruments`<br>`lims.reagents`<br>`lims.samples`<br>`lims.instrument_calibrations`<br>`lims.maintenance_records`<br>`lims.reagent_usages` |
| master | `/master` | `/api/core` | unified-core | hrm, public | `public.schema_registry`<br>`public.tenants` |
| mes | `/mes` | `/api/core/file` `/api/mes` | mes, unified-core | erp, hrm, mes, public | `mes.capacities`<br>`mes.demand_forecasts`<br>`mes.equipment_oee`<br>`mes.material_issues`<br>`mes.material_requirements`<br>`mes.material_returns`<br>`mes.process_flows`<br>`mes.process_routes`<br>`mes.production_lines`<br>`mes.shifts` |
| mobile | `/mobile` | `/api/communication/mail` `/api/communication/notification` `/api/core/flow` `/api/mobile` | communication, mobile, unified-core | communication, hrm, iam, mobile, public | `mobile.devices`<br>`mobile.push_config`<br>`mobile.shortcuts`<br>`public.approvals`<br>`public.devices`<br>`public.shortcuts`<br>`iam.users`<br>`communication.notification_archive_config`<br>`communication.notification_push_subscriptions`<br>`hrm.attendance_records` |
| monitor | `/monitor` | `/api/core` `/api/monitor` | monitor, unified-core | hrm, public | `public.alerts`<br>`public.reports`<br>`hrm.performance_goals`<br>`hrm.performance_reviews` |
| notification | `/notification` | `/api/communication/mail` `/api/communication/notification` | communication | communication, iam, public | `communication.notification_archive_config`<br>`communication.notification_push_subscriptions` |
| oa | `/oa` | `/api/erp` `/api/mobile` | erp, mobile | crm, erp, finance, hrm, iam, master_data, mobile, public | `crm.audit_logs`<br>`erp.audit_logs`<br>`erp.bank_accounts`<br>`hrm.audit_logs`<br>`mobile.devices`<br>`mobile.shortcuts`<br>`public.approvals`<br>`public.devices`<br>`public.shortcuts`<br>`iam.users` |
| pdm | `/pdm` | `/api/pdm` | pdm | pdm, public | 接口资源 `/bom-compare` `/bom-items` `/bom-versions` `/change-notices` `/configurations` `/documents` 无同名表 |
| plugin | `/plugin` | — | — | — | 接口资源 `/marketplace` `/plugins` 无同名表 |
| pm | `/pm` | `/api/pm` | pm | pm, public, shared | `pm.acceptance_plans`<br>`pm.budgets`<br>`pm.contracts`<br>`pm.documents`<br>`pm.projects`<br>`pm.quality_checks`<br>`pm.risks`<br>`pm.settlements`<br>`public.report_templates`<br>`public.reports` |
| qms | `/qms` | `/api/qms` | qms | public, qms | 接口资源 `/actions` `/alert-messages` `/alert-rules` `/apqp` `/audit-findings` `/audit-plans` 无同名表 |
| rd | `/rd` | `/api/erp` `/api/rd` | erp, rd | crm, erp, finance, hrm, master_data, public, rs | `crm.audit_logs`<br>`erp.audit_logs`<br>`erp.materials`<br>`hrm.audit_logs`<br>`master_data.materials`<br>`rs.audit_logs`<br>`rs.change_requests`<br>`rs.experiments`<br>`rs.formulas`<br>`rs.patents` |
| report | `/report` | `/api/bi` `/api/core/doc` | bi, unified-core | bi, hrm, iam, public | `public.reports`<br>`bi.report_execution_records`<br>`bi.report_schedules`<br>`bi.report_subscriptions`<br>`bi.report_templates`<br>`bi.reports`<br>`iam.ehs_dashboard_snapshots`<br>`iam.lims_dashboard_snapshots`<br>`iam.pdm_dashboard_snapshots`<br>`iam.permission_audit_logs` |
| scm | `/scm` | `/api/scm` | scm | erp, master_data, public, scm, shared, wms | `erp.audit_logs`<br>`erp.purchase_orders`<br>`erp.suppliers`<br>`master_data.schema_registry`<br>`public.schema_registry`<br>`scm.audit_logs`<br>`scm.incoming_inspections`<br>`scm.incoming_notices`<br>`scm.inspection_records`<br>`scm.mrp_plans` |
| srm | `/srm` | `/api/srm` | srm | master_data, public, shared, srm | `master_data.schema_registry`<br>`public.schema_registry`<br>`srm.biddings`<br>`srm.bids`<br>`srm.inquiries`<br>`srm.purchase_orders`<br>`srm.quotations`<br>`srm.scoring_dimensions`<br>`srm.tenders`<br>`master_data.mdm_v60_lineage_edges` |
| ticket | `/ticket` | `/api/ticket` | ticket | public, ticket | `ticket.ticket_attachments`<br>`ticket.ticket_automation_rules`<br>`ticket.ticket_knowledge_articles` |
| tms | `/tms` | `/api/tms` | tms | public, shared, tms | `tms.carriers`<br>`tms.drivers` |
| wms | `/wms` | `/api/scm` `/api/wms` | scm, wms | erp, master_data, public, scm, shared, wms | `erp.audit_logs`<br>`erp.purchase_orders`<br>`erp.suppliers`<br>`master_data.schema_registry`<br>`public.alerts`<br>`public.schema_registry`<br>`scm.audit_logs`<br>`scm.incoming_inspections`<br>`scm.incoming_notices`<br>`scm.inspection_records` |
| workflow | `/workflow` | `/api/core/flow` | unified-core | hrm, public | `public.approvals`<br>`hrm.performance_goals`<br>`hrm.performance_reviews` |

## 2. 服务 → 端口 / 前缀 / schema / 表数

| 服务 | 组 | 端口 | 目录 | API 前缀 | schema（含 search_path/allow） | 表数（迁移声明） |
|---|---|---|---|---|---|---|
| ai | erp | 8013 | ai | `/api/ai` | ai, ai_service, public, shared | 262 |
| bi | analytics | 8060 | analytics | `/api/bi` | bi, public, iam | 297 |
| communication | extension | 8084 | communication | `/api/communication/im` `/api/communication/mail` `/api/communication/notification` | communication, public, iam | 294 |
| crm | collaboration | 8029 | crm | `/api/crm` | crm, public, shared | 274 |
| ehs | quality-rd | 8052 | ehs | `/api/ehs` | public, ehs | 311 |
| erp | erp | 8010 | erp | `/api/erp` | erp, public, crm, finance, hrm, master_data | 548 |
| finance | erp | 8011 | finance | `/api/finance` | finance, public, erp, hrm | 431 |
| gis | infrastructure | 8071 | gis | `/api/gis` | gis, public | 271 |
| hrm | collaboration | 8020 | hrm | `/api/hrm` | hrm, public, shared, mobile, iam | 337 |
| iam | core | 8000 | unified-core | `/api/core/iam` | public, hrm | 278 |
| integration | infrastructure | 8072 | integration | `/api/integration` | integration, public | 264 |
| lims | quality-rd | 8051 | lims | `/api/lims` | lims, public | 297 |
| master-data | master-data | 8090 | master-data | `/api/master-data` | master_data, public, scm, srm | 439 |
| mes | manufacturing | 8030 | mes | `/api/mes` | mes, public, erp | 359 |
| mobile | infrastructure | 8070 | mobile | `/api/mobile` | mobile, public, iam | 309 |
| monitor | infrastructure | 8095 | monitor | `/api/monitor` | public | 251 |
| pdm | manufacturing | 8031 | pdm | `/api/pdm` | pdm, public | 272 |
| plugin-registry | infrastructure | 8096 | plugin-registry | `/api/plugin` | core, public, iam | 292 |
| pm | collaboration | 8023 | pm | `/api/pm` | pm, public, shared | 274 |
| portal | analytics | 8063 | portal | `/api/portal` | portal, public | 365 |
| qms | quality-rd | 8050 | qms | `/api/qms` | qms, public | 285 |
| rd | quality-rd | 8053 | rd | `/api/rd` | rs, public | 271 |
| scm | supply-chain | 8040 | scm | `/api/scm` | scm, public, shared, master_data, wms, erp | 507 |
| search | extension | 8082 | search | `/api/search` | public, iam | 276 |
| server | extension | 8099 | server | — | — | 0 |
| srm | supply-chain | 8042 | srm | `/api/srm` | srm, public, shared, master_data | 368 |
| ticket | extension | 8086 | ticket | `/api/ticket` | ticket, public | 259 |
| tms | logistics | 8073 | tms | `/api/tms` | tms, public, shared | 259 |
| unified-core | core | 8000 | unified-core | `/api/core` | public, hrm | 278 |
| wms | supply-chain | 8041 | wms | `/api/wms` | wms, public, shared | 286 |

## 3. 非 1:1 的地方（这就是"改一处要看三处"的来源）

- **一个模块打多个服务**（16 个）：`admin`(crm/erp/finance/lims/monitor/rd/unified-core)、`ai`(ai/unified-core)、`asset`(erp/hrm)、`bi`(bi/erp/gis)、`crm`(crm/erp/finance)、`erp`(crm/erp/finance/hrm/unified-core)、`finance`(crm/erp/finance/hrm)、`hrm`(hrm/iam/unified-core)、`iam`(hrm/iam/unified-core)、`mes`(mes/unified-core)、`mobile`(communication/mobile/unified-core)、`monitor`(monitor/unified-core)、`oa`(erp/mobile)、`rd`(erp/rd)、`report`(bi/unified-core)、`wms`(scm/wms)。
- **没有 API 引用**（1 个）：`plugin`——纯前端/壳模块，接后端前先确认是否属死代码。
- **服务名 ≠ 目录名 ≠ 前缀**：`analytics`(目录) / `/api/bi`(前缀) / `bi`(客户端) 三名并存；`plugin-registry` 前缀 `/api/plugin`；`master-data` 另有 `master` 别名。
- **合并服务**：`aps` 已并入 `mes`；`report` 前缀并入 `/api/bi`。
- **接口资源在 schema 里找不到同名表**（35/35 个模块，全量清单见 config/module-service-map.yaml 的 unmatched_resources）：例 `admin`(analytes,approval-configs,audit-v52)、`ai`(assistant,chat,code)、`aps`(cost,energy,kanban)、`asset`(master-data,setup,system)、`automation`(designer,rules,runs)、`bi`(annotations,comparison-analysis,data-sources)。改动前先按后端路由确认"资源名 ≠ 表名"还是"该模块走了聚合/跨域查询"，不要按名字猜表。
