use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

use crate::models::material::{
    CreateCustomerRequest, CreateInventoryRequest, CreateMaterialRequest,
    CreatePurchaseOrderRequest, CreateSalesOrderRequest, CreateSupplierRequest, Customer,
    Inventory, Material, Supplier, UpdateInventoryRequest, UpdatePurchaseOrderRequest,
    UpdateSalesOrderRequest,
};
use crate::models::{Asset, CreateAssetRequest, UpdateAssetRequest};

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct FixedAsset {
    pub id: Uuid,
    pub asset_code: String,
    pub asset_name: String,
    pub asset_type: String,
    pub asset_category: String,
    pub purchase_date: Option<DateTime<Utc>>,
    pub original_value: f64,
    pub accumulated_depreciation: f64,
    pub net_value: f64,
    pub depreciation_method: String,
    pub useful_life_months: i32,
    pub depreciation_period: String,
    pub department_id: Option<Uuid>,
    pub department_name: Option<String>,
    pub location: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Budget {
    pub id: Uuid,
    pub tenant_id: Option<Uuid>,
    pub department_id: Option<Uuid>,
    pub budget_type: Option<String>,
    pub fiscal_year: String,
    pub total_budget: sqlx::types::Decimal,
    pub used_amount: sqlx::types::Decimal,
    pub remaining_amount: sqlx::types::Decimal,
    pub usage_rate: sqlx::types::Decimal,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Expense {
    pub id: Uuid,
    pub expense_number: String,
    pub applicant_name: Option<String>,
    pub department_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub contract_id: Option<Uuid>,
    pub budget_item_id: Option<Uuid>,
    pub expense_type: Option<String>,
    pub amount: f64,
    pub description: Option<String>,
    pub expense_date: Option<DateTime<Utc>>,
    pub receipt_count: Option<i32>,
    pub status: String,
    pub approver_id: Option<Uuid>,
    pub approved_at: Option<DateTime<Utc>>,
    pub reimbursed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BankAccount {
    pub id: Uuid,
    pub company_id: Uuid,
    pub bank_name: String,
    pub branch_name: Option<String>,
    pub account_number: String,
    pub account_name: String,
    pub account_type: String,
    pub currency: String,
    pub tax_registration_number: Option<String>,
    pub opening_date: DateTime<Utc>,
    pub balance: f64,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct BankTransaction {
    pub id: Uuid,
    pub bank_account_id: Uuid,
    pub transaction_type: String,
    pub amount: f64,
    pub balance_before: f64,
    pub balance_after: f64,
    pub summary: Option<String>,
    pub reference_number: Option<String>,
    pub transaction_date: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Receivable {
    pub id: Uuid,
    pub invoice_number: String,
    pub customer_name: Option<String>,
    pub project_id: Option<Uuid>,
    pub contract_id: Option<Uuid>,
    pub project_name: Option<String>,
    pub amount: f64,
    pub invoice_date: Option<DateTime<Utc>>,
    pub due_date: Option<DateTime<Utc>>,
    pub status: String,
    pub received_amount: f64,
    pub payment_schedule: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Payable {
    pub id: Uuid,
    pub invoice_number: String,
    pub supplier_name: Option<String>,
    pub project_id: Option<Uuid>,
    pub contract_id: Option<Uuid>,
    pub category: Option<String>,
    pub amount: f64,
    pub invoice_date: Option<DateTime<Utc>>,
    pub due_date: Option<DateTime<Utc>>,
    pub status: String,
    pub paid_amount: f64,
    pub payment_schedule: Option<serde_json::Value>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AccountingSubject {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub category: String,
    pub level: i32,
    pub parent_code: Option<String>,
    pub description: Option<String>,
    pub is_cash_flow: bool,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct OpeningBalance {
    pub id: Uuid,
    pub company_id: Uuid,
    pub subject_code: String,
    pub subject_name: String,
    pub period: String,
    pub debit_balance: f64,
    pub credit_balance: f64,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MeetingRoom {
    pub id: Uuid,
    pub name: String,
    pub capacity: i32,
    pub location: Option<String>,
    pub facilities: Option<Vec<String>>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct MeetingBooking {
    pub id: Uuid,
    pub room_id: Uuid,
    pub room_name: String,
    pub title: String,
    pub organizer: String,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Announcement {
    pub id: Uuid,
    pub title: String,
    pub content: Option<String>,
    pub author: String,
    pub status: String,
    pub priority: Option<String>,
    pub publish_at: Option<DateTime<Utc>>,
    pub expire_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Vehicle {
    pub id: Uuid,
    pub plate_number: String,
    pub brand: Option<String>,
    pub model: Option<String>,
    pub vehicle_type: Option<String>,
    pub status: String,
    pub driver: Option<String>,
    pub last_service: Option<DateTime<Utc>>,
    pub mileage: Option<i32>,
    pub fuel_type: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct VehicleRequest {
    pub id: Uuid,
    pub vehicle_id: Uuid,
    pub vehicle_plate: String,
    pub requester: String,
    /// 库列可空，实际接口可能返回 null（K4）
    pub purpose: Option<String>,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub driver_required: bool,
    pub status: String,
    pub approved_by: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
    pub rejected_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(OpenApi)]
#[openapi(
    // 72 个 operations / 35 个 path 对象（P-04/V72.8: 补全高频 ERP 前端调用路径注解）
    paths(
        // R21: ERP 前端在调、此前未登记的路由（按 route 表反推）
        crate::modules::mdm_v49::mdm_v49_lifecycle::list_lifecycle_entities,
        crate::modules::mdm_v49::mdm_v49_lifecycle::get_lifecycle_entity,
        crate::modules::mdm_v49::mdm_v49_lifecycle::update_lifecycle_task,
        crate::modules::mdm_v49::mdm_v49_lifecycle::get_lifecycle_events,
        crate::modules::mdm_v49::mdm_v49_retirement::list_retirement_plans,
        crate::modules::mdm_v49::mdm_v49_retirement::get_retirement_plan,
        crate::modules::mdm_v49::mdm_v49_retirement::assess_impact,
        crate::modules::mdm_v49::mdm_v49_retirement::notify_stakeholders,
        crate::modules::mdm_v49::mdm_v49_retirement::confirm_retirement_plan,
        crate::modules::mdm_v49::mdm_v49_retirement::execute_retirement_plan,
        crate::modules::mdm_v49::mdm_v49_retirement::rollback_retirement_plan,
        crate::modules::mdm_v49::mdm_v49_retirement::cancel_retirement_plan,
        crate::modules::mdm_v49::mdm_v49_archive::list_archive_policies,
        crate::modules::mdm_v49::mdm_v49_archive::get_archive_policy,
        crate::modules::mdm_v49::mdm_v49_archive::list_archive_records,
        crate::modules::mdm_v49::mdm_v49_archive::get_archive_record,
        crate::modules::mdm_v49::mdm_v49_archive::restore_archive_record,
        crate::modules::mdm_v49::mdm_v49_archive::run_archive,
        crate::modules::mdm_v49::mdm_v49_stats::get_lifecycle_stats,
        crate::modules::mdm_v49::mdm_v49_stats::get_archive_stats,
        crate::modules::mdm_v49::mdm_v49_stats::get_retirement_stats,
        crate::modules::mdm_v49::mdm_v49_stats::run_sla_check,
        crate::modules::mdm_v49::mdm_v49_stats::get_lifecycle_dashboard,
        crate::modules::mdm_v49::mdm_v49_archive::get_archive_policy_verb,
        crate::modules::mdm_v49::mdm_v49_archive::create_archive_policy_verb,
        crate::modules::mdm_v49::mdm_v49_archive::update_archive_policy_verb,
        crate::modules::mdm_v49::mdm_v49_archive::delete_archive_policy_verb,
        crate::modules::mdm_v49::mdm_v49_archive::restore_archive_record_verb,
        crate::modules::mdm_v49::mdm_v49_retirement::cancel_retirement_plan_verb,
        crate::modules::mdm_v49::mdm_v49_retirement::rollback_retirement_plan_verb,
        crate::modules::mdm_v49::mdm_v49_stats::run_sla_check_verb,
        crate::modules::mdm_v49::mdm_v49_stats::get_lifecycle_dashboard_verb,
        crate::modules::db_structure::preview_add_column,
        crate::modules::db_structure::execute_add_column,
        crate::modules::db_structure::execute_modify_column,
        crate::modules::master_data_crud::list_master_data_refs,
        crate::modules::master_data_crud::get_master_data_ref,
        crate::modules::master_data_crud::get_master_data_ref_by_code,
        crate::modules::master_data_audit::get_audit_trail,
        crate::modules::master_data_audit::record_audit_event,
        crate::modules::master_data_lineage::get_data_lineage,
        crate::modules::master_data_version::get_versions,
        crate::modules::master_data_version::get_version,
        crate::modules::master_data_version::rollback_to_version,
        crate::modules::master_data_conflict::detect_conflicts,
        crate::modules::master_data_conflict::list_conflicts,
        crate::modules::master_data_conflict::auto_merge_conflict,
        crate::modules::master_data_lifecycle::list_archived,
        crate::modules::master_data_lifecycle::list_pending_destruction,
        crate::modules::master_data_lifecycle::archive_master_data_ref,
        crate::modules::master_data_lifecycle::restore_master_data_ref,
        crate::modules::master_data_lifecycle::schedule_destruction,
        crate::modules::master_data_lifecycle::cancel_destruction,
        crate::modules::master_data_quality_rules::list_quality_rules,
        crate::modules::master_data_quality_rules::run_quality_check,
        crate::modules::master_data_governance::get_governance_dashboard,
        crate::modules::master_data_assets::list_data_assets,
        crate::modules::master_data_quality_trend::get_quality_trend,
        crate::modules::master_data_graph::list_concepts,
        crate::modules::master_data_graph::list_triples,
        crate::modules::master_data_graphql::graphql_endpoint,
        crate::modules::master_data_quality_ai::quality_ai_get_anomalies,
        crate::modules::master_data_maturity::get_improvement_plan_handler,
        crate::modules::master_data_catalog::create_catalog_entry_handler,
        crate::modules::master_data_metadata::create_relation_handler,
        crate::modules::master_data_dashboard::create_dashboard_handler,
        crate::modules::master_data_dashboard::get_kpi_summary_handler,
        crate::modules::master_data_dashboard::get_dashboard_data_handler,
        crate::modules::master_data_report_automation::list_report_templates_handler,
        crate::modules::master_data_report_automation::list_generated_reports_handler,
        crate::modules::master_data_report_automation::get_generated_report_handler,
        crate::modules::master_data_compliance_audit::list_compliance_rules_handler,
        crate::modules::master_data_compliance_audit::run_compliance_check_handler,
        crate::modules::master_data_compliance_audit::generate_audit_report_handler,
        crate::modules::material::import_materials,
        crate::modules::production_order::list_production_orders,
        crate::modules::production_order::get_production_order,
        crate::modules::production_order::update_production_progress,
        crate::modules::production_order::update_production_status,
        crate::modules::production_order::receive_mes_progress,
        crate::modules::leave_request::list_leave_requests,
        crate::modules::leave_request::get_leave_request,
        crate::modules::leave_request::submit_leave_request,
        crate::modules::leave_request::approve_leave_request,
        crate::modules::leave_request::reject_leave_request,
        crate::modules::leave_request::cancel_leave_request,
        crate::modules::dict::list_dict_types,
        crate::modules::dict::get_dict_type,
        crate::modules::dict::list_dict_items,
        crate::modules::dict::export_dict_items,
        crate::modules::dict::create_dict_item,
        crate::modules::dict::batch_create_dict_items,
        crate::modules::dict::get_dict_item,
        crate::modules::hr_proxy::proxy_list_employees,
        crate::modules::hr_proxy::proxy_get_employee_by_user,
        crate::modules::hr_proxy::proxy_get_employee,
        crate::modules::hr_proxy::proxy_list_departments,
        crate::modules::hr_proxy::proxy_get_department_tree,
        crate::modules::hr_proxy::proxy_get_department,
        crate::modules::hr_proxy::proxy_list_companies,
        crate::modules::hr_proxy::proxy_get_company,
        crate::modules::hr_proxy::proxy_list_positions,
        crate::modules::hr_proxy::proxy_get_position,
        crate::modules::hr_proxy::proxy_list_payrolls,
        crate::modules::hr_proxy::proxy_get_payroll,
        crate::modules::hr_proxy::proxy_list_attendances,
        crate::modules::hr_proxy::proxy_get_attendance,
        crate::modules::erp_plugin::register_to_core,
        crate::modules::erp_plugin::auto_register_to_core,
        // Health / dashboard
        crate::modules::health::health_check,
        crate::modules::dashboard::get_dashboard,
        // Assets
        crate::modules::asset::list_assets,
        crate::modules::asset::create_asset,
        crate::modules::asset::get_asset,
        crate::modules::asset::update_asset,
        crate::modules::asset::delete_asset,
        // Fixed assets
        crate::modules::fixed_asset::list_fixed_assets,
        crate::modules::fixed_asset::create_fixed_asset,
        crate::modules::fixed_asset::get_fixed_asset,
        crate::modules::fixed_asset::update_fixed_asset,
        crate::modules::fixed_asset::delete_fixed_asset,
        crate::modules::fixed_asset::depreciate_assets,
        // Materials
        crate::modules::material::list_materials,
        crate::modules::material::create_material,
        crate::modules::material::get_material,
        crate::modules::material::update_material,
        crate::modules::material::delete_material,
        // Customers
        crate::modules::customer::list_customers,
        crate::modules::customer::create_customer,
        crate::modules::customer::get_customer,
        crate::modules::customer::update_customer,
        crate::modules::customer::delete_customer,
        // Suppliers
        crate::modules::supplier::list_suppliers,
        crate::modules::supplier::create_supplier,
        crate::modules::supplier::get_supplier,
        crate::modules::supplier::update_supplier,
        crate::modules::supplier::delete_supplier,
        // Inventory
        crate::modules::inventory::list_inventory,
        crate::modules::inventory::create_inventory,
        crate::modules::inventory::get_inventory,
        crate::modules::inventory::update_inventory,
        crate::modules::inventory::delete_inventory,
        crate::modules::inventory::get_low_stock,
        // Audit / database
        crate::modules::audit::list_audit_logs,
        crate::modules::audit::audit_log_stats,
        crate::modules::audit::export_audit_logs,
        crate::modules::audit::get_audit_log,
        crate::modules::db_structure::list_tables,
        crate::modules::db_structure::get_table_detail,
        crate::modules::db_structure::list_db_changes,
        // Meeting Rooms
        crate::modules::meeting_room::list_rooms,
        crate::modules::meeting_room::create_room,
        crate::modules::meeting_room::get_room,
        crate::modules::meeting_room::update_room,
        crate::modules::meeting_room::delete_room,
        crate::modules::meeting_room::list_bookings,
        crate::modules::meeting_room::create_booking,
        crate::modules::meeting_room::get_booking,
        crate::modules::meeting_room::update_booking,
        crate::modules::meeting_room::delete_booking,
        crate::modules::meeting_room::get_room_bookings,
        // Announcements
        crate::modules::announcement::list_announcements,
        crate::modules::announcement::create_announcement,
        crate::modules::announcement::get_announcement,
        crate::modules::announcement::update_announcement,
        crate::modules::announcement::delete_announcement,
        crate::modules::announcement::publish_announcement,
        crate::modules::announcement::unpublish_announcement,
        // Office Supplies
        crate::modules::office_supplies::list_supplies,
        crate::modules::office_supplies::create_supply,
        crate::modules::office_supplies::get_supply,
        crate::modules::office_supplies::update_supply,
        crate::modules::office_supplies::delete_supply,
        // Vehicles
        crate::modules::vehicles::list_vehicles,
        crate::modules::vehicles::create_vehicle,
        crate::modules::vehicles::get_vehicle,
        crate::modules::vehicles::update_vehicle,
        crate::modules::vehicles::delete_vehicle,
        crate::modules::vehicles::list_vehicle_requests,
        crate::modules::vehicles::create_vehicle_request,
        crate::modules::vehicles::get_vehicle_request,
        crate::modules::vehicles::update_vehicle_request,
        crate::modules::vehicles::delete_vehicle_request,
        crate::modules::vehicles::get_vehicle_requests,
        // Documents
        crate::modules::documents::list_documents,
        crate::modules::documents::create_document,
        crate::modules::documents::get_document,
        crate::modules::documents::update_document,
        crate::modules::documents::delete_document,
        // Addressbook
        crate::modules::addressbook::get_contacts,
        crate::modules::addressbook::get_contact_detail,
        crate::modules::addressbook::search_contacts,
        crate::modules::addressbook::get_department_tree,
        crate::modules::addressbook::export_contacts,
        // Purchase Orders
        crate::modules::purchase_order::list_purchase_orders,
        crate::modules::purchase_order::create_purchase_order,
        crate::modules::purchase_order::get_purchase_order,
        crate::modules::purchase_order::update_purchase_order,
        crate::modules::purchase_order::delete_purchase_order,
        crate::modules::purchase_order::approve_purchase_order,
        crate::modules::purchase_order::cancel_purchase_order,
        // Sales Orders
        crate::modules::sales_order::list_sales_orders,
        crate::modules::sales_order::create_sales_order,
        crate::modules::sales_order::get_sales_order,
        crate::modules::sales_order::update_sales_order,
        crate::modules::sales_order::delete_sales_order,
        crate::modules::sales_order::approve_sales_order,
        crate::modules::sales_order::ship_sales_order,
        crate::modules::sales_order::complete_sales_order,
        crate::modules::sales_order::cancel_sales_order,
        // Master Data sync orchestration
        crate::modules::master_data_sync::create_sync_job,
        crate::modules::master_data_sync::list_sync_jobs,
        crate::modules::master_data_sync::get_sync_job,
        crate::modules::master_data_sync::retry_sync_job,
        crate::modules::master_data_sync::cancel_sync_job,
        crate::modules::master_data_sync::trigger_compensation,
        crate::modules::master_data_sync::get_sync_stats,
        crate::modules::master_data_sync::list_dead_letters,
        crate::modules::master_data_sync::replay_dead_letter,
        crate::modules::master_data_sync::batch_replay_dead_letters,
        crate::modules::master_data_sync::delete_dead_letter,
        crate::modules::master_data_sync_v2::create_sync_job_v2,
        crate::modules::master_data_sync_v2::list_sync_jobs_v2,
        crate::modules::master_data_sync_v2::get_sync_job_v2,
        crate::modules::master_data_sync_v2::retry_dead_letter_v2,
        crate::modules::master_data_sync_v2::batch_retry_dead_letters,
        crate::modules::master_data_sync_v2::sync_engine_stats_v2,
        // Master Data quality loop and ownership
        crate::modules::master_data_quality_loop::create_quality_ticket,
        crate::modules::master_data_quality_loop::list_quality_tickets,
        crate::modules::master_data_quality_loop::get_quality_ticket,
        crate::modules::master_data_quality_loop::get_quality_ticket_history,
        crate::modules::master_data_quality_loop::assign_quality_ticket,
        crate::modules::master_data_quality_loop::start_quality_ticket,
        crate::modules::master_data_quality_loop::submit_quality_ticket,
        crate::modules::master_data_quality_loop::verify_quality_ticket,
        crate::modules::master_data_quality_loop::close_quality_ticket,
        crate::modules::master_data_quality_loop::reject_quality_ticket,
        crate::modules::master_data_quality_loop::escalate_ticket,
        crate::modules::master_data_quality_loop::get_quality_loop_stats,
        crate::modules::master_data_quality_loop::create_repair_workflow,
        crate::modules::master_data_quality_loop::list_repair_workflows,
        crate::modules::master_data_quality_loop::get_repair_workflow,
        crate::modules::master_data_quality_loop::execute_repair_workflow,
        crate::modules::master_data_quality_loop::approve_repair_workflow,
        crate::modules::master_data_quality_loop::verify_repair,
        crate::modules::master_data_quality_loop::execute_repair_step,
        crate::modules::master_data_quality_loop::create_data_domain,
        crate::modules::master_data_quality_loop::list_data_domains,
        crate::modules::master_data_quality_loop::get_data_domain,
        crate::modules::master_data_quality_loop::update_data_domain,
        crate::modules::master_data_quality_loop::get_ownership_matrix,
        crate::modules::master_data_quality_loop::set_ownership_matrix,
        crate::modules::master_data_quality_loop::get_entity_owner,
        // Master Data graph, services, gateway, AI and classification
        crate::modules::master_data_graph::get_master_data_graph,
        crate::modules::master_data_graph::get_graph_node,
        crate::modules::master_data_graph::get_node_neighbors,
        crate::modules::master_data_graph::get_shortest_path,
        crate::modules::master_data_graph::multi_hop_traversal,
        crate::modules::master_data_graph::get_graph_stats,
        crate::modules::master_data_graph::get_concept,
        crate::modules::master_data_graph::list_inference_rules,
        crate::modules::master_data_graph::run_inference,
        crate::modules::master_data_graph::get_similar_entities,
        crate::modules::master_data_graph::get_association_recommendations,
        crate::modules::master_data_graph::get_completion_suggestions,
        crate::modules::master_data_service_registry::mdm_service_register,
        crate::modules::master_data_service_registry::mdm_service_deregister,
        crate::modules::master_data_service_registry::mdm_service_deregister_delete,
        crate::modules::master_data_lifecycle::destroy_master_data_ref_delete,
        crate::modules::master_data_compliance_audit::generate_audit_report_handler_get,
        crate::modules::db_structure::execute_drop_column_delete,
        crate::modules::addressbook_graph::batch_delete,
        crate::modules::addressbook_graph::import_execute,
        crate::modules::master_data_service_registry::mdm_service_heartbeat,
        crate::modules::master_data_service_registry::mdm_service_list,
        crate::modules::master_data_service_registry::mdm_service_health,
        crate::modules::master_data_gateway::mdm_gateway_route,
        crate::modules::master_data_gateway::mdm_gateway_batch,
        crate::modules::master_data_gateway::mdm_gateway_stats,
        crate::modules::master_data_quality_ai::quality_ai_score_entity,
        crate::modules::master_data_quality_ai::quality_ai_batch_score,
        crate::modules::master_data_quality_ai::quality_ai_predict_quality,
        crate::modules::master_data_quality_ai::quality_ai_get_stats,
        crate::modules::master_data_matching::matching_find_matches,
        crate::modules::master_data_matching::matching_get_duplicate_groups,
        crate::modules::master_data_matching::matching_suggest_merge,
        crate::modules::master_data_classification::classification_classify_entity,
        crate::modules::master_data_classification::classification_batch_classify,
        crate::modules::master_data_classification::classification_suggest_tags,
        crate::modules::master_data_classification::classification_list_categories,
        crate::modules::master_data_classification::classification_learn_rule,
        crate::modules::master_data_classification::classification_get_stats,
        // Consolidation
        crate::modules::consolidation::scopes::list_scopes,
        crate::modules::consolidation::scopes::get_scope,
        crate::modules::consolidation::scopes::create_scope,
        crate::modules::consolidation::scopes::update_scope,
        crate::modules::consolidation::scopes::delete_scope,
        crate::modules::consolidation::scope_companies::list_scope_companies,
        crate::modules::consolidation::scope_companies::add_scope_company,
        crate::modules::consolidation::scope_companies::update_scope_company,
        crate::modules::consolidation::scope_companies::remove_scope_company,
        crate::modules::consolidation::elimination_rules::list_elimination_rules,
        crate::modules::consolidation::elimination_rules::get_elimination_rule,
        crate::modules::consolidation::elimination_rules::create_elimination_rule,
        crate::modules::consolidation::elimination_rules::update_elimination_rule,
        crate::modules::consolidation::elimination_rules::delete_elimination_rule,
        crate::modules::consolidation::internal_transactions::list_internal_transactions,
        crate::modules::consolidation::internal_transactions::get_internal_transaction,
        crate::modules::consolidation::internal_transactions::create_internal_transaction,
        crate::modules::consolidation::internal_transactions::update_internal_transaction,
        crate::modules::consolidation::internal_transactions::confirm_internal_transaction,
        crate::modules::consolidation::internal_transactions::dispute_internal_transaction,
        crate::modules::consolidation::internal_transactions::execute_elimination,
        crate::modules::consolidation::elimination_flow::scan_elimination_candidates,
        crate::modules::consolidation::elimination_flow::list_elimination_candidates,
        crate::modules::consolidation::elimination_flow::get_reconciliation_summary,
        crate::modules::consolidation::elimination_flow::preview_eliminations,
        crate::modules::consolidation::reports::list_reports,
        crate::modules::consolidation::reports::get_report,
        crate::modules::consolidation::reports::get_report_lines,
        crate::modules::consolidation::reports::approve_report,
        crate::modules::consolidation::reports::publish_report,
        crate::modules::consolidation::reports::delete_report,
        crate::modules::consolidation::company_relations::list_company_relations,
        crate::modules::consolidation::company_relations::create_company_relation,
        crate::modules::consolidation::company_relations::update_company_relation,
        crate::modules::consolidation::company_relations::delete_company_relation,
        crate::modules::consolidation::company_relations::get_company_financial_data,
        crate::modules::consolidation::company_relations::get_company_tree,
        // Leave Request
        // Procurement E2E
        crate::modules::procurement_e2e::validate_chain_handler,
        crate::modules::procurement_e2e::validate_chain_multi_handler,
            crate::modules::sales_order::batch_approve_sales_orders,
        crate::modules::sales_order::batch_cancel_sales_orders,
        crate::modules::customer::batch_change_category,
        crate::modules::customer::batch_change_status,
        crate::modules::sales_order::batch_complete_sales_orders,
        crate::modules::customer::batch_create_customers,
        crate::modules::customer::batch_list_customers,
        crate::modules::sales_order::batch_ship_sales_orders,
        crate::modules::settings::batch_update_settings,
        crate::modules::customer::change_customer_status,
        crate::modules::master_data_report_automation::generate_report,
        crate::modules::asset_category::get_asset_category,
        crate::modules::bank_account::get_bank_account,
        crate::modules::customer::get_customer_stats,
        crate::modules::sales_order::get_sales_order_stats,
        crate::modules::settings::get_setting,
        crate::modules::asset_category::list_asset_categories,
        crate::modules::bank_account::list_bank_accounts,
        crate::modules::customer::list_recent_customers,
        crate::modules::settings::list_settings,
        crate::modules::mdm_v49::mdm_v49_lifecycle::create_lifecycle_entity,
        crate::modules::mdm_v49::mdm_v49_lifecycle::transition_lifecycle_stage,
        crate::modules::mdm_v49::mdm_v49_retirement::create_retirement_plan,
        crate::modules::mdm_v49::mdm_v49_archive::create_archive_policy,
        crate::modules::mdm_v49::mdm_v49_archive::update_archive_policy,
        crate::modules::mdm_v49::mdm_v49_archive::delete_archive_policy,
        crate::modules::bank_account::create_bank_account,
        crate::modules::bank_account::update_bank_account,
        crate::modules::bank_account::delete_bank_account,
        crate::modules::asset_category::create_asset_category,
        crate::modules::asset_category::update_asset_category,
        crate::modules::asset_category::delete_asset_category,
        crate::modules::master_data_version::record_version,
        crate::modules::master_data_conflict::get_conflict,
        crate::modules::master_data_conflict::resolve_conflict,
        crate::modules::master_data_lifecycle::destroy_master_data_ref,
        crate::modules::master_data_quality_rules::create_quality_rule,
        crate::modules::master_data_quality_rules::get_quality_rule,
        crate::modules::master_data_quality_rules::update_quality_rule,
        crate::modules::master_data_quality_rules::delete_quality_rule,
        crate::modules::master_data_quality_rules::get_quality_report,
        crate::modules::master_data_assets::get_data_asset_detail,
        crate::modules::master_data_lineage_graph::get_lineage_graph,
        crate::modules::master_data_lineage_graph::get_lineage_upstream,
        crate::modules::master_data_lineage_graph::get_lineage_downstream,
        crate::modules::master_data_gateway::mdm_gateway_aggregate,
        crate::modules::master_data_quality_ai::quality_ai_predict_quality_get,
        crate::modules::master_data_matching::matching_find_duplicates,
        crate::modules::master_data_lineage_impact::trace_lineage_handler,
        crate::modules::master_data_lineage_impact::trace_upstream_handler,
        crate::modules::master_data_lineage_impact::trace_downstream_handler,
        crate::modules::master_data_lineage_impact::find_data_origin_handler,
        crate::modules::master_data_lineage_impact::analyze_impact_handler,
        crate::modules::master_data_lineage_impact::get_impact_report_handler,
        crate::modules::master_data_lineage_impact::get_lineage_graph_handler,
        crate::modules::master_data_lineage_impact::get_graph_stats_handler,
        crate::modules::master_data_lineage_impact::get_critical_paths_handler,
        crate::modules::master_data_lineage_impact::detect_circular_deps_handler,
        crate::modules::master_data_maturity::assess_maturity_handler,
        crate::modules::master_data_maturity::get_maturity_history_handler,
        crate::modules::master_data_maturity::compare_assessments_handler,
        crate::modules::master_data_catalog::search_catalog_handler,
        crate::modules::master_data_catalog::get_catalog_stats_handler,
        crate::modules::master_data_catalog::get_popular_entries_handler,
        crate::modules::master_data_catalog::get_catalog_entry_handler,
        crate::modules::master_data_catalog::update_catalog_entry_handler,
        crate::modules::master_data_catalog::delete_catalog_entry_handler,
        crate::modules::master_data_metadata::create_schema_handler,
        crate::modules::master_data_metadata::list_schemas_handler,
        crate::modules::master_data_metadata::get_schema_handler,
        crate::modules::master_data_metadata::update_schema_handler,
        crate::modules::master_data_metadata::validate_record_handler,
        crate::modules::master_data_metadata::upsert_record_handler,
        crate::modules::master_data_metadata::query_records_handler,
        crate::modules::master_data_metadata::get_record_handler,
        crate::modules::master_data_metadata::get_relations_handler,
        crate::modules::master_data_metadata::get_metadata_stats_handler,
        crate::modules::master_data_dashboard::get_dashboard_stats_handler,
        crate::modules::master_data_dashboard::get_dashboard_handler,
        crate::modules::master_data_dashboard::update_dashboard_handler,
        crate::modules::master_data_dashboard::delete_dashboard_handler,
        crate::modules::master_data_dashboard::refresh_dashboard_handler,
        crate::modules::master_data_report_automation::create_report_template_handler,
        crate::modules::master_data_report_automation::get_report_template_handler,
        crate::modules::master_data_report_automation::generate_report_handler,
        crate::modules::master_data_report_automation::schedule_report_handler,
        crate::modules::master_data_report_automation::get_report_schedule_handler,
        crate::modules::master_data_report_automation::get_report_automation_stats_handler,
        crate::modules::master_data_compliance_audit::create_compliance_rule_handler,
        crate::modules::master_data_compliance_audit::get_audit_findings_handler,
        crate::modules::master_data_compliance_audit::resolve_finding_handler,
        crate::modules::master_data_compliance_audit::get_audit_scorecard_handler,
        crate::modules::master_data_compliance_audit::get_compliance_audit_stats_handler,
        crate::modules::sales_order::batch_create_sales_orders,
        crate::modules::sales_order::batch_update_sales_orders,
        crate::modules::production_order::create_production_order,
        crate::modules::production_order::update_production_order,
        crate::modules::production_order::delete_production_order,
        crate::modules::leave_request::create_leave_request,
        crate::modules::leave_request::update_leave_request,
        crate::modules::leave_request::delete_leave_request,
        crate::modules::dict::create_dict_type,
        crate::modules::dict::update_dict_type,
        crate::modules::dict::delete_dict_type,
        crate::modules::dict::update_dict_item,
        crate::modules::dict::delete_dict_item,
        crate::modules::customer::batch_update_customers,
        crate::modules::customer::batch_delete_customers,
        crate::modules::hr_proxy::proxy_hrm_dashboard,
        crate::modules::erp_plugin::get_plugin_info,
        crate::modules::erp_plugin::plugin_health_check,
        crate::modules::search::global_search,
        crate::modules::settings::create_setting,
        crate::modules::settings::update_setting,
        crate::modules::settings::delete_setting,
        crate::modules::settings::list_company_settings,
        crate::modules::settings::batch_update_company_settings,
        crate::modules::settings::get_company_setting,
        crate::modules::settings::update_company_setting,
        crate::modules::settings::delete_company_setting,
        crate::modules::consolidation::elimination_rules::export_elimination_worksheet,
        crate::modules::consolidation::reports::export_report,
        crate::modules::consolidation::reports::submit_report,

        crate::modules::addressbook_graph::create_group,
        crate::modules::addressbook_graph::get_group,
        crate::modules::addressbook_graph::group_tree,
        crate::modules::addressbook_graph::update_group,
        crate::modules::addressbook_graph::delete_group,
        crate::modules::addressbook_graph::move_groups,
        crate::modules::addressbook_graph::copy_group,
        crate::modules::addressbook_graph::sort_group_contacts,
        crate::modules::addressbook_graph::sort_groups_batch,
        crate::modules::addressbook_graph::list_group_contacts,
        crate::modules::addressbook_graph::add_group_contacts,
        crate::modules::addressbook_graph::remove_group_contacts,
        crate::modules::addressbook_graph::batch_add_group_contacts,
        crate::modules::addressbook_graph::remove_group_contact,
        crate::modules::addressbook_graph::add_favorite,
        crate::modules::addressbook_graph::list_favorites,
        crate::modules::addressbook_graph::delete_favorite,
        crate::modules::addressbook_graph::sort_favorites,
        crate::modules::addressbook_graph::create_tag,
        crate::modules::addressbook_graph::list_tags,
        crate::modules::addressbook_graph::get_tag,
        crate::modules::addressbook_graph::update_tag,
        crate::modules::addressbook_graph::delete_tag,
        crate::modules::addressbook_graph::list_tag_contacts,
        crate::modules::addressbook_graph::add_tag_contacts,
        crate::modules::addressbook_graph::remove_tag_contact,
        crate::modules::addressbook_graph::list_contact_tags,
        crate::modules::addressbook_graph::add_contact_tags,
        crate::modules::addressbook_graph::clear_contact_tags,
        crate::modules::addressbook_graph::remove_contact_tag,
        crate::modules::addressbook_graph::batch_tags,
        crate::modules::addressbook_graph::batch_groups,
        crate::modules::addressbook_graph::import_template,
        crate::modules::addressbook_graph::validate_import,
        crate::modules::addressbook_graph::list_import_tasks,
        crate::modules::addressbook_graph::list_export_tasks,
        crate::modules::addressbook_graph::get_import_task,
        crate::modules::addressbook_graph::get_export_task,
        crate::modules::addressbook_graph::delete_import_task,
        crate::modules::addressbook_graph::export_contacts_task,
        crate::modules::addressbook_graph::find_duplicates,
        crate::modules::openapi::_doc_addressbook_batch_update_post,
        crate::modules::openapi::_doc_addressbook_contacts_merge_post,
        crate::modules::openapi::_doc_addressbook_contacts_id_shared_with_get,
        crate::modules::openapi::_doc_addressbook_groups_id_share_post,
        crate::modules::openapi::_doc_addressbook_groups_id_share_sid_delete,
        crate::modules::openapi::_doc_addressbook_groups_id_sharees_get,
        crate::modules::openapi::_doc_addressbook_shared_id_get,
        crate::modules::openapi::_doc_addressbook_shared_id_delete,
        crate::modules::openapi::_doc_internal_searchable_snapshot_get,
        crate::modules::openapi::_doc_master_data_matching_duplicates_get,
        crate::modules::openapi::_doc_api_erp_db_tables_name_get,
        crate::modules::openapi::_doc_api_erp_master_data_entities_entity_type_owner_get,
        crate::modules::openapi::_doc_api_erp_master_data_graph_nodes_node_id_get,
        crate::modules::openapi::_doc_api_erp_master_data_graph_nodes_node_id_multi_hop_get,
        crate::modules::openapi::_doc_api_erp_master_data_graph_nodes_node_id_neighbors_get,
        crate::modules::openapi::_doc_api_erp_master_data_knowledge_concepts_concept_id_get,
        crate::modules::openapi::_doc_api_erp_master_data_ownership_matrix_entity_type_get,
        crate::modules::openapi::_doc_api_erp_master_data_ownership_matrix_entity_type_put,
        crate::modules::openapi::_doc_api_erp_master_data_quality_repair_workflows_id_steps_step_index_execute_post,
        crate::modules::openapi::_doc_api_erp_master_data_services_service_id_health_get,
        crate::modules::openapi::_doc_api_erp_master_data_services_service_id_heartbeat_post,
        crate::modules::openapi::_doc_api_erp_production_order_list_production_orders_get,
        crate::modules::openapi::_doc_api_erp_master_data_services_service_id_deregister_post,
        crate::modules::openapi::_doc_api_erp_master_data_services_service_id_deregister_delete,
    ),
    components(
        schemas(
            Asset,
            CreateAssetRequest,
            UpdateAssetRequest,
            Material,
            CreateMaterialRequest,
            Customer,
            CreateCustomerRequest,
            Supplier,
            CreateSupplierRequest,
            Inventory,
            CreateInventoryRequest,
            UpdateInventoryRequest,
            CreatePurchaseOrderRequest,
            UpdatePurchaseOrderRequest,
            CreateSalesOrderRequest,
            UpdateSalesOrderRequest,
            FixedAsset,
            Budget,
            Expense,
            BankAccount,
            BankTransaction,
            Receivable,
            Payable,
            AccountingSubject,
            OpeningBalance,
            MeetingRoom,
            MeetingBooking,
            Announcement,
            Vehicle,
            VehicleRequest,
            // Procurement E2E DTOs
            crate::modules::procurement_e2e::ProcurementLine,
            crate::modules::procurement_e2e::PurchaseOrder,
            crate::modules::procurement_e2e::GoodsReceiptNote,
            crate::modules::procurement_e2e::Invoice,
            crate::modules::procurement_e2e::Payment,
            crate::modules::procurement_e2e::CurrencyConversionRate,
            crate::modules::procurement_e2e::ValidateProcurementRequest,
            crate::modules::procurement_e2e::ValidateProcurementMultiRequest,
            crate::modules::procurement_e2e::JournalEntryLine,
            crate::modules::procurement_e2e::ProcurementValidateResponse,
            crate::modules::procurement_e2e::ErpE2eErrorResponse,
        ),
    ),
    tags(
        (name = "ERP", description = "企业资源计划系统 API"),
        (name = "Health", description = "健康检查接口"),
        (name = "Metrics", description = "服务指标接口"),
        (name = "Assets", description = "资产管理接口"),
        (name = "Voucher", description = "凭证管理接口"),
        (name = "Audit", description = "审计日志接口"),
        (name = "Dict", description = "数据字典接口"),
        (name = "Master Data", description = "主数据管理接口"),
        (name = "Consolidation", description = "合并报表接口"),
        (name = "LeaveRequest", description = "请假申请接口"),
        (name = "ProcurementE2E", description = "ERP E2E 采购链真实化校验接口"),
        (name = "ERP-System-Compat", description = "ERP system/admin compatibility OpenAPI endpoints"),
    ),
    info(
        title = "TOPEMS-ERP API",
        version = "1.0.0",
        description = "TOPEMS 企业资源计划系统 API 文档\n\n## 功能模块\n\n- **资产管理**: 资产的增删改查、状态管理\n- **财务管理**: 科目管理、预算管理、费用管理\n- **凭证管理**: 财务凭证的创建和审核\n- **审计日志**: 操作记录和审计追踪\n- **数据字典**: 系统配置数据管理",
    ),
    servers(
        (url = "http://localhost:8010", description = "本地开发环境"),
        (url = "http://erp.topems.local", description = "测试环境"),
        (url = "http://erp.topems.prod", description = "生产环境"),
    )
)]
pub struct ErpApiDoc;

/// 文档用：/api/erp/addressbook/batch/update（POST）
#[utoipa::path(
    post,
    path = "/api/erp/addressbook/batch/update",
    tag = "ERP",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_addressbook_batch_update_post() {}

/// 文档用：/api/erp/addressbook/contacts/merge（POST）
#[utoipa::path(
    post,
    path = "/api/erp/addressbook/contacts/merge",
    tag = "ERP",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_addressbook_contacts_merge_post() {}

/// 文档用：/api/erp/addressbook/contacts/{id}/shared-with（GET）
#[utoipa::path(
    get,
    path = "/api/erp/addressbook/contacts/{id}/shared-with",
    tag = "ERP",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_addressbook_contacts_id_shared_with_get() {}

/// 文档用：/api/erp/addressbook/groups/{id}/share（POST）
#[utoipa::path(
    post,
    path = "/api/erp/addressbook/groups/{id}/share",
    tag = "ERP",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_addressbook_groups_id_share_post() {}

/// 文档用：/api/erp/addressbook/groups/{id}/share/{sid}（DELETE）
#[utoipa::path(
    delete,
    path = "/api/erp/addressbook/groups/{id}/share/{sid}",
    tag = "ERP",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_addressbook_groups_id_share_sid_delete() {}

/// 文档用：/api/erp/addressbook/groups/{id}/sharees（GET）
#[utoipa::path(
    get,
    path = "/api/erp/addressbook/groups/{id}/sharees",
    tag = "ERP",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_addressbook_groups_id_sharees_get() {}

/// 文档用：/api/erp/addressbook/shared/{id}（GET）
#[utoipa::path(
    get,
    path = "/api/erp/addressbook/shared/{id}",
    tag = "ERP",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_addressbook_shared_id_get() {}

/// 文档用：/api/erp/addressbook/shared/{id}（DELETE）
#[utoipa::path(
    delete,
    path = "/api/erp/addressbook/shared/{id}",
    tag = "ERP",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_addressbook_shared_id_delete() {}

/// 文档用：/api/erp/internal/searchable-snapshot（GET）
#[utoipa::path(
    get,
    path = "/api/erp/internal/searchable-snapshot",
    tag = "ERP",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_internal_searchable_snapshot_get() {}

/// 文档用：/api/erp/master-data/matching/duplicates（GET）
#[utoipa::path(
    get,
    path = "/api/erp/master-data/matching/duplicates",
    tag = "ERP",
    responses(
        (status = 200, description = "OK"),
        (status = 400, description = "Bad request"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Not found")
    ),
    security(("BearerAuth" = []))
)]
#[allow(dead_code)]
fn _doc_master_data_matching_duplicates_get() {}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn extract_openapi_spec() {
        let spec = ErpApiDoc::openapi();
        let json = serde_json::to_string_pretty(&spec).expect("Failed to serialize OpenAPI spec");
        let out_path = std::env::temp_dir().join("topems-erp-openapi.json");
        std::fs::write(&out_path, json).expect("Failed to write spec");
        tracing::info!("OpenAPI spec written to {:?}", out_path);
    }
}

/// 文档用：GET /api/erp/db/tables/{name}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/db/tables/{name}",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_db_tables_name_get() {}

/// 文档用：GET /api/erp/master-data/entities/{entity_type}/owner（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/entities/{entity_type}/owner",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_master_data_entities_entity_type_owner_get() {}

/// 文档用：GET /api/erp/master-data/graph/nodes/{node_id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/graph/nodes/{node_id}",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_master_data_graph_nodes_node_id_get() {}

/// 文档用：GET /api/erp/master-data/graph/nodes/{node_id}/multi-hop（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/graph/nodes/{node_id}/multi-hop",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_master_data_graph_nodes_node_id_multi_hop_get() {}

/// 文档用：GET /api/erp/master-data/graph/nodes/{node_id}/neighbors（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/graph/nodes/{node_id}/neighbors",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_master_data_graph_nodes_node_id_neighbors_get() {}

/// 文档用：GET /api/erp/master-data/knowledge/concepts/{concept_id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/knowledge/concepts/{concept_id}",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_master_data_knowledge_concepts_concept_id_get() {}

/// 文档用：GET /api/erp/master-data/ownership-matrix/{entity_type}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/ownership-matrix/{entity_type}",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_master_data_ownership_matrix_entity_type_get() {}

/// 文档用：PUT /api/erp/master-data/ownership-matrix/{entity_type}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    put,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/ownership-matrix/{entity_type}",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_master_data_ownership_matrix_entity_type_put() {}

/// 文档用：POST /api/erp/master-data/quality/repair-workflows/{id}/steps/{step_index}/execute（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/quality/repair-workflows/{id}/steps/{step_index}/execute",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_master_data_quality_repair_workflows_id_steps_step_index_execute_post() {}

/// 文档用：GET /api/erp/master-data/services/{service_id}/health（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/services/{service_id}/health",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_master_data_services_service_id_health_get() {}

/// 文档用：POST /api/erp/master-data/services/{service_id}/heartbeat（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/services/{service_id}/heartbeat",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_master_data_services_service_id_heartbeat_post() {}

/// 文档用：GET /api/erp/production-order/list-production-orders（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/production-order/list-production-orders",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_production_order_list_production_orders_get() {}

/// 文档用：POST /api/erp/master-data/services/{serviceId}/deregister（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/services/{serviceId}/deregister",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_master_data_services_service_id_deregister_post() {}

/// 文档用：DELETE /api/erp/master-data/services/{serviceId}/deregister（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    delete,
    security(("BearerAuth" = ["erp:read"])),
    path = "/api/erp/master-data/services/{serviceId}/deregister",
    tag = "erp",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_erp_master_data_services_service_id_deregister_delete() {}
