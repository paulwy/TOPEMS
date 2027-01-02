-- 菜单权限码收敛到「后端实际门码」（2027-01 第一批）
--
-- 依据：docs/audit/2027-01/menu-permission-convergence.md（口径 R1–R4）
-- 背景：active 菜单 506 条声明了 366 个去重权限码，但后端真正挂门的只有 166 个码；
--       其中 49 个细码后端有 require_permission* 精确门，其余绝大多数只有模块级门
--       （require_module_access / require_module_write），菜单码写成 <module>:<资源>:read
--       时后端从不校验 —— 菜单可见性与接口可达性不同源。
-- 本迁移只做一件事：把「后端只挂模块门」的 319 条菜单权限码收敛为 <module>:read，
--       与读接口口径同源（持 <module>:read 即可见该页，也就能调该模块的读接口）。
-- 不在本迁移内：
--   ① 后端有精确门的 49 条细码（finance 25 条等）——保留不动；
--   ② 自前缀在后端无门的 59 条（admin / aps / asset / automation / oa / tms / bi /
--      plugin-registry）——待逐页确认宿主模块或新增 <m>:read 后另批处理；
--   ③ 前端 module-configs 的 504 个 navItem —— 由同批前端改动同步（本迁移只动 DB）。
-- 幂等：WHERE permissions->>'permission' IS DISTINCT FROM v.target，重复执行影响 0 行。
-- 影响面：只改 core_menus.permissions.permission 与 updated_at，不动 path / status /
--       group_id / 租户归属；菜单缓存按租户 60s TTL 自动过期。

-- destructive-gate: allow
-- destructive-kind: UPDATE
-- destructive-reason: 收敛 319 条菜单的权限码到后端实际门码（读码统一为 <module>:read），只改 core_menus.permissions
-- destructive-owner: topmap163
-- destructive-ticket: MENU-PERM-CONVERGENCE-20270102
-- destructive-expires: 2027-06-01
-- destructive-max-rows: 520
-- destructive-backup: 逐条改前快照见 docs/audit/2027-01/menu-permission-convergence.csv；反向还原见 database/rollback/20270102093450_menu_permission_convergence.rollback.sql
UPDATE public.core_menus AS m
SET permissions = jsonb_set(m.permissions, '{permission}', to_jsonb(v.target), true),
    updated_at = now()
FROM (VALUES
    ('admin-bank-account', 'finance:read'),  -- finance:bank_account:read
    ('ai-chat', 'ai:read'),  -- ai:chat:read
    ('ai-code', 'ai:read'),  -- ai:code:read
    ('ai-dify-chat', 'ai:read'),  -- ai:chat:read
    ('ai-document', 'ai:read'),  -- ai:document:read
    ('ai-dsh-knowledge', 'ai:read'),  -- ai:knowledge:read
    ('ai-dsh-rag', 'ai:read'),  -- ai:knowledge:read
    ('ai-governanceDashboard', 'ai:read'),  -- ai:governance:read
    ('ai-knowledge', 'ai:read'),  -- ai:knowledge:read
    ('ai-prompts', 'ai:read'),  -- ai:prompt:read
    ('crm-billing', 'crm:read'),  -- crm:billing:read
    ('crm-contacts', 'crm:read'),  -- crm:contact:read
    ('crm-customer-scoring', 'crm:read'),  -- crm:customer_scoring:read
    ('crm-customer-segmentation', 'crm:read'),  -- crm:customer_segmentation:read
    ('crm-customers', 'crm:read'),  -- crm:customer:read
    ('crm-interactions', 'crm:read'),  -- crm:interaction:read
    ('crm-opportunities', 'crm:read'),  -- crm:opportunity:read
    ('crm-recommendation', 'crm:read'),  -- crm:recommendation:read
    ('crm-returns', 'crm:read'),  -- crm:return:read
    ('crm-sales-forecast', 'crm:read'),  -- crm:sales_forecast:read
    ('crm-sales-funnel', 'crm:read'),  -- crm:sales_funnel:read
    ('doc-document-center', 'doc:read'),  -- doc:center:read
    ('doc-documents', 'doc:read'),  -- doc:document:read
    ('doc-file-detail', 'doc:read'),  -- doc:document:read
    ('ehs-accident', 'ehs:read'),  -- ehs:accident:read
    ('ehs-check', 'ehs:read'),  -- ehs:check:read
    ('ehs-compliance', 'ehs:read'),  -- ehs:compliance:read
    ('ehs-dashboard', 'ehs:read'),  -- ehs:dashboard:read
    ('ehs-dict', 'ehs:read'),  -- ehs:dashboard:read
    ('ehs-drill', 'ehs:read'),  -- ehs:drill:read
    ('ehs-emergency', 'ehs:read'),  -- ehs:emergency:read
    ('ehs-environment', 'ehs:read'),  -- ehs:environment:read
    ('ehs-hazard', 'ehs:read'),  -- ehs:hazard:read
    ('ehs-hazardous-material', 'ehs:read'),  -- ehs:hazardous_material:read
    ('ehs-health-management', 'ehs:read'),  -- ehs:health:read
    ('ehs-incident-report', 'ehs:read'),  -- ehs:incident:read
    ('ehs-occupational-disease', 'ehs:read'),  -- ehs:occupational_disease:read
    ('ehs-plan', 'ehs:read'),  -- ehs:plan:read
    ('ehs-training', 'ehs:read'),  -- ehs:training:read
    ('erp-accounting-management', 'erp:read'),  -- erp:accounting_subject:read
    ('erp-announcement', 'erp:read'),  -- erp:announcement:read
    ('erp-asset-management', 'erp:read'),  -- erp:asset:read
    ('erp-audit-log', 'erp:read'),  -- erp:audit:read
    ('erp-bank-account', 'erp:read'),  -- erp:bank_account:read
    ('erp-budget-management', 'erp:read'),  -- erp:budget:read
    ('erp-company-settings', 'erp:read'),  -- erp:system_settings:read
    ('erp-customer-management', 'erp:read'),  -- erp:customer:read
    ('erp-dashboard', 'erp:read'),  -- erp:dashboard:read
    ('erp-database-management', 'erp:read'),  -- erp:database:read
    ('erp-dictionaries', 'erp:read'),  -- erp:dictionary:read
    ('erp-general-ledger', 'finance:voucher:read'),  -- 跨域入口：落点 finance 权威页，后端 /finance/vouchers 精确门（enforced）
    ('erp-inventory-management', 'erp:read'),  -- erp:inventory:read
    ('erp-material-management', 'erp:read'),  -- erp:material:read
    ('erp-mdm-gateway', 'erp:read'),  -- erp:master_data:read
    ('erp-meeting-room', 'erp:read'),  -- erp:meeting_room:read
    ('erp-office-supplies', 'erp:read'),  -- erp:office_supply:read
    ('erp-purchase-order', 'erp:read'),  -- erp:purchase_order:read
    ('erp-receivable-payable', 'erp:read'),  -- erp:receivable_payable:read
    ('erp-sales-orders', 'erp:read'),  -- erp:sales_order:read
    ('erp-supplier-management', 'erp:read'),  -- erp:supplier:read
    ('erp-vehicle-management', 'erp:read'),  -- erp:vehicle:read
    ('erp-vehicle-request', 'erp:read'),  -- erp:vehicle_request:read
    ('finance-assets', 'finance:read'),  -- finance:asset:read
    ('finance-consolidation', 'finance:read'),  -- finance:consolidation:read
    ('finance-consolidation-internal-transactions', 'finance:read'),  -- finance:consolidation:read
    ('finance-cost', 'finance:read'),  -- finance:cost:read
    ('finance-decision-v60', 'finance:read'),  -- finance:decision:read
    ('finance-invoices', 'finance:read'),  -- finance:invoice:read
    ('finance-ledger', 'finance:read'),  -- finance:ledger:read
    ('finance-receipts', 'finance:read'),  -- finance:receipt:read
    ('finance-tax', 'finance:read'),  -- finance:tax:read
    ('finance-tax-v56', 'finance:read'),  -- finance:tax:read
    ('gis-base-maps', 'gis:read'),  -- gis:map:read
    ('gis-dashboard', 'gis:read'),  -- gis:dashboard:read
    ('gis-devices', 'gis:read'),  -- gis:dashboard:read
    ('gis-fence', 'gis:read'),  -- gis:fence:read
    ('gis-geodata', 'gis:read'),  -- gis:geodata:read
    ('gis-map', 'gis:read'),  -- gis:map:read
    ('gis-spatial-analysis', 'gis:read'),  -- gis:geodata:read
    ('gis-sync', 'gis:read'),  -- gis:geodata:read
    ('gis-tracking', 'gis:read'),  -- gis:tracking:read
    ('hrm-attendance', 'hrm:read'),  -- hrm:attendance:read
    ('hrm-company', 'hrm:read'),  -- hrm:company:read
    ('hrm-contracts', 'hrm:read'),  -- hrm:contract:read
    ('hrm-departments', 'hrm:read'),  -- hrm:department:read
    ('hrm-employees', 'hrm:read'),  -- hrm:employee:read
    ('hrm-leave', 'hrm:read'),  -- hrm:leave:read
    ('hrm-organization', 'hrm:read'),  -- hrm:organization:read
    ('hrm-payroll', 'hrm:read'),  -- hrm:payroll:read
    ('hrm-payroll-details', 'hrm:read'),  -- hrm:payroll:read
    ('hrm-performance', 'hrm:read'),  -- hrm:performance:read
    ('hrm-positions', 'hrm:read'),  -- hrm:position:read
    ('hrm-recruitment', 'hrm:read'),  -- hrm:recruitment:read
    ('hrm-reports', 'hrm:read'),  -- hrm:report:read
    ('hrm-salary-adjustment', 'hrm:read'),  -- hrm:salary_adjustment:read
    ('hrm-training', 'hrm:read'),  -- hrm:training:read
    ('iam-company-structure', 'iam:read'),  -- iam:structure:read
    ('iam-dashboard', 'iam:read'),  -- iam:dashboard:read
    ('iam-permission', 'iam:read'),  -- iam:permission:read
    ('iam-role', 'iam:read'),  -- iam:role:read
    ('iam-user', 'iam:read'),  -- iam:user:read
    ('im-dashboard', 'im:read'),  -- im:dashboard:read
    ('im-mail', 'im:read'),  -- im:mail:read
    ('integration-connections', 'integration:read'),  -- integration:connection:read
    ('integration-dashboard', 'integration:read'),  -- integration:dashboard:read
    ('integration-erp', 'integration:read'),  -- integration:erp:read
    ('integration-events', 'integration:read'),  -- integration:event:read
    ('integration-lims-qms', 'integration:read'),  -- integration:lims:read
    ('integration-mappings', 'integration:read'),  -- integration:mapping:read
    ('integration-mes-erp', 'integration:read'),  -- integration:mes:read
    ('integration-settings', 'integration:read'),  -- integration:dashboard:admin
    ('integration-wms-scm', 'integration:read'),  -- integration:wms:read
    ('lims-barcode', 'lims:read'),  -- lims:barcode:read
    ('lims-dashboard', 'lims:read'),  -- lims:dashboard:read
    ('lims-inspection-result', 'lims:read'),  -- lims:result:read
    ('lims-inspection-task', 'lims:read'),  -- lims:task:read
    ('lims-instrument', 'lims:read'),  -- lims:instrument:read
    ('lims-instrument-maintenance', 'lims:read'),  -- lims:instrument:write
    ('lims-process', 'lims:read'),  -- lims:process:read
    ('lims-proficiency-testing', 'lims:read'),  -- lims:proficiency:read
    ('lims-reagent', 'lims:read'),  -- lims:reagent:read
    ('lims-sample', 'lims:read'),  -- lims:sample:read
    ('lims-sample-receive', 'lims:read'),  -- lims:sample:write
    ('lims-task', 'lims:read'),  -- lims:task:read
    ('lims-test-method', 'lims:read'),  -- lims:test_method:read
    ('lims-uncertainty', 'lims:read'),  -- lims:uncertainty:read
    ('master-data-ai-governance', 'master-data:read'),  -- master-data:ai_governance:read
    ('master-data-asset-catalog', 'master-data:read'),  -- master-data:data-asset:read
    ('master-data-commercial', 'master-data:read'),  -- master-data:commercial:read
    ('master-data-disaster-recovery', 'master-data:read'),  -- master-data:disaster:read
    ('master-data-governance', 'master-data:read'),  -- master-data:governance:read
    ('master-data-knowledge-graph', 'master-data:read'),  -- master-data:knowledge:read
    ('master-data-lineage-analytics', 'master-data:read'),  -- master-data:lineage:read
    ('master-data-public', 'master-data:read'),  -- master-data:data-asset:read
    ('master-data-quality', 'master-data:read'),  -- master-data:quality:read
    ('master-data-schema-registry', 'master-data:read'),  -- master-data:schema:read
    ('master-data-semantic-search', 'master-data:read'),  -- master-data:semantic:read
    ('master-data-versioning', 'master-data:read'),  -- master-data:versioning:read
    ('mes-anomaly-detection', 'mes:read'),  -- mes:anomaly_detection:read
    ('mes-aps-scheduling', 'mes:read'),  -- mes:production_schedule:read
    ('mes-dashboard', 'mes:read'),  -- mes:dashboard:read
    ('mes-energy-management', 'mes:read'),  -- mes:energy_management:read
    ('mes-equipment', 'mes:read'),  -- mes:equipment:read
    ('mes-equipment-oee', 'mes:read'),  -- mes:oee:read
    ('mes-material-requirement', 'mes:read'),  -- mes:material:read
    ('mes-process-flow', 'mes:read'),  -- mes:process_flow:read
    ('mes-process-routes', 'mes:read'),  -- mes:process_route:read
    ('mes-production-cost', 'mes:read'),  -- mes:production_cost:read
    ('mes-production-dashboard', 'mes:read'),  -- mes:production_dashboard:read
    ('mes-production-kanban', 'mes:read'),  -- mes:kanban:read
    ('mes-production-orders', 'mes:read'),  -- mes:production_order:read
    ('mes-production-process', 'mes:read'),  -- mes:production_process:read
    ('mes-production-record', 'mes:read'),  -- mes:production_record:read
    ('mes-production-schedule', 'mes:read'),  -- mes:production_schedule:read
    ('mes-quality', 'mes:read'),  -- mes:quality:read
    ('mes-quality-inspection', 'mes:read'),  -- mes:quality:read
    ('mes-teams', 'mes:read'),  -- mes:team:read
    ('mes-traceability', 'mes:read'),  -- mes:traceability:read
    ('mes-wip', 'mes:read'),  -- mes:wip:read
    ('mes-work-order', 'mes:read'),  -- mes:work_order:read
    ('mes-work-report', 'mes:read'),  -- mes:work_report:read
    ('mes-work-stations', 'mes:read'),  -- mes:work_station:read
    ('mobile-approvals', 'mobile:read'),  -- mobile:approval:read
    ('mobile-attendance', 'mobile:read'),  -- mobile:attendance:read
    ('mobile-delegations', 'mobile:read'),  -- mobile:approval:read
    ('mobile-home', 'mobile:read'),  -- mobile:home:read
    ('mobile-inventory', 'mobile:read'),  -- mobile:inventory:read
    ('mobile-notifications', 'mobile:read'),  -- mobile:notification:read
    ('mobile-production', 'mobile:read'),  -- mobile:production:read
    ('mobile-profile', 'mobile:read'),  -- mobile:home:read
    ('mobile-quality', 'mobile:read'),  -- mobile:quality:read
    ('mobile-scan', 'mobile:read'),  -- mobile:scan:read
    ('mobile-settings', 'mobile:read'),  -- mobile:home:admin
    ('mobile-tasks', 'mobile:read'),  -- mobile:task:read
    ('mobile-workbench', 'mobile:read'),  -- mobile:home:read
    ('monitor-alert-history', 'monitor:read'),  -- monitor:alert:read
    ('monitor-alerts', 'monitor:read'),  -- monitor:alert:read
    ('monitor-dashboard', 'monitor:read'),  -- monitor:dashboard:read
    ('monitor-logs', 'monitor:read'),  -- monitor:log:read
    ('monitor-metrics', 'monitor:read'),  -- monitor:metric:read
    ('monitor-rules', 'monitor:read'),  -- monitor:rule:read
    ('monitor-settings', 'monitor:read'),  -- monitor:dashboard:admin
    ('monitor-suppression', 'monitor:read'),  -- monitor:alert:read
    ('monitor-thresholds', 'monitor:read'),  -- monitor:threshold:read
    ('notification-archive', 'notification:read'),  -- notification:dashboard:read
    ('notification-center', 'notification:read'),  -- notification:dashboard:read
    ('notification-dashboard', 'notification:read'),  -- notification:dashboard:read
    ('notification-list', 'notification:read'),  -- notification:dashboard:read
    ('notification-settings', 'notification:read'),  -- notification:dashboard:read
    ('notification-statistics', 'notification:read'),  -- notification:dashboard:read
    ('notification-templates', 'notification:read'),  -- notification:dashboard:read
    ('pdm-batch', 'pdm:read'),  -- pdm:batch:read
    ('pdm-bom', 'pdm:read'),  -- pdm:bom:read
    ('pdm-change', 'pdm:read'),  -- pdm:change:read
    ('pdm-dashboard', 'pdm:read'),  -- pdm:dashboard:read
    ('pdm-document', 'pdm:read'),  -- pdm:document:read
    ('pdm-formula', 'pdm:read'),  -- pdm:formula:read
    ('pdm-material', 'pdm:read'),  -- pdm:material:read
    ('pdm-pdm-bom', 'pdm:read'),  -- pdm:bom:read
    ('pdm-process', 'pdm:read'),  -- pdm:process:read
    ('pdm-product', 'pdm:read'),  -- pdm:product:read
    ('pdm-product-category', 'pdm:read'),  -- pdm:product_category:read
    ('pdm-product-config', 'pdm:read'),  -- pdm:product:read
    ('pdm-project', 'pdm:read'),  -- pdm:project:read
    ('pdm-stats', 'pdm:read'),  -- pdm:stats:read
    ('pdm-step', 'pdm:read'),  -- pdm:step:read
    ('pdm-version', 'pdm:read'),  -- pdm:version:read
    ('pm-contracts', 'pm:read'),  -- pm:contract:read
    ('pm-projects', 'pm:read'),  -- pm:project:read
    ('pm-report-templates', 'pm:read'),  -- pm:dashboard:read
    ('pm-reports', 'pm:read'),  -- pm:report:read
    ('pm-resources', 'pm:read'),  -- pm:resource:read
    ('pm-templates', 'pm:read'),  -- pm:template:read
    ('qms-alerts', 'qms:read'),  -- qms:dashboard:read
    ('qms-apqp', 'qms:read'),  -- qms:apqp:read
    ('qms-audit-management', 'qms:read'),  -- qms:audit:read
    ('qms-dashboard', 'qms:read'),  -- qms:dashboard:read
    ('qms-eightd', 'qms:read'),  -- qms:eightd:read
    ('qms-fmea', 'qms:read'),  -- qms:fmea:read
    ('qms-inspection', 'qms:read'),  -- qms:inspection:read
    ('qms-nonconformance', 'qms:read'),  -- qms:nonconformance:read
    ('qms-quality-control', 'qms:read'),  -- qms:quality_control:read
    ('qms-quality-cost', 'qms:read'),  -- qms:quality_cost:read
    ('qms-quality-tasks', 'qms:read'),  -- qms:quality_task:read
    ('qms-spc', 'qms:read'),  -- qms:spc:read
    ('qms-standards', 'qms:read'),  -- qms:standard:read
    ('rd-ai-analysis', 'rd:read'),  -- rd:write
    ('rd-bug', 'rd:read'),  -- rd:bug:read
    ('rd-build', 'rd:read'),  -- rd:build:read
    ('rd-change-request', 'rd:read'),  -- rd:change:read
    ('rd-code', 'rd:read'),  -- rd:code:read
    ('rd-dashboard', 'rd:read'),  -- rd:dashboard:read
    ('rd-deploy', 'rd:read'),  -- rd:deploy:read
    ('rd-doc', 'rd:read'),  -- rd:doc:read
    ('rd-experiment', 'rd:read'),  -- rd:experiment:read
    ('rd-formula', 'rd:read'),  -- rd:formula:read
    ('rd-material', 'rd:read'),  -- rd:material:read
    ('rd-material-test', 'rd:read'),  -- rd:material:read
    ('rd-milestone', 'rd:read'),  -- rd:milestone:read
    ('rd-overview', 'rd:read'),  -- rd:overview:read
    ('rd-patent', 'rd:read'),  -- rd:patent:read
    ('rd-project', 'rd:read'),  -- rd:project:read
    ('rd-release', 'rd:read'),  -- rd:release:read
    ('rd-report', 'rd:read'),  -- rd:report:read
    ('rd-research-cost', 'rd:read'),  -- rd:research_cost:read
    ('rd-review', 'rd:read'),  -- rd:review:read
    ('rd-settings', 'rd:read'),  -- rd:settings:read
    ('rd-test', 'rd:read'),  -- rd:test:read
    ('report-builder', 'report:read'),  -- report:builder:write
    ('report-dashboard', 'report:read'),  -- report:dashboard:read
    ('report-design', 'report:read'),  -- report:design:write
    ('report-list', 'report:read'),  -- report:dashboard:read
    ('report-report', 'report:read'),  -- report:dashboard:read
    ('report-schedule', 'report:read'),  -- report:schedule:read
    ('report-subscription', 'report:read'),  -- report:subscription:read
    ('report-template', 'report:read'),  -- report:template:read
    ('scm-delivery-appointment', 'scm:read'),  -- scm:delivery_appointment:read
    ('scm-incoming-returns', 'scm:read'),  -- scm:purchase_order:read
    ('scm-inventory-turnover', 'scm:read'),  -- scm:inventory_turnover:read
    ('scm-mrp-plan', 'scm:read'),  -- scm:mrp_plan:read
    ('scm-mrp-suggestion', 'scm:read'),  -- scm:mrp_suggestion:read
    ('scm-price-comparison', 'scm:read'),  -- scm:price_comparison:read
    ('scm-purchase-anomalies', 'scm:read'),  -- scm:purchase_order:read
    ('scm-purchase-contract', 'scm:read'),  -- scm:contract:read
    ('scm-purchase-inquiry', 'scm:read'),  -- scm:purchase_order:read
    ('scm-purchase-items', 'scm:read'),  -- scm:purchase_item:read
    ('scm-purchase-orders', 'scm:read'),  -- scm:purchase_order:read
    ('scm-purchase-requisition', 'scm:read'),  -- scm:purchase_requisition:read
    ('scm-quality-loss', 'scm:read'),  -- scm:purchase_order:read
    ('scm-supplier-admission', 'scm:read'),  -- scm:supplier_admission:read
    ('scm-supplier-evaluation', 'scm:read'),  -- scm:supplier_evaluation:read
    ('scm-supplier-products', 'scm:read'),  -- scm:supplier:read
    ('scm-supplier-quality-alerts', 'scm:read'),  -- scm:purchase_order:read
    ('scm-supplier-quote', 'scm:read'),  -- scm:price_comparison:read
    ('scm-suppliers', 'scm:read'),  -- scm:supplier:read
    ('srm-bidding', 'srm:read'),  -- srm:bidding:read
    ('srm-category', 'srm:read'),  -- srm:category:read
    ('srm-contract', 'srm:read'),  -- srm:contract:read
    ('srm-evaluation', 'srm:read'),  -- srm:evaluation:read
    ('srm-finance', 'srm:read'),  -- srm:finance:read
    ('srm-inquiry', 'srm:read'),  -- srm:inquiry:read
    ('srm-order', 'srm:read'),  -- srm:order:read
    ('srm-performance', 'srm:read'),  -- srm:performance:read
    ('srm-portal', 'srm:read'),  -- srm:portal:read
    ('srm-product', 'srm:read'),  -- srm:product:read
    ('srm-quotation', 'srm:read'),  -- srm:quotation:read
    ('srm-scoring-dimension', 'srm:read'),  -- srm:evaluation:read
    ('srm-supplier', 'srm:read'),  -- srm:supplier:read
    ('ticket-automation-rules', 'ticket:read'),  -- ticket:automation:read
    ('ticket-center', 'ticket:read'),  -- ticket:dashboard:read
    ('ticket-dashboard', 'ticket:read'),  -- ticket:dashboard:read
    ('ticket-feedbacks', 'ticket:read'),  -- ticket:feedback:read
    ('ticket-knowledge-articles', 'ticket:read'),  -- ticket:knowledge:read
    ('wms-area', 'wms:read'),  -- wms:area:read
    ('wms-batches', 'wms:read'),  -- wms:batch:read
    ('wms-inbound', 'wms:read'),  -- wms:inbound:read
    ('wms-inbound-order', 'wms:read'),  -- wms:inbound:read
    ('wms-inventory-check', 'wms:read'),  -- wms:inventory_check:read
    ('wms-inventory-report', 'wms:read'),  -- wms:report:read
    ('wms-items', 'wms:read'),  -- wms:inventory:read
    ('wms-locations', 'wms:read'),  -- wms:location:read
    ('wms-outbound', 'wms:read'),  -- wms:outbound:read
    ('wms-outbound-order', 'wms:read'),  -- wms:outbound:read
    ('wms-replenishment', 'wms:read'),  -- wms:replenishment:read
    ('wms-serial-number', 'wms:read'),  -- wms:serial_number:read
    ('wms-supplier-management', 'wms:read'),  -- wms:supplier:read
    ('wms-transfer', 'wms:read'),  -- wms:transfer:read
    ('wms-warehouses', 'wms:read'),  -- wms:warehouse:read
    ('workflow-approvals', 'workflow:read'),  -- workflow:approval:read
    ('workflow-dashboard', 'workflow:read'),  -- workflow:dashboard:read
    ('workflow-definitions', 'workflow:read'),  -- workflow:definition:read
    ('workflow-designer', 'workflow:read'),  -- workflow:definition:write
    ('workflow-instances', 'workflow:read'),  -- workflow:instance:read
    ('workflow-monitor', 'workflow:read'),  -- workflow:monitor:read
    ('workflow-notification-center', 'workflow:read'),  -- workflow:notification:read
    ('workflow-settings', 'workflow:read'),  -- workflow:dashboard:admin
    ('workflow-statistics', 'workflow:read'),  -- workflow:statistics:read
    ('workflow-templates', 'workflow:read'),  -- workflow:template:read
    ('workflow-version-history', 'workflow:read')  -- workflow:definition:read
) AS v(code, target)
WHERE m.code = v.code
  AND m.deleted_at IS NULL
  AND m.permissions->>'permission' IS DISTINCT FROM v.target;

-- 收尾自检：收敛后不得再出现「菜单引用了 core_permissions 里不存在的码」。
DO $$
DECLARE bad text;
BEGIN
    SELECT string_agg(DISTINCT m.permissions->>'permission', ', ')
      INTO bad
      FROM public.core_menus m
     WHERE m.deleted_at IS NULL
       AND jsonb_typeof(m.permissions) = 'object'
       AND nullif(m.permissions->>'permission', '') IS NOT NULL
       AND NOT EXISTS (
             SELECT 1 FROM public.core_permissions p
              WHERE p.code = m.permissions->>'permission');
    IF bad IS NOT NULL THEN
        RAISE EXCEPTION '菜单仍引用不存在的权限码: %', bad;
    END IF;
END $$;

-- 收敛效果自检（关键）：执行角色若被 RLS / 权限挡住，UPDATE 会**静默命中 0 行**
-- （2027-01-02 本机用 topems_app 实测：无报错、影响 0 行，菜单仍是细码）。
-- 只判「码都存在于 core_permissions」发现不了这种情况，所以这里断言残量：
-- 收敛后仍使用「未挂门的 3 段细码」的菜单必须恰好是 59 条过渡登记。
DO $$
DECLARE residual int;
BEGIN
    SELECT count(*) INTO residual
      FROM public.core_menus m
     WHERE m.status = 'active'
       AND m.deleted_at IS NULL
       AND jsonb_typeof(m.permissions) = 'object'
       AND nullif(m.permissions->>'permission', '') IS NOT NULL
       AND array_length(string_to_array(m.permissions->>'permission', ':'), 1) > 2
       AND m.permissions->>'permission' <> ALL (ARRAY[
           'admin:plugin:read',
           'admin:plugin:write',
           'ai:admin',
           'ai:dashboard:admin',
           'ai:dashboard:read',
           'bi:analytics:read',
           'bi:comparison:read',
           'bi:dashboard:read',
           'bi:data_source:read',
           'bi:dataset:read',
           'bi:drilldown:read',
           'bi:report:read',
           'bi:report:write',
           'bi:visualization:read',
           'doc:dashboard:read',
           'finance:approval_config:read',
           'finance:audit:read',
           'finance:budget:read',
           'finance:expense:read',
           'finance:expense_approval:read',
           'finance:loan:read',
           'finance:opening_balance:read',
           'finance:payment:read',
           'finance:receivable:read',
           'finance:report:read',
           'finance:risk:read',
           'finance:settlement:read',
           'finance:treasury:read',
           'finance:voucher:read',
           'iam:resource_acl:read',
           'plugin-registry:dashboard:read',
           'system:audit',
           'system:permission:read'
       ]::text[]);
    IF residual <> 59 THEN
        RAISE EXCEPTION '菜单权限码收敛未生效：仍有 % 条使用未挂门细码（期望 59 条过渡登记）——先确认执行角色不被 RLS/权限过滤', residual;
    END IF;
END $$;
