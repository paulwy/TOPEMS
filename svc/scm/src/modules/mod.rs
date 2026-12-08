use axum::{extract::FromRef, Router};
use sqlx::postgres::PgPool;
use std::sync::Arc;
use topems_shared_auth::auth::AuthState;
use topems_shared_core::l2_cache::AsyncL2Cache;
use topems_shared_db::scope::Db;
use topems_shared_event::event::EventPublisher;
use topems_shared_event::redis::RedisCacheService;

pub mod allocation_batch;
pub mod analytics;
pub mod audit;
pub mod award_readiness;
pub mod change_quota_board;
pub mod contract_activation;
pub mod contract_completeness;
pub mod contract_coverage;
pub mod contract_draft_from_coverage;
pub mod contract_execution;
pub mod contract_execution_deviation;
pub mod contract_item_execution;
pub mod contract_link_audit;
pub mod contract_orderability;
pub mod contract_price_fix;
pub mod contract_quota_guard;
pub mod contract_renewal_board;
pub mod contract_renewal_followup;
pub mod dashboard_kpi;
pub mod dashboard_summary;
pub mod data_sync;
pub mod delivery_appointment_status;
pub mod delivery_method;
pub mod delivery_overview;
pub mod delivery_receipt;
pub mod delivery_reliability;
pub mod draft_fix;
pub mod draft_line_fill;
pub mod draft_readiness;
pub mod draft_submit;
pub mod draft_supplier_swap;
pub mod evaluation_logic;
pub mod freeze_disposition;
pub mod freeze_review;
pub mod inbound_receipt;
pub mod inbound_transfer;
pub mod incoming_inspection;
pub mod incoming_inspection_status;
pub mod incoming_notice_closure;
pub mod incoming_notice_status;
pub mod incoming_return_followup;
pub mod incoming_return_order;
pub mod incoming_return_settlement;
pub mod inquiry_award;
pub mod inquiry_funnel;
pub mod inquiry_order;
pub mod inquiry_quick_quote;
pub mod inquiry_quote_gap;
pub mod inquiry_supplier;
pub mod inspection_consistency;
pub mod inspection_disposition;
pub mod inspection_inbound;
pub mod inventory_alert;
pub mod inventory_ledger;
pub mod inventory_turnover;
pub mod master_data_ref_status;
pub mod material_order;
pub mod material_price_spread;
pub mod material_price_trend;
pub mod mrp;
pub mod mrp_plan;
pub mod mrp_suggestion_coverage;
pub mod mrp_suggestion_order;
pub mod mrp_suggestion_status;
pub mod openapi;
pub mod order_approval;
pub mod order_delay;
pub mod order_fulfillment;
pub mod po_change_ledger;
pub mod po_contract_price;
pub mod po_health_actions;
pub mod po_health_alerts;
pub mod po_health_check;
pub mod po_health_closure_audit;
pub mod po_health_commitment;
pub mod po_health_due_request;
pub mod po_health_escalation;
pub mod po_health_escalation_notice;
pub mod po_health_escalation_supplier;
pub mod po_health_followup;
pub mod po_health_followup_escalation;
pub mod po_health_overview;
pub mod po_health_owner_closure;
pub mod po_health_owner_ledger;
pub mod po_health_owner_ping;
pub mod po_health_playbook;
pub mod po_health_receipt_escalation;
pub mod po_health_receipt_escalation_sweep;
pub mod po_health_recurrence;
pub mod po_health_reminder_receipt;
pub mod po_health_reminders;
pub mod po_health_sla;
pub mod po_health_supplier_receipt;
pub mod po_health_supplier_scorecard;
pub mod po_health_timeline;
pub mod po_health_trend;
pub mod po_health_weekly_report;
pub mod po_inbound;
pub mod po_price_board;
pub mod po_requisition_source_audit;
pub mod po_termination_ledger;
pub mod price_anomaly;
pub mod price_comparison;
pub mod purchase_anomaly_board;
pub mod purchase_contract;
pub mod purchase_contract_approval_status;
pub mod purchase_contract_status;
pub mod purchase_inquiry;
pub mod purchase_item;
pub mod purchase_item_catalog;
pub mod purchase_order;
pub mod purchase_order_change;
pub mod purchase_order_integrity;
pub mod purchase_order_status;
pub mod purchase_requisition;
pub mod purchase_requisition_approval_status;
pub mod purchase_requisition_status;
pub mod quality_loss_ledger;
pub mod quota_allocation;
pub mod quote_revision;
pub mod receipt_board;
pub mod requisition_auto_convert;
pub mod requisition_integrity;
pub mod requisition_landing;
pub mod requisition_recovery;
pub mod requisition_resubmit_approval;
pub mod requisition_rework;
pub mod return_followup_closure;
pub mod return_stock_closure;
pub mod scm_plugin;
pub mod scopes;
pub mod settings;
pub mod settings_policy;
pub mod sourcing_rules;
pub mod stock_reconcile;
pub mod supplier;
pub mod supplier_admission;
pub mod supplier_admission_approval_status;
pub mod supplier_admission_status;
pub mod supplier_auto_eval;
pub mod supplier_blacklist;
pub mod supplier_block_audit;
pub mod supplier_cert_escalation;
pub mod supplier_certificate;
pub mod supplier_certificate_request;
pub mod supplier_consistency;
pub mod supplier_contract_coverage;
pub mod supplier_delivery;
pub mod supplier_delivery_appointment;
pub mod supplier_evaluation;
pub mod supplier_evaluation_status;
pub mod supplier_exit;
pub mod supplier_freeze;
pub mod supplier_freeze_cost;
pub mod supplier_master_gap;
pub mod supplier_material_seed;
pub mod supplier_mdm_status_sync;
pub mod supplier_mdm_sync;
pub mod supplier_onboarding;
pub mod supplier_product;
pub mod supplier_profile;
pub mod supplier_quality_alert;
pub mod supplier_quota;
pub mod supplier_quote_status;
pub mod supplier_readiness;
pub mod supplier_risk_profile;
pub mod supplier_status;
pub mod supplier_workspace;
pub mod supply_chain_dashboard;
pub mod switch_execute;
pub mod switch_supplier;
pub mod sync_log_status;
pub mod sync_records;
pub mod sync_status;

#[derive(Clone)]
pub struct ApiState {
    /// 请求链路统一入口：已开启 `deny_request_own_txn` + `deny_request_tenant_scope`。
    /// handler 通过 `RlsTxnCell` 复用请求事务，不得再自开租户作用域。
    pub db: Db,
    /// 系统通道专用连接池：仅用于审计落库、补偿短事务、健康探针与后台同步任务，
    /// 不得用于请求租户查询。
    pub system_pool: PgPool,
    pub auth_state: AuthState,
    pub cache: Option<Arc<RedisCacheService>>,
    pub event_publisher: Option<Arc<EventPublisher>>,
    pub supplier_cache: Arc<AsyncL2Cache<serde_json::Value>>,
    pub purchase_cache: Arc<AsyncL2Cache<serde_json::Value>>,
    pub dict_cache: Arc<AsyncL2Cache<serde_json::Value>>,
}

impl FromRef<ApiState> for AuthState {
    fn from_ref(state: &ApiState) -> Self {
        state.auth_state.clone()
    }
}

impl FromRef<ApiState> for Db {
    fn from_ref(state: &ApiState) -> Self {
        state.db.clone()
    }
}

impl FromRef<ApiState> for Option<Arc<RedisCacheService>> {
    fn from_ref(state: &ApiState) -> Self {
        state.cache.clone()
    }
}

pub fn create_routes() -> Router<ApiState> {
    Router::new()
        .merge(supplier::create_routes())
        .merge(supplier_admission::create_routes())
        .merge(supplier_onboarding::create_routes())
        .merge(supplier_material_seed::create_routes())
        .merge(supplier_readiness::create_routes())
        .merge(supplier_mdm_sync::create_routes())
        .merge(supplier_mdm_status_sync::create_routes())
        .merge(purchase_contract::create_routes())
        .merge(contract_activation::create_routes())
        .merge(contract_coverage::create_routes())
        .merge(contract_draft_from_coverage::create_routes())
        .merge(contract_quota_guard::create_routes())
        .merge(contract_execution::create_routes())
        .merge(contract_renewal_board::create_routes())
        .merge(contract_renewal_followup::create_routes())
        .merge(change_quota_board::create_routes())
        .merge(contract_execution_deviation::create_routes())
        .merge(contract_item_execution::create_routes())
        .merge(contract_price_fix::create_routes())
        .merge(contract_completeness::create_routes())
        .merge(contract_link_audit::create_routes())
        .merge(contract_orderability::create_routes())
        .merge(po_inbound::create_routes())
        .merge(inbound_receipt::create_routes())
        .merge(inventory_ledger::create_routes())
        .merge(delivery_receipt::create_routes())
        .merge(delivery_reliability::create_routes())
        .merge(purchase_order::create_routes())
        .merge(purchase_order_change::create_routes())
        .merge(purchase_order_integrity::create_routes())
        .merge(purchase_item::create_routes())
        .merge(purchase_inquiry::create_routes())
        .merge(inquiry_supplier::create_routes())
        .merge(inquiry_award::create_routes())
        .merge(award_readiness::create_routes())
        .merge(order_approval::create_routes())
        .merge(inbound_transfer::create_routes())
        .merge(receipt_board::create_routes())
        .merge(po_change_ledger::create_routes())
        .merge(po_contract_price::create_routes())
        .merge(po_health_check::create_routes())
        .merge(po_health_actions::create_routes())
        .merge(po_health_alerts::create_routes())
        .merge(po_health_owner_ping::create_routes())
        .merge(po_health_commitment::create_routes())
        .merge(po_health_recurrence::create_routes())
        .merge(po_health_playbook::create_routes())
        .merge(po_health_supplier_receipt::create_routes())
        .merge(po_health_receipt_escalation::create_routes())
        .merge(po_health_supplier_scorecard::create_routes())
        .merge(po_health_followup_escalation::create_routes())
        .merge(po_health_followup::create_routes())
        .merge(po_health_reminders::create_routes())
        .merge(po_health_closure_audit::create_routes())
        .merge(po_health_owner_closure::create_routes())
        .merge(po_health_owner_ledger::create_routes())
        .merge(po_health_due_request::create_routes())
        .merge(po_health_escalation::create_routes())
        .merge(po_health_escalation_notice::create_routes())
        .merge(po_health_escalation_supplier::create_routes())
        .merge(po_health_sla::create_routes())
        .merge(po_health_reminder_receipt::create_routes())
        .merge(po_health_overview::create_routes())
        .merge(po_health_trend::create_routes())
        .merge(po_health_weekly_report::create_routes())
        .merge(po_health_timeline::create_routes())
        .merge(po_price_board::create_routes())
        .merge(po_requisition_source_audit::create_routes())
        .merge(po_termination_ledger::create_routes())
        .merge(purchase_anomaly_board::create_routes())
        .merge(stock_reconcile::create_routes())
        .merge(inquiry_funnel::create_routes())
        .merge(inquiry_order::create_routes())
        .merge(purchase_requisition::create_routes())
        .merge(supplier_evaluation::create_routes())
        .merge(supplier_product::create_routes())
        .merge(supplier_delivery_appointment::create_routes())
        .merge(price_comparison::create_routes())
        .merge(inspection_inbound::create_routes())
        .merge(inspection_disposition::create_routes())
        .merge(inspection_consistency::create_routes())
        .merge(incoming_return_order::create_routes())
        .merge(incoming_return_settlement::create_routes())
        .merge(incoming_return_followup::create_routes())
        .merge(return_followup_closure::create_routes())
        .merge(return_stock_closure::create_routes())
        .merge(quality_loss_ledger::create_routes())
        .merge(quota_allocation::create_routes())
        .merge(allocation_batch::create_routes())
        .merge(mrp_suggestion_coverage::create_routes())
        .merge(order_fulfillment::create_routes())
        .merge(supplier_delivery::create_routes())
        .merge(price_anomaly::create_routes())
        .merge(order_delay::create_routes())
        .merge(supplier_quality_alert::create_routes())
        .merge(freeze_disposition::create_routes())
        .merge(freeze_review::create_routes())
        .merge(switch_supplier::create_routes())
        .merge(switch_execute::create_routes())
        .merge(supplier_blacklist::create_routes())
        .merge(supplier_block_audit::create_routes())
        .merge(supplier_certificate::create_routes())
        .merge(supplier_certificate_request::create_routes())
        .merge(supplier_cert_escalation::create_routes())
        .merge(supplier_exit::create_routes())
        .merge(supplier_freeze::create_routes())
        .merge(supplier_freeze_cost::create_routes())
        .merge(purchase_item_catalog::create_routes())
        .merge(material_order::create_routes())
        .merge(material_price_spread::create_routes())
        .merge(material_price_trend::create_routes())
        .merge(draft_readiness::create_routes())
        .merge(draft_fix::create_routes())
        .merge(draft_supplier_swap::create_routes())
        .merge(draft_line_fill::create_routes())
        .merge(draft_submit::create_routes())
        .merge(supplier_contract_coverage::create_routes())
        .merge(supplier_master_gap::create_routes())
        .merge(supplier_risk_profile::create_routes())
        .merge(supplier_consistency::create_routes())
        .merge(mrp_suggestion_order::create_routes())
        .merge(supplier_profile::create_routes())
        .merge(supplier_workspace::create_routes())
        .merge(mrp::create_routes())
        .merge(mrp_plan::create_routes())
        .merge(incoming_inspection::create_routes())
        .merge(incoming_notice_closure::create_routes())
        .merge(inventory_turnover::create_routes())
        .merge(inventory_alert::create_routes())
        .merge(supply_chain_dashboard::create_routes())
        .merge(dashboard_summary::create_routes())
        .merge(dashboard_kpi::create_routes())
        .merge(delivery_overview::create_routes())
        .merge(analytics::create_routes())
        .merge(audit::create_routes())
        .merge(data_sync::create_routes())
        .merge(sync_records::create_routes())
        .merge(settings::create_routes())
        .merge(settings_policy::create_routes())
        .merge(supplier_quota::create_routes())
        .merge(supplier_auto_eval::create_routes())
        .merge(sourcing_rules::create_routes())
        .merge(requisition_auto_convert::create_routes())
        .merge(requisition_landing::create_routes())
        .merge(requisition_recovery::create_routes())
        .merge(requisition_rework::create_routes())
        .merge(requisition_resubmit_approval::create_routes())
        .merge(requisition_integrity::create_routes())
        .merge(inquiry_quote_gap::create_routes())
        .merge(inquiry_quick_quote::create_routes())
        .merge(quote_revision::create_routes())
}
