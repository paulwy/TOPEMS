# 模块 ↔ 服务 ↔ API 前缀 ↔ 主表

> 自动生成：`node scripts/generate-module-service-map.mjs --write`（2026-11-30）。
> 校验：`node scripts/generate-module-service-map.mjs --check`（模块/服务/前缀/schema 任一新增未登记即失败）。

## 1. 模块 → 服务 → schema

| 模块 | 路由前缀 | API 前缀 | 服务 | schema | 主表（接口资源命中） |
|---|---|---|---|---|---|
| admin | `/admin` | `/api/core` `/api/core/api` `/api/erp` `/api/finance` `/api/lims` `/api/master-data` `/api/monitor` `/api/rd` | erp, finance, lims, master-data, monitor, rd, unified-core | crm, erp, finance, hrm, lims, master_data, public, rs, scm, srm | `crm.audit_logs`<br>`crm.customers`<br>`erp.audit_logs`<br>`erp.bank_accounts`<br>`erp.customers`<br>`erp.materials`<br>`erp.vouchers`<br>`finance.accounting_subjects`<br>`finance.expenses`<br>`finance.payables` |
| ai | `/ai` | `/api/ai` `/api/core` | ai, unified-core | ai, ai_service, hrm, public, shared | `ai.documents`<br>`ai.vectors`<br>`hrm.vectors`<br>`ai.analysis_results`<br>`ai.document_chunks`<br>`ai.qa_history` |
| aps | `/aps` | `/api/mes` | mes | erp, mes, public | `mes.capacities`<br>`mes.demand_forecasts`<br>`mes.equipment_oee`<br>`mes.material_issues`<br>`mes.material_plans`<br>`mes.material_requirements`<br>`mes.material_returns`<br>`mes.process_flows`<br>`mes.process_routes`<br>`mes.production_lines` |
| asset | `/asset` | `/api/erp` | erp | crm, erp, finance, hrm, master_data, public | `crm.audit_logs`<br>`crm.customers`<br>`erp.assets`<br>`erp.audit_logs`<br>`erp.bank_accounts`<br>`erp.customers`<br>`erp.fixed_assets`<br>`hrm.audit_logs`<br>`crm.customer_finance`<br>`crm.customer_orders` |
| automation | `/automation` | `/api/core/automation` | unified-core | hrm, public | 接口资源 `/designer` `/rules` `/runs` `/variables` 无同名表 |
| bi | `/bi` | `/api/bi` `/api/erp` `/api/gis` | bi, erp, gis | bi, crm, erp, finance, gis, hrm, iam, master_data, public | `bi.audit_logs`<br>`crm.audit_logs`<br>`crm.customers`<br>`erp.audit_logs`<br>`erp.bank_accounts`<br>`erp.customers`<br>`gis.business_locations`<br>`gis.devices`<br>`gis.factory_maps`<br>`gis.location_photos` |
| crm | `/crm` | `/api/crm` `/api/finance` | crm, finance | crm, erp, finance, hrm, public, shared | `crm.audit_logs`<br>`crm.contacts`<br>`crm.customers`<br>`crm.interactions`<br>`crm.opportunities`<br>`crm.returns`<br>`crm.tags`<br>`erp.audit_logs`<br>`erp.customers`<br>`finance.sales_invoices` |
| doc | `/doc` | `/api/core/doc` `/api/core/file` | unified-core | hrm, public | 接口资源 `/documents` `/folders` `/workspaces` 无同名表 |
| ehs | `/ehs` | `/api/ehs` | ehs | ehs, public | `ehs.hazard_control_measures`<br>`ehs.hazard_risk_assessments` |
| erp | `/erp` | `/api/core` `/api/erp` `/api/finance` `/api/hrm` `/api/master-data` | erp, finance, hrm, master-data, unified-core | crm, erp, finance, hrm, iam, master_data, mobile, public, scm, shared, srm | `crm.audit_logs`<br>`crm.contracts`<br>`crm.customers`<br>`erp.audit_logs`<br>`erp.bank_accounts`<br>`erp.customers`<br>`erp.suppliers`<br>`erp.vouchers`<br>`finance.accounting_subjects`<br>`finance.expenses` |
| finance | `/finance` | `/api/finance` `/api/hrm` | finance, hrm | erp, finance, hrm, iam, mobile, public, shared | `erp.audit_logs`<br>`erp.vouchers`<br>`finance.accounting_subjects`<br>`finance.expenses`<br>`finance.payables`<br>`finance.vouchers`<br>`hrm.audit_logs`<br>`hrm.candidates`<br>`hrm.companies`<br>`hrm.contracts` |
| gis | `/gis` | `/api/gis` | gis | gis, public | `gis.business_locations`<br>`gis.devices`<br>`gis.factory_maps`<br>`gis.location_photos`<br>`gis.map_markers`<br>`gis.pipelines`<br>`gis.warehouse_locations`<br>`public.devices`<br>`gis.device_location_records`<br>`gis.device_locations` |
| hrm | `/hrm` | `/api/core/iam` `/api/hrm` | hrm, iam | hrm, iam, mobile, public, shared | `hrm.audit_logs`<br>`hrm.candidates`<br>`hrm.companies`<br>`hrm.contracts`<br>`hrm.departments`<br>`hrm.employees`<br>`hrm.interviews`<br>`hrm.job_openings`<br>`hrm.payroll_items`<br>`hrm.payroll_runs` |
| iam | `/iam` | `/api/core/iam` `/api/hrm` | hrm, iam | hrm, iam, mobile, public, shared | `hrm.audit_logs`<br>`hrm.candidates`<br>`hrm.companies`<br>`hrm.contracts`<br>`hrm.departments`<br>`hrm.employees`<br>`hrm.interviews`<br>`hrm.job_openings`<br>`hrm.payroll_items`<br>`hrm.payroll_runs` |
| im | `/im` | `/api/communication/im` `/api/communication/mail` | communication | communication, iam, public | 接口资源 `/emails` `/messages` `/notifications` `/online-status` `/project-groups` `/rooms` 无同名表 |
| integration | `/integration` | `/api/integration` | integration | integration, public | `integration.conversion_rules`<br>`public.conversion_rules`<br>`integration.erp_connections`<br>`integration.erp_mappings`<br>`integration.lims_qms_sync`<br>`integration.mes_erp_sync`<br>`integration.mes_erp_sync_logs`<br>`integration.mes_qms_sync`<br>`integration.wms_scm_sync` |
| lims | `/lims` | `/api/lims` | lims | lims, public | `lims.audit_logs`<br>`lims.instruments`<br>`lims.reagents`<br>`lims.samples`<br>`lims.instrument_calibrations`<br>`lims.maintenance_records`<br>`lims.reagent_usages` |
| master | `/master` | `/api/core` `/api/master-data` | master-data, unified-core | hrm, master_data, public, scm, srm | `master_data.schema_registry`<br>`public.schema_registry`<br>`public.tenants`<br>`master_data.mdm_ai_models`<br>`master_data.mdm_ai_suggestions`<br>`master_data.mdm_api_exposures`<br>`master_data.mdm_api_products`<br>`master_data.mdm_asset_categories`<br>`master_data.mdm_assets`<br>`master_data.mdm_audit_events` |
| mes | `/mes` | `/api/mes` | mes | erp, mes, public | `mes.capacities`<br>`mes.demand_forecasts`<br>`mes.equipment_oee`<br>`mes.material_issues`<br>`mes.material_requirements`<br>`mes.material_returns`<br>`mes.process_flows`<br>`mes.process_routes`<br>`mes.production_lines`<br>`mes.shifts` |
| mobile | `/mobile` | `/api/communication/mail` `/api/communication/notification` `/api/core/flow` `/api/mobile` | communication, mobile, unified-core | communication, hrm, iam, mobile, public | `mobile.devices`<br>`mobile.push_config`<br>`mobile.shortcuts`<br>`public.approvals`<br>`public.devices`<br>`public.shortcuts`<br>`iam.users`<br>`hrm.attendance_records`<br>`hrm.performance_goals`<br>`hrm.performance_reviews` |
| monitor | `/monitor` | `/api/monitor` | monitor | public | `public.reports` |
| notification | `/notification` | `/api/communication/mail` `/api/communication/notification` | communication | communication, iam, public | 接口资源 `/notification` `/notification-templates` `/notifications` `/push-config` 无同名表 |
| oa | `/oa` | `/api/erp` `/api/mobile` | erp, mobile | crm, erp, finance, hrm, iam, master_data, mobile, public | `crm.audit_logs`<br>`crm.customers`<br>`erp.audit_logs`<br>`erp.bank_accounts`<br>`erp.customers`<br>`hrm.audit_logs`<br>`mobile.devices`<br>`mobile.shortcuts`<br>`public.approvals`<br>`public.devices` |
| pdm | `/pdm` | `/api/pdm` | pdm | pdm, public | 接口资源 `/bom-compare` `/bom-items` `/bom-versions` `/change-notices` `/configurations` `/documents` 无同名表 |
| plugin | `/plugin` | — | — | — | — |
| pm | `/pm` | `/api/pm` | pm | pm, public, shared | `pm.acceptance_plans`<br>`pm.budgets`<br>`pm.contracts`<br>`pm.documents`<br>`pm.projects`<br>`pm.quality_checks`<br>`pm.risks`<br>`pm.settlements`<br>`public.report_templates`<br>`public.reports` |
| qms | `/qms` | `/api/qms` | qms | public, qms | 接口资源 `/actions` `/alert-messages` `/alert-rules` `/apqp` `/audit-findings` `/audit-plans` 无同名表 |
| rd | `/rd` | `/api/erp` `/api/rd` | erp, rd | crm, erp, finance, hrm, master_data, public, rs | `crm.audit_logs`<br>`erp.audit_logs`<br>`erp.materials`<br>`hrm.audit_logs`<br>`master_data.materials`<br>`rs.audit_logs`<br>`rs.change_orders`<br>`rs.change_requests`<br>`rs.experiments`<br>`rs.formulas` |
| report | `/report` | `/api/bi` `/api/core/doc` | bi, unified-core | bi, hrm, iam, public | `public.reports`<br>`bi.report_execution_records`<br>`bi.report_schedules`<br>`bi.report_subscriptions`<br>`bi.report_templates`<br>`bi.reports` |
| scm | `/scm` | `/api/master-data` `/api/scm` | master-data, scm | erp, master_data, public, scm, shared, srm, wms | `erp.audit_logs`<br>`erp.purchase_orders`<br>`erp.suppliers`<br>`scm.audit_logs`<br>`scm.incoming_inspections`<br>`scm.incoming_notices`<br>`scm.inspection_records`<br>`scm.mrp_plans`<br>`scm.mrp_suggestions`<br>`scm.purchase_contracts` |
| srm | `/srm` | `/api/master-data` `/api/srm` | master-data, srm | master_data, public, scm, shared, srm | `scm.purchase_orders`<br>`srm.biddings`<br>`srm.bids`<br>`srm.inquiries`<br>`srm.purchase_orders`<br>`srm.quotations`<br>`srm.scoring_dimensions`<br>`srm.tenders`<br>`scm.purchase_order_items`<br>`scm.supplier_admission_audit_items` |
| ticket | `/ticket` | `/api/ticket` | ticket | public, ticket | `ticket.ticket_attachments`<br>`ticket.ticket_automation_rules`<br>`ticket.ticket_knowledge_articles` |
| tms | `/tms` | `/api/tms` | tms | public, shared, tms | `tms.carriers`<br>`tms.drivers` |
| wms | `/wms` | `/api/master-data` `/api/scm` `/api/wms` | master-data, scm, wms | erp, master_data, public, scm, shared, srm, wms | `erp.audit_logs`<br>`erp.purchase_orders`<br>`erp.suppliers`<br>`scm.audit_logs`<br>`scm.incoming_inspections`<br>`scm.incoming_notices`<br>`scm.inspection_records`<br>`scm.mrp_plans`<br>`scm.mrp_suggestions`<br>`scm.purchase_contracts` |
| workflow | `/workflow` | `/api/core/flow` | unified-core | hrm, public | `public.approvals`<br>`hrm.performance_goals`<br>`hrm.performance_reviews` |

## 2. 服务 → 端口 / 前缀 / schema / 表数

| 服务 | 组 | 端口 | 目录 | API 前缀 | schema（含 search_path/allow） | 表数（迁移声明） |
|---|---|---|---|---|---|---|
| ai | erp | 8013 | ai | `/api/ai` | ai, ai_service, public, shared | 236 |
| bi | analytics | 8060 | analytics | `/api/bi` | bi, public, iam | 270 |
| communication | extension | 8084 | communication | `/api/communication/im` `/api/communication/mail` `/api/communication/notification` | communication, public, iam | 258 |
| crm | collaboration | 8029 | crm | `/api/crm` | crm, public, shared | 248 |
| ehs | quality-rd | 8052 | ehs | `/api/ehs` | public, ehs | 285 |
| erp | erp | 8010 | erp | `/api/erp` | erp, public, crm, finance, hrm, master_data | 505 |
| finance | erp | 8011 | finance | `/api/finance` | finance, public, erp, hrm | 389 |
| gis | infrastructure | 8071 | gis | `/api/gis` | gis, public | 245 |
| hrm | collaboration | 8020 | hrm | `/api/hrm` | hrm, public, shared, mobile, iam | 311 |
| iam | core | 8000 | unified-core | `/api/core/iam` | public, hrm | 252 |
| integration | infrastructure | 8072 | integration | `/api/integration` | integration, public | 238 |
| lims | quality-rd | 8051 | lims | `/api/lims` | lims, public | 272 |
| master-data | master-data | 8090 | master-data | `/api/master-data` | master_data, public, scm, srm | 380 |
| mes | manufacturing | 8030 | mes | `/api/mes` | mes, public, erp | 325 |
| mobile | infrastructure | 8070 | mobile | `/api/mobile` | mobile, public, iam | 283 |
| monitor | infrastructure | 8095 | monitor | `/api/monitor` | public | 225 |
| pdm | manufacturing | 8031 | pdm | `/api/pdm` | pdm, public | 246 |
| plugin-registry | infrastructure | 8096 | plugin-registry | `/api/plugin` | core, public, iam | 266 |
| pm | collaboration | 8023 | pm | `/api/pm` | pm, public, shared | 248 |
| portal | analytics | 8063 | portal | `/api/portal` | portal, public | 339 |
| qms | quality-rd | 8050 | qms | `/api/qms` | qms, public | 259 |
| rd | quality-rd | 8053 | rd | `/api/rd` | rs, public | 245 |
| scm | supply-chain | 8040 | scm | `/api/scm` | scm, public, shared, master_data, wms, erp | 440 |
| search | extension | 8082 | search | `/api/search` | public, iam | 250 |
| server | extension | 8099 | server | — | — | 0 |
| srm | supply-chain | 8042 | srm | `/api/srm` | srm, public, shared, master_data | 341 |
| ticket | extension | 8086 | ticket | `/api/ticket` | ticket, public | 233 |
| tms | logistics | 8073 | tms | `/api/tms` | tms, public, shared | 233 |
| unified-core | core | 8000 | unified-core | `/api/core` | public, hrm | 252 |
| wms | supply-chain | 8041 | wms | `/api/wms` | wms, public, shared | 260 |

## 3. 非 1:1 的地方（这就是"改一处要看三处"的来源）

- **一个模块打多个服务**（16 个）：`admin`(erp/finance/lims/master-data/monitor/rd/unified-core)、`ai`(ai/unified-core)、`bi`(bi/erp/gis)、`crm`(crm/finance)、`erp`(erp/finance/hrm/master-data/unified-core)、`finance`(finance/hrm)、`hrm`(hrm/iam)、`iam`(hrm/iam)、`master`(master-data/unified-core)、`mobile`(communication/mobile/unified-core)、`oa`(erp/mobile)、`rd`(erp/rd)、`report`(bi/unified-core)、`scm`(master-data/scm)、`srm`(master-data/srm)、`wms`(master-data/scm/wms)。
- **没有 API 引用**（1 个）：`plugin`——纯前端/壳模块，接后端前先确认是否属死代码。
- **服务名 ≠ 目录名 ≠ 前缀**：`analytics`(目录) / `/api/bi`(前缀) / `bi`(客户端) 三名并存；`plugin-registry` 前缀 `/api/plugin`；`master-data` 另有 `master` 别名。
- **合并服务**：`aps` 已并入 `mes`；`report` 前缀并入 `/api/bi`。
- **接口资源在 schema 里找不到同名表**（34/35 个模块，全量清单见 config/module-service-map.yaml 的 unmatched_resources）：例 `admin`(alerts,analytes,approval-configs)、`ai`(agent,assistant,chat)、`aps`(aps,cost,energy)、`asset`(erp-plugin,hr,master-data)、`automation`(designer,rules,runs)、`bi`(annotations,comparison-analysis,data-sources)。改动前先按后端路由确认"资源名 ≠ 表名"还是"该模块走了聚合/跨域查询"，不要按名字猜表。
