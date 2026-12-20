-- 数据层硬化（事务段）：updated_at 触发器 / CHECK VALIDATE / 金额 numeric(18,4) / tenant_id 默认值清零 / 审计表租户策略
-- 生成来源：database/hardening/2026-12-15/10_tx.sql（勿手改，改生成器后重跑）
-- 幂等：IF NOT EXISTS / DROP ... IF EXISTS / VALIDATE 幂等，可安全重放

-- 自动生成，勿手改。来源：database/hardening/2026-12-15/gen.sql
-- 事务段：约束/触发器/类型/默认值/策略。整段原子，失败即回滚。
SET lock_timeout = '3s';
SET statement_timeout = '0';

-- ---------- 1. updated_at 统一触发器 ----------
CREATE OR REPLACE FUNCTION public.fn_set_updated_at() RETURNS trigger
LANGUAGE plpgsql AS $fn$
BEGIN
  IF NEW.updated_at IS NOT DISTINCT FROM OLD.updated_at THEN
    NEW.updated_at := now();
  END IF;
  RETURN NEW;
END
$fn$;

DROP TRIGGER IF EXISTS trg_ai_models_updated_at ON ai.ai_models;
CREATE TRIGGER trg_ai_models_updated_at BEFORE UPDATE ON ai.ai_models
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_ai_prompt_templates_updated_at ON ai.ai_prompt_templates;
CREATE TRIGGER trg_ai_prompt_templates_updated_at BEFORE UPDATE ON ai.ai_prompt_templates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_ai_settings_updated_at ON ai.ai_settings;
CREATE TRIGGER trg_ai_settings_updated_at BEFORE UPDATE ON ai.ai_settings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_ai_training_samples_updated_at ON ai.ai_training_samples;
CREATE TRIGGER trg_ai_training_samples_updated_at BEFORE UPDATE ON ai.ai_training_samples
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_user_profiles_updated_at ON ai.user_profiles;
CREATE TRIGGER trg_user_profiles_updated_at BEFORE UPDATE ON ai.user_profiles
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_report_execution_records_updated_at ON analytics.report_execution_records;
CREATE TRIGGER trg_report_execution_records_updated_at BEFORE UPDATE ON analytics.report_execution_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_analytics_chart_annotations_updated_at ON bi.analytics_chart_annotations;
CREATE TRIGGER trg_analytics_chart_annotations_updated_at BEFORE UPDATE ON bi.analytics_chart_annotations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_analytics_comparison_analyses_updated_at ON bi.analytics_comparison_analyses;
CREATE TRIGGER trg_analytics_comparison_analyses_updated_at BEFORE UPDATE ON bi.analytics_comparison_analyses
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_analytics_dashboard_templates_updated_at ON bi.analytics_dashboard_templates;
CREATE TRIGGER trg_analytics_dashboard_templates_updated_at BEFORE UPDATE ON bi.analytics_dashboard_templates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_analytics_dashboards_updated_at ON bi.analytics_dashboards;
CREATE TRIGGER trg_analytics_dashboards_updated_at BEFORE UPDATE ON bi.analytics_dashboards
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_analytics_datasets_updated_at ON bi.analytics_datasets;
CREATE TRIGGER trg_analytics_datasets_updated_at BEFORE UPDATE ON bi.analytics_datasets
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_analytics_datasources_updated_at ON bi.analytics_datasources;
CREATE TRIGGER trg_analytics_datasources_updated_at BEFORE UPDATE ON bi.analytics_datasources
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_analytics_drilldown_paths_updated_at ON bi.analytics_drilldown_paths;
CREATE TRIGGER trg_analytics_drilldown_paths_updated_at BEFORE UPDATE ON bi.analytics_drilldown_paths
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_analytics_row_level_permissions_updated_at ON bi.analytics_row_level_permissions;
CREATE TRIGGER trg_analytics_row_level_permissions_updated_at BEFORE UPDATE ON bi.analytics_row_level_permissions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_analytics_self_service_reports_updated_at ON bi.analytics_self_service_reports;
CREATE TRIGGER trg_analytics_self_service_reports_updated_at BEFORE UPDATE ON bi.analytics_self_service_reports
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_analytics_sync_records_updated_at ON bi.analytics_sync_records;
CREATE TRIGGER trg_analytics_sync_records_updated_at BEFORE UPDATE ON bi.analytics_sync_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_analytics_widgets_updated_at ON bi.analytics_widgets;
CREATE TRIGGER trg_analytics_widgets_updated_at BEFORE UPDATE ON bi.analytics_widgets
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_report_schedules_updated_at ON bi.report_schedules;
CREATE TRIGGER trg_report_schedules_updated_at BEFORE UPDATE ON bi.report_schedules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_report_templates_updated_at ON bi.report_templates;
CREATE TRIGGER trg_report_templates_updated_at BEFORE UPDATE ON bi.report_templates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_reports_updated_at ON bi.reports;
CREATE TRIGGER trg_reports_updated_at BEFORE UPDATE ON bi.reports
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_notification_deliveries_updated_at ON communication.core_notification_deliveries;
CREATE TRIGGER trg_core_notification_deliveries_updated_at BEFORE UPDATE ON communication.core_notification_deliveries
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_notification_preferences_updated_at ON communication.core_notification_preferences;
CREATE TRIGGER trg_core_notification_preferences_updated_at BEFORE UPDATE ON communication.core_notification_preferences
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_notification_subscriptions_updated_at ON communication.core_notification_subscriptions;
CREATE TRIGGER trg_core_notification_subscriptions_updated_at BEFORE UPDATE ON communication.core_notification_subscriptions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_im_contact_groups_updated_at ON communication.im_contact_groups;
CREATE TRIGGER trg_im_contact_groups_updated_at BEFORE UPDATE ON communication.im_contact_groups
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_im_friend_requests_updated_at ON communication.im_friend_requests;
CREATE TRIGGER trg_im_friend_requests_updated_at BEFORE UPDATE ON communication.im_friend_requests
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_im_friends_updated_at ON communication.im_friends;
CREATE TRIGGER trg_im_friends_updated_at BEFORE UPDATE ON communication.im_friends
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_im_messages_updated_at ON communication.im_messages;
CREATE TRIGGER trg_im_messages_updated_at BEFORE UPDATE ON communication.im_messages
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_im_rooms_updated_at ON communication.im_rooms;
CREATE TRIGGER trg_im_rooms_updated_at BEFORE UPDATE ON communication.im_rooms
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_notification_channels_updated_at ON communication.notification_channels;
CREATE TRIGGER trg_notification_channels_updated_at BEFORE UPDATE ON communication.notification_channels
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_ai_conversations_updated_at ON core.ai_conversations;
CREATE TRIGGER trg_ai_conversations_updated_at BEFORE UPDATE ON core.ai_conversations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_ai_faqs_updated_at ON core.ai_faqs;
CREATE TRIGGER trg_ai_faqs_updated_at BEFORE UPDATE ON core.ai_faqs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_plugin_navigation_updated_at ON core.core_plugin_navigation;
CREATE TRIGGER trg_core_plugin_navigation_updated_at BEFORE UPDATE ON core.core_plugin_navigation
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_plugin_reviews_updated_at ON core.core_plugin_reviews;
CREATE TRIGGER trg_core_plugin_reviews_updated_at BEFORE UPDATE ON core.core_plugin_reviews
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_plugins_updated_at ON core.core_plugins;
CREATE TRIGGER trg_core_plugins_updated_at BEFORE UPDATE ON core.core_plugins
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_user_preferences_updated_at ON core.user_preferences;
CREATE TRIGGER trg_user_preferences_updated_at BEFORE UPDATE ON core.user_preferences
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_billing_records_updated_at ON crm.billing_records;
CREATE TRIGGER trg_billing_records_updated_at BEFORE UPDATE ON crm.billing_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_contacts_updated_at ON crm.contacts;
CREATE TRIGGER trg_contacts_updated_at BEFORE UPDATE ON crm.contacts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_contracts_updated_at ON crm.contracts;
CREATE TRIGGER trg_contracts_updated_at BEFORE UPDATE ON crm.contracts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_crm_master_data_refs_updated_at ON crm.crm_master_data_refs;
CREATE TRIGGER trg_crm_master_data_refs_updated_at BEFORE UPDATE ON crm.crm_master_data_refs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_customer_finance_updated_at ON crm.customer_finance;
CREATE TRIGGER trg_customer_finance_updated_at BEFORE UPDATE ON crm.customer_finance
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_customer_orders_updated_at ON crm.customer_orders;
CREATE TRIGGER trg_customer_orders_updated_at BEFORE UPDATE ON crm.customer_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_customer_scores_updated_at ON crm.customer_scores;
CREATE TRIGGER trg_customer_scores_updated_at BEFORE UPDATE ON crm.customer_scores
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_customer_segments_updated_at ON crm.customer_segments;
CREATE TRIGGER trg_customer_segments_updated_at BEFORE UPDATE ON crm.customer_segments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_customers_updated_at ON crm.customers;
CREATE TRIGGER trg_customers_updated_at BEFORE UPDATE ON crm.customers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_interactions_updated_at ON crm.interactions;
CREATE TRIGGER trg_interactions_updated_at BEFORE UPDATE ON crm.interactions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_opportunities_updated_at ON crm.opportunities;
CREATE TRIGGER trg_opportunities_updated_at BEFORE UPDATE ON crm.opportunities
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_returns_updated_at ON crm.returns;
CREATE TRIGGER trg_returns_updated_at BEFORE UPDATE ON crm.returns
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_rfm_results_updated_at ON crm.rfm_results;
CREATE TRIGGER trg_rfm_results_updated_at BEFORE UPDATE ON crm.rfm_results
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_sales_forecasts_updated_at ON crm.sales_forecasts;
CREATE TRIGGER trg_sales_forecasts_updated_at BEFORE UPDATE ON crm.sales_forecasts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_sales_orders_updated_at ON crm.sales_orders;
CREATE TRIGGER trg_sales_orders_updated_at BEFORE UPDATE ON crm.sales_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_tags_updated_at ON crm.tags;
CREATE TRIGGER trg_tags_updated_at BEFORE UPDATE ON crm.tags
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_hazard_control_measures_updated_at ON ehs.hazard_control_measures;
CREATE TRIGGER trg_hazard_control_measures_updated_at BEFORE UPDATE ON ehs.hazard_control_measures
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_hazard_risk_assessments_updated_at ON ehs.hazard_risk_assessments;
CREATE TRIGGER trg_hazard_risk_assessments_updated_at BEFORE UPDATE ON ehs.hazard_risk_assessments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_health_records_updated_at ON ehs.health_records;
CREATE TRIGGER trg_health_records_updated_at BEFORE UPDATE ON ehs.health_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_accidents_updated_at ON ehs.qa_ehs_accidents;
CREATE TRIGGER trg_qa_ehs_accidents_updated_at BEFORE UPDATE ON ehs.qa_ehs_accidents
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_alerts_updated_at ON ehs.qa_ehs_alerts;
CREATE TRIGGER trg_qa_ehs_alerts_updated_at BEFORE UPDATE ON ehs.qa_ehs_alerts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_compliance_evaluations_updated_at ON ehs.qa_ehs_compliance_evaluations;
CREATE TRIGGER trg_qa_ehs_compliance_evaluations_updated_at BEFORE UPDATE ON ehs.qa_ehs_compliance_evaluations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_contraindications_updated_at ON ehs.qa_ehs_contraindications;
CREATE TRIGGER trg_qa_ehs_contraindications_updated_at BEFORE UPDATE ON ehs.qa_ehs_contraindications
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_detection_records_updated_at ON ehs.qa_ehs_detection_records;
CREATE TRIGGER trg_qa_ehs_detection_records_updated_at BEFORE UPDATE ON ehs.qa_ehs_detection_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_discharge_permits_updated_at ON ehs.qa_ehs_discharge_permits;
CREATE TRIGGER trg_qa_ehs_discharge_permits_updated_at BEFORE UPDATE ON ehs.qa_ehs_discharge_permits
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_disease_cases_updated_at ON ehs.qa_ehs_disease_cases;
CREATE TRIGGER trg_qa_ehs_disease_cases_updated_at BEFORE UPDATE ON ehs.qa_ehs_disease_cases
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_drill_plans_updated_at ON ehs.qa_ehs_drill_plans;
CREATE TRIGGER trg_qa_ehs_drill_plans_updated_at BEFORE UPDATE ON ehs.qa_ehs_drill_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_drill_problems_updated_at ON ehs.qa_ehs_drill_problems;
CREATE TRIGGER trg_qa_ehs_drill_problems_updated_at BEFORE UPDATE ON ehs.qa_ehs_drill_problems
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_drill_records_updated_at ON ehs.qa_ehs_drill_records;
CREATE TRIGGER trg_qa_ehs_drill_records_updated_at BEFORE UPDATE ON ehs.qa_ehs_drill_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_emergency_plans_updated_at ON ehs.qa_ehs_emergency_plans;
CREATE TRIGGER trg_qa_ehs_emergency_plans_updated_at BEFORE UPDATE ON ehs.qa_ehs_emergency_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_employees_updated_at ON ehs.qa_ehs_employees;
CREATE TRIGGER trg_qa_ehs_employees_updated_at BEFORE UPDATE ON ehs.qa_ehs_employees
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_env_monitor_records_updated_at ON ehs.qa_ehs_env_monitor_records;
CREATE TRIGGER trg_qa_ehs_env_monitor_records_updated_at BEFORE UPDATE ON ehs.qa_ehs_env_monitor_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_env_monitor_types_updated_at ON ehs.qa_ehs_env_monitor_types;
CREATE TRIGGER trg_qa_ehs_env_monitor_types_updated_at BEFORE UPDATE ON ehs.qa_ehs_env_monitor_types
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_env_regulation_categories_updated_at ON ehs.qa_ehs_env_regulation_categories;
CREATE TRIGGER trg_qa_ehs_env_regulation_categories_updated_at BEFORE UPDATE ON ehs.qa_ehs_env_regulation_categories
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_environment_incidents_updated_at ON ehs.qa_ehs_environment_incidents;
CREATE TRIGGER trg_qa_ehs_environment_incidents_updated_at BEFORE UPDATE ON ehs.qa_ehs_environment_incidents
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_environment_monitors_updated_at ON ehs.qa_ehs_environment_monitors;
CREATE TRIGGER trg_qa_ehs_environment_monitors_updated_at BEFORE UPDATE ON ehs.qa_ehs_environment_monitors
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_environmental_regulations_updated_at ON ehs.qa_ehs_environmental_regulations;
CREATE TRIGGER trg_qa_ehs_environmental_regulations_updated_at BEFORE UPDATE ON ehs.qa_ehs_environmental_regulations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_hazard_factors_updated_at ON ehs.qa_ehs_hazard_factors;
CREATE TRIGGER trg_qa_ehs_hazard_factors_updated_at BEFORE UPDATE ON ehs.qa_ehs_hazard_factors
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_hazard_rectifications_updated_at ON ehs.qa_ehs_hazard_rectifications;
CREATE TRIGGER trg_qa_ehs_hazard_rectifications_updated_at BEFORE UPDATE ON ehs.qa_ehs_hazard_rectifications
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_hazardous_materials_updated_at ON ehs.qa_ehs_hazardous_materials;
CREATE TRIGGER trg_qa_ehs_hazardous_materials_updated_at BEFORE UPDATE ON ehs.qa_ehs_hazardous_materials
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_hazards_updated_at ON ehs.qa_ehs_hazards;
CREATE TRIGGER trg_qa_ehs_hazards_updated_at BEFORE UPDATE ON ehs.qa_ehs_hazards
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_health_abnormalities_updated_at ON ehs.qa_ehs_health_abnormalities;
CREATE TRIGGER trg_qa_ehs_health_abnormalities_updated_at BEFORE UPDATE ON ehs.qa_ehs_health_abnormalities
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_health_exam_plans_updated_at ON ehs.qa_ehs_health_exam_plans;
CREATE TRIGGER trg_qa_ehs_health_exam_plans_updated_at BEFORE UPDATE ON ehs.qa_ehs_health_exam_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_health_exam_records_updated_at ON ehs.qa_ehs_health_exam_records;
CREATE TRIGGER trg_qa_ehs_health_exam_records_updated_at BEFORE UPDATE ON ehs.qa_ehs_health_exam_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_incident_actions_updated_at ON ehs.qa_ehs_incident_actions;
CREATE TRIGGER trg_qa_ehs_incident_actions_updated_at BEFORE UPDATE ON ehs.qa_ehs_incident_actions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_inspection_items_updated_at ON ehs.qa_ehs_inspection_items;
CREATE TRIGGER trg_qa_ehs_inspection_items_updated_at BEFORE UPDATE ON ehs.qa_ehs_inspection_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_inspection_plans_updated_at ON ehs.qa_ehs_inspection_plans;
CREATE TRIGGER trg_qa_ehs_inspection_plans_updated_at BEFORE UPDATE ON ehs.qa_ehs_inspection_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_inspection_records_updated_at ON ehs.qa_ehs_inspection_records;
CREATE TRIGGER trg_qa_ehs_inspection_records_updated_at BEFORE UPDATE ON ehs.qa_ehs_inspection_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_investigations_updated_at ON ehs.qa_ehs_investigations;
CREATE TRIGGER trg_qa_ehs_investigations_updated_at BEFORE UPDATE ON ehs.qa_ehs_investigations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_material_categories_updated_at ON ehs.qa_ehs_material_categories;
CREATE TRIGGER trg_qa_ehs_material_categories_updated_at BEFORE UPDATE ON ehs.qa_ehs_material_categories
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_msds_updated_at ON ehs.qa_ehs_msds;
CREATE TRIGGER trg_qa_ehs_msds_updated_at BEFORE UPDATE ON ehs.qa_ehs_msds
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_plan_categories_updated_at ON ehs.qa_ehs_plan_categories;
CREATE TRIGGER trg_qa_ehs_plan_categories_updated_at BEFORE UPDATE ON ehs.qa_ehs_plan_categories
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_protection_measures_updated_at ON ehs.qa_ehs_protection_measures;
CREATE TRIGGER trg_qa_ehs_protection_measures_updated_at BEFORE UPDATE ON ehs.qa_ehs_protection_measures
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_risk_controls_updated_at ON ehs.qa_ehs_risk_controls;
CREATE TRIGGER trg_qa_ehs_risk_controls_updated_at BEFORE UPDATE ON ehs.qa_ehs_risk_controls
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_risks_updated_at ON ehs.qa_ehs_risks;
CREATE TRIGGER trg_qa_ehs_risks_updated_at BEFORE UPDATE ON ehs.qa_ehs_risks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_sync_record_details_updated_at ON ehs.qa_ehs_sync_record_details;
CREATE TRIGGER trg_qa_ehs_sync_record_details_updated_at BEFORE UPDATE ON ehs.qa_ehs_sync_record_details
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_sync_records_updated_at ON ehs.qa_ehs_sync_records;
CREATE TRIGGER trg_qa_ehs_sync_records_updated_at BEFORE UPDATE ON ehs.qa_ehs_sync_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_training_certificates_updated_at ON ehs.qa_ehs_training_certificates;
CREATE TRIGGER trg_qa_ehs_training_certificates_updated_at BEFORE UPDATE ON ehs.qa_ehs_training_certificates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_trainings_updated_at ON ehs.qa_ehs_trainings;
CREATE TRIGGER trg_qa_ehs_trainings_updated_at BEFORE UPDATE ON ehs.qa_ehs_trainings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_treatment_actions_updated_at ON ehs.qa_ehs_treatment_actions;
CREATE TRIGGER trg_qa_ehs_treatment_actions_updated_at BEFORE UPDATE ON ehs.qa_ehs_treatment_actions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_ehs_treatments_updated_at ON ehs.qa_ehs_treatments;
CREATE TRIGGER trg_qa_ehs_treatments_updated_at BEFORE UPDATE ON ehs.qa_ehs_treatments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_safety_checks_updated_at ON ehs.safety_checks;
CREATE TRIGGER trg_safety_checks_updated_at BEFORE UPDATE ON ehs.safety_checks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_safety_hazards_updated_at ON ehs.safety_hazards;
CREATE TRIGGER trg_safety_hazards_updated_at BEFORE UPDATE ON ehs.safety_hazards
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_training_programs_updated_at ON ehs.training_programs;
CREATE TRIGGER trg_training_programs_updated_at BEFORE UPDATE ON ehs.training_programs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_training_records_updated_at ON ehs.training_records;
CREATE TRIGGER trg_training_records_updated_at BEFORE UPDATE ON ehs.training_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_account_balances_updated_at ON erp.account_balances;
CREATE TRIGGER trg_account_balances_updated_at BEFORE UPDATE ON erp.account_balances
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_addressbook_groups_updated_at ON erp.addressbook_groups;
CREATE TRIGGER trg_addressbook_groups_updated_at BEFORE UPDATE ON erp.addressbook_groups
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_addressbook_tags_updated_at ON erp.addressbook_tags;
CREATE TRIGGER trg_addressbook_tags_updated_at BEFORE UPDATE ON erp.addressbook_tags
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_announcements_updated_at ON erp.announcements;
CREATE TRIGGER trg_announcements_updated_at BEFORE UPDATE ON erp.announcements
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_asset_categories_updated_at ON erp.asset_categories;
CREATE TRIGGER trg_asset_categories_updated_at BEFORE UPDATE ON erp.asset_categories
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_assets_updated_at ON erp.assets;
CREATE TRIGGER trg_assets_updated_at BEFORE UPDATE ON erp.assets
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_bank_accounts_updated_at ON erp.bank_accounts;
CREATE TRIGGER trg_bank_accounts_updated_at BEFORE UPDATE ON erp.bank_accounts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_company_relations_updated_at ON erp.company_relations;
CREATE TRIGGER trg_company_relations_updated_at BEFORE UPDATE ON erp.company_relations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_consolidation_account_mapping_updated_at ON erp.consolidation_account_mapping;
CREATE TRIGGER trg_consolidation_account_mapping_updated_at BEFORE UPDATE ON erp.consolidation_account_mapping
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_consolidation_reports_updated_at ON erp.consolidation_reports;
CREATE TRIGGER trg_consolidation_reports_updated_at BEFORE UPDATE ON erp.consolidation_reports
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_consolidation_scopes_updated_at ON erp.consolidation_scopes;
CREATE TRIGGER trg_consolidation_scopes_updated_at BEFORE UPDATE ON erp.consolidation_scopes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_customers_updated_at ON erp.customers;
CREATE TRIGGER trg_customers_updated_at BEFORE UPDATE ON erp.customers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_dict_types_updated_at ON erp.dict_types;
CREATE TRIGGER trg_dict_types_updated_at BEFORE UPDATE ON erp.dict_types
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_documents_updated_at ON erp.documents;
CREATE TRIGGER trg_documents_updated_at BEFORE UPDATE ON erp.documents
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_elimination_rules_updated_at ON erp.elimination_rules;
CREATE TRIGGER trg_elimination_rules_updated_at BEFORE UPDATE ON erp.elimination_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_erp_master_data_quality_rules_updated_at ON erp.erp_master_data_quality_rules;
CREATE TRIGGER trg_erp_master_data_quality_rules_updated_at BEFORE UPDATE ON erp.erp_master_data_quality_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_erp_master_data_refs_updated_at ON erp.erp_master_data_refs;
CREATE TRIGGER trg_erp_master_data_refs_updated_at BEFORE UPDATE ON erp.erp_master_data_refs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_erp_production_orders_updated_at ON erp.erp_production_orders;
CREATE TRIGGER trg_erp_production_orders_updated_at BEFORE UPDATE ON erp.erp_production_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_fin_reconciliations_updated_at ON erp.fin_reconciliations;
CREATE TRIGGER trg_fin_reconciliations_updated_at BEFORE UPDATE ON erp.fin_reconciliations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_financial_vouchers_updated_at ON erp.financial_vouchers;
CREATE TRIGGER trg_financial_vouchers_updated_at BEFORE UPDATE ON erp.financial_vouchers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_fixed_assets_updated_at ON erp.fixed_assets;
CREATE TRIGGER trg_fixed_assets_updated_at BEFORE UPDATE ON erp.fixed_assets
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_inventory_updated_at ON erp.inventory;
CREATE TRIGGER trg_inventory_updated_at BEFORE UPDATE ON erp.inventory
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_leave_requests_updated_at ON erp.leave_requests;
CREATE TRIGGER trg_leave_requests_updated_at BEFORE UPDATE ON erp.leave_requests
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_materials_updated_at ON erp.materials;
CREATE TRIGGER trg_materials_updated_at BEFORE UPDATE ON erp.materials
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_meeting_bookings_updated_at ON erp.meeting_bookings;
CREATE TRIGGER trg_meeting_bookings_updated_at BEFORE UPDATE ON erp.meeting_bookings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_meeting_rooms_updated_at ON erp.meeting_rooms;
CREATE TRIGGER trg_meeting_rooms_updated_at BEFORE UPDATE ON erp.meeting_rooms
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_office_supplies_updated_at ON erp.office_supplies;
CREATE TRIGGER trg_office_supplies_updated_at BEFORE UPDATE ON erp.office_supplies
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_payables_updated_at ON erp.payables;
CREATE TRIGGER trg_payables_updated_at BEFORE UPDATE ON erp.payables
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_purchase_orders_updated_at ON erp.purchase_orders;
CREATE TRIGGER trg_purchase_orders_updated_at BEFORE UPDATE ON erp.purchase_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_receivables_updated_at ON erp.receivables;
CREATE TRIGGER trg_receivables_updated_at BEFORE UPDATE ON erp.receivables
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_sales_order_items_updated_at ON erp.sales_order_items;
CREATE TRIGGER trg_sales_order_items_updated_at BEFORE UPDATE ON erp.sales_order_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_sales_orders_updated_at ON erp.sales_orders;
CREATE TRIGGER trg_sales_orders_updated_at BEFORE UPDATE ON erp.sales_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_suppliers_updated_at ON erp.suppliers;
CREATE TRIGGER trg_suppliers_updated_at BEFORE UPDATE ON erp.suppliers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_vehicle_requests_updated_at ON erp.vehicle_requests;
CREATE TRIGGER trg_vehicle_requests_updated_at BEFORE UPDATE ON erp.vehicle_requests
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_vehicles_updated_at ON erp.vehicles;
CREATE TRIGGER trg_vehicles_updated_at BEFORE UPDATE ON erp.vehicles
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_voucher_items_updated_at ON erp.voucher_items;
CREATE TRIGGER trg_voucher_items_updated_at BEFORE UPDATE ON erp.voucher_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_accounting_subjects_updated_at ON finance.accounting_subjects;
CREATE TRIGGER trg_accounting_subjects_updated_at BEFORE UPDATE ON finance.accounting_subjects
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_budgets_updated_at ON finance.budgets;
CREATE TRIGGER trg_budgets_updated_at BEFORE UPDATE ON finance.budgets
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_accounts_updated_at ON finance.core_finance_accounts;
CREATE TRIGGER trg_core_finance_accounts_updated_at BEFORE UPDATE ON finance.core_finance_accounts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_approval_nodes_updated_at ON finance.core_finance_approval_nodes;
CREATE TRIGGER trg_core_finance_approval_nodes_updated_at BEFORE UPDATE ON finance.core_finance_approval_nodes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_approval_workflows_updated_at ON finance.core_finance_approval_workflows;
CREATE TRIGGER trg_core_finance_approval_workflows_updated_at BEFORE UPDATE ON finance.core_finance_approval_workflows
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_aux_accounts_updated_at ON finance.core_finance_aux_accounts;
CREATE TRIGGER trg_core_finance_aux_accounts_updated_at BEFORE UPDATE ON finance.core_finance_aux_accounts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_aux_balances_updated_at ON finance.core_finance_aux_balances;
CREATE TRIGGER trg_core_finance_aux_balances_updated_at BEFORE UPDATE ON finance.core_finance_aux_balances
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_currencies_updated_at ON finance.core_finance_currencies;
CREATE TRIGGER trg_core_finance_currencies_updated_at BEFORE UPDATE ON finance.core_finance_currencies
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_payment_approval_config_updated_at ON finance.core_finance_payment_approval_config;
CREATE TRIGGER trg_core_finance_payment_approval_config_updated_at BEFORE UPDATE ON finance.core_finance_payment_approval_config
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_payment_workflow_updated_at ON finance.core_finance_payment_workflow;
CREATE TRIGGER trg_core_finance_payment_workflow_updated_at BEFORE UPDATE ON finance.core_finance_payment_workflow
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_payments_updated_at ON finance.core_finance_payments;
CREATE TRIGGER trg_core_finance_payments_updated_at BEFORE UPDATE ON finance.core_finance_payments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_periods_updated_at ON finance.core_finance_periods;
CREATE TRIGGER trg_core_finance_periods_updated_at BEFORE UPDATE ON finance.core_finance_periods
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_reconciliation_items_updated_at ON finance.core_finance_reconciliation_items;
CREATE TRIGGER trg_core_finance_reconciliation_items_updated_at BEFORE UPDATE ON finance.core_finance_reconciliation_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_reconciliation_sessions_updated_at ON finance.core_finance_reconciliation_sessions;
CREATE TRIGGER trg_core_finance_reconciliation_sessions_updated_at BEFORE UPDATE ON finance.core_finance_reconciliation_sessions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_report_line_map_updated_at ON finance.core_finance_report_line_map;
CREATE TRIGGER trg_core_finance_report_line_map_updated_at BEFORE UPDATE ON finance.core_finance_report_line_map
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_vouchers_updated_at ON finance.core_finance_vouchers;
CREATE TRIGGER trg_core_finance_vouchers_updated_at BEFORE UPDATE ON finance.core_finance_vouchers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_cqrs_projection_progress_updated_at ON finance.cqrs_projection_progress;
CREATE TRIGGER trg_cqrs_projection_progress_updated_at BEFORE UPDATE ON finance.cqrs_projection_progress
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_difference_adjustments_updated_at ON finance.difference_adjustments;
CREATE TRIGGER trg_difference_adjustments_updated_at BEFORE UPDATE ON finance.difference_adjustments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_erp_collection_records_updated_at ON finance.erp_collection_records;
CREATE TRIGGER trg_erp_collection_records_updated_at BEFORE UPDATE ON finance.erp_collection_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_erp_customer_prepayments_updated_at ON finance.erp_customer_prepayments;
CREATE TRIGGER trg_erp_customer_prepayments_updated_at BEFORE UPDATE ON finance.erp_customer_prepayments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_erp_payables_updated_at ON finance.erp_payables;
CREATE TRIGGER trg_erp_payables_updated_at BEFORE UPDATE ON finance.erp_payables
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_erp_payment_records_updated_at ON finance.erp_payment_records;
CREATE TRIGGER trg_erp_payment_records_updated_at BEFORE UPDATE ON finance.erp_payment_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_erp_receivables_updated_at ON finance.erp_receivables;
CREATE TRIGGER trg_erp_receivables_updated_at BEFORE UPDATE ON finance.erp_receivables
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_erp_refund_records_updated_at ON finance.erp_refund_records;
CREATE TRIGGER trg_erp_refund_records_updated_at BEFORE UPDATE ON finance.erp_refund_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_expense_approval_items_updated_at ON finance.expense_approval_items;
CREATE TRIGGER trg_expense_approval_items_updated_at BEFORE UPDATE ON finance.expense_approval_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_expense_approvals_updated_at ON finance.expense_approvals;
CREATE TRIGGER trg_expense_approvals_updated_at BEFORE UPDATE ON finance.expense_approvals
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_expense_limits_updated_at ON finance.expense_limits;
CREATE TRIGGER trg_expense_limits_updated_at BEFORE UPDATE ON finance.expense_limits
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_expenses_updated_at ON finance.expenses;
CREATE TRIGGER trg_expenses_updated_at BEFORE UPDATE ON finance.expenses
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_alert_configs_v52_updated_at ON finance.finance_alert_configs_v52;
CREATE TRIGGER trg_finance_alert_configs_v52_updated_at BEFORE UPDATE ON finance.finance_alert_configs_v52
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_alert_history_v52_updated_at ON finance.finance_alert_history_v52;
CREATE TRIGGER trg_finance_alert_history_v52_updated_at BEFORE UPDATE ON finance.finance_alert_history_v52
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_anomaly_alerts_v52_updated_at ON finance.finance_anomaly_alerts_v52;
CREATE TRIGGER trg_finance_anomaly_alerts_v52_updated_at BEFORE UPDATE ON finance.finance_anomaly_alerts_v52
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_audit_findings_v52_updated_at ON finance.finance_audit_findings_v52;
CREATE TRIGGER trg_finance_audit_findings_v52_updated_at BEFORE UPDATE ON finance.finance_audit_findings_v52
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_audit_rules_v52_updated_at ON finance.finance_audit_rules_v52;
CREATE TRIGGER trg_finance_audit_rules_v52_updated_at BEFORE UPDATE ON finance.finance_audit_rules_v52
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_budget_variances_v53_updated_at ON finance.finance_budget_variances_v53;
CREATE TRIGGER trg_finance_budget_variances_v53_updated_at BEFORE UPDATE ON finance.finance_budget_variances_v53
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_cash_flow_predictions_v53_updated_at ON finance.finance_cash_flow_predictions_v53;
CREATE TRIGGER trg_finance_cash_flow_predictions_v53_updated_at BEFORE UPDATE ON finance.finance_cash_flow_predictions_v53
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_control_points_updated_at ON finance.finance_control_points;
CREATE TRIGGER trg_finance_control_points_updated_at BEFORE UPDATE ON finance.finance_control_points
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_detection_configs_v52_updated_at ON finance.finance_detection_configs_v52;
CREATE TRIGGER trg_finance_detection_configs_v52_updated_at BEFORE UPDATE ON finance.finance_detection_configs_v52
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_prediction_models_v53_updated_at ON finance.finance_prediction_models_v53;
CREATE TRIGGER trg_finance_prediction_models_v53_updated_at BEFORE UPDATE ON finance.finance_prediction_models_v53
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_report_subscriptions_updated_at ON finance.finance_report_subscriptions;
CREATE TRIGGER trg_finance_report_subscriptions_updated_at BEFORE UPDATE ON finance.finance_report_subscriptions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_risk_assessments_updated_at ON finance.finance_risk_assessments;
CREATE TRIGGER trg_finance_risk_assessments_updated_at BEFORE UPDATE ON finance.finance_risk_assessments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_u8_import_records_updated_at ON finance.finance_u8_import_records;
CREATE TRIGGER trg_finance_u8_import_records_updated_at BEFORE UPDATE ON finance.finance_u8_import_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_v54_review_workflows_updated_at ON finance.finance_v54_review_workflows;
CREATE TRIGGER trg_finance_v54_review_workflows_updated_at BEFORE UPDATE ON finance.finance_v54_review_workflows
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_v54_risk_indicators_updated_at ON finance.finance_v54_risk_indicators;
CREATE TRIGGER trg_finance_v54_risk_indicators_updated_at BEFORE UPDATE ON finance.finance_v54_risk_indicators
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_v56_tax_forms_updated_at ON finance.finance_v56_tax_forms;
CREATE TRIGGER trg_finance_v56_tax_forms_updated_at BEFORE UPDATE ON finance.finance_v56_tax_forms
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_v56_tax_plans_updated_at ON finance.finance_v56_tax_plans;
CREATE TRIGGER trg_finance_v56_tax_plans_updated_at BEFORE UPDATE ON finance.finance_v56_tax_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_v57_report_templates_updated_at ON finance.finance_v57_report_templates;
CREATE TRIGGER trg_finance_v57_report_templates_updated_at BEFORE UPDATE ON finance.finance_v57_report_templates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_v59_credit_profiles_updated_at ON finance.finance_v59_credit_profiles;
CREATE TRIGGER trg_finance_v59_credit_profiles_updated_at BEFORE UPDATE ON finance.finance_v59_credit_profiles
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_v60_alert_channels_updated_at ON finance.finance_v60_alert_channels;
CREATE TRIGGER trg_finance_v60_alert_channels_updated_at BEFORE UPDATE ON finance.finance_v60_alert_channels
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_v60_alert_rules_updated_at ON finance.finance_v60_alert_rules;
CREATE TRIGGER trg_finance_v60_alert_rules_updated_at BEFORE UPDATE ON finance.finance_v60_alert_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_v60_decision_scenarios_updated_at ON finance.finance_v60_decision_scenarios;
CREATE TRIGGER trg_finance_v60_decision_scenarios_updated_at BEFORE UPDATE ON finance.finance_v60_decision_scenarios
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_v60_schedule_tasks_updated_at ON finance.finance_v60_schedule_tasks;
CREATE TRIGGER trg_finance_v60_schedule_tasks_updated_at BEFORE UPDATE ON finance.finance_v60_schedule_tasks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_voucher_generation_rules_updated_at ON finance.finance_voucher_generation_rules;
CREATE TRIGGER trg_finance_voucher_generation_rules_updated_at BEFORE UPDATE ON finance.finance_voucher_generation_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_finance_voucher_templates_updated_at ON finance.finance_voucher_templates;
CREATE TRIGGER trg_finance_voucher_templates_updated_at BEFORE UPDATE ON finance.finance_voucher_templates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_financial_reports_updated_at ON finance.financial_reports;
CREATE TRIGGER trg_financial_reports_updated_at BEFORE UPDATE ON finance.financial_reports
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_loan_repayments_updated_at ON finance.loan_repayments;
CREATE TRIGGER trg_loan_repayments_updated_at BEFORE UPDATE ON finance.loan_repayments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_loan_requests_updated_at ON finance.loan_requests;
CREATE TRIGGER trg_loan_requests_updated_at BEFORE UPDATE ON finance.loan_requests
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mv_receivable_aging_updated_at ON finance.mv_receivable_aging;
CREATE TRIGGER trg_mv_receivable_aging_updated_at BEFORE UPDATE ON finance.mv_receivable_aging
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_opening_balances_updated_at ON finance.core_finance_account_opening_balances;
CREATE TRIGGER trg_opening_balances_updated_at BEFORE UPDATE ON finance.core_finance_account_opening_balances
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_payables_updated_at ON finance.payables;
CREATE TRIGGER trg_payables_updated_at BEFORE UPDATE ON finance.payables
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_receivables_updated_at ON finance.receivables;
CREATE TRIGGER trg_receivables_updated_at BEFORE UPDATE ON finance.receivables
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_reconcile_items_updated_at ON finance.reconcile_items;
CREATE TRIGGER trg_reconcile_items_updated_at BEFORE UPDATE ON finance.reconcile_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_reconcile_orders_updated_at ON finance.reconcile_orders;
CREATE TRIGGER trg_reconcile_orders_updated_at BEFORE UPDATE ON finance.reconcile_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_reconciliation_item_snapshots_updated_at ON finance.reconciliation_item_snapshots;
CREATE TRIGGER trg_reconciliation_item_snapshots_updated_at BEFORE UPDATE ON finance.reconciliation_item_snapshots
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_reconciliation_settlement_links_updated_at ON finance.reconciliation_settlement_links;
CREATE TRIGGER trg_reconciliation_settlement_links_updated_at BEFORE UPDATE ON finance.reconciliation_settlement_links
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_reconciliation_snapshots_updated_at ON finance.reconciliation_snapshots;
CREATE TRIGGER trg_reconciliation_snapshots_updated_at BEFORE UPDATE ON finance.reconciliation_snapshots
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_sales_invoices_updated_at ON finance.sales_invoices;
CREATE TRIGGER trg_sales_invoices_updated_at BEFORE UPDATE ON finance.sales_invoices
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_settlement_center_dashboards_updated_at ON finance.settlement_center_dashboards;
CREATE TRIGGER trg_settlement_center_dashboards_updated_at BEFORE UPDATE ON finance.settlement_center_dashboards
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_settlement_snapshots_updated_at ON finance.settlement_snapshots;
CREATE TRIGGER trg_settlement_snapshots_updated_at BEFORE UPDATE ON finance.settlement_snapshots
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_source_amount_snapshots_updated_at ON finance.source_amount_snapshots;
CREATE TRIGGER trg_source_amount_snapshots_updated_at BEFORE UPDATE ON finance.source_amount_snapshots
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_core_doc_documents_updated_at ON flow._deprecated_core_doc_documents;
CREATE TRIGGER trg__deprecated_core_doc_documents_updated_at BEFORE UPDATE ON flow._deprecated_core_doc_documents
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_core_doc_folders_updated_at ON flow._deprecated_core_doc_folders;
CREATE TRIGGER trg__deprecated_core_doc_folders_updated_at BEFORE UPDATE ON flow._deprecated_core_doc_folders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_core_doc_templates_updated_at ON flow._deprecated_core_doc_templates;
CREATE TRIGGER trg__deprecated_core_doc_templates_updated_at BEFORE UPDATE ON flow._deprecated_core_doc_templates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_core_flow_categories_updated_at ON flow._deprecated_core_flow_categories;
CREATE TRIGGER trg__deprecated_core_flow_categories_updated_at BEFORE UPDATE ON flow._deprecated_core_flow_categories
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_core_menu_groups_updated_at ON flow._deprecated_core_menu_groups;
CREATE TRIGGER trg__deprecated_core_menu_groups_updated_at BEFORE UPDATE ON flow._deprecated_core_menu_groups
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_core_menus_updated_at ON flow._deprecated_core_menus;
CREATE TRIGGER trg__deprecated_core_menus_updated_at BEFORE UPDATE ON flow._deprecated_core_menus
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_comments_updated_at ON flow.core_comments;
CREATE TRIGGER trg_core_comments_updated_at BEFORE UPDATE ON flow.core_comments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_flow_settings_updated_at ON flow.core_flow_settings;
CREATE TRIGGER trg_core_flow_settings_updated_at BEFORE UPDATE ON flow.core_flow_settings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_workflow_templates_updated_at ON flow.core_workflow_templates;
CREATE TRIGGER trg_core_workflow_templates_updated_at BEFORE UPDATE ON flow.core_workflow_templates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_business_locations_updated_at ON gis.business_locations;
CREATE TRIGGER trg_business_locations_updated_at BEFORE UPDATE ON gis.business_locations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_device_locations_updated_at ON gis.device_locations;
CREATE TRIGGER trg_device_locations_updated_at BEFORE UPDATE ON gis.device_locations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_devices_updated_at ON gis.devices;
CREATE TRIGGER trg_devices_updated_at BEFORE UPDATE ON gis.devices
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_evidence_records_updated_at ON gis.evidence_records;
CREATE TRIGGER trg_evidence_records_updated_at BEFORE UPDATE ON gis.evidence_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_factory_maps_updated_at ON gis.factory_maps;
CREATE TRIGGER trg_factory_maps_updated_at BEFORE UPDATE ON gis.factory_maps
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_geodata_updated_at ON gis.geodata;
CREATE TRIGGER trg_geodata_updated_at BEFORE UPDATE ON gis.geodata
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_geofeatures_updated_at ON gis.geofeatures;
CREATE TRIGGER trg_geofeatures_updated_at BEFORE UPDATE ON gis.geofeatures
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_geofences_updated_at ON gis.geofences;
CREATE TRIGGER trg_geofences_updated_at BEFORE UPDATE ON gis.geofences
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_gis_map_markers_updated_at ON gis.gis_map_markers;
CREATE TRIGGER trg_gis_map_markers_updated_at BEFORE UPDATE ON gis.gis_map_markers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_location_photos_updated_at ON gis.location_photos;
CREATE TRIGGER trg_location_photos_updated_at BEFORE UPDATE ON gis.location_photos
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_locations_updated_at ON gis.locations;
CREATE TRIGGER trg_locations_updated_at BEFORE UPDATE ON gis.locations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_map_layers_updated_at ON gis.map_layers;
CREATE TRIGGER trg_map_layers_updated_at BEFORE UPDATE ON gis.map_layers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_map_markers_updated_at ON gis.map_markers;
CREATE TRIGGER trg_map_markers_updated_at BEFORE UPDATE ON gis.map_markers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_maps_updated_at ON gis.maps;
CREATE TRIGGER trg_maps_updated_at BEFORE UPDATE ON gis.maps
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pipelines_updated_at ON gis.pipelines;
CREATE TRIGGER trg_pipelines_updated_at BEFORE UPDATE ON gis.pipelines
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_warehouse_locations_updated_at ON gis.warehouse_locations;
CREATE TRIGGER trg_warehouse_locations_updated_at BEFORE UPDATE ON gis.warehouse_locations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_attendance_records_updated_at ON hrm.attendance_records;
CREATE TRIGGER trg_attendance_records_updated_at BEFORE UPDATE ON hrm.attendance_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_candidates_updated_at ON hrm.candidates;
CREATE TRIGGER trg_candidates_updated_at BEFORE UPDATE ON hrm.candidates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_companies_updated_at ON hrm.companies;
CREATE TRIGGER trg_companies_updated_at BEFORE UPDATE ON hrm.companies
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_contract_renewals_updated_at ON hrm.contract_renewals;
CREATE TRIGGER trg_contract_renewals_updated_at BEFORE UPDATE ON hrm.contract_renewals
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_contracts_updated_at ON hrm.contracts;
CREATE TRIGGER trg_contracts_updated_at BEFORE UPDATE ON hrm.contracts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_departments_updated_at ON hrm.departments;
CREATE TRIGGER trg_departments_updated_at BEFORE UPDATE ON hrm.departments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_employees_updated_at ON hrm.employees;
CREATE TRIGGER trg_employees_updated_at BEFORE UPDATE ON hrm.employees
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_initialization_status_updated_at ON hrm.initialization_status;
CREATE TRIGGER trg_initialization_status_updated_at BEFORE UPDATE ON hrm.initialization_status
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_interviews_updated_at ON hrm.interviews;
CREATE TRIGGER trg_interviews_updated_at BEFORE UPDATE ON hrm.interviews
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_job_openings_updated_at ON hrm.job_openings;
CREATE TRIGGER trg_job_openings_updated_at BEFORE UPDATE ON hrm.job_openings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_leave_records_updated_at ON hrm.leave_records;
CREATE TRIGGER trg_leave_records_updated_at BEFORE UPDATE ON hrm.leave_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_module_settings_updated_at ON hrm.module_settings;
CREATE TRIGGER trg_module_settings_updated_at BEFORE UPDATE ON hrm.module_settings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_payroll_items_updated_at ON hrm.payroll_items;
CREATE TRIGGER trg_payroll_items_updated_at BEFORE UPDATE ON hrm.payroll_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_payroll_runs_updated_at ON hrm.payroll_runs;
CREATE TRIGGER trg_payroll_runs_updated_at BEFORE UPDATE ON hrm.payroll_runs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_performance_goals_updated_at ON hrm.performance_goals;
CREATE TRIGGER trg_performance_goals_updated_at BEFORE UPDATE ON hrm.performance_goals
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_performance_reviews_updated_at ON hrm.performance_reviews;
CREATE TRIGGER trg_performance_reviews_updated_at BEFORE UPDATE ON hrm.performance_reviews
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_positions_updated_at ON hrm.positions;
CREATE TRIGGER trg_positions_updated_at BEFORE UPDATE ON hrm.positions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_salary_adjustments_updated_at ON hrm.salary_adjustments;
CREATE TRIGGER trg_salary_adjustments_updated_at BEFORE UPDATE ON hrm.salary_adjustments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_training_courses_updated_at ON hrm.training_courses;
CREATE TRIGGER trg_training_courses_updated_at BEFORE UPDATE ON hrm.training_courses
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_training_plans_updated_at ON hrm.training_plans;
CREATE TRIGGER trg_training_plans_updated_at BEFORE UPDATE ON hrm.training_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_training_records_updated_at ON hrm.training_records;
CREATE TRIGGER trg_training_records_updated_at BEFORE UPDATE ON hrm.training_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_tenant_plugins_updated_at ON iam.core_tenant_plugins;
CREATE TRIGGER trg_core_tenant_plugins_updated_at BEFORE UPDATE ON iam.core_tenant_plugins
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_positions_updated_at ON iam.positions;
CREATE TRIGGER trg_positions_updated_at BEFORE UPDATE ON iam.positions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_tenant_permissions_updated_at ON iam.tenant_permissions;
CREATE TRIGGER trg_tenant_permissions_updated_at BEFORE UPDATE ON iam.tenant_permissions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_tool_permissions_updated_at ON iam.tool_permissions;
CREATE TRIGGER trg_tool_permissions_updated_at BEFORE UPDATE ON iam.tool_permissions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_users_updated_at ON iam.users;
CREATE TRIGGER trg_users_updated_at BEFORE UPDATE ON iam.users
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_conversion_rules_updated_at ON integration.conversion_rules;
CREATE TRIGGER trg_conversion_rules_updated_at BEFORE UPDATE ON integration.conversion_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_inter_module_sync_updated_at ON integration.core_inter_module_sync;
CREATE TRIGGER trg_core_inter_module_sync_updated_at BEFORE UPDATE ON integration.core_inter_module_sync
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_crm_erp_sync_updated_at ON integration.crm_erp_sync;
CREATE TRIGGER trg_crm_erp_sync_updated_at BEFORE UPDATE ON integration.crm_erp_sync
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_crm_scm_sync_updated_at ON integration.crm_scm_sync;
CREATE TRIGGER trg_crm_scm_sync_updated_at BEFORE UPDATE ON integration.crm_scm_sync
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_erp_connections_updated_at ON integration.erp_connections;
CREATE TRIGGER trg_erp_connections_updated_at BEFORE UPDATE ON integration.erp_connections
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_erp_mappings_updated_at ON integration.erp_mappings;
CREATE TRIGGER trg_erp_mappings_updated_at BEFORE UPDATE ON integration.erp_mappings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_erp_wms_sync_updated_at ON integration.erp_wms_sync;
CREATE TRIGGER trg_erp_wms_sync_updated_at BEFORE UPDATE ON integration.erp_wms_sync
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_external_erp_staging_updated_at ON integration.external_erp_staging;
CREATE TRIGGER trg_external_erp_staging_updated_at BEFORE UPDATE ON integration.external_erp_staging
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_external_erp_sync_logs_updated_at ON integration.external_erp_sync_logs;
CREATE TRIGGER trg_external_erp_sync_logs_updated_at BEFORE UPDATE ON integration.external_erp_sync_logs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_hrm_finance_sync_updated_at ON integration.hrm_finance_sync;
CREATE TRIGGER trg_hrm_finance_sync_updated_at BEFORE UPDATE ON integration.hrm_finance_sync
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_integration_sync_logs_updated_at ON integration.integration_sync_logs;
CREATE TRIGGER trg_integration_sync_logs_updated_at BEFORE UPDATE ON integration.integration_sync_logs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_lims_qms_sync_updated_at ON integration.lims_qms_sync;
CREATE TRIGGER trg_lims_qms_sync_updated_at BEFORE UPDATE ON integration.lims_qms_sync
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mes_erp_sync_updated_at ON integration.mes_erp_sync;
CREATE TRIGGER trg_mes_erp_sync_updated_at BEFORE UPDATE ON integration.mes_erp_sync
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mes_qms_sync_updated_at ON integration.mes_qms_sync;
CREATE TRIGGER trg_mes_qms_sync_updated_at BEFORE UPDATE ON integration.mes_qms_sync
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_wms_scm_sync_updated_at ON integration.wms_scm_sync;
CREATE TRIGGER trg_wms_scm_sync_updated_at BEFORE UPDATE ON integration.wms_scm_sync
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_inspection_processes_2026113_updated_at ON lims._deprecated_inspection_processes_20261130;
CREATE TRIGGER trg__deprecated_inspection_processes_2026113_updated_at BEFORE UPDATE ON lims._deprecated_inspection_processes_20261130
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_inspection_records_20261130_updated_at ON lims._deprecated_inspection_records_20261130;
CREATE TRIGGER trg__deprecated_inspection_records_20261130_updated_at BEFORE UPDATE ON lims._deprecated_inspection_records_20261130
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_inspection_tasks_20261130_updated_at ON lims._deprecated_inspection_tasks_20261130;
CREATE TRIGGER trg__deprecated_inspection_tasks_20261130_updated_at BEFORE UPDATE ON lims._deprecated_inspection_tasks_20261130
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_instruments_20261130_updated_at ON lims._deprecated_instruments_20261130;
CREATE TRIGGER trg__deprecated_instruments_20261130_updated_at BEFORE UPDATE ON lims._deprecated_instruments_20261130
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_samples_20261130_updated_at ON lims._deprecated_samples_20261130;
CREATE TRIGGER trg__deprecated_samples_20261130_updated_at BEFORE UPDATE ON lims._deprecated_samples_20261130
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_lims_inspection_records_updated_at ON lims.lims_inspection_records;
CREATE TRIGGER trg_lims_inspection_records_updated_at BEFORE UPDATE ON lims.lims_inspection_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_lims_safety_tasks_updated_at ON lims.lims_safety_tasks;
CREATE TRIGGER trg_lims_safety_tasks_updated_at BEFORE UPDATE ON lims.lims_safety_tasks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lab_inspection_reports_updated_at ON lims.qa_lab_inspection_reports;
CREATE TRIGGER trg_qa_lab_inspection_reports_updated_at BEFORE UPDATE ON lims.qa_lab_inspection_reports
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lab_instruments_updated_at ON lims.qa_lab_instruments;
CREATE TRIGGER trg_qa_lab_instruments_updated_at BEFORE UPDATE ON lims.qa_lab_instruments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lab_processes_updated_at ON lims.qa_lab_processes;
CREATE TRIGGER trg_qa_lab_processes_updated_at BEFORE UPDATE ON lims.qa_lab_processes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lab_reagents_updated_at ON lims.qa_lab_reagents;
CREATE TRIGGER trg_qa_lab_reagents_updated_at BEFORE UPDATE ON lims.qa_lab_reagents
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_analytes_updated_at ON lims.qa_lims_analytes;
CREATE TRIGGER trg_qa_lims_analytes_updated_at BEFORE UPDATE ON lims.qa_lims_analytes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_collection_tasks_updated_at ON lims.qa_lims_collection_tasks;
CREATE TRIGGER trg_qa_lims_collection_tasks_updated_at BEFORE UPDATE ON lims.qa_lims_collection_tasks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_instrument_data_updated_at ON lims.qa_lims_instrument_data;
CREATE TRIGGER trg_qa_lims_instrument_data_updated_at BEFORE UPDATE ON lims.qa_lims_instrument_data
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_method_categories_updated_at ON lims.qa_lims_method_categories;
CREATE TRIGGER trg_qa_lims_method_categories_updated_at BEFORE UPDATE ON lims.qa_lims_method_categories
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_parse_rules_updated_at ON lims.qa_lims_parse_rules;
CREATE TRIGGER trg_qa_lims_parse_rules_updated_at BEFORE UPDATE ON lims.qa_lims_parse_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_pt_corrective_actions_updated_at ON lims.qa_lims_pt_corrective_actions;
CREATE TRIGGER trg_qa_lims_pt_corrective_actions_updated_at BEFORE UPDATE ON lims.qa_lims_pt_corrective_actions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_pt_plans_updated_at ON lims.qa_lims_pt_plans;
CREATE TRIGGER trg_qa_lims_pt_plans_updated_at BEFORE UPDATE ON lims.qa_lims_pt_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_pt_results_updated_at ON lims.qa_lims_pt_results;
CREATE TRIGGER trg_qa_lims_pt_results_updated_at BEFORE UPDATE ON lims.qa_lims_pt_results
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_rfid_tags_updated_at ON lims.qa_lims_rfid_tags;
CREATE TRIGGER trg_qa_lims_rfid_tags_updated_at BEFORE UPDATE ON lims.qa_lims_rfid_tags
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_sample_barcodes_updated_at ON lims.qa_lims_sample_barcodes;
CREATE TRIGGER trg_qa_lims_sample_barcodes_updated_at BEFORE UPDATE ON lims.qa_lims_sample_barcodes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_sync_records_updated_at ON lims.qa_lims_sync_records;
CREATE TRIGGER trg_qa_lims_sync_records_updated_at BEFORE UPDATE ON lims.qa_lims_sync_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_test_methods_updated_at ON lims.qa_lims_test_methods;
CREATE TRIGGER trg_qa_lims_test_methods_updated_at BEFORE UPDATE ON lims.qa_lims_test_methods
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_uncertainty_components_updated_at ON lims.qa_lims_uncertainty_components;
CREATE TRIGGER trg_qa_lims_uncertainty_components_updated_at BEFORE UPDATE ON lims.qa_lims_uncertainty_components
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_uncertainty_projects_updated_at ON lims.qa_lims_uncertainty_projects;
CREATE TRIGGER trg_qa_lims_uncertainty_projects_updated_at BEFORE UPDATE ON lims.qa_lims_uncertainty_projects
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lims_uncertainty_sources_updated_at ON lims.qa_lims_uncertainty_sources;
CREATE TRIGGER trg_qa_lims_uncertainty_sources_updated_at BEFORE UPDATE ON lims.qa_lims_uncertainty_sources
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_dynamic_data_updated_at ON master_data.dynamic_data;
CREATE TRIGGER trg_dynamic_data_updated_at BEFORE UPDATE ON master_data.dynamic_data
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_materials_updated_at ON master_data.materials;
CREATE TRIGGER trg_materials_updated_at BEFORE UPDATE ON master_data.materials
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mdm_assets_updated_at ON master_data.mdm_assets;
CREATE TRIGGER trg_mdm_assets_updated_at BEFORE UPDATE ON master_data.mdm_assets
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mdm_collections_updated_at ON master_data.mdm_collections;
CREATE TRIGGER trg_mdm_collections_updated_at BEFORE UPDATE ON master_data.mdm_collections
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mdm_data_contracts_updated_at ON master_data.mdm_data_contracts;
CREATE TRIGGER trg_mdm_data_contracts_updated_at BEFORE UPDATE ON master_data.mdm_data_contracts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mdm_data_products_updated_at ON master_data.mdm_data_products;
CREATE TRIGGER trg_mdm_data_products_updated_at BEFORE UPDATE ON master_data.mdm_data_products
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mdm_metadata_objects_updated_at ON master_data.mdm_metadata_objects;
CREATE TRIGGER trg_mdm_metadata_objects_updated_at BEFORE UPDATE ON master_data.mdm_metadata_objects
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mdm_quality_rules_updated_at ON master_data.mdm_quality_rules;
CREATE TRIGGER trg_mdm_quality_rules_updated_at BEFORE UPDATE ON master_data.mdm_quality_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mdm_supplier_categories_updated_at ON master_data.mdm_supplier_categories;
CREATE TRIGGER trg_mdm_supplier_categories_updated_at BEFORE UPDATE ON master_data.mdm_supplier_categories
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mdm_suppliers_updated_at ON master_data.mdm_suppliers;
CREATE TRIGGER trg_mdm_suppliers_updated_at BEFORE UPDATE ON master_data.mdm_suppliers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mdm_v60_lineage_graphs_updated_at ON master_data.mdm_v60_lineage_graphs;
CREATE TRIGGER trg_mdm_v60_lineage_graphs_updated_at BEFORE UPDATE ON master_data.mdm_v60_lineage_graphs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mdm_workflows_updated_at ON master_data.mdm_workflows;
CREATE TRIGGER trg_mdm_workflows_updated_at BEFORE UPDATE ON master_data.mdm_workflows
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_samples_updated_at ON master_data.samples;
CREATE TRIGGER trg_samples_updated_at BEFORE UPDATE ON master_data.samples
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_schema_registry_updated_at ON master_data.schema_registry;
CREATE TRIGGER trg_schema_registry_updated_at BEFORE UPDATE ON master_data.schema_registry
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_uoms_updated_at ON master_data.uoms;
CREATE TRIGGER trg_uoms_updated_at BEFORE UPDATE ON master_data.uoms
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_anomaly_rules_updated_at ON mes.anomaly_rules;
CREATE TRIGGER trg_anomaly_rules_updated_at BEFORE UPDATE ON mes.anomaly_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_batch_records_updated_at ON mes.batch_records;
CREATE TRIGGER trg_batch_records_updated_at BEFORE UPDATE ON mes.batch_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_capacities_updated_at ON mes.capacities;
CREATE TRIGGER trg_capacities_updated_at BEFORE UPDATE ON mes.capacities
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_demand_forecasts_updated_at ON mes.demand_forecasts;
CREATE TRIGGER trg_demand_forecasts_updated_at BEFORE UPDATE ON mes.demand_forecasts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_equipment_updated_at ON mes.equipment;
CREATE TRIGGER trg_equipment_updated_at BEFORE UPDATE ON mes.equipment
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_equipment_inspection_records_updated_at ON mes.equipment_inspection_records;
CREATE TRIGGER trg_equipment_inspection_records_updated_at BEFORE UPDATE ON mes.equipment_inspection_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_equipment_inspections_updated_at ON mes.equipment_inspections;
CREATE TRIGGER trg_equipment_inspections_updated_at BEFORE UPDATE ON mes.equipment_inspections
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_equipment_maintenance_records_updated_at ON mes.equipment_maintenance_records;
CREATE TRIGGER trg_equipment_maintenance_records_updated_at BEFORE UPDATE ON mes.equipment_maintenance_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_equipment_oee_updated_at ON mes.equipment_oee;
CREATE TRIGGER trg_equipment_oee_updated_at BEFORE UPDATE ON mes.equipment_oee
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_material_boms_updated_at ON mes.material_boms;
CREATE TRIGGER trg_material_boms_updated_at BEFORE UPDATE ON mes.material_boms
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_material_issues_updated_at ON mes.material_issues;
CREATE TRIGGER trg_material_issues_updated_at BEFORE UPDATE ON mes.material_issues
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_material_plans_updated_at ON mes.material_plans;
CREATE TRIGGER trg_material_plans_updated_at BEFORE UPDATE ON mes.material_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_material_requirements_updated_at ON mes.material_requirements;
CREATE TRIGGER trg_material_requirements_updated_at BEFORE UPDATE ON mes.material_requirements
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_material_returns_updated_at ON mes.material_returns;
CREATE TRIGGER trg_material_returns_updated_at BEFORE UPDATE ON mes.material_returns
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_module_settings_updated_at ON mes.module_settings;
CREATE TRIGGER trg_module_settings_updated_at BEFORE UPDATE ON mes.module_settings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_process_flow_steps_updated_at ON mes.process_flow_steps;
CREATE TRIGGER trg_process_flow_steps_updated_at BEFORE UPDATE ON mes.process_flow_steps
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_process_flows_updated_at ON mes.process_flows;
CREATE TRIGGER trg_process_flows_updated_at BEFORE UPDATE ON mes.process_flows
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_process_route_steps_updated_at ON mes.process_route_steps;
CREATE TRIGGER trg_process_route_steps_updated_at BEFORE UPDATE ON mes.process_route_steps
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_process_routes_updated_at ON mes.process_routes;
CREATE TRIGGER trg_process_routes_updated_at BEFORE UPDATE ON mes.process_routes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_production_lines_updated_at ON mes.production_lines;
CREATE TRIGGER trg_production_lines_updated_at BEFORE UPDATE ON mes.production_lines
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_production_orders_updated_at ON mes.production_orders;
CREATE TRIGGER trg_production_orders_updated_at BEFORE UPDATE ON mes.production_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_production_plans_updated_at ON mes.production_plans;
CREATE TRIGGER trg_production_plans_updated_at BEFORE UPDATE ON mes.production_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_production_processes_updated_at ON mes.production_processes;
CREATE TRIGGER trg_production_processes_updated_at BEFORE UPDATE ON mes.production_processes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_production_records_updated_at ON mes.production_records;
CREATE TRIGGER trg_production_records_updated_at BEFORE UPDATE ON mes.production_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_production_schedules_updated_at ON mes.production_schedules;
CREATE TRIGGER trg_production_schedules_updated_at BEFORE UPDATE ON mes.production_schedules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_quality_inspections_updated_at ON mes.quality_inspections;
CREATE TRIGGER trg_quality_inspections_updated_at BEFORE UPDATE ON mes.quality_inspections
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_quality_patrols_updated_at ON mes.quality_patrols;
CREATE TRIGGER trg_quality_patrols_updated_at BEFORE UPDATE ON mes.quality_patrols
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_quality_records_updated_at ON mes.quality_records;
CREATE TRIGGER trg_quality_records_updated_at BEFORE UPDATE ON mes.quality_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_quality_standards_updated_at ON mes.quality_standards;
CREATE TRIGGER trg_quality_standards_updated_at BEFORE UPDATE ON mes.quality_standards
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_shifts_updated_at ON mes.shifts;
CREATE TRIGGER trg_shifts_updated_at BEFORE UPDATE ON mes.shifts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_teams_updated_at ON mes.teams;
CREATE TRIGGER trg_teams_updated_at BEFORE UPDATE ON mes.teams
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_wips_updated_at ON mes.wips;
CREATE TRIGGER trg_wips_updated_at BEFORE UPDATE ON mes.wips
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_work_calendars_updated_at ON mes.work_calendars;
CREATE TRIGGER trg_work_calendars_updated_at BEFORE UPDATE ON mes.work_calendars
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_work_orders_updated_at ON mes.work_orders;
CREATE TRIGGER trg_work_orders_updated_at BEFORE UPDATE ON mes.work_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_work_reports_updated_at ON mes.work_reports;
CREATE TRIGGER trg_work_reports_updated_at BEFORE UPDATE ON mes.work_reports
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_work_stations_updated_at ON mes.work_stations;
CREATE TRIGGER trg_work_stations_updated_at BEFORE UPDATE ON mes.work_stations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_workshops_updated_at ON mes.workshops;
CREATE TRIGGER trg_workshops_updated_at BEFORE UPDATE ON mes.workshops
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_app_settings_updated_at ON mobile.app_settings;
CREATE TRIGGER trg_app_settings_updated_at BEFORE UPDATE ON mobile.app_settings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_approval_delegations_updated_at ON mobile.approval_delegations;
CREATE TRIGGER trg_approval_delegations_updated_at BEFORE UPDATE ON mobile.approval_delegations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_approval_templates_updated_at ON mobile.approval_templates;
CREATE TRIGGER trg_approval_templates_updated_at BEFORE UPDATE ON mobile.approval_templates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_mobile_offline_records_updated_at ON mobile.core_mobile_offline_records;
CREATE TRIGGER trg_core_mobile_offline_records_updated_at BEFORE UPDATE ON mobile.core_mobile_offline_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_devices_updated_at ON mobile.devices;
CREATE TRIGGER trg_devices_updated_at BEFORE UPDATE ON mobile.devices
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_documents_updated_at ON mobile.documents;
CREATE TRIGGER trg_documents_updated_at BEFORE UPDATE ON mobile.documents
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mobile_attendance_updated_at ON mobile.mobile_attendance;
CREATE TRIGGER trg_mobile_attendance_updated_at BEFORE UPDATE ON mobile.mobile_attendance
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mobile_push_notifications_updated_at ON mobile.mobile_push_notifications;
CREATE TRIGGER trg_mobile_push_notifications_updated_at BEFORE UPDATE ON mobile.mobile_push_notifications
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mobile_tasks_updated_at ON mobile.mobile_tasks;
CREATE TRIGGER trg_mobile_tasks_updated_at BEFORE UPDATE ON mobile.mobile_tasks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mobile_users_updated_at ON mobile.mobile_users;
CREATE TRIGGER trg_mobile_users_updated_at BEFORE UPDATE ON mobile.mobile_users
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_oa_calendar_events_updated_at ON mobile.oa_calendar_events;
CREATE TRIGGER trg_oa_calendar_events_updated_at BEFORE UPDATE ON mobile.oa_calendar_events
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_oa_meetings_updated_at ON mobile.oa_meetings;
CREATE TRIGGER trg_oa_meetings_updated_at BEFORE UPDATE ON mobile.oa_meetings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_oa_tasks_updated_at ON mobile.oa_tasks;
CREATE TRIGGER trg_oa_tasks_updated_at BEFORE UPDATE ON mobile.oa_tasks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_push_config_updated_at ON mobile.push_config;
CREATE TRIGGER trg_push_config_updated_at BEFORE UPDATE ON mobile.push_config
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_push_devices_updated_at ON mobile.push_devices;
CREATE TRIGGER trg_push_devices_updated_at BEFORE UPDATE ON mobile.push_devices
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_push_templates_updated_at ON mobile.push_templates;
CREATE TRIGGER trg_push_templates_updated_at BEFORE UPDATE ON mobile.push_templates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_shortcuts_updated_at ON mobile.shortcuts;
CREATE TRIGGER trg_shortcuts_updated_at BEFORE UPDATE ON mobile.shortcuts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_sync_policies_updated_at ON mobile.sync_policies;
CREATE TRIGGER trg_sync_policies_updated_at BEFORE UPDATE ON mobile.sync_policies
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_user_settings_updated_at ON mobile.user_settings;
CREATE TRIGGER trg_user_settings_updated_at BEFORE UPDATE ON mobile.user_settings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_module_settings_updated_at ON pdm.module_settings;
CREATE TRIGGER trg_module_settings_updated_at BEFORE UPDATE ON pdm.module_settings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_boms_updated_at ON pdm.pdm_boms;
CREATE TRIGGER trg_pdm_boms_updated_at BEFORE UPDATE ON pdm.pdm_boms
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_change_notices_updated_at ON pdm.pdm_change_notices;
CREATE TRIGGER trg_pdm_change_notices_updated_at BEFORE UPDATE ON pdm.pdm_change_notices
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_configurations_updated_at ON pdm.pdm_configurations;
CREATE TRIGGER trg_pdm_configurations_updated_at BEFORE UPDATE ON pdm.pdm_configurations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_document_versions_updated_at ON pdm.pdm_document_versions;
CREATE TRIGGER trg_pdm_document_versions_updated_at BEFORE UPDATE ON pdm.pdm_document_versions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_documents_updated_at ON pdm.pdm_documents;
CREATE TRIGGER trg_pdm_documents_updated_at BEFORE UPDATE ON pdm.pdm_documents
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_drawings_updated_at ON pdm.pdm_drawings;
CREATE TRIGGER trg_pdm_drawings_updated_at BEFORE UPDATE ON pdm.pdm_drawings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_master_data_refs_updated_at ON pdm.pdm_master_data_refs;
CREATE TRIGGER trg_pdm_master_data_refs_updated_at BEFORE UPDATE ON pdm.pdm_master_data_refs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_materials_updated_at ON pdm.pdm_materials;
CREATE TRIGGER trg_pdm_materials_updated_at BEFORE UPDATE ON pdm.pdm_materials
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_production_batches_updated_at ON pdm.pdm_production_batches;
CREATE TRIGGER trg_pdm_production_batches_updated_at BEFORE UPDATE ON pdm.pdm_production_batches
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_production_formulas_updated_at ON pdm.pdm_production_formulas;
CREATE TRIGGER trg_pdm_production_formulas_updated_at BEFORE UPDATE ON pdm.pdm_production_formulas
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_production_processes_updated_at ON pdm.pdm_production_processes;
CREATE TRIGGER trg_pdm_production_processes_updated_at BEFORE UPDATE ON pdm.pdm_production_processes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_products_updated_at ON pdm.pdm_products;
CREATE TRIGGER trg_pdm_products_updated_at BEFORE UPDATE ON pdm.pdm_products
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_project_members_updated_at ON pdm.pdm_project_members;
CREATE TRIGGER trg_pdm_project_members_updated_at BEFORE UPDATE ON pdm.pdm_project_members
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_project_phases_updated_at ON pdm.pdm_project_phases;
CREATE TRIGGER trg_pdm_project_phases_updated_at BEFORE UPDATE ON pdm.pdm_project_phases
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_projects_updated_at ON pdm.pdm_projects;
CREATE TRIGGER trg_pdm_projects_updated_at BEFORE UPDATE ON pdm.pdm_projects
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_versions_updated_at ON pdm.pdm_versions;
CREATE TRIGGER trg_pdm_versions_updated_at BEFORE UPDATE ON pdm.pdm_versions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_workflow_instances_updated_at ON pdm.pdm_workflow_instances;
CREATE TRIGGER trg_pdm_workflow_instances_updated_at BEFORE UPDATE ON pdm.pdm_workflow_instances
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pdm_workflows_updated_at ON pdm.pdm_workflows;
CREATE TRIGGER trg_pdm_workflows_updated_at BEFORE UPDATE ON pdm.pdm_workflows
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_acceptance_items_updated_at ON pm.acceptance_items;
CREATE TRIGGER trg_acceptance_items_updated_at BEFORE UPDATE ON pm.acceptance_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_acceptance_plans_updated_at ON pm.acceptance_plans;
CREATE TRIGGER trg_acceptance_plans_updated_at BEFORE UPDATE ON pm.acceptance_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_acceptance_records_updated_at ON pm.acceptance_records;
CREATE TRIGGER trg_acceptance_records_updated_at BEFORE UPDATE ON pm.acceptance_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_acceptances_updated_at ON pm.acceptances;
CREATE TRIGGER trg_acceptances_updated_at BEFORE UPDATE ON pm.acceptances
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_budget_items_updated_at ON pm.budget_items;
CREATE TRIGGER trg_budget_items_updated_at BEFORE UPDATE ON pm.budget_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_budgets_updated_at ON pm.budgets;
CREATE TRIGGER trg_budgets_updated_at BEFORE UPDATE ON pm.budgets
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_contract_milestones_updated_at ON pm.contract_milestones;
CREATE TRIGGER trg_contract_milestones_updated_at BEFORE UPDATE ON pm.contract_milestones
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_contract_payment_schedule_updated_at ON pm.contract_payment_schedule;
CREATE TRIGGER trg_contract_payment_schedule_updated_at BEFORE UPDATE ON pm.contract_payment_schedule
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_contract_templates_updated_at ON pm.contract_templates;
CREATE TRIGGER trg_contract_templates_updated_at BEFORE UPDATE ON pm.contract_templates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_contracts_updated_at ON pm.contracts;
CREATE TRIGGER trg_contracts_updated_at BEFORE UPDATE ON pm.contracts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_defects_updated_at ON pm.defects;
CREATE TRIGGER trg_defects_updated_at BEFORE UPDATE ON pm.defects
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_document_folders_updated_at ON pm.document_folders;
CREATE TRIGGER trg_document_folders_updated_at BEFORE UPDATE ON pm.document_folders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_documents_updated_at ON pm.documents;
CREATE TRIGGER trg_documents_updated_at BEFORE UPDATE ON pm.documents
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_notification_settings_updated_at ON pm.notification_settings;
CREATE TRIGGER trg_notification_settings_updated_at BEFORE UPDATE ON pm.notification_settings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_notifications_updated_at ON pm.notifications;
CREATE TRIGGER trg_notifications_updated_at BEFORE UPDATE ON pm.notifications
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pm_budget_items_updated_at ON pm.pm_budget_items;
CREATE TRIGGER trg_pm_budget_items_updated_at BEFORE UPDATE ON pm.pm_budget_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_pm_tasks_updated_at ON pm.pm_tasks;
CREATE TRIGGER trg_pm_tasks_updated_at BEFORE UPDATE ON pm.pm_tasks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_approvals_updated_at ON pm.project_approvals;
CREATE TRIGGER trg_project_approvals_updated_at BEFORE UPDATE ON pm.project_approvals
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_benefits_updated_at ON pm.project_benefits;
CREATE TRIGGER trg_project_benefits_updated_at BEFORE UPDATE ON pm.project_benefits
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_documents_updated_at ON pm.project_documents;
CREATE TRIGGER trg_project_documents_updated_at BEFORE UPDATE ON pm.project_documents
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_expenses_updated_at ON pm.project_expenses;
CREATE TRIGGER trg_project_expenses_updated_at BEFORE UPDATE ON pm.project_expenses
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_members_updated_at ON pm.project_members;
CREATE TRIGGER trg_project_members_updated_at BEFORE UPDATE ON pm.project_members
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_milestones_updated_at ON pm.project_milestones;
CREATE TRIGGER trg_project_milestones_updated_at BEFORE UPDATE ON pm.project_milestones
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_phases_updated_at ON pm.project_phases;
CREATE TRIGGER trg_project_phases_updated_at BEFORE UPDATE ON pm.project_phases
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_reports_updated_at ON pm.project_reports;
CREATE TRIGGER trg_project_reports_updated_at BEFORE UPDATE ON pm.project_reports
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_resources_updated_at ON pm.project_resources;
CREATE TRIGGER trg_project_resources_updated_at BEFORE UPDATE ON pm.project_resources
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_risks_updated_at ON pm.project_risks;
CREATE TRIGGER trg_project_risks_updated_at BEFORE UPDATE ON pm.project_risks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_type_configs_updated_at ON pm.project_type_configs;
CREATE TRIGGER trg_project_type_configs_updated_at BEFORE UPDATE ON pm.project_type_configs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_projects_updated_at ON pm.projects;
CREATE TRIGGER trg_projects_updated_at BEFORE UPDATE ON pm.projects
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_quality_checks_updated_at ON pm.quality_checks;
CREATE TRIGGER trg_quality_checks_updated_at BEFORE UPDATE ON pm.quality_checks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_report_templates_updated_at ON pm.report_templates;
CREATE TRIGGER trg_report_templates_updated_at BEFORE UPDATE ON pm.report_templates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_risk_events_updated_at ON pm.risk_events;
CREATE TRIGGER trg_risk_events_updated_at BEFORE UPDATE ON pm.risk_events
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_risks_updated_at ON pm.risks;
CREATE TRIGGER trg_risks_updated_at BEFORE UPDATE ON pm.risks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_settlement_adjustments_updated_at ON pm.settlement_adjustments;
CREATE TRIGGER trg_settlement_adjustments_updated_at BEFORE UPDATE ON pm.settlement_adjustments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_settlement_items_updated_at ON pm.settlement_items;
CREATE TRIGGER trg_settlement_items_updated_at BEFORE UPDATE ON pm.settlement_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_settlements_updated_at ON pm.settlements;
CREATE TRIGGER trg_settlements_updated_at BEFORE UPDATE ON pm.settlements
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_federation_subgraphs_2026113_updated_at ON portal._deprecated_federation_subgraphs_20261130;
CREATE TRIGGER trg__deprecated_federation_subgraphs_2026113_updated_at BEFORE UPDATE ON portal._deprecated_federation_subgraphs_20261130
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_federation_transactions_2026_updated_at ON portal._deprecated_federation_transactions_20261130;
CREATE TRIGGER trg__deprecated_federation_transactions_2026_updated_at BEFORE UPDATE ON portal._deprecated_federation_transactions_20261130
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_portal_orchestration_plans_2_updated_at ON portal._deprecated_portal_orchestration_plans_20261130;
CREATE TRIGGER trg__deprecated_portal_orchestration_plans_2_updated_at BEFORE UPDATE ON portal._deprecated_portal_orchestration_plans_20261130
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_portal_persisted_queries_202_updated_at ON portal._deprecated_portal_persisted_queries_20261130;
CREATE TRIGGER trg__deprecated_portal_persisted_queries_202_updated_at BEFORE UPDATE ON portal._deprecated_portal_persisted_queries_20261130
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_portal_replay_requests_20261_updated_at ON portal._deprecated_portal_replay_requests_20261130;
CREATE TRIGGER trg__deprecated_portal_replay_requests_20261_updated_at BEFORE UPDATE ON portal._deprecated_portal_replay_requests_20261130
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_portal_streams_20261130_updated_at ON portal._deprecated_portal_streams_20261130;
CREATE TRIGGER trg__deprecated_portal_streams_20261130_updated_at BEFORE UPDATE ON portal._deprecated_portal_streams_20261130
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_faqs_updated_at ON portal.core_faqs;
CREATE TRIGGER trg_core_faqs_updated_at BEFORE UPDATE ON portal.core_faqs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_guide_progress_updated_at ON portal.core_guide_progress;
CREATE TRIGGER trg_core_guide_progress_updated_at BEFORE UPDATE ON portal.core_guide_progress
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_guides_updated_at ON portal.core_guides;
CREATE TRIGGER trg_core_guides_updated_at BEFORE UPDATE ON portal.core_guides
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_gateway_degradation_policies_updated_at ON portal.gateway_degradation_policies;
CREATE TRIGGER trg_gateway_degradation_policies_updated_at BEFORE UPDATE ON portal.gateway_degradation_policies
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_gateway_protocols_updated_at ON portal.gateway_protocols;
CREATE TRIGGER trg_gateway_protocols_updated_at BEFORE UPDATE ON portal.gateway_protocols
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_gateway_routes_updated_at ON portal.gateway_routes;
CREATE TRIGGER trg_gateway_routes_updated_at BEFORE UPDATE ON portal.gateway_routes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_accel_configs_updated_at ON portal.portal_accel_configs;
CREATE TRIGGER trg_portal_accel_configs_updated_at BEFORE UPDATE ON portal.portal_accel_configs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_acceleration_configs_updated_at ON portal.portal_acceleration_configs;
CREATE TRIGGER trg_portal_acceleration_configs_updated_at BEFORE UPDATE ON portal.portal_acceleration_configs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_access_policies_updated_at ON portal.portal_access_policies;
CREATE TRIGGER trg_portal_access_policies_updated_at BEFORE UPDATE ON portal.portal_access_policies
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_aggregation_configs_updated_at ON portal.portal_aggregation_configs;
CREATE TRIGGER trg_portal_aggregation_configs_updated_at BEFORE UPDATE ON portal.portal_aggregation_configs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_alert_thresholds_updated_at ON portal.portal_alert_thresholds;
CREATE TRIGGER trg_portal_alert_thresholds_updated_at BEFORE UPDATE ON portal.portal_alert_thresholds
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_auth_policies_updated_at ON portal.portal_auth_policies;
CREATE TRIGGER trg_portal_auth_policies_updated_at BEFORE UPDATE ON portal.portal_auth_policies
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_backpressure_configs_updated_at ON portal.portal_backpressure_configs;
CREATE TRIGGER trg_portal_backpressure_configs_updated_at BEFORE UPDATE ON portal.portal_backpressure_configs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_backpressure_states_updated_at ON portal.portal_backpressure_states;
CREATE TRIGGER trg_portal_backpressure_states_updated_at BEFORE UPDATE ON portal.portal_backpressure_states
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_cache_policies_updated_at ON portal.portal_cache_policies;
CREATE TRIGGER trg_portal_cache_policies_updated_at BEFORE UPDATE ON portal.portal_cache_policies
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_compatibility_policies_updated_at ON portal.portal_compatibility_policies;
CREATE TRIGGER trg_portal_compatibility_policies_updated_at BEFORE UPDATE ON portal.portal_compatibility_policies
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_compilation_rules_updated_at ON portal.portal_compilation_rules;
CREATE TRIGGER trg_portal_compilation_rules_updated_at BEFORE UPDATE ON portal.portal_compilation_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_dashboard_stats_updated_at ON portal.portal_dashboard_stats;
CREATE TRIGGER trg_portal_dashboard_stats_updated_at BEFORE UPDATE ON portal.portal_dashboard_stats
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_dedup_rules_updated_at ON portal.portal_dedup_rules;
CREATE TRIGGER trg_portal_dedup_rules_updated_at BEFORE UPDATE ON portal.portal_dedup_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_edge_functions_updated_at ON portal.portal_edge_functions;
CREATE TRIGGER trg_portal_edge_functions_updated_at BEFORE UPDATE ON portal.portal_edge_functions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_gateway_configs_updated_at ON portal.portal_gateway_configs;
CREATE TRIGGER trg_portal_gateway_configs_updated_at BEFORE UPDATE ON portal.portal_gateway_configs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_health_checks_updated_at ON portal.portal_health_checks;
CREATE TRIGGER trg_portal_health_checks_updated_at BEFORE UPDATE ON portal.portal_health_checks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_identity_policies_updated_at ON portal.portal_identity_policies;
CREATE TRIGGER trg_portal_identity_policies_updated_at BEFORE UPDATE ON portal.portal_identity_policies
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_masking_rules_updated_at ON portal.portal_masking_rules;
CREATE TRIGGER trg_portal_masking_rules_updated_at BEFORE UPDATE ON portal.portal_masking_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_push_stats_updated_at ON portal.portal_push_stats;
CREATE TRIGGER trg_portal_push_stats_updated_at BEFORE UPDATE ON portal.portal_push_stats
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_queue_configs_updated_at ON portal.portal_queue_configs;
CREATE TRIGGER trg_portal_queue_configs_updated_at BEFORE UPDATE ON portal.portal_queue_configs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_quick_actions_updated_at ON portal.portal_quick_actions;
CREATE TRIGGER trg_portal_quick_actions_updated_at BEFORE UPDATE ON portal.portal_quick_actions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_route_rules_updated_at ON portal.portal_route_rules;
CREATE TRIGGER trg_portal_route_rules_updated_at BEFORE UPDATE ON portal.portal_route_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_routing_rules_updated_at ON portal.portal_routing_rules;
CREATE TRIGGER trg_portal_routing_rules_updated_at BEFORE UPDATE ON portal.portal_routing_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_security_policies_updated_at ON portal.portal_security_policies;
CREATE TRIGGER trg_portal_security_policies_updated_at BEFORE UPDATE ON portal.portal_security_policies
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_subscription_channels_updated_at ON portal.portal_subscription_channels;
CREATE TRIGGER trg_portal_subscription_channels_updated_at BEFORE UPDATE ON portal.portal_subscription_channels
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_portal_todos_updated_at ON portal.portal_todos;
CREATE TRIGGER trg_portal_todos_updated_at BEFORE UPDATE ON portal.portal_todos
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__archive_core_workflow_instances_updated_at ON public._archive_core_workflow_instances;
CREATE TRIGGER trg__archive_core_workflow_instances_updated_at BEFORE UPDATE ON public._archive_core_workflow_instances
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__archive_core_workflow_versions_updated_at ON public._archive_core_workflow_versions;
CREATE TRIGGER trg__archive_core_workflow_versions_updated_at BEFORE UPDATE ON public._archive_core_workflow_versions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_qa_ehs_hazards_20261130_updated_at ON public._deprecated_qa_ehs_hazards_20261130;
CREATE TRIGGER trg__deprecated_qa_ehs_hazards_20261130_updated_at BEFORE UPDATE ON public._deprecated_qa_ehs_hazards_20261130
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_automation_rules_updated_at ON public.automation_rules;
CREATE TRIGGER trg_automation_rules_updated_at BEFORE UPDATE ON public.automation_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_automation_runs_updated_at ON public.automation_runs;
CREATE TRIGGER trg_automation_runs_updated_at BEFORE UPDATE ON public.automation_runs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_automation_variables_updated_at ON public.automation_variables;
CREATE TRIGGER trg_automation_variables_updated_at BEFORE UPDATE ON public.automation_variables
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_api_version_configs_updated_at ON public.core_api_version_configs;
CREATE TRIGGER trg_core_api_version_configs_updated_at BEFORE UPDATE ON public.core_api_version_configs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_dict_items_updated_at ON public.core_dict_items;
CREATE TRIGGER trg_core_dict_items_updated_at BEFORE UPDATE ON public.core_dict_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_dict_types_updated_at ON public.core_dict_types;
CREATE TRIGGER trg_core_dict_types_updated_at BEFORE UPDATE ON public.core_dict_types
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_doc_document_checkouts_updated_at ON public.core_doc_document_checkouts;
CREATE TRIGGER trg_core_doc_document_checkouts_updated_at BEFORE UPDATE ON public.core_doc_document_checkouts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_doc_document_collaborators_updated_at ON public.core_doc_document_collaborators;
CREATE TRIGGER trg_core_doc_document_collaborators_updated_at BEFORE UPDATE ON public.core_doc_document_collaborators
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_doc_document_comments_updated_at ON public.core_doc_document_comments;
CREATE TRIGGER trg_core_doc_document_comments_updated_at BEFORE UPDATE ON public.core_doc_document_comments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_doc_documents_updated_at ON public.core_doc_documents;
CREATE TRIGGER trg_core_doc_documents_updated_at BEFORE UPDATE ON public.core_doc_documents
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_doc_folders_updated_at ON public.core_doc_folders;
CREATE TRIGGER trg_core_doc_folders_updated_at BEFORE UPDATE ON public.core_doc_folders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_doc_templates_updated_at ON public.core_doc_templates;
CREATE TRIGGER trg_core_doc_templates_updated_at BEFORE UPDATE ON public.core_doc_templates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_doc_workspaces_updated_at ON public.core_doc_workspaces;
CREATE TRIGGER trg_core_doc_workspaces_updated_at BEFORE UPDATE ON public.core_doc_workspaces
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_email_queue_updated_at ON public.core_email_queue;
CREATE TRIGGER trg_core_email_queue_updated_at BEFORE UPDATE ON public.core_email_queue
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_files_updated_at ON public.core_files;
CREATE TRIGGER trg_core_files_updated_at BEFORE UPDATE ON public.core_files
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_finance_accounts_updated_at ON public.core_finance_accounts;
CREATE TRIGGER trg_core_finance_accounts_updated_at BEFORE UPDATE ON public.core_finance_accounts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_flow_categories_updated_at ON public.core_flow_categories;
CREATE TRIGGER trg_core_flow_categories_updated_at BEFORE UPDATE ON public.core_flow_categories
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_flow_delegates_updated_at ON public.core_flow_delegates;
CREATE TRIGGER trg_core_flow_delegates_updated_at BEFORE UPDATE ON public.core_flow_delegates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_flow_rules_updated_at ON public.core_flow_rules;
CREATE TRIGGER trg_core_flow_rules_updated_at BEFORE UPDATE ON public.core_flow_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_flow_variables_updated_at ON public.core_flow_variables;
CREATE TRIGGER trg_core_flow_variables_updated_at BEFORE UPDATE ON public.core_flow_variables
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_form_definitions_updated_at ON public.core_form_definitions;
CREATE TRIGGER trg_core_form_definitions_updated_at BEFORE UPDATE ON public.core_form_definitions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_form_instances_updated_at ON public.core_form_instances;
CREATE TRIGGER trg_core_form_instances_updated_at BEFORE UPDATE ON public.core_form_instances
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_geofences_updated_at ON public.core_geofences;
CREATE TRIGGER trg_core_geofences_updated_at BEFORE UPDATE ON public.core_geofences
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_master_data_refs_updated_at ON public.core_master_data_refs;
CREATE TRIGGER trg_core_master_data_refs_updated_at BEFORE UPDATE ON public.core_master_data_refs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_menu_groups_updated_at ON public.core_menu_groups;
CREATE TRIGGER trg_core_menu_groups_updated_at BEFORE UPDATE ON public.core_menu_groups
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_menus_updated_at ON public.core_menus;
CREATE TRIGGER trg_core_menus_updated_at BEFORE UPDATE ON public.core_menus
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_mf_registry_modules_updated_at ON public.core_mf_registry_modules;
CREATE TRIGGER trg_core_mf_registry_modules_updated_at BEFORE UPDATE ON public.core_mf_registry_modules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_notification_digests_updated_at ON public.core_notification_digests;
CREATE TRIGGER trg_core_notification_digests_updated_at BEFORE UPDATE ON public.core_notification_digests
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_notification_groups_updated_at ON public.core_notification_groups;
CREATE TRIGGER trg_core_notification_groups_updated_at BEFORE UPDATE ON public.core_notification_groups
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_notification_providers_updated_at ON public.core_notification_providers;
CREATE TRIGGER trg_core_notification_providers_updated_at BEFORE UPDATE ON public.core_notification_providers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_notification_scheduled_updated_at ON public.core_notification_scheduled;
CREATE TRIGGER trg_core_notification_scheduled_updated_at BEFORE UPDATE ON public.core_notification_scheduled
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_notification_templates_updated_at ON public.core_notification_templates;
CREATE TRIGGER trg_core_notification_templates_updated_at BEFORE UPDATE ON public.core_notification_templates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_notification_topics_updated_at ON public.core_notification_topics;
CREATE TRIGGER trg_core_notification_topics_updated_at BEFORE UPDATE ON public.core_notification_topics
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_notification_webhooks_updated_at ON public.core_notification_webhooks;
CREATE TRIGGER trg_core_notification_webhooks_updated_at BEFORE UPDATE ON public.core_notification_webhooks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_reports_updated_at ON public.core_reports;
CREATE TRIGGER trg_core_reports_updated_at BEFORE UPDATE ON public.core_reports
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_roles_updated_at ON public.core_roles;
CREATE TRIGGER trg_core_roles_updated_at BEFORE UPDATE ON public.core_roles
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_tenant_settings_updated_at ON public.core_tenant_settings;
CREATE TRIGGER trg_core_tenant_settings_updated_at BEFORE UPDATE ON public.core_tenant_settings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_tenants_updated_at ON public.core_tenants;
CREATE TRIGGER trg_core_tenants_updated_at BEFORE UPDATE ON public.core_tenants
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_tickets_updated_at ON public.core_tickets;
CREATE TRIGGER trg_core_tickets_updated_at BEFORE UPDATE ON public.core_tickets
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_user_company_scopes_updated_at ON public.core_user_company_scopes;
CREATE TRIGGER trg_core_user_company_scopes_updated_at BEFORE UPDATE ON public.core_user_company_scopes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_workflow_instances_updated_at ON public.core_workflow_instances;
CREATE TRIGGER trg_core_workflow_instances_updated_at BEFORE UPDATE ON public.core_workflow_instances
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_workflow_tasks_updated_at ON public.core_workflow_tasks;
CREATE TRIGGER trg_core_workflow_tasks_updated_at BEFORE UPDATE ON public.core_workflow_tasks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_workflow_versions_updated_at ON public.core_workflow_versions;
CREATE TRIGGER trg_core_workflow_versions_updated_at BEFORE UPDATE ON public.core_workflow_versions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_workflows_updated_at ON public.core_workflows;
CREATE TRIGGER trg_core_workflows_updated_at BEFORE UPDATE ON public.core_workflows
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_monitor_thresholds_updated_at ON public.monitor_thresholds;
CREATE TRIGGER trg_monitor_thresholds_updated_at BEFORE UPDATE ON public.monitor_thresholds
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lab_inspection_reports_updated_at ON public.qa_lab_inspection_reports;
CREATE TRIGGER trg_qa_lab_inspection_reports_updated_at BEFORE UPDATE ON public.qa_lab_inspection_reports
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lab_instruments_updated_at ON public.qa_lab_instruments;
CREATE TRIGGER trg_qa_lab_instruments_updated_at BEFORE UPDATE ON public.qa_lab_instruments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lab_processes_updated_at ON public.qa_lab_processes;
CREATE TRIGGER trg_qa_lab_processes_updated_at BEFORE UPDATE ON public.qa_lab_processes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lab_samples_updated_at ON public.qa_lab_samples;
CREATE TRIGGER trg_qa_lab_samples_updated_at BEFORE UPDATE ON public.qa_lab_samples
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_lab_tasks_updated_at ON public.qa_lab_tasks;
CREATE TRIGGER trg_qa_lab_tasks_updated_at BEFORE UPDATE ON public.qa_lab_tasks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_search_recent_updated_at ON public.search_recent;
CREATE TRIGGER trg_search_recent_updated_at BEFORE UPDATE ON public.search_recent
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_subscriptions_updated_at ON public.subscriptions;
CREATE TRIGGER trg_subscriptions_updated_at BEFORE UPDATE ON public.subscriptions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg__deprecated_qa_ehs_hazards_20261130_updated_at ON qms._deprecated_qa_ehs_hazards_20261130;
CREATE TRIGGER trg__deprecated_qa_ehs_hazards_20261130_updated_at BEFORE UPDATE ON qms._deprecated_qa_ehs_hazards_20261130
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_alert_rules_updated_at ON qms.qa_alert_rules;
CREATE TRIGGER trg_qa_alert_rules_updated_at BEFORE UPDATE ON qms.qa_alert_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_apqp_phases_updated_at ON qms.qa_apqp_phases;
CREATE TRIGGER trg_qa_apqp_phases_updated_at BEFORE UPDATE ON qms.qa_apqp_phases
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_apqp_projects_updated_at ON qms.qa_apqp_projects;
CREATE TRIGGER trg_qa_apqp_projects_updated_at BEFORE UPDATE ON qms.qa_apqp_projects
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_apqp_risks_updated_at ON qms.qa_apqp_risks;
CREATE TRIGGER trg_qa_apqp_risks_updated_at BEFORE UPDATE ON qms.qa_apqp_risks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_apqp_tasks_updated_at ON qms.qa_apqp_tasks;
CREATE TRIGGER trg_qa_apqp_tasks_updated_at BEFORE UPDATE ON qms.qa_apqp_tasks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_audit_findings_updated_at ON qms.qa_audit_findings;
CREATE TRIGGER trg_qa_audit_findings_updated_at BEFORE UPDATE ON qms.qa_audit_findings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_audit_plans_updated_at ON qms.qa_audit_plans;
CREATE TRIGGER trg_qa_audit_plans_updated_at BEFORE UPDATE ON qms.qa_audit_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_audit_tasks_updated_at ON qms.qa_audit_tasks;
CREATE TRIGGER trg_qa_audit_tasks_updated_at BEFORE UPDATE ON qms.qa_audit_tasks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_corrective_actions_updated_at ON qms.qa_corrective_actions;
CREATE TRIGGER trg_qa_corrective_actions_updated_at BEFORE UPDATE ON qms.qa_corrective_actions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_eightd_reports_updated_at ON qms.qa_eightd_reports;
CREATE TRIGGER trg_qa_eightd_reports_updated_at BEFORE UPDATE ON qms.qa_eightd_reports
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_fmea_analyses_updated_at ON qms.qa_fmea_analyses;
CREATE TRIGGER trg_qa_fmea_analyses_updated_at BEFORE UPDATE ON qms.qa_fmea_analyses
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_fmea_items_updated_at ON qms.qa_fmea_items;
CREATE TRIGGER trg_qa_fmea_items_updated_at BEFORE UPDATE ON qms.qa_fmea_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_inspection_items_updated_at ON qms.qa_inspection_items;
CREATE TRIGGER trg_qa_inspection_items_updated_at BEFORE UPDATE ON qms.qa_inspection_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_inspection_plans_updated_at ON qms.qa_inspection_plans;
CREATE TRIGGER trg_qa_inspection_plans_updated_at BEFORE UPDATE ON qms.qa_inspection_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_qms_sync_records_updated_at ON qms.qa_qms_sync_records;
CREATE TRIGGER trg_qa_qms_sync_records_updated_at BEFORE UPDATE ON qms.qa_qms_sync_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_quality_costs_updated_at ON qms.qa_quality_costs;
CREATE TRIGGER trg_qa_quality_costs_updated_at BEFORE UPDATE ON qms.qa_quality_costs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_quality_inspections_updated_at ON qms.qa_quality_inspections;
CREATE TRIGGER trg_qa_quality_inspections_updated_at BEFORE UPDATE ON qms.qa_quality_inspections
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_quality_issues_updated_at ON qms.qa_quality_issues;
CREATE TRIGGER trg_qa_quality_issues_updated_at BEFORE UPDATE ON qms.qa_quality_issues
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_sampling_plans_updated_at ON qms.qa_sampling_plans;
CREATE TRIGGER trg_qa_sampling_plans_updated_at BEFORE UPDATE ON qms.qa_sampling_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_spc_charts_updated_at ON qms.qa_spc_charts;
CREATE TRIGGER trg_qa_spc_charts_updated_at BEFORE UPDATE ON qms.qa_spc_charts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_qa_standards_updated_at ON qms.qa_standards;
CREATE TRIGGER trg_qa_standards_updated_at BEFORE UPDATE ON qms.qa_standards
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_quality_standards_updated_at ON qms.quality_standards;
CREATE TRIGGER trg_quality_standards_updated_at BEFORE UPDATE ON qms.quality_standards
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_bugs_updated_at ON rd.bugs;
CREATE TRIGGER trg_bugs_updated_at BEFORE UPDATE ON rd.bugs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_builds_updated_at ON rd.builds;
CREATE TRIGGER trg_builds_updated_at BEFORE UPDATE ON rd.builds
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_deploys_updated_at ON rd.deploys;
CREATE TRIGGER trg_deploys_updated_at BEFORE UPDATE ON rd.deploys
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_test_cases_updated_at ON rd.test_cases;
CREATE TRIGGER trg_test_cases_updated_at BEFORE UPDATE ON rd.test_cases
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_change_orders_updated_at ON rs.change_orders;
CREATE TRIGGER trg_change_orders_updated_at BEFORE UPDATE ON rs.change_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_change_requests_updated_at ON rs.change_requests;
CREATE TRIGGER trg_change_requests_updated_at BEFORE UPDATE ON rs.change_requests
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_document_relations_updated_at ON rs.document_relations;
CREATE TRIGGER trg_document_relations_updated_at BEFORE UPDATE ON rs.document_relations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_experiments_updated_at ON rs.experiments;
CREATE TRIGGER trg_experiments_updated_at BEFORE UPDATE ON rs.experiments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_formula_versions_updated_at ON rs.formula_versions;
CREATE TRIGGER trg_formula_versions_updated_at BEFORE UPDATE ON rs.formula_versions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_formulas_updated_at ON rs.formulas;
CREATE TRIGGER trg_formulas_updated_at BEFORE UPDATE ON rs.formulas
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_module_settings_updated_at ON rs.module_settings;
CREATE TRIGGER trg_module_settings_updated_at BEFORE UPDATE ON rs.module_settings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_patents_updated_at ON rs.patents;
CREATE TRIGGER trg_patents_updated_at BEFORE UPDATE ON rs.patents
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_members_updated_at ON rs.project_members;
CREATE TRIGGER trg_project_members_updated_at BEFORE UPDATE ON rs.project_members
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_milestones_updated_at ON rs.project_milestones;
CREATE TRIGGER trg_project_milestones_updated_at BEFORE UPDATE ON rs.project_milestones
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_project_phases_updated_at ON rs.project_phases;
CREATE TRIGGER trg_project_phases_updated_at BEFORE UPDATE ON rs.project_phases
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_projects_updated_at ON rs.projects;
CREATE TRIGGER trg_projects_updated_at BEFORE UPDATE ON rs.projects
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_research_costs_updated_at ON rs.research_costs;
CREATE TRIGGER trg_research_costs_updated_at BEFORE UPDATE ON rs.research_costs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_rs_experiments_updated_at ON rs.rs_experiments;
CREATE TRIGGER trg_rs_experiments_updated_at BEFORE UPDATE ON rs.rs_experiments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_rs_formulas_updated_at ON rs.rs_formulas;
CREATE TRIGGER trg_rs_formulas_updated_at BEFORE UPDATE ON rs.rs_formulas
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_rs_projects_updated_at ON rs.rs_projects;
CREATE TRIGGER trg_rs_projects_updated_at BEFORE UPDATE ON rs.rs_projects
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_incoming_inspections_updated_at ON scm.incoming_inspections;
CREATE TRIGGER trg_incoming_inspections_updated_at BEFORE UPDATE ON scm.incoming_inspections
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_incoming_notices_updated_at ON scm.incoming_notices;
CREATE TRIGGER trg_incoming_notices_updated_at BEFORE UPDATE ON scm.incoming_notices
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_incoming_return_followups_updated_at ON scm.incoming_return_followups;
CREATE TRIGGER trg_incoming_return_followups_updated_at BEFORE UPDATE ON scm.incoming_return_followups
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_incoming_return_orders_updated_at ON scm.incoming_return_orders;
CREATE TRIGGER trg_incoming_return_orders_updated_at BEFORE UPDATE ON scm.incoming_return_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_inspection_records_updated_at ON scm.inspection_records;
CREATE TRIGGER trg_inspection_records_updated_at BEFORE UPDATE ON scm.inspection_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_module_settings_updated_at ON scm.module_settings;
CREATE TRIGGER trg_module_settings_updated_at BEFORE UPDATE ON scm.module_settings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mrp_plans_updated_at ON scm.mrp_plans;
CREATE TRIGGER trg_mrp_plans_updated_at BEFORE UPDATE ON scm.mrp_plans
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_mrp_suggestions_updated_at ON scm.mrp_suggestions;
CREATE TRIGGER trg_mrp_suggestions_updated_at BEFORE UPDATE ON scm.mrp_suggestions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_order_delay_followups_updated_at ON scm.order_delay_followups;
CREATE TRIGGER trg_order_delay_followups_updated_at BEFORE UPDATE ON scm.order_delay_followups
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_po_health_actions_updated_at ON scm.po_health_actions;
CREATE TRIGGER trg_po_health_actions_updated_at BEFORE UPDATE ON scm.po_health_actions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_po_health_alert_prefs_updated_at ON scm.po_health_alert_prefs;
CREATE TRIGGER trg_po_health_alert_prefs_updated_at BEFORE UPDATE ON scm.po_health_alert_prefs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_po_health_supplier_receipts_updated_at ON scm.po_health_supplier_receipts;
CREATE TRIGGER trg_po_health_supplier_receipts_updated_at BEFORE UPDATE ON scm.po_health_supplier_receipts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_price_comparisons_updated_at ON scm.price_comparisons;
CREATE TRIGGER trg_price_comparisons_updated_at BEFORE UPDATE ON scm.price_comparisons
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_price_negotiation_tasks_updated_at ON scm.price_negotiation_tasks;
CREATE TRIGGER trg_price_negotiation_tasks_updated_at BEFORE UPDATE ON scm.price_negotiation_tasks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_purchase_contracts_updated_at ON scm.purchase_contracts;
CREATE TRIGGER trg_purchase_contracts_updated_at BEFORE UPDATE ON scm.purchase_contracts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_purchase_inquiries_updated_at ON scm.purchase_inquiries;
CREATE TRIGGER trg_purchase_inquiries_updated_at BEFORE UPDATE ON scm.purchase_inquiries
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_purchase_inquiry_suppliers_updated_at ON scm.purchase_inquiry_suppliers;
CREATE TRIGGER trg_purchase_inquiry_suppliers_updated_at BEFORE UPDATE ON scm.purchase_inquiry_suppliers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_purchase_items_updated_at ON scm.purchase_items;
CREATE TRIGGER trg_purchase_items_updated_at BEFORE UPDATE ON scm.purchase_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_purchase_order_items_updated_at ON scm.purchase_order_items;
CREATE TRIGGER trg_purchase_order_items_updated_at BEFORE UPDATE ON scm.purchase_order_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_purchase_orders_updated_at ON scm.purchase_orders;
CREATE TRIGGER trg_purchase_orders_updated_at BEFORE UPDATE ON scm.purchase_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_purchase_requisition_items_updated_at ON scm.purchase_requisition_items;
CREATE TRIGGER trg_purchase_requisition_items_updated_at BEFORE UPDATE ON scm.purchase_requisition_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_purchase_requisitions_updated_at ON scm.purchase_requisitions;
CREATE TRIGGER trg_purchase_requisitions_updated_at BEFORE UPDATE ON scm.purchase_requisitions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_quota_allocation_batches_updated_at ON scm.quota_allocation_batches;
CREATE TRIGGER trg_quota_allocation_batches_updated_at BEFORE UPDATE ON scm.quota_allocation_batches
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_scm_master_data_refs_updated_at ON scm.scm_master_data_refs;
CREATE TRIGGER trg_scm_master_data_refs_updated_at BEFORE UPDATE ON scm.scm_master_data_refs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_srm_supplier_snapshots_updated_at ON scm.srm_supplier_snapshots;
CREATE TRIGGER trg_srm_supplier_snapshots_updated_at BEFORE UPDATE ON scm.srm_supplier_snapshots
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_admissions_updated_at ON scm.supplier_admissions;
CREATE TRIGGER trg_supplier_admissions_updated_at BEFORE UPDATE ON scm.supplier_admissions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_blacklists_updated_at ON scm.supplier_blacklists;
CREATE TRIGGER trg_supplier_blacklists_updated_at BEFORE UPDATE ON scm.supplier_blacklists
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_block_events_updated_at ON scm.supplier_block_events;
CREATE TRIGGER trg_supplier_block_events_updated_at BEFORE UPDATE ON scm.supplier_block_events
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_cert_escalations_updated_at ON scm.supplier_cert_escalations;
CREATE TRIGGER trg_supplier_cert_escalations_updated_at BEFORE UPDATE ON scm.supplier_cert_escalations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_certificate_requests_updated_at ON scm.supplier_certificate_requests;
CREATE TRIGGER trg_supplier_certificate_requests_updated_at BEFORE UPDATE ON scm.supplier_certificate_requests
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_certificates_updated_at ON scm.supplier_certificates;
CREATE TRIGGER trg_supplier_certificates_updated_at BEFORE UPDATE ON scm.supplier_certificates
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_delivery_appointments_updated_at ON scm.supplier_delivery_appointments;
CREATE TRIGGER trg_supplier_delivery_appointments_updated_at BEFORE UPDATE ON scm.supplier_delivery_appointments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_evaluations_updated_at ON scm.supplier_evaluations;
CREATE TRIGGER trg_supplier_evaluations_updated_at BEFORE UPDATE ON scm.supplier_evaluations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_exits_updated_at ON scm.supplier_exits;
CREATE TRIGGER trg_supplier_exits_updated_at BEFORE UPDATE ON scm.supplier_exits
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_freeze_dispositions_updated_at ON scm.supplier_freeze_dispositions;
CREATE TRIGGER trg_supplier_freeze_dispositions_updated_at BEFORE UPDATE ON scm.supplier_freeze_dispositions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_freeze_records_updated_at ON scm.supplier_freeze_records;
CREATE TRIGGER trg_supplier_freeze_records_updated_at BEFORE UPDATE ON scm.supplier_freeze_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_freeze_reviews_updated_at ON scm.supplier_freeze_reviews;
CREATE TRIGGER trg_supplier_freeze_reviews_updated_at BEFORE UPDATE ON scm.supplier_freeze_reviews
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_products_updated_at ON scm.supplier_products;
CREATE TRIGGER trg_supplier_products_updated_at BEFORE UPDATE ON scm.supplier_products
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_quotes_updated_at ON scm.supplier_quotes;
CREATE TRIGGER trg_supplier_quotes_updated_at BEFORE UPDATE ON scm.supplier_quotes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_switch_executions_updated_at ON scm.supplier_switch_executions;
CREATE TRIGGER trg_supplier_switch_executions_updated_at BEFORE UPDATE ON scm.supplier_switch_executions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_switch_shortlists_updated_at ON scm.supplier_switch_shortlists;
CREATE TRIGGER trg_supplier_switch_shortlists_updated_at BEFORE UPDATE ON scm.supplier_switch_shortlists
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_suppliers_updated_at ON scm.suppliers;
CREATE TRIGGER trg_suppliers_updated_at BEFORE UPDATE ON scm.suppliers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_sync_logs_updated_at ON scm.sync_logs;
CREATE TRIGGER trg_sync_logs_updated_at BEFORE UPDATE ON scm.sync_logs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_sync_records_updated_at ON scm.sync_records;
CREATE TRIGGER trg_sync_records_updated_at BEFORE UPDATE ON scm.sync_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_wms_inbound_order_snapshots_updated_at ON scm.wms_inbound_order_snapshots;
CREATE TRIGGER trg_wms_inbound_order_snapshots_updated_at BEFORE UPDATE ON scm.wms_inbound_order_snapshots
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_wms_inventory_snapshots_updated_at ON scm.wms_inventory_snapshots;
CREATE TRIGGER trg_wms_inventory_snapshots_updated_at BEFORE UPDATE ON scm.wms_inventory_snapshots
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_wms_outbound_order_snapshots_updated_at ON scm.wms_outbound_order_snapshots;
CREATE TRIGGER trg_wms_outbound_order_snapshots_updated_at BEFORE UPDATE ON scm.wms_outbound_order_snapshots
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_wms_replenishment_suggestion_snapshots_updated_at ON scm.wms_replenishment_suggestion_snapshots;
CREATE TRIGGER trg_wms_replenishment_suggestion_snapshots_updated_at BEFORE UPDATE ON scm.wms_replenishment_suggestion_snapshots
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_bid_requests_updated_at ON srm.bid_requests;
CREATE TRIGGER trg_bid_requests_updated_at BEFORE UPDATE ON srm.bid_requests
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_biddings_updated_at ON srm.biddings;
CREATE TRIGGER trg_biddings_updated_at BEFORE UPDATE ON srm.biddings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_bids_updated_at ON srm.bids;
CREATE TRIGGER trg_bids_updated_at BEFORE UPDATE ON srm.bids
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_contract_terms_updated_at ON srm.contract_terms;
CREATE TRIGGER trg_contract_terms_updated_at BEFORE UPDATE ON srm.contract_terms
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_inquiries_updated_at ON srm.inquiries;
CREATE TRIGGER trg_inquiries_updated_at BEFORE UPDATE ON srm.inquiries
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_purchase_orders_updated_at ON srm.purchase_orders;
CREATE TRIGGER trg_purchase_orders_updated_at BEFORE UPDATE ON srm.purchase_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_quotations_updated_at ON srm.quotations;
CREATE TRIGGER trg_quotations_updated_at BEFORE UPDATE ON srm.quotations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_scm_supplier_snapshots_updated_at ON srm.scm_supplier_snapshots;
CREATE TRIGGER trg_scm_supplier_snapshots_updated_at BEFORE UPDATE ON srm.scm_supplier_snapshots
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_scoring_dimensions_updated_at ON srm.scoring_dimensions;
CREATE TRIGGER trg_scoring_dimensions_updated_at BEFORE UPDATE ON srm.scoring_dimensions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_categories_updated_at ON srm.supplier_categories;
CREATE TRIGGER trg_supplier_categories_updated_at BEFORE UPDATE ON srm.supplier_categories
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_contracts_updated_at ON srm.supplier_contracts;
CREATE TRIGGER trg_supplier_contracts_updated_at BEFORE UPDATE ON srm.supplier_contracts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_evaluations_updated_at ON srm.supplier_evaluations;
CREATE TRIGGER trg_supplier_evaluations_updated_at BEFORE UPDATE ON srm.supplier_evaluations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_performance_updated_at ON srm.supplier_performance;
CREATE TRIGGER trg_supplier_performance_updated_at BEFORE UPDATE ON srm.supplier_performance
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_supplier_products_updated_at ON srm.supplier_products;
CREATE TRIGGER trg_supplier_products_updated_at BEFORE UPDATE ON srm.supplier_products
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_suppliers_updated_at ON srm.suppliers;
CREATE TRIGGER trg_suppliers_updated_at BEFORE UPDATE ON srm.suppliers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_tender_awards_updated_at ON srm.tender_awards;
CREATE TRIGGER trg_tender_awards_updated_at BEFORE UPDATE ON srm.tender_awards
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_tender_bids_updated_at ON srm.tender_bids;
CREATE TRIGGER trg_tender_bids_updated_at BEFORE UPDATE ON srm.tender_bids
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_tenders_updated_at ON srm.tenders;
CREATE TRIGGER trg_tenders_updated_at BEFORE UPDATE ON srm.tenders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_ticket_sla_policies_updated_at ON ticket.core_ticket_sla_policies;
CREATE TRIGGER trg_core_ticket_sla_policies_updated_at BEFORE UPDATE ON ticket.core_ticket_sla_policies
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_core_tickets_updated_at ON ticket.core_tickets;
CREATE TRIGGER trg_core_tickets_updated_at BEFORE UPDATE ON ticket.core_tickets
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_ticket_attachments_updated_at ON ticket.ticket_attachments;
CREATE TRIGGER trg_ticket_attachments_updated_at BEFORE UPDATE ON ticket.ticket_attachments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_ticket_automation_rules_updated_at ON ticket.ticket_automation_rules;
CREATE TRIGGER trg_ticket_automation_rules_updated_at BEFORE UPDATE ON ticket.ticket_automation_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_ticket_knowledge_articles_updated_at ON ticket.ticket_knowledge_articles;
CREATE TRIGGER trg_ticket_knowledge_articles_updated_at BEFORE UPDATE ON ticket.ticket_knowledge_articles
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_tms_carriers_updated_at ON tms.tms_carriers;
CREATE TRIGGER trg_tms_carriers_updated_at BEFORE UPDATE ON tms.tms_carriers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_tms_drivers_updated_at ON tms.tms_drivers;
CREATE TRIGGER trg_tms_drivers_updated_at BEFORE UPDATE ON tms.tms_drivers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_tms_routes_updated_at ON tms.tms_routes;
CREATE TRIGGER trg_tms_routes_updated_at BEFORE UPDATE ON tms.tms_routes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_tms_shipments_updated_at ON tms.tms_shipments;
CREATE TRIGGER trg_tms_shipments_updated_at BEFORE UPDATE ON tms.tms_shipments
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_tms_vehicles_updated_at ON tms.tms_vehicles;
CREATE TRIGGER trg_tms_vehicles_updated_at BEFORE UPDATE ON tms.tms_vehicles
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_inter_module_sync_updated_at ON unified_core.inter_module_sync;
CREATE TRIGGER trg_inter_module_sync_updated_at BEFORE UPDATE ON unified_core.inter_module_sync
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_alerts_updated_at ON wms.alerts;
CREATE TRIGGER trg_alerts_updated_at BEFORE UPDATE ON wms.alerts
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_batches_updated_at ON wms.batches;
CREATE TRIGGER trg_batches_updated_at BEFORE UPDATE ON wms.batches
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_cycle_count_configs_updated_at ON wms.cycle_count_configs;
CREATE TRIGGER trg_cycle_count_configs_updated_at BEFORE UPDATE ON wms.cycle_count_configs
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_discrepancy_records_updated_at ON wms.discrepancy_records;
CREATE TRIGGER trg_discrepancy_records_updated_at BEFORE UPDATE ON wms.discrepancy_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_inbound_order_items_updated_at ON wms.inbound_order_items;
CREATE TRIGGER trg_inbound_order_items_updated_at BEFORE UPDATE ON wms.inbound_order_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_inbound_orders_updated_at ON wms.inbound_orders;
CREATE TRIGGER trg_inbound_orders_updated_at BEFORE UPDATE ON wms.inbound_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_inventory_updated_at ON wms.inventory;
CREATE TRIGGER trg_inventory_updated_at BEFORE UPDATE ON wms.inventory
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_inventory_alert_records_updated_at ON wms.inventory_alert_records;
CREATE TRIGGER trg_inventory_alert_records_updated_at BEFORE UPDATE ON wms.inventory_alert_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_inventory_alert_rules_updated_at ON wms.inventory_alert_rules;
CREATE TRIGGER trg_inventory_alert_rules_updated_at BEFORE UPDATE ON wms.inventory_alert_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_inventory_movements_updated_at ON wms.inventory_movements;
CREATE TRIGGER trg_inventory_movements_updated_at BEFORE UPDATE ON wms.inventory_movements
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_locations_updated_at ON wms.locations;
CREATE TRIGGER trg_locations_updated_at BEFORE UPDATE ON wms.locations
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_outbound_order_items_updated_at ON wms.outbound_order_items;
CREATE TRIGGER trg_outbound_order_items_updated_at BEFORE UPDATE ON wms.outbound_order_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_outbound_orders_updated_at ON wms.outbound_orders;
CREATE TRIGGER trg_outbound_orders_updated_at BEFORE UPDATE ON wms.outbound_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_picking_policy_updated_at ON wms.picking_policy;
CREATE TRIGGER trg_picking_policy_updated_at BEFORE UPDATE ON wms.picking_policy
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_purchase_order_snapshots_updated_at ON wms.purchase_order_snapshots;
CREATE TRIGGER trg_purchase_order_snapshots_updated_at BEFORE UPDATE ON wms.purchase_order_snapshots
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_replenishment_order_items_updated_at ON wms.replenishment_order_items;
CREATE TRIGGER trg_replenishment_order_items_updated_at BEFORE UPDATE ON wms.replenishment_order_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_replenishment_orders_updated_at ON wms.replenishment_orders;
CREATE TRIGGER trg_replenishment_orders_updated_at BEFORE UPDATE ON wms.replenishment_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_replenishment_rules_updated_at ON wms.replenishment_rules;
CREATE TRIGGER trg_replenishment_rules_updated_at BEFORE UPDATE ON wms.replenishment_rules
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_replenishment_suggestions_updated_at ON wms.replenishment_suggestions;
CREATE TRIGGER trg_replenishment_suggestions_updated_at BEFORE UPDATE ON wms.replenishment_suggestions
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_safety_stock_settings_updated_at ON wms.safety_stock_settings;
CREATE TRIGGER trg_safety_stock_settings_updated_at BEFORE UPDATE ON wms.safety_stock_settings
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_serial_numbers_updated_at ON wms.serial_numbers;
CREATE TRIGGER trg_serial_numbers_updated_at BEFORE UPDATE ON wms.serial_numbers
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_stock_take_items_updated_at ON wms.stock_take_items;
CREATE TRIGGER trg_stock_take_items_updated_at BEFORE UPDATE ON wms.stock_take_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_stock_takes_updated_at ON wms.stock_takes;
CREATE TRIGGER trg_stock_takes_updated_at BEFORE UPDATE ON wms.stock_takes
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_sync_records_updated_at ON wms.sync_records;
CREATE TRIGGER trg_sync_records_updated_at BEFORE UPDATE ON wms.sync_records
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_transfer_order_items_updated_at ON wms.transfer_order_items;
CREATE TRIGGER trg_transfer_order_items_updated_at BEFORE UPDATE ON wms.transfer_order_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_transfer_orders_updated_at ON wms.transfer_orders;
CREATE TRIGGER trg_transfer_orders_updated_at BEFORE UPDATE ON wms.transfer_orders
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_warehouses_updated_at ON wms.warehouses;
CREATE TRIGGER trg_warehouses_updated_at BEFORE UPDATE ON wms.warehouses
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_wave_pick_items_updated_at ON wms.wave_pick_items;
CREATE TRIGGER trg_wave_pick_items_updated_at BEFORE UPDATE ON wms.wave_pick_items
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();
DROP TRIGGER IF EXISTS trg_wave_picks_updated_at ON wms.wave_picks;
CREATE TRIGGER trg_wave_picks_updated_at BEFORE UPDATE ON wms.wave_picks
  FOR EACH ROW EXECUTE FUNCTION public.fn_set_updated_at();

-- ---------- 2. 未验证 CHECK 补 VALIDATE ----------

ALTER TABLE ehs.qa_ehs_accidents VALIDATE CONSTRAINT ck_ehs_accidents_severity_codes;
ALTER TABLE ehs.qa_ehs_accidents VALIDATE CONSTRAINT ck_ehs_accidents_type_codes;
ALTER TABLE ehs.qa_ehs_environment_monitors VALIDATE CONSTRAINT ck_qa_ehs_environment_monitors_monitor_type_codes;
ALTER TABLE erp.assets VALIDATE CONSTRAINT ck_assets_category_codes;
ALTER TABLE erp.materials VALIDATE CONSTRAINT ck_materials_category_codes;
ALTER TABLE gis.factory_maps VALIDATE CONSTRAINT ck_factory_maps_status_frozen;
ALTER TABLE hrm.contracts VALIDATE CONSTRAINT ck_hrm_contracts_status_standard;
ALTER TABLE lims.qa_lab_processes VALIDATE CONSTRAINT ck_qa_lab_processes_status_frozen;
ALTER TABLE lims.qa_lims_analytes VALIDATE CONSTRAINT ck_qa_lims_analytes_status_frozen;
ALTER TABLE lims.qa_lims_sample_barcodes VALIDATE CONSTRAINT ck_sample_barcodes_status_codes;
ALTER TABLE lims.qa_lims_uncertainty_projects VALIDATE CONSTRAINT ck_qa_lims_uncertainty_projects_status_codes;
ALTER TABLE mes.process_flows VALIDATE CONSTRAINT ck_process_flows_unit_codes;
ALTER TABLE pdm.pdm_bom_items VALIDATE CONSTRAINT ck_pdm_bom_items_unit_codes;
ALTER TABLE pdm.pdm_production_batches VALIDATE CONSTRAINT ck_pdm_production_batches_unit_codes;
ALTER TABLE pm.project_risks VALIDATE CONSTRAINT ck_project_risks_status_standard;
ALTER TABLE public.core_workflows VALIDATE CONSTRAINT ck_core_workflows_status_standard;
ALTER TABLE rd.test_cases VALIDATE CONSTRAINT ck_test_cases_case_type_codes;
ALTER TABLE rd.test_cases VALIDATE CONSTRAINT ck_test_cases_status_codes;
ALTER TABLE rs.change_orders VALIDATE CONSTRAINT ck_change_orders_status_standard;
ALTER TABLE rs.rs_experiments VALIDATE CONSTRAINT ck_rs_experiments_status_codes;
ALTER TABLE scm.supplier_delivery_appointments VALIDATE CONSTRAINT ck_supplier_delivery_appointments_delivery_method_codes;
ALTER TABLE srm.supplier_contracts VALIDATE CONSTRAINT ck_supplier_contracts_contract_type_codes;
ALTER TABLE srm.supplier_products VALIDATE CONSTRAINT ck_supplier_products_category_codes;
ALTER TABLE srm.supplier_products VALIDATE CONSTRAINT ck_supplier_products_currency_codes;
ALTER TABLE srm.supplier_products VALIDATE CONSTRAINT ck_supplier_products_status_codes;
ALTER TABLE ticket.core_tickets VALIDATE CONSTRAINT ck_core_tickets_status_standard;

-- ---------- 6.1 tenant_id 默认值清零（补漏：gen_random_uuid 型） ----------
-- 审计口径是「tenant_id 有默认值即缺陷」：这 4 张表的默认值不是固定租户而是
-- gen_random_uuid()，比固定默认更危险——漏传 tenant_id 会写入随机租户号。
ALTER TABLE ai.analysis_results ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ai.document_chunks ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ai.qa_history ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE mobile.push_config ALTER COLUMN tenant_id DROP DEFAULT;

-- ---------- 3. 金额列 float/double -> numeric(18,4) ----------

DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'erp'
       AND table_name   = 'assets'
       AND column_name  = 'current_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE erp.assets ALTER COLUMN current_value TYPE numeric(18,4) USING round(current_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'erp'
       AND table_name   = 'assets'
       AND column_name  = 'purchase_price'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE erp.assets ALTER COLUMN purchase_price TYPE numeric(18,4) USING round(purchase_price::numeric, 4);
  END IF;
END $$;
-- erp.fixed_assets 的两个生成列（net_value / monthly_depreciation）依赖下列金额列，
-- 直接 ALTER TYPE 会被 "cannot alter type of a column used by a generated column" 拒绝。
-- 生成列不存独立数据，卸载 -> 转型 -> 按原表达式重建，语义与取值口径不变。
-- destructive-gate: allow
-- destructive-kind: DROP COLUMN
-- destructive-reason: 生成列不存独立数据，为改其依赖列类型先卸载，同段按原表达式重建
-- destructive-owner: data-platform
-- destructive-ticket: TOPEMS-DATA-20261219
-- destructive-expires: 2027-06-15
-- destructive-rows-at-review: 0
-- destructive-backup: 窗口前 pg_dump -Fc topems（docs/ops/data-layer-hardening-window-2026-12-19.md 第 3 节）
ALTER TABLE erp.fixed_assets DROP COLUMN IF EXISTS net_value;
-- destructive-gate: allow
-- destructive-kind: DROP COLUMN
-- destructive-reason: 生成列不存独立数据，为改其依赖列类型先卸载，同段按原表达式重建
-- destructive-owner: data-platform
-- destructive-ticket: TOPEMS-DATA-20261219
-- destructive-expires: 2027-06-15
-- destructive-rows-at-review: 0
-- destructive-backup: 窗口前 pg_dump -Fc topems（docs/ops/data-layer-hardening-window-2026-12-19.md 第 3 节）
ALTER TABLE erp.fixed_assets DROP COLUMN IF EXISTS monthly_depreciation;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'erp'
       AND table_name   = 'fixed_assets'
       AND column_name  = 'original_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE erp.fixed_assets ALTER COLUMN original_value TYPE numeric(18,4) USING round(original_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'erp'
       AND table_name   = 'fixed_assets'
       AND column_name  = 'accumulated_depreciation'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE erp.fixed_assets ALTER COLUMN accumulated_depreciation TYPE numeric(18,4) USING round(accumulated_depreciation::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'erp'
       AND table_name   = 'fixed_assets'
       AND column_name  = 'salvage_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE erp.fixed_assets ALTER COLUMN salvage_value TYPE numeric(18,4) USING round(salvage_value::numeric, 4);
  END IF;
END $$;
ALTER TABLE erp.fixed_assets ADD COLUMN net_value numeric(20,4)
  GENERATED ALWAYS AS (original_value - accumulated_depreciation) STORED;
ALTER TABLE erp.fixed_assets ADD COLUMN monthly_depreciation numeric(20,4)
  GENERATED ALWAYS AS (round((original_value - salvage_value) / NULLIF(expected_life, 0), 4)) STORED;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'erp'
       AND table_name   = 'inventory'
       AND column_name  = 'total_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE erp.inventory ALTER COLUMN total_amount TYPE numeric(18,4) USING round(total_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'erp'
       AND table_name   = 'inventory'
       AND column_name  = 'unit_price'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE erp.inventory ALTER COLUMN unit_price TYPE numeric(18,4) USING round(unit_price::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'erp'
       AND table_name   = 'purchase_orders'
       AND column_name  = 'discount_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE erp.purchase_orders ALTER COLUMN discount_amount TYPE numeric(18,4) USING round(discount_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'erp'
       AND table_name   = 'purchase_orders'
       AND column_name  = 'payable_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE erp.purchase_orders ALTER COLUMN payable_amount TYPE numeric(18,4) USING round(payable_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'erp'
       AND table_name   = 'purchase_orders'
       AND column_name  = 'tax_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE erp.purchase_orders ALTER COLUMN tax_amount TYPE numeric(18,4) USING round(tax_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'erp'
       AND table_name   = 'purchase_orders'
       AND column_name  = 'total_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE erp.purchase_orders ALTER COLUMN total_amount TYPE numeric(18,4) USING round(total_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_control_matrices'
       AND column_name  = 'compliance_rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_control_matrices ALTER COLUMN compliance_rate TYPE numeric(18,4) USING round(compliance_rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v54_risk_indicators'
       AND column_name  = 'current_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v54_risk_indicators ALTER COLUMN current_value TYPE numeric(18,4) USING round(current_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v55_invoice_items'
       AND column_name  = 'amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v55_invoice_items ALTER COLUMN amount TYPE numeric(18,4) USING round(amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v55_invoice_items'
       AND column_name  = 'tax_rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v55_invoice_items ALTER COLUMN tax_rate TYPE numeric(18,4) USING round(tax_rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v55_invoice_items'
       AND column_name  = 'unit_price'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v55_invoice_items ALTER COLUMN unit_price TYPE numeric(18,4) USING round(unit_price::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v55_invoices'
       AND column_name  = 'tax_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v55_invoices ALTER COLUMN tax_amount TYPE numeric(18,4) USING round(tax_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v55_invoices'
       AND column_name  = 'total_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v55_invoices ALTER COLUMN total_amount TYPE numeric(18,4) USING round(total_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v55_payment_requests'
       AND column_name  = 'amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v55_payment_requests ALTER COLUMN amount TYPE numeric(18,4) USING round(amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v55_reconciliation_results'
       AND column_name  = 'difference_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v55_reconciliation_results ALTER COLUMN difference_amount TYPE numeric(18,4) USING round(difference_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v56_tax_brackets'
       AND column_name  = 'rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v56_tax_brackets ALTER COLUMN rate TYPE numeric(18,4) USING round(rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v56_tax_forms'
       AND column_name  = 'total_tax_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v56_tax_forms ALTER COLUMN total_tax_amount TYPE numeric(18,4) USING round(total_tax_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v56_tax_lines'
       AND column_name  = 'tax_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v56_tax_lines ALTER COLUMN tax_amount TYPE numeric(18,4) USING round(tax_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v56_tax_lines'
       AND column_name  = 'tax_rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v56_tax_lines ALTER COLUMN tax_rate TYPE numeric(18,4) USING round(tax_rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v56_tax_lines'
       AND column_name  = 'taxable_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v56_tax_lines ALTER COLUMN taxable_amount TYPE numeric(18,4) USING round(taxable_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v56_tax_rates'
       AND column_name  = 'rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v56_tax_rates ALTER COLUMN rate TYPE numeric(18,4) USING round(rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v58_cash_pools'
       AND column_name  = 'balance'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v58_cash_pools ALTER COLUMN balance TYPE numeric(18,4) USING round(balance::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v58_forecast_results'
       AND column_name  = 'closing_balance'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v58_forecast_results ALTER COLUMN closing_balance TYPE numeric(18,4) USING round(closing_balance::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v58_liquidity_targets'
       AND column_name  = 'max_balance'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v58_liquidity_targets ALTER COLUMN max_balance TYPE numeric(18,4) USING round(max_balance::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v58_liquidity_targets'
       AND column_name  = 'min_balance'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v58_liquidity_targets ALTER COLUMN min_balance TYPE numeric(18,4) USING round(min_balance::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v58_liquidity_targets'
       AND column_name  = 'target_balance'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v58_liquidity_targets ALTER COLUMN target_balance TYPE numeric(18,4) USING round(target_balance::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v58_pool_allocations'
       AND column_name  = 'amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v58_pool_allocations ALTER COLUMN amount TYPE numeric(18,4) USING round(amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v58_pool_transfers'
       AND column_name  = 'amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v58_pool_transfers ALTER COLUMN amount TYPE numeric(18,4) USING round(amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v59_stress_results'
       AND column_name  = 'impact_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v59_stress_results ALTER COLUMN impact_value TYPE numeric(18,4) USING round(impact_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'finance_v60_alerts'
       AND column_name  = 'current_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.finance_v60_alerts ALTER COLUMN current_value TYPE numeric(18,4) USING round(current_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'reconcile_items'
       AND column_name  = 'match_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.reconcile_items ALTER COLUMN match_amount TYPE numeric(18,4) USING round(match_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'reconcile_items'
       AND column_name  = 'source_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.reconcile_items ALTER COLUMN source_amount TYPE numeric(18,4) USING round(source_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'reconcile_orders'
       AND column_name  = 'matched_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.reconcile_orders ALTER COLUMN matched_amount TYPE numeric(18,4) USING round(matched_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'reconcile_orders'
       AND column_name  = 'total_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.reconcile_orders ALTER COLUMN total_amount TYPE numeric(18,4) USING round(total_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'reconcile_orders'
       AND column_name  = 'unmatched_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.reconcile_orders ALTER COLUMN unmatched_amount TYPE numeric(18,4) USING round(unmatched_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'reconciliation_item_snapshots'
       AND column_name  = 'credit_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.reconciliation_item_snapshots ALTER COLUMN credit_amount TYPE numeric(18,4) USING round(credit_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'finance'
       AND table_name   = 'reconciliation_item_snapshots'
       AND column_name  = 'debit_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE finance.reconciliation_item_snapshots ALTER COLUMN debit_amount TYPE numeric(18,4) USING round(debit_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'gis'
       AND table_name   = 'warehouse_locations'
       AND column_name  = 'usage_rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE gis.warehouse_locations ALTER COLUMN usage_rate TYPE numeric(18,4) USING round(usage_rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'lims'
       AND table_name   = 'lims_inspection_records'
       AND column_name  = 'qualification_rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE lims.lims_inspection_records ALTER COLUMN qualification_rate TYPE numeric(18,4) USING round(qualification_rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'master_data'
       AND table_name   = 'mdm_api_products'
       AND column_name  = 'price_monthly'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE master_data.mdm_api_products ALTER COLUMN price_monthly TYPE numeric(18,4) USING round(price_monthly::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'master_data'
       AND table_name   = 'mdm_billing_records'
       AND column_name  = 'total_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE master_data.mdm_billing_records ALTER COLUMN total_amount TYPE numeric(18,4) USING round(total_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'master_data'
       AND table_name   = 'mdm_rate_cards'
       AND column_name  = 'cost_per_mb'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE master_data.mdm_rate_cards ALTER COLUMN cost_per_mb TYPE numeric(18,4) USING round(cost_per_mb::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'master_data'
       AND table_name   = 'mdm_rate_cards'
       AND column_name  = 'cost_per_request'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE master_data.mdm_rate_cards ALTER COLUMN cost_per_request TYPE numeric(18,4) USING round(cost_per_request::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'master_data'
       AND table_name   = 'mdm_sla_configs'
       AND column_name  = 'target_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE master_data.mdm_sla_configs ALTER COLUMN target_value TYPE numeric(18,4) USING round(target_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'master_data'
       AND table_name   = 'mdm_sla_incidents'
       AND column_name  = 'compensation_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE master_data.mdm_sla_incidents ALTER COLUMN compensation_amount TYPE numeric(18,4) USING round(compensation_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'master_data'
       AND table_name   = 'mdm_sla_measurements'
       AND column_name  = 'measured_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE master_data.mdm_sla_measurements ALTER COLUMN measured_value TYPE numeric(18,4) USING round(measured_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'master_data'
       AND table_name   = 'mdm_sla_measurements'
       AND column_name  = 'target_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE master_data.mdm_sla_measurements ALTER COLUMN target_value TYPE numeric(18,4) USING round(target_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'mes'
       AND table_name   = 'equipment_oee'
       AND column_name  = 'quality_rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE mes.equipment_oee ALTER COLUMN quality_rate TYPE numeric(18,4) USING round(quality_rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'business_metric_points'
       AND column_name  = 'target_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.business_metric_points ALTER COLUMN target_value TYPE numeric(18,4) USING round(target_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'business_metric_points'
       AND column_name  = 'value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.business_metric_points ALTER COLUMN value TYPE numeric(18,4) USING round(value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'business_metrics'
       AND column_name  = 'current_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.business_metrics ALTER COLUMN current_value TYPE numeric(18,4) USING round(current_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'business_metrics'
       AND column_name  = 'previous_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.business_metrics ALTER COLUMN previous_value TYPE numeric(18,4) USING round(previous_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'business_metrics'
       AND column_name  = 'target_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.business_metrics ALTER COLUMN target_value TYPE numeric(18,4) USING round(target_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slo_points'
       AND column_name  = 'compliance_rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slo_points ALTER COLUMN compliance_rate TYPE numeric(18,4) USING round(compliance_rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slo_points'
       AND column_name  = 'current_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slo_points ALTER COLUMN current_value TYPE numeric(18,4) USING round(current_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slo_points'
       AND column_name  = 'error_budget_remaining'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slo_points ALTER COLUMN error_budget_remaining TYPE numeric(18,4) USING round(error_budget_remaining::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slo_points'
       AND column_name  = 'target_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slo_points ALTER COLUMN target_value TYPE numeric(18,4) USING round(target_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slo_violations'
       AND column_name  = 'current_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slo_violations ALTER COLUMN current_value TYPE numeric(18,4) USING round(current_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slo_violations'
       AND column_name  = 'target_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slo_violations ALTER COLUMN target_value TYPE numeric(18,4) USING round(target_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slos'
       AND column_name  = 'burn_rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slos ALTER COLUMN burn_rate TYPE numeric(18,4) USING round(burn_rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slos'
       AND column_name  = 'burn_rate_1h'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slos ALTER COLUMN burn_rate_1h TYPE numeric(18,4) USING round(burn_rate_1h::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slos'
       AND column_name  = 'burn_rate_24h'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slos ALTER COLUMN burn_rate_24h TYPE numeric(18,4) USING round(burn_rate_24h::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slos'
       AND column_name  = 'burn_rate_6h'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slos ALTER COLUMN burn_rate_6h TYPE numeric(18,4) USING round(burn_rate_6h::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slos'
       AND column_name  = 'compliance_rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slos ALTER COLUMN compliance_rate TYPE numeric(18,4) USING round(compliance_rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slos'
       AND column_name  = 'current_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slos ALTER COLUMN current_value TYPE numeric(18,4) USING round(current_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slos'
       AND column_name  = 'error_budget_consumed'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slos ALTER COLUMN error_budget_consumed TYPE numeric(18,4) USING round(error_budget_consumed::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slos'
       AND column_name  = 'error_budget_remaining'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slos ALTER COLUMN error_budget_remaining TYPE numeric(18,4) USING round(error_budget_remaining::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'monitor'
       AND table_name   = 'slos'
       AND column_name  = 'error_budget_total'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE monitor.slos ALTER COLUMN error_budget_total TYPE numeric(18,4) USING round(error_budget_total::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'pdm'
       AND table_name   = 'pdm_projects'
       AND column_name  = 'budget'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE pdm.pdm_projects ALTER COLUMN budget TYPE numeric(18,4) USING round(budget::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'pm'
       AND table_name   = 'budgets'
       AND column_name  = 'allocated_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE pm.budgets ALTER COLUMN allocated_amount TYPE numeric(18,4) USING round(allocated_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'pm'
       AND table_name   = 'budgets'
       AND column_name  = 'spent_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE pm.budgets ALTER COLUMN spent_amount TYPE numeric(18,4) USING round(spent_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'pm'
       AND table_name   = 'budgets'
       AND column_name  = 'total_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE pm.budgets ALTER COLUMN total_amount TYPE numeric(18,4) USING round(total_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'pm'
       AND table_name   = 'project_benefits'
       AND column_name  = 'actual_cost'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE pm.project_benefits ALTER COLUMN actual_cost TYPE numeric(18,4) USING round(actual_cost::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'pm'
       AND table_name   = 'project_benefits'
       AND column_name  = 'actual_cost_eva'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE pm.project_benefits ALTER COLUMN actual_cost_eva TYPE numeric(18,4) USING round(actual_cost_eva::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'pm'
       AND table_name   = 'project_benefits'
       AND column_name  = 'earned_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE pm.project_benefits ALTER COLUMN earned_value TYPE numeric(18,4) USING round(earned_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'pm'
       AND table_name   = 'project_benefits'
       AND column_name  = 'planned_cost'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE pm.project_benefits ALTER COLUMN planned_cost TYPE numeric(18,4) USING round(planned_cost::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'pm'
       AND table_name   = 'project_benefits'
       AND column_name  = 'planned_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE pm.project_benefits ALTER COLUMN planned_value TYPE numeric(18,4) USING round(planned_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = '_deprecated_portal_orchestration_plans_20261130'
       AND column_name  = 'estimated_cost'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal._deprecated_portal_orchestration_plans_20261130 ALTER COLUMN estimated_cost TYPE numeric(18,4) USING round(estimated_cost::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'federation_query_plans'
       AND column_name  = 'estimated_total_cost'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.federation_query_plans ALTER COLUMN estimated_total_cost TYPE numeric(18,4) USING round(estimated_total_cost::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'gateway_degradation_policies'
       AND column_name  = 'error_rate_threshold'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.gateway_degradation_policies ALTER COLUMN error_rate_threshold TYPE numeric(18,4) USING round(error_rate_threshold::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'gateway_health_metrics'
       AND column_name  = 'error_rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.gateway_health_metrics ALTER COLUMN error_rate TYPE numeric(18,4) USING round(error_rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'graphql_execution_profiles'
       AND column_name  = 'estimated_cost'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.graphql_execution_profiles ALTER COLUMN estimated_cost TYPE numeric(18,4) USING round(estimated_cost::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'graphql_optimization_history'
       AND column_name  = 'optimized_cost'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.graphql_optimization_history ALTER COLUMN optimized_cost TYPE numeric(18,4) USING round(optimized_cost::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'graphql_optimization_history'
       AND column_name  = 'original_cost'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.graphql_optimization_history ALTER COLUMN original_cost TYPE numeric(18,4) USING round(original_cost::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'graphql_suggestions'
       AND column_name  = 'current_cost'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.graphql_suggestions ALTER COLUMN current_cost TYPE numeric(18,4) USING round(current_cost::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'graphql_suggestions'
       AND column_name  = 'suggested_cost'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.graphql_suggestions ALTER COLUMN suggested_cost TYPE numeric(18,4) USING round(suggested_cost::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'portal_anomalies'
       AND column_name  = 'actual_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.portal_anomalies ALTER COLUMN actual_value TYPE numeric(18,4) USING round(actual_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'portal_anomalies'
       AND column_name  = 'expected_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.portal_anomalies ALTER COLUMN expected_value TYPE numeric(18,4) USING round(expected_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'portal_canary_results'
       AND column_name  = 'error_rate_baseline'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.portal_canary_results ALTER COLUMN error_rate_baseline TYPE numeric(18,4) USING round(error_rate_baseline::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'portal_canary_results'
       AND column_name  = 'error_rate_canary'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.portal_canary_results ALTER COLUMN error_rate_canary TYPE numeric(18,4) USING round(error_rate_canary::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'portal_compiled_queries'
       AND column_name  = 'estimated_cost'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.portal_compiled_queries ALTER COLUMN estimated_cost TYPE numeric(18,4) USING round(estimated_cost::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'portal_execution_plans'
       AND column_name  = 'estimated_cost'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.portal_execution_plans ALTER COLUMN estimated_cost TYPE numeric(18,4) USING round(estimated_cost::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'portal'
       AND table_name   = 'portal_metrics'
       AND column_name  = 'value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE portal.portal_metrics ALTER COLUMN value TYPE numeric(18,4) USING round(value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'public'
       AND table_name   = 'monitor_thresholds'
       AND column_name  = 'threshold_value'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE public.monitor_thresholds ALTER COLUMN threshold_value TYPE numeric(18,4) USING round(threshold_value::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'rs'
       AND table_name   = 'project_members'
       AND column_name  = 'budgeted_hours'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE rs.project_members ALTER COLUMN budgeted_hours TYPE numeric(18,4) USING round(budgeted_hours::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'rs'
       AND table_name   = 'project_members'
       AND column_name  = 'cost_rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE rs.project_members ALTER COLUMN cost_rate TYPE numeric(18,4) USING round(cost_rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'rs'
       AND table_name   = 'project_members'
       AND column_name  = 'hourly_rate'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE rs.project_members ALTER COLUMN hourly_rate TYPE numeric(18,4) USING round(hourly_rate::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'rs'
       AND table_name   = 'projects'
       AND column_name  = 'actual_cost'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE rs.projects ALTER COLUMN actual_cost TYPE numeric(18,4) USING round(actual_cost::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'rs'
       AND table_name   = 'projects'
       AND column_name  = 'budget'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE rs.projects ALTER COLUMN budget TYPE numeric(18,4) USING round(budget::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'rs'
       AND table_name   = 'research_costs'
       AND column_name  = 'amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE rs.research_costs ALTER COLUMN amount TYPE numeric(18,4) USING round(amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'scm'
       AND table_name   = 'purchase_items'
       AND column_name  = 'amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE scm.purchase_items ALTER COLUMN amount TYPE numeric(18,4) USING round(amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'scm'
       AND table_name   = 'supplier_block_events'
       AND column_name  = 'total_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE scm.supplier_block_events ALTER COLUMN total_amount TYPE numeric(18,4) USING round(total_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'scm'
       AND table_name   = 'supplier_evaluations'
       AND column_name  = 'total_score'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE scm.supplier_evaluations ALTER COLUMN total_score TYPE numeric(18,4) USING round(total_score::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'srm'
       AND table_name   = 'biddings'
       AND column_name  = 'budget_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE srm.biddings ALTER COLUMN budget_amount TYPE numeric(18,4) USING round(budget_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'srm'
       AND table_name   = 'biddings'
       AND column_name  = 'winner_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE srm.biddings ALTER COLUMN winner_amount TYPE numeric(18,4) USING round(winner_amount::numeric, 4);
  END IF;
END $$;
DO $$
BEGIN
  IF EXISTS (
    SELECT 1 FROM information_schema.columns
     WHERE table_schema = 'srm'
       AND table_name   = 'quotations'
       AND column_name  = 'total_amount'
       AND data_type IN ('double precision', 'real')
  ) THEN
    ALTER TABLE srm.quotations ALTER COLUMN total_amount TYPE numeric(18,4) USING round(total_amount::numeric, 4);
  END IF;
END $$;

-- ---------- 4. 删除 tenant_id 硬编码默认值 ----------

ALTER TABLE bi.analytics_dashboards ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE bi.analytics_datasets ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE bi.analytics_datasources ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE bi.analytics_widgets ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE core.ai_faqs ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.hazard_control_measures ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.hazard_risk_assessments ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_accidents ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_alerts ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_employees ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_env_monitor_types ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_env_regulation_categories ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_environment_monitors ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_incident_actions ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_investigations ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_material_categories ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_plan_categories ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_reviews ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_risk_controls ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_sync_record_details ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_training_certificates ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_treatment_actions ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ehs.qa_ehs_treatments ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE erp.inventory_items ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE erp.leave_requests ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE finance.accounting_subjects ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE finance.core_finance_voucher_lines ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE finance.finance_audit_log ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE finance.finance_budget_variances_v53 ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE finance.finance_cash_flow_predictions_v53 ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE finance.finance_compliance_issues ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE finance.finance_prediction_models_v53 ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE finance.finance_voucher_template_lines ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE finance.payables ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE finance.receivables ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE finance.reconcile_orders ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE flow.core_comments ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE flow.core_favorites ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE gis.geofences ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE gis.locations ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE hrm.audit_logs ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE hrm.companies ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE integration.erp_connections ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE integration.erp_mappings ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE integration.external_erp_sync_logs ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE lims.qa_lab_processes ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE lims.qa_lims_pt_plans ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_ai_models ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_ai_suggestions ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_api_exposures ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_api_products ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_assets ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_audit_events ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_audit_export_logs ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_auto_fix_actions ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_bc_tests ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_billing_records ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_change_events ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_classification_models ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_classification_results ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_classifier_rules ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_continuity_plans ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_critical_functions ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_data_asset_categories ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_data_contracts ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_data_permissions ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_data_products ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_dimension_scores ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_failover_records ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_fix_strategies ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_governance_insights ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_governance_suggestions ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_graph_communities ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_graph_edges ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_graph_nodes ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_impact_analyses ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_impact_simulations ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_improvement_plans ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_interactions ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_kg_edges ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_kg_graphs ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_kg_nodes ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_lineage_edges ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_lineage_graphs ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_lineage_nodes ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_match_results ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_match_rules ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_maturity_assessments ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_maturity_history ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_metadata_objects ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_permission_roles ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_propagation_logs ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_propagation_rules ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_quality_checks ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_quality_loop_configs ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_recommendations ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_recovery_plans ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_recovery_points ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_region_configs ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_replication_configs ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_search_history ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_search_indexes ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_semantic_search_indexes ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_sla_incidents ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_sla_measurements ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_subscriptions ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_tag_rules ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_tagged_entities ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_tags ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_usage_records ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_user_role_assignments ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_version_branches ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_version_snapshots ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_workflow_history ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_workflow_templates ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE master_data.mdm_workflows ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE mes.material_plans ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE mes.quality_standard_values ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE mes.work_reports ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE mobile.mobile_push_notifications ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE mobile.oa_announcements ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE mobile.oa_calendar_events ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE mobile.oa_meetings ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE mobile.oa_tasks ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE mobile.shortcuts ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE mobile.user_settings ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE pm.acceptance_items ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE pm.document_versions ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE pm.project_reports ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE portal.portal_dashboard_stats ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE portal.portal_notifications ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE portal.portal_todos ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE public.core_dict_items ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE public.core_dict_types ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE public.core_refresh_tokens ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE public.core_sessions ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE public.permission_audit_logs ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE public.search_entity_projections ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE public.search_entity_projections_v2 ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE public.subscriptions ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE rs.experiments ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE rs.material_tests ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE rs.projects ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE scm.incoming_notices ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE scm.incoming_return_followups ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE scm.incoming_return_orders ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE scm.price_comparison_items ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE scm.price_comparisons ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ticket.core_ticket_activities ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ticket.core_ticket_comments ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ticket.core_ticket_sla_escalations ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ticket.core_ticket_sla_policies ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE ticket.core_tickets ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE wms.replenishment_order_items ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE wms.replenishment_orders ALTER COLUMN tenant_id DROP DEFAULT;
ALTER TABLE wms.replenishment_rules ALTER COLUMN tenant_id DROP DEFAULT;

-- ---------- 5. 审计/会话表补租户策略（保留系统通道策略） ----------

DROP POLICY IF EXISTS pol_audit_logs_tenant ON crm.audit_logs;
CREATE POLICY pol_audit_logs_tenant ON crm.audit_logs
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_audit_logs_tenant ON erp.audit_logs;
CREATE POLICY pol_audit_logs_tenant ON erp.audit_logs
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_company_relations_tenant ON erp.company_relations;
CREATE POLICY pol_company_relations_tenant ON erp.company_relations
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_consolidation_account_mapping_tenant ON erp.consolidation_account_mapping;
CREATE POLICY pol_consolidation_account_mapping_tenant ON erp.consolidation_account_mapping
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_consolidation_report_lines_tenant ON erp.consolidation_report_lines;
CREATE POLICY pol_consolidation_report_lines_tenant ON erp.consolidation_report_lines
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_consolidation_reports_tenant ON erp.consolidation_reports;
CREATE POLICY pol_consolidation_reports_tenant ON erp.consolidation_reports
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_consolidation_scope_companies_tenant ON erp.consolidation_scope_companies;
CREATE POLICY pol_consolidation_scope_companies_tenant ON erp.consolidation_scope_companies
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_consolidation_scopes_tenant ON erp.consolidation_scopes;
CREATE POLICY pol_consolidation_scopes_tenant ON erp.consolidation_scopes
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_elimination_candidates_tenant ON erp.elimination_candidates;
CREATE POLICY pol_elimination_candidates_tenant ON erp.elimination_candidates
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_elimination_rules_tenant ON erp.elimination_rules;
CREATE POLICY pol_elimination_rules_tenant ON erp.elimination_rules
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_internal_transactions_tenant ON erp.internal_transactions;
CREATE POLICY pol_internal_transactions_tenant ON erp.internal_transactions
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_purchase_orders_tenant ON erp.purchase_orders;
CREATE POLICY pol_purchase_orders_tenant ON erp.purchase_orders
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_sales_orders_tenant ON erp.sales_orders;
CREATE POLICY pol_sales_orders_tenant ON erp.sales_orders
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_audit_logs_tenant ON hrm.audit_logs;
CREATE POLICY pol_audit_logs_tenant ON hrm.audit_logs
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_core_inter_module_sync_tenant ON integration.core_inter_module_sync;
CREATE POLICY pol_core_inter_module_sync_tenant ON integration.core_inter_module_sync
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_core_login_logs_tenant ON public.core_login_logs;
CREATE POLICY pol_core_login_logs_tenant ON public.core_login_logs
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_core_migration_history_tenant ON public.core_migration_history;
CREATE POLICY pol_core_migration_history_tenant ON public.core_migration_history
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_core_refresh_tokens_tenant ON public.core_refresh_tokens;
CREATE POLICY pol_core_refresh_tokens_tenant ON public.core_refresh_tokens
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_core_sessions_tenant ON public.core_sessions;
CREATE POLICY pol_core_sessions_tenant ON public.core_sessions
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_core_tenant_modules_tenant ON public.core_tenant_modules;
CREATE POLICY pol_core_tenant_modules_tenant ON public.core_tenant_modules
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_monitor_settings_tenant ON public.monitor_settings;
CREATE POLICY pol_monitor_settings_tenant ON public.monitor_settings
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_monitor_thresholds_tenant ON public.monitor_thresholds;
CREATE POLICY pol_monitor_thresholds_tenant ON public.monitor_thresholds
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_search_entity_projections_v2_tenant ON public.search_entity_projections_v2;
CREATE POLICY pol_search_entity_projections_v2_tenant ON public.search_entity_projections_v2
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_system_settings_tenant ON public.system_settings;
CREATE POLICY pol_system_settings_tenant ON public.system_settings
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);
DROP POLICY IF EXISTS pol_schema_defense_ledger_tenant ON scm.schema_defense_ledger;
CREATE POLICY pol_schema_defense_ledger_tenant ON scm.schema_defense_ledger
  FOR ALL
  USING (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid)
  WITH CHECK (tenant_id = NULLIF(current_setting('app.tenant_id', true), '')::uuid);

-- core_migration_history：原本 policy 为 true，按平台只读收敛

DROP POLICY IF EXISTS rls_platform_read ON public.core_migration_history;
CREATE POLICY rls_platform_read ON public.core_migration_history FOR SELECT
  USING (COALESCE(current_setting('app.rls_system', true), 'off') = 'on');

-- ---------- 6. 编码类唯一键改「仅未删行唯一」 ----------
-- 范围：字典 / 配置 / 主数据编码（code/key/name/username/email/slug）。
-- 单据号（*_no / invoice_number / order_no）刻意不进本段：GMP/ISO 口径下编号不复用。
-- iam.users 由第 3 段统一为 lower() 唯一，此处排除。

ALTER TABLE core.core_plugin_categories DROP CONSTRAINT core_plugin_categories_code_key;
CREATE UNIQUE INDEX IF NOT EXISTS ux_core_plugin_categories_7955a2_active ON core.core_plugin_categories (code) WHERE deleted_at IS NULL;
ALTER TABLE core.core_plugins DROP CONSTRAINT core_plugins_code_key;
CREATE UNIQUE INDEX IF NOT EXISTS ux_core_plugins_74fc90_active ON core.core_plugins (code) WHERE deleted_at IS NULL;
ALTER TABLE erp.asset_categories DROP CONSTRAINT asset_categories_code_key;
CREATE UNIQUE INDEX IF NOT EXISTS ux_asset_categories_306104_active ON erp.asset_categories (code) WHERE deleted_at IS NULL;
DROP INDEX IF EXISTS erp.materials_code_key;
CREATE UNIQUE INDEX IF NOT EXISTS ux_materials_558826_active ON erp.materials (code) WHERE deleted_at IS NULL;
ALTER TABLE iam.core_permissions DROP CONSTRAINT core_permissions_code_key;
CREATE UNIQUE INDEX IF NOT EXISTS ux_core_permissions_21bc10_active ON iam.core_permissions (code) WHERE deleted_at IS NULL;
ALTER TABLE iam.positions DROP CONSTRAINT positions_code_key;
CREATE UNIQUE INDEX IF NOT EXISTS ux_positions_db0536_active ON iam.positions (code) WHERE deleted_at IS NULL;
ALTER TABLE mes.process_flows DROP CONSTRAINT process_flows_code_key;
CREATE UNIQUE INDEX IF NOT EXISTS ux_process_flows_53e554_active ON mes.process_flows (code) WHERE deleted_at IS NULL;
DROP INDEX IF EXISTS pm.idx_projects_code_unique;
ALTER TABLE pm.projects DROP CONSTRAINT projects_code_key;
-- 同一 (code) 部分唯一只建一次：上面两条 DROP 是同一语义键的两个历史对象
CREATE UNIQUE INDEX IF NOT EXISTS ux_projects_4b74f7_active ON pm.projects (code) WHERE deleted_at IS NULL;
ALTER TABLE public.core_dict_items DROP CONSTRAINT core_dict_items_dict_type_id_code_key;
CREATE UNIQUE INDEX IF NOT EXISTS ux_core_dict_items_d9f638_active ON public.core_dict_items (dict_type_id, code) WHERE deleted_at IS NULL;
DROP INDEX IF EXISTS public.ux_core_dict_types_tenant_code;
CREATE UNIQUE INDEX IF NOT EXISTS ux_core_dict_types_7edd21_active ON public.core_dict_types (tenant_id, code) WHERE deleted_at IS NULL;
-- KEEP public.core_permissions (core_permissions_code_key): 被 1 个外键依赖，保持全局唯一（编码不复用）
-- KEEP public.core_roles (core_roles_name_key): 被 1 个外键依赖，保持全局唯一（编码不复用）
ALTER TABLE public.core_tenants DROP CONSTRAINT core_tenants_code_key;
CREATE UNIQUE INDEX IF NOT EXISTS ux_core_tenants_4d8659_active ON public.core_tenants (code) WHERE deleted_at IS NULL;
ALTER TABLE qms.qa_standards DROP CONSTRAINT qa_standards_code_key;
CREATE UNIQUE INDEX IF NOT EXISTS ux_qa_standards_491e8c_active ON qms.qa_standards (code) WHERE deleted_at IS NULL;
ALTER TABLE srm.scoring_dimensions DROP CONSTRAINT scoring_dimensions_code_key;
CREATE UNIQUE INDEX IF NOT EXISTS ux_scoring_dimensions_b36319_active ON srm.scoring_dimensions (code) WHERE deleted_at IS NULL;

-- ---------- 7. 演示数据清退（按固定 ID，无环境嗅探） ----------

-- 置空实现：真实 ID 清单见 database/migrations/20261202000100_scm_purge_demo_seed_data.sql 的 is_prod 分支，
-- 此处改为无条件执行同一批 DELETE，见 30_purge_demo.sql 生成的语句。

