-- B1 回退（2026-11-30）：撤回 330 个 borrowed status 约束

--

-- 起因：批次1 的 borrowed 策略是「空表借同域同列名的既有词表」。实测已经有反例——

-- wms.inbound_orders.status 被借成 ['active','approved','archived','inactive','pending']，

-- 而前端 InboundPage 实际比较 pending/receiving/quality_check/completed：

-- 空表时约束看不出问题（VALIDATE 必过），第一次真实入库写 'receiving' 就会被拒 → 功能挂。

--

-- 借来的词表没有本表业务依据，等于把 A 表的词套到 B 表。撤回是纠错，不是退步：

-- ready 的 31 列（有数据且实测 distinct ⊆ 同表既有约束）保留，那是有证据的。

-- 业务确认各域真实词表后，可用 gen-status-check-constraints.py 重新生成（届时不再有 borrowed 档）。

--

-- 安全阀：每张表先断言 0 行，非 0 行直接 RAISE EXCEPTION，防止误撤有数据的约束。



DO $$
BEGIN
  IF to_regclass('_archive_core_workflow_instances') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM _archive_core_workflow_instances) > 0 THEN
    RAISE EXCEPTION '表 _archive_core_workflow_instances 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE _archive_core_workflow_instances DROP CONSTRAINT IF EXISTS ck__archive_core_workflow_instances_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ai.documents') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ai.documents) > 0 THEN
    RAISE EXCEPTION '表 ai.documents 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ai.documents DROP CONSTRAINT IF EXISTS ck_documents_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ai.usage_logs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ai.usage_logs) > 0 THEN
    RAISE EXCEPTION '表 ai.usage_logs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ai.usage_logs DROP CONSTRAINT IF EXISTS ck_usage_logs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('approvals') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM approvals) > 0 THEN
    RAISE EXCEPTION '表 approvals 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE approvals DROP CONSTRAINT IF EXISTS ck_approvals_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('automation_rules') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM automation_rules) > 0 THEN
    RAISE EXCEPTION '表 automation_rules 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE automation_rules DROP CONSTRAINT IF EXISTS ck_automation_rules_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('automation_runs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM automation_runs) > 0 THEN
    RAISE EXCEPTION '表 automation_runs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE automation_runs DROP CONSTRAINT IF EXISTS ck_automation_runs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_api_version_configs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_api_version_configs) > 0 THEN
    RAISE EXCEPTION '表 core_api_version_configs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_api_version_configs DROP CONSTRAINT IF EXISTS ck_core_api_version_configs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_doc_documents') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_doc_documents) > 0 THEN
    RAISE EXCEPTION '表 core_doc_documents 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_doc_documents DROP CONSTRAINT IF EXISTS ck_core_doc_documents_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_doc_template_approvals') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_doc_template_approvals) > 0 THEN
    RAISE EXCEPTION '表 core_doc_template_approvals 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_doc_template_approvals DROP CONSTRAINT IF EXISTS ck_core_doc_template_approvals_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_doc_template_versions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_doc_template_versions) > 0 THEN
    RAISE EXCEPTION '表 core_doc_template_versions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_doc_template_versions DROP CONSTRAINT IF EXISTS ck_core_doc_template_versions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_email_queue') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_email_queue) > 0 THEN
    RAISE EXCEPTION '表 core_email_queue 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_email_queue DROP CONSTRAINT IF EXISTS ck_core_email_queue_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_files') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_files) > 0 THEN
    RAISE EXCEPTION '表 core_files 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_files DROP CONSTRAINT IF EXISTS ck_core_files_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_finance_accounts') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_finance_accounts) > 0 THEN
    RAISE EXCEPTION '表 core_finance_accounts 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_finance_accounts DROP CONSTRAINT IF EXISTS ck_core_finance_accounts_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_flow_categories') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_flow_categories) > 0 THEN
    RAISE EXCEPTION '表 core_flow_categories 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_flow_categories DROP CONSTRAINT IF EXISTS ck_core_flow_categories_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_flow_delegates') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_flow_delegates) > 0 THEN
    RAISE EXCEPTION '表 core_flow_delegates 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_flow_delegates DROP CONSTRAINT IF EXISTS ck_core_flow_delegates_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_flow_rules') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_flow_rules) > 0 THEN
    RAISE EXCEPTION '表 core_flow_rules 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_flow_rules DROP CONSTRAINT IF EXISTS ck_core_flow_rules_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_geofences') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_geofences) > 0 THEN
    RAISE EXCEPTION '表 core_geofences 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_geofences DROP CONSTRAINT IF EXISTS ck_core_geofences_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_master_data_refs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_master_data_refs) > 0 THEN
    RAISE EXCEPTION '表 core_master_data_refs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_master_data_refs DROP CONSTRAINT IF EXISTS ck_core_master_data_refs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_mdm_approvals') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_mdm_approvals) > 0 THEN
    RAISE EXCEPTION '表 core_mdm_approvals 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_mdm_approvals DROP CONSTRAINT IF EXISTS ck_core_mdm_approvals_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_tickets') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_tickets) > 0 THEN
    RAISE EXCEPTION '表 core_tickets 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_tickets DROP CONSTRAINT IF EXISTS ck_core_tickets_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_workflow_instances') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_workflow_instances) > 0 THEN
    RAISE EXCEPTION '表 core_workflow_instances 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_workflow_instances DROP CONSTRAINT IF EXISTS ck_core_workflow_instances_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('core_workflow_tasks') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM core_workflow_tasks) > 0 THEN
    RAISE EXCEPTION '表 core_workflow_tasks 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE core_workflow_tasks DROP CONSTRAINT IF EXISTS ck_core_workflow_tasks_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('crm.contracts') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM crm.contracts) > 0 THEN
    RAISE EXCEPTION '表 crm.contracts 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE crm.contracts DROP CONSTRAINT IF EXISTS ck_contracts_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('crm.customer_orders') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM crm.customer_orders) > 0 THEN
    RAISE EXCEPTION '表 crm.customer_orders 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE crm.customer_orders DROP CONSTRAINT IF EXISTS ck_customer_orders_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('crm.interactions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM crm.interactions) > 0 THEN
    RAISE EXCEPTION '表 crm.interactions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE crm.interactions DROP CONSTRAINT IF EXISTS ck_interactions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('crm.sales_forecasts') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM crm.sales_forecasts) > 0 THEN
    RAISE EXCEPTION '表 crm.sales_forecasts 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE crm.sales_forecasts DROP CONSTRAINT IF EXISTS ck_sales_forecasts_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('crm.sales_orders') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM crm.sales_orders) > 0 THEN
    RAISE EXCEPTION '表 crm.sales_orders 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE crm.sales_orders DROP CONSTRAINT IF EXISTS ck_sales_orders_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.hazard_control_measures') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.hazard_control_measures) > 0 THEN
    RAISE EXCEPTION '表 ehs.hazard_control_measures 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.hazard_control_measures DROP CONSTRAINT IF EXISTS ck_hazard_control_measures_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_accidents') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_accidents) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_accidents 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_accidents DROP CONSTRAINT IF EXISTS ck_qa_ehs_accidents_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_alerts') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_alerts) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_alerts 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_alerts DROP CONSTRAINT IF EXISTS ck_qa_ehs_alerts_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_compliance_evaluations') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_compliance_evaluations) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_compliance_evaluations 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_compliance_evaluations DROP CONSTRAINT IF EXISTS ck_qa_ehs_compliance_evaluations_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_contraindications') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_contraindications) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_contraindications 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_contraindications DROP CONSTRAINT IF EXISTS ck_qa_ehs_contraindications_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_detection_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_detection_records) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_detection_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_detection_records DROP CONSTRAINT IF EXISTS ck_qa_ehs_detection_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_discharge_permits') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_discharge_permits) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_discharge_permits 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_discharge_permits DROP CONSTRAINT IF EXISTS ck_qa_ehs_discharge_permits_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_drill_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_drill_plans) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_drill_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_drill_plans DROP CONSTRAINT IF EXISTS ck_qa_ehs_drill_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_drill_problems') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_drill_problems) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_drill_problems 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_drill_problems DROP CONSTRAINT IF EXISTS ck_qa_ehs_drill_problems_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_drill_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_drill_records) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_drill_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_drill_records DROP CONSTRAINT IF EXISTS ck_qa_ehs_drill_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_emergency_plan_approvals') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_emergency_plan_approvals) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_emergency_plan_approvals 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_emergency_plan_approvals DROP CONSTRAINT IF EXISTS ck_qa_ehs_emergency_plan_approvals_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_emergency_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_emergency_plans) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_emergency_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_emergency_plans DROP CONSTRAINT IF EXISTS ck_qa_ehs_emergency_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_employees') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_employees) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_employees 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_employees DROP CONSTRAINT IF EXISTS ck_qa_ehs_employees_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_env_monitor_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_env_monitor_records) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_env_monitor_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_env_monitor_records DROP CONSTRAINT IF EXISTS ck_qa_ehs_env_monitor_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_environment_incidents') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_environment_incidents) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_environment_incidents 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_environment_incidents DROP CONSTRAINT IF EXISTS ck_qa_ehs_environment_incidents_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_environment_monitors') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_environment_monitors) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_environment_monitors 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_environment_monitors DROP CONSTRAINT IF EXISTS ck_qa_ehs_environment_monitors_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_hazard_factors') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_hazard_factors) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_hazard_factors 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_hazard_factors DROP CONSTRAINT IF EXISTS ck_qa_ehs_hazard_factors_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_hazard_rectifications') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_hazard_rectifications) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_hazard_rectifications 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_hazard_rectifications DROP CONSTRAINT IF EXISTS ck_qa_ehs_hazard_rectifications_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_hazardous_materials') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_hazardous_materials) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_hazardous_materials 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_hazardous_materials DROP CONSTRAINT IF EXISTS ck_qa_ehs_hazardous_materials_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_health_abnormalities') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_health_abnormalities) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_health_abnormalities 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_health_abnormalities DROP CONSTRAINT IF EXISTS ck_qa_ehs_health_abnormalities_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_health_exam_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_health_exam_plans) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_health_exam_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_health_exam_plans DROP CONSTRAINT IF EXISTS ck_qa_ehs_health_exam_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_incident_actions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_incident_actions) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_incident_actions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_incident_actions DROP CONSTRAINT IF EXISTS ck_qa_ehs_incident_actions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_inspection_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_inspection_plans) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_inspection_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_inspection_plans DROP CONSTRAINT IF EXISTS ck_qa_ehs_inspection_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_inspection_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_inspection_records) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_inspection_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_inspection_records DROP CONSTRAINT IF EXISTS ck_qa_ehs_inspection_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_investigations') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_investigations) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_investigations 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_investigations DROP CONSTRAINT IF EXISTS ck_qa_ehs_investigations_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_protection_measures') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_protection_measures) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_protection_measures 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_protection_measures DROP CONSTRAINT IF EXISTS ck_qa_ehs_protection_measures_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_risk_controls') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_risk_controls) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_risk_controls 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_risk_controls DROP CONSTRAINT IF EXISTS ck_qa_ehs_risk_controls_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_risks') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_risks) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_risks 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_risks DROP CONSTRAINT IF EXISTS ck_qa_ehs_risks_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_sync_record_details') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_sync_record_details) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_sync_record_details 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_sync_record_details DROP CONSTRAINT IF EXISTS ck_qa_ehs_sync_record_details_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_sync_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_sync_records) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_sync_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_sync_records DROP CONSTRAINT IF EXISTS ck_qa_ehs_sync_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_training_certificates') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_training_certificates) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_training_certificates 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_training_certificates DROP CONSTRAINT IF EXISTS ck_qa_ehs_training_certificates_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_trainings') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_trainings) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_trainings 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_trainings DROP CONSTRAINT IF EXISTS ck_qa_ehs_trainings_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_treatment_actions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_treatment_actions) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_treatment_actions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_treatment_actions DROP CONSTRAINT IF EXISTS ck_qa_ehs_treatment_actions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.qa_ehs_treatments') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.qa_ehs_treatments) > 0 THEN
    RAISE EXCEPTION '表 ehs.qa_ehs_treatments 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.qa_ehs_treatments DROP CONSTRAINT IF EXISTS ck_qa_ehs_treatments_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.safety_checks') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.safety_checks) > 0 THEN
    RAISE EXCEPTION '表 ehs.safety_checks 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.safety_checks DROP CONSTRAINT IF EXISTS ck_safety_checks_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('ehs.training_programs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM ehs.training_programs) > 0 THEN
    RAISE EXCEPTION '表 ehs.training_programs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE ehs.training_programs DROP CONSTRAINT IF EXISTS ck_training_programs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.announcements') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.announcements) > 0 THEN
    RAISE EXCEPTION '表 erp.announcements 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.announcements DROP CONSTRAINT IF EXISTS ck_announcements_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.assets') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.assets) > 0 THEN
    RAISE EXCEPTION '表 erp.assets 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.assets DROP CONSTRAINT IF EXISTS ck_assets_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.bank_accounts') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.bank_accounts) > 0 THEN
    RAISE EXCEPTION '表 erp.bank_accounts 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.bank_accounts DROP CONSTRAINT IF EXISTS ck_bank_accounts_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.company_relations') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.company_relations) > 0 THEN
    RAISE EXCEPTION '表 erp.company_relations 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.company_relations DROP CONSTRAINT IF EXISTS ck_company_relations_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.consolidation_reports') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.consolidation_reports) > 0 THEN
    RAISE EXCEPTION '表 erp.consolidation_reports 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.consolidation_reports DROP CONSTRAINT IF EXISTS ck_consolidation_reports_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.consolidation_scopes') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.consolidation_scopes) > 0 THEN
    RAISE EXCEPTION '表 erp.consolidation_scopes 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.consolidation_scopes DROP CONSTRAINT IF EXISTS ck_consolidation_scopes_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.customers') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.customers) > 0 THEN
    RAISE EXCEPTION '表 erp.customers 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.customers DROP CONSTRAINT IF EXISTS ck_customers_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.dict_items') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.dict_items) > 0 THEN
    RAISE EXCEPTION '表 erp.dict_items 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.dict_items DROP CONSTRAINT IF EXISTS ck_dict_items_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.dict_types') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.dict_types) > 0 THEN
    RAISE EXCEPTION '表 erp.dict_types 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.dict_types DROP CONSTRAINT IF EXISTS ck_dict_types_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.documents') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.documents) > 0 THEN
    RAISE EXCEPTION '表 erp.documents 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.documents DROP CONSTRAINT IF EXISTS ck_documents_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.elimination_rules') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.elimination_rules) > 0 THEN
    RAISE EXCEPTION '表 erp.elimination_rules 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.elimination_rules DROP CONSTRAINT IF EXISTS ck_elimination_rules_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.erp_master_data_conflicts') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.erp_master_data_conflicts) > 0 THEN
    RAISE EXCEPTION '表 erp.erp_master_data_conflicts 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.erp_master_data_conflicts DROP CONSTRAINT IF EXISTS ck_erp_master_data_conflicts_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.erp_master_data_versions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.erp_master_data_versions) > 0 THEN
    RAISE EXCEPTION '表 erp.erp_master_data_versions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.erp_master_data_versions DROP CONSTRAINT IF EXISTS ck_erp_master_data_versions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.erp_production_orders') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.erp_production_orders) > 0 THEN
    RAISE EXCEPTION '表 erp.erp_production_orders 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.erp_production_orders DROP CONSTRAINT IF EXISTS ck_erp_production_orders_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.fin_reconciliations') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.fin_reconciliations) > 0 THEN
    RAISE EXCEPTION '表 erp.fin_reconciliations 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.fin_reconciliations DROP CONSTRAINT IF EXISTS ck_fin_reconciliations_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.financial_vouchers') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.financial_vouchers) > 0 THEN
    RAISE EXCEPTION '表 erp.financial_vouchers 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.financial_vouchers DROP CONSTRAINT IF EXISTS ck_financial_vouchers_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.fixed_assets') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.fixed_assets) > 0 THEN
    RAISE EXCEPTION '表 erp.fixed_assets 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.fixed_assets DROP CONSTRAINT IF EXISTS ck_fixed_assets_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.leave_requests') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.leave_requests) > 0 THEN
    RAISE EXCEPTION '表 erp.leave_requests 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.leave_requests DROP CONSTRAINT IF EXISTS ck_leave_requests_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.meeting_bookings') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.meeting_bookings) > 0 THEN
    RAISE EXCEPTION '表 erp.meeting_bookings 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.meeting_bookings DROP CONSTRAINT IF EXISTS ck_meeting_bookings_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.meeting_rooms') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.meeting_rooms) > 0 THEN
    RAISE EXCEPTION '表 erp.meeting_rooms 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.meeting_rooms DROP CONSTRAINT IF EXISTS ck_meeting_rooms_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.office_supplies') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.office_supplies) > 0 THEN
    RAISE EXCEPTION '表 erp.office_supplies 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.office_supplies DROP CONSTRAINT IF EXISTS ck_office_supplies_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.payables') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.payables) > 0 THEN
    RAISE EXCEPTION '表 erp.payables 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.payables DROP CONSTRAINT IF EXISTS ck_payables_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.receivables') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.receivables) > 0 THEN
    RAISE EXCEPTION '表 erp.receivables 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.receivables DROP CONSTRAINT IF EXISTS ck_receivables_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.sales_orders') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.sales_orders) > 0 THEN
    RAISE EXCEPTION '表 erp.sales_orders 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.sales_orders DROP CONSTRAINT IF EXISTS ck_sales_orders_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.vehicle_requests') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.vehicle_requests) > 0 THEN
    RAISE EXCEPTION '表 erp.vehicle_requests 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.vehicle_requests DROP CONSTRAINT IF EXISTS ck_vehicle_requests_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('erp.vehicles') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM erp.vehicles) > 0 THEN
    RAISE EXCEPTION '表 erp.vehicles 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE erp.vehicles DROP CONSTRAINT IF EXISTS ck_vehicles_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.accounting_subjects') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.accounting_subjects) > 0 THEN
    RAISE EXCEPTION '表 finance.accounting_subjects 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.accounting_subjects DROP CONSTRAINT IF EXISTS ck_accounting_subjects_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.core_finance_payment_workflow') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.core_finance_payment_workflow) > 0 THEN
    RAISE EXCEPTION '表 finance.core_finance_payment_workflow 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.core_finance_payment_workflow DROP CONSTRAINT IF EXISTS ck_core_finance_payment_workflow_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.core_finance_payments') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.core_finance_payments) > 0 THEN
    RAISE EXCEPTION '表 finance.core_finance_payments 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.core_finance_payments DROP CONSTRAINT IF EXISTS ck_core_finance_payments_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.difference_adjustments') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.difference_adjustments) > 0 THEN
    RAISE EXCEPTION '表 finance.difference_adjustments 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.difference_adjustments DROP CONSTRAINT IF EXISTS ck_difference_adjustments_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.erp_payables') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.erp_payables) > 0 THEN
    RAISE EXCEPTION '表 finance.erp_payables 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.erp_payables DROP CONSTRAINT IF EXISTS ck_erp_payables_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.erp_receivables') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.erp_receivables) > 0 THEN
    RAISE EXCEPTION '表 finance.erp_receivables 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.erp_receivables DROP CONSTRAINT IF EXISTS ck_erp_receivables_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.expense_approvals') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.expense_approvals) > 0 THEN
    RAISE EXCEPTION '表 finance.expense_approvals 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.expense_approvals DROP CONSTRAINT IF EXISTS ck_expense_approvals_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_audit_findings_v52') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_audit_findings_v52) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_audit_findings_v52 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_audit_findings_v52 DROP CONSTRAINT IF EXISTS ck_finance_audit_findings_v52_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_v54_review_workflows') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_v54_review_workflows) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_v54_review_workflows 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_v54_review_workflows DROP CONSTRAINT IF EXISTS ck_finance_v54_review_workflows_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_v55_invoices') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_v55_invoices) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_v55_invoices 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_v55_invoices DROP CONSTRAINT IF EXISTS ck_finance_v55_invoices_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_v55_payment_requests') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_v55_payment_requests) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_v55_payment_requests 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_v55_payment_requests DROP CONSTRAINT IF EXISTS ck_finance_v55_payment_requests_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_v55_payment_results') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_v55_payment_results) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_v55_payment_results 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_v55_payment_results DROP CONSTRAINT IF EXISTS ck_finance_v55_payment_results_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_v55_reconciliation_results') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_v55_reconciliation_results) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_v55_reconciliation_results 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_v55_reconciliation_results DROP CONSTRAINT IF EXISTS ck_finance_v55_reconciliation_results_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_v56_tax_forms') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_v56_tax_forms) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_v56_tax_forms 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_v56_tax_forms DROP CONSTRAINT IF EXISTS ck_finance_v56_tax_forms_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_v56_tax_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_v56_tax_plans) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_v56_tax_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_v56_tax_plans DROP CONSTRAINT IF EXISTS ck_finance_v56_tax_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_v57_generated_reports') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_v57_generated_reports) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_v57_generated_reports 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_v57_generated_reports DROP CONSTRAINT IF EXISTS ck_finance_v57_generated_reports_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_v58_pool_transfers') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_v58_pool_transfers) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_v58_pool_transfers 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_v58_pool_transfers DROP CONSTRAINT IF EXISTS ck_finance_v58_pool_transfers_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_v59_scoring_models') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_v59_scoring_models) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_v59_scoring_models 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_v59_scoring_models DROP CONSTRAINT IF EXISTS ck_finance_v59_scoring_models_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_v60_decision_scenarios') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_v60_decision_scenarios) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_v60_decision_scenarios 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_v60_decision_scenarios DROP CONSTRAINT IF EXISTS ck_finance_v60_decision_scenarios_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_v60_schedule_executions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_v60_schedule_executions) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_v60_schedule_executions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_v60_schedule_executions DROP CONSTRAINT IF EXISTS ck_finance_v60_schedule_executions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_v60_schedule_tasks') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_v60_schedule_tasks) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_v60_schedule_tasks 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_v60_schedule_tasks DROP CONSTRAINT IF EXISTS ck_finance_v60_schedule_tasks_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_voucher_generation_rules') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_voucher_generation_rules) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_voucher_generation_rules 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_voucher_generation_rules DROP CONSTRAINT IF EXISTS ck_finance_voucher_generation_rules_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.finance_voucher_templates') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.finance_voucher_templates) > 0 THEN
    RAISE EXCEPTION '表 finance.finance_voucher_templates 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.finance_voucher_templates DROP CONSTRAINT IF EXISTS ck_finance_voucher_templates_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.mv_receivable_aging') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.mv_receivable_aging) > 0 THEN
    RAISE EXCEPTION '表 finance.mv_receivable_aging 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.mv_receivable_aging DROP CONSTRAINT IF EXISTS ck_mv_receivable_aging_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.mv_voucher_summary') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.mv_voucher_summary) > 0 THEN
    RAISE EXCEPTION '表 finance.mv_voucher_summary 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.mv_voucher_summary DROP CONSTRAINT IF EXISTS ck_mv_voucher_summary_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.payables') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.payables) > 0 THEN
    RAISE EXCEPTION '表 finance.payables 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.payables DROP CONSTRAINT IF EXISTS ck_payables_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.receivables') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.receivables) > 0 THEN
    RAISE EXCEPTION '表 finance.receivables 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.receivables DROP CONSTRAINT IF EXISTS ck_receivables_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.reconcile_items') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.reconcile_items) > 0 THEN
    RAISE EXCEPTION '表 finance.reconcile_items 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.reconcile_items DROP CONSTRAINT IF EXISTS ck_reconcile_items_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.reconcile_orders') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.reconcile_orders) > 0 THEN
    RAISE EXCEPTION '表 finance.reconcile_orders 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.reconcile_orders DROP CONSTRAINT IF EXISTS ck_reconcile_orders_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.reconciliation_item_snapshots') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.reconciliation_item_snapshots) > 0 THEN
    RAISE EXCEPTION '表 finance.reconciliation_item_snapshots 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.reconciliation_item_snapshots DROP CONSTRAINT IF EXISTS ck_reconciliation_item_snapshots_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.reconciliation_settlement_links') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.reconciliation_settlement_links) > 0 THEN
    RAISE EXCEPTION '表 finance.reconciliation_settlement_links 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.reconciliation_settlement_links DROP CONSTRAINT IF EXISTS ck_reconciliation_settlement_links_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('finance.vouchers') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM finance.vouchers) > 0 THEN
    RAISE EXCEPTION '表 finance.vouchers 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE finance.vouchers DROP CONSTRAINT IF EXISTS ck_vouchers_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('hrm.attendance_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM hrm.attendance_records) > 0 THEN
    RAISE EXCEPTION '表 hrm.attendance_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE hrm.attendance_records DROP CONSTRAINT IF EXISTS ck_attendance_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('hrm.candidates') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM hrm.candidates) > 0 THEN
    RAISE EXCEPTION '表 hrm.candidates 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE hrm.candidates DROP CONSTRAINT IF EXISTS ck_candidates_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('hrm.contract_renewals') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM hrm.contract_renewals) > 0 THEN
    RAISE EXCEPTION '表 hrm.contract_renewals 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE hrm.contract_renewals DROP CONSTRAINT IF EXISTS ck_contract_renewals_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('hrm.interviews') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM hrm.interviews) > 0 THEN
    RAISE EXCEPTION '表 hrm.interviews 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE hrm.interviews DROP CONSTRAINT IF EXISTS ck_interviews_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('hrm.leave_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM hrm.leave_records) > 0 THEN
    RAISE EXCEPTION '表 hrm.leave_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE hrm.leave_records DROP CONSTRAINT IF EXISTS ck_leave_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('hrm.payroll_items') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM hrm.payroll_items) > 0 THEN
    RAISE EXCEPTION '表 hrm.payroll_items 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE hrm.payroll_items DROP CONSTRAINT IF EXISTS ck_payroll_items_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('hrm.payroll_runs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM hrm.payroll_runs) > 0 THEN
    RAISE EXCEPTION '表 hrm.payroll_runs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE hrm.payroll_runs DROP CONSTRAINT IF EXISTS ck_payroll_runs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('hrm.performance_goals') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM hrm.performance_goals) > 0 THEN
    RAISE EXCEPTION '表 hrm.performance_goals 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE hrm.performance_goals DROP CONSTRAINT IF EXISTS ck_performance_goals_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('hrm.performance_reviews') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM hrm.performance_reviews) > 0 THEN
    RAISE EXCEPTION '表 hrm.performance_reviews 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE hrm.performance_reviews DROP CONSTRAINT IF EXISTS ck_performance_reviews_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('hrm.salary_adjustments') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM hrm.salary_adjustments) > 0 THEN
    RAISE EXCEPTION '表 hrm.salary_adjustments 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE hrm.salary_adjustments DROP CONSTRAINT IF EXISTS ck_salary_adjustments_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('hrm.training_courses') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM hrm.training_courses) > 0 THEN
    RAISE EXCEPTION '表 hrm.training_courses 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE hrm.training_courses DROP CONSTRAINT IF EXISTS ck_training_courses_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('hrm.training_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM hrm.training_plans) > 0 THEN
    RAISE EXCEPTION '表 hrm.training_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE hrm.training_plans DROP CONSTRAINT IF EXISTS ck_training_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.async_tasks') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.async_tasks) > 0 THEN
    RAISE EXCEPTION '表 integration.async_tasks 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.async_tasks DROP CONSTRAINT IF EXISTS ck_async_tasks_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.conversion_executions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.conversion_executions) > 0 THEN
    RAISE EXCEPTION '表 integration.conversion_executions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.conversion_executions DROP CONSTRAINT IF EXISTS ck_conversion_executions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.conversion_rules') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.conversion_rules) > 0 THEN
    RAISE EXCEPTION '表 integration.conversion_rules 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.conversion_rules DROP CONSTRAINT IF EXISTS ck_conversion_rules_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.core_inter_module_sync') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.core_inter_module_sync) > 0 THEN
    RAISE EXCEPTION '表 integration.core_inter_module_sync 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.core_inter_module_sync DROP CONSTRAINT IF EXISTS ck_core_inter_module_sync_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.crm_erp_sync') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.crm_erp_sync) > 0 THEN
    RAISE EXCEPTION '表 integration.crm_erp_sync 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.crm_erp_sync DROP CONSTRAINT IF EXISTS ck_crm_erp_sync_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.crm_scm_sync') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.crm_scm_sync) > 0 THEN
    RAISE EXCEPTION '表 integration.crm_scm_sync 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.crm_scm_sync DROP CONSTRAINT IF EXISTS ck_crm_scm_sync_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.erp_connections') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.erp_connections) > 0 THEN
    RAISE EXCEPTION '表 integration.erp_connections 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.erp_connections DROP CONSTRAINT IF EXISTS ck_erp_connections_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.erp_wms_sync') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.erp_wms_sync) > 0 THEN
    RAISE EXCEPTION '表 integration.erp_wms_sync 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.erp_wms_sync DROP CONSTRAINT IF EXISTS ck_erp_wms_sync_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.external_erp_sync_logs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.external_erp_sync_logs) > 0 THEN
    RAISE EXCEPTION '表 integration.external_erp_sync_logs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.external_erp_sync_logs DROP CONSTRAINT IF EXISTS ck_external_erp_sync_logs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.hrm_finance_sync') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.hrm_finance_sync) > 0 THEN
    RAISE EXCEPTION '表 integration.hrm_finance_sync 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.hrm_finance_sync DROP CONSTRAINT IF EXISTS ck_hrm_finance_sync_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.integration_events') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.integration_events) > 0 THEN
    RAISE EXCEPTION '表 integration.integration_events 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.integration_events DROP CONSTRAINT IF EXISTS ck_integration_events_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.lims_qms_sync') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.lims_qms_sync) > 0 THEN
    RAISE EXCEPTION '表 integration.lims_qms_sync 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.lims_qms_sync DROP CONSTRAINT IF EXISTS ck_lims_qms_sync_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.mes_qms_sync') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.mes_qms_sync) > 0 THEN
    RAISE EXCEPTION '表 integration.mes_qms_sync 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.mes_qms_sync DROP CONSTRAINT IF EXISTS ck_mes_qms_sync_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('integration.wms_scm_sync') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM integration.wms_scm_sync) > 0 THEN
    RAISE EXCEPTION '表 integration.wms_scm_sync 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE integration.wms_scm_sync DROP CONSTRAINT IF EXISTS ck_wms_scm_sync_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.materials') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.materials) > 0 THEN
    RAISE EXCEPTION '表 master_data.materials 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.materials DROP CONSTRAINT IF EXISTS ck_materials_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_auto_fix_actions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_auto_fix_actions) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_auto_fix_actions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_auto_fix_actions DROP CONSTRAINT IF EXISTS ck_mdm_auto_fix_actions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_billing_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_billing_records) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_billing_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_billing_records DROP CONSTRAINT IF EXISTS ck_mdm_billing_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_classification_models') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_classification_models) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_classification_models 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_classification_models DROP CONSTRAINT IF EXISTS ck_mdm_classification_models_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_continuity_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_continuity_plans) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_continuity_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_continuity_plans DROP CONSTRAINT IF EXISTS ck_mdm_continuity_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_data_products') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_data_products) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_data_products 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_data_products DROP CONSTRAINT IF EXISTS ck_mdm_data_products_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_failover_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_failover_records) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_failover_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_failover_records DROP CONSTRAINT IF EXISTS ck_mdm_failover_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_governance_suggestions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_governance_suggestions) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_governance_suggestions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_governance_suggestions DROP CONSTRAINT IF EXISTS ck_mdm_governance_suggestions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_improvement_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_improvement_plans) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_improvement_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_improvement_plans DROP CONSTRAINT IF EXISTS ck_mdm_improvement_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_match_results') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_match_results) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_match_results 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_match_results DROP CONSTRAINT IF EXISTS ck_mdm_match_results_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_propagation_logs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_propagation_logs) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_propagation_logs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_propagation_logs DROP CONSTRAINT IF EXISTS ck_mdm_propagation_logs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_quality_checks') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_quality_checks) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_quality_checks 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_quality_checks DROP CONSTRAINT IF EXISTS ck_mdm_quality_checks_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_recovery_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_recovery_plans) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_recovery_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_recovery_plans DROP CONSTRAINT IF EXISTS ck_mdm_recovery_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_region_configs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_region_configs) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_region_configs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_region_configs DROP CONSTRAINT IF EXISTS ck_mdm_region_configs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_replication_configs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_replication_configs) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_replication_configs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_replication_configs DROP CONSTRAINT IF EXISTS ck_mdm_replication_configs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_sla_incidents') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_sla_incidents) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_sla_incidents 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_sla_incidents DROP CONSTRAINT IF EXISTS ck_mdm_sla_incidents_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_version_branches') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_version_branches) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_version_branches 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_version_branches DROP CONSTRAINT IF EXISTS ck_mdm_version_branches_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.mdm_workflows') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.mdm_workflows) > 0 THEN
    RAISE EXCEPTION '表 master_data.mdm_workflows 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.mdm_workflows DROP CONSTRAINT IF EXISTS ck_mdm_workflows_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('master_data.samples') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM master_data.samples) > 0 THEN
    RAISE EXCEPTION '表 master_data.samples 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE master_data.samples DROP CONSTRAINT IF EXISTS ck_samples_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.audit_logs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.audit_logs) > 0 THEN
    RAISE EXCEPTION '表 mes.audit_logs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.audit_logs DROP CONSTRAINT IF EXISTS ck_audit_logs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.batch_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.batch_records) > 0 THEN
    RAISE EXCEPTION '表 mes.batch_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.batch_records DROP CONSTRAINT IF EXISTS ck_batch_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.capacities') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.capacities) > 0 THEN
    RAISE EXCEPTION '表 mes.capacities 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.capacities DROP CONSTRAINT IF EXISTS ck_capacities_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.demand_forecasts') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.demand_forecasts) > 0 THEN
    RAISE EXCEPTION '表 mes.demand_forecasts 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.demand_forecasts DROP CONSTRAINT IF EXISTS ck_demand_forecasts_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.equipment_inspection_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.equipment_inspection_records) > 0 THEN
    RAISE EXCEPTION '表 mes.equipment_inspection_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.equipment_inspection_records DROP CONSTRAINT IF EXISTS ck_equipment_inspection_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.equipment_inspections') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.equipment_inspections) > 0 THEN
    RAISE EXCEPTION '表 mes.equipment_inspections 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.equipment_inspections DROP CONSTRAINT IF EXISTS ck_equipment_inspections_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.equipment_maintenance_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.equipment_maintenance_records) > 0 THEN
    RAISE EXCEPTION '表 mes.equipment_maintenance_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.equipment_maintenance_records DROP CONSTRAINT IF EXISTS ck_equipment_maintenance_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.material_boms') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.material_boms) > 0 THEN
    RAISE EXCEPTION '表 mes.material_boms 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.material_boms DROP CONSTRAINT IF EXISTS ck_material_boms_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.material_issues') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.material_issues) > 0 THEN
    RAISE EXCEPTION '表 mes.material_issues 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.material_issues DROP CONSTRAINT IF EXISTS ck_material_issues_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.material_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.material_plans) > 0 THEN
    RAISE EXCEPTION '表 mes.material_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.material_plans DROP CONSTRAINT IF EXISTS ck_material_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.material_requirements') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.material_requirements) > 0 THEN
    RAISE EXCEPTION '表 mes.material_requirements 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.material_requirements DROP CONSTRAINT IF EXISTS ck_material_requirements_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.material_returns') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.material_returns) > 0 THEN
    RAISE EXCEPTION '表 mes.material_returns 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.material_returns DROP CONSTRAINT IF EXISTS ck_material_returns_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.process_flows') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.process_flows) > 0 THEN
    RAISE EXCEPTION '表 mes.process_flows 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.process_flows DROP CONSTRAINT IF EXISTS ck_process_flows_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.process_route_steps') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.process_route_steps) > 0 THEN
    RAISE EXCEPTION '表 mes.process_route_steps 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.process_route_steps DROP CONSTRAINT IF EXISTS ck_process_route_steps_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.process_routes') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.process_routes) > 0 THEN
    RAISE EXCEPTION '表 mes.process_routes 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.process_routes DROP CONSTRAINT IF EXISTS ck_process_routes_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.production_lines') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.production_lines) > 0 THEN
    RAISE EXCEPTION '表 mes.production_lines 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.production_lines DROP CONSTRAINT IF EXISTS ck_production_lines_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.production_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.production_plans) > 0 THEN
    RAISE EXCEPTION '表 mes.production_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.production_plans DROP CONSTRAINT IF EXISTS ck_production_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.production_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.production_records) > 0 THEN
    RAISE EXCEPTION '表 mes.production_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.production_records DROP CONSTRAINT IF EXISTS ck_production_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.quality_patrol_items') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.quality_patrol_items) > 0 THEN
    RAISE EXCEPTION '表 mes.quality_patrol_items 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.quality_patrol_items DROP CONSTRAINT IF EXISTS ck_quality_patrol_items_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.quality_patrols') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.quality_patrols) > 0 THEN
    RAISE EXCEPTION '表 mes.quality_patrols 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.quality_patrols DROP CONSTRAINT IF EXISTS ck_quality_patrols_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.quality_standards') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.quality_standards) > 0 THEN
    RAISE EXCEPTION '表 mes.quality_standards 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.quality_standards DROP CONSTRAINT IF EXISTS ck_quality_standards_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.shifts') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.shifts) > 0 THEN
    RAISE EXCEPTION '表 mes.shifts 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.shifts DROP CONSTRAINT IF EXISTS ck_shifts_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.team_members') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.team_members) > 0 THEN
    RAISE EXCEPTION '表 mes.team_members 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.team_members DROP CONSTRAINT IF EXISTS ck_team_members_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.teams') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.teams) > 0 THEN
    RAISE EXCEPTION '表 mes.teams 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.teams DROP CONSTRAINT IF EXISTS ck_teams_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.work_reports') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.work_reports) > 0 THEN
    RAISE EXCEPTION '表 mes.work_reports 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.work_reports DROP CONSTRAINT IF EXISTS ck_work_reports_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mes.workshops') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mes.workshops) > 0 THEN
    RAISE EXCEPTION '表 mes.workshops 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mes.workshops DROP CONSTRAINT IF EXISTS ck_workshops_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mobile.core_mobile_offline_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mobile.core_mobile_offline_records) > 0 THEN
    RAISE EXCEPTION '表 mobile.core_mobile_offline_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mobile.core_mobile_offline_records DROP CONSTRAINT IF EXISTS ck_core_mobile_offline_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mobile.documents') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mobile.documents) > 0 THEN
    RAISE EXCEPTION '表 mobile.documents 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mobile.documents DROP CONSTRAINT IF EXISTS ck_documents_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mobile.mobile_attendance') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mobile.mobile_attendance) > 0 THEN
    RAISE EXCEPTION '表 mobile.mobile_attendance 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mobile.mobile_attendance DROP CONSTRAINT IF EXISTS ck_mobile_attendance_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mobile.oa_meetings') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mobile.oa_meetings) > 0 THEN
    RAISE EXCEPTION '表 mobile.oa_meetings 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mobile.oa_meetings DROP CONSTRAINT IF EXISTS ck_oa_meetings_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mobile.oa_tasks') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mobile.oa_tasks) > 0 THEN
    RAISE EXCEPTION '表 mobile.oa_tasks 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mobile.oa_tasks DROP CONSTRAINT IF EXISTS ck_oa_tasks_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mobile.offline_sync_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mobile.offline_sync_records) > 0 THEN
    RAISE EXCEPTION '表 mobile.offline_sync_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mobile.offline_sync_records DROP CONSTRAINT IF EXISTS ck_offline_sync_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('mobile.patrol_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM mobile.patrol_records) > 0 THEN
    RAISE EXCEPTION '表 mobile.patrol_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE mobile.patrol_records DROP CONSTRAINT IF EXISTS ck_patrol_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_boms') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_boms) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_boms 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_boms DROP CONSTRAINT IF EXISTS ck_pdm_boms_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_change_notices') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_change_notices) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_change_notices 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_change_notices DROP CONSTRAINT IF EXISTS ck_pdm_change_notices_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_configurations') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_configurations) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_configurations 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_configurations DROP CONSTRAINT IF EXISTS ck_pdm_configurations_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_document_versions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_document_versions) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_document_versions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_document_versions DROP CONSTRAINT IF EXISTS ck_pdm_document_versions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_documents') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_documents) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_documents 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_documents DROP CONSTRAINT IF EXISTS ck_pdm_documents_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_drawings') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_drawings) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_drawings 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_drawings DROP CONSTRAINT IF EXISTS ck_pdm_drawings_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_materials') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_materials) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_materials 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_materials DROP CONSTRAINT IF EXISTS ck_pdm_materials_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_production_batches') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_production_batches) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_production_batches 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_production_batches DROP CONSTRAINT IF EXISTS ck_pdm_production_batches_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_production_formulas') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_production_formulas) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_production_formulas 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_production_formulas DROP CONSTRAINT IF EXISTS ck_pdm_production_formulas_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_production_processes') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_production_processes) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_production_processes 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_production_processes DROP CONSTRAINT IF EXISTS ck_pdm_production_processes_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_production_steps') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_production_steps) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_production_steps 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_production_steps DROP CONSTRAINT IF EXISTS ck_pdm_production_steps_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_products') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_products) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_products 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_products DROP CONSTRAINT IF EXISTS ck_pdm_products_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_project_phases') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_project_phases) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_project_phases 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_project_phases DROP CONSTRAINT IF EXISTS ck_pdm_project_phases_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_projects') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_projects) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_projects 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_projects DROP CONSTRAINT IF EXISTS ck_pdm_projects_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_versions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_versions) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_versions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_versions DROP CONSTRAINT IF EXISTS ck_pdm_versions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_workflow_instances') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_workflow_instances) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_workflow_instances 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_workflow_instances DROP CONSTRAINT IF EXISTS ck_pdm_workflow_instances_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pdm.pdm_workflows') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pdm.pdm_workflows) > 0 THEN
    RAISE EXCEPTION '表 pdm.pdm_workflows 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pdm.pdm_workflows DROP CONSTRAINT IF EXISTS ck_pdm_workflows_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.acceptance_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.acceptance_plans) > 0 THEN
    RAISE EXCEPTION '表 pm.acceptance_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.acceptance_plans DROP CONSTRAINT IF EXISTS ck_acceptance_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.acceptance_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.acceptance_records) > 0 THEN
    RAISE EXCEPTION '表 pm.acceptance_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.acceptance_records DROP CONSTRAINT IF EXISTS ck_acceptance_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.acceptances') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.acceptances) > 0 THEN
    RAISE EXCEPTION '表 pm.acceptances 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.acceptances DROP CONSTRAINT IF EXISTS ck_acceptances_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.budget_items') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.budget_items) > 0 THEN
    RAISE EXCEPTION '表 pm.budget_items 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.budget_items DROP CONSTRAINT IF EXISTS ck_budget_items_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.budgets') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.budgets) > 0 THEN
    RAISE EXCEPTION '表 pm.budgets 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.budgets DROP CONSTRAINT IF EXISTS ck_budgets_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.contract_milestones') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.contract_milestones) > 0 THEN
    RAISE EXCEPTION '表 pm.contract_milestones 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.contract_milestones DROP CONSTRAINT IF EXISTS ck_contract_milestones_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.contract_payment_schedule') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.contract_payment_schedule) > 0 THEN
    RAISE EXCEPTION '表 pm.contract_payment_schedule 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.contract_payment_schedule DROP CONSTRAINT IF EXISTS ck_contract_payment_schedule_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.contracts') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.contracts) > 0 THEN
    RAISE EXCEPTION '表 pm.contracts 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.contracts DROP CONSTRAINT IF EXISTS ck_contracts_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.defects') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.defects) > 0 THEN
    RAISE EXCEPTION '表 pm.defects 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.defects DROP CONSTRAINT IF EXISTS ck_defects_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.documents') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.documents) > 0 THEN
    RAISE EXCEPTION '表 pm.documents 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.documents DROP CONSTRAINT IF EXISTS ck_documents_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.notifications') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.notifications) > 0 THEN
    RAISE EXCEPTION '表 pm.notifications 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.notifications DROP CONSTRAINT IF EXISTS ck_notifications_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.pm_tasks') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.pm_tasks) > 0 THEN
    RAISE EXCEPTION '表 pm.pm_tasks 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.pm_tasks DROP CONSTRAINT IF EXISTS ck_pm_tasks_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.project_approvals') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.project_approvals) > 0 THEN
    RAISE EXCEPTION '表 pm.project_approvals 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.project_approvals DROP CONSTRAINT IF EXISTS ck_project_approvals_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.project_benefits') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.project_benefits) > 0 THEN
    RAISE EXCEPTION '表 pm.project_benefits 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.project_benefits DROP CONSTRAINT IF EXISTS ck_project_benefits_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.project_documents') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.project_documents) > 0 THEN
    RAISE EXCEPTION '表 pm.project_documents 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.project_documents DROP CONSTRAINT IF EXISTS ck_project_documents_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.project_expenses') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.project_expenses) > 0 THEN
    RAISE EXCEPTION '表 pm.project_expenses 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.project_expenses DROP CONSTRAINT IF EXISTS ck_project_expenses_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.project_milestones') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.project_milestones) > 0 THEN
    RAISE EXCEPTION '表 pm.project_milestones 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.project_milestones DROP CONSTRAINT IF EXISTS ck_project_milestones_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.project_phases') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.project_phases) > 0 THEN
    RAISE EXCEPTION '表 pm.project_phases 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.project_phases DROP CONSTRAINT IF EXISTS ck_project_phases_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.project_reports') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.project_reports) > 0 THEN
    RAISE EXCEPTION '表 pm.project_reports 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.project_reports DROP CONSTRAINT IF EXISTS ck_project_reports_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.project_resources') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.project_resources) > 0 THEN
    RAISE EXCEPTION '表 pm.project_resources 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.project_resources DROP CONSTRAINT IF EXISTS ck_project_resources_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.quality_checks') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.quality_checks) > 0 THEN
    RAISE EXCEPTION '表 pm.quality_checks 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.quality_checks DROP CONSTRAINT IF EXISTS ck_quality_checks_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.risks') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.risks) > 0 THEN
    RAISE EXCEPTION '表 pm.risks 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.risks DROP CONSTRAINT IF EXISTS ck_risks_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.settlement_adjustments') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.settlement_adjustments) > 0 THEN
    RAISE EXCEPTION '表 pm.settlement_adjustments 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.settlement_adjustments DROP CONSTRAINT IF EXISTS ck_settlement_adjustments_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.settlement_items') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.settlement_items) > 0 THEN
    RAISE EXCEPTION '表 pm.settlement_items 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.settlement_items DROP CONSTRAINT IF EXISTS ck_settlement_items_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('pm.settlements') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM pm.settlements) > 0 THEN
    RAISE EXCEPTION '表 pm.settlements 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE pm.settlements DROP CONSTRAINT IF EXISTS ck_settlements_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qa_lab_inspection_reports') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qa_lab_inspection_reports) > 0 THEN
    RAISE EXCEPTION '表 qa_lab_inspection_reports 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qa_lab_inspection_reports DROP CONSTRAINT IF EXISTS ck_qa_lab_inspection_reports_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qa_lab_instruments') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qa_lab_instruments) > 0 THEN
    RAISE EXCEPTION '表 qa_lab_instruments 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qa_lab_instruments DROP CONSTRAINT IF EXISTS ck_qa_lab_instruments_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qa_lab_processes') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qa_lab_processes) > 0 THEN
    RAISE EXCEPTION '表 qa_lab_processes 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qa_lab_processes DROP CONSTRAINT IF EXISTS ck_qa_lab_processes_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qa_lab_samples') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qa_lab_samples) > 0 THEN
    RAISE EXCEPTION '表 qa_lab_samples 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qa_lab_samples DROP CONSTRAINT IF EXISTS ck_qa_lab_samples_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qa_lab_tasks') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qa_lab_tasks) > 0 THEN
    RAISE EXCEPTION '表 qa_lab_tasks 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qa_lab_tasks DROP CONSTRAINT IF EXISTS ck_qa_lab_tasks_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qa_qms_sync_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qa_qms_sync_records) > 0 THEN
    RAISE EXCEPTION '表 qa_qms_sync_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qa_qms_sync_records DROP CONSTRAINT IF EXISTS ck_qa_qms_sync_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_alert_rules') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_alert_rules) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_alert_rules 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_alert_rules DROP CONSTRAINT IF EXISTS ck_qa_alert_rules_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_apqp_risks') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_apqp_risks) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_apqp_risks 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_apqp_risks DROP CONSTRAINT IF EXISTS ck_qa_apqp_risks_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_audit_findings') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_audit_findings) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_audit_findings 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_audit_findings DROP CONSTRAINT IF EXISTS ck_qa_audit_findings_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_audit_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_audit_plans) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_audit_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_audit_plans DROP CONSTRAINT IF EXISTS ck_qa_audit_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_corrective_action_items') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_corrective_action_items) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_corrective_action_items 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_corrective_action_items DROP CONSTRAINT IF EXISTS ck_qa_corrective_action_items_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_fmea_analyses') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_fmea_analyses) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_fmea_analyses 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_fmea_analyses DROP CONSTRAINT IF EXISTS ck_qa_fmea_analyses_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_inspection_items') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_inspection_items) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_inspection_items 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_inspection_items DROP CONSTRAINT IF EXISTS ck_qa_inspection_items_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_inspection_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_inspection_plans) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_inspection_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_inspection_plans DROP CONSTRAINT IF EXISTS ck_qa_inspection_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_qms_sync_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_qms_sync_records) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_qms_sync_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_qms_sync_records DROP CONSTRAINT IF EXISTS ck_qa_qms_sync_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_quality_inspections') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_quality_inspections) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_quality_inspections 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_quality_inspections DROP CONSTRAINT IF EXISTS ck_qa_quality_inspections_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_quality_issues') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_quality_issues) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_quality_issues 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_quality_issues DROP CONSTRAINT IF EXISTS ck_qa_quality_issues_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_sampling_plans') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_sampling_plans) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_sampling_plans 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_sampling_plans DROP CONSTRAINT IF EXISTS ck_qa_sampling_plans_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_spc_charts') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_spc_charts) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_spc_charts 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_spc_charts DROP CONSTRAINT IF EXISTS ck_qa_spc_charts_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_standard_revisions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_standard_revisions) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_standard_revisions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_standard_revisions DROP CONSTRAINT IF EXISTS ck_qa_standard_revisions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.qa_standards') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.qa_standards) > 0 THEN
    RAISE EXCEPTION '表 qms.qa_standards 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.qa_standards DROP CONSTRAINT IF EXISTS ck_qa_standards_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('qms.quality_standards') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM qms.quality_standards) > 0 THEN
    RAISE EXCEPTION '表 qms.quality_standards 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE qms.quality_standards DROP CONSTRAINT IF EXISTS ck_quality_standards_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('rs.patents') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM rs.patents) > 0 THEN
    RAISE EXCEPTION '表 rs.patents 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE rs.patents DROP CONSTRAINT IF EXISTS ck_patents_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('rs.project_milestones') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM rs.project_milestones) > 0 THEN
    RAISE EXCEPTION '表 rs.project_milestones 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE rs.project_milestones DROP CONSTRAINT IF EXISTS ck_project_milestones_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('rs.project_phases') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM rs.project_phases) > 0 THEN
    RAISE EXCEPTION '表 rs.project_phases 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE rs.project_phases DROP CONSTRAINT IF EXISTS ck_project_phases_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('rs.projects') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM rs.projects) > 0 THEN
    RAISE EXCEPTION '表 rs.projects 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE rs.projects DROP CONSTRAINT IF EXISTS ck_projects_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('rs.research_costs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM rs.research_costs) > 0 THEN
    RAISE EXCEPTION '表 rs.research_costs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE rs.research_costs DROP CONSTRAINT IF EXISTS ck_research_costs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('rs.rs_experiments') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM rs.rs_experiments) > 0 THEN
    RAISE EXCEPTION '表 rs.rs_experiments 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE rs.rs_experiments DROP CONSTRAINT IF EXISTS ck_rs_experiments_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('rs.rs_formulas') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM rs.rs_formulas) > 0 THEN
    RAISE EXCEPTION '表 rs.rs_formulas 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE rs.rs_formulas DROP CONSTRAINT IF EXISTS ck_rs_formulas_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('rs.rs_projects') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM rs.rs_projects) > 0 THEN
    RAISE EXCEPTION '表 rs.rs_projects 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE rs.rs_projects DROP CONSTRAINT IF EXISTS ck_rs_projects_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.audit_logs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.audit_logs) > 0 THEN
    RAISE EXCEPTION '表 scm.audit_logs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.audit_logs DROP CONSTRAINT IF EXISTS ck_audit_logs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.incoming_inspections') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.incoming_inspections) > 0 THEN
    RAISE EXCEPTION '表 scm.incoming_inspections 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.incoming_inspections DROP CONSTRAINT IF EXISTS ck_incoming_inspections_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.incoming_notices') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.incoming_notices) > 0 THEN
    RAISE EXCEPTION '表 scm.incoming_notices 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.incoming_notices DROP CONSTRAINT IF EXISTS ck_incoming_notices_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.mrp_suggestions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.mrp_suggestions) > 0 THEN
    RAISE EXCEPTION '表 scm.mrp_suggestions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.mrp_suggestions DROP CONSTRAINT IF EXISTS ck_mrp_suggestions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.purchase_inquiries') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.purchase_inquiries) > 0 THEN
    RAISE EXCEPTION '表 scm.purchase_inquiries 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.purchase_inquiries DROP CONSTRAINT IF EXISTS ck_purchase_inquiries_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.purchase_items') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.purchase_items) > 0 THEN
    RAISE EXCEPTION '表 scm.purchase_items 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.purchase_items DROP CONSTRAINT IF EXISTS ck_purchase_items_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.purchase_requisitions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.purchase_requisitions) > 0 THEN
    RAISE EXCEPTION '表 scm.purchase_requisitions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.purchase_requisitions DROP CONSTRAINT IF EXISTS ck_purchase_requisitions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.scm_master_data_refs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.scm_master_data_refs) > 0 THEN
    RAISE EXCEPTION '表 scm.scm_master_data_refs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.scm_master_data_refs DROP CONSTRAINT IF EXISTS ck_scm_master_data_refs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.srm_supplier_snapshots') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.srm_supplier_snapshots) > 0 THEN
    RAISE EXCEPTION '表 scm.srm_supplier_snapshots 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.srm_supplier_snapshots DROP CONSTRAINT IF EXISTS ck_srm_supplier_snapshots_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.supplier_admissions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.supplier_admissions) > 0 THEN
    RAISE EXCEPTION '表 scm.supplier_admissions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.supplier_admissions DROP CONSTRAINT IF EXISTS ck_supplier_admissions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.supplier_delivery_appointments') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.supplier_delivery_appointments) > 0 THEN
    RAISE EXCEPTION '表 scm.supplier_delivery_appointments 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.supplier_delivery_appointments DROP CONSTRAINT IF EXISTS ck_supplier_delivery_appointments_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.supplier_evaluations') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.supplier_evaluations) > 0 THEN
    RAISE EXCEPTION '表 scm.supplier_evaluations 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.supplier_evaluations DROP CONSTRAINT IF EXISTS ck_supplier_evaluations_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.supplier_products') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.supplier_products) > 0 THEN
    RAISE EXCEPTION '表 scm.supplier_products 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.supplier_products DROP CONSTRAINT IF EXISTS ck_supplier_products_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.supplier_quotes') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.supplier_quotes) > 0 THEN
    RAISE EXCEPTION '表 scm.supplier_quotes 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.supplier_quotes DROP CONSTRAINT IF EXISTS ck_supplier_quotes_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.sync_logs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.sync_logs) > 0 THEN
    RAISE EXCEPTION '表 scm.sync_logs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.sync_logs DROP CONSTRAINT IF EXISTS ck_sync_logs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.sync_record_details') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.sync_record_details) > 0 THEN
    RAISE EXCEPTION '表 scm.sync_record_details 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.sync_record_details DROP CONSTRAINT IF EXISTS ck_sync_record_details_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.sync_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.sync_records) > 0 THEN
    RAISE EXCEPTION '表 scm.sync_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.sync_records DROP CONSTRAINT IF EXISTS ck_sync_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.wms_inbound_order_snapshots') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.wms_inbound_order_snapshots) > 0 THEN
    RAISE EXCEPTION '表 scm.wms_inbound_order_snapshots 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.wms_inbound_order_snapshots DROP CONSTRAINT IF EXISTS ck_wms_inbound_order_snapshots_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.wms_outbound_order_snapshots') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.wms_outbound_order_snapshots) > 0 THEN
    RAISE EXCEPTION '表 scm.wms_outbound_order_snapshots 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.wms_outbound_order_snapshots DROP CONSTRAINT IF EXISTS ck_wms_outbound_order_snapshots_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('scm.wms_replenishment_suggestion_snapshots') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM scm.wms_replenishment_suggestion_snapshots) > 0 THEN
    RAISE EXCEPTION '表 scm.wms_replenishment_suggestion_snapshots 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE scm.wms_replenishment_suggestion_snapshots DROP CONSTRAINT IF EXISTS ck_wms_replenishment_suggestion_snapshots_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('srm.audit_logs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM srm.audit_logs) > 0 THEN
    RAISE EXCEPTION '表 srm.audit_logs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE srm.audit_logs DROP CONSTRAINT IF EXISTS ck_audit_logs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('srm.bid_requests') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM srm.bid_requests) > 0 THEN
    RAISE EXCEPTION '表 srm.bid_requests 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE srm.bid_requests DROP CONSTRAINT IF EXISTS ck_bid_requests_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('srm.biddings') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM srm.biddings) > 0 THEN
    RAISE EXCEPTION '表 srm.biddings 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE srm.biddings DROP CONSTRAINT IF EXISTS ck_biddings_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('srm.bids') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM srm.bids) > 0 THEN
    RAISE EXCEPTION '表 srm.bids 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE srm.bids DROP CONSTRAINT IF EXISTS ck_bids_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('srm.purchase_orders') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM srm.purchase_orders) > 0 THEN
    RAISE EXCEPTION '表 srm.purchase_orders 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE srm.purchase_orders DROP CONSTRAINT IF EXISTS ck_purchase_orders_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('srm.quotations') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM srm.quotations) > 0 THEN
    RAISE EXCEPTION '表 srm.quotations 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE srm.quotations DROP CONSTRAINT IF EXISTS ck_quotations_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('srm.scm_supplier_snapshots') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM srm.scm_supplier_snapshots) > 0 THEN
    RAISE EXCEPTION '表 srm.scm_supplier_snapshots 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE srm.scm_supplier_snapshots DROP CONSTRAINT IF EXISTS ck_scm_supplier_snapshots_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('srm.supplier_contracts') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM srm.supplier_contracts) > 0 THEN
    RAISE EXCEPTION '表 srm.supplier_contracts 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE srm.supplier_contracts DROP CONSTRAINT IF EXISTS ck_supplier_contracts_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('srm.supplier_evaluations') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM srm.supplier_evaluations) > 0 THEN
    RAISE EXCEPTION '表 srm.supplier_evaluations 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE srm.supplier_evaluations DROP CONSTRAINT IF EXISTS ck_supplier_evaluations_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('srm.supplier_products') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM srm.supplier_products) > 0 THEN
    RAISE EXCEPTION '表 srm.supplier_products 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE srm.supplier_products DROP CONSTRAINT IF EXISTS ck_supplier_products_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('srm.tender_awards') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM srm.tender_awards) > 0 THEN
    RAISE EXCEPTION '表 srm.tender_awards 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE srm.tender_awards DROP CONSTRAINT IF EXISTS ck_tender_awards_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('srm.tender_bids') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM srm.tender_bids) > 0 THEN
    RAISE EXCEPTION '表 srm.tender_bids 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE srm.tender_bids DROP CONSTRAINT IF EXISTS ck_tender_bids_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('srm.tenders') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM srm.tenders) > 0 THEN
    RAISE EXCEPTION '表 srm.tenders 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE srm.tenders DROP CONSTRAINT IF EXISTS ck_tenders_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('subscriptions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM subscriptions) > 0 THEN
    RAISE EXCEPTION '表 subscriptions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE subscriptions DROP CONSTRAINT IF EXISTS ck_subscriptions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('tms.tms_routes') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM tms.tms_routes) > 0 THEN
    RAISE EXCEPTION '表 tms.tms_routes 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE tms.tms_routes DROP CONSTRAINT IF EXISTS ck_tms_routes_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('tms.tms_shipments') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM tms.tms_shipments) > 0 THEN
    RAISE EXCEPTION '表 tms.tms_shipments 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE tms.tms_shipments DROP CONSTRAINT IF EXISTS ck_tms_shipments_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.alerts') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.alerts) > 0 THEN
    RAISE EXCEPTION '表 wms.alerts 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.alerts DROP CONSTRAINT IF EXISTS ck_alerts_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.audit_logs') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.audit_logs) > 0 THEN
    RAISE EXCEPTION '表 wms.audit_logs 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.audit_logs DROP CONSTRAINT IF EXISTS ck_audit_logs_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.batches') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.batches) > 0 THEN
    RAISE EXCEPTION '表 wms.batches 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.batches DROP CONSTRAINT IF EXISTS ck_batches_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.inbound_orders') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.inbound_orders) > 0 THEN
    RAISE EXCEPTION '表 wms.inbound_orders 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.inbound_orders DROP CONSTRAINT IF EXISTS ck_inbound_orders_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.inventory_alert_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.inventory_alert_records) > 0 THEN
    RAISE EXCEPTION '表 wms.inventory_alert_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.inventory_alert_records DROP CONSTRAINT IF EXISTS ck_inventory_alert_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.inventory_movements') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.inventory_movements) > 0 THEN
    RAISE EXCEPTION '表 wms.inventory_movements 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.inventory_movements DROP CONSTRAINT IF EXISTS ck_inventory_movements_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.labor_shifts') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.labor_shifts) > 0 THEN
    RAISE EXCEPTION '表 wms.labor_shifts 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.labor_shifts DROP CONSTRAINT IF EXISTS ck_labor_shifts_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.locations') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.locations) > 0 THEN
    RAISE EXCEPTION '表 wms.locations 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.locations DROP CONSTRAINT IF EXISTS ck_locations_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.outbound_orders') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.outbound_orders) > 0 THEN
    RAISE EXCEPTION '表 wms.outbound_orders 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.outbound_orders DROP CONSTRAINT IF EXISTS ck_outbound_orders_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.replenishment_order_items') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.replenishment_order_items) > 0 THEN
    RAISE EXCEPTION '表 wms.replenishment_order_items 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.replenishment_order_items DROP CONSTRAINT IF EXISTS ck_replenishment_order_items_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.replenishment_orders') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.replenishment_orders) > 0 THEN
    RAISE EXCEPTION '表 wms.replenishment_orders 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.replenishment_orders DROP CONSTRAINT IF EXISTS ck_replenishment_orders_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.replenishment_suggestions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.replenishment_suggestions) > 0 THEN
    RAISE EXCEPTION '表 wms.replenishment_suggestions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.replenishment_suggestions DROP CONSTRAINT IF EXISTS ck_replenishment_suggestions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.serial_numbers') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.serial_numbers) > 0 THEN
    RAISE EXCEPTION '表 wms.serial_numbers 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.serial_numbers DROP CONSTRAINT IF EXISTS ck_serial_numbers_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.slotting_suggestions') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.slotting_suggestions) > 0 THEN
    RAISE EXCEPTION '表 wms.slotting_suggestions 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.slotting_suggestions DROP CONSTRAINT IF EXISTS ck_slotting_suggestions_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.stock_take_items') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.stock_take_items) > 0 THEN
    RAISE EXCEPTION '表 wms.stock_take_items 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.stock_take_items DROP CONSTRAINT IF EXISTS ck_stock_take_items_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.stock_takes') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.stock_takes) > 0 THEN
    RAISE EXCEPTION '表 wms.stock_takes 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.stock_takes DROP CONSTRAINT IF EXISTS ck_stock_takes_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.sync_record_details') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.sync_record_details) > 0 THEN
    RAISE EXCEPTION '表 wms.sync_record_details 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.sync_record_details DROP CONSTRAINT IF EXISTS ck_sync_record_details_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.sync_records') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.sync_records) > 0 THEN
    RAISE EXCEPTION '表 wms.sync_records 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.sync_records DROP CONSTRAINT IF EXISTS ck_sync_records_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.transfer_order_items') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.transfer_order_items) > 0 THEN
    RAISE EXCEPTION '表 wms.transfer_order_items 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.transfer_order_items DROP CONSTRAINT IF EXISTS ck_transfer_order_items_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.transfer_orders') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.transfer_orders) > 0 THEN
    RAISE EXCEPTION '表 wms.transfer_orders 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.transfer_orders DROP CONSTRAINT IF EXISTS ck_transfer_orders_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.warehouses') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.warehouses) > 0 THEN
    RAISE EXCEPTION '表 wms.warehouses 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.warehouses DROP CONSTRAINT IF EXISTS ck_warehouses_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.wave_pick_items') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.wave_pick_items) > 0 THEN
    RAISE EXCEPTION '表 wms.wave_pick_items 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.wave_pick_items DROP CONSTRAINT IF EXISTS ck_wave_pick_items_status_sc;
END $$;

DO $$
BEGIN
  IF to_regclass('wms.wave_picks') IS NULL THEN RETURN; END IF;
  IF (SELECT count(*) FROM wms.wave_picks) > 0 THEN
    RAISE EXCEPTION '表 wms.wave_picks 已非空（borrowed 约束可能已在拦截真实数据），拒绝自动撤回，需人工核词表';
  END IF;
  ALTER TABLE wms.wave_picks DROP CONSTRAINT IF EXISTS ck_wave_picks_status_sc;
END $$;
