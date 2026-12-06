// SCM 服务 OpenAPI 文档
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Supplier {
    pub id: Uuid,
    pub name: String,
    pub short_name: Option<String>,
    pub contact_name: Option<String>,
    pub contact_phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub status: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateSupplierRequest {
    pub name: String,
    pub short_name: Option<String>,
    pub contact_name: Option<String>,
    pub contact_phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub bank_account: Option<String>,
    pub tax_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct UpdateSupplierRequest {
    pub name: Option<String>,
    pub contact_name: Option<String>,
    pub contact_phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PurchaseOrder {
    pub id: Uuid,
    pub order_no: String,
    pub supplier_id: Uuid,
    pub status: String,
    pub total_amount: Option<f64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SupplierEvaluation {
    pub id: Uuid,
    pub supplier_id: Uuid,
    pub score: f64,
    pub comment: Option<String>,
    pub evaluator_id: Uuid,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct SupplierDeliveryAppointment {
    pub id: Uuid,
    pub appointment_no: String,
    pub purchase_order_id: Option<Uuid>,
    pub purchase_order_no: Option<String>,
    pub supplier_id: Uuid,
    pub supplier_name: Option<String>,
    pub delivery_date: String,
    pub delivery_time: Option<String>,
    pub delivery_method: String,
    pub vehicle_no: Option<String>,
    pub driver_name: Option<String>,
    pub driver_phone: Option<String>,
    pub cargo_description: Option<String>,
    pub total_quantity: Option<f64>,
    pub total_weight: Option<f64>,
    pub destination_warehouse: Option<String>,
    pub expected_arrival_time: Option<String>,
    pub actual_arrival_time: Option<DateTime<Utc>>,
    pub status: String,
    pub applicant: Option<String>,
    pub approver: Option<String>,
    pub approved_at: Option<DateTime<Utc>>,
    pub rejection_reason: Option<String>,
    pub remarks: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(OpenApi)]
#[openapi(
    // V72.5: 12 条 paths 已注册（suppliers×5 + purchase_orders×7），对应 handlers 已补 #[utoipa::path] 宏
    paths(
        crate::modules::requisition_landing::landing_board,
        crate::modules::requisition_landing::landing_convert,
        crate::modules::supplier_certificate::list_by_supplier,
        // Suppliers
        crate::modules::supplier::list_suppliers,
        crate::modules::supplier::create_supplier,
        crate::modules::supplier::get_supplier,
        crate::modules::supplier::update_supplier,
        crate::modules::supplier::delete_supplier,
        // Purchase Orders
        crate::modules::purchase_order::list_orders,
        crate::modules::purchase_order::create_order,
        crate::modules::purchase_order::get_order,
        crate::modules::purchase_order::update_order,
        crate::modules::purchase_order::delete_order,
        crate::modules::purchase_order::approve_order,
        crate::modules::purchase_order::reject_order,
        // T144 采购异常总览 + 价差看板/批量改价
        crate::modules::purchase_anomaly_board::overview,
        crate::modules::order_approval::board,
        crate::modules::order_approval::approve_batch,
        crate::modules::receipt_board::board,
        crate::modules::receipt_board::receive_batch,
        crate::modules::return_stock_closure::board,
        crate::modules::return_stock_closure::post_batch,
        crate::modules::stock_reconcile::board,
        crate::modules::stock_reconcile::fix_batch,
        crate::modules::inbound_transfer::board,
        crate::modules::inbound_transfer::transfer_batch,
        crate::modules::inquiry_funnel::funnel,
        crate::modules::inquiry_funnel::create_orders,
        crate::modules::award_readiness::readiness,
        crate::modules::award_readiness::award,
        crate::modules::contract_activation::activation_board,
        crate::modules::contract_activation::advance_activation,
        crate::modules::contract_quota_guard::quota_board,
        crate::modules::contract_quota_guard::attached_orders,
        crate::modules::contract_quota_guard::detach_contract,
        crate::modules::delivery_reliability::reliability_board,
        crate::modules::po_price_board::price_board,
        crate::modules::po_price_board::revise_batch,
        // Purchase Contracts
        crate::modules::purchase_contract::list_contracts,
        crate::modules::purchase_contract::create_contract,
        crate::modules::purchase_contract::get_contract,
        crate::modules::purchase_contract::submit_contract,
        crate::modules::purchase_contract::approve_contract,
        crate::modules::purchase_contract::reject_contract,
        crate::modules::purchase_contract::cancel_contract,
        crate::modules::purchase_contract::terminate_contract,
        crate::modules::purchase_contract::renew_contract,
        crate::modules::audit::list_audit_logs,
        crate::modules::audit::get_audit_log,
        crate::modules::data_sync::purchase_to_inbound,
        crate::modules::data_sync::create_inbound_from_purchase,
        crate::modules::data_sync::sync_supplier_from_srm,
        crate::modules::data_sync::sync_all_suppliers_from_srm,
        crate::modules::data_sync::get_sync_logs,
        crate::modules::data_sync::retry_failed_syncs,
        crate::modules::data_sync::get_sync_statistics,
        crate::modules::data_sync::batch_sync_purchase_to_wms,
        crate::modules::data_sync::check_consistency,
        crate::modules::supplier_delivery_appointment::list_appointments,
        crate::modules::supplier_delivery_appointment::get_appointment,
        crate::modules::supplier_delivery_appointment::approve_appointment,
        crate::modules::supplier_delivery_appointment::reject_appointment,
        crate::modules::supplier_delivery_appointment::confirm_arrival,
        crate::modules::supplier_delivery_appointment::complete_appointment,
        crate::modules::supplier_delivery_appointment::cancel_appointment,
        crate::modules::supplier_delivery_appointment::appointment_stats,
        // T148：采购申请返工队列（58b4eb32dc 曾整段删除，2026-12-03 恢复）
        crate::modules::requisition_recovery::recovery_board,
        crate::modules::requisition_recovery::reopen_requisition,
        crate::modules::requisition_recovery::terminate_requisition,
        crate::modules::requisition_rework::rework_board,
        crate::modules::requisition_rework::resubmit_requisition,
        crate::modules::requisition_rework::abandon_requisition,
        crate::modules::purchase_requisition::list_requisitions,
        crate::modules::purchase_requisition::get_requisition,
        crate::modules::purchase_requisition::submit_requisition,
        crate::modules::purchase_requisition::approve_requisition,
        crate::modules::purchase_requisition::reject_requisition,
        crate::modules::purchase_requisition::cancel_requisition,
        crate::modules::purchase_requisition::convert_to_order,
        crate::modules::purchase_requisition::list_requisition_items,
        crate::modules::requisition_resubmit_approval::resubmit_board,
        crate::modules::requisition_resubmit_approval::withdraw_requisition,
        crate::modules::contract_renewal_board::renewal_board,
        crate::modules::contract_renewal_board::renew_early,
        crate::modules::contract_renewal_followup::followup_board,
        crate::modules::contract_orderability::orderability_board,
        crate::modules::change_quota_board::change_quota_board,
        crate::modules::contract_execution_deviation::execution_deviation_board,
        crate::modules::contract_item_execution::board,
        crate::modules::po_change_ledger::change_ledger,
        crate::modules::po_termination_ledger::termination_ledger,
        crate::modules::contract_completeness::audit,
        crate::modules::po_requisition_source_audit::audit,
        crate::modules::supplier_contract_coverage::coverage_board,
        crate::modules::contract_price_fix::fix,
        crate::modules::po_contract_price::board,
        crate::modules::po_health_check::board,
        crate::modules::po_health_check::export,
        crate::modules::po_health_actions::board,
        crate::modules::po_health_actions::save,
        crate::modules::po_health_reminders::board,
        crate::modules::po_health_reminders::register,
        crate::modules::po_health_closure_audit::board,
        crate::modules::po_health_closure_audit::run,
        crate::modules::po_health_closure_audit::batches,
        crate::modules::po_health_closure_audit::batches_export,
        crate::modules::po_health_owner_closure::owners,
        crate::modules::po_health_escalation_notice::list,
        crate::modules::po_health_escalation_notice::raise,
        crate::modules::po_health_escalation_notice::ack,
        crate::modules::po_health_escalation_notice::export,
        crate::modules::supplier_master_gap::board,
        crate::modules::po_health_escalation_supplier::suppliers,
        crate::modules::po_health_overview::overview,
        crate::modules::po_health_reminder_receipt::receipts,
        crate::modules::po_health_reminder_receipt::ack,
        crate::modules::po_health_sla::sla,
        crate::modules::po_health_timeline::timeline,
        crate::modules::po_health_trend::trend,
        crate::modules::po_health_trend::take_snapshot,
        crate::modules::po_health_escalation_notice::sweep_now,
        crate::modules::po_health_owner_ledger::ledger,
        crate::modules::po_health_weekly_report::report,
        crate::modules::po_health_due_request::list,
        crate::modules::po_health_due_request::create,
        crate::modules::po_health_due_request::decide,
        crate::modules::po_health_alerts::alerts,
        crate::modules::po_health_alerts::get_prefs,
        crate::modules::po_health_alerts::save_prefs,
        crate::modules::po_health_alerts::ack,
        crate::modules::po_health_owner_ping::list,
        crate::modules::po_health_owner_ping::send,
        crate::modules::po_health_owner_ping::ack,
        crate::modules::po_health_commitment::board,
        crate::modules::po_health_recurrence::board,
        crate::modules::po_health_playbook::board,
        crate::modules::po_health_supplier_receipt::board,
        crate::modules::po_health_supplier_receipt::send,
        crate::modules::po_health_supplier_receipt::ack,
        crate::modules::po_health_receipt_escalation::list,
        crate::modules::po_health_receipt_escalation::run,
        crate::modules::po_health_receipt_escalation::ack,
        crate::modules::po_health_receipt_escalation::remind,
        crate::modules::po_health_receipt_escalation::lead_escalate,
        crate::modules::po_health_receipt_escalation::sweep,
        crate::modules::po_health_supplier_scorecard::scorecard,
        crate::modules::po_health_supplier_scorecard::relapse_followups,
        crate::modules::po_health_supplier_scorecard::review,
        crate::modules::po_health_supplier_scorecard::to_actions,
        crate::modules::po_health_followup::list,
        crate::modules::po_health_followup::create,
        crate::modules::po_health_followup::done,
        crate::modules::po_health_followup::generate,
        crate::modules::po_health_followup_escalation::list,
        crate::modules::po_health_followup_escalation::run,
        crate::modules::po_health_followup_escalation::ack,
        crate::modules::po_health_escalation::escalation,
        crate::modules::material_price_spread::board,
        crate::modules::material_price_trend::board,
        crate::modules::supplier_risk_profile::board,
        crate::modules::contract_link_audit::contract_link_audit,
        crate::modules::supplier_admission::list_admissions,
        crate::modules::supplier_admission::get_admission,
        crate::modules::supplier_admission::submit_admission,
        crate::modules::supplier_admission::approve_admission,
        crate::modules::supplier_admission::reject_admission,
        crate::modules::supplier_admission::audit_admission,
        crate::modules::supplier_admission::activate_supplier,
        crate::modules::analytics::get_purchase_trend,
        crate::modules::analytics::get_purchase_status,
        crate::modules::analytics::get_supplier_ranking,
        crate::modules::supplier_evaluation::list_evaluations,
        crate::modules::supplier_evaluation::get_evaluation,
        crate::modules::supplier_auto_eval::eval_overview,
        crate::modules::supplier_auto_eval::run_evaluation,
        crate::modules::supplier_quota::list_materials,
        crate::modules::supplier_quota::save_allocations,
        crate::modules::supplier_quota::auto_balance,
        crate::modules::sourcing_rules::rules_overview,
        crate::modules::inquiry_quick_quote::list_quote_lines,
        crate::modules::inquiry_quick_quote::create_quick_quote,
        crate::modules::inquiry_quote_gap::gap_view,
        crate::modules::requisition_auto_convert::convert_preview,
        crate::modules::quote_revision::get_quote_detail,
        crate::modules::quote_revision::replace_quote,
        crate::modules::quote_revision::withdraw_quote,
        crate::modules::purchase_order_change::change_preview,
        crate::modules::purchase_order_change::apply_change,
        crate::modules::purchase_order_change::terminate_order,
        crate::modules::purchase_order_integrity::integrity_overview,
        crate::modules::purchase_order_integrity::recalc_total,
        crate::modules::purchase_order_integrity::placeholder_line,
        crate::modules::purchase_order_integrity::placeholder_lines_batch,
        crate::modules::purchase_order_integrity::purge_shell_drafts,
        crate::modules::incoming_notice_closure::closure,
        crate::modules::incoming_notice_closure::confirm_arrival,
        crate::modules::incoming_notice_closure::assign_warehouse,
        crate::modules::inspection_inbound::inbound_preview,
        crate::modules::inspection_inbound::to_inbound,
        crate::modules::inspection_consistency::consistency_overview,
        crate::modules::inspection_consistency::consistency_fix,
        crate::modules::inspection_disposition::disposition_preview,
        crate::modules::inspection_disposition::apply_disposition,
        crate::modules::incoming_return_order::list_return_orders,
        crate::modules::incoming_return_order::ship_return_order,
        crate::modules::incoming_return_order::complete_return_order,
        crate::modules::quality_loss_ledger::quality_loss_overview,
        crate::modules::sync_records::list_sync_records,
        crate::modules::sync_records::get_sync_record,
        crate::modules::sync_records::retry_sync_record,
        crate::modules::sync_records::list_sync_details,
        crate::modules::sync_records::trigger_wms_sync,
        crate::modules::sync_records::trigger_srm_sync,
        crate::modules::supply_chain_dashboard::overview,
        crate::modules::supply_chain_dashboard::purchase_inbound_outbound_stats,
        crate::modules::supply_chain_dashboard::supplier_performance,
        crate::modules::supply_chain_dashboard::real_time_status,
        crate::modules::supply_chain_dashboard::generate_replenishment_snapshots,
        crate::modules::mrp::list_suggestions,
        crate::modules::mrp::get_suggestion,
        crate::modules::mrp::material_requirement_summary,
        crate::modules::mrp::import_demand_forecasts,
        crate::modules::incoming_inspection::list_notices,
        crate::modules::incoming_inspection::get_notice,
        crate::modules::incoming_inspection::delete_notice,
        crate::modules::incoming_inspection::list_inspections,
        crate::modules::incoming_inspection::get_inspection,
        crate::modules::incoming_inspection::delete_inspection,
        crate::modules::incoming_inspection::inspection_pass,
        crate::modules::incoming_inspection::inspection_fail,
        crate::modules::incoming_inspection::list_inspection_records,
        crate::modules::purchase_item::list_items,
        crate::modules::purchase_item::get_item,
        crate::modules::settings::get_settings,
        crate::modules::inventory_turnover::calculate_turnover,
        crate::modules::inventory_turnover::turnover_days,
        crate::modules::inventory_turnover::abc_analysis,
        crate::modules::inventory_turnover::turnover_trend,
        crate::modules::purchase_inquiry::list_inquiries,
        crate::modules::purchase_inquiry::get_inquiry,
        crate::modules::purchase_inquiry::create_inquiry,
        crate::modules::purchase_inquiry::update_inquiry,
        crate::modules::purchase_inquiry::delete_inquiry,
        crate::modules::purchase_inquiry::publish_inquiry,
        crate::modules::purchase_inquiry::close_inquiry,
        crate::modules::purchase_inquiry::cancel_inquiry,
        crate::modules::inquiry_supplier::list_inquiry_suppliers,
        crate::modules::inquiry_supplier::invite_inquiry_suppliers,
        crate::modules::inquiry_supplier::remove_inquiry_supplier,
        crate::modules::inquiry_award::get_quote_comparison,
        crate::modules::inquiry_order::create_order_from_award,
        crate::modules::inquiry_order::list_inquiry_orders,
        crate::modules::purchase_order::list_order_items,
        crate::modules::purchase_order::create_order_item,
        crate::modules::purchase_order::update_order_item,
        crate::modules::purchase_order::delete_order_item,
        crate::modules::price_comparison::delete_quote,
        crate::modules::price_comparison::list_quotes,
        crate::modules::price_comparison::get_quote,
        crate::modules::price_comparison::submit_quote,
        crate::modules::price_comparison::list_comparisons,
        crate::modules::price_comparison::list_comparison_candidates,
        crate::modules::price_comparison::get_comparison,
        crate::modules::price_comparison::approve_comparison,
        crate::modules::scm_plugin::get_plugin_info,
        crate::modules::scm_plugin::plugin_health_check,
        crate::modules::incoming_inspection::create_notice,
        crate::modules::incoming_inspection::update_notice,
        crate::modules::incoming_inspection::create_inspection,
        crate::modules::incoming_inspection::update_inspection,
        crate::modules::incoming_inspection::create_inspection_record,
        crate::modules::incoming_inspection::get_inspection_record,
        crate::modules::incoming_inspection::update_inspection_record,
        crate::modules::incoming_inspection::delete_inspection_record,
        crate::modules::inventory_turnover::get_turnover_detail,
        crate::modules::mrp_plan::list_plans,
        crate::modules::mrp_plan::create_plan,
        crate::modules::mrp_plan::get_plan,
        crate::modules::mrp_plan::update_plan,
        crate::modules::mrp_plan::delete_plan,
        crate::modules::mrp_plan::calculate_plan,
        crate::modules::mrp_plan::cancel_plan,
        crate::modules::inventory_alert::list_alerts,
        crate::modules::contract_execution::contract_execution,
        crate::modules::contract_execution::execution_summary,
        crate::modules::dashboard_kpi::kpi_summary,
        crate::modules::dashboard_summary::supply_summary,
        crate::modules::inbound_receipt::list_inbound_orders,
        crate::modules::inbound_receipt::receipt_summary,
        crate::modules::inbound_receipt::receive_inbound_order,
        crate::modules::po_inbound::inbound_overview,
        crate::modules::delivery_overview::delivery_overview,
        crate::modules::mrp::update_suggestion,
        crate::modules::mrp::delete_suggestion,
        crate::modules::mrp::compute_mrp,
        crate::modules::mrp::confirm_suggestion,
        crate::modules::mrp::reject_suggestion,
        crate::modules::mrp::suggestion_to_requisition,
        crate::modules::inquiry_award::award_inquiry_quote,
        crate::modules::inquiry_award::revoke_inquiry_award,
        crate::modules::price_comparison::create_quote,
        crate::modules::price_comparison::update_quote,
        crate::modules::price_comparison::create_comparison,
        crate::modules::price_comparison::update_comparison,
        crate::modules::price_comparison::delete_comparison,
        crate::modules::inventory_ledger::inventory_overview,
        crate::modules::inventory_ledger::inventory_stock,
        crate::modules::inventory_ledger::inventory_movements,
        crate::modules::delivery_receipt::delivery_board,
        crate::modules::delivery_receipt::receive_preview,
        crate::modules::delivery_receipt::link_order,
        crate::modules::delivery_receipt::receive_by_appointment,
        crate::modules::settings_policy::get_policy,
        crate::modules::settings_policy::update_policy,
        crate::modules::settings_policy::list_supplier_tiers,
        crate::modules::supplier_onboarding::overview,
        crate::modules::supplier_onboarding::profile,
        crate::modules::supplier_onboarding::materialize,
        crate::modules::purchase_contract::update_contract,
        crate::modules::purchase_contract::delete_contract,
        crate::modules::purchase_item::create_item,
        crate::modules::purchase_item::update_item,
        crate::modules::purchase_item::delete_item,
        crate::modules::supplier_product::list_supplier_products,
        crate::modules::supplier_product::create_supplier_product,
        crate::modules::supplier_product::get_supplier_product,
        crate::modules::supplier_product::update_supplier_product,
        crate::modules::supplier_product::delete_supplier_product,
        crate::modules::purchase_order::confirm_order,
        crate::modules::purchase_order::cancel_order,
        crate::modules::purchase_order::close_order,
        crate::modules::purchase_requisition::create_requisition,
        crate::modules::purchase_requisition::update_requisition,
        crate::modules::purchase_requisition::delete_requisition,
        crate::modules::purchase_requisition::create_requisition_item,
        crate::modules::purchase_requisition::update_requisition_item,
        crate::modules::purchase_requisition::delete_requisition_item,
        crate::modules::settings::update_settings,
        crate::modules::supplier_admission::create_admission,
        crate::modules::supplier_admission::update_admission,
        crate::modules::supplier_admission::delete_admission,
        crate::modules::supplier_delivery_appointment::create_appointment,
        crate::modules::supplier_delivery_appointment::update_appointment,
        crate::modules::supplier_delivery_appointment::delete_appointment,
        crate::modules::supplier_evaluation::create_evaluation,
        crate::modules::supplier_evaluation::update_evaluation,
        crate::modules::supplier_evaluation::delete_evaluation,
        crate::modules::sync_records::scm_health,
        crate::modules::sync_records::create_sync_record,
        // T148：采购申请返工队列（terminate 动作此前有注解但漏注册）
        _doc_scm_draft_from_coverage,
        _doc_scm_draft_from_coverage_batch,
        crate::modules::order_fulfillment::adopt_arrival,
        crate::modules::supplier_quality_alert::alert_overview,
        crate::modules::requisition_integrity::backfill_batch,
        crate::modules::requisition_integrity::backfill_one,
        crate::modules::allocation_batch::batch_detail,
        crate::modules::return_followup_closure::close_ready,
        crate::modules::order_fulfillment::close_short,
        crate::modules::quota_allocation::commit,
        crate::modules::return_followup_closure::complete_followup,
        crate::modules::mrp_suggestion_coverage::coverage_overview,
        crate::modules::mrp_suggestion_coverage::coverage_refresh,
        crate::modules::incoming_return_followup::create_followup,
        crate::modules::order_fulfillment::fulfillment_ledger,
        crate::modules::requisition_integrity::integrity_scan,
        crate::modules::incoming_return_followup::list_all_followups,
        crate::modules::allocation_batch::list_batches,
        crate::modules::quota_allocation::list_candidates,
        crate::modules::incoming_return_followup::list_followups,
        crate::modules::quota_allocation::preview,
        crate::modules::supplier_quality_alert::sync_quality_score,
        crate::modules::allocation_batch::verify_batch,
        crate::modules::incoming_return_followup::waive_followup,
        crate::modules::mrp_suggestion_coverage::write_off_suggestion,
        crate::modules::openapi::_doc_api_scm_mrp_suggestions_get,
        crate::modules::openapi::_doc_api_scm_mrp_suggestions_id_get,
        crate::modules::openapi::_doc_api_scm_return_followups_closure_overview_get,
        crate::modules::openapi::_doc_api_scm_suppliers_blacklist_board_get,
        crate::modules::openapi::_doc_api_scm_suppliers_block_events_get,
        crate::modules::openapi::_doc_api_scm_suppliers_cert_escalations_get,
        crate::modules::openapi::_doc_api_scm_suppliers_certificate_board_get,
        crate::modules::openapi::_doc_api_scm_suppliers_certificate_requests_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_profile_360_get,
        crate::modules::openapi::_doc_api_scm_freeze_dispositions_id_resolve_post,
        crate::modules::openapi::_doc_api_scm_incoming_returns_settlement_board_get,
        crate::modules::openapi::_doc_api_scm_incoming_returns_id_settle_post,
        crate::modules::openapi::_doc_api_scm_mrp_suggestions_order_board_get,
        crate::modules::openapi::_doc_api_scm_mrp_suggestions_to_orders_post,
        crate::modules::openapi::_doc_api_scm_price_anomalies_get,
        crate::modules::openapi::_doc_api_scm_price_anomalies_tasks_get,
        crate::modules::openapi::_doc_api_scm_price_anomalies_tasks_post,
        crate::modules::openapi::_doc_api_scm_price_anomalies_tasks_id_resolve_post,
        crate::modules::openapi::_doc_api_scm_price_anomalies_tasks_id_waive_post,
        crate::modules::openapi::_doc_api_scm_purchase_items_catalog_get,
        crate::modules::openapi::_doc_api_scm_purchase_items_catalog_code_suppliers_get,
        crate::modules::openapi::_doc_api_scm_purchase_items_quick_order_post,
        crate::modules::openapi::_doc_api_scm_purchase_orders_attach_contract_post,
        crate::modules::openapi::_doc_api_scm_purchase_orders_contract_coverage_get,
        crate::modules::openapi::_doc_api_scm_purchase_orders_delay_watch_get,
        crate::modules::openapi::_doc_api_scm_purchase_orders_draft_readiness_get,
        crate::modules::openapi::_doc_api_scm_purchase_orders_submit_batch_post,
        crate::modules::openapi::_doc_api_scm_purchase_orders_id_add_line_post,
        crate::modules::openapi::_doc_api_scm_purchase_orders_id_delay_followups_get,
        crate::modules::openapi::_doc_api_scm_purchase_orders_id_delay_promise_post,
        crate::modules::openapi::_doc_api_scm_purchase_orders_id_delay_urge_post,
        crate::modules::openapi::_doc_api_scm_purchase_orders_id_extend_expected_post,
        crate::modules::openapi::_doc_api_scm_purchase_orders_id_fix_draft_post,
        crate::modules::openapi::_doc_api_scm_purchase_orders_id_submit_post,
        crate::modules::openapi::_doc_api_scm_purchase_orders_id_supplier_options_get,
        crate::modules::openapi::_doc_api_scm_purchase_orders_id_swap_supplier_post,
        crate::modules::openapi::_doc_api_scm_suppliers_certificate_requests_id_close_post,
        crate::modules::openapi::_doc_api_scm_suppliers_certificate_requests_id_escalate_post,
        crate::modules::openapi::_doc_api_scm_suppliers_certificate_requests_id_remind_post,
        crate::modules::openapi::_doc_api_scm_suppliers_consistency_get,
        crate::modules::openapi::_doc_api_scm_suppliers_delivery_performance_get,
        crate::modules::openapi::_doc_api_scm_suppliers_delivery_performance_writeback_batch_post,
        crate::modules::openapi::_doc_api_scm_suppliers_freeze_board_get,
        crate::modules::openapi::_doc_api_scm_suppliers_freeze_cost_get,
        crate::modules::openapi::_doc_api_scm_suppliers_mdm_gap_get,
        crate::modules::openapi::_doc_api_scm_suppliers_mdm_push_batch_post,
        crate::modules::openapi::_doc_api_scm_suppliers_mdm_status_align_batch_post,
        crate::modules::openapi::_doc_api_scm_suppliers_mdm_status_drift_get,
        crate::modules::openapi::_doc_api_scm_suppliers_readiness_board_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_or_no_align_mdm_status_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_or_no_push_to_mdm_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_or_no_readiness_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_blacklist_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_blacklist_precheck_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_blacklist_record_id_release_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_certificate_requests_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_delivery_performance_writeback_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_exit_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_exit_review_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_freeze_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_freeze_dispositions_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_freeze_dispositions_plan_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_freeze_history_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_freeze_review_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_freeze_review_conclude_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_material_seed_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_material_seed_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_switch_candidates_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_switch_candidates_target_shortlist_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_switch_check_target_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_switch_executions_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_switch_executions_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_switch_plan_target_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_unfreeze_post,
        crate::modules::openapi::_doc_api_scm_suppliers_id_unfreeze_check_get,
        crate::modules::openapi::_doc_api_scm_suppliers_id_workspace_get,
),
    components(
        schemas(
            Supplier,
            CreateSupplierRequest,
            UpdateSupplierRequest,
            PurchaseOrder,
            SupplierEvaluation,
            SupplierDeliveryAppointment,
        ),
    ),
    tags(
        (name = "supplier", description = "供应商管理 API"),
        (name = "purchase_order", description = "采购订单 API"),
        (name = "purchase_contract", description = "采购合同 API"),
        (name = "supplier_evaluation", description = "供应商评价 API"),
        (name = "supplier_delivery_appointment", description = "供应商送货预约 API"),
        (name = "audit", description = "审计日志 API"),
    ),
    info(
        title = "TOPEMS SCM API",
        version = "1.0.0",
        description = "供应链管理系统 API - 包含供应商管理、采购订单、供应商评价、送货预约等功能"
    ),
    servers(
        (url = "http://localhost:8063/api/scm", description = "本地开发环境（路径均相对此处）"),
    )
)]
pub struct ScmApiDoc;

// ==================== 覆盖缺口起草合同文档补齐（2026-12-02）====================
// contract_draft_from_coverage.rs 的 draft_one / draft_batch 真实挂载但无注解。
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-contracts/draft-from-coverage",
    tag = "scm",
    responses((status = 200, description = "post /api/scm/purchase-contracts/draft-from-coverage"), (status = 500, description = "服务内部错误")),
)]
fn _doc_scm_draft_from_coverage() {}
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:purchase-order:write"])),
    path = "/purchase-contracts/draft-from-coverage-batch",
    tag = "scm",
    responses((status = 200, description = "post /api/scm/purchase-contracts/draft-from-coverage-batch"), (status = 500, description = "服务内部错误")),
)]
fn _doc_scm_draft_from_coverage_batch() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_openapi_spec() {
        let spec = ScmApiDoc::openapi();
        let json = serde_json::to_string_pretty(&spec).expect("Failed to serialize OpenAPI spec");
        let out_path = std::env::temp_dir().join("topems-scm-openapi.json");
        std::fs::write(&out_path, json).expect("Failed to write spec");
        tracing::info!("OpenAPI spec written to {:?}", out_path);
    }
}

/// 文档用：GET /api/scm/mrp-suggestions（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/mrp-suggestions",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_mrp_suggestions_get() {}

/// 文档用：GET /api/scm/mrp-suggestions/{id}（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/mrp-suggestions/{id}",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_mrp_suggestions_id_get() {}

/// 文档用：GET /api/scm/return-followups/closure-overview（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/return-followups/closure-overview",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_return_followups_closure_overview_get() {}

/// 文档用：GET /api/scm/suppliers/blacklist-board（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/blacklist-board",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_blacklist_board_get() {}

/// 文档用：GET /api/scm/suppliers/block-events（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/block-events",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_block_events_get() {}

/// 文档用：GET /api/scm/suppliers/cert-escalations（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/cert-escalations",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_cert_escalations_get() {}

/// 文档用：GET /api/scm/suppliers/certificate-board（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/certificate-board",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_certificate_board_get() {}

/// 文档用：GET /api/scm/suppliers/certificate-requests（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/certificate-requests",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_certificate_requests_get() {}

/// 文档用：GET /api/scm/suppliers/{id}/profile-360（别名/兼容路径，handler 已另行声明）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/profile-360",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_profile_360_get() {}

/// 文档用：POST /api/scm/freeze-dispositions/{id}/resolve（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/freeze-dispositions/{id}/resolve",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_freeze_dispositions_id_resolve_post() {}

/// 文档用：GET /api/scm/incoming-returns/settlement-board（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/incoming-returns/settlement-board",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_incoming_returns_settlement_board_get() {}

/// 文档用：POST /api/scm/incoming-returns/{id}/settle（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/incoming-returns/{id}/settle",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_incoming_returns_id_settle_post() {}

/// 文档用：GET /api/scm/mrp-suggestions/order-board（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/mrp-suggestions/order-board",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_mrp_suggestions_order_board_get() {}

/// 文档用：POST /api/scm/mrp-suggestions/to-orders（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/mrp-suggestions/to-orders",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_mrp_suggestions_to_orders_post() {}

/// 文档用：GET /api/scm/price-anomalies（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/price-anomalies",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_price_anomalies_get() {}

/// 文档用：GET /api/scm/price-anomalies/tasks（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/price-anomalies/tasks",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_price_anomalies_tasks_get() {}

/// 文档用：POST /api/scm/price-anomalies/tasks（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/price-anomalies/tasks",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_price_anomalies_tasks_post() {}

/// 文档用：POST /api/scm/price-anomalies/tasks/{id}/resolve（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/price-anomalies/tasks/{id}/resolve",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_price_anomalies_tasks_id_resolve_post() {}

/// 文档用：POST /api/scm/price-anomalies/tasks/{id}/waive（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/price-anomalies/tasks/{id}/waive",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_price_anomalies_tasks_id_waive_post() {}

/// 文档用：GET /api/scm/purchase-items/catalog（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-items/catalog",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_items_catalog_get() {}

/// 文档用：GET /api/scm/purchase-items/catalog/{code}/suppliers（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-items/catalog/{code}/suppliers",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_items_catalog_code_suppliers_get() {}

/// 文档用：POST /api/scm/purchase-items/quick-order（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-items/quick-order",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_items_quick_order_post() {}

/// 文档用：POST /api/scm/purchase-orders/attach-contract（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/attach-contract",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_attach_contract_post() {}

/// 文档用：GET /api/scm/purchase-orders/contract-coverage（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/contract-coverage",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_contract_coverage_get() {}

/// 文档用：GET /api/scm/purchase-orders/delay-watch（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/delay-watch",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_delay_watch_get() {}

/// 文档用：GET /api/scm/purchase-orders/draft-readiness（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/draft-readiness",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_draft_readiness_get() {}

/// 文档用：POST /api/scm/purchase-orders/submit-batch（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/submit-batch",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_submit_batch_post() {}

/// 文档用：POST /api/scm/purchase-orders/{id}/add-line（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/{id}/add-line",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_id_add_line_post() {}

/// 文档用：GET /api/scm/purchase-orders/{id}/delay/followups（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/{id}/delay/followups",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_id_delay_followups_get() {}

/// 文档用：POST /api/scm/purchase-orders/{id}/delay/promise（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/{id}/delay/promise",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_id_delay_promise_post() {}

/// 文档用：POST /api/scm/purchase-orders/{id}/delay/urge（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/{id}/delay/urge",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_id_delay_urge_post() {}

/// 文档用：POST /api/scm/purchase-orders/{id}/extend-expected（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/{id}/extend-expected",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_id_extend_expected_post() {}

/// 文档用：POST /api/scm/purchase-orders/{id}/fix-draft（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/{id}/fix-draft",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_id_fix_draft_post() {}

/// 文档用：POST /api/scm/purchase-orders/{id}/submit（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/{id}/submit",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_id_submit_post() {}

/// 文档用：GET /api/scm/purchase-orders/{id}/supplier-options（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/{id}/supplier-options",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_id_supplier_options_get() {}

/// 文档用：POST /api/scm/purchase-orders/{id}/swap-supplier（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/purchase-orders/{id}/swap-supplier",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_purchase_orders_id_swap_supplier_post() {}

/// 文档用：POST /api/scm/suppliers/certificate-requests/{id}/close（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/certificate-requests/{id}/close",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_certificate_requests_id_close_post() {}

/// 文档用：POST /api/scm/suppliers/certificate-requests/{id}/escalate（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/certificate-requests/{id}/escalate",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_certificate_requests_id_escalate_post() {}

/// 文档用：POST /api/scm/suppliers/certificate-requests/{id}/remind（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/certificate-requests/{id}/remind",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_certificate_requests_id_remind_post() {}

/// 文档用：GET /api/scm/suppliers/consistency（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/consistency",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_consistency_get() {}

/// 文档用：GET /api/scm/suppliers/delivery-performance（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/delivery-performance",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_delivery_performance_get() {}

/// 文档用：POST /api/scm/suppliers/delivery-performance/writeback-batch（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/delivery-performance/writeback-batch",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_delivery_performance_writeback_batch_post() {}

/// 文档用：GET /api/scm/suppliers/freeze-board（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/freeze-board",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_freeze_board_get() {}

/// 文档用：GET /api/scm/suppliers/freeze-cost（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/freeze-cost",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_freeze_cost_get() {}

/// 文档用：GET /api/scm/suppliers/mdm-gap（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/mdm-gap",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_mdm_gap_get() {}

/// 文档用：POST /api/scm/suppliers/mdm-push-batch（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/mdm-push-batch",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_mdm_push_batch_post() {}

/// 文档用：POST /api/scm/suppliers/mdm-status-align-batch（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/mdm-status-align-batch",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_mdm_status_align_batch_post() {}

/// 文档用：GET /api/scm/suppliers/mdm-status-drift（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/mdm-status-drift",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_mdm_status_drift_get() {}

/// 文档用：GET /api/scm/suppliers/readiness-board（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/readiness-board",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_readiness_board_get() {}

/// 文档用：POST /api/scm/suppliers/{idOrNo}/align-mdm-status（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{idOrNo}/align-mdm-status",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_or_no_align_mdm_status_post() {}

/// 文档用：POST /api/scm/suppliers/{idOrNo}/push-to-mdm（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{idOrNo}/push-to-mdm",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_or_no_push_to_mdm_post() {}

/// 文档用：GET /api/scm/suppliers/{idOrNo}/readiness（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{idOrNo}/readiness",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_or_no_readiness_get() {}

/// 文档用：POST /api/scm/suppliers/{id}/blacklist（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/blacklist",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_blacklist_post() {}

/// 文档用：GET /api/scm/suppliers/{id}/blacklist-precheck（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/blacklist-precheck",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_blacklist_precheck_get() {}

/// 文档用：POST /api/scm/suppliers/{id}/blacklist/{record_id}/release（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/blacklist/{record_id}/release",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_blacklist_record_id_release_post() {}

/// 文档用：POST /api/scm/suppliers/{id}/certificate-requests（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/certificate-requests",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_certificate_requests_post() {}

/// 文档用：POST /api/scm/suppliers/{id}/delivery-performance/writeback（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/delivery-performance/writeback",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_delivery_performance_writeback_post() {}

/// 文档用：POST /api/scm/suppliers/{id}/exit（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/exit",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_exit_post() {}

/// 文档用：GET /api/scm/suppliers/{id}/exit-review（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/exit-review",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_exit_review_get() {}

/// 文档用：POST /api/scm/suppliers/{id}/freeze（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/freeze",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_freeze_post() {}

/// 文档用：GET /api/scm/suppliers/{id}/freeze-dispositions（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/freeze-dispositions",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_freeze_dispositions_get() {}

/// 文档用：POST /api/scm/suppliers/{id}/freeze-dispositions/plan（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/freeze-dispositions/plan",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_freeze_dispositions_plan_post() {}

/// 文档用：GET /api/scm/suppliers/{id}/freeze-history（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/freeze-history",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_freeze_history_get() {}

/// 文档用：GET /api/scm/suppliers/{id}/freeze-review（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/freeze-review",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_freeze_review_get() {}

/// 文档用：POST /api/scm/suppliers/{id}/freeze-review/conclude（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/freeze-review/conclude",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_freeze_review_conclude_post() {}

/// 文档用：GET /api/scm/suppliers/{id}/material-seed（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/material-seed",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_material_seed_get() {}

/// 文档用：POST /api/scm/suppliers/{id}/material-seed（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/material-seed",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_material_seed_post() {}

/// 文档用：GET /api/scm/suppliers/{id}/switch-candidates（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/switch-candidates",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_switch_candidates_get() {}

/// 文档用：POST /api/scm/suppliers/{id}/switch-candidates/{target}/shortlist（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/switch-candidates/{target}/shortlist",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_switch_candidates_target_shortlist_post() {}

/// 文档用：GET /api/scm/suppliers/{id}/switch-check/{target}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/switch-check/{target}",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_switch_check_target_get() {}

/// 文档用：GET /api/scm/suppliers/{id}/switch-executions（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/switch-executions",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_switch_executions_get() {}

/// 文档用：POST /api/scm/suppliers/{id}/switch-executions（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/switch-executions",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_switch_executions_post() {}

/// 文档用：GET /api/scm/suppliers/{id}/switch-plan/{target}（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/switch-plan/{target}",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_switch_plan_target_get() {}

/// 文档用：POST /api/scm/suppliers/{id}/unfreeze（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    post,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/unfreeze",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_unfreeze_post() {}

/// 文档用：GET /api/scm/suppliers/{id}/unfreeze-check（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/unfreeze-check",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_unfreeze_check_get() {}

/// 文档用：GET /api/scm/suppliers/{id}/workspace（handler 为内联闭包或无注解，占位声明入 spec）
#[utoipa::path(
    get,
    security(("BearerAuth" = ["scm:read"])),
    path = "/suppliers/{id}/workspace",
    tag = "scm",
    responses((status = 200, description = "OK"))
)]
fn _doc_api_scm_suppliers_id_workspace_get() {}
